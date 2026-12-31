use super::*;

fn fixture() -> Session {
    let mut s = Session::new().unwrap();
    let pin = json!({"name":"Volume","audio":false,"input":true,"min":0,"max":1,"default":0.5,"integer":false,"toggle":false,"logarithmic":false});
    let d = json!({"name":"Missing synth","format":"VST3","maker":"Test","label":"test","uid":1,"sha256":"a".repeat(64),"ports":[pin],
        "lv2":{"pins":[{"key":"param-7","kind":"control"}],"editor":true,"midi":true,"stateful":true,"factory":{}}});
    let state = json!({"component":{"kind":"bytes-v1:test","value":"0123456789abcdef"}});
    let controls = json!({"param-7":0.12345679});
    s.chains=Some(serde_json::from_value(json!([{"rack":Id(1),"network":{"id":Id(1),"inputs":[],"outputs":[],"nodes":[],"cables":[]},
        "processors":[{"id":Id(2),"plugin":d,"controls":controls,"inputs":[],"outputs":[],"state":state,"presets":{"First":{"controls":controls,"state":state}}}]}])).unwrap());
    s
}
fn reply(s: &Session, q: String) -> Result<Value> {
    let m = ipc::Message {
        version: 1,
        op: "canvas-details".into(),
        session: "test".into(),
        argument: Some(q),
        edit: false,
        release: false,
        remote: Default::default(),
        expect: None,
    };
    let v = details(s, &view(s), "test", &m)?;
    let bytes = ipc::frame(&v);
    assert!(bytes.len() <= ipc::FRAME);
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}
#[test]
fn subscription_fetches_exact_missing_parts_and_scopes_reconnects() {
    let mut s = fixture();
    let mut cache = Cache::default();
    let wire = view(&s);
    assert!(serde_json::from_value::<Session>(wire.clone()).is_err());
    assert!(!wire.to_string().contains("0123456789abcdef"));
    assert_eq!(wire["chains"][0]["processors"][0]["state_bytes"], 8);
    let mut count = 0;
    for round in 0..4 {
        if round == 1 {
            s.revision += 1;
            let c = &mut s.chains.as_mut().unwrap()[0];
            c.processors[0].set("param-7", 0.23).unwrap();
            let mut copy = c.processors[0].clone();
            copy.id = Id(3);
            c.processors.push(copy);
        }
        if round == 2 {
            s.revision += 1;
            s.chains.as_mut().unwrap()[0].processors[0]
                .state
                .get_mut("component")
                .unwrap()
                .value = json!("deadbeef");
        }
        if round == 3 {
            cache = Cache::default()
        }
        let got = cache
            .resolve(view(&s), "test", |query| {
                let v = reply(&s, query)?;
                count += v["parts"].as_array().unwrap().len();
                Ok(v)
            })
            .unwrap()
            .unwrap();
        assert_eq!(got, s);
        assert_eq!(count, [2, 2, 3, 7][round]);
    }
}
#[test]
fn stale_and_wrong_details_never_produce_a_document() {
    let mut s = fixture();
    let wire = view(&s);
    s.revision += 1;
    assert!(
        Cache::default()
            .resolve(wire, "test", |q| reply(&s, q))
            .unwrap()
            .is_none()
    );
    assert!(
        Cache::default()
            .resolve(view(&s), "other", |q| reply(&s, q))
            .is_err()
    );
    assert!(
        Cache::default()
            .resolve(view(&s), "test", |q| {
                let mut v = reply(&s, q)?;
                v["parts"][0]["descriptor"]["name"] = json!("Different");
                Ok(v)
            })
            .is_err()
    );
}
#[test]
fn graph_references_preserve_library_and_layout_cannot_replace_chains() {
    let mut s = fixture();
    let mut c = s.chains.as_ref().unwrap()[0].clone();
    let mut added = c.processors[0].clone();
    added.id = Id(3);
    c.processors.push(added);
    let edit = Edit::Modular {
        chain: Box::new(c),
        unity: false,
    };
    let wire = encode_edit(&edit, &s);
    let parsed = decode_edit(&wire, &s).unwrap();
    let reordered =
        serde_json::to_string_pretty(&serde_json::from_str::<Value>(&wire).unwrap()).unwrap();
    assert_eq!(json!(decode_edit(&reordered, &s).unwrap()), json!(edit));
    assert_eq!(
        json!(decode_edit(&serde_json::to_string(&edit).unwrap(), &s).unwrap()),
        json!(edit)
    );
    assert_eq!(json!(edit), json!(parsed));
    assert_eq!(
        serde_json::from_str::<Value>(&wire).unwrap()["processors"][0]["keep"],
        json!(Id(2))
    );
    let l = encode_layout(&s).unwrap();
    assert!(!l.contains("component"));
    assert!(decode_layout(&l, &s).is_err()); // incomplete synthetic rack
    assert!(decode_layout(&json!({"layout_v2":s}).to_string(), &s).is_err());
    s.revision += 1;
    assert!(decode_edit(&wire, &s).is_err());
    let mut s: Session =
        serde_json::from_str(include_str!("../../../tests/m4/empty.json")).unwrap();
    let l = encode_layout(&s).unwrap();
    assert_eq!(decode_layout(&l, &s).unwrap(), s);
    s.revision += 1;
    assert!(decode_layout(&l, &s).is_err());
}

