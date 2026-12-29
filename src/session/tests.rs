use super::*;
use crate::{
    graph::Graph,
    model::{Direction, Facts, Inventory, Media, Record},
    workspace::Workspace,
};
use layout::Layout;
use resolve::{Index, preview};
fn example() -> Session {
    Session::decode(include_bytes!("../../tests/m2/sessions/v1.json")).unwrap()
}

#[test]
fn bounded_schema_and_reference_validation() {
    let mut s = example();
    let mut bytes = s.encode().unwrap();
    bytes.resize(BYTES, b' ');
    assert!(Session::decode(&bytes).is_ok());
    bytes.push(b' ');
    assert!(Session::decode(&bytes).is_err());
    let mut b = s.bookmarks[0].clone();
    b.name = "é".repeat(2048);
    s.bookmarks.push(b);
    assert!(s.validate().is_ok());
    s.bookmarks[1].name.push('a');
    assert!(s.validate().is_err());
    s.bookmarks = (0..ITEMS)
        .map(|i| Bookmark {
            name: i.to_string(),
            view: s.bookmarks[0].view,
        })
        .collect();
    assert!(s.validate().is_ok());
    s.bookmarks.push(Bookmark {
        name: "extra".into(),
        view: s.bookmarks[0].view,
    });
    assert!(s.validate().is_err());
    let json = String::from_utf8(example().encode().unwrap()).unwrap();
    for invalid in [
        json.replace("\"schema\": 1", "\"schema\": 2"),
        json.replace("\"schema\": 1", "\"schema\": 1, \"schema\": 1"),
        json.replace("\"paused\": null", "\"command\": null"),
        json.replace("\"node\": \"app\"", "\"node\": \"unknown\""),
    ] {
        assert_ne!(invalid, json);
        assert!(Session::decode(invalid.as_bytes()).is_err());
    }
    let mut s = example();
    let mut r = s.routes[0].clone();
    r.key = "other".into();
    s.routes.push(r);
    assert!(s.validate().is_err());
    s.routes.pop();
    let mut n = s.nodes[0].clone();
    n.key = "copy".into();
    s.nodes.push(n);
    assert!(s.validate().is_err());
    s.nodes.pop();
    s.nodes[0].position = Some([f32::NAN, 1.]);
    assert!(s.encode().is_err());
}

#[test]
fn camera_across_viewports_and_bookmark_edits_without_live_nodes() {
    let mut l = Layout::new(example());
    let view = CameraView {
        center: [-131.25, 87.75],
        zoom: 1.875,
    };
    for size in [[1200., 740.], [2000., 1400.], [1600., 800.]] {
        let current = CameraView::capture(view.restore(size), size);
        assert_eq!(current, view);
    }
    assert!(CameraView { zoom: 0., ..view }.validate().is_err());
    assert_eq!(
        CameraView { zoom: 100., ..view }.restore([10., 10.]).scale,
        4.
    );
    assert!(l.bookmark("   ", view, false).is_err());
    l.bookmark("  Desk ", view, false).unwrap();
    assert!(l.bookmark("Desk", view, false).is_err());
    assert!(l.rename(0, "Desk").is_err());
    l.rename(1, "Another").unwrap();
    l.bookmark("Game capture", view, true).unwrap();
    assert_eq!(l.draft.bookmarks[0].view, view);
    l.draft.bookmarks.remove(1);
    assert_eq!(l.draft.routes, example().routes);
    assert!(preview(&l.draft, &Graph::default(), &HashSet::new())[0].contains("0/5"));
}
fn insert(inv: &mut Inventory, id: u32, facts: Facts) {
    let k = inv.announce(id);
    inv.update(k, |_| Record {
        id,
        serial: Some(id.into()),
        permissions: 0o700,
        facts,
    });
}
fn node(name: &str) -> Facts {
    Facts::Node {
        name: Some(name.into()),
        description: Some("Duplicate".into()),
        class: Some("Audio/Sink".into()),
        device: None,
        state: Some("idle".into()),
        error: None,
        profile: None,
        stream: None,
        application: None,
        client: None,
        target: None,
    }
}
fn port(parent: u32, name: &str, direction: Direction) -> Facts {
    Facts::Port {
        node: Some(parent),
        local_id: None,
        name: Some(name.into()),
        direction,
        channel: Some("FL".into()),
        format: None,
        media: Some(Media::Audio),
        physical: None,
        monitor: None,
        alsa_card: None,
    }
}
fn graph(inv: &Inventory) -> Graph {
    Graph::project(inv, inv.snapshot().unwrap())
}

