//! Borrowed, planar f32. Only a stopped renderer may be destroyed, on the
//! control thread. All indices are private and established by the compiler.
use super::{
    compile::{Catalog, Instruction, Program, Sum},
    control::{Packet, Shared, Update},
    meter::Meter,
    *,
};
use crate::latency::Plan;
use rtrb::{Consumer, Producer, PushError};
use std::sync::{Arc, atomic::Ordering::*};

pub enum Input<'a> {
    /// Keep pre-chain audio for metering and
    /// explicitly requested dry bypass, never as a failure fallback.
    #[cfg(feature = "studio")]
    Processed(&'a [f32], &'a [f32]),
    Audio(&'a [f32]),
    Disconnected,
    Missing,
}
pub enum Output<'a> {
    Audio(&'a mut [f32]),
    Disconnected,
    Missing,
}

struct Ramp {
    current: f64,
    target: f64,
    step: f64,
    left: u32,
}
impl Ramp {
    fn new(x: f64) -> Self {
        Self {
            current: x,
            target: x,
            step: 0.,
            left: 0,
        }
    }
    fn set(&mut self, x: f64, n: u32) {
        if self.target != x {
            self.target = x;
            self.step = (x - self.current) / f64::from(n);
            self.left = n;
        }
    }
    fn tick(&mut self) {
        if self.left != 0 {
            self.left -= 1;
            self.current = if self.left == 0 {
                self.target
            } else {
                self.current + self.step
            };
        }
    }
}

pub(super) struct Engine {
    program: Program,
    params: Box<[Ramp]>,
    slots: Box<[f64]>,
    inputs: usize,
    returns: usize,
}
impl Engine {
    pub(super) fn bytes(program: &Program, params: usize, inputs: usize) -> usize {
        // All dimensions are bounded by compile::validate.
        size_of::<Self>()
            + size_of_val(&*program.stages)
            + size_of_val(&*program.taps)
            + size_of_val(&*program.outputs)
            + params * size_of::<Ramp>()
            + (inputs + program.stages.len()) * size_of::<f64>()
    }

    pub fn new(program: Program, catalog: &Catalog, inputs: usize, returns: usize) -> Self {
        let params = catalog.linear().iter().copied().map(Ramp::new).collect();
        let slots = vec![0.; returns + program.stages.len()].into_boxed_slice();
        Self {
            program,
            params,
            slots,
            inputs,
            returns,
        }
    }
    fn sum(&self, s: &Sum, mut timing: Option<&mut Plan>) -> f64 {
        let mut y = 0.;
        for i in s.first..s.end {
            let t = &self.program.taps[i];
            let x = self.slots[t.slot];
            let x = if let Some(p) = timing.as_deref_mut() {
                p.sample(p.taps[i], x)
            } else {
                x
            };
            y += x * self.params[t.gain].current;
        }
        y
    }
    fn tick(&mut self, wet: &[f64], mut timing: Option<&mut Plan>) {
        for p in &mut self.params {
            p.tick()
        }
        for ((x, s), p) in wet.iter().zip(&mut self.slots).zip(&self.params) {
            *s = x * p.current;
        }
        for (i, op) in self.program.stages.iter().enumerate() {
            self.slots[self.returns + i] = match op {
                Instruction::Gain(t) => self.slots[t.slot] * self.params[t.gain].current,
                Instruction::Mix(s) => self.sum(s, timing.as_deref_mut()),
            }
        }
    }
    fn output(&self, i: usize, raw: &[f64], mut timing: Option<&mut Plan>) -> f64 {
        let o = &self.program.outputs[i];
        let mute = self.params[o.mute].current;
        let dry = o.dry.map_or(0., |slot| raw[slot]);
        let dry = if let Some(p) = timing.as_deref_mut() {
            p.sample(p.dry[i], dry)
        } else {
            dry
        };
        let wet = self.sum(&o.wet, timing) * self.params[o.trim].current;
        let master_mute = self.params[self.program.master_mute].current;
        if mute == 1. || master_mute == 1. {
            return 0.;
        }
        let bypass = self.params[o.bypass].current;

        let master = self.params[self.program.master_gain].current * (1. - master_mute);
        if bypass == 1. {
            return dry * (1. - mute) * master;
        }

        if !wet.is_finite() || wet.abs() > f64::from(f32::MAX) {
            return f64::NAN;
        }
        (wet * (1. - bypass) + dry * bypass) * (1. - mute) * master
    }
}

