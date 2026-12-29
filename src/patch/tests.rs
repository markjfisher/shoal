//! Faults injected at the creation-proxy and observed snapshot boundaries.
use super::*;
use crate::model::{Direction, Inventory, Record};
struct Fake(u32);
impl Creation for Fake {
    fn global(&self) -> Result<Option<u32>, String> {
        Ok(Some(self.0))
    }
}
fn add(inv: &mut Inventory, id: u32, facts: Facts) -> Token {
    let k = inv.announce(id);
    inv.update(k, |_| Record {
        id,
        serial: None,
        permissions: 0o700,
        facts,
    });
    k
}
fn port(node: u32, channel: &str, direction: Direction) -> Facts {
    Facts::Port {
        node: Some(node),
        direction,
        channel: Some(channel.into()),
        format: None,
        media: Some(Media::Audio),
        local_id: None,
        name: None,
        physical: None,
        monitor: None,
        alsa_card: None,
    }
}
fn fixture() -> Inventory {
    let mut inv = Inventory::new(1);
    for id in 1..=2 {
        add(
            &mut inv,
            id,
            Facts::Node {
                class: None,
                name: None,
                description: None,
                state: Some("idle".into()),
                error: None,
                device: None,
                profile: None,
                application: None,
                client: None,
                target: None,
                stream: None,
            },
        );
        for (offset, ch) in [(0, "FL"), (1, "FR")] {
            add(&mut inv, id * 10 + offset, port(id, ch, Direction::Output));
            add(
                &mut inv,
                id * 10 + 2 + offset,
                port(id, ch, Direction::Input),
            );
        }
    }
    inv
}
#[cfg(feature = "gui")]
#[test]
fn hdmi_without_serial_can_patch_once_on_playback_and_monitor_ports() {
    use crate::session::{
        Session,
        resolve::{Index, MISSING_HARDWARE_ID},
    };
    let mut inv = fixture();
    add(
        &mut inv,
        50,
        Facts::Device {
            hardware: None,
            name: Some("pci-hdmi".into()),
            description: None,
            class: Some("Audio/Device".into()),
        },
    );
    let mut g = graph(&inv).for_canvas();
    for c in &mut g.cards {
        let hdmi = c.node.key.id == 2;
        if let Facts::Node {
            name,
            class,
            device,
            profile,
            ..
        } = &mut c.node.record.facts
        {
            *name = Some(if hdmi { "hdmi-stereo" } else { "desktop_sink" }.into());
            *class = Some("Audio/Sink".into());
            if hdmi {
                *device = Some(50);
                *profile = Some("hdmi-stereo".into());
            }
        }
        for p in c.inputs.iter_mut().chain(&mut c.outputs) {
            if let Facts::Port {
                name,
                channel,
                direction,
                monitor,
                physical,
                ..
            } = &mut p.record.facts
            {
                let out = *direction == Direction::Output;
                *monitor = Some(out);
                *physical = Some(hdmi && !out);
                *name = Some(format!(
                    "{}_{}",
                    if out { "monitor" } else { "playback" },
                    channel.as_deref().unwrap()
                ));
            }
        }
    }
    let session = Session::new().unwrap();
    let index = Index::new(&g);
    for pair in [
        pair(&inv),
        Pair((inv.token(2), inv.token(20)), (inv.token(1), inv.token(12))),
    ] {
        let plan = gesture(&g, pair, true).unwrap().unwrap();
        assert_eq!(plan.legs.len(), 2);
        assert_eq!(
            crate::service::canvas::preview(&session, &g, &plan, false, &index).unwrap_err(),
            MISSING_HARDWARE_ID
        );
    }
}

