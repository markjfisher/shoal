//! Disposable, pipe-only LADSPA host. No graph or session access.
mod abi;
#[cfg(feature = "lv2")]
mod lv2;
#[cfg(feature = "private-d5")]
mod measure;
#[cfg(feature = "lv2")]
mod modern;
#[cfg(feature = "private-d5")]
mod native;
const INVALID_AUDIO: &str = "Non-finite audio output";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Probe {
    Full,
    VerifyEditor,
}

enum Unit {
    Ladspa(abi::Unit),
    #[cfg(feature = "lv2")]
    Modern(modern::Unit),
    #[cfg(feature = "lv2")]
    Lv2(lv2::Unit),
}
use shoal::latency::{self, Plan};
impl Unit {
    fn initial_latency(&self) -> u32 {
        match self {
            #[cfg(feature = "lv2")]
            Self::Modern(u) => u.latency(),
            _ => latency::UNREPORTED,
        }
    }
    fn latency(&self, port: Option<usize>) -> u32 {
        match self {
            Self::Ladspa(u) => port.map_or(latency::UNREPORTED, |i| u.latency(i)),
            #[cfg(feature = "lv2")]
            Self::Lv2(u) => u.latency(port),
            #[cfg(feature = "lv2")]
            Self::Modern(u) => u.latency(),
        }
    }

    fn new(path: &Path, p: &Instance, plan: &dsp::Rack) -> Result<Self> {
        Self::load(path, p, plan, Probe::Full)
    }

