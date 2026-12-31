use super::*;
use shoal::dsp::{Id, Inlet, Input, Outlet, Output, Port, prepare};

fn rack(base: u128, n: usize, m: usize) -> Rack {
    let port = |i: usize| Port {
        id: Id(base + 1 + i as u128),
        label: format!("Bus {i}"),
        channel: None,
    };
    Rack {
        id: Id(base),
        inputs: (0..n)
            .map(|i| Inlet {
                port: port(i),
                gain_db: 0.,
            })
            .collect(),
        outputs: (n..n + m)
            .map(|i| Outlet {
                mute: false,
                ..Outlet::muted(port(i))
            })
            .collect(),
        stages: vec![],
        master: Default::default(),
        returns: None,
        midi: None,
    }
}
fn apply(r: &Rack, tx: &Transaction) -> Rack {
    let (op, data) = tx.command(r).unwrap();
    assert_eq!(op, "rack-map");
    serde_json::from_str::<MapEdit>(&data)
        .unwrap()
        .propose(r)
        .unwrap()
}
fn render(i: usize, [l, r]: [f32; 2]) -> [f32; 2] {
    let base = rack(100, 2, 2);
    let (rows, cols) = axes(&base);
    let tx = plan(
        &base,
        &first(&rows, 2),
        &first(&cols, 2),
        &stereo_columns(&STEREO[i]),
        2,
    )
    .unwrap();
    let mix = apply(&base, &tx);
    assert!(
        mix.outputs
            .iter()
            .flat_map(|o| &o.sends)
            .all(|s| s.coefficient != 0.)
    );
    let (_control, mut dsp) = prepare(&mix, 48000).unwrap();
    let mut left = [0.; 1024];
    let mut right = [0.; 1024];
    dsp.render(
        48000,
        1024,
        true,
        &[Input::Audio(&[l; 1024]), Input::Audio(&[r; 1024])],
        &mut [Output::Audio(&mut left), Output::Audio(&mut right)],
    )
    .unwrap();
    [left[1023], right[1023]]
}
#[test]
fn factory_audio() {
    let expected = [
        [0.5, 0.25],
        [0.375, 0.375],
        [0.25, 0.5],
        [0.4375, 0.3125],
        [0.3125, 0.0625],
        [0.125, 0.125],
        [0.375, 0.125],
        [0.75, 0.25],
        [-0.5, -0.25],
        [-0.5, 0.25],
        [0.5, -0.25],
    ];
    assert_eq!(expected.len(), STEREO.len());
    for (i, result) in expected.into_iter().enumerate() {
        assert_eq!(render(i, [0.5, 0.25]), result, "{}", STEREO[i].0);
    }
    assert_eq!(render(5, [0.7, 0.7]), [0., 0.]);
    assert_eq!(render(1, [0.7, -0.7]), [0., 0.]);
    for pair in [[0.5, -0.75], [0.125, 0.25], [0., 1.], [-1., 0.]] {
        assert_eq!(render(7, render(6, pair)), pair);
    }
}

#[test]
fn region_and_exact_undo() {
    let mut base = rack(50, 4, 4);
    base.inputs[0].gain_db = -5.;
    for o in &mut base.outputs {
        o.trim_db = -3.;
        o.dry_input = Some(Id(51));
        o.bypass = true;
        o.mute = true;
        o.sends = (51..55)
            .map(|n| Send {
                source: Id(n),
                coefficient: 0.125,
            })
            .collect();
    }
    let rows = vec![Some(Id(53)), Some(Id(51))];
    let cols = vec![Some(Id(58)), Some(Id(56))];
    let tx = plan(&base, &rows, &cols, &stereo_columns(&STEREO[5]), 2).unwrap();
    let next = apply(&base, &tx);
    let mut expected = base.clone();
    for i in [1, 3] {
        let sends = &mut expected.outputs[i].sends;
        sends[0] = Send {
            source: Id(53),
            coefficient: 0.5,
        };
        sends[2] = Send {
            source: Id(51),
            coefficient: -0.5,
        };
    }
    assert_eq!(next, expected);
    assert_eq!(apply(&next, &tx.inverse(&next).unwrap()), base);
    assert!(tx.inverse(&base).is_none());
    assert!(tx.command(&next).is_none());
    let mut bad = tx.after.clone();
    bad.matrix = false;
    assert!(bad.propose(&base).is_err());
    bad.matrix = true;
    bad.outputs[1].dry_input = None;
    assert!(bad.propose(&base).is_err());
    let mut bad = tx.after.clone();
    bad.outputs[1].sends[0].coefficient = 1.01;
    assert!(bad.propose(&base).is_err());
    assert!(
        plan(
            &base,
            &rows,
            &vec![cols[0], cols[0]],
            &stereo_columns(&STEREO[0]),
            2
        )
        .is_err()
    );
    assert!(
        plan(
            &base,
            &rows,
            &vec![cols[0], Some(Id(80))],
            &stereo_columns(&STEREO[0]),
            2
        )
        .is_err()
    );
}

