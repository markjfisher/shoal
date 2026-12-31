use super::*;
use crate::session::Session;
use shoal::plugins::{Chain, Descriptor, Port};
use std::fs;

struct Temp(std::path::PathBuf);
impl Temp {
    fn new() -> Self {
        Self(
            std::env::temp_dir()
                .join(crate::session::uuid().unwrap())
                .join("parameter-pins.json"),
        )
    }
    fn patch(&self) -> Patchbay {
        let mut p = Patchbay::default();
        p.managed = Some(Attachment::isolated(self.0.clone()));
        p
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.parent().unwrap());
    }
}

fn plugin(n: usize) -> Descriptor {
    let mut ports = vec![
        Port {
            name: "Cutoff".into(),
            input: true,
            audio: false,
            min: Some(0.),
            max: Some(1.),
            integer: false,
            toggle: false,
            default: 0.5,
            logarithmic: false
        };
        n + 1
    ];
    ports[n].input = false;
    ports[n].name = "Level".into();
    Descriptor {
        format: "LADSPA".into(),
        sha256: "a".repeat(64),
        maker: "Maker".into(),
        name: "Synth".into(),
        uid: 42,
        label: "test".into(),
        metadata: None,
        ports,
    }
}
fn fixture(plugin: Descriptor) -> (State, Rack) {
    let mut doc = Session::new().unwrap();
    let rack = Rack {
        id: KeyId(1),
        inputs: vec![],
        stages: vec![],
        outputs: vec![],
        master: Default::default(),
        returns: None,
        midi: None,
    };
    let t = Instance {
        id: KeyId(2),
        controls: Instance::defaults(&plugin),
        plugin,
        inputs: vec![],
        outputs: vec![],
        presets: Default::default(),
        state: Default::default(),
    };
    doc.chains = Some(vec![Chain {
        rack: rack.id,
        network: None,
        processors: vec![t],
    }]);
    (
        State {
            doc: doc.into(),
            volumes: Default::default(),
            data: Value::Null,
            racks: None,
        },
        rack,
    )
}
fn first(s: &State) -> &Instance {
    &s.doc.chains.as_ref().unwrap()[0].processors[0]
}
fn pin(key: &str, alias: &str) -> Pin {
    Pin {
        key: key.into(),
        alias: alias.into(),
    }
}

#[test]
fn small_defaults_large_search_and_readings() {
    let tmp = Temp::new();
    let mut p = tmp.patch();
    let mut panel = Panel::default();
    for n in [1, 32, 33, 2442] {
        let (s, _) = fixture(plugin(n));
        let t = first(&s);
        let b = panel.parameters.bank(&mut p, &s, t);
        assert_eq!(b.custom(), n > 32);
        let mut w = Browser::new(t, &b);
        assert_eq!(w.matches.len(), n + 1);
        assert_eq!(w.rows[0].as_ref().unwrap().label.contains("[p0]"), n > 1);
        w.query = format!("P{}", n - 1);
        w.filter(&b);
        assert_eq!(w.matches, vec![n - 1]);
        w.select(n - 1, &b);
        w.query.clear();
        w.filter = Filter::Readings;
        w.filter(&b);
        assert_eq!(w.matches, [n]);
        assert_eq!(w.selected, Some(n - 1));
        assert_eq!(panel.reading_value(t, n, false).0, "—");
        panel.shown = json!({"readings":{t.id.to_string():{t.plugin.key(n):0.75}}});
        assert_eq!(panel.reading_value(t, n, false).0, "0.75");
        assert_eq!(panel.reading_value(t, n, true).0, "—");
    }
    assert!(!tmp.0.exists());
}

