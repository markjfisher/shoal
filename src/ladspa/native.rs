//! Supervised native processing. The PipeWire data thread has exclusive access to
//! Audio from publication to filter destruction. Control owns all destructors.
mod live;
mod timing;
use super::*;
use rtrb::{Consumer, Producer, RingBuffer};
use shoal::plugins::diagnostic::{Channel, Request, Scalar};
use std::{
    ffi::{CString, c_char},
    os::unix::net::UnixStream,
    sync::{
        Arc,
        atomic::{AtomicPtr, AtomicU64, Ordering::*},
    },
};
use timing::{Cycle, Progress};

unsafe extern "C" {
    fn d5_worker(argc: i32, argv: *mut *mut c_char, handles: *mut std::ffi::c_void) -> i32;
}
pub fn worker() -> i32 {
    // Never let a plugin's stderr share the command channel.
    let stderr = std::io::stderr();
    let Ok(fd) = std::os::fd::AsFd::as_fd(&stderr).try_clone_to_owned() else {
        return 2;
    };
    let Ok(null) = std::fs::File::options().write(true).open("/dev/null") else {
        return 2;
    };
    if rustix::stdio::dup2_stderr(null).is_err() {
        return 2;
    }
    let channel = Channel::new(UnixStream::from(fd));
    let Ok(channel) = channel else { return 2 };
    let mut handles = Handles {
        control: Box::into_raw(Box::new(Control {
            channel,
            owner: None,
        })),
        audio: std::ptr::null_mut(),
    };
    let args = std::env::args()
        .map(|s| CString::new(s).unwrap())
        .collect::<Vec<_>>();
    let mut ptrs = args
        .iter()
        .map(|s| s.as_ptr().cast_mut())
        .collect::<Vec<_>>();
    ptrs.push(std::ptr::null_mut());
    // SAFETY: argument storage lives through loop shutdown.
    let result = unsafe {
        d5_worker(
            args.len() as i32,
            ptrs.as_mut_ptr(),
            std::ptr::from_mut(&mut handles).cast(),
        )
    };
    if result == 0 {
        finish(handles);
    }
    result
}
#[repr(C)]
struct Block {
    inputs: [[f32; MAX_FRAMES]; 64],
    outputs: [[f32; MAX_FRAMES]; 64],
}
#[derive(Default)]
struct Stats {
    // Zero while a new schedule or mixer packet is being published.
    // masks() commits the nonzero request after the packet is visible.
    requested: AtomicU64,
    dropped: AtomicU64,
    max_ns: AtomicU64,
    late: AtomicU64,
    foreign: AtomicU64,
    inputs: AtomicU64,
    outputs: AtomicU64,
}
mod alignment;
struct Swap {
    lanes: Vec<Vec<f32>>,
    timing: alignment::Active,
    // Empty destination capacity, new instances and a bounded move list are
    // prepared together. Old handles travel back in the retired schedule.
    units: Vec<Unit>,
    prepared: Vec<Unit>,
    moves: Vec<Option<usize>>,
    renderer: Option<dsp::Renderer>,
    program: Option<shoal::network::Program>,
    processors: Vec<Instance>,
    sequence: u64,
}
// A suspended rack has no consumer callbacks. Either control reclaims an
// unconsumed update or audio takes it, never both. Only control allocates
// and frees boxes. Audio returns the old schedule via the retirement ring.
#[derive(Default)]
struct Pending(AtomicPtr<Swap>);
impl Pending {
    fn is_empty(&self) -> bool {
        self.0.load(Acquire).is_null()
    }
    fn take(&self) -> Option<Box<Swap>> {
        if self.is_empty() {
            return None;
        }
        let ptr = self.0.swap(std::ptr::null_mut(), AcqRel);
        // SAFETY: publish transfers a unique Box. The exchange removes
        // ownership atomically, with no references retained by the sender.
        (!ptr.is_null()).then(|| unsafe { Box::from_raw(ptr) })
    }
    fn publish(&self, update: Swap) {
        // Single publisher always claims the previous slot before publishing.
        debug_assert!(self.0.load(Acquire).is_null());
        self.0.store(Box::into_raw(Box::new(update)), Release);
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
        drop(self.take());
    }
}
struct Audio {
    renderer: dsp::Renderer,
    active: Swap,
    next: Arc<Pending>,
    retired: Producer<Box<Swap>>,
    raw: Vec<Vec<f32>>,