#[test]
fn saved_mapping_tracks_identity_and_reuses_explicitly() {
    let path = std::env::temp_dir()
        .join(crate::session::uuid().unwrap())
        .join("library.json");
    let mut lib = Library::load(path.clone()).unwrap();
    let mut stale = Library::load(path.clone()).unwrap();
    let mut base = rack(10, 2, 3);
    base.outputs[1].sends = vec![
        Send {
            source: Id(12),
            coefficient: -0.75,
        },
        Send {
            source: Id(11),
            coefficient: 0.,
        },
    ];
    lib.update(|v| v.push(Preset::capture("Test".into(), &base)))
        .unwrap();
    assert!(stale.update(|_| {}).is_err());
    lib.update(|v| v[0].name = "Named".into()).unwrap();
    let mut loaded = Library::load(path.clone()).unwrap();
    let item = &loaded.items[0];
    assert_eq!(item.name, "Named");
    let mut target = base.clone();
    target.outputs[1].sends.clear();
    target.inputs.reverse();
    target.inputs[0].port.label = "Renamed".into();
    target.outputs.swap(0, 1);
    let (src, dst) = axes(&target);
    let tx = plan(
        &target,
        &by_id(&item.sources, &src),
        &by_id(&item.outputs, &dst),
        &item.columns,
        2,
    )
    .unwrap();
    assert_eq!(apply(&target, &tx).outputs[0], base.outputs[1]);
    let other = rack(80, 3, 4);
    let (src, dst) = axes(&other);
    assert!(
        plan(
            &other,
            &by_id(&item.sources, &src),
            &by_id(&item.outputs, &dst),
            &item.columns,
            2
        )
        .is_err()
    );
    let tx = plan(&other, &first(&src, 2), &first(&dst, 3), &item.columns, 2).unwrap();
    let mix = apply(&other, &tx);
    assert_eq!(
        mix.outputs[1].sends,
        vec![
            Send {
                source: Id(82),
                coefficient: -0.75
            },
            Send {
                source: Id(81),
                coefficient: 0.
            }
        ]
    );
    assert!(
        plan(
            &rack(80, 2, 2),
            &first(&src, 2),
            &first(&dst, 3),
            &item.columns,
            2
        )
        .is_err()
    );
    assert!(loaded.update(|v| v[0].columns[0].push((9, 1.))).is_err());
    loaded.update(Vec::clear).unwrap();
    assert!(Library::load(path.clone()).unwrap().items.is_empty());
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn simultaneous_crossfade_leaves_monitor_unchanged() {
    let mut base = rack(10, 2, 3);
    for (i, o) in base.outputs.iter_mut().enumerate() {
        o.sends.push(Send {
            source: Id(if i == 1 { 12 } else { 11 }),
            coefficient: 1.,
        });
    }
    let (rows, cols) = axes(&base);
    let tx = plan(
        &base,
        &first(&rows, 2),
        &first(&cols, 2),
        &stereo_columns(&STEREO[2]),
        2,
    )
    .unwrap();
    let next = apply(&base, &tx);
    let (mut control, mut dsp) = prepare(&base, 48000).unwrap();
    let mut block = || {
        let (mut l, mut r, mut monitor) = ([0.; 1024], [0.; 1024], [0.; 1024]);
        dsp.render(
            48000,
            1024,
            true,
            &[Input::Audio(&[0.5; 1024]), Input::Audio(&[-0.5; 1024])],
            &mut [
                Output::Audio(&mut l),
                Output::Audio(&mut r),
                Output::Audio(&mut monitor),
            ],
        )
        .unwrap();
        (l, r, monitor)
    };
    assert_eq!(block().0[1023], 0.5);
    for (mix, end) in [(&next, -0.5), (&base, 0.5)] {
        control.replace(mix).unwrap();
        let (l, r, monitor) = block();
        assert_eq!(l[1023], end);
        assert!(l.iter().zip(r).all(|(a, b)| *a == -b));
        assert_eq!(monitor, [0.5; 1024]);
        control.collect();
    }
}
