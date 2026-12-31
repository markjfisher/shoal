//! Independent oracle over the declared matrix, with no compiler indices,
//! Ramp, meter implementation or reference to the renderer under test.
mod dsp;
use dsp::*;
use shoal::dsp::*;
use std::f64::consts::TAU;

const RATES: [u32; 3] = [44100, 48000, 96000];
const SHAPES: [(usize, usize); 7] = [(1, 1), (1, 2), (2, 1), (2, 2), (3, 5), (15, 15), (32, 8)];
const BLOCKS: [&[usize]; 9] = [
    &[1],
    &[31],
    &[32],
    &[127],
    &[236],
    &[256],
    &[1024],
    &[2048],
    &[7, 513, 1, 236, 2048, 31],
];

fn matrix(n: usize, m: usize) -> Rack {
    let mut r = rack(n, m);
    for (i, x) in r.inputs.iter_mut().enumerate() {
        x.gain_db = [6., -6., 0.][i % 3];
    }
    for (j, o) in r.outputs.iter_mut().enumerate() {
        o.trim_db = [-6., 6., 0.][j % 3];
        o.sends.clear();
        if m > 2 && j == m - 1 {
            continue;
        }
        for i in (0..n).rev() {
            if (i + j) % 3 == 0 || j == i % (m - 1).max(1) || n == 1 {
                o.sends.push(Send {
                    source: r.inputs[i].port.id,
                    coefficient: if i % 2 == 0 { 0.5 } else { -0.25 },
                });
            }
        }
    }
    r
}

fn signals(n: usize, rate: u32) -> Vec<Vec<f32>> {
    (0..n)
        .map(|i| {
            let mut seed = 0x53484f41u32 + i as u32;
            (0..rate as usize / 10)
                .map(|k| match k {
                    0..=511 => 0.,
                    512..=1023 => {
                        if k == 512 + 2 * i {
                            1.
                        } else if k == 513 + 2 * i {
                            -1.
                        } else {
                            0.
                        }
                    }
                    1024..=1535 => 0.0125,
                    1536..=2047 => {
                        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        (seed as f32 / u32::MAX as f32 - 0.5) * 0.03
                    }
                    _ => {
                        (0.02 * (TAU * (i + 1) as f64 * 100. * k as f64 / f64::from(rate)).sin())
                            as f32
                    }
                })
                .collect()
        })
        .collect()
}

fn reference(r: &Rack, x: &[Vec<f32>]) -> Vec<Vec<f64>> {
    let linear = |db: f32| (f64::from(db) * std::f64::consts::LN_10 / 20.).exp();
    r.outputs
        .iter()
        .map(|o| {
            let mut y = vec![0.; x[0].len()];
            for s in &o.sends {
                let i = r.inputs.iter().position(|a| a.port.id == s.source).unwrap();
                let coeff =
                    linear(r.inputs[i].gain_db) * f64::from(s.coefficient) * linear(o.trim_db);
                for (out, &sample) in y.iter_mut().zip(&x[i]) {
                    *out += coeff * f64::from(sample)
                }
            }
            y
        })
        .collect()
}

fn run(r: &Rack, x: &[Vec<f32>], rate: u32, pattern: &[usize]) -> (Vec<Vec<f32>>, MeterFrame) {
    let (control, mut engine) = prepare(r, rate).unwrap();
    let count = x[0].len();
    let mut y = vec![vec![f32::NAN; count]; r.outputs.len()];
    let mut offset = 0;
    for &size in pattern.iter().cycle() {
        let n = size.min(count - offset);
        let inputs: Vec<_> = x
            .iter()
            .map(|v| Input::Audio(&v[offset..offset + n]))
            .collect();
        let mut outputs: Vec<_> = y
            .iter_mut()
            .map(|v| Output::Audio(&mut v[offset..offset + n]))
            .collect();
        engine.render(rate, n, true, &inputs, &mut outputs).unwrap();
        offset += n;
        if offset == count {
            break;
        }
        assert!(control.meters().is_none());
    }
    let meters = control.meters().unwrap();
    assert_eq!(meters.window, 1);
    (y, meters)
}