#[test]
fn retry_reapplies_positions_for_unchanged_tokens_in_a_fresh_workspace() {
    let base = example();
    let mut layout = Layout::new(base.clone());
    let mut inv = Inventory::new(7);
    insert(&mut inv, 1, node("games_sink"));
    let g = graph(&inv);
    let k = inv.token(1);
    let mut ws = Workspace::default();
    let size = [1720., 900.];
    layout.reconcile(&g, &mut ws, size);
    for expected in [[790., 252.], [23., 45.]] {
        ws.positions.insert(k, expected);
        layout.capture(&ws).unwrap();
        ws = Workspace::default();
        layout.reconcile(&g, &mut ws, size);
        assert_eq!(ws.positions[&k], expected);
        layout.capture(&ws).unwrap();
        assert_eq!(layout.changed(&base), expected != [790., 252.]);
        assert_eq!(layout.draft.bookmarks, base.bookmarks);
    }
}

#[test]
fn order_collisions_port_evidence_and_reused_ids() {
    let s = example();
    for reverse in [true, false] {
        let mut inv = Inventory::new(7);
        let (a, b) = if reverse { (2, 1) } else { (1, 2) };
        let mut layout = Layout::new(s.clone());
        let mut ws = Workspace::default();
        let mut entries = [(a, "games_sink"), (b, "recorder_sink")];
        if reverse {
            entries.reverse()
        }
        for (id, name) in entries {
            insert(&mut inv, id, node(name));
            layout.reconcile(&graph(&inv), &mut ws, [1720., 900.]);
        }
        assert_eq!(ws.positions[&inv.token(a)], [790., 252.]);
        assert_eq!(ws.positions[&inv.token(b)], [1210., 252.]);
        insert(&mut inv, 3, port(a, "monitor_FL", Direction::Output));
        insert(&mut inv, 4, port(b, "playback_FL", Direction::Input));
        let status = |inv: &Inventory| {
            preview(&s, &graph(inv), &HashSet::new())
                .into_iter()
                .find(|l| l.starts_with("record-left "))
                .unwrap()
        };
        assert!(status(&inv).contains("Would create"));
        insert(&mut inv, 5, node("games_sink"));
        assert!(status(&inv).contains("Ambiguous"));
        layout.reconcile(&graph(&inv), &mut ws, [1720., 900.]);
        assert_ne!(ws.positions[&inv.token(5)], [790., 252.]);
        inv.remove(5);
        insert(&mut inv, 5, port(a, "monitor_FL", Direction::Output));
        assert!(status(&inv).contains("Ambiguous"));
        inv.remove(5);
        inv.remove(4);
        insert(&mut inv, 4, port(b, "changed", Direction::Input));
        assert!(status(&inv).contains("Waiting"));
        inv.remove(4);
        let mut changed = port(b, "playback_FL", Direction::Input);
        if let Facts::Port { channel, .. } = &mut changed {
            *channel = Some("FR".into());
        }
        insert(&mut inv, 4, changed);
        assert!(status(&inv).contains("channel"));
        inv.remove(a);
        insert(&mut inv, a, node("unrelated"));
        let g = graph(&inv);
        assert!(Index::new(&g).unique(&s.nodes[0].selector).is_err());
    }
}

