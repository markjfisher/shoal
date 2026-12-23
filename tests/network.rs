//! Independent sample and resource oracles for the modular wet path.
use shoal::{
    dsp::{Id, MAX_FRAMES, Rack},
    network::*,
};
use std::collections::HashSet;
fn rack(n: usize) -> Rack {
    let doc: serde_json::Value =
        serde_json::from_str(include_str!("m3/sessions/studio.json")).unwrap();
    let mut r: Rack = serde_json::from_value(doc["racks"][0]["plan"].clone()).unwrap();
    r.inputs.resize(n, r.inputs[0].clone());
    for (i, x) in r.inputs.iter_mut().enumerate() {
        x.port.id = Id(1000 + i as u128)
    }
    r
}
fn fresh() -> impl FnMut() -> Result<Id, String> {
    let mut id = 2000;
    move || {
        id += 1;
        Ok(Id(id))
    }
}
fn gain(id: u128, x: f32) -> Node {
    Node {
        id: Id(id),
        name: "Gain".into(),
        kind: Kind::Gain(x),
    }
}
fn blend(r: &Rack) -> Network {
    let mut g = Network::migrate(r, &mut []).unwrap();
    g.insert(gain(1, 2.), Some(0)).unwrap();
    g.insert(gain(2, 0.5), None).unwrap();
    g.connect(Pin(r.id, 0), Pin(Id(2), 0), &mut fresh())
        .unwrap();
    g.connect(Pin(Id(2), 0), Pin(r.id, 0), &mut fresh())
        .unwrap();
    g.cables[0].weight = 0.75;
    g.cables.last_mut().unwrap().weight = 0.25;
    g
}
fn check(g: &Network, r: &Rack) {
    let mut prog = g.compile(r, &[]).unwrap().allocate();
    for n in [256, 1, 1024, 97, 511, 32, 480, MAX_FRAMES] {
        let mut x: Vec<Vec<_>> = (0..r.inputs.len())
            .map(|i| {
                (0..n)
                    .map(|j| {
                        if j == 0 {
                            1.
                        } else if j < n / 2 {
                            0.
                        } else {
                            ((i + 1) as f32 * j as f32 * 0.1).sin()
                        }
                    })
                    .collect()
            })
            .collect();
        let mut want = x.clone();
        for y in &mut want[0] {
            *y = (*y as f64 * 1.625) as f32
        }
        prog.process(&mut x, n, |_, _| panic!()).unwrap();
        assert_eq!(x, want)
    }
}
#[test]
fn blend_roundtrips_and_copies() {
    for count in 1..=3 {
        let r = rack(count);
        let mut g = blend(&r);
        check(&g, &r);
        let mut alloc = fresh();
        let k = g
            .group(
                &HashSet::from([Id(1), Id(2)]),
                "Blend".into(),
                true,
                &mut alloc,
            )
            .unwrap();
        for _ in 0..2 {
            g = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
            check(&g, &r)
        }
        let t = Template {
            version: 1,
            root: g.node(k).unwrap().clone(),
            processors: vec![],
        };
        let saved = serde_json::to_vec(&t).unwrap();
        let copy = t.copy(&mut alloc).unwrap();
        let id = copy.root.id;
        g.insert(copy.root, None).unwrap();
        g.scope_mut(id).unwrap().nodes[0].kind = Kind::Gain(-1.);
        assert_eq!(serde_json::to_vec(&t).unwrap(), saved);
        assert_eq!(g.node(k), Some(&t.root));
        check(&g, &r);
        g.ungroup(k, &mut alloc).unwrap();
        check(&g, &r)
    }
}
#[test]
fn explicit_silence_swaps_and_cancel() {
    let r = rack(3);
    let mut g = Network::migrate(&r, &mut []).unwrap();
    g.cables[0].from.1 = 1;
    g.cables[1].from.1 = 0;
    g.cables[2].weight = 0.;
    for _ in 0..2 {
        let mut x = vec![vec![0.25], vec![0.125], vec![1.]];
        g.compile(&r, &[])
            .unwrap()
            .allocate()
            .process(&mut x, 1, |_, _| panic!())
            .unwrap();
        assert_eq!(x, vec![vec![0.125], vec![0.25], vec![0.]]);
        g.cables.pop();
    }
    let mut g = blend(&r);
    g.cables[0].weight = -0.25;
    g.cables.last_mut().unwrap().weight = 1.;
    let mut x = vec![vec![0.35; 97]; 3];
    g.compile(&r, &[])
        .unwrap()
        .allocate()
        .process(&mut x, 97, |_, _| panic!())
        .unwrap();
    assert_eq!(x[0], vec![0.; 97])
}
#[test]
fn invalid_and_nested_feedback() {
    let r = rack(1);
    let mut g = blend(&r);
    let mut alloc = fresh();
    let k = g
        .group(&HashSet::from([Id(1)]), "Child".into(), false, &mut alloc)
        .unwrap();
    for i in 0..5 {
        let mut h = g.clone();
        match i {
            0 => h.cables[0].from.1 = 99,
            1 => h.scope_mut(k).unwrap().nodes[0].id = k,
            2 => {
                h.connect(Pin(k, 0), Pin(k, 0), &mut alloc).unwrap();
                h.cables.last_mut().unwrap().weight = 0.;
            }
            3 => {
                h.scope_mut(k)
                    .unwrap()
                    .connect(Pin(Id(1), 0), Pin(Id(1), 0), &mut alloc)
                    .unwrap();
            }
            _ => h.cables.push(h.cables[0].clone()),
        }
        assert!(h.compile(&r, &[]).is_err(), "{i}")
    }
    check(&g, &r);
}
#[test]
fn expanded_limits() {
    let r = rack(1);
    let empty = || Network::migrate(&r, &mut []).unwrap();
    let mut g = empty();
    let mut alloc = fresh();
    for i in 1..=5 {
        g.insert(gain(i, 1.), Some(0)).unwrap();
        g.group(
            &g.nodes.iter().map(|n| n.id).collect(),
            "Layer".into(),
            true,
            &mut alloc,
        )
        .unwrap();
        assert_eq!(g.compile(&r, &[]).is_ok(), i <= 4)
    }
    let mut g = empty();
    for i in 1..=65 {
        g.insert(gain(i, 1.), None).unwrap();
        g.group(&HashSet::from([Id(i)]), "Layer".into(), true, &mut alloc)
            .unwrap();
        assert_eq!(g.compile(&r, &[]).is_ok(), i <= 64)
    }
    let mut g = empty();
    for i in 1..=257 {
        g.insert(gain(i, 1.), None).unwrap();
        if i >= 256 {
            assert_eq!(g.compile(&r, &[]).is_ok(), i == 256)
        }
    }
    let mut g = empty();
    g.cables.clear();
    for i in 1..=65 {
        g.insert(
            Node {
                id: Id(i),
                name: "Mixer".into(),
                kind: Kind::Mix,
            },
            None,
        )
        .unwrap()
    }
    for i in 1..=32 {
        for j in 33..=64 {
            g.cables.push(Cable::unity(Pin(Id(i), 0), Pin(Id(j), 0)))
        }
    }
    let start = std::time::Instant::now();
    let program = g.compile(&r, &[]).unwrap().allocate();
    println!(
        "1024 cables {:?} {} bytes",
        start.elapsed(),
        program.bytes()
    );
    g.cables.push(Cable::unity(Pin(Id(1), 0), Pin(Id(65), 0)));
    assert!(g.compile(&r, &[]).is_err());
}
#[test]
fn boundary_remap_is_checked_and_atomic() {
    let r = rack(2);
    let mut g = Network::migrate(&r, &mut []).unwrap();
    for i in 0..2 {
        g.insert(gain(i + 1, 1.), Some(i as usize)).unwrap()
    }
    let k = g
        .group(
            &HashSet::from([Id(1), Id(2)]),
            "Pair".into(),
            true,
            &mut fresh(),
        )
        .unwrap();
    let mut a = g.scope(k).unwrap().inputs.clone();
    let mut b = g.scope(k).unwrap().outputs.clone();
    let prior = g.clone();
    assert!(g.boundary(k, vec![], b.clone()).is_err());
    assert_eq!(prior, g);
    a.reverse();
    b.reverse();
    a[0].label = "Right".to_string();
    g.boundary(k, a, b).unwrap();
    let mut lanes = vec![vec![0.5], vec![-1.]];
    g.compile(&r, &[])
        .unwrap()
        .allocate()
        .process(&mut lanes, 1, |_, _| panic!())
        .unwrap();
    assert_eq!(lanes, vec![vec![0.5], vec![-1.]])
}
#[test]
fn fan_in_and_partial_sum() {
    let r = rack(1);
    let mut g = blend(&r);
    let mut alloc = fresh();
    g.insert(gain(3, 0.), None).unwrap();
    let src = Pin(Id(3), 0);
    let dst = Pin(Id(1), 0);
    g.connect(src, dst, &mut alloc).unwrap();
    let after = g.clone();
    assert_eq!(g.nodes.len(), 4);
    g.connect(src, dst, &mut alloc).unwrap();
    assert_eq!(g, after);
    check(&g, &r);
    g.group(&HashSet::from([Id(1)]), "Partial".into(), true, &mut alloc)
        .unwrap();
    assert_eq!(
        g.cables
            .iter()
            .filter(|e| e.to.0 == r.id)
            .map(|e| e.weight)
            .collect::<Vec<_>>(),
        [0.75, 0.25]
    );
    check(&g, &r);
}