fn link(inv: &mut Inventory, i: u32) -> Token {
    add(
        inv,
        30 + i,
        Facts::Link {
            output_node: 1,
            input_node: 2,
            output_port: 10 + i,
            input_port: 22 + i,
            state: Some("paused".into()),
            error: None,
        },
    )
}
fn graph(inv: &Inventory) -> Graph {
    Graph::project(inv, inv.snapshot().unwrap())
}
fn pair(inv: &Inventory) -> Pair {
    Pair((inv.token(1), inv.token(10)), (inv.token(2), inv.token(22)))
}
#[test]
fn reject_direction_midi_unknown_permissions_self_monitor_cycle_and_replacement() {
    let mut inv = fixture();
    let p = pair(&inv);
    let check = |g: &Graph, p| plan(g, p, false, None, &HashSet::new()).unwrap_err();
    let mut g = graph(&inv);
    assert!(check(&g, Pair(p.1, p.0)).contains("direction"));
    assert!(check(&g, Pair(p.0, (inv.token(1), inv.token(12)))).contains("feedback"));
    g.cards[0].outputs[0].record.permissions = 0o400;
    assert!(check(&g, p).contains("permissions"));
    for media in [Some(Media::Midi), None] {
        let mut g = graph(&inv);
        if let Facts::Port { media: m, .. } = &mut g.cards[0].outputs[0].record.facts {
            *m = media
        }
        assert!(check(&g, p).contains("audio"))
    }
    link(&mut inv, 0);
    let back = Pair((inv.token(2), inv.token(20)), (inv.token(1), inv.token(12)));
    assert!(check(&graph(&inv), back).contains("feedback"));
    inv.remove(30);
    inv.remove(10);
    assert!(check(&graph(&inv), p).contains("changed"));
    add(&mut inv, 10, port(1, "FL", Direction::Output));
    assert!(check(&graph(&inv), p).contains("changed"));
}

#[test]
fn stereo_needs_exact_unique_channels() {
    let mut inv = fixture();
    let p = pair(&inv);
    let stereo = |inv: &Inventory| plan(&graph(inv), p, true, None, &HashSet::new());
    assert!(stereo(&inv).is_ok());
    add(&mut inv, 50, port(1, "FL", Direction::Output));
    assert!(stereo(&inv).unwrap_err().contains("Ambiguous"));
    inv.remove(50);
    inv.remove(11);
    assert!(stereo(&inv).unwrap_err().contains("Missing"));
    add(&mut inv, 11, port(1, "FR", Direction::Output));
    add(&mut inv, 10, port(1, "AUX0", Direction::Output));
    assert!(
        plan(&graph(&inv), pair(&inv), true, None, &HashSet::new())
            .unwrap_err()
            .contains("AUX")
    );
}
struct Test {
    inv: Inventory,
    worker: Worker<Fake>,
    server: Server,
    client: Client,
    calls: usize,
    fail: bool,
}
impl Test {
    fn new() -> Self {
        let (client, server) = channel(mpsc::sync_channel(1).0);
        Self {
            inv: fixture(),
            worker: Worker::default(),
            server,
            client,
            calls: 0,
            fail: false,
        }
    }
    fn request(&self, stereo: bool, remove: Option<Token>) -> Request {
        let plan = plan(
            &graph(&self.inv),
            pair(&self.inv),
            stereo,
            remove,
            &self.worker.owned.keys().copied().collect(),
        )
        .unwrap();
        Request {
            id: 1,
            generation: 1,
            revision: 1,
            plan,
        }
    }
    fn tick(&mut self) -> Status {
        let view = View {
            generation: 1,
            revision: 1,
            phase: Phase::Live,
            graph: Some(Arc::new(graph(&self.inv))),
        };
        self.worker.tick(&view, &self.server, |_, i| {
            self.calls += 1;
            if self.fail {
                Err("denied".into())
            } else {
                Ok(Fake(30 + i as u32))
            }
        });
        self.client.status()
    }
    fn timeout(&mut self) {
        self.worker.job.as_mut().unwrap().started -= Duration::from_secs(6);
        let s = self.tick();
        assert!(s.pending && s.unknown);
        assert!(s.lines.last().unwrap().contains("unknown"));
    }
}
#[test]
fn busy_until_ack_and_late_observation_never_retries() {
    let mut t = Test::new();
    let r = t.request(false, None);
    t.client.submit(r.clone()).unwrap();
    assert!(t.client.submit(r.clone()).unwrap_err().contains("Busy"));
    assert!(t.tick().pending);
    t.timeout();
    assert!(t.client.submit(r.clone()).is_err());
    link(&mut t.inv, 0);
    let s = t.tick();
    assert!(!s.pending && s.lines[0].contains("paused") && s.lines[1].contains("Late"));
    assert!(t.client.submit(r).is_err());
    t.client.acknowledge(false);
    t.client.submit(t.request(false, None)).unwrap();
    assert!(t.tick().lines[0].contains("Already present"));
    assert_eq!(t.calls, 1)
}
#[test]
fn failed_compensation_keeps_residual_visible_until_observed_absent() {
    let mut t = Test::new();
    t.client.submit(t.request(true, None)).unwrap();
    t.tick();
    link(&mut t.inv, 0);
    t.tick();
    t.fail = true;
    t.tick();
    t.timeout();
    let s = t.tick();
    assert!(s.lines[0].contains("still present") && s.lines[1].contains("denied"));
    t.inv.remove(30);
    let s = t.tick();
    assert!(s.lines[0].contains("Rolled back") && !s.pending);
    assert_eq!(t.calls, 2);
}
#[test]
fn partial_removal_reports_remaining_leg_and_never_recreates() {
    let mut t = Test::new();
    let left = link(&mut t.inv, 0);
    let right = link(&mut t.inv, 1);
    for w in graph(&t.inv).wires {
        t.worker
            .owned
            .insert(w.link.key, (Pair(w.from, w.to), Fake(w.link.key.id)));
    }
    t.client.submit(t.request(true, Some(left))).unwrap();
    t.tick();
    t.inv.remove(30);
    t.tick();
    t.inv.update(t.inv.token(23), |r| {
        let mut r = r.unwrap().clone();
        r.permissions = 0o400;
        r
    });
    let s = t.tick();
    assert!(!s.pending && s.lines[0].contains("absent") && s.lines[1].contains("#31 present"));
    assert_eq!(s.owned, HashSet::from([right]));
    assert_eq!(t.calls, 0);
}
#[test]
fn stale_is_refused_but_fan_in_dispatches_without_confirmation() {
    let mut t = Test::new();
    let mut stale = t.request(false, None);
    stale.revision = 0;
    t.client.submit(stale).unwrap();
    assert!(t.tick().lines[0].contains("Stale"));
    t.client.acknowledge(false);
    add(
        &mut t.inv,
        40,
        Facts::Link {
            output_node: 1,
            input_node: 2,
            output_port: 11,
            input_port: 22,
            state: Some("active".into()),
            error: None,
        },
    );
    t.client.submit(t.request(false, None)).unwrap();
    assert!(t.tick().pending);
    assert_eq!(t.calls, 1);
}