#[test]
fn hardware_profile_remap_preserves_routing_and_missing_positions() {
    let mut inv = Inventory::new(4);
    insert(
        &mut inv,
        1,
        Facts::Device {
            name: None,
            class: None,
            description: None,
            hardware: Some(crate::model::HardwareId::Serial("SHOAL-FIXTURE-01".into())),
        },
    );
    let mut n = node("capture");
    if let Facts::Node {
        device,
        profile,
        class,
        ..
    } = &mut n
    {
        *device = Some(1);
        *profile = Some("wrong".into());
        *class = Some("Audio/Source/Virtual".into());
    }
    insert(&mut inv, 2, n);
    let g = graph(&inv);
    let mut l = Layout::new(example());
    let idx = Index::new(&g);
    assert!(
        idx.unique(&l.draft.nodes[3].selector)
            .err()
            .unwrap()
            .contains("profile")
    );
    let mut ws = Workspace::default();
    l.reconcile(&g, &mut ws, [1080., 800.]);
    l.capture(&ws).unwrap();
    assert_eq!(l.draft.nodes[4].position, Some([-620., 560.]));
    l.remap("games", Some(idx.eligible().next().unwrap().0.clone()))
        .unwrap();
    assert!(example().layout_only(&l.draft));
    assert!(l.draft.nodes[0].position.is_none());
    l.remap("interface", None).unwrap();
    assert!(l.draft.validate().is_ok());
}

#[test]
fn planned_rack_does_not_hide_ambiguous_or_missing_peer() {
    let s = Session::decode(include_bytes!("../../tests/m3/sessions/studio.json")).unwrap();
    let mut inv = Inventory::new(7);
    let mix = |inv: &Inventory| {
        preview(&s, &graph(inv), &HashSet::new())
            .into_iter()
            .find(|line| line.starts_with("mix "))
            .unwrap()
    };
    assert!(mix(&inv).contains("Waiting"));
    insert(&mut inv, 1, node("recorder_sink"));
    insert(&mut inv, 2, node("recorder_sink"));
    let line = mix(&inv);
    assert!(line.contains("Ambiguous") && line.contains("no verified worker"));
}

#[test]
fn only_moved_ambiguous_nodes_warn_until_undo_or_departure() {
    let mut layout = Layout::new(example());
    let mut inv = Inventory::new(3);
    for id in [1, 2] {
        insert(&mut inv, id, node("duplicate_sink"));
    }
    let g = graph(&inv);
    let mut ws = Workspace::default();
    let size = [1500., 900.];
    layout.reconcile(&g, &mut ws, size);
    layout.capture(&ws).unwrap();
    assert!(layout.blocked.is_empty());
    let k = inv.token(1);
    let p = ws.positions[&k];
    ws.positions.insert(k, [22., 13.]);
    layout.capture(&ws).unwrap();
    layout.reconcile(&g, &mut ws, size);
    assert_eq!(layout.blocked.len(), 1);
    assert!(layout.blocked[0].contains("#1"));
    ws.positions.insert(k, p);
    layout.capture(&ws).unwrap();
    assert!(layout.blocked.is_empty());
    ws.positions.insert(k, [22., 13.]);
    layout.capture(&ws).unwrap();
    layout.reconcile(&Graph::default(), &mut ws, size);
    assert!(layout.blocked.is_empty());
}

