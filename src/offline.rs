//! QA subprocess. Only JSON on stdin/stdout. No graph, devices or audio output.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use shoal::dsp::{Control, Error, Input, Operation, Output, Rack, Renderer, prepare};
use std::io::{self, BufReader, Write};

#[derive(Deserialize, Serialize, Default, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Scene {
    #[default]
    Tones,
    Silence,
    Impulse,
    Disconnected,
    Invalid,
    Trip,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub plan: Rack,
    pub generation: u64,
    pub rate: u32,
    pub scene: Scene,
    // Only the independent pipe test requests raw samples or partial windows.
    #[serde(default)]
    pub capture: bool,
    #[serde(default)]
    pub frames: Option<usize>,
}

struct Lab {
    plan: Rack,
    rate: u32,
    generation: u64,
    control: Control,
    renderer: Renderer,
    frame: u64,
    block: u64,
    edge: u64,
    applied: Option<(u64, u64, u64)>,
    settled: Option<(u64, u64, u64)>,
    first: Option<(u64, u64, String)>,
    failures: u64,
}

fn input(scene: Scene, lane: usize, frame: u64, rate: u32) -> f32 {
    match scene {
        Scene::Silence => 0.,
        Scene::Impulse => {
            if frame % u64::from(rate / 10) == lane as u64 {
                if lane.is_multiple_of(2) { 1.25 } else { -1.5 }
            } else {
                0.
            }
        }
        Scene::Invalid if lane == 0 => f32::NAN,
        _ => {
            ((std::f64::consts::TAU * (173 + lane * 86) as f64 * (frame % u64::from(rate)) as f64
                / rate as f64)
                .sin()
                * (0.25 + 0.125 * (lane % 6) as f64)) as f32
        }
    }
}

impl Lab {
    fn new(q: &Request) -> Result<Self, Error> {
        let (control, renderer) = prepare(&q.plan, q.rate)?;
        Ok(Self {
            plan: q.plan.clone(),
            rate: q.rate,
            generation: q.generation,
            control,
            renderer,
            frame: 0,
            block: 0,
            edge: u64::from((q.rate + 100) / 200),
            applied: None,
            settled: None,
            first: None,
            failures: 0,
        })
    }
    // A single D3 value uses the existing parameter ramp. A map or a
    // coalesced multi-target snapshot uses the bounded plan crossfade.
    fn update(&mut self, next: &Rack) -> Result<(), Error> {
        if next == &self.plan || self.first.is_some() {
            return Ok(());
        }
        let (mut check, _) = prepare(next, self.rate)?;
        let mut delta = None;
        for i in 0..check.metadata().len() {
            let a = check.metadata()[i].address;
            let value = check.feedback(a)?.committed;
            if self.control.feedback(a).map(|f| f.committed) != Ok(value) {
                let mut candidate = self.plan.clone();
                if candidate.set_target(a, value, false).is_ok() && candidate == *next {
                    delta = Some((a, value));
                }
                break;
            }
        }
        if let Some((a, value)) = delta {
            self.control.apply(a, Operation::Commit(value))?;
        } else {
            self.control.replace(next)?;
        }
        self.edge = self.frame + u64::from((self.rate + 100) / 200);
        self.plan = next.clone();
        Ok(())
    }
    fn run(&mut self, q: &Request) -> Result<Value, Error> {
        if self.rate != q.rate || self.plan.id != q.plan.id {
            return Err(Error::BoundaryChanged);
        }
        let frames = q.frames.unwrap_or((q.rate / 10) as usize);
        if frames == 0
            || frames > (q.rate / 10) as usize
            || q.capture && self.plan.outputs.len() > 8
        {
            return Err(Error::Limit);
        }
        self.update(&q.plan)?;
        let start = self.frame;
        let mut samples = Vec::new();
        let mut left = frames;
        while left > 0 {
            let sizes = [17, 193, 511, 1, 127, 769, 63];
            let mut n = left.min(sizes[self.block as usize % sizes.len()]);
            // End one real callback on the final ramp sample, then observe
            // settled from Control, never synthesize an acknowledgement.
            if self.frame < self.edge {
                n = n.min((self.edge - self.frame) as usize)
            }
            let data: Vec<Vec<f32>> = (0..self.plan.inputs.len())
                .map(|i| {
                    (0..n)
                        .map(|j| input(q.scene, i, self.frame + j as u64, self.rate))
                        .collect()
                })
                .collect();
            let ins: Vec<_> = data
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    if i == 0 && q.scene == Scene::Disconnected {
                        Input::Disconnected
                    } else {
                        Input::Audio(v)
                    }
                })
                .collect();
            let mut out = vec![vec![f32::NAN; n]; self.plan.outputs.len()];
            let mut outs: Vec<_> = out.iter_mut().map(|v| Output::Audio(v)).collect();
            let continuous = q.scene != Scene::Trip || self.first.is_some();
            let result = self
                .renderer
                .render(self.rate, n, continuous, &ins, &mut outs);
            if let Err(e) = result {
                // Check every returned plane before reporting faulted silence.
                assert!(out.iter().flatten().all(|v| *v == 0.));
                if self.first.is_some() {
                    assert_eq!(e, Error::SafetyStop);
                }
                self.first
                    .get_or_insert_with(|| (self.block, self.frame, format!("{e:?}")));
                self.failures += 1;
            } else {
                assert!(self.first.is_none());
                let st = self.control.status();
                if self.applied.is_none_or(|a| a.0 != st.applied) {
                    self.applied = Some((st.applied, self.block, self.frame));
                }
                if !st.ramping && self.settled.is_none_or(|a| a.0 != st.settled) {
                    self.settled = Some((st.settled, self.block, self.frame + n as u64 - 1));
                }
            }
            self.control.collect();
            if q.capture {
                samples.push(out);
            }
            self.block += 1;
            self.frame += n as u64;
            left -= n;
        }
        let st = self.control.status();
        let meters = self
            .control
            .meters()
            .map(|m| json!({"window":m.window,"inputs":m.inputs,"outputs":m.outputs}));
        Ok(
            json!({"offline":true,"generation":self.generation,"rate":self.rate,"scene":q.scene,
            "start":start,"frames":self.frame,"blocks":self.block,"accepted":st.published,"applied":self.applied,"settled":self.settled,
            "meters":meters,"samples":samples,"first_failure":self.first,"failed_blocks":self.failures,
            "invalid_inputs":st.invalid_inputs,"invalid_outputs":st.invalid_outputs,"queue_peak":st.queue_peak,"retired_peak":st.retired_peak,
            "coalesced":st.coalesced,"overwritten":st.overwritten_windows}),
        )
    }
}

pub fn run() -> Result<(), String> {
    let mut lab: Option<Lab> = None;
    let mut stdin = BufReader::new(io::stdin().lock());
    let mut stdout = io::stdout().lock();
    while let Ok(bytes) = crate::service::ipc::read(&mut stdin) {
        let q: Request = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if lab.as_ref().is_none_or(|r| q.generation > r.generation) {
            lab = Some(Lab::new(&q).map_err(|e| format!("{e:?}"))?);
        }
        let l = lab.as_mut().unwrap();
        let value = if q.generation == l.generation {
            l.run(&q).map_err(|e| format!("{e:?}"))?
        } else {
            json!({"error":"stale generation"})
        };
        stdout
            .write_all(&crate::service::ipc::frame(&value))
            .and_then(|_| stdout.flush())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
