//! One bounded exchange per schedule. A retired worker, instance or superseded
//! graph cannot update another schedule, even if both use the same plugin IDs.
use super::*;
use std::sync::atomic::{AtomicBool, AtomicU32};
struct Shared {
    ports: Vec<Option<usize>>,
    reports: Vec<AtomicU32>,
    applied: AtomicU64,
    settling: AtomicBool,
}
type Update = (u64, Box<Plan>);
pub(super) struct Publisher {
    shared: Arc<Shared>,
    send: Producer<Update>,
    retired: Consumer<Update>,
    version: u64,
    values: Vec<u32>,
    summary: latency::Summary,
}
pub(super) struct Active {
    shared: Arc<Shared>,
    recv: Consumer<Update>,
    retire: Producer<Update>,
    version: u64,
    pub plan: Box<Plan>,
}
pub(super) fn pair(job: &Job, plan: Plan, values: Vec<u32>) -> (Publisher, Active) {
    let shared = Arc::new(Shared {
        ports: job
            .processors
            .iter()
            .map(|p| latency::control(p, latency::rule(job.network.as_ref(), p.id)))
            .collect(),
        reports: values.iter().copied().map(AtomicU32::new).collect(),
        applied: AtomicU64::new(0),
        settling: AtomicBool::new(false),
    });
    let (send, recv) = RingBuffer::new(1);
    let (retire, retired) = RingBuffer::new(1);
    (
        Publisher {
            shared: shared.clone(),
            send,
            retired,
            version: 1,
            values,
            summary: plan.summary.clone(),
        },
        Active {
            shared,
            recv,
            retire,
            version: 1,
            plan: Box::new(plan),
        },
    )
}
impl Publisher {
    pub fn initial(&self, old: &Job, q: &Job) -> Vec<u32> {
        q.processors
            .iter()
            .map(|p| {
                old.processors
                    .iter()
                    .position(|o| {
                        p.id == o.id
                            && p.plugin == o.plugin
                            && o.state == p.state
                            && !q.restart.contains(&p.id)
                            && latency::rule(old.network.as_ref(), p.id)
                                == latency::rule(q.network.as_ref(), p.id)
                    })
                    .map_or(latency::UNREPORTED, |i| {
                        self.shared.reports[i].load(Acquire)
                    })
            })
            .collect()
    }
    pub fn update(&mut self, q: &Job) -> Result<(&latency::Summary, bool)> {
        while self.retired.pop().is_ok() {}
        let changed = self
            .shared
            .reports
            .iter()
            .zip(&self.values)
            .any(|(v, &old)| v.load(Acquire) != old);
        let settled = self.shared.applied.load(Acquire) == self.version
            && !self.shared.settling.load(Acquire);
        if changed && settled && !self.send.is_full() {
            for (v, x) in self.shared.reports.iter().zip(&mut self.values) {
                *x = v.load(Acquire)
            }
            let next = Plan::build(&q.plan, q.network.as_ref(), &q.processors, &self.values)?;
            self.version += 1;
            self.summary = next.summary.clone();
            self.send
                .push((self.version, Box::new(next)))
                .map_err(|_| "Timing channel busy")?;
        }
        Ok((&self.summary, !settled || changed))
    }
}
impl Active {
    pub fn boundary(&mut self) {
        if !self.retire.is_full()
            && let Ok((v, mut plan)) = self.recv.pop()
        {
            plan.inherit(&mut self.plan);
            std::mem::swap(&mut plan, &mut self.plan);
            self.version = v;
            if let Err(e) = self.retire.push((v, plan)) {
                std::mem::forget(e)
            }
        }
    }
    pub fn report(&self, units: &[Unit]) {
        for ((u, &port), v) in units
            .iter()
            .zip(&self.shared.ports)
            .zip(&self.shared.reports)
        {
            v.store(u.latency(port), Release)
        }
        self.shared.settling.store(self.plan.settling(), Release);
        self.shared.applied.store(self.version, Release);
    }
}

#[test]
#[ignore = "run singly for the global Rust allocation audit"]
fn changing_report_handoff() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../tests/m3/sessions/studio.json")).unwrap();
    let mut plan: dsp::Rack = serde_json::from_value(fixture["racks"][0]["plan"].clone()).unwrap();
    let lane = plan.inputs[0].port.id;
    plan.outputs[0].dry_input = Some(lane);
    let p = Instance {
        id: dsp::Id(42),
        inputs: vec![Some(lane)],
        outputs: vec![lane],
        plugin: Descriptor {
            format: "LADSPA".into(),
            name: "Test".into(),
            label: "test".into(),
            maker: String::new(),
            ports: vec![Port {
                name: "In".into(),
                audio: true,
                input: true,
                min: None,
                max: None,
                default: 0.,
                integer: false,
                logarithmic: false,
                toggle: false,
            }],
            metadata: None,
            uid: 1,
            sha256: "a".repeat(64),
        },
        controls: Default::default(),
        presets: Default::default(),
        state: Default::default(),
    };
    let job = Job {
        rate: RATE,
        plan,
        processors: vec![p],
        paths: vec![],
        restart: vec![],
        generation: 1,
        network: None,
        samples: None,
    };
    let prepare = || {
        pair(
            &job,
            Plan::build(&job.plan, None, &job.processors, &[0]).unwrap(),
            vec![0],
        )
    };
    let (mut owner, mut audio) = prepare();
    audio.report(&[]);
    owner.shared.reports[0].store(96, Release);
    let (target, pending) = owner.update(&job).unwrap();
    assert!(pending);
    assert_eq!(target.merges[0].branches[1].delay, 96);
    let (_ctrl, mut renderer) = dsp::prepare(&job.plan, RATE).unwrap();
    let input = [1.; 512];
    let mut out = [0.; 512];
    let audit = stats_alloc::Region::new(ALLOC);
    audio.boundary();
    renderer
        .render_timed(
            RATE,
            512,
            true,
            &[dsp::Input::Processed(&input, &input)],
            &mut [dsp::Output::Audio(&mut out)],
            Some(&mut audio.plan),
        )
        .unwrap();
    audio.report(&[]);
    assert_eq!(audit.change(), stats_alloc::Stats::default());
    assert!(!owner.update(&job).unwrap().1);
    let (mut replacement, next) = prepare();
    next.report(&[]);
    owner.shared.reports[0].store(512, Release);
    assert!(owner.update(&job).unwrap().1);
    assert_eq!(
        replacement.update(&job).unwrap().0.merges[0].branches[1].delay,
        0
    );
}