    fn load(path: &Path, p: &Instance, plan: &dsp::Rack, _probe: Probe) -> Result<Self> {
        // A graph instance is connected to private ordinal scratch planes.
        // The descriptor order is fixed by its verified signature.
        let mut local;
        let mut mapped;
        let (p, plan) = if p.inputs.is_empty() && p.outputs.is_empty() {
            local = plan.clone();
            mapped = p.clone();
            let ni = p.plugin.audio(true).count();
            let no = p.plugin.audio(false).count();
            let sample = dsp::Inlet {
                port: dsp::Port {
                    id: dsp::Id(1),
                    label: "Scratch".into(),
                    channel: None,
                },
                gain_db: 0.,
            };
            local.inputs.resize(ni.max(no), sample);
            for (i, b) in local.inputs.iter_mut().enumerate() {
                b.port.id = dsp::Id(i as u128 + 1)
            }
            mapped.inputs = local.inputs[..ni].iter().map(|b| Some(b.port.id)).collect();
            mapped.outputs = local.inputs[..no].iter().map(|b| b.port.id).collect();
            (&mapped, &local)
        } else {
            (p, plan)
        };
        #[cfg(feature = "lv2")]
        if p.plugin.modern() {
            return modern::Unit::new(path, p, plan, _probe).map(Self::Modern);
        }
        if p.plugin.metadata.is_some() {
            #[cfg(feature = "lv2")]
            return lv2::Unit::new(path, p, plan).map(Self::Lv2);
            #[cfg(not(feature = "lv2"))]
            return Err("Rebuild with --features lv2".into());
        }
        abi::Unit::new(path, p, plan).map(Self::Ladspa)
    }
    fn set(&mut self, p: &Instance) {
        match self {
            Self::Ladspa(u) => u.set(p),
            #[cfg(feature = "lv2")]
            Self::Lv2(u) => u.set(p),
            #[cfg(feature = "lv2")]
            Self::Modern(u) => u.set(p),
        }
    }
    fn process(
        &mut self,
        lanes: &mut [Vec<f32>],
        n: usize,
    ) -> std::result::Result<u64, &'static str> {
        match self {
            Self::Ladspa(u) => u.process(lanes, n),
            #[cfg(feature = "lv2")]
            Self::Lv2(u) => u.process(lanes, n),
            #[cfg(feature = "lv2")]
            Self::Modern(u) => u.process(lanes, n),
        }
    }
    fn readings(&mut self, _p: &Instance) -> Result<Controls> {
        match self {
            Self::Ladspa(u) => Ok(u.readings()),
            #[cfg(feature = "lv2")]
            Self::Lv2(u) => u.readings(_p),
            #[cfg(feature = "lv2")]
            Self::Modern(u) => u.readings(_p),
        }
    }
}
use serde_json::{Value, json};
use shoal::{
    dsp::{self, Input, MAX_FRAMES, Output},
    plugins::*,
};
use std::{
    io::{self, BufRead, Read, Write},
    path::Path,
    time::Instant,
};
const LIMIT: usize = 4 * 1024 * 1024;
struct Engine {
    timing: Plan,
    latency: Vec<u32>,
    network: Option<shoal::network::Network>,
    program: Option<shoal::network::Program>,
    control: dsp::Control,
    renderer: dsp::Renderer,
    plan: dsp::Rack,
    processors: Vec<Instance>,
    units: Vec<Unit>,
    generation: u64,
    #[cfg(feature = "service-qa")]
    trace: u64,
    frame: u64,
    block: usize,
    sequence: u64,
}
fn dsp_result<T>(result: std::result::Result<T, dsp::Error>) -> Result<T> {
    result.map_err(|e| format!("{e:?}"))
}
impl Engine {
    fn new(q: &Job) -> Result<Self> {
        Self::load(q, Probe::Full)
    }
    fn load(q: &Job, probe: Probe) -> Result<Self> {
        if q.rate != RATE {
            return Err("Offline plugin studio requires 48 kHz".into());
        }
        if q.plan.returns.is_some() && q.network.is_none() {
            return Err("Independent returns require a graph".into());
        }
        if q.paths.len() != q.processors.len() || q.paths.len() > MAX_INSTANCES {
            return Err("Invalid chain".into());
        }
        let program = q
            .network
            .as_ref()
            .map(|g| g.compile(&q.plan, &q.processors).map(|s| s.allocate()))
            .transpose()?;
        if program.is_none() {
            for p in &q.processors {
                p.validate(&q.plan)?;
            }
        }
        let (control, renderer) = dsp_result(dsp::prepare(&q.plan, RATE))?;
        let units: Vec<Unit> = q
            .processors
            .iter()
            .zip(&q.paths)
            .map(|(p, path)| Unit::load(path, p, &q.plan, probe))
            .collect::<Result<_>>()?;
        let latency = units.iter().map(Unit::initial_latency).collect::<Vec<_>>();
        let timing = Plan::build(&q.plan, q.network.as_ref(), &q.processors, &latency)?;
        Ok(Self {
            timing,
            latency,
            program,
            network: q.network.clone(),
            control,
            renderer,
            plan: q.plan.clone(),
            processors: q.processors.clone(),
            units,
            generation: q.generation,
            #[cfg(feature = "service-qa")]
            trace: 0,
            frame: 0,
            block: 0,
            sequence: 0,
        })
    }
    fn window(&mut self, q: Job) -> Result<Value> {
        if q.rate != RATE
            || q.generation != self.generation
            || q.plan.id != self.plan.id
            || q.plan.inputs.iter().map(|i| i.port.id).ne(self
                .plan
                .inputs
                .iter()
                .map(|i| i.port.id))
            || q.plan.outputs.iter().map(|o| o.port.id).ne(self
                .plan
                .outputs
                .iter()
                .map(|o| o.port.id))
            || q.paths.len() != q.processors.len()
            || self.network.is_some() != q.network.is_some()
            || self.network.is_none() && q.processors.len() != self.units.len()
        {
            return Err("Stale or incompatible plan".into());
        }
        let changed =
            self.plan != q.plan || self.processors != q.processors || self.network != q.network;
        let remap = self.network.is_some()
            && (!q.restart.is_empty()
                || self
                    .processors
                    .iter()
                    .map(|p| p.id)
                    .ne(q.processors.iter().map(|p| p.id)));
        if self.network != q.network || remap {
            let g = q.network.ok_or("Missing graph")?;
            self.program = Some(g.compile(&q.plan, &q.processors)?.allocate());
            self.network = Some(g);
            if remap {
                // Move retained handles only on the owner between windows.
                // No handle is shared with the disposable verification host.
                let mut retained: std::collections::HashMap<_, _> = self
                    .processors
                    .drain(..)
                    .zip(self.units.drain(..))
                    .map(|(p, u)| (p.id, (p, u)))
                    .collect();
                for (p, path) in q.processors.iter().zip(&q.paths) {
                    let u = match retained.remove(&p.id) {
                        Some((old, u)) if !q.restart.contains(&p.id) && old.plugin == p.plugin => u,
                        _ => Unit::new(path, p, &q.plan)?,
                    };
                    self.processors.push(p.clone());
                    self.units.push(u);
                }
            }
        }
        for ((current, new), unit) in self
            .processors
            .iter_mut()
            .zip(q.processors)
            .zip(&mut self.units)
        {
            if self.program.is_some() {
                new.validate_controls()?
            } else {
                new.validate(&q.plan)?
            }
            // The coordinator retires this generation on preset recall.
            current.presets.clone_from(&new.presets);
            current.state.clone_from(&new.state);
            current.controls.clone_from(&new.controls);
            if *current != new {
                return Err("Chain changed without new generation".into());
            }
            unit.set(current);
        }
        if q.plan != self.plan {
            if dsp::same_layout(&self.plan, &q.plan) {
                dsp_result(self.control.retarget(&q.plan))?;
            } else {
                (self.control, self.renderer) = dsp_result(dsp::prepare(&q.plan, RATE))?;
            }
            self.plan = q.plan;
        }
        self.sequence += u64::from(changed);
        let r = &self.plan;
        let ports: Vec<_> = self
            .processors
            .iter()
            .map(|p| latency::control(p, latency::rule(self.network.as_ref(), p.id)))
            .collect();
        if changed || remap {
            self.latency = self.units.iter().map(Unit::initial_latency).collect();
            let mut t = Plan::build(r, self.network.as_ref(), &self.processors, &self.latency)?;
            t.inherit(&mut self.timing);
            self.timing = t;
        }
        let count = r.inputs.len();
        let mut lanes = vec![vec![0.; MAX_FRAMES]; r.returns().len()];
        let mut outputs = vec![vec![0.; MAX_FRAMES]; r.outputs.len()];
        let capture = q.samples.is_some();
        let data = q.samples.unwrap_or_else(|| {
            (0..count)
                .map(|i| {
                    (0..4800)
                        .map(|j| {
                            let x = (self.frame + j) % RATE as u64;
                            (0.08
                                * (std::f64::consts::TAU * (173 + i * 86) as f64 * x as f64
                                    / RATE as f64)
                                    .sin()) as f32
                        })
                        .collect()
                })
                .collect()
        });
        let len = data.first().map_or(4800, Vec::len);
        if !(1..=4800).contains(&len)
            || data.len() != count
            || data
                .iter()
                .any(|v| v.len() != len || v.iter().any(|x| !x.is_finite()))
        {
            return Err("Invalid input block".into());
        }
        let mut wet = vec![Vec::new(); lanes.len()];
        let mut final_audio = vec![Vec::new(); r.outputs.len()];
        let mut pos = 0;
        let mut run_ns = 0u128;
        let mut max_ns = 0u128;
        let mut foreign_ns = 0;
        let mut sizes = Vec::with_capacity(24);
        while pos < len {
            let schedule = [256, 1024, 97, 511, 32, 480];
            let n = (len - pos).min(schedule[self.block % schedule.len()]);
            self.block += 1;
            sizes.push(n);
            if self.program.is_none() {
                for (plane, source) in lanes.iter_mut().zip(&data) {
                    plane[..n].copy_from_slice(&source[pos..pos + n]);
                }
            }
            #[cfg(test)]
            let audit = stats_alloc::Region::new(ALLOC);
            let start = Instant::now();
            foreign_ns += render_block(
                &mut self.timing,
                &mut self.program,
                &mut self.units,
                &mut self.renderer,
                &data,
                pos,
                &mut lanes,
                &mut outputs,
                n,
            )
            .map_err(|(index, reason)| match index {
                Some(i) => {
                    let p = &self.processors[i];
                    if reason == INVALID_AUDIO {
                        let defaults =
                            p.state.is_empty() && p.controls == Instance::defaults(&p.plugin);
                        invalid_audio_message(&p.plugin.name, defaults)
                    } else {
                        format!("{} · {reason}", p.plugin.name)
                    }
                }
                None => reason.to_owned(),
            })?;
            #[cfg(test)]
            assert_eq!(audit.change(), stats_alloc::Stats::default());
            let ns = start.elapsed().as_nanos();
            let mut retime = false;
            for ((u, &port), v) in self.units.iter().zip(&ports).zip(&mut self.latency) {
                #[cfg(feature = "lv2")]
                if let Unit::Modern(effect) = u {
                    effect.offline_tick()?;
                }
                let now = u.latency(port);
                retime |= *v != now;
                *v = now;
            }
            if retime {
                let mut t = Plan::build(r, self.network.as_ref(), &self.processors, &self.latency)?;
                t.inherit(&mut self.timing);
                self.timing = t;
            }
            run_ns += ns;
            max_ns = max_ns.max(ns);
            self.control.collect();
            // QA only. Include every wet and final sample in block order,
            // outside the measured processing region, without exporting PCM.
            #[cfg(feature = "service-qa")]
            {
                self.trace = self.trace.rotate_left(7) ^ (n as u64);
                for plane in lanes.iter().chain(&outputs) {
                    for sample in &plane[..n] {
                        self.trace = self
                            .trace
                            .wrapping_mul(1000003)
                            .wrapping_add(sample.to_bits() as u64);
                    }
                }
            }
            if capture {
                for (v, p) in wet.iter_mut().zip(&lanes) {
                    v.extend_from_slice(&p[..n])
                }
                for (v, p) in final_audio.iter_mut().zip(&outputs) {
                    v.extend_from_slice(&p[..n])
                }
            }
            pos += n;
        }
        self.frame += len as u64;
        if self.control.status().invalid_outputs > 0 {
            return Err("Invalid output arithmetic".into());
        }
        let meters = self
            .control
            .meters()
            .map(|m| json!({"window":m.window,"inputs":m.inputs,"outputs":m.outputs}));
        let readings = self
            .units
            .iter_mut()
            .zip(&self.processors)
            .map(|(u, p)| Ok((p.id.to_string(), u.readings(p)?)))
            .collect::<Result<std::collections::BTreeMap<_, _>>>()?;
        #[allow(unused_mut)]
        let mut result = json!({"timing":self.timing.summary,"settling":self.timing.settling(),"scratch_bytes":self.program.as_ref().map(|p|p.bytes()),"generation":self.generation,"offline":true,"frames":self.frame,"meters":meters,"readings":readings,
            "sequence":self.sequence,"foreign_ns":foreign_ns,"run_ns":run_ns as u64,"max_ns":max_ns as u64,"sizes":sizes,"wet":wet,"output":final_audio});
        #[cfg(feature = "service-qa")]
        {
            result["trace"] = json!(self.trace);
        }
        #[cfg(feature = "lv2")]
        if self.units.iter().any(|u| matches!(u, Unit::Modern(_))) {
            result["display"] = modern::display();
        }
        Ok(result)
    }
}
fn invalid_audio_message(name: &str, defaults: bool) -> String {
    let settings = if defaults {
        "its default settings"
    } else {
        "these settings"
    };
    format!("{name} produced invalid audio at {settings} (NaN or infinity).")
}

