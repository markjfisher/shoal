//! Private diagnostic only. The PipeWire data thread has exclusive access to
//! Audio from publication to filter destruction. Control owns all destructors.
use super::*;
use rtrb::{Consumer, Producer, RingBuffer};
use shoal::plugins::diagnostic::{Channel, Request};
use std::{
    ffi::{CString, c_char},
    os::{fd::FromRawFd, unix::net::UnixStream},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::*},
    },
};

unsafe extern "C" {
    fn d5_worker(argc: i32, argv: *mut *mut c_char) -> i32;
}
pub fn worker() -> i32 {
    let args = std::env::args()
        .map(|s| CString::new(s).unwrap())
        .collect::<Vec<_>>();
    let mut ptrs = args
        .iter()
        .map(|s| s.as_ptr().cast_mut())
        .collect::<Vec<_>>();
    ptrs.push(std::ptr::null_mut());
    // SAFETY: argument storage lives through loop shutdown.
    unsafe { d5_worker(args.len() as i32, ptrs.as_mut_ptr()) }
}
#[repr(C)]
struct Block {
    inputs: [[f32; MAX_FRAMES]; 64],
    outputs: [[f32; MAX_FRAMES]; 64],
}
#[derive(Default)]
struct Stats {
    until: AtomicU64,
    first: AtomicU64,
    samples: AtomicU64,
    max_ns: AtomicU64,
    late: AtomicU64,
    foreign: AtomicU64,
    mixer: AtomicU64,
    schedule: AtomicU64,
    inputs: AtomicU64,
    outputs: AtomicU64,
}
struct Swap {
    program: Option<shoal::network::Program>,
    processors: Vec<Instance>,
    sequence: u64,
}
struct Audio {
    renderer: dsp::Renderer,
    units: Vec<Unit>,
    active: Swap,
    next: Consumer<Swap>,
    retired: Producer<Swap>,
    raw: Vec<Vec<f32>>,
    lanes: Vec<Vec<f32>>,
    outs: Vec<Vec<f32>>,
    position: Option<u64>,
    stats: Arc<Stats>,
}
struct Owner {
    control: dsp::Control,
    request: Request,
    next: Producer<Swap>,
    retired: Consumer<Swap>,
    stats: Arc<Stats>,
    target: u64,
    mixer: bool,
    applied: u64,
}
impl Owner {
    fn prepare(r: Request) -> Result<(Self, Audio)> {
        let e = Engine::new(&r.job)?;
        let (tx, rx) = RingBuffer::new(1);
        let (back, collect) = RingBuffer::new(1);
        let stats = Arc::new(Stats::default());
        let schedule = Swap {
            program: e.program,
            processors: e.processors,
            sequence: r.sequence,
        };
        let raw = vec![vec![0.; MAX_FRAMES]; e.plan.inputs.len()];
        let a = Audio {
            renderer: e.renderer,
            units: e.units,
            active: schedule,
            next: rx,
            retired: back,
            lanes: raw.clone(),
            raw,
            outs: vec![vec![0.; MAX_FRAMES]; e.plan.outputs.len()],
            position: None,
            stats: stats.clone(),
        };
        let o = Self {
            control: e.control,
            target: r.sequence,
            mixer: false,
            request: r,
            next: tx,
            retired: collect,
            stats,
            applied: 0,
        };
        o.masks();
        Ok((o, a))
    }
    fn masks(&self) {
        self.stats.inputs.store(self.request.inputs, Release);
        self.stats.outputs.store(self.request.outputs, Release);
    }
    fn change(&mut self, r: Request) -> Result<()> {
        let (q, old) = (&r.job, &self.request.job);
        if q.generation != old.generation
            || r.sequence <= self.request.sequence
            || q.rate != RATE
            || q.paths != old.paths
            || !diagnostic::compatible(&old.processors, &q.processors)
            || q.network.is_some() != old.network.is_some()
        {
            return Err("Stale or incompatible diagnostic update".into());
        }
        if q.network != old.network || q.processors != old.processors {
            if q.plan != old.plan {
                return Err("Separate mixer and processor edits required".into());
            }
            for p in &q.processors {
                p.validate_controls()?;
            }
            let program = q
                .network
                .as_ref()
                .map(|g| g.compile(&q.plan, &q.processors).map(|c| c.allocate()))
                .transpose()?;
            self.next
                .push(Swap {
                    program,
                    processors: q.processors.clone(),
                    sequence: r.sequence,
                })
                .map_err(|_| "Schedule busy")?;
            self.target = r.sequence;
            self.mixer = false;
        } else if q.plan != old.plan {
            self.target = dsp_result(self.control.replace(&q.plan))?;
            self.mixer = true;
        }
        self.request = r;
        self.masks();
        Ok(())
    }
    fn feedback(&mut self) -> Result<Value> {
        self.control.collect();
        while self.retired.pop().is_ok() {}
        let s = &self.stats;
        let observed = if self.mixer { &s.mixer } else { &s.schedule };
        let status = self.control.status();
        if status.faulted || status.invalid_outputs != 0 {
            return Err("Renderer fault".into());
        }
        if observed.load(Acquire) == self.target {
            self.applied = self.request.sequence;
        }
        let m = self
            .control
            .meters()
            .map(|m| json!({"window":m.window,"inputs":m.inputs,"outputs":m.outputs}));
        Ok(
            json!({"source":"private-native","generation":self.request.job.generation,"received":self.request.sequence,"applied":self.applied,
            "first":s.first.load(Acquire),"until":s.until.load(Acquire),"samples":s.samples.load(Acquire),"foreign_ns":s.foreign.load(Relaxed),
            "peak_render_ns":s.max_ns.load(Relaxed),"late":s.late.load(Relaxed),"invalid_inputs":status.invalid_inputs,
            "ramping":status.ramping,"meters":m,"queue_peak":status.queue_peak,"retired_peak":status.retired_peak}),
        )
    }
}
impl Audio {
    fn run(&mut self, b: &mut Block, at: u64, n: usize, inputs: u64, outputs: u64) -> bool {
        let start = Instant::now();
        let s = &self.stats;
        if self.position.is_some_and(|p| p != at)
            || s.inputs.load(Acquire) & !inputs != 0
            || s.outputs.load(Acquire) & !outputs != 0
        {
            return false;
        }
        if !self.retired.is_full()
            && let Ok(mut swap) = self.next.pop()
        {
            std::mem::swap(&mut swap, &mut self.active);
            for (u, p) in self.units.iter_mut().zip(&self.active.processors) {
                u.set(p)
            }
            // Single producer reserved a slot above. No RT drop even on violation.
            if let Err(e) = self.retired.push(swap) {
                std::mem::forget(e);
                return false;
            }
        }
        for (i, (raw, wet)) in self.raw.iter_mut().zip(&mut self.lanes).enumerate() {
            raw[..n].copy_from_slice(&b.inputs[i][..n]);
            for (x, y) in wet[..n].iter_mut().zip(raw) {
                *x = if y.is_finite() { *y } else { 0. };
            }
        }
        let Ok(cost) = render_block(
            &mut self.active.program,
            &mut self.units,
            &mut self.renderer,
            &self.raw,
            0,
            &mut self.lanes,
            &mut self.outs,
            n,
        ) else {
            return false;
        };
        for (out, src) in b.outputs.iter_mut().zip(&self.outs) {
            out[..n].copy_from_slice(&src[..n]);
        }
        if self.position.is_none() {
            s.first.store(at, Release);
        }
        let until = at + n as u64;
        self.position = Some(until);
        s.until.store(until, Release);
        s.samples.fetch_add(n as u64, Relaxed);
        s.foreign.fetch_add(cost, Relaxed);
        let elapsed = start.elapsed().as_nanos() as u64;
        s.max_ns.fetch_max(elapsed, Relaxed);
        if elapsed * RATE as u64 >= n as u64 * 1_000_000_000 {
            s.late.fetch_add(1, Relaxed);
        }
        s.mixer.store(self.renderer.applied(), Release);
        s.schedule.store(self.active.sequence, Release);
        true
    }
}
#[unsafe(no_mangle)]
extern "C" fn d5_render(a: &mut Audio, b: &mut Block, at: u64, n: u32, i: u64, o: u64) -> bool {
    a.run(b, at, n as usize, i, o)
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
        if self.control.is_null() {
            // SAFETY: supervisor reserves fd 2 as a private duplex channel.
            let socket = unsafe { UnixStream::from_raw_fd(2) };
            self.control = Box::into_raw(Box::new(Control {
                channel: Channel::new(socket)?,
                owner: None,
            }));
        }
        // SAFETY: only the main loop accesses this allocation.
        let c = unsafe { &mut *self.control };
        if let Some(r) = c.channel.receive::<Request>()? {
            if r.job.plan.inputs.len() != ni as usize || r.job.plan.outputs.len() != no as usize {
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
            c.channel.send(&o.feedback()?)?;
        }
        Ok(())
    }
}
#[unsafe(no_mangle)]
extern "C" fn d5_poll(h: &mut Handles, ni: u32, no: u32) -> bool {
    h.tick(ni, no).is_ok()
}
#[unsafe(no_mangle)]
extern "C" fn d5_finish(h: Handles) {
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
            .chunks_exact(4)
            .map(|b| f32::from_ne_bytes(b.try_into().unwrap()))
            .collect::<Vec<_>>()
    };
    let input = pcm("input.f32");
    for n in [256, 1024] {
        let request = |sequence| Request {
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
        let mut peak = 0f32;
        for (i, src) in input.chunks_exact(n).enumerate() {
            if i == 50 {
                let mut edit = request(2);
                // Equivalent return weights, same live instances.
                let g = edit.job.network.as_mut().unwrap();
                g.cables[1].weight = 0.25;
                g.cables[3].weight = 0.5;
                owner.change(edit).unwrap();
            }
            b.inputs[0][..n].copy_from_slice(src);
            let audit = stats_alloc::Region::new(ALLOC);
            assert!(audio.run(&mut b, (i * n) as u64, n, 1, 1));
            assert_eq!(audit.change(), stats_alloc::Stats::default());
            for k in 0..n {
                let pos = i * n + k;
                let x = expected[pos] * 0.75 * ((pos + 1).min(240) as f32 / 240.);
                peak = peak.max((x - b.outputs[0][k]).abs());
            }
            owner.feedback().unwrap();
        }
        assert_eq!(owner.applied, 2);
        assert!(peak <= 1e-5, "{peak}");
        assert!(!audio.run(&mut b, input.len() as u64, n, 0, 1));
        eprintln!(
            "n={n} frames={} peak={peak} {}",
            input.len(),
            owner.feedback().unwrap()
        );
    }
}