#[test]
fn peripheral_layout_survives_reordered_ids_and_never_becomes_a_route() {
    let cards = [
        ("Dummy-Driver", None, None),
        ("Freewheel-Driver", None, None),
        ("Midi-Bridge", Some("Midi/Bridge"), None),
        ("bluez_midi.server", Some("Midi/Bridge"), None),
        ("hdmi-stereo", Some("Audio/Sink"), Some("pci-hdmi")),
        ("hd60-analog", Some("Audio/Source"), Some("usb-audio")),
        ("hd60-video", Some("Video/Source"), Some("usb-video")),
    ];
    let fixture = |generation, reverse| {
        let mut inv = Inventory::new(generation);
        for (i, (name, media, parent)) in cards.iter().copied().enumerate() {
            let id = if reverse { 7 - i as u32 } else { 1 + i as u32 };
            let mut n = node(name);
            if let Facts::Node {
                class,
                device,
                profile,
                ..
            } = &mut n
            {
                *class = media.map(str::to_owned);
                if let Some(parent) = parent {
                    insert(
                        &mut inv,
                        id + 10,
                        Facts::Device {
                            name: Some(parent.into()),
                            description: None,
                            class: None,
                            hardware: name
                                .starts_with("hd60")
                                .then(|| crate::model::HardwareId::Serial("shared-serial".into())),
                        },
                    );
                    *device = Some(id + 10);
                    if name != "hd60-video" {
                        *profile = Some("stereo".into());
                    }
                }
            }
            insert(&mut inv, id, n);
        }
        inv
    };
    let base = example();
    let mut layout = Layout::new(base.clone());
    let mut ws = Workspace::default();
    let size = [1700., 900.];
    let inv = fixture(1, false);
    let g = graph(&inv);
    layout.reconcile(&g, &mut ws, size);
    ws.select(crate::workspace::Target::node(inv.token(1)), false);
    ws.move_start([0., 0.]);
    ws.motion([32., 50.]);
    layout.reconcile(&g, &mut ws, size);
    ws.release();
    layout.capture(&ws).unwrap();
    assert!(layout.changed(&base));
    ws.undo();
    layout.capture(&ws).unwrap();
    assert!(!layout.changed(&base));
    ws.redo();
    layout.capture(&ws).unwrap();
    assert!(layout.changed(&base));
    for id in 1..=7 {
        ws.positions
            .insert(inv.token(id), [-450. * id as f32, 123.]);
    }
    layout.capture(&ws).unwrap();
    assert!(layout.blocked.is_empty());
    let saved = Session::decode(&layout.draft.encode().unwrap()).unwrap();
    assert_eq!(saved.placements.len(), 7);
    assert!(base.layout_only(&saved));
    assert_eq!(saved.nodes, base.nodes);
    assert_eq!(saved.bookmarks, base.bookmarks);
    let mut reopened = Layout::new(saved.clone());
    let inv = fixture(2, true);
    let g = graph(&inv);
    // The two bridges have routing selectors, independent of their layout hints.
    assert_eq!(Index::new(&g).eligible().count(), 2);
    for _ in 0..2 {
        let mut fresh = Workspace::default();
        reopened.reconcile(&g, &mut fresh, size);
        for id in 1..=7 {
            assert_eq!(
                fresh.positions[&inv.token(8 - id)],
                [-450. * id as f32, 123.]
            );
        }
        reopened.capture(&fresh).unwrap();
        assert!(!reopened.changed(&saved));
        reopened.reconcile(&Graph::default(), &mut fresh, size);
        reopened.capture(&fresh).unwrap();
        assert_eq!(reopened.draft, saved);
    }
    let mut bad = saved.clone();
    bad.placements.push(saved.placements[0].clone());
    assert!(bad.validate().is_err());
    let mut bad = saved;
    bad.placements[0].position[1] = f32::INFINITY;
    assert!(bad.validate().is_err());
}