#[test]
fn invalid_audio_reports_the_failed_processor_and_settings() {
    assert_eq!(
        invalid_audio_message("EQ", true),
        "EQ produced invalid audio at its default settings (NaN or infinity)."
    );
    assert_eq!(
        invalid_audio_message("Gate", false),
        "Gate produced invalid audio at these settings (NaN or infinity)."
    );
}

// The same borrowed, allocation-free block path for PCM verification and
// supervised processing. Preparation, feedback and collection belong outside.
#[allow(clippy::too_many_arguments)]
fn render_block(
    timing: &mut Plan,
    program: &mut Option<shoal::network::Program>,
    units: &mut [Unit],
    renderer: &mut dsp::Renderer,
    raw: &[Vec<f32>],
    pos: usize,
    lanes: &mut [Vec<f32>],
    outputs: &mut [Vec<f32>],
    n: usize,
) -> std::result::Result<u64, (Option<usize>, &'static str)> {
    // Carry only the failing index out of the callback. Graph and mixer
    // errors have no processor, even if earlier plugins ran successfully.
    let mut elapsed = 0;
    if let Some(program) = program {
        let mut failed = None;
        elapsed += program
            .process_into(raw, pos, lanes, n, Some(timing), |i, scratch| {
                units[i]
                    .process(scratch, n)
                    .inspect_err(|_| failed = Some(i))
            })
            .map_err(|reason| (failed, reason))?;
    } else {
        for (i, unit) in units.iter_mut().enumerate() {
            timing.legacy_inputs(i, lanes, n);
            elapsed += unit.process(lanes, n).map_err(|reason| (Some(i), reason))?;
            timing.restore_inputs(i, lanes, n);
        }
    }
    let mut ins = raw.iter().map(|r| Input::Audio(&r[pos..pos + n]));
    let ins: [_; dsp::MAX_PORTS] =
        std::array::from_fn(|_| ins.next().unwrap_or(Input::Disconnected));
    let count = outputs.len();
    let mut planes = outputs.iter_mut();
    let mut outs: [_; dsp::MAX_PORTS] = std::array::from_fn(|_| {
        planes
            .next()
            .map_or(Output::Disconnected, |p| Output::Audio(&mut p[..n]))
    });
    renderer
        .render_returns(
            RATE,
            n,
            true,
            &ins[..raw.len()],
            Some(lanes),
            &mut outs[..count],
            Some(timing),
        )
        .map_err(|_| (None, "Mixer safety stop"))?;
    Ok(elapsed)
}
fn send(v: &Value) -> Result<()> {
    let mut bytes = serde_json::to_vec(v).map_err(|e| e.to_string())?;
    if bytes.len() >= LIMIT {
        return Err("Oversized response".into());
    }
    bytes.push(b'\n');
    let mut out = io::stdout().lock();
    out.write_all(&bytes)
        .and_then(|_| out.flush())
        .map_err(|e| e.to_string())
}
fn run() -> Result<()> {
    if let Ok(parent) = std::env::var("SHOAL_STUDIO_PARENT") {
        use rustix::process::{Signal, getppid, set_parent_process_death_signal};
        set_parent_process_death_signal(Some(Signal::KILL)).map_err(|e| e.to_string())?;
        if !getppid().is_some_and(|pid| pid.as_raw_pid().to_string() == parent) {
            return Err("Coordinator gone".into());
        }
    }
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    #[cfg(feature = "private-d5")]
    if std::env::var_os("SHOAL_D5_CHILD").is_some() {
        std::process::exit(native::worker());
    }
    match args.as_slice() {
        #[cfg(feature = "private-d5")]
        [op, params @ ..] if op == "measure" => measure::run(params),
        #[cfg(feature = "lv2")]
        [op, path] if op == "parse-value" => modern::parse_value(Path::new(path)),
        #[cfg(feature = "lv2")]
        [op, path, hash, uri, scale] if op == "editor" => {
            if modern::path(Path::new(path)) {
                return modern::editor(Path::new(path), hash, uri, scale);
            }
            lv2::editor::run(Path::new(path), hash, uri, scale)
        }
        #[cfg(feature = "lv2")]
        [op, path, hash] if op == "probe" && modern::path(Path::new(path)) => {
            send(&json!(modern::probe(Path::new(path), hash)?))
        }
        #[cfg(feature = "lv2")]
        [op, path, hash] if op == "probe" && Path::new(path).is_dir() => {
            send(&json!(lv2::probe(Path::new(path), hash)?))
        }
        #[cfg(feature = "lv2")]
        [op, path] if op == "inspect-lv2" => {
            let p = Path::new(path);
            send(&json!(lv2::probe(p, &bundle_hash(p)?)?))
        }
        [op, path, hash] if op == "probe" => send(&json!(abi::probe(Path::new(path), hash)?)),
        [op] if op == "render" || op == "prepare" || op == "verify-editor" => {
            let mut state = None;
            let mut input = io::stdin().lock();
            loop {
                let mut line = vec![];
                if input
                    .by_ref()
                    .take(LIMIT as _)
                    .read_until(b'\n', &mut line)
                    .map_err(|e| e.to_string())?
                    == 0
                {
                    return Ok(());
                }
                if line.last() != Some(&b'\n') {
                    return Err("Oversized request".into());
                }
                let job: Job = serde_json::from_slice(&line).map_err(|e| e.to_string())?;
                if op == "verify-editor" {
                    // Restore the original editor bytes once in a fresh process.
                    // Only prepare needs to capture and test a second representation.
                    let probe = if std::env::var_os("SHOAL_FULL_VST3_PROBE").is_some() {
                        Probe::Full
                    } else {
                        Probe::VerifyEditor
                    };
                    let start = Instant::now();
                    let mut verifier = Engine::load(&job, probe)?;
                    patch_timing("restore-and-prepare", start);
                    let start = Instant::now();
                    verifier.window(job)?;
                    patch_timing("render", start);
                    return send(&json!({"states":{}}));
                }
                if state.is_none() {
                    state = Some(Engine::new(&job)?);
                }
                let engine = state.as_mut().unwrap();
                #[cfg(feature = "lv2")]
                let restore = (op == "prepare").then(|| Job {
                    restart: vec![],
                    network: job.network.clone(),
                    plan: job.plan.clone(),
                    processors: job.processors.clone(),
                    generation: job.generation,
                    rate: job.rate,
                    paths: job.paths.clone(),
                    samples: None,
                });
                let frame = engine.window(job)?;
                #[cfg(feature = "lv2")]
                if let Some(mut verify) = restore {
                    let mut states = std::collections::BTreeMap::new();
                    for (unit, p) in engine.units.iter().zip(&mut verify.processors) {
                        if let Unit::Modern(unit) = unit {
                            p.state = unit.capture()?;
                            states.insert(p.id, p.state.clone());
                        } else if let Unit::Lv2(unit) = unit {
                            p.state = unit.capture()?;
                            states.insert(p.id, p.state.clone());
                        }
                    }
                    let captured = states.values().next();
                    let mut second = Engine::new(&verify)?;
                    second
                        .window(verify)
                        .map_err(|e| format!("Restore · {e}"))?;
                    return send(
                        &json!({"states":states,"state":captured,"readings":frame["readings"]}),
                    );
                }
                let frame = {
                    let mut frame = frame;
                    // Optional display data must never push an otherwise valid
                    // studio report over the runner's response limit.
                    if frame.get("display").is_some()
                        && serde_json::to_vec(&frame).map_err(|e| e.to_string())?.len()
                            >= shoal::plugins::RENDER_FEEDBACK
                    {
                        frame.as_object_mut().unwrap().remove("display");
                    }
                    if serde_json::to_vec(&frame).map_err(|e| e.to_string())?.len()
                        >= shoal::plugins::RENDER_FEEDBACK
                    {
                        frame.as_object_mut().unwrap().remove("timing");
                    }
                    frame
                };
                send(&frame)?;
            }
        }
        _ => Err("Internal offline helper".into()),
    }
}
fn main() {
    if let Err(e) = run() {
        let _ = send(&json!({"error":e}));
        std::process::exit(1);
    }
}