#[test]
fn automatic_pairing_requires_matching_unambiguous_audio_metadata() {
    let mut inv = fixture();
    let legs = |inv: &Inventory, p, auto| {
        gesture(&graph(inv), p, auto)
            .unwrap()
            .map_or(0, |plan| plan.legs.len())
    };
    let p = pair(&inv);
    assert_eq!(legs(&inv, p, false), 1);
    assert_eq!(legs(&inv, p, true), 2);
    assert_eq!(
        legs(&inv, Pair(p.0, (inv.token(2), inv.token(23))), true),
        1
    );
    link(&mut inv, 0);
    assert_eq!(legs(&inv, p, true), 0);
    inv.remove(30);
    add(&mut inv, 50, port(1, "FL", Direction::Output));
    assert_eq!(legs(&inv, p, true), 1);
    inv.remove(50);
    inv.remove(11);
    assert_eq!(legs(&inv, p, true), 1);
    add(&mut inv, 11, port(1, "FR", Direction::Output));
    inv.update(inv.token(11), |r| {
        let mut r = r.unwrap().clone();
        r.permissions = 0o400;
        r
    });
    assert!(
        gesture(&graph(&inv), p, true)
            .unwrap_err()
            .contains("permissions")
    );
    add(&mut inv, 10, port(1, "AUX0", Direction::Output));
    add(&mut inv, 11, port(1, "AUX1", Direction::Output));
    assert_eq!(legs(&inv, pair(&inv), true), 1);
}

