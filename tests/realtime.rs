//! Single-test executable. No other test thread can pollute the process-wide
//! allocator counters. Measure render separately from control and teardown.
mod dsp;
use dsp::*;
use shoal::dsp::*;
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, Stats, StatsAlloc};
use std::alloc::System;

#[global_allocator]
static GLOBAL: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

fn measured(e: &mut Renderer, stop: bool) -> f32 {
    let mut samples = [f32::NAN; 8];
    let rt = Region::new(GLOBAL);
    let result = e.render(
        48000,
        8,
        true,
        &[Input::Audio(&[1.; 8])],
        &mut [Output::Audio(&mut samples)],
    );
    assert_eq!(rt.change(), Stats::default());
    if stop {
        assert_eq!(result, Err(Error::SafetyStop));
        assert_eq!(samples, [0.; 8]);
    } else {
        result.unwrap();
        assert!(samples.iter().all(|v| v.is_finite()));
    }
    samples[7]
}

#[test]
fn allocation_audit() {
    max_rack();
    let mut r = rack(1, 1);
    let whole = Region::new(GLOBAL);
    {
        let (mut c, mut e) = prepare(&r, 48000).unwrap();
        for cycle in 0..1000 {
            r.outputs[0].sends[0].coefficient = if cycle % 2 == 0 { -1. } else { 1. };
            c.replace(&r).unwrap();
            for i in 0..50 {
                let y = measured(&mut e, false);
                if i >= 29 {
                    assert_eq!(y, r.outputs[0].sends[0].coefficient)
                }
            }
            assert_eq!(c.collect(), 1);
            c.apply(addr(Key::Mute), Operation::Commit(Value::Switch(true)))
                .unwrap();
            for i in 0..50 {
                let y = measured(&mut e, false);
                if i >= 29 {
                    assert_eq!(y, 0.)
                }
            }
            assert_eq!(c.collect(), 1);
        }
        assert_eq!(c.status().settled, 2000);
        // Stop rendering, saturate both queues, then stop reclamation.
        for _ in 0..QUEUE {
            c.replace(&r).unwrap();
        }
        assert_eq!(c.replace(&r), Err(Error::Busy));
        for _ in 0..120 {
            measured(&mut e, false);
        }
        let s = c.status();
        assert_eq!(
            (s.queue_peak, s.retired_peak, s.settled, s.late_blocks),
            (QUEUE, RETIRE as u64, 2002, 118)
        );
        assert_eq!(c.collect(), RETIRE);
        for _ in 0..60 {
            measured(&mut e, false);
        }
        assert_eq!(c.status().settled, 2004);
        for _ in 0..QUEUE {
            c.replace(&r).unwrap();
        }
        c.safety_stop();
        measured(&mut e, true);
        assert_eq!(c.status().applied, 2004);
    }
    let s = whole.change();
    assert_eq!(s.allocations, s.deallocations);
    assert_eq!(s.bytes_allocated, s.bytes_deallocated);
    println!(
        "100181 measured callbacks, 2004 applied, RT alloc/realloc/free=0/0/0. Lifecycle alloc/free={}/{} bytes={}/{}",
        s.allocations, s.deallocations, s.bytes_allocated, s.bytes_deallocated
    );
}

// Fill both queues at the simultaneous structural maxima. This budget is
// retained requested Rust heap for the prepared instance, excluding the
// caller's declaration and buffers, allocator overhead and compiler workspace.
fn max_rack() {
    let mut r = rack(MAX_PORTS, MAX_PORTS);
    for (i, o) in r.outputs.iter_mut().enumerate() {
        o.port.channel = Some("x".repeat(128));
        r.inputs[i].port.channel = o.port.channel.clone();
        o.sends = (1..=MAX_SENDS / MAX_PORTS)
            .map(|k| Send {
                source: Id(k as u128),
                coefficient: 0.0625,
            })
            .collect();
    }
    for i in 0..MAX_STAGES {
        r.stages.push(Processor {
            id: Id(200 + i as u128),
            stage: Stage::Gain {
                source: Id(1),
                db: 0.,
            },
        });
    }
    let whole = Region::new(GLOBAL);
    let (mut c, mut e) = prepare(&r, 96000).unwrap();
    assert_eq!(c.metadata().len(), 1408);
    let input = [1.; MAX_FRAMES];
    let ins: [Input; MAX_PORTS] = std::array::from_fn(|_| Input::Audio(&input));
    let mut out = [0.; MAX_FRAMES];
    for _ in 0..RETIRE {
        c.replace(&r).unwrap();
        let mut outs: [Output; MAX_PORTS] = std::array::from_fn(|_| Output::Disconnected);
        outs[63] = Output::Audio(&mut out);
        let rt = Region::new(GLOBAL);
        e.render(96000, MAX_FRAMES, true, &ins, &mut outs).unwrap();
        assert_eq!(rt.change(), Stats::default());
        assert_eq!(out[MAX_FRAMES - 1], 1.);
    }
    for _ in 0..QUEUE {
        c.replace(&r).unwrap();
    }
    let s = whole.change();
    let retained = s.bytes_allocated - s.bytes_deallocated;
    assert!(retained <= 2 * 1024 * 1024);
    drop((c, e));
    let s = whole.change();
    assert_eq!(s.bytes_allocated, s.bytes_deallocated);
    println!(
        "64x64, 128 stages, 1024 sends, 1408 parameters, 2048 frames, full rings: retained {retained} bytes, inline Renderer={} Control={}",
        size_of::<Renderer>(),
        size_of::<Control>()
    );
}