pub struct Renderer {
    rate: u32,
    duration: u32,
    active: Engine,
    previous: Option<Engine>,
    fade_left: u32,
    start: Ramp,
    shared: Arc<Shared>,
    rx: Consumer<Packet>,
    retire: Producer<Update>,
    held: Option<Update>,
    meter: Meter,
}
impl Renderer {
    #[cfg(feature = "private-d5")]
    pub fn diagnostic_sequence(&self) -> Option<u64> {
        (self.shared.invalid_outputs.load(Acquire) == 0 && !self.shared.stop.load(Acquire))
            .then(|| self.shared.applied.load(Acquire))
    }

    pub(super) fn new(
        rate: u32,
        active: Engine,
        rx: Consumer<Packet>,
        retire: Producer<Update>,
        shared: Arc<Shared>,
    ) -> Self {
        let duration = (rate + 100) / 200;
        let mut start = Ramp::new(0.);
        start.set(1., duration);
        Self {
            rate,
            duration,
            active,
            previous: None,
            fade_left: 0,
            start,
            shared,
            rx,
            retire,
            held: None,
            meter: Meter::new(rate),
        }
    }
    fn return_update(&mut self, u: Update) {
        // Capacity reserved before pop. No other producer or retirement
        // during a fade. Even on invariant failure retain ownership and stop.
        let depth = RETIRE - self.retire.slots() + 1;
        if let Err(PushError::Full(u)) = self.retire.push(u) {
            self.held = Some(u);
            self.shared.stop.store(true, Release);
        } else if depth as u64 > self.shared.retired_peak.load(Relaxed) {
            self.shared.retired_peak.store(depth as u64, Relaxed);
        }
    }
    fn boundary(&mut self) {
        if self.rx.is_empty() {
            return;
        }
        if self.previous.is_some() || self.retire.is_full() {
            self.shared.late_blocks.fetch_add(1, Relaxed);
            return;
        }
        if let Ok(p) = self.rx.pop() {
            match p.update {
                Update::Parameters(values) => {
                    for (r, &x) in self.active.params.iter_mut().zip(values.iter()) {
                        r.set(x, self.duration)
                    }
                    self.return_update(Update::Parameters(values));
                }
                Update::Replace(new) => {
                    self.previous = Some(std::mem::replace(&mut self.active, new));
                    self.fade_left = self.duration;
                }
            }
            self.shared.applied.store(p.sequence, Release);
        }
    }
    fn check(
        &self,
        rate: u32,
        n: usize,
        continuous: bool,
        ins: &[Input],
        outs: &[Output],
    ) -> Result<(), Error> {
        if self.shared.stop.load(Acquire) || self.rx.is_abandoned() {
            return Err(Error::SafetyStop);
        }
        if !continuous {
            return Err(Error::Discontinuity);
        }
        if rate != self.rate {
            return Err(Error::InvalidRate);
        }
        if !(1..=MAX_FRAMES).contains(&n)
            || ins.len() != self.active.inputs
            || outs.len() != self.active.program.outputs.len()
        {
            return Err(Error::InvalidBlock);
        }
        if ins.iter().any(|i| match i {
            #[cfg(feature = "studio")]
            Input::Processed(a, b) => a.len() < n || b.len() < n,
            Input::Missing => true,
            Input::Audio(b) => b.len() < n,
            _ => false,
        }) || outs.iter().any(|o| match o {
            Output::Missing => true,
            Output::Audio(b) => b.len() < n,
            _ => false,
        }) {
            return Err(Error::MissingBuffer);
        }
        Ok(())
    }
    fn silence(&self, n: usize, outs: &mut [Output]) {
        self.shared.stop.store(true, Release);
        for o in outs.iter_mut().take(MAX_PORTS) {
            if let Output::Audio(b) = o {
                let count = b.len().min(n).min(MAX_FRAMES);
                b[..count].fill(0.);
            }
        }
    }