#[test]
fn arbitrary_batch_revalidates_ownership_and_stops_on_timeout_or_lost_authority() {
    for fault in ["timeout", "lost", "none"] {
        let mut t = Test::new();
        let keys = [link(&mut t.inv, 0), link(&mut t.inv, 1)];
        let g = graph(&t.inv);
        for w in &g.wires {
            t.worker
                .owned
                .insert(w.link.key, (Pair(w.from, w.to), Fake(w.link.key.id)));
        }
        let mut request = t.request(false, Some(keys[0]));
        assert!(disconnect(&g, &keys, &HashSet::from([keys[0]])).is_err());
        request.plan = disconnect(&g, &[keys[1], keys[0]], &HashSet::from(keys)).unwrap();
        t.client.submit(request).unwrap();
        assert!(t.tick().pending);
        assert!(!t.worker.owned.contains_key(&keys[1]));
        if fault == "timeout" {
            t.timeout();
            assert!(t.client.status().lines[1].contains("Unattempted"));
        }
        t.inv.remove(31);
        t.tick();
        if fault == "lost" {
            t.worker.owned.remove(&keys[0]);
        }
        let s = t.tick();
        if fault == "none" {
            assert!(s.pending);
            t.inv.remove(30);
            assert!(!t.tick().pending);
        } else {
            assert!(s.failed && s.lines[1].contains("present"));
            if fault == "timeout" {
                assert!(t.worker.owned.contains_key(&keys[0]));
            }
        }
        assert_eq!(t.calls, 0);
    }
}

#[test]
fn desktop_metadata_precedence_and_retirement() {
    let mut inv = fixture();
    let mut g = graph(&inv);
    for c in &mut g.cards {
        let id = c.node.key.id;
        c.node.record.serial = Some(3 - id as u64);
        if let Facts::Node { class, name, .. } = &mut c.node.record.facts {
            *class = Some("Audio/Sink".into());
            *name = Some(format!("sink{id}"));
        }
    }
    let src = inv.announce(99);
    let p = &mut g.policy;
    p.streams.insert(src.id, destination::Stream::default());
    p.property(0, Some("default.audio.sink"), Some(r#"{"name":"sink1"}"#));
    #[cfg(feature = "gui")]
    {
        use destination::{Origin, current};
        assert_eq!(current(&g, src), Some((inv.token(1), Origin::Default)));
        g.policy.streams.get_mut(&src.id).unwrap().object = Some("sink2".into());
        assert_eq!(current(&g, src), Some((inv.token(2), Origin::Application)));
    }
    assert!(g.policy.property(src.id, Some("target.node"), Some("2")));
    assert_eq!(destination::selected(&g, src), Some(inv.token(2)));
    g.policy.property(src.id, Some("target.object"), Some("2"));
    assert_eq!(destination::selected(&g, src), Some(inv.token(1)));
    g.policy.property(src.id, Some("target.object"), None);
    assert_eq!(destination::selected(&g, src), Some(inv.token(2)));
    g.policy.property(src.id, Some("target.object"), Some("-1"));
    assert_eq!(destination::selected(&g, src), Some(inv.token(1)));
    #[cfg(feature = "gui")]
    {
        use destination::{Origin, current};
        assert_eq!(current(&g, src), Some((inv.token(1), Origin::Default)));
        g.policy.property(src.id, Some("target.object"), Some("1"));
        assert_eq!(current(&g, src), Some((inv.token(2), Origin::Desktop)));
    }
    inv.policy = g.policy;
    inv.remove(src.id);
    assert!(inv.policy.targets.is_empty() && inv.policy.streams.is_empty());
}

#[test]
fn midi_feedback_is_independent_of_audio_returns() {
    let inv = fixture();
    let mut g = graph(&inv);
    let send = pair(&inv);
    let back = Pair((inv.token(2), inv.token(20)), (inv.token(1), inv.token(12)));
    let midi = |g: &mut Graph, index: usize| {
        let [a, b] = g.cards.as_mut_slice() else {
            unreachable!()
        };
        let (src, dst) = if index == 0 { (a, b) } else { (b, a) };
        for p in src.outputs.iter_mut().chain(&mut dst.inputs) {
            if let Facts::Port { media, format, .. } = &mut p.record.facts {
                *media = Some(Media::Midi);
                *format = Some("8 bit raw midi".into());
            }
        }
    };
    midi(&mut g, 0);
    assert!(!feedback(&g, &[send, back]));
    midi(&mut g, 1);
    assert!(feedback(&g, &[send, back]));
}