    outs: Vec<Vec<f32>>,
    progress: Progress,
    reports: Producer<Progress>,
    stats: Arc<Stats>,
}
struct Owner {
    trial: live::Trial,
    timing: alignment::Publisher,
    control: dsp::Control,
    request: Request,
    next: Arc<Pending>,
    base: Option<Job>,
    retired: Consumer<Box<Swap>>,
    stats: Arc<Stats>,
    target: u64,
    mixer: bool,
    reports: Consumer<Progress>,
    latest: Progress,
    applied: u64,
    applied_at: Option<u64>,
}
impl Owner {
    fn prepare(r: Request) -> Result<(Self, Audio)> {
        let e = Engine::new(&r.job)?;
        let next = Arc::new(Pending::default());
        let (back, collect) = RingBuffer::new(1);
        let stats = Arc::new(Stats::default());
        let (timing, active) = alignment::pair(&r.job, e.timing, e.latency);
        let schedule = Swap {
            lanes: vec![vec![0.; MAX_FRAMES]; e.plan.returns().len()],
            timing: active,
            units: e.units,
            prepared: vec![],
            moves: vec![],
            renderer: None,
            program: e.program,
            processors: e.processors,
            sequence: r.sequence,
        };
        let raw = vec![vec![0.; MAX_FRAMES]; e.plan.inputs.len()];
        let (reports, reader) = RingBuffer::new(128);
        let a = Audio {
            renderer: e.renderer,

            active: schedule,
            next: next.clone(),
            retired: back,

            raw,
            outs: vec![vec![0.; MAX_FRAMES]; e.plan.outputs.len()],
            progress: Progress::default(),
            reports,
            stats: stats.clone(),
        };
        let o = Self {
            trial: live::Trial {
                enabled: std::env::var("SHOAL_LIVE_PATCH").as_deref() == Ok("1"),
                ..Default::default()
            },
            timing,
            control: e.control,
            target: r.sequence,
            mixer: false,
            request: r,
            next,
            base: None,
            retired: collect,
            stats,
            reports: reader,
            latest: Progress::default(),
            applied: 0,
            applied_at: None,
        };
        o.masks();
        Ok((o, a))
    }
    fn masks(&self) {
        self.stats.inputs.store(self.request.inputs, Release);
        self.stats.outputs.store(self.request.outputs, Release);
        // Only a completed block that observed this publication can ack it.
        self.stats.requested.store(self.request.sequence, Release);
    }
    fn change(&mut self, r: Request) -> Result<()> {
        let (q, old) = (&r.job, &self.request.job);
        if q.generation != old.generation
            || r.sequence <= self.request.sequence
            || q.rate != RATE
            || q.paths.len() != q.processors.len()
            || q.paths.len() > MAX_INSTANCES
            || q.plan.id != old.plan.id
            || q.plan.inputs.len() != old.plan.inputs.len()
            || q.plan.outputs.len() != old.plan.outputs.len()
            || (q.plan.returns.is_some() && q.network.is_none())
        {
            return Err("Invalid native publication".into());
        }
        if q.network != old.network
            || q.processors != old.processors
            || q.paths != old.paths
            || !dsp::same_layout(&q.plan, &old.plan)
        {
            let program = q
                .network
                .as_ref()
                .map(|g| g.compile(&q.plan, &q.processors).map(|c| c.allocate()))
                .transpose()?;
            // A superseded schedule never ran. Reuse indices must therefore
            // refer to its original audio-side predecessor, even after many edits.
            if !r.idle && !self.next.is_empty() {
                return Err("Schedule busy".into());
            }
            let mut superseded = self.next.take();
            // An idle rack can already have editors attached to freshly
            // prepared units that the audio thread has never claimed. Only
            // those moves without a predecessor own a unit, in pop order.
            let mut parked = Vec::new();
            if let Some(s) = &mut superseded {
                parked.extend(
                    s.moves
                        .iter()
                        .enumerate()
                        .filter_map(|(i, m)| m.is_none().then_some(i))
                        .zip(s.prepared.drain(..).rev()),
                );
            }
            if superseded.is_none() {
                self.base = Some(old.clone());
            }
            let base = self.base.as_ref().expect("queued schedule has a base");
            let mut remaining: Vec<_> = (0..base.processors.len()).collect();
            let mut prepared = Vec::new();
            let mut moves = Vec::new();
            for (p, path) in q.processors.iter().zip(&q.paths) {
                if program.is_none() {
                    p.validate(&q.plan)?
                } else {
                    p.validate_controls()?
                }
                let compatible = |job: &Job, i: usize| {
                    let prev = &job.processors[i];
                    prev.id == p.id
                        && prev.plugin == p.plugin
                        && prev.inputs == p.inputs
                        && prev.outputs == p.outputs
                        && job.paths[i] == *path
                        && !q.restart.contains(&p.id)
                };
                let reuse = remaining.iter().position(|&i| {
                    compatible(base, i)
                        && (base.processors[i].state == p.state
                            || (p.plugin.modern() && modern::acknowledge(p)))
                });
                if let Some(i) = reuse {
                    remaining.swap_remove(i);
                } else if p.plugin.modern()
                    && let Some(j) = parked.iter().position(|(i, _)| {
                        compatible(old, *i) && old.processors[*i].state == p.state
                    })
                {
                    prepared.push(parked.swap_remove(j).1);
                } else {
                    prepared.push(Unit::new(path, p, &q.plan)?)
                }
                moves.push(reuse);
            }
            prepared.reverse();
            // When both change, publish both as one schedule, so no block
            // sees a new mixer paired with the previous processor graph.
            let replacement = (q.plan != old.plan
                || superseded.is_some_and(|s| s.renderer.is_some()))
            .then(|| dsp_result(dsp::prepare(&q.plan, RATE)))
            .transpose()?;
            let (control, renderer) = replacement.unzip();
            let values = self.timing.initial(old, q);
            let plan = Plan::build(&q.plan, q.network.as_ref(), &q.processors, &values)?;
            let (timing, active) = alignment::pair(q, plan, values);
            self.timing = timing;
            let swap = Swap {
                lanes: vec![vec![0.; MAX_FRAMES]; q.plan.returns().len()],
                timing: active,
                program,
                processors: q.processors.clone(),
                sequence: r.sequence,
                units: Vec::with_capacity(moves.len()),
                prepared,
                moves,
                renderer,
            };
            self.stats.requested.store(0, Release);
            self.next.publish(swap);
            if let Some(control) = control {
                self.control = control;
            }
            self.target = r.sequence;
            self.mixer = false;
        } else if q.plan != old.plan {
            self.stats.requested.store(0, Release);
            self.target = dsp_result(self.control.retarget(&q.plan))?;
            self.mixer = true;
        }
        self.request = r;
        self.masks();
        Ok(())
    }
    fn feedback(&mut self) -> Result<Value> {
        self.control.collect();
        let (timing, settling) = self.timing.update(&self.request.job)?;
        let s = &self.stats;
        for _ in 0..128 {
            let Ok(report) = self.reports.pop() else {
                break;
            };
            self.latest = report;
        }
        // The callback publishes retirement before its completion report.
        // Drain in this order so applied cannot end the supervisor's grace
        // period before the corresponding plugin teardown.
        while self.retired.pop().is_ok() {}
        let progress = &self.latest;
        let observed = if self.mixer {
            progress.mixer
        } else {
            progress.schedule
        };
        let completed = progress.sequence;
        let status = self.control.status();
        if status.faulted || status.invalid_outputs != 0 {
            return Err("Renderer fault".into());
        }
        if completed == self.request.sequence && observed == self.target {
            self.applied = completed;
            self.applied_at = Some(progress.applied_at);
        }
        let m = self
            .control
            .meters()
            .map(|m| json!({"window":m.window,"inputs":m.inputs,"outputs":m.outputs}));
        Ok(json!({
            "timing":timing,"settling":settling,"version": 2, "source":"private-native", "rate":RATE,
            "generation":self.request.job.generation, "received":self.request.sequence,
            "applied":self.applied, "applied_at":self.applied_at,
            "progress":progress, "first":progress.first, "samples":progress.samples,
            "metadata_lost":s.dropped.load(Acquire),
            "foreign_ns":s.foreign.load(Relaxed), "peak_render_ns":s.max_ns.load(Relaxed),
            "late":s.late.load(Relaxed), "invalid_inputs":status.invalid_inputs,
            "ramping":status.ramping, "meters":m,
            "readings":modern::levels(), "display":modern::display(),
            "queue_peak":status.queue_peak,"retired_peak":status.retired_peak
        }))
    }
}
impl Audio {
    fn run(
        &mut self,
        b: &mut Block,
        cycle: Cycle,
        requested: u64,
        inputs: u64,
        outputs: u64,
    ) -> bool {
        let start = Instant::now();
        let s = &self.stats;
        let n = cycle.duration as usize;
        if s.inputs.load(Acquire) & !inputs != 0 || s.outputs.load(Acquire) & !outputs != 0 {
            return false;
        }
        if !self.retired.is_full()
            && let Some(mut swap) = self.next.take()
        {
            for (index, p) in swap.moves.iter().zip(&swap.processors) {
                let mut unit = match index {
                    Some(i) => self.active.units.swap_remove(*i),
                    None => swap.prepared.pop().expect("validated move list"),
                };
                unit.set(p);
                swap.units.push(unit);
            }
            if let Some(renderer) = swap.renderer.as_mut() {
                std::mem::swap(renderer, &mut self.renderer);
            }
            swap.timing.plan.inherit(&mut self.active.timing.plan);
            std::mem::swap(&mut *swap, &mut self.active);
            // Single producer reserved a slot above. No RT drop even on violation.
            if let Err(e) = self.retired.push(swap) {
                std::mem::forget(e);
                return false;
            }
        }
        for (i, raw) in self.raw.iter_mut().enumerate() {
            raw[..n].copy_from_slice(&b.inputs[i][..n]);
            if self.active.program.is_none() {
                for (x, y) in self.active.lanes[i][..n].iter_mut().zip(raw) {
                    *x = if y.is_finite() { *y } else { 0. };
                }
            }
        }
        self.active.timing.boundary();
        let Ok(cost) = render_block(
            &mut self.active.timing.plan,
            &mut self.active.program,
            &mut self.active.units,
            &mut self.renderer,
            &self.raw,
            0,
            &mut self.active.lanes,
            &mut self.outs,
            n,
        ) else {
            return false;
        };
        self.active.timing.report(&self.active.units);
        let Some(mixer) = self.renderer.diagnostic_sequence() else {
            return false;
        };
        for (out, src) in b.outputs.iter_mut().zip(&self.outs) {
            out[..n].copy_from_slice(&src[..n]);
        }
        let p = &mut self.progress;
        // A control update can reach the renderer during this block. Keep the
        // last coherent acknowledgement until a whole block observes the new
        // request. Sample and clock accounting continue even across a change.
        if requested != 0
            && (requested != p.sequence || p.mixer != mixer || p.schedule != self.active.sequence)
            && s.requested.load(Acquire) == requested
        {
            p.applied_at = p.samples;
            p.sequence = requested;
            p.mixer = mixer;
            p.schedule = self.active.sequence;
        }
        p.observe(cycle);
        s.foreign.fetch_add(cost, Relaxed);
        let elapsed = start.elapsed().as_nanos() as u64;
        s.max_ns.fetch_max(elapsed, Relaxed);
        if elapsed * RATE as u64 >= n as u64 * 1_000_000_000 {
            s.late.fetch_add(1, Relaxed);
        }
        true
    }
}

