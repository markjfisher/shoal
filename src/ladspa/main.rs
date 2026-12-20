//! Disposable, pipe-only LADSPA host. No graph or session access.
mod abi;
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
    control: dsp::Control,
    renderer: dsp::Renderer,
    plan: dsp::Rack,
    processors: Vec<Instance>,
    units: Vec<abi::Unit>,
    generation: u64,
    frame: u64,
    block: usize,
    sequence: u64,
}
fn dsp_result<T>(result: std::result::Result<T, dsp::Error>) -> Result<T> {
    result.map_err(|e| format!("{e:?}"))
}
impl Engine {
    fn new(q: &Job) -> Result<Self> {
        if q.rate != RATE {
            return Err("Offline plugin studio requires 48 kHz".into());
        }
        if q.paths.len() != q.processors.len() || q.paths.len() > MAX_INSTANCES {
            return Err("Invalid chain".into());
        }
        let (control, renderer) = dsp_result(dsp::prepare(&q.plan, RATE))?;
        let units = q
            .processors
            .iter()
            .zip(&q.paths)
            .map(|(p, path)| abi::Unit::new(path, p, &q.plan))
            .collect::<Result<_>>()?;
        Ok(Self {
            control,
            renderer,
            plan: q.plan.clone(),
            processors: q.processors.clone(),
            units,
            generation: q.generation,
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
            || q.processors.len() != self.units.len()
        {
            return Err("Stale or incompatible plan".into());
        }
        let changed = self.plan != q.plan || self.processors != q.processors;
        for ((current, new), unit) in self
            .processors
            .iter_mut()
            .zip(q.processors)
            .zip(&mut self.units)
        {
            new.validate(&q.plan)?;
            current.controls.clone_from(&new.controls);
            if *current != new {
                return Err("Chain changed without new generation".into());
            }
            unit.set(current);
        }
        if q.plan != self.plan {
            dsp_result(self.control.replace(&q.plan))?;
            self.plan = q.plan;
        }
        self.sequence += u64::from(changed);
        let r = &self.plan;
        let count = r.inputs.len();
        let mut lanes = vec![vec![0.; MAX_FRAMES]; count];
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
        let len = data.first().map_or(0, Vec::len);
        if !(1..=4800).contains(&len)
            || data.len() != count
            || data
                .iter()
                .any(|v| v.len() != len || v.iter().any(|x| !x.is_finite()))
        {
            return Err("Invalid input block".into());
        }
        let mut wet = vec![Vec::new(); count];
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
            for (plane, source) in lanes.iter_mut().zip(&data) {
                plane[..n].copy_from_slice(&source[pos..pos + n]);
            }
            #[cfg(test)]
            let audit = stats_alloc::Region::new(ALLOC);
            let start = Instant::now();
            for unit in &mut self.units {
                foreign_ns += unit.process(&mut lanes, n)?;
            }

            let mut ins = data
                .iter()
                .zip(&lanes)
                .map(|(raw, processed)| Input::Processed(&raw[pos..pos + n], &processed[..n]));
            let ins: [_; dsp::MAX_PORTS] =
                std::array::from_fn(|_| ins.next().unwrap_or(Input::Disconnected));
            let mut planes = outputs.iter_mut();
            let mut outs: [_; dsp::MAX_PORTS] = std::array::from_fn(|_| {
                planes
                    .next()
                    .map_or(Output::Disconnected, |p| Output::Audio(&mut p[..n]))
            });
            dsp_result(self.renderer.render(
                RATE,
                n,
                true,
                &ins[..count],
                &mut outs[..r.outputs.len()],
            ))?;
            #[cfg(test)]
            assert_eq!(audit.change(), stats_alloc::Stats::default());
            let ns = start.elapsed().as_nanos();
            run_ns += ns;
            max_ns = max_ns.max(ns);
            self.control.collect();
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
            .iter()
            .zip(&self.processors)
            .map(|(u, p)| (p.id.to_string(), u.readings()))
            .collect::<std::collections::BTreeMap<_, _>>();
        Ok(
            json!({"generation":self.generation,"offline":true,"frames":self.frame,"meters":meters,"readings":readings,
            "sequence":self.sequence,"foreign_ns":foreign_ns,"run_ns":run_ns as u64,"max_ns":max_ns as u64,"sizes":sizes,"wet":wet,"output":final_audio}),
        )
    }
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
    match args.as_slice() {
        [op, path, hash] if op == "probe" => send(&json!(abi::probe(Path::new(path), hash)?)),
        [op] if op == "render" => {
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
                if state.is_none() {
                    state = Some(Engine::new(&job)?);
                }
                send(&state.as_mut().unwrap().window(job)?)?;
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
        id: dsp::Id(55),
        plugin,
        inputs: vec![Some(lane)],
        outputs: vec![lane],
        controls: [("p0".to_owned(), 2.)].into(),
    };
    let mut job = Job {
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
    println!("{} audited plugin + mixer blocks", engine.block)
}