#[test]
fn indistinguishable_peripherals_skip_saved_position_until_unique() {
    let mut inv = Inventory::new(1);
    let mut n = node("driver");
    if let Facts::Node { class, .. } = &mut n {
        *class = None;
    }
    insert(&mut inv, 1, n.clone());
    let size = [1200., 900.];
    let mut ws = Workspace::default();
    let mut layout = Layout::new(example());
    layout.reconcile(&graph(&inv), &mut ws, size);
    let saved_position = [-4000., -4000.];
    ws.positions.insert(inv.token(1), saved_position);
    layout.capture(&ws).unwrap();
    let saved = layout.draft;
    let mut layout = Layout::new(saved.clone());
    insert(&mut inv, 2, n);
    let mut ws = Workspace::default();
    layout.reconcile(&graph(&inv), &mut ws, size);
    assert!(!ws.positions.values().any(|p| *p == saved_position));
    ws.positions.insert(inv.token(2), [20., 15.]);
    layout.capture(&ws).unwrap();
    assert_eq!(layout.blocked.len(), 1);
    assert!(!layout.changed(&saved));
    inv.remove(1);
    layout.reconcile(&graph(&inv), &mut ws, size);
    assert_eq!(ws.positions[&inv.token(2)], saved_position);
    assert!(layout.blocked.is_empty());
}

#[cfg(feature = "gui")]
#[test]
fn pci_routes_survive_renumbering_but_require_exact_unique_hardware() {
    use crate::{
        model::HardwareId,
        patch::{Pair, gesture},
        service::canvas,
    };
    let device = |product: &str| HardwareId::Pci {
        path: "pci-0000:01:00.1".into(),
        vendor: "0x10de".into(),
        product: product.into(),
        name: "alsa_card.pci-0000_01_00.1".into(),
    };
    let fixture = |base: u32, identity: Option<HardwareId>, duplicate: bool| {
        let mut inv = Inventory::new(base.into());
        let parent = Facts::Device {
            hardware: identity,
            name: Some("alsa_card.pci-0000_01_00.1".into()),
            description: None,
            class: Some("Audio/Device".into()),
        };
        insert(&mut inv, base, parent.clone());
        if duplicate {
            insert(&mut inv, base + 9, parent);
        }
        let mut hdmi = node("alsa_output.pci-0000_01_00.1.hdmi-stereo");
        if let Facts::Node {
            device, profile, ..
        } = &mut hdmi
        {
            *device = Some(base);
            *profile = Some("hdmi-stereo".into());
        }
        insert(&mut inv, base + 1, hdmi);
        insert(&mut inv, base + 2, node("desktop_sink"));
        for (i, ch) in [(0, "FL"), (1, "FR")] {
            for (id, parent, name, dir) in [
                (3, 1, "playback", Direction::Input),
                (5, 2, "monitor", Direction::Output),
            ] {
                let mut p = port(base + parent, &format!("{name}_{ch}"), dir);
                if let Facts::Port { channel, .. } = &mut p {
                    *channel = Some(ch.into());
                }
                insert(&mut inv, base + id + i, p);
            }
        }
        let g = canvas::decode(canvas::projection(&graph(&inv))).unwrap();
        (
            g,
            Pair(
                (inv.token(base + 2), inv.token(base + 5)),
                (inv.token(base + 1), inv.token(base + 3)),
            ),
        )
    };
    let (old, old_pair) = fixture(10, None, false);
    let mut layout = Layout::new(Session::new().unwrap());
    let mut ws = Workspace::default();
    let size = [1280., 720.];
    layout.reconcile(&old, &mut ws, size);
    ws.positions.insert(old_pair.1.0, [123., 456.]);
    layout.capture(&ws).unwrap();
    let (g, pair) = fixture(30, Some(device("0x22bc")), false);
    let mut ws = Workspace::default();
    layout.reconcile(&g, &mut ws, size);
    assert_eq!(ws.positions[&pair.1.0], [123., 456.]);
    let plan = gesture(&g, pair, true).unwrap().unwrap();
    let s = canvas::addition(&layout.draft, &g, &plan, false, &Index::new(&g)).unwrap();
    let saved = Session::decode(&s.encode().unwrap()).unwrap();
    assert_eq!(saved.routes.len(), 2);
    let nodes = saved
        .nodes
        .iter()
        .map(|n| (n.key.as_str(), &n.selector))
        .collect();
    let (again, new_pair) = fixture(50, Some(device("0x22bc")), false);
    for (i, r) in saved.routes.iter().enumerate() {
        let (n, p) = Index::new(&again)
            .endpoint(&nodes, &r.input, false)
            .unwrap();
        assert_eq!(n, new_pair.1.0);
        assert_eq!(p.id, 53 + i as u32);
    }
    for (id, duplicate) in [
        (Some(device("0x22bc")), true),
        (Some(device("0x22bd")), false),
        (None, false),
        (Some(HardwareId::Serial("pci-0000:01:00.1".into())), false),
    ] {
        let (other, _) = fixture(70, id, duplicate);
        assert!(
            Index::new(&other)
                .endpoint(&nodes, &saved.routes[0].input, false)
                .is_err()
        );
    }
}

