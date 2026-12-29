use super::*;
use crate::{
    dsp::{self, Inlet, Outlet, Port, Send},
    network::{Cable, Kind, Node},
    plugins,
};
fn port(k: u128) -> Port {
    Port {
        id: Id(k),
        label: format!("Channel {k}"),
        channel: None,
    }
}
fn effect(id: u128) -> Instance {
    let pin = |input| plugins::Port {
        name: "Audio".into(),
        input,
        audio: true,
        min: None,
        max: None,
        default: 0.,
        integer: false,
        toggle: false,
        logarithmic: false,
    };
    Instance {
        id: Id(id),
        plugin: plugins::Descriptor {
            metadata: None,
            format: "LADSPA".into(),
            uid: 1,
            label: "delay".into(),
            name: "Delay".into(),
            maker: String::new(),
            sha256: "a".repeat(64),
            ports: vec![pin(true), pin(false)],
        },
        controls: Default::default(),
        state: Default::default(),
        presets: Default::default(),
        inputs: vec![],
        outputs: vec![],
    }
}
fn studio() -> (Rack, Network, Vec<Instance>) {
    let mut r = Rack {
        midi: None,
        id: Id(1),
        inputs: vec![],
        stages: vec![],
        outputs: vec![],
    };
    for i in 2..=3 {
        r.inputs.push(Inlet {
            port: port(i),
            gain_db: 0.,
        });
        let mut o = Outlet::muted(port(i + 10));
        o.mute = false;
        o.sends.push(Send {
            source: Id(i),
            coefficient: 1.,
        });
        r.outputs.push(o)
    }
    let pins = vec![port(2), port(3)];
    let graph = Network {
        id: r.id,
        timing: vec![],
        inputs: pins.clone(),
        outputs: pins,
        nodes: vec![
            Node {
                id: Id(5),
                name: "A".into(),
                kind: Kind::Plugin,
            },
            Node {
                id: Id(6),
                name: "B".into(),
                kind: Kind::Plugin,
            },
            Node {
                id: Id(7),
                name: "Sum".into(),
                kind: Kind::Mix,
            },
        ],
        cables: [
            (1, 5, 0),
            (5, 6, 0),
            (6, 7, 0),
            (1, 7, 0),
            (7, 1, 0),
            (1, 1, 1),
        ]
        .map(|(a, b, i)| Cable::unity(Pin(Id(a), 0), Pin(Id(b), i)))
        .to_vec(),
        positions: Default::default(),
    };
    (r, graph, vec![effect(5), effect(6)])
}
#[test]
fn serial_nested_parallel_and_independent_monitor() {
    let (r, mut g, p) = studio();
    let mut k = 30;
    g.group(
        &[Id(5), Id(6), Id(7)].into(),
        "Child".into(),
        false,
        &mut || {
            k += 1;
            Ok(Id(k))
        },
    )
    .unwrap();
    for size in [17, 64, 257, 1024] {
        let mut t = Plan::build(&r, Some(&g), &p, &[96, 32]).unwrap();
        assert_eq!(t.summary.outputs, [Age::Known(128), Age::Known(0)]);
        let mut program = g.compile(&r, &p).unwrap().allocate();
        let mut history = [vec![0.; 96], vec![0.; 32]];
        let mut x = [vec![0.; size], vec![0.; size]];
        for pos in (0..600).step_by(size) {
            x[0].fill(0.);
            x[1].fill(0.);
            if pos == 0 {
                x[0][0] = 1.
            }
            program
                .process_timed(&mut x, size, Some(&mut t), |i, local| {
                    for (j, y) in local[0][..size].iter_mut().enumerate() {
                        let n = history[i].len();
                        std::mem::swap(y, &mut history[i][(pos + j) % n]);
                    }
                    Ok(0)
                })
                .unwrap();
            for (i, (wet, monitor)) in x[0].iter().zip(&x[1]).enumerate() {
                assert_eq!(*wet, if pos + i == 128 { 2. } else { 0. });
                assert_eq!(*monitor, if pos + i == 0 { 1. } else { 0. });
            }
        }
    }
}
#[test]
fn uncertain_and_intentional_offsets_survive_nesting_and_recall() {
    let (r, mut g, mut ps) = studio();
    let sum = Join::Cable(Pin(Id(7), 0));
    let output = |g: &Network, ps: &[Instance], v| {
        Plan::build(&r, Some(g), ps, &[v, 32])
            .unwrap()
            .summary
            .outputs[0]
    };
    assert_eq!(output(&g, &ps, 0), Age::Known(32));
    for v in [
        UNREPORTED,
        INVALID,
        sample_count(f64::INFINITY),
        sample_count(-1.),
    ] {
        assert_eq!(output(&g, &ps, v), Age::Unknown)
    }
    ps[0].plugin.name = "RNNoise mono".into();
    assert_eq!(output(&g, &ps, 0), Age::Unknown);
    g.timing.push(Rule::Frames(Id(5), 64));
    assert_eq!(output(&g, &ps, 0), Age::Known(96));
    for choice in [Rule::Off(sum), Rule::Delay(sum, Pin(Id(1), 0), 17)] {
        let mut child = g.clone();
        child.timing.push(choice);
        let mut k = 40;
        child
            .group(
                &[Id(5), Id(6), Id(7)].into(),
                "Child".into(),
                false,
                &mut || {
                    k += 1;
                    Ok(Id(k))
                },
            )
            .unwrap();
        child
            .cables
            .push(Cable::unity(Pin(Id(1), 0), Pin(Id(1), 0)));
        let restored = serde_json::from_value(serde_json::to_value(&child).unwrap()).unwrap();
        let t = Plan::build(&r, Some(&restored), &ps, &[0, 32]).unwrap();
        assert_eq!(t.summary.outputs[0], Age::Mixed);
        assert_eq!(t.summary.merges.last().unwrap().mode, "Unaligned");
        if matches!(choice, Rule::Delay(..)) {
            assert!(
                t.summary
                    .merges
                    .iter()
                    .any(|m| m.branches.iter().any(|b| b.delay == 17))
            )
        }
    }
}
#[test]
fn bounded_live_change_and_history() {
    let id = Join::Mixer(Id(2));
    let x = Pin(Id(3), 0);
    let build = |n| {
        let mut t = Plan::default();
        t.join(id, &[(x, Age::Known(0)), (Pin(Id(4), 0), Age::Known(n))]);
        t
    };
    let mut a = build(0);
    let mut b = build(512);
    b.inherit(&mut a);
    for _ in 0..800 {
        assert_eq!(b.sample(0, 1.), 1.)
    }
    assert!(!b.settling());
    let mut c = build(512);
    c.inherit(&mut b);
    assert_eq!(c.sample(0, 0.), 1.);
    let mut d = build(0);
    d.inherit(&mut c);
    for i in 1..=FADE {
        assert_eq!(d.sample(0, 0.), 1. - i as f64 / FADE as f64)
    }
    let bad = build(MAX_DELAY + 1);
    assert_eq!(bad.used, 0);
    assert_eq!(bad.summary.merges[0].mode, "Over budget");
}
#[cfg(feature = "studio")]
#[test]
fn stereo_mixer_and_dry_bypass_remain_aligned() {
    for bypass in [true, false] {
        let (mut r, _, _) = studio();
        for out in &mut r.outputs {
            out.sends = vec![
                Send {
                    source: Id(2),
                    coefficient: 1.,
                },
                Send {
                    source: Id(3),
                    coefficient: 1.,
                },
            ];
            out.dry_input = Some(Id(2));
            out.bypass = bypass;
        }
        let mut t = Plan::default();
        dsp::mixer_timing(&r, &[Age::Known(96), Age::Known(0)], &mut t).unwrap();
        let (_control, mut renderer) = dsp::prepare(&r, 48000).unwrap();
        let silence = vec![0.; 1024];
        let (mut a, mut b) = (silence.clone(), silence.clone());
        let (mut raw, mut wet) = (silence.clone(), silence.clone());
        for warmup in [true, false] {
            if !warmup {
                raw[0] = 1.;
                wet[96] = 1.;
            }
            renderer
                .render_timed(
                    48000,
                    1024,
                    true,
                    &[
                        dsp::Input::Processed(&raw, &wet),
                        dsp::Input::Processed(&raw, &raw),
                    ],
                    &mut [dsp::Output::Audio(&mut a), dsp::Output::Audio(&mut b)],
                    Some(&mut t),
                )
                .unwrap();
        }
        assert_eq!(a, b);
        assert_eq!(a[96], if bypass { 1. } else { 2. });
        assert_eq!(a[0], 0.);
    }
}