#[test]
fn preferences_follow_identity_preserve_sound_and_refuse_wrong_build() {
    let tmp = Temp::new();
    let (mut s, _) = fixture(plugin(3));
    let t = first(&s);
    let original = serde_json::to_vec(s.doc.as_ref()).unwrap();
    let mut p = tmp.patch();
    let mut pins = vec![pin("p0", "Filter"), pin("p3", "Meter")];
    reorder(&mut pins, 1, 0);
    toggle(&mut pins, "p2");
    toggle(&mut pins, "p2");
    p.managed
        .as_mut()
        .unwrap()
        .pins
        .set(&s.doc.uuid, t.id, &pins::signature(t), pins);
    assert!(p.managed.unwrap().action.is_none());
    assert_eq!(serde_json::to_vec(s.doc.as_ref()).unwrap(), original);
    let mut p = tmp.patch();
    let mut panel = Panel::default();
    let b = panel.parameters.bank(&mut p, &s, t);
    assert_eq!(b.order, [3, 0]);
    assert!(b.custom());
    let mut w = Browser::new(t, &b);
    w.filter = Filter::Pinned;
    w.filter(&b);
    assert_eq!(w.matches, [3, 0]);
    w.query = "METer".into();
    w.filter(&b);
    assert_eq!(w.matches, [3]);
    Arc::make_mut(&mut s.doc).revision += 1;
    Arc::make_mut(&mut s.doc).chains.as_mut().unwrap()[0].processors[0]
        .plugin
        .sha256 = "b".repeat(64);
    let other = panel.parameters.bank(&mut p, &s, first(&s));
    assert!(other.stale && other.order.is_empty());
    let bad = br#"{"version":2,"layouts":[]}"#;
    fs::write(&tmp.0, bad).unwrap();
    let store = &mut p.managed.as_mut().unwrap().pins;
    store.set(&s.doc.uuid, first(&s).id, &other.signature, vec![]);
    assert!(store.error.is_some());
    assert_eq!(fs::read(&tmp.0).unwrap(), bad);
}

#[test]
fn duplicate_snapshot_waits_for_success_and_is_independent() {
    for rack in [true, false] {
        let tmp = Temp::new();
        let mut p = tmp.patch();
        let store = &mut p.managed.as_mut().unwrap().pins;
        let (mut s, _) = fixture(plugin(2));
        let t = first(&s);
        let sig = pins::signature(t);
        let id = t.id;
        let mut copy = t.clone();
        copy.id = KeyId(3);
        let dest = copy.id;
        let layout = vec![pin("p2", "Out"), pin("p1", "Tone")];
        store.set(&s.doc.uuid, id, &sig, layout.clone());
        let queue = |store: &mut pins::Store, doc: &Session| {
            if rack {
                store.duplicate_rack(doc, KeyId(1))
            } else {
                store.snapshot(doc, vec![id], Some(vec![dest]))
            }
        };
        queue(store, &s.doc);
        store.observe(&s.doc, true, true);
        queue(store, &s.doc);
        store.set(&s.doc.uuid, id, &sig, vec![]);
        store.observe(&s.doc, rack, false);
        let chains = Arc::make_mut(&mut s.doc).chains.as_mut().unwrap();
        if rack {
            chains.push(Chain {
                rack: KeyId(4),
                network: None,
                processors: vec![copy],
            });
        } else {
            chains[0].processors.push(copy);
        }
        Arc::make_mut(&mut s.doc).revision += 1;
        store.observe(&s.doc, !rack, false);
        assert_eq!(store.get(&s.doc.uuid, dest, &sig).0, layout);
        assert!(store.get(&s.doc.uuid, id, &sig).0.is_empty());
        store.set(&s.doc.uuid, dest, &sig, vec![pin("p0", "Changed")]);
        assert!(store.get(&s.doc.uuid, id, &sig).0.is_empty());
        assert!(store.get("different", dest, &sig).0.is_empty());
    }
}

