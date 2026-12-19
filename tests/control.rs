mod dsp;
use Operation::*;
use Value::*;
use dsp::*;
use shoal::dsp::*;

#[test]
fn identity_metadata_and_validation() {
    let mut r = rack(2, 2);
    let (mut c, _e) = prepare(&r, 48000).unwrap();
    let trim = addr(Key::Trim);
    let m = c.metadata().iter().find(|m| m.address == trim).unwrap();
    assert!(m.adjustable && m.readable && m.committable);
    assert_eq!(
        (m.unit, m.range, m.default),
        (Unit::Decibels, Some((-90., 24.)), Number(0.))
    );
    let mute = addr(Key::Mute);
    assert_eq!(
        c.apply(mute, Adjust(Switch(false))),
        Err(Error::WrongAccess)
    );
    for v in [
        Number(f32::NAN),
        Number(f32::INFINITY),
        Number(-91.),
        Number(24.01),
        Switch(true),
    ] {
        assert_eq!(c.apply(trim, Commit(v)), Err(Error::InvalidValue));
    }
    assert_eq!(c.apply(mute, Commit(Number(0.))), Err(Error::InvalidValue));
    for a in [
        Address {
            rack: Id(42),
            ..trim
        },
        Address {
            processor: Id(42),
            ..trim
        },
        addr(Key::Send(Id(2))),
    ] {
        assert_eq!(c.apply(a, Commit(Number(0.))), Err(Error::UnknownParameter));
    }
    let key = addr(Key::Send(Id(1)));
    assert_eq!(
        c.apply(key, Adjust(Number(-1.01))),
        Err(Error::InvalidValue)
    );
    assert_eq!(c.status().published, 0);
    let name = r.inputs[0].port.machine_name();
    r.inputs[0].port.label = "renamed".into();
    c.replace(&r).unwrap();
    r.inputs.reverse();
    assert_eq!(c.replace(&r), Err(Error::BoundaryChanged));
    assert_eq!(name, r.inputs[1].port.machine_name());
    let (mut other, _) = prepare(&r, 44100).unwrap();
    assert_eq!(other.feedback(key).unwrap().desired, Number(1.));
    assert_eq!(c.status().published, 1);
}

#[test]
fn saturation_and_explicit_commit() {
    let r = rack(1, 1);
    let (mut c, mut e) = prepare(&r, 48000).unwrap();
    let a = addr(Key::Trim);
    for db in 1..=QUEUE {
        assert_eq!(c.apply(a, Commit(Number(db as f32))), Ok(Some(db as u64)));
    }
    for i in 0..10000 {
        assert_eq!(c.apply(a, Adjust(Number((i % 10) as f32))), Ok(None));
    }
    assert_eq!(c.status().coalesced, 9999);
    assert_eq!(c.flush(), Err(Error::Busy));
    assert_eq!(c.apply(a, Commit(Number(12.))), Err(Error::Busy));
    let f = c.feedback(a).unwrap();
    assert_eq!(
        (f.committed, f.desired, f.applied_target),
        (Number(4.), Number(9.), Some(Number(0.)))
    );
    assert_eq!(c.status().refused, 2);
    let mut tick = |n| {
        e.render(
            48000,
            n,
            true,
            &[Input::Disconnected],
            &mut [Output::Disconnected],
        )
        .unwrap()
    };
    for db in 1..=QUEUE {
        tick(1);
        let f = c.feedback(a).unwrap();
        assert_eq!(
            (f.applied_target, f.sequence),
            (Some(Number(db as f32)), db as u64)
        );
        assert!(c.status().ramping);
        c.collect();
    }
    assert_eq!(c.flush(), Ok(Some(5)));
    tick(240);
    assert_eq!(c.status().settled, 5);
    assert_eq!(c.feedback(a).unwrap().committed, Number(4.));
    assert_eq!(c.replace(&r), Err(Error::TransientActive));
    c.apply(a, Cancel).unwrap();
    tick(240);
    assert_eq!(c.feedback(a).unwrap().applied_target, Some(Number(4.)));
    c.collect();
    c.apply(a, Adjust(Number(-90.))).unwrap();
    c.apply(a, Commit(Number(-90.))).unwrap();
    assert_eq!(c.flush(), Ok(None));
    tick(240);
    let f = c.feedback(a).unwrap();
    assert_eq!(
        (f.committed, f.applied_target),
        (Number(-90.), Some(Number(-90.)))
    );
    c.safety_stop();
    assert_eq!(c.apply(a, Cancel), Err(Error::Faulted));
}