#[cfg(feature = "service")]
#[test]
fn midi_bridge_routes_follow_names_not_numbers_and_never_change_protocol() {
    use crate::patch::{Pair, gesture};
    use crate::service::canvas;
    let fixture = |generation, offset: u32, format: &str| {
        let mut inv = Inventory::new(generation);
        for (id, name, kind, dir) in [
            (1, "Midi-Bridge", "Midi/Bridge", Direction::Output),
            (2, "Receiver", "Stream/Input/Midi", Direction::Input),
        ] {
            let mut n = node(name);
            if let Facts::Node {
                class,
                application,
                stream,
                ..
            } = &mut n
            {
                *class = Some(kind.into());
                *application = Some("org.example.receiver".into());
                *stream = Some("MIDI In".into());
            }
            insert(&mut inv, id + offset, n);
            let mut p = port(id + offset, "MIDI 1", dir);
            if let Facts::Port {
                media,
                format: f,
                channel,
                physical,
                ..
            } = &mut p
            {
                *media = Some(Media::Midi);
                *f = Some(format.into());
                *physical = Some(id == 1);
                *channel = None;
            }
            insert(&mut inv, id + offset + 10, p);
        }
        let pair = Pair(
            (inv.token(offset + 1), inv.token(offset + 11)),
            (inv.token(offset + 2), inv.token(offset + 12)),
        );
        (graph(&inv), pair)
    };
    let (g, p) = fixture(1, 0, "8 bit raw midi");
    let plan = gesture(&g, p, true).unwrap().unwrap();
    assert!(!plan.stereo);
    assert_eq!(plan.legs.len(), 1);
    let base = example();
    let saved = canvas::addition(&base, &g, &plan, false, &Index::new(&g)).unwrap();
    let saved = Session::decode(&saved.encode().unwrap()).unwrap();
    assert_eq!(saved.routes[..base.routes.len()], base.routes);
    let r = saved.routes.last().unwrap();
    assert_eq!(r.output.media, "midi");
    let table = saved
        .nodes
        .iter()
        .map(|n| (n.key.as_str(), &n.selector))
        .collect();
    let (mut returned, expected) = fixture(2, 80, "8 bit raw midi");
    let index = Index::new(&returned);
    assert_eq!(index.endpoint(&table, &r.output, true), Ok(expected.0));
    assert_eq!(index.endpoint(&table, &r.input, false), Ok(expected.1));
    let duplicate = returned.cards[0].outputs[0].clone();
    returned.cards[0].outputs.push(duplicate);
    assert!(
        Index::new(&returned)
            .endpoint(&table, &r.output, true)
            .unwrap_err()
            .contains("Ambiguous")
    );
    let (mut ump, p) = fixture(3, 10, "32 bit raw UMP");
    assert!(Index::new(&ump).endpoint(&table, &r.output, true).is_err());
    let mut invalid = saved.clone();
    invalid.routes.last_mut().unwrap().input.media = "ump".into();
    assert!(invalid.validate().is_err());
    assert!(gesture(&ump, p, true).unwrap().is_some());
    if let Facts::Port { format, .. } = &mut ump.cards[0].outputs[0].record.facts {
        *format = Some("8 bit raw midi".into());
    }
    assert!(gesture(&ump, p, false).is_err());
}