fn render(plugin: Descriptor, width: f32) -> (usize, usize) {
    let tmp = Temp::new();
    let mut p = tmp.patch();
    let (s, r) = fixture(plugin);
    let t = first(&s);
    let mut panel = Panel::default();
    let b = panel.parameters.bank(&mut p, &s, t);
    let mut w = Browser::new(t, &b);
    let last = (0..t.plugin.ports.len())
        .rev()
        .find(|&i| t.plugin.editable(i))
        .unwrap();
    let key = t.plugin.key(last);
    w.query = key.clone();
    w.filter(&b);
    assert!(w.matches.contains(&last));
    w.select(last, &b);
    w.query.clear();
    w.filter(&b);
    let count = w.matches.len();
    panel.parameters.window = Some(w);
    let ctx = Context::default();
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 580.))),
        ..Default::default()
    };
    for frame in 0..5 {
        p.enabled = frame >= 3;
        let mut out = ctx.run_ui(raw.clone(), |ui| {
            panel.parameter_window(ui.ctx(), &mut p, &s, &r, "Keys", true, false)
        });
        assert!(out.shapes.len() < 1000, "{} shapes", out.shapes.len());
        out.textures_delta.clear();
        assert!(panel.draft.is_none() && p.managed.as_ref().unwrap().action.is_none());
        assert_eq!(
            panel.parameters.window.as_ref().unwrap().selected,
            Some(last)
        );
    }
    #[cfg(feature = "gui-qa")]
    if t.plugin.format == "VST3" {
        let pos = Pos2::from(p.buttons["plugin_slider"]);
        assert!(raw.screen_rect.unwrap().contains(pos));
        if card::units(t, last).2 == "normalised" {
            let layout = Context::default();
            let mut next = None;
            for shown in ["-12 dB", "0.5 norm.", "…", "-8 dB"] {
                let mut out = layout.run_ui(raw.clone(), |ui| {
                    ui.set_width(300.);
                    panel.parameter(ui, &mut p, &s, t, last, None, shown);
                    let y = ui.cursor().top();
                    assert_eq!(*next.get_or_insert(y), y);
                });
                out.textures_delta.clear();
            }
        }
        for pressed in [true, false] {
            let mut input = raw.clone();
            input.events = vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ];
            let mut out = ctx.run_ui(input, |ui| {
                panel.parameter_window(ui.ctx(), &mut p, &s, &r, "Keys", true, false);
            });
            out.textures_delta.clear();
        }
        let mut out = ctx.run_ui(raw.clone(), |ui| {
            panel.flush_gesture(ui, &mut p, &s, r.id, true)
        });
        out.textures_delta.clear();
        let (_, body, _) = p.managed.as_mut().unwrap().action.take().unwrap();
        let Edit::Set {
            id,
            key: k,
            temporary: false,
            value,
            ..
        } = serde_json::from_str::<Edit>(&body).unwrap()
        else {
            panic!("expected a saved adjustment")
        };
        assert_eq!((id, k.as_str()), (t.id, key.as_str()));
        assert_ne!(value, t.controls[&key]);
        panel.shown =
            json!({"display":{id.to_string():{key.clone():[t.controls[&key],"Old value"]}}});
        for pending in [true, false, false] {
            p.status.pending = pending;
            let mut out = ctx.run_ui(raw.clone(), |ui| {
                panel.flush_gesture(ui, &mut p, &s, r.id, true)
            });
            out.textures_delta.clear();
            assert_eq!(panel.draft.as_ref().unwrap().target(), Some(value));
            assert_eq!(
                panel.control_status(&p, t, last, &key, false).0,
                Some("Saving…")
            );
            assert!(panel.adjusting_parameter());
            let shown = panel.display_value(t, last);
            assert_ne!(shown, "Old value");
            if card::units(t, last).2 == "normalised" && !t.plugin.ports[last].toggle {
                assert_eq!(shown, "…");
            }
            assert!(p.managed.as_ref().unwrap().action.is_none());
        }
        p.status.failed = true;
        let mut out = ctx.run_ui(raw.clone(), |ui| {
            panel.flush_gesture(ui, &mut p, &s, r.id, true)
        });
        out.textures_delta.clear();
        assert!(panel.draft.is_none());
        assert_eq!(panel.display_value(t, last), "Old value");
    }
    let mut input = raw;
    input.events.push(Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    let mut output = ctx.run_ui(input, |ui| {
        panel.parameter_window(ui.ctx(), &mut p, &s, &r, "Keys", true, false)
    });
    output.textures_delta.clear();
    assert!(!panel.browsing_parameters());
    (b.editable, count - b.editable)
}
#[test]
fn narrow_and_wide_browser_uses_visible_rows_and_escape() {
    for width in [395., 1180.] {
        assert_eq!(render(plugin(2442), width), (2442, 1));
    }
}

#[test]
#[ignore = "optional read-only owner instrument catalogue"]
fn owner_instruments() {
    let file = std::env::var_os("SHOAL_TEST_CATALOGUE").unwrap();
    let data: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    for (name, format, expected) in [
        ("Pigments", "VST3", (2442, 29)),
        ("Surge XT", "VST3", (775, 0)),
        ("Mono Amplifier", "LADSPA", (1, 0)),
        ("RNNoise suppression for voice", "LV2", (4, 1)),
    ] {
        let plugin: Descriptor = serde_json::from_value(
            data.as_object()
                .unwrap()
                .values()
                .filter_map(|v| v["Ok"].as_array())
                .flatten()
                .find(|x| x["name"] == name && x["format"] == format)
                .unwrap()
                .clone(),
        )
        .unwrap();
        assert_eq!(render(plugin, 900.), expected);
    }
}