#[test]
fn reject_before_publication() {
    let r = rack(1, 1);
    let (mut c, _e) = prepare(&r, 48000).unwrap();
    let reject = |c: &mut Control, edit: fn(&mut Rack), error| {
        let mut bad = r.clone();
        edit(&mut bad);
        assert_eq!(c.replace(&bad), Err(error));
        assert_eq!(c.status().published, 0);
    };
    reject(&mut c, |r| r.id = Id(0), Error::InvalidId);
    reject(&mut c, |r| r.outputs[0].port.id = Id(1), Error::InvalidId);
    reject(
        &mut c,
        |r| r.inputs[0].port.label = " ".into(),
        Error::InvalidPort,
    );
    reject(
        &mut c,
        |r| r.inputs[0].port.channel = Some("x".repeat(129)),
        Error::InvalidPort,
    );
    reject(
        &mut c,
        |r| r.outputs[0].sends[0].source = Id(42),
        Error::MissingSource,
    );
    reject(
        &mut c,
        |r| r.outputs[0].dry_input = Some(Id(100)),
        Error::MissingSource,
    );
    reject(
        &mut c,
        |r| r.outputs[0].sends = vec![r.outputs[0].sends[0]; 2],
        Error::DuplicateSend,
    );
    reject(
        &mut c,
        |r| {
            r.stages = vec![
                Processor {
                    id: Id(3),
                    stage: Stage::Gain {
                        source: Id(2),
                        db: 0.,
                    },
                },
                Processor {
                    id: Id(2),
                    stage: Stage::Mix(vec![Send {
                        source: Id(3),
                        coefficient: 0.,
                    }]),
                },
            ]
        },
        Error::Cycle,
    );
    reject(
        &mut c,
        |r| r.inputs[0].gain_db = f32::NAN,
        Error::InvalidValue,
    );
    reject(&mut c, |r| r.outputs[0].trim_db = -91., Error::InvalidValue);
    reject(
        &mut c,
        |r| r.outputs[0].sends[0].coefficient = 1.1,
        Error::InvalidValue,
    );
    reject(
        &mut c,
        |r| r.outputs[0].sends = vec![r.outputs[0].sends[0]; MAX_SENDS + 1],
        Error::Limit,
    );
    reject(
        &mut c,
        |r| {
            r.stages = vec![
                Processor {
                    id: Id(2),
                    stage: Stage::Mix(vec![])
                };
                MAX_STAGES + 1
            ]
        },
        Error::Limit,
    );
    for bad in [
        rack(0, 1),
        rack(1, 0),
        rack(MAX_PORTS + 1, 1),
        rack(1, MAX_PORTS + 1),
    ] {
        assert!(matches!(prepare(&bad, 48000), Err(Error::Limit)));
    }
    assert!(matches!(prepare(&r, 0), Err(Error::InvalidRate)));
}