#[cfg(feature = "private-d5")]
#[test]
fn scalar_requires_exact_predecessor_and_falls_back_for_other_changes() {
    use shoal::plugins::{
        Job,
        diagnostic::{Request, Scalar},
    };
    let proc = fixture().chains.unwrap().remove(0).processors.remove(0);
    let plan =
        serde_json::from_str::<Value>(include_str!("../../../tests/m3/sessions/studio.json"))
            .unwrap()["racks"][0]["plan"]
            .take();
    let job:Job=serde_json::from_value(json!({"generation":5,"rate":48000,"paths":["/test"],"plan":plan,"processors":[proc.processing_copy()]})).unwrap();
    assert!(!json!(job).to_string().contains("presets"));
    assert_eq!(job.processors[0].state, proc.state);
    assert_eq!(proc.presets.len(), 1);
    let mut base = Request {
        idle: false,
        job: job.clone(),
        inputs: 0,
        outputs: 3,
        sequence: 1,
    };
    let mut next = Request {
        idle: true,
        job,
        inputs: 1,
        outputs: 2,
        sequence: 2,
    };
    next.job.processors[0].set("param-7", 0.25).unwrap();
    let delta = || Scalar::between(&base.job, &next).unwrap();
    let wire = json!(delta());
    assert_eq!(json!(delta().expand(&base).unwrap()), json!(next));
    let rejected = |b: &Request| {
        serde_json::from_value::<Scalar>(wire.clone())
            .unwrap()
            .expand(b)
            .is_err()
    };
    assert!(rejected(&next));
    base.job.generation += 1;
    assert!(rejected(&base));
    assert!(Scalar::between(&base.job, &next).is_none());
    base.job.generation -= 1;
    next.job.processors[0].state.clear();
    assert!(Scalar::between(&base.job, &next).is_none());
    base.job.processors[0].set("param-7", 0.75).unwrap();
    assert!(rejected(&base));
}