fn plugin(index: u128, outputs: usize) -> shoal::plugins::Instance {
    use shoal::plugins::{Descriptor, Instance, Port};
    Instance {
        id: Id(index),
        inputs: vec![],
        outputs: vec![],
        controls: Default::default(),
        state: Default::default(),
        presets: Default::default(),
        plugin: Descriptor {
            name: "Test source".into(),
            format: "LADSPA".into(),
            label: "counter".into(),
            maker: "Fixture".into(),
            uid: 1,
            metadata: None,
            sha256: "0".repeat(64),
            ports: (0..=outputs)
                .map(|i| Port {
                    name: format!("Channel {i}"),
                    input: i == 0,
                    audio: true,
                    min: None,
                    max: None,
                    default: 0.,
                    integer: false,
                    toggle: false,
                    logarithmic: false,
                })
                .collect(),
        },
    }
}
#[test]
fn shared_producer_and_plane_ceiling() {
    let r = rack(1);
    let mut g = blend(&r);
    let node = |id| Node {
        id: Id(id),
        name: "Counter".into(),
        kind: Kind::Plugin,
    };
    g.insert(node(3), None).unwrap();
    for e in &mut g.cables {
        if e.from.0 == r.id {
            e.from.0 = Id(3)
        }
    }
    g.connect(Pin(r.id, 0), Pin(Id(3), 0), &mut fresh())
        .unwrap();
    let mut program = g.compile(&r, &[plugin(3, 1)]).unwrap().allocate();
    let mut calls = 0;
    for n in [256, 97, 1024, 2048] {
        let mut lanes = vec![vec![1.; n]];
        program
            .process(&mut lanes, n, |i, _| {
                assert_eq!(i, 0);
                calls += 1;
                Ok(0)
            })
            .unwrap();
        assert_eq!(lanes[0], vec![1.625; n]);
    }
    assert_eq!(calls, 4);
    let mut g = Network::migrate(&r, &mut []).unwrap();
    let mut units = vec![];
    for i in 1..=15 {
        g.insert(node(i), None).unwrap();
        units.push(plugin(i, 127));
    }
    // 2 source + 1905 outputs + 127 local + 14 weighted sends.
    for i in 1..=15 {
        g.cables.push(Cable {
            from: Pin(r.id, 0),
            to: Pin(Id(i), 0),
            weight: 2.,
        });
        if i == 14 {
            assert_eq!(
                g.compile(&r, &units).unwrap().allocate().bytes(),
                PLANES * MAX_FRAMES * 4
            )
        }
    }
    assert!(g.compile(&r, &units).is_err());
    for i in 16..=17 {
        g.insert(node(i), None).unwrap();
        units.push(plugin(i, 1));
        let small: Vec<_> = (1..=i).map(|k| plugin(k, 1)).collect();
        assert_eq!(g.compile(&r, &small).is_ok(), i == 16)
    }
}