#[cfg(feature = "gui")]
#[test]
fn midi_cards_keep_bridge_routes_and_restore_independent_positions() {
    use crate::{patch, service::canvas, workspace::friendly};
    let fixture = |generation, number| {
        let mut inv = Inventory::new(generation);
        let mut bridge = node("Midi-Bridge");
        if let Facts::Node { class, .. } = &mut bridge {
            *class = Some("Midi/Bridge".into());
        }
        insert(&mut inv, 1, bridge);
        let mut receiver = node("Receiver");
        if let Facts::Node { class, .. } = &mut receiver {
            *class = Some("Midi/Sink".into());
        }
        insert(&mut inv, 2, receiver);
        for (id, parent, title, card, dir) in [
            (3, 1, "Midi Through: Port-0", None, Direction::Output),
            (
                4,
                1,
                "LPK25: MIDI 1 (playback)",
                Some(number),
                Direction::Input,
            ),
            (
                5,
                1,
                "LPK25: MIDI 1 (capture)",
                Some(number),
                Direction::Output,
            ),
            (
                6,
                1,
                "Clarett: MIDI 1 (capture)",
                Some(4),
                Direction::Output,
            ),
            (7, 2, "Events", None, Direction::Input),
        ] {
            let mut p = port(parent, title, dir);
            if let Facts::Port {
                alsa_card,
                media,
                channel,
                format,
                physical,
                ..
            } = &mut p
            {
                *alsa_card = card;
                *media = Some(Media::Midi);
                *channel = None;
                *format = Some("8 bit raw midi".into());
                *physical = Some(parent == 1);
            }
            insert(&mut inv, id, p);
        }
        insert(
            &mut inv,
            8,
            Facts::Link {
                output_node: 1,
                output_port: 5,
                input_node: 2,
                input_port: 7,
                state: Some("active".into()),
                error: None,
            },
        );
        canvas::decode(canvas::projection(&graph(&inv)))
            .unwrap()
            .for_canvas()
    };
    let g = fixture(1, 5);
    assert_eq!(g.cards.len(), 4);
    let keyboard = g.cards.iter().find(|c| friendly(&g, c) == "LPK25").unwrap();
    assert_eq!((keyboard.inputs.len(), keyboard.outputs.len()), (1, 1));
    let wire = &g.wires[0];
    assert_eq!(wire.from.0, keyboard.node.key);
    let raw = g.routing();
    assert_eq!(g.routing_end(wire.from), raw.wires[0].from);
    assert_eq!(g.canvas_end(raw.wires[0].from), wire.from);
    let removal =
        patch::disconnect(raw, &[wire.link.key], &HashSet::from([wire.link.key])).unwrap();
    assert_eq!(removal.legs[0].pair.0, raw.wires[0].from);
    let claim = patch::plan(raw, removal.legs[0].pair, false, None, &HashSet::new()).unwrap();
    let saved = canvas::addition(
        &Session::new().unwrap(),
        raw,
        &claim,
        true,
        &Index::new(raw),
    )
    .unwrap();
    let mut layout = Layout::new(saved.clone());
    let mut ws = Workspace::default();
    let size = [1400., 900.];
    layout.reconcile(&g, &mut ws, size);
    ws.positions.insert(keyboard.node.key, [42., 33.]);
    layout.capture(&ws).unwrap();
    assert!(saved.layout_only(&layout.draft));
    let persisted = Session::decode(&layout.draft.encode().unwrap()).unwrap();
    assert_eq!(persisted.routes, saved.routes);
    let g = fixture(2, 9);
    let mut ws = Workspace::default();
    Layout::new(persisted).reconcile(&g, &mut ws, size);
    assert_eq!(ws.positions[&g.wires[0].from.0], [42., 33.]);
}