    /// On error discard the entire block and rebuild off-thread. The adapter
    /// owns any memory outside MAX_PORTS × MAX_FRAMES and must silence it.
    pub fn render(
        &mut self,
        rate: u32,
        n: usize,
        continuous: bool,
        ins: &[Input],
        outs: &mut [Output],
    ) -> Result<(), Error> {
        self.render_timed(rate, n, continuous, ins, outs, None)
    }
    pub fn render_timed(
        &mut self,
        rate: u32,
        n: usize,
        continuous: bool,
        ins: &[Input],
        outs: &mut [Output],
        timing: Option<&mut Plan>,
    ) -> Result<(), Error> {
        self.render_returns(rate, n, continuous, ins, None, outs, timing)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn render_returns(
        &mut self,
        rate: u32,
        n: usize,
        continuous: bool,
        ins: &[Input],
        returns: Option<&[Vec<f32>]>,
        outs: &mut [Output],
        mut timing: Option<&mut Plan>,
    ) -> Result<(), Error> {
        if returns.map_or(ins.len(), |v| v.len()) != self.active.returns
            || returns.is_some_and(|v| v.iter().any(|p| p.len() < n))
        {
            self.silence(n, outs);
            return Err(Error::InvalidBlock);
        }
        if let Err(e) = self.check(rate, n, continuous, ins, outs) {
            self.silence(n, outs);
            return Err(e);
        }
        self.boundary();
        let mut raw = [0.; MAX_PORTS];
        let raw = &mut raw[..ins.len()];
        let mut wet = [0.; MAX_PORTS];
        let mut bad_inputs = 0;
        let mut bad_outputs = 0;
        for frame in 0..n {
            for (i, input) in ins.iter().enumerate() {
                let x = match input {
                    #[cfg(feature = "studio")]
                    Input::Processed(b, _) => b[frame],
                    Input::Audio(b) => b[frame],
                    _ => 0.,
                };
                raw[i] = if x.is_finite() {
                    f64::from(x)
                } else {
                    bad_inputs += 1;
                    0.
                };
                self.meter.sample(i, raw[i]);
                #[cfg(feature = "studio")]
                if returns.is_none() {
                    wet[i] = match input {
                        Input::Processed(_, b) if b[frame].is_finite() => f64::from(b[frame]),
                        Input::Processed(_, _) => {
                            bad_inputs += 1;
                            0.
                        }
                        _ => raw[i],
                    };
                }
            }
            self.start.tick();
            if let Some(planes) = returns {
                for (target, p) in wet.iter_mut().zip(planes) {
                    *target = if p[frame].is_finite() {
                        p[frame] as f64
                    } else {
                        bad_inputs += 1;
                        0.
                    };
                }
            } else {
                #[cfg(not(feature = "studio"))]
                wet[..raw.len()].copy_from_slice(raw);
            }
            let wet = &wet[..self.active.returns];
            self.active.tick(wet, timing.as_deref_mut());
            if let Some(old) = &mut self.previous {
                old.tick(wet, None)
            }
            let old_weight = f64::from(self.fade_left.saturating_sub(1)) / f64::from(self.duration);
            for (i, o) in outs.iter_mut().enumerate() {
                let mut y = self.active.output(i, raw, timing.as_deref_mut());
                if old_weight != 0.
                    && let Some(old) = &self.previous
                {
                    y = old_weight * old.output(i, raw, None) + (1. - old_weight) * y;
                }
                let mut sample = (y * self.start.current) as f32;
                if !sample.is_finite() {
                    bad_outputs += 1;
                    sample = 0.
                }
                self.meter.sample(ins.len() + i, f64::from(sample));
                if let Output::Audio(b) = o {
                    b[frame] = sample
                }
            }
            self.meter
                .advance(&self.shared.meters, ins.len() + outs.len());
            if self.fade_left > 0 {
                self.fade_left -= 1;
                if self.fade_left == 0
                    && let Some(old) = self.previous.take()
                {
                    self.return_update(Update::Replace(old))
                }
            }
        }
        // Also mask a stop raised during processing, before handing the
        // block back. Never substitute a dry path for a failed renderer.
        if self.shared.stop.load(Acquire) || self.rx.is_abandoned() {
            self.silence(n, outs);
            return Err(Error::SafetyStop);
        }
        if bad_inputs != 0 {
            self.shared.invalid_inputs.fetch_add(bad_inputs, Relaxed);
        }
        if bad_outputs != 0 {
            self.shared.invalid_outputs.fetch_add(bad_outputs, Relaxed);
        }
        if self.start.left == 0
            && self.previous.is_none()
            && self.active.params.iter().all(|r| r.left == 0)
        {
            self.shared.started.store(true, Release);
            self.shared
                .settled
                .store(self.shared.applied.load(Relaxed), Release);
        }
        Ok(())
    }
}