#[test]
fn partition_and_signal_oracle() {
    let (mut worst, mut peak, mut rms) = (0f64, 0f64, 0f64);
    let mut samples = 0;
    for rate in RATES {
        for (n, m) in SHAPES {
            let r = matrix(n, m);
            let x = signals(n, rate);
            let expected = reference(&r, &x);
            let mut first = None;
            for blocks in BLOCKS {
                let (y, meters) = run(&r, &x, rate, blocks);
                if let Some(baseline) = &first {
                    assert!(baseline == &y)
                } else {
                    first = Some(y.clone())
                }
                for (actual, want) in y.iter().flatten().zip(expected.iter().flatten()) {
                    let err = (f64::from(*actual) - want).abs();
                    assert!(err <= 1e-5);
                    if *want == 0. {
                        assert_eq!(*actual, 0.)
                    } else {
                        assert_eq!(actual.signum(), want.signum() as f32)
                    }
                    worst = worst.max(err);
                    samples += 1;
                }
                let input64 = x
                    .iter()
                    .map(|v| v.iter().copied().map(f64::from).collect::<Vec<_>>())
                    .collect::<Vec<_>>();
                for (v, l) in input64
                    .iter()
                    .chain(&expected)
                    .zip(meters.inputs.iter().chain(&meters.outputs))
                {
                    let p = v.iter().map(|x| x.abs()).fold(0., f64::max);
                    let q = (v.iter().map(|x| x * x).sum::<f64>() / v.len() as f64).sqrt();
                    assert_eq!(l.over_range, p > 1.);
                    assert_eq!(l.hold, l.peak);
                    peak = peak.max((p - l.peak).abs());
                    rms = rms.max((q - l.rms).abs());
                    assert!((p - l.peak).abs() <= 1e-5 && (q - l.rms).abs() <= 1e-5);
                }
            }
        }
    }
    println!(
        "189 streams, {samples} output samples, max absolute errors signal={worst:e} peak={peak:e} rms={rms:e}"
    );
}

#[test]
fn serial_parallel() {
    let mut r = rack(1, 1);
    let mut last = Id(1);
    for i in 0..32 {
        let id = Id(200 + i);
        r.stages.push(Processor {
            id,
            stage: Stage::Gain {
                source: last,
                db: if i % 2 == 0 { 6. } else { -6. },
            },
        });
        last = id;
    }
    r.stages.push(Processor {
        id: Id(300),
        stage: Stage::Mix(vec![
            Send {
                source: last,
                coefficient: -1.,
            },
            Send {
                source: Id(200),
                coefficient: 0.25,
            },
        ]),
    });
    r.stages.reverse();
    r.outputs[0].sends[0].source = Id(300);
    for rate in RATES {
        let x = signals(1, rate);
        for pattern in BLOCKS {
            let (y, _) = run(&r, &x, rate, pattern);
            for (a, b) in x[0].iter().zip(&y[0]) {
                assert!(
                    (f64::from(*a) * (-1. + 0.25 * 10f64.powf(0.3)) - f64::from(*b)).abs() <= 1e-5
                )
            }
        }
    }
}

fn constant(e: &mut Renderer, rate: u32, n: usize, x: &[f32]) -> Vec<f32> {
    let audio = vec![0.; n];
    let data: Vec<_> = x.iter().map(|v| vec![*v; n]).collect();
    let ins: Vec<_> = data.iter().map(|v| Input::Audio(v)).collect();
    let mut y = audio;
    e.render(rate, n, true, &ins, &mut [Output::Audio(&mut y)])
        .unwrap();
    y
}
fn line(y: &[f32], start: f64, end: f64, n: usize) -> f64 {
    let mut last = start;
    for (i, &v) in y.iter().enumerate() {
        last = start + (end - start) * ((i + 1).min(n) as f64 / n as f64);
        assert!((f64::from(v) - last).abs() < 1e-6, "{i} {v} {last}");
    }
    last
}
#[test]
fn ramp_retarget_and_matrix() {
    for rate in RATES {
        let n = (rate as f64 * 0.005).round() as usize;
        let mut r = rack(1, 1);
        let (mut c, mut e) = prepare(&r, rate).unwrap();
        line(&constant(&mut e, rate, n, &[1.]), 0., 1., n);
        let mut from = 1.;
        for (db, k) in [(6., 31), (-6., 1), (12., 127), (-6., n)] {
            c.apply(addr(Key::Trim), Operation::Commit(Value::Number(db)))
                .unwrap();
            let mut y = constant(&mut e, rate, 1, &[1.]);
            if k > 1 {
                y.extend(constant(&mut e, rate, k - 1, &[1.]))
            }
            from = line(&y, from, 10f64.powf(f64::from(db) / 20.), n);
            assert_eq!(c.status().ramping, k < n);
            c.collect();
        }
        r.outputs[0].sends[0].coefficient = -1.;
        c.replace(&r).unwrap();
        let mut y = constant(&mut e, rate, n - 1, &[1.]);
        assert_eq!(c.collect(), 0);
        y.extend(constant(&mut e, rate, 2, &[1.]));
        assert_eq!(c.collect(), 1);
        line(&y, from, -1., n);
        c.apply(addr(Key::Send(Id(1))), Operation::Commit(Value::Number(0.)))
            .unwrap();
        let y = constant(&mut e, rate, n + 1, &[1.]);
        line(&y, -1., 0., n);
        assert_eq!(y[n - 1..], [0., 0.]);
    }
}