#[test]
fn exact_stream_sharing_and_paged_presets_round_trip() {
    let mut s = fixture();
    let t = &mut s.chains.as_mut().unwrap()[0].processors[0];
    t.state
        .insert("controller".into(), t.state["component"].clone());
    t.presets.clear();
    let mut cache = Cache::default();
    let got = cache
        .resolve(view(&s), "test", |q| {
            let v = reply(&s, q)?;
            assert!(
                v["parts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|p| p["shared"].is_object())
            );
            Ok(v)
        })
        .unwrap()
        .unwrap();
    assert_eq!(got, s);
    let t = &mut s.chains.as_mut().unwrap()[0].processors[0];
    t.presets.insert(
        "Copy".into(),
        Snapshot {
            controls: t.controls.clone(),
            state: t.state.clone(),
        },
    );
    assert_eq!(
        cache
            .resolve(view(&s), "test", |_| panic!("already cached"))
            .unwrap()
            .unwrap(),
        s
    );
    // Exercise framing separately from session admission with deliberately
    // large, non-runnable fixture data. Equal lengths do not imply equality.
    let t = &mut s.chains.as_mut().unwrap()[0].processors[0];
    t.state.get_mut("controller").unwrap().value = json!("0123456789abcdee");
    for n in 0..10 {
        let mut state = t.state.clone();
        state.get_mut("component").unwrap().value = json!(format!("{n}{}", "a".repeat(450000)));
        t.presets.insert(
            n.to_string(),
            Snapshot {
                state,
                controls: t.controls.clone(),
            },
        );
    }
    let mut pages = 0;
    let got = cache
        .resolve(view(&s), "test", |q| {
            pages += 1;
            reply(&s, q)
        })
        .unwrap()
        .unwrap();
    assert_eq!(pages, 2);
    assert_eq!(got, s);
}

#[test]
fn complete_large_bank_reconnects_and_reuses_only_validated_views() {
    let mut s = session::effect_session();
    let t = &mut s.chains.as_mut().unwrap()[0].processors[0];
    for n in 0..10 {
        let mut state = t.state.clone();
        let prop = state.get_mut("component").unwrap();
        prop.kind = "bytes-v1".into();
        prop.value = json!(format!("{n:02x}{}", "ab".repeat(446099)));
        shoal::plugins::seal_streams(&mut state);
        t.presets.insert(
            n.to_string(),
            Snapshot {
                controls: t.controls.clone(),
                state,
            },
        );
    }
    assert!(s.encode().unwrap().len() > 8 * 1024 * 1024);
    let projection = view(&s);
    for _ in 0..2 {
        let mut cache = Subscription::default();
        let mut pages = 0;
        let got = cache
            .resolve(projection.clone(), "test", |q| {
                pages += 1;
                reply(&s, q)
            })
            .unwrap()
            .unwrap();
        assert!(pages >= 3);
        assert_eq!(*got, s);
        let warm = cache
            .resolve(projection.clone(), "test", |_| panic!("unchanged snapshot"))
            .unwrap()
            .unwrap();
        assert!(Arc::ptr_eq(&got, &warm));
        let mut changed = projection.clone();
        changed["layout"]["uuid"] = json!("invalid");
        assert!(cache.resolve(changed, "test", |_| panic!()).is_err());
    }
}

/// Studio-scale management exercise. Synthetic state, no plugin or device I/O.
#[cfg(feature = "production")]
#[test]
#[ignore = "run in release mode to measure session reconstruction"]
fn universal_studio_capacity() {
    use crate::session::racks::{
        self,
        ports::{Inverse, expanded},
    };
    use shoal::{
        network::{Kind, Node},
        plugins,
    };
    use std::time::Instant;
    let mut s = session::effect_session();
    s.routes.clear();
    s.nodes
        .retain(|n| n.key == s.racks.as_ref().unwrap()[0].plan.id.to_string());
    s.racks.as_mut().unwrap().truncate(1);
    let d = expanded(&s.racks.as_ref().unwrap()[0]);
    let id = d.plan.id;
    s = racks::configure(&s, id, Some(d), false).unwrap().0;

    for _ in 1..6 {
        racks::duplicate(&mut s, id).unwrap();
    }
    for (i, c) in s.chains.as_mut().unwrap().iter_mut().enumerate() {
        let g = c.network.as_mut().unwrap();
        if i < 4 {
            let mut fx = c.processors[1].clone();
            fx.id = Id(4000 + i as u128);
            g.insert(
                Node {
                    id: fx.id,
                    name: "Extra effect".into(),
                    kind: Kind::Plugin,
                },
                Some(1),
            )
            .unwrap();
            c.processors.push(fx);
        }
        let p = &mut c.processors[0];
        p.plugin.name = format!("Instrument {i}");
        let meta = p.plugin.metadata.as_mut().unwrap();
        meta.midi = true;
        for j in 0..if i < 4 { 2442 } else { 600 } {
            p.plugin.ports.push(plugins::Port {
                name: format!("Parameter {j}"),
                input: true,
                audio: false,
                min: Some(0.),
                max: Some(1.),
                default: 0.5,
                toggle: false,
                integer: false,
                logarithmic: false,
            });
            meta.pins.push(plugins::Pin {
                key: format!("param-{j}"),
                kind: "control".into(),
                ..Default::default()
            });
        }
        p.controls = Instance::defaults(&p.plugin);
        p.presets.clear();
        for n in 0..=10 {
            let mut state = State::new();
            let bytes = if i < 4 { 146589 } else { 446100 };
            let stream = Property {
                kind: "bytes-v1".into(),
                value: json!(format!("{i:02x}{n:02x}{}", "ab".repeat(bytes - 2))),
            };
            state.insert("component".into(), stream.clone());
            if i < 4 {
                state.insert("controller".into(), stream);
            }
            plugins::seal_streams(&mut state);
            if n == 0 {
                p.state = state
            } else {
                p.presets.insert(
                    format!("Patch {n}"),
                    Snapshot {
                        state,
                        controls: p.controls.clone(),
                    },
                );
            }
        }
    }
    let mut d = s.racks.as_ref().unwrap()[0].clone();
    let inverse = Inverse::capture(&s, id).unwrap();
    for k in [51, 52] {
        let mut input = d.plan.inputs[0].clone();
        input.port.id = Id(k);
        d.plan.inputs.push(input);
    }
    let request = serde_json::to_vec(&d).unwrap().len();
    let now = Instant::now();
    let (mut next, _) = racks::configure(&s, id, Some(d), false).unwrap();
    next.revision += 1;
    let edit = now.elapsed();
    let projection = view(&next);
    let status = ipc::frame(&projection).len();
    assert!(status < ipc::FRAME);
    let mut largest = 0;
    let at = Instant::now();
    let got = Subscription::default()
        .resolve(projection, "test", |q| {
            let v = reply(&next, q)?;
            largest = largest.max(ipc::frame(&v).len());
            Ok(v)
        })
        .unwrap()
        .unwrap();
    let attach = at.elapsed();
    assert_eq!(*got, next);
    let (mut back, _) = inverse.apply(&got).unwrap();
    back.revision = s.revision;
    assert_eq!(back, s);
    racks::duplicate(&mut back, id).unwrap();
    let bytes = back.encode().unwrap();
    assert_eq!(Session::decode(&bytes).unwrap(), back);
    eprintln!(
        "six={} copy={} edit={edit:?} attach={attach:?} request={request} canvas={status} largest={largest}",
        s.encode().unwrap().len(),
        bytes.len()
    );
}