// Publish only after all dequeued outputs have been returned successfully.
// This is bounded metadata, never an audio queue or proof of downstream receipt.
#[unsafe(no_mangle)]
extern "C" fn d5_complete(a: &mut Audio, queued: u64) {
    a.progress.queued = queued;
    if a.reports.push(a.progress).is_err() {
        a.progress.drops += 1;
        a.stats.dropped.store(a.progress.drops, Release);
    }
}
#[unsafe(no_mangle)]
extern "C" fn d5_render(a: &mut Audio, b: &mut Block, cycle: &Cycle, i: u64, o: u64) -> u32 {
    if !(1..=MAX_FRAMES as u32).contains(&cycle.duration) {
        return 20;
    }
    if a.stats.inputs.load(Acquire) & !i != 0 {
        return 25;
    }
    if a.stats.outputs.load(Acquire) & !o != 0 {
        return 26;
    }
    let requested = a.stats.requested.load(Acquire);
    if !a.run(b, *cycle, requested, i, o) {
        return 27;
    }
    validate_output(&b.outputs[..a.outs.len()], cycle.duration as usize)
}

// A DSP port transports float, including values above nominal full scale.
// Fail the whole block if a sample is invalid or so extreme that even its
// instantaneous power overflows binary32. No per-sample saturation or gain.
fn validate_output(planes: &[[f32; MAX_FRAMES]], n: usize) -> u32 {
    for plane in planes {
        for &x in &plane[..n] {
            if !x.is_finite() {
                return 29;
            }
            // Compare before squaring to avoid raising a hardware FP exception.
            const POWER_OVERFLOW: f32 = (1_u128 << 64) as f32;
            if x.abs() >= POWER_OVERFLOW {
                return 30;
            }
        }
    }
    0
}
struct Control {
    channel: Channel,
    owner: Option<Owner>,
}
#[repr(C)]
struct Handles {
    control: *mut Control,
    audio: *mut Audio,
}
impl Handles {
    fn tick(&mut self, ni: u32, no: u32) -> Result<()> {
        // SAFETY: only the main loop accesses this allocation.
        modern::tick();
        let c = unsafe { &mut *self.control };
        #[derive(serde::Deserialize)]
        #[serde(untagged)]
        enum Publication {
            Scalar(Scalar),
            Live { live_command: Value },
            Full(Box<Request>),
        }
        let request = match c.channel.receive::<Publication>()? {
            Some(Publication::Scalar(delta)) => {
                Some(delta.expand(&c.owner.as_ref().ok_or("Missing control base")?.request)?)
            }
            Some(Publication::Live { live_command }) => {
                c.owner
                    .as_mut()
                    .filter(|o| o.trial.enabled)
                    .ok_or("Live control unavailable")?
                    .command(live_command);
                None
            }
            Some(Publication::Full(r)) => Some(*r),
            None => None,
        };
        if let Some(r) = request {
            if r.job
                .plan
                .external(false)
                .filter(|p| !r.job.plan.is_midi(p))
                .count()
                != ni as usize
                || r.job
                    .plan
                    .external(true)
                    .filter(|p| !r.job.plan.is_midi(p))
                    .count()
                    != no as usize
            {
                return Err("Port mismatch".into());
            }
            if let Some(owner) = &mut c.owner {
                owner.change(r)?
            } else {
                let (owner, a) = Owner::prepare(r)?;
                c.owner = Some(owner);
                self.audio = Box::into_raw(Box::new(a));
            }
        }
        if let Some(o) = &mut c.owner
            && c.channel.flush()?
        {
            let mut frame = o.feedback()?;
            if o.trial.enabled {
                o.report(&mut frame);
            }
            c.channel.send(&frame)?;
        }
        Ok(())
    }
}
#[unsafe(no_mangle)]
extern "C" fn d5_poll(h: &mut Handles, ni: u32, no: u32) -> bool {
    h.tick(ni, no).is_ok()
}
fn finish(h: Handles) {
    // SAFETY: filter destroyed and data callbacks quiesced, exactly once.
    unsafe {
        if !h.audio.is_null() {
            drop(Box::from_raw(h.audio))
        }
        if !h.control.is_null() {
            drop(Box::from_raw(h.control))
        }
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires tests/d5/prepare.py and the M5 plugin fixtures"]
fn native_pcm() {
    let read = |file: &str| std::fs::read(format!("target/d5/{file}")).unwrap();
    let pcm = |file: &str| {
        read(file)
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_ne_bytes(*b))
            .collect::<Vec<_>>()
    };
    let input = pcm("input.f32");
    for n in [256, 1024] {
        let request = |sequence| Request {
            idle: false,
            sequence,
            inputs: 1,
            outputs: 1,
            job: serde_json::from_slice(&read("job.json")).unwrap(),
        };
        let (mut owner, mut audio) = Owner::prepare(request(1)).unwrap();
        let expected = pcm(&format!("ref{n}.f32"));
        assert_eq!(expected.len(), input.len());
        assert!(expected.iter().any(|x| x.abs() > 0.01));
        let mut b = Block {
            inputs: [[0.; 2048]; 64],
            outputs: [[0.; 2048]; 64],
        };
        let mut stale = request(2);
        stale.job.generation += 1;
        assert!(owner.change(stale).is_err());
        let mut peak = 0f32;
        let mut gain = 1f32;
        for (i, src) in input.chunks_exact(n).enumerate() {
            if (50..150).contains(&i) {
                let mut edit = request((i - 48) as u64);
                // Alternating post-gain and equivalent weighted returns.
                // Every other replacement flattens one nested boundary.
                gain = if i % 2 == 0 { 0.5 } else { 1. };
                edit.job.processors[2]
                    .controls
                    .insert("p0".into(), gain * 1.5);
                if i % 2 == 0 {
                    edit.job.network = Some(serde_json::from_slice(&read("flat.json")).unwrap());
                }
                let g = edit.job.network.as_mut().unwrap();
                g.cables[1].weight = 0.25;
                g.cables[3].weight = 0.5;
                owner.change(edit).unwrap();
                if i == 50 {
                    assert!(owner.change(request(3)).is_err());
                }
            }
            b.inputs[0][..n].copy_from_slice(src);
            let cycle = Cycle {
                driver: if i == 0 { 14 } else { 74 },
                position: if i == 0 {
                    31_227_217_615
                } else if i == 71 {
                    0
                } else {
                    (i * n) as u64
                },
                duration: n as u32,
                flags: match i {
                    51 => 16,
                    101 => 2,
                    _ => 0,
                },
                stream: u32::from(i >= 123),
                nsec: 0,
            };
            let audit = stats_alloc::Region::new(ALLOC);
            assert_eq!(d5_render(&mut audio, &mut b, &cycle, 1, 1), 0);
            d5_complete(&mut audio, 1);
            assert_eq!(audit.change(), stats_alloc::Stats::default());
            for k in 0..n {
                let pos = i * n + k;
                let x = expected[pos] * gain * 0.75 * ((pos + 1).min(240) as f32 / 240.);
                peak = peak.max((x - b.outputs[0][k]).abs());
            }
            owner.feedback().unwrap();
        }
        assert_eq!(owner.applied, 101);
        assert_eq!(owner.applied_at, Some(149 * n as u64));
        assert!(peak <= 1e-5, "{peak}");
        let at = input.len() as u64;
        let bad = Cycle {
            duration: n as u32,
            driver: 79,
            flags: 18,
            ..Default::default()
        };
        assert_eq!(d5_render(&mut audio, &mut b, &bad, 0, 1), 25);
        assert_eq!(d5_render(&mut audio, &mut b, &bad, 1, 0), 26);
        assert_eq!(audio.progress.samples, at);
        assert_eq!(audio.progress.last.driver, 74);
        assert!(!audio.run(&mut b, bad, audio.stats.requested.load(Acquire), 0, 1));
        let t = owner.feedback().unwrap();
        for (k, v) in [
            ("changes", 1),
            ("discontinuities", 1),
            ("xruns", 1),
            ("jumps", 2),
            ("wakes", 1),
            ("drops", 0),
        ] {
            assert_eq!(t["progress"][k], v);
        }
        eprintln!(
            "n={n} frames={} peak={peak} {}",
            input.len(),
            owner.feedback().unwrap()
        );
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires tests/d5/prepare.py and the M5 plugin fixtures"]
fn irregular_handover() {
    let job = std::fs::read("target/d5/job.json").unwrap();
    let request = |sequence| Request {
        idle: false,
        sequence,
        inputs: 1,
        outputs: 1,
        job: serde_json::from_slice(&job).unwrap(),
    };
    let (mut plain, mut baseline) = Owner::prepare(request(1)).unwrap();
    let (mut changed, mut candidate) = Owner::prepare(request(1)).unwrap();
    let addr = candidate.active.units.as_ptr();
    let mut b = Block {
        inputs: [[0.; 2048]; 64],
        outputs: [[0.; 2048]; 64],
    };
    let mut at = 0u64;
    let mut nonzero = false;
    let mut expected = [0.; 2048];
    for index in 0..320 {
        let n = [31, 32, 1, 127, 256, 2048, 511, 1024][index % 8];
        // Start a plan crossfade, then hand over during the ramp.
        if index == 16 {
            for owner in [&mut plain, &mut changed] {
                let mut edit = request(2);
                edit.job.plan.outputs[0].trim_db = -6.;
                owner.change(edit).unwrap();
            }
        }
        for (i, x) in b.inputs[0][..n].iter_mut().enumerate() {
            *x = ((i as u64 + at) as f32 * 0.017).sin() * 0.1;
        }
        let raw = Cycle {
            position: at,
            driver: 14,
            duration: n as u32,
            ..Default::default()
        };
        let event = Cycle {
            driver: if index < 17 { 14 } else { 74 },
            position: if index < 17 { at } else { at + 117 },
            flags: match index {
                1 => 16,
                2 => 2,
                18 => 18,
                _ => 0,
            },
            stream: u32::from(index >= 23),
            ..raw
        };
        let audit = stats_alloc::Region::new(ALLOC);
        assert_eq!(d5_render(&mut baseline, &mut b, &raw, 1, 1), 0);
        d5_complete(&mut baseline, 1);
        expected[..n].copy_from_slice(&b.outputs[0][..n]);
        assert_eq!(d5_render(&mut candidate, &mut b, &event, 1, 1), 0);
        d5_complete(&mut candidate, 1);
        assert_eq!(audit.change(), stats_alloc::Stats::default());
        assert_eq!(b.outputs[0][..n], expected[..n]);
        nonzero |= expected[..n].iter().any(|v| v.abs() > 0.001);
        assert_eq!(candidate.active.units.as_ptr(), addr);
        at += n as u64;
        plain.feedback().unwrap();
        // Exercise metadata backpressure independently of the audio.
        if !(32..200).contains(&index) {
            changed.feedback().unwrap();
        }
    }
    assert!(nonzero);
    assert!(candidate.progress.drops > 0);
    assert_eq!(changed.latest.samples, at);
    assert_eq!(changed.applied, 2);
    assert_eq!(changed.applied_at, plain.applied_at);
    assert_eq!(changed.applied_at, Some(8060));
    eprintln!(
        "{} identical samples, applied {:?}, {} metadata drops",
        at, changed.applied_at, candidate.progress.drops
    );
}

#[test]
fn float_publication_preserves_headroom_and_rejects_invalid_blocks() {
    let mut planes = [[0.; MAX_FRAMES]; 2];
    planes[0][..5].copy_from_slice(&[1., -1., 1.5, -4., 1024.]);
    let original = planes;
    assert_eq!(validate_output(&planes, MAX_FRAMES), 0);
    assert_eq!(planes, original);
    for (x, reason) in [
        (f32::NAN, 29),
        (f32::INFINITY, 29),
        (f32::NEG_INFINITY, 29),
        (f32::MAX, 30),
        (-f32::MAX, 30),
    ] {
        planes[1][MAX_FRAMES - 1] = x;
        assert_eq!(validate_output(&planes, MAX_FRAMES - 1), 0);
        assert_eq!(validate_output(&planes, MAX_FRAMES), reason);
    }
}

#[cfg(test)]
fn simple_request(sequence: u64) -> Request {
    use dsp::{Id, Inlet, Outlet, Port, Rack};
    let port = |n| Port {
        id: Id(n),
        label: n.to_string(),
        channel: None,
    };
    let plan = Rack {
        master: Default::default(),
        returns: None,
        midi: None,
        id: Id(1),
        inputs: vec![Inlet {
            port: port(2),
            gain_db: 0.,
        }],
        stages: vec![],
        outputs: vec![Outlet::muted(port(3))],
    };
    let mut network = shoal::network::Network::migrate(&plan, &mut []).unwrap();
    network.cables[0].weight = 1. / sequence as f32;
    Request {
        idle: true,
        sequence,
        inputs: 0,
        outputs: 0,
        job: Job {
            plan,
            network: Some(network),
            processors: vec![],
            paths: vec![],
            generation: 1,
            rate: RATE,
            samples: None,
            restart: vec![],
        },
    }
}

#[test]
fn overlapping_volume_edit_does_not_retimestamp_an_applied_request() {
    let (mut owner, mut audio) = Owner::prepare(simple_request(1)).unwrap();
    // SAFETY: Block contains only fixed arrays of f32, all zero bits are silence.
    let mut block = unsafe { Box::<Block>::new_zeroed().assume_init() };
    let cycle = Cycle {
        driver: 1,
        duration: 1024,
        ..Default::default()
    };
    assert_eq!(d5_render(&mut audio, &mut block, &cycle, 0, 0), 0);
    d5_complete(&mut audio, 0);
    assert_eq!(owner.feedback().unwrap()["applied"], 1);
    for sequence in 2..=65 {
        // The callback read the old request just before the new trim was queued.
        let started = audio.stats.requested.load(Acquire);
        let mut edit = simple_request(1);
        edit.idle = false;
        edit.sequence = sequence;
        edit.job.plan.outputs[0].trim_db = if sequence % 2 == 0 { -6. } else { 0. };
        owner.change(edit).unwrap();
        // Alternate between entering just before publication and inside it.
        let observed = if sequence % 2 == 0 { started } else { 0 };
        let before = audio.progress.samples;
        assert!(audio.run(&mut block, cycle, observed, 0, 0));
        d5_complete(&mut audio, 0);
        let report = owner.feedback().unwrap();
        assert_eq!(report["samples"], before + 1024);
        assert_eq!(report["received"], sequence);
        assert_eq!(report["applied"], started);
        assert_eq!(report["progress"]["sequence"], started);
        assert_eq!(report["progress"]["applied_at"], report["applied_at"]);
        let next = audio.progress.samples;
        assert_eq!(d5_render(&mut audio, &mut block, &cycle, 0, 0), 0);
        d5_complete(&mut audio, 0);
        let report = owner.feedback().unwrap();
        assert_eq!(report["applied"], sequence);
        assert_eq!(report["applied_at"], next);
    }
}

#[test]
fn idle_rack_applies_latest_edit_on_first_callback() {
    let request = simple_request;
    let (mut owner, mut audio) = Owner::prepare(request(1)).unwrap();
    for i in 2..=12 {
        let mut r = request(i);
        r.job.plan.outputs[0].mute = false;
        owner.change(r).unwrap();
        assert_eq!(owner.feedback().unwrap()["applied"], 0);
    }
    // SAFETY: Block contains only fixed arrays of f32, all zero bits are silence.
    let mut b = unsafe { Box::<Block>::new_zeroed().assume_init() };
    let cycle = Cycle {
        driver: 1,
        duration: 1024,
        ..Default::default()
    };
    assert_eq!(d5_render(&mut audio, &mut b, &cycle, 0, 0), 0);
    d5_complete(&mut audio, 0);
    assert_eq!(audio.active.sequence, 12);
    assert_eq!(owner.feedback().unwrap()["applied"], 12);
}

// Real-module smoke check in the disposable helper only. No discovery of the
// user's library, service connection, output device or display is required.
#[test]
#[ignore = "set SHOAL_EFFECT_FIXTURES to a directory containing ZamComp.vst3, ZamCompX2.vst3 and MVerb.clap"]
fn effect_handover() {
    let dir = std::path::PathBuf::from(std::env::var_os("SHOAL_EFFECT_FIXTURES").unwrap());
    for (file, width, control, x) in [
        ("ZamComp.vst3", 1, "Makeup", 0.4),
        ("ZamCompX2.vst3", 2, "Makeup", 0.4),
        ("MVerb.clap", 2, "Mix", 0.),
    ] {
        let path = dir.join(file);
        let hash = if path.is_dir() {
            bundle_hash(&path).unwrap()
        } else {
            fingerprint(&mut std::fs::File::open(&path).unwrap()).unwrap()
        };
        assert!(modern::probe(&path, &"0".repeat(64)).is_err());
        let d = modern::probe(&path, &hash).unwrap().remove(0);
        assert_eq!(d.audio(false).count(), width);
        assert_eq!(d.metadata.as_ref().unwrap().editor, Some(true));
        let key = d.key(d.ports.iter().position(|b| b.name == control).unwrap());
        let racks: Value =
            serde_json::from_str(include_str!("../../tests/m3/sessions/studio.json")).unwrap();
        let plan: dsp::Rack = serde_json::from_value(
            racks["racks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["plan"]["inputs"].as_array().unwrap().len() == width)
                .unwrap()["plan"]
                .clone(),
        )
        .unwrap();
        let lanes: Vec<_> = plan.inputs.iter().map(|i| i.port.id).collect();
        let mut p = Instance {
            id: dsp::Id(55),
            state: State::new(),
            presets: Default::default(),
            inputs: (0..d.audio(true).count())
                .map(|i| lanes.get(i).copied())
                .collect(),
            outputs: lanes,
            controls: Instance::defaults(&d),
            plugin: d,
        };
        let Unit::Modern(first) = Unit::new(&path, &p, &plan).unwrap() else {
            panic!()
        };
        if file == "ZamComp.vst3" {
            for (name, text, expected) in [
                ("Attack", "5", 4.9 / 99.9),
                ("Ratio", "10", 9. / 19.),
                ("Threshold", "-30", 0.625),
            ] {
                let i = p.plugin.ports.iter().position(|b| b.name == name).unwrap();
                assert!((first.parse(&p, i, text).unwrap() - expected).abs() < 1e-5);
                assert!(first.parse(&p, i, "invalid").is_err());
                assert!(first.parse(&p, i, "-1000").is_err());
            }
        }
        p.state = first.capture().unwrap();
        assert!(!p.state.is_empty());
        p.presets.insert(
            "Original".into(),
            Snapshot {
                state: p.state.clone(),
                controls: p.controls.clone(),
            },
        );
        let portable = serde_json::to_vec(&p).unwrap();
        let mut copy: Instance = serde_json::from_slice(&portable).unwrap();
        copy.validate_controls().unwrap();
        assert_eq!(p, copy);
        copy.state.values_mut().next().unwrap().value = json!("0001");
        assert!(copy.validate_controls().is_err());
        let request = |sequence, p: Instance| Request {
            idle: false,
            sequence,
            inputs: 0,
            outputs: 0,
            job: Job {
                generation: 1,
                network: None,
                rate: RATE,
                restart: vec![],
                plan: plan.clone(),
                paths: vec![path.clone()],
                processors: vec![p],
                samples: None,
            },
        };
        let (mut owner, mut audio) = Owner::prepare(request(1, p.clone())).unwrap();
        // SAFETY: Block contains only arrays of f32.
        let mut b = unsafe { Box::<Block>::new_zeroed().assume_init() };
        for (i, lane) in b.inputs[..width].iter_mut().enumerate() {
            for (j, s) in lane.iter_mut().enumerate() {
                *s = (0.08 * j as f32).sin() * 0.05 * (i + 1) as f32;
            }
        }
        let cycle = Cycle {
            driver: 1,
            duration: 512,
            ..Default::default()
        };
        let mut render = |audio: &mut Audio| {
            let audit = stats_alloc::Region::new(ALLOC);
            assert_eq!(d5_render(audio, &mut b, &cycle, 0, 0), 0);
            d5_complete(audio, 0);
            assert_eq!(audit.change(), stats_alloc::Stats::default());
            audio.active.lanes[0][..512]
                .iter()
                .map(|x| x.abs())
                .sum::<f32>()
        };
        let before = render(&mut audio);
        assert!(before > 0.);
        owner.feedback().unwrap();
        p.set(&key, x).unwrap();
        owner.change(request(2, p.clone())).unwrap();
        let swap = owner.next.take().unwrap();
        assert!(swap.prepared.is_empty());
        assert_eq!(swap.moves, vec![Some(0)]);
        owner.next.publish(*swap);
        let after = render(&mut audio);
        assert!((before - after).abs() > 0.01, "{file} {before} {after}");
        let frame = owner.feedback().unwrap();
        assert_eq!(frame["applied"], 2);
        let labels = &frame["display"][p.id.to_string()];
        assert_eq!(labels[&key][0].as_f64().unwrap() as f32, x);
        assert!(!labels[&key][1].as_str().unwrap().is_empty());
        if file == "ZamComp.vst3" {
            assert!(labels["param-3"][1].as_str().unwrap().ends_with("ms"));
            assert!(labels["param-7"][1].as_str().unwrap().ends_with("dB"));
        }
        assert_ne!(p.controls, p.presets["Original"].controls);
        assert_eq!(p.state, p.presets["Original"].state);
    }
}