#[test]
fn bypass_skips_trim_but_never_mute_or_safety() {
    let mut r = rack(2, 1);
    r.inputs[0].gain_db = 6.;
    r.inputs[1].gain_db = -6.;
    r.outputs[0].trim_db = 6.;
    r.outputs[0].dry_input = Some(Id(2));
    let (mut c, mut e) = prepare(&r, 48000).unwrap();
    let block = |e: &mut Renderer| constant(e, 48000, 241, &[0.25, -0.75]);
    let wet = 0.25 * 10f64.powf(0.6);
    line(&block(&mut e), 0., wet, 240);
    for (key, on, a, b) in [
        (Key::Bypass, true, wet, -0.75),
        (Key::Mute, true, -0.75, 0.),
        (Key::Mute, false, 0., -0.75),
        (Key::Bypass, false, -0.75, wet),
    ] {
        c.apply(addr(key), Operation::Commit(Value::Switch(on)))
            .unwrap();
        let y = block(&mut e);
        line(&y, a, b, 240);
        assert_eq!(y[239], b as f32);
        c.collect();
    }
    r.outputs[0].bypass = true;
    r.outputs[0].dry_input = None;
    c.replace(&r).unwrap();
    assert_eq!(block(&mut e)[239..], [0., 0.]);
    r.outputs[0].dry_input = Some(Id(2));
    c.replace(&r).unwrap();
    assert_eq!(block(&mut e)[240], -0.75);
    c.safety_stop();
    let mut out = [9.; 32];
    assert_eq!(
        e.render(
            48000,
            32,
            true,
            &[Input::Disconnected, Input::Audio(&[1.; 32])],
            &mut [Output::Audio(&mut out)]
        ),
        Err(Error::SafetyStop)
    );
    assert_eq!(out, [0.; 32]);
}

#[test]
fn metering_and_invalid_values() {
    let mut r = rack(2, 1);
    r.outputs[0].sends.push(Send {
        source: Id(2),
        coefficient: 1.,
    });
    let (c, mut e) = prepare(&r, 48000).unwrap();
    for i in 0..4 {
        for _ in 0..5 {
            let x = if i == 0 { 1. } else { 0. };
            assert_eq!(constant(&mut e, 48000, 960, &[x, x])[959], x * 2.);
        }
        if i == 0 {
            let m = c.meters().unwrap();
            assert_eq!(m.outputs[0].peak, 2.);
            assert!(!m.inputs[0].over_range);
        }
    }
    let m = c.meters().unwrap();
    assert_eq!((m.window, c.status().overwritten_windows), (4, 2));
    let l = m.outputs[0];
    assert!(l.over_range && l.hold == 2. && l.peak == 0. && l.rms == 0.);
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(constant(&mut e, 48000, 7, &[bad, 0.5]), [0.5; 7]);
    }
    assert_eq!(constant(&mut e, 48000, 5, &[f32::MAX, f32::MAX]), [0.; 5]);
    assert_eq!(
        (c.status().invalid_inputs, c.status().invalid_outputs),
        (21, 5)
    );
}