// Run explicitly in this disposable test binary with the SDK example installed.
// stats_alloc sees the Rust global allocator only, never foreign malloc calls.
#[cfg(test)]
#[global_allocator]
static ALLOC: &stats_alloc::StatsAlloc<std::alloc::System> = &stats_alloc::INSTRUMENTED_SYSTEM;

#[test]
#[ignore = "requires the real LADSPA SDK amplifier"]
fn offline_blocks() {
    let path = Path::new("/usr/lib/ladspa/amp.so");
    let hash = fingerprint(&mut std::fs::File::open(path).unwrap()).unwrap();
    let plugin = abi::probe(path, &hash)
        .unwrap()
        .into_iter()
        .find(|d| d.label == "amp_mono")
        .unwrap();
    let mut plan: dsp::Rack = serde_json::from_value(
        serde_json::from_str::<Value>(include_str!("../../tests/m3/sessions/studio.json")).unwrap()
            ["racks"][0]["plan"]
            .clone(),
    )
    .unwrap();
    let lane = plan.inputs[0].port.id;
    plan.inputs[0].gain_db = 0.;
    let strip = &mut plan.outputs[0];
    strip.trim_db = 0.;
    strip.mute = false;
    strip.dry_input = Some(lane);
    let instance = Instance {
        state: Default::default(),
        presets: Default::default(),
        id: dsp::Id(55),
        plugin,
        inputs: vec![Some(lane)],
        outputs: vec![lane],
        controls: [("p0".to_owned(), 2.)].into(),
    };
    let mut job = Job {
        restart: vec![],
        network: None,
        plan,
        processors: vec![instance],
        paths: vec![path.to_owned()],
        generation: 1,
        rate: RATE,
        samples: None,
    };
    let mut engine = Engine::new(&job).unwrap();
    for (i, want) in [0.25, 0.375, 0.125, 0.].into_iter().enumerate() {
        if i == 1 {
            job.processors[0].set("p0", 3.).unwrap()
        }
        if i == 2 {
            job.plan.outputs[0].bypass = true
        }
        if i == 3 {
            job.plan.outputs[0].mute = true
        }
        for _ in 0..25 {
            let mut q: Job = serde_json::from_value(json!(job)).unwrap();
            q.samples = Some(vec![vec![0.125; 4800]]);
            let result = engine.window(q).unwrap();
            assert_eq!(result["wet"][0][4799], if i == 0 { 0.25 } else { 0.375 });
            assert_eq!(result["output"][0][4799], want);
        }
    }
    assert_eq!(engine.frame, 480000);
    println!("{} audited plugin + mixer blocks", engine.block);
    #[cfg(feature = "lv2")]
    if let Some(path) = std::env::var_os("RN_LV2") {
        let path = std::path::PathBuf::from(path);
        let plugin = lv2::probe(&path, &bundle_hash(&path).unwrap())
            .unwrap()
            .remove(0);
        let mut p = job.processors[0].clone();
        p.id = dsp::Id(56);
        p.controls = Instance::defaults(&plugin);
        p.plugin = plugin;
        job.processors.push(p);
        job.paths.push(path);
        let mut engine = Engine::new(&job).unwrap();
        for _ in 0..100 {
            engine
                .window(serde_json::from_value(json!(job)).unwrap())
                .unwrap();
        }
        assert!(engine.block >= 1200);
        println!("{} audited mixed blocks", engine.block);
        let mut g = shoal::network::Network::migrate(&job.plan, &mut job.processors).unwrap();
        let mut id = 100;
        let mut fresh = || {
            id += 1;
            Ok(dsp::Id(id))
        };
        for _ in 0..4 {
            g.group(
                &g.nodes.iter().map(|n| n.id).collect(),
                "Nested".into(),
                true,
                &mut fresh,
            )
            .unwrap();
        }
        let start = Instant::now();
        let program = g.compile(&job.plan, &job.processors).unwrap().allocate();
        println!(
            "compile and allocate {:?}, scratch {} bytes",
            start.elapsed(),
            program.bytes()
        );
        drop(program);
        job.network = Some(g);
        let mut nested = Engine::new(&job).unwrap();
        let mut total = 0;
        let mut foreign = 0;
        let mut peak = 0;
        for _ in 0..100 {
            let report = nested
                .window(serde_json::from_value(json!(job)).unwrap())
                .unwrap();
            total += report["run_ns"].as_u64().unwrap();
            foreign += report["foreign_ns"].as_u64().unwrap();
            peak = peak.max(report["max_ns"].as_u64().unwrap());
        }
        assert!(nested.block >= 1200);
        println!(
            "{} nested blocks, total {total} ns, foreign {foreign} ns, peak {peak} ns",
            nested.block
        );
    }
}