#[test]
fn view_can_pin_and_edit_uses_the_selected_key_only() {
    for (initial, expected) in [(0., 1.), (0.25, 1.), (0.5, 0.), (1., 0.)] {
        click_switch(initial, expected);
    }
}

fn click_switch(initial: f32, expected: f32) {
    let tmp = Temp::new();
    let mut p = tmp.patch();
    let mut plugin = plugin(2442);
    plugin.ports[2441].name = "Last switch".into();
    plugin.ports[2441].toggle = true;
    plugin.format = "VST3".into();
    plugin.ports[2441].integer = true;
    plugin.ports[2441].default = initial;
    let (s, r) = fixture(plugin);
    let t = first(&s);
    let mut panel = Panel::default();
    if initial == 0.25 {
        panel.shown =
            serde_json::json!({"display":{(t.id.to_string()):{"p2441":[initial,"Bypassed"]}}});
        assert_eq!(panel.display_value(t, 2441), "Bypassed");
    }
    let b = panel.parameters.bank(&mut p, &s, t);
    let mut w = Browser::new(t, &b);
    w.query = "Last switch".into();
    w.filter(&b);
    w.select(2441, &b);
    panel.parameters.window = Some(w);
    let ctx = Context::default();
    let draw = |panel: &mut Panel, p: &mut Patchbay, events: Vec<Event>| {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024., 768.))),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            panel.flush_gesture(ui, p, &s, r.id, true);
            panel.parameter_window(ui.ctx(), p, &s, &r, "Keys", true, false);
        });
        out.textures_delta.clear();
        out
    };
    let point = |out: &FullOutput, text: &str| {
        out.shapes
            .iter()
            .rev()
            .find_map(|s| match &s.shape {
                Shape::Text(x) if x.galley.text() == text => Some(x.pos + x.galley.size() * 0.5),
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {text}"))
    };
    let click = |panel: &mut Panel, p: &mut Patchbay, pos: Pos2| {
        for pressed in [true, false] {
            draw(
                panel,
                p,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        draw(panel, p, vec![])
    };
    for _ in 0..3 {
        draw(&mut panel, &mut p, vec![]);
    }
    let out = draw(&mut panel, &mut p, vec![]);
    let row_pos = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(x) if x.galley.text() == "Pin" => Some(x.pos + x.galley.size() * 0.5),
            _ => None,
        })
        .unwrap();
    click(&mut panel, &mut p, row_pos + vec2(90., 0.));
    let key = |key, modifiers| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    draw(&mut panel, &mut p, vec![key(Key::P, Modifiers::NONE)]);
    let out = draw(&mut panel, &mut p, vec![]);
    assert_eq!(panel.parameters.bank(&mut p, &s, t).order, [2441]);
    let out = click(&mut panel, &mut p, point(&out, "Unpin"));
    assert!(panel.parameters.bank(&mut p, &s, t).order.is_empty());
    let out = click(&mut panel, &mut p, point(&out, "Pin"));
    assert_eq!(panel.parameters.bank(&mut p, &s, t).order, [2441]);
    click(&mut panel, &mut p, point(&out, "Last switch"));
    assert!(p.managed.as_ref().unwrap().action.is_none());
    p.enabled = true;
    let out = draw(&mut panel, &mut p, vec![]);
    click(&mut panel, &mut p, point(&out, "Last switch"));
    let (op, body, _) = p.managed.as_mut().unwrap().action.take().expect("edit");
    assert_eq!(op, "rack-plugin");
    assert!(
        matches!(serde_json::from_str::<Edit>(&body).unwrap(),Edit::Set{id,key,value,temporary:false,..} if id==t.id && key=="p2441" && value==expected)
    );
}

#[test]
fn scrolling_and_idle_frames_only_draw_the_viewport() {
    let tmp = Temp::new();
    let mut p = tmp.patch();
    let ctx = Context::default();
    for n in [775, 2442] {
        let (s, _) = fixture(plugin(n));
        let t = first(&s);
        let mut panel = Panel::default();
        let b = panel.parameters.bank(&mut p, &s, t);
        let mut window = Browser::new(t, &b);
        for offset in [0., 0., 7500., 15000.] {
            let mut out = ctx.run_ui(RawInput::default(), |ui| {
                ui.set_width(680.);
                let scroll = ScrollArea::vertical()
                    .max_height(300.)
                    .vertical_scroll_offset(offset);
                panel.parameter_list(ui, &mut window, &b, t, scroll, &p, false);
            });
            out.textures_delta.clear();
            let visible = out
                .shapes
                .iter()
                .filter(|s| matches!(&s.shape,Shape::Text(x) if x.galley.text()=="Pin"))
                .count();
            assert!(
                (1..=12).contains(&visible),
                "{n} at {offset}: {visible} rows"
            );
            assert!(
                out.shapes.iter().any(
                    |s| matches!(&s.shape,Shape::Text(x) if x.galley.text().starts_with("[p0]"))
                ) == (offset == 0.)
            );
        }
    }
}

#[test]
fn close_on_session_or_processor_loss() {
    for change_session in [true, false] {
        let tmp = Temp::new();
        let mut p = tmp.patch();
        let (mut s, r) = fixture(plugin(10));
        let mut panel = Panel::default();
        let t = first(&s);
        let b = panel.parameters.bank(&mut p, &s, t);
        panel.parameters.window = Some(Browser::new(t, &b));
        if change_session {
            Arc::make_mut(&mut s.doc).uuid = crate::session::uuid().unwrap();
        } else {
            Arc::make_mut(&mut s.doc).chains = None;
        }
        panel.parameter_window(&Context::default(), &mut p, &s, &r, "Keys", true, false);
        assert!(!panel.browsing_parameters());
    }
}

#[test]
fn inspector_drag_moves_reading_and_keeps_alias_in_both_views() {
    let tmp = Temp::new();
    let mut p = tmp.patch();
    let (s, _) = fixture(plugin(2));
    let t = first(&s);
    p.managed.as_mut().unwrap().pins.set(
        &s.doc.uuid,
        t.id,
        &pins::signature(t),
        vec![pin("p0", "First"), pin("p2", "Level")],
    );
    let ctx = Context::default();
    let mut panel = Panel::default();
    let mut draw = |events: Vec<Event>| {
        let mut points = vec![];
        let mut output = ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                ui.set_width(300.);
                let b = panel.parameters.bank(&mut p, &s, t);
                for &i in &b.order {
                    points.push(ui.cursor().min + vec2(9., 12.));
                    panel.inspector_row(ui, &mut p, t, i, false);
                }
            },
        );
        output.textures_delta.clear();
        points
    };
    let points = draw(vec![]);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    draw(vec![
        Event::PointerMoved(points[1]),
        button(points[1], true),
    ]);
    draw(vec![Event::PointerMoved(points[0])]);
    draw(vec![button(points[0], false)]);
    let b = panel.parameters.bank(&mut p, &s, t);
    assert_eq!(b.order, [2, 0]);
    assert_eq!(b.alias("p2"), Some("Level"));
    assert!(panel.field.is_none() && panel.draft.is_none());
    assert!(p.managed.unwrap().action.is_none());
}