#[test]
fn isolate_fault_and_silent_default() {
    let mut r = rack(2, 3);
    r.outputs[0].trim_db = 6.;
    r.outputs[0].dry_input = Some(Id(2));
    r.outputs[1].sends[0].source = Id(2);
    r.outputs[2] = Outlet::muted(port(102));
    r.outputs[2].dry_input = Some(Id(2));
    r.outputs[2].bypass = true;
    let (c, mut e) = prepare(&r, 48000).unwrap();
    let mut a = [9.; 256];
    let mut b = a;
    let mut d = a;
    e.render(
        48000,
        256,
        true,
        &[Input::Audio(&[f32::MAX; 256]), Input::Audio(&[0.75; 256])],
        &mut [
            Output::Audio(&mut a),
            Output::Audio(&mut b),
            Output::Audio(&mut d),
        ],
    )
    .unwrap();
    assert_eq!(a, [0.; 256]);
    assert_eq!(b[239..], [0.75; 17]);
    assert_eq!(d, [0.; 256]);
    assert_eq!(c.status().invalid_outputs, 256);
    // A missing live output faults the entire rack, including dry paths.
    assert_eq!(
        e.render(
            48000,
            256,
            true,
            &[Input::Disconnected, Input::Audio(&[1.; 256])],
            &mut [
                Output::Missing,
                Output::Audio(&mut b),
                Output::Audio(&mut d)
            ]
        ),
        Err(Error::MissingBuffer)
    );
    assert_eq!(b, [0.; 256]);
    assert_eq!(d, [0.; 256]);
}

#[test]
fn detect_channel_swap_lost_block_and_offset() {
    let r = matrix(3, 5);
    let x = signals(3, 48000);
    let expected = reference(&r, &x);
    let (y, _) = run(&r, &x, 48000, &[127]);
    let matches = |actual: &[Vec<f32>]| {
        actual.iter().zip(&expected).all(|(a, b)| {
            a.len() == b.len()
                && a.iter()
                    .zip(b)
                    .all(|(u, v)| (f64::from(*u) - v).abs() <= 1e-5)
        })
    };
    assert!(matches(&y));
    let mut broken = y.clone();
    broken.swap(0, 1);
    assert!(!matches(&broken));
    let mut broken = y.clone();
    for row in &mut broken {
        row.drain(508..635);
    }
    assert!(!matches(&broken));
    let mut broken = y.clone();
    for row in &mut broken {
        row.rotate_right(1);
    }
    assert!(!matches(&broken));
    for k in 512..518 {
        println!(
            "3x5 sample {k} input {:?} output {:?}",
            x.iter().map(|v| v[k]).collect::<Vec<_>>(),
            y.iter().map(|v| v[k]).collect::<Vec<_>>()
        );
    }
}

#[test]
fn rack_master_preserves_output_balance_bypass_and_individual_mutes() {
    let mut r = rack(1, 4);
    r.outputs[1].trim_db = -6.;
    r.outputs[1].sends[0].coefficient = -1.;
    r.outputs[2].dry_input = Some(Id(1));
    r.outputs[2].bypass = true;
    r.outputs[2].trim_db = -24.;
    r.outputs[3].mute = true;
    let old = serde_json::to_value(&r).unwrap();
    assert!(old.get("master").is_none());
    let mut plan: Rack = serde_json::from_value(old).unwrap();
    let (mut control, mut renderer) = prepare(&plan, 48000).unwrap();
    let mut block = || {
        let mut audio = [[0.; 1024]; 4];
        let mut outs = audio.each_mut().map(|buf| Output::Audio(buf));
        renderer
            .render(48000, 1024, true, &[Input::Audio(&[1.; 1024])], &mut outs)
            .unwrap();
        audio
    };
    let check = |audio: [[f32; 1024]; 4], gain: f32| {
        for (out, expected) in audio.iter().zip([1., -10_f32.powf(-0.3), 1., 0.]) {
            assert!(
                (out[1023] - expected * gain).abs() < 1e-6,
                "actual {} expected {expected} * {gain}",
                out[1023]
            );
        }
    };
    check(block(), 1.);
    let target = |key| Address {
        processor: r.id,
        ..addr(key)
    };
    assert!(
        plan.set_target(target(Key::Trim), Value::Number(25.), false)
            .is_err()
    );
    assert!(
        plan.set_target(target(Key::Mute), Value::Switch(true), true)
            .is_err()
    );
    plan.set_target(target(Key::Trim), Value::Number(-12.), true)
        .unwrap();
    control.retarget(&plan).unwrap();
    let audio = block();
    assert!(audio[0][0] > 0.9 && audio[0].windows(2).all(|p| p[0] >= p[1]));
    let gain = 10_f32.powf(-0.6);
    check(audio, gain);
    for muted in [true, false] {
        control.collect();
        plan.set_target(target(Key::Mute), Value::Switch(muted), false)
            .unwrap();
        control.retarget(&plan).unwrap();
        check(block(), if muted { 0. } else { gain });
        assert_eq!(plan.outputs, r.outputs);
        assert_eq!(
            serde_json::from_slice::<Rack>(&serde_json::to_vec(&plan).unwrap()).unwrap(),
            plan
        );
    }
}