#[test]
fn fault_latch_and_buffer_extents() {
    let mut r = rack(1, 1);
    r.outputs[0].bypass = true;
    r.outputs[0].dry_input = Some(Id(1));
    for (rate, n, continuous, input, error) in [
        (48000, 4, true, Input::Missing, Error::MissingBuffer),
        (48000, 4, true, Input::Audio(&[1.; 3]), Error::MissingBuffer),
        (44100, 4, true, Input::Audio(&[1.; 4]), Error::InvalidRate),
        (
            48000,
            4,
            false,
            Input::Audio(&[1.; 4]),
            Error::Discontinuity,
        ),
        (
            48000,
            MAX_FRAMES + 1,
            true,
            Input::Disconnected,
            Error::InvalidBlock,
        ),
    ] {
        let (c, mut e) = prepare(&r, 48000).unwrap();
        let mut y = [9.; 6];
        assert_eq!(
            e.render(rate, n, continuous, &[input], &mut [Output::Audio(&mut y)]),
            Err(error)
        );
        assert_eq!(y[..4], [0.; 4]);
        if n == 4 {
            assert_eq!(y[4..], [9.; 2]);
        }
        assert!(c.status().faulted && c.meters().is_none());
        assert_eq!(
            e.render(
                48000,
                6,
                true,
                &[Input::Audio(&[1.; 6])],
                &mut [Output::Audio(&mut y)]
            ),
            Err(Error::SafetyStop)
        );
        assert_eq!(y, [0.; 6]);
    }
    let (c, mut e) = prepare(&r, 48000).unwrap();
    let mut y = [9.; 240];
    for x in [
        Input::Audio(&[1.; 240]),
        Input::Disconnected,
        Input::Audio(&[0.5; 240]),
    ] {
        let expected = if let Input::Audio(b) = x { b[239] } else { 0. };
        e.render(48000, 240, true, &[x], &mut [Output::Audio(&mut y)])
            .unwrap();
        assert_eq!(y[239], expected);
        if expected == 0. {
            assert_eq!(y, [0.; 240])
        }
    }
    let mut short = [9.; 2];
    assert_eq!(
        e.render(
            48000,
            4,
            true,
            &[Input::Disconnected],
            &mut [Output::Audio(&mut short)]
        ),
        Err(Error::MissingBuffer)
    );
    assert_eq!(short, [0.; 2]);
    drop(c);
    let (c, mut e) = prepare(&r, 48000).unwrap();
    drop(c);
    assert_eq!(
        e.render(
            48000,
            240,
            true,
            &[Input::Audio(&[1.; 240])],
            &mut [Output::Audio(&mut y)]
        ),
        Err(Error::SafetyStop)
    );
    assert_eq!(y, [0.; 240]);
}

#[test]
fn concurrent_feedback_tracks_rendered_sequence() {
    let (mut c, mut e) = prepare(&rack(1, 1), 48000).unwrap();
    let audio = std::thread::spawn(move || {
        let mut y = [0.; 32];
        loop {
            let block = e.render(
                48000,
                32,
                true,
                &[Input::Audio(&[1.; 32])],
                &mut [Output::Audio(&mut y)],
            );
            if block == Err(Error::SafetyStop) {
                assert_eq!(y, [0.; 32]);
                break;
            }
            block.unwrap();
            assert!(y.iter().all(|x| (0.0..=1.0).contains(x)));
        }
        e
    });
    let a = addr(Key::Mute);
    let mut sent = 0_u64;
    let mut applied = 0;
    let mut window = 0;
    let start = std::time::Instant::now();
    while c.status().settled < 2000 || window == 0 {
        assert!(start.elapsed().as_secs() < 30);
        c.collect();
        if sent < 2000 {
            match c.apply(a, Commit(Switch(sent.is_multiple_of(2)))) {
                Ok(Some(seq)) => {
                    sent += 1;
                    assert_eq!(sent, seq);
                }
                Err(Error::Busy) => std::thread::yield_now(),
                other => panic!("{other:?}"),
            }
        }
        let f = c.feedback(a).unwrap();
        assert!((applied..=sent).contains(&f.sequence));
        applied = f.sequence;
        assert_eq!(f.applied_target, Some(Switch(applied % 2 == 1)));
        if let Some(m) = c.meters() {
            assert!(m.window >= window);
            window = m.window;
            assert_eq!((m.inputs[0].peak, m.inputs[0].rms), (1., 1.));
            assert!(m.outputs[0].rms <= m.outputs[0].peak + 1e-12);
        }
    }
    c.safety_stop();
    drop(audio.join().unwrap());
}