#[test]
fn expanded_modern_diagnostics_stay_compact() {
    for format in ["VST3", "CLAP"] {
        let tmp = Temp::new();
        let mut patch = tmp.patch();
        let mut d = plugin(2442);
        d.format = format.into();
        d.ports.extend(vec![d.ports.last().unwrap().clone(); 28]);
        let (s, r) = fixture(d);
        let t = first(&s);
        let mut panel = Panel::default();
        let ctx = Context::default();
        ctx.memory_mut(|m| m.set_everything_is_visible(true));
        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            ui.set_width(354.);
            panel.controls(ui, &mut patch, &s, r.id, t, false, None);
            assert!(ui.min_rect().height() < 900.);
        });
        out.textures_delta.clear();
        assert_eq!(panel.parameters.counts(&mut patch, &s, t), (2442, 29));
        let labels: Vec<_> = out
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Text(text) => Some(text.galley.text()),
                _ => None,
            })
            .collect();
        assert!(labels.contains(&"Browse 29 readings…"), "{labels:?}");
        assert!(
            !labels
                .iter()
                .any(|s| s.contains("Cutoff") || s.contains("Level"))
        );
    }
}

#[test]
fn diagnostics_share_columns_at_each_width() {
    for width in [180., 354., 660.] {
        let ctx = Context::default();
        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = vec2(6., 3.);
            detail(ui, "Name", "Synth", false);
            detail(ui, "SHA-256", &"a".repeat(64), true);
            detail(ui, "Path", "/tmp/plugin", true);
            detail(ui, "controller", "146589 bytes", false);
            assert!(ui.min_rect().width() <= width + 1.);
        });
        out.textures_delta.clear();
        let positions: Vec<_> = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(t)
                    if matches!(t.galley.text(), "Synth" | "/tmp/plugin" | "146589 bytes") =>
                {
                    Some(t.pos.x)
                }
                _ => None,
            })
            .collect();
        assert_eq!(positions.len(), 3);
        assert!(
            positions.iter().all(|x| *x == positions[0]),
            "{positions:?}"
        );
    }
}

#[test]
fn preset_preview_aligns_columns_and_limits_long_banks() {
    for (width, n) in [(196., 2), (354., 2), (660., 2442)] {
        let mut d = plugin(n);
        d.ports[0].name = "Attack".into();
        d.ports[1].name = "Sidechain".into();
        d.ports[1].toggle = true;
        d.ports[1].default = 0.;
        let (mut s, r) = fixture(d);
        let t = &mut Arc::make_mut(&mut s.doc).chains.as_mut().unwrap()[0].processors[0];
        let mut controls = t.controls.clone();
        controls.insert("p0".into(), 0.125);
        controls.insert("p1".into(), 1.);
        t.presets.insert(
            "Example".into(),
            shoal::plugins::Snapshot {
                controls,
                ..Default::default()
            },
        );
        let temp = Temp::new();
        let mut patch = temp.patch();
        let mut panel = Panel {
            preview: Some((t.id, false, "Example".into())),
            ..Default::default()
        };
        let ctx = Context::default();
        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            ui.set_width(width);
            ScrollArea::vertical().max_height(510.).show(ui, |ui| {
                panel.presets(ui, &mut patch, t, r.id);
                assert!(ui.min_rect().height() < 550.);
                ui.add_space(600.); // Force the outer Inspector scrollbar.
            });
        });
        out.textures_delta.clear();
        let edge = |label: &str| {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == label => {
                        Some(t.pos.x + t.galley.rect.right())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {label}"))
        };
        for (header, values) in [("Current", ["0.5", "Off"]), ("Preset", ["0.125", "On"])] {
            for value in values {
                assert!((edge(value) - edge(header)).abs() < 1.1, "{width} {value}");
            }
        }
        assert!(edge("Preset") > edge("Current"));
        for label in ["Preset", "0.125", "On"] {
            assert!(edge(label) <= width - 6., "{width} {label} {}", edge(label));
        }
        assert!(edge("Apply preset") > 0.);
        assert!(patch.managed.unwrap().action.is_none());
    }
}

#[test]
fn live_overlay_does_not_mutate_the_verified_document() {
    let (mut s, r) = fixture(plugin(2));
    let id = first(&s).id;
    let saved = first(&s).clone();
    let k = r.id.to_string();
    s.data = json!({"patches":{&k:{"id":id,"program":5,"generation":2,"edit":3,"valid":true,"saved":false}},"live_controls":{&k:[0.25,0.125]}});
    let mut panel = Panel::default();
    panel.live.refresh(&s, r.id);
    let key = first(&s).plugin.key(0);
    assert_eq!(panel.live.raw(first(&s), &key), 0.25);
    assert_eq!(first(&s), &saved);
    let tmp = Temp::new();
    let mut patch = tmp.patch();
    panel
        .live
        .send(&mut patch, r.id, json!({"key":key,"value":0.75}));
    let (_, body, _) = patch.managed.unwrap().action.unwrap();
    let command = serde_json::from_str::<Value>(&body).unwrap()["live_patch"].take();
    assert_eq!(command["edit"], 3);
    assert_eq!(command["program"], 5);
    assert_eq!(command["generation"], 2);
    s.data = Value::Null;
    panel.live.refresh(&s, r.id);
    assert_eq!(panel.live.raw(first(&s), &key), 0.5);
}
