//! Opt-in instrumentation for the isolated Wayland suite. Runs at the end
//! of the scene's paint list, before buffer swap. No production data export.
use crate::{feed::View, graph::Item};
use eframe::{
    egui::{self, Ui},
    egui_glow::CallbackFn,
};
use std::sync::Arc;

pub fn painted(ui: &Ui, view: &View, items: &[&Item], drawn: &[[u32; 5]]) {
    if std::env::var_os("SHOAL_QA").is_none() {
        return;
    }
    // Topology coverage includes the on-demand inventory, even with its panel closed.
    let devices = view
        .graph
        .as_deref()
        .into_iter()
        .flat_map(super::navigation::inventory_items);
    let data = serde_json::json!({
        "phase":view.phase,"revision":view.revision,"generation":view.generation,
        "drawn":drawn,"items":items.iter().copied().chain(devices).map(|i|&i.record).collect::<Vec<_>>(),
    });
    ui.painter().add(egui::PaintCallback {
        rect: ui.max_rect(),
        callback: Arc::new(CallbackFn::new(move |_, _| println!("{data}"))),
    });
}

pub fn pause(ui: &Ui) {
    if std::env::var_os("SHOAL_QA").is_some() && ui.input(|i| i.key_pressed(egui::Key::P)) {
        println!("paused");
        std::thread::sleep(std::time::Duration::from_secs(2));
        println!("resumed");
    }
}

// A deterministic synthetic hover for the headless 1080p fixture.
pub fn pointer(input: &mut egui::RawInput) {
    if std::env::var_os("SHOAL_QA").is_none() {
        return;
    }
    let motion = input.events.iter().find_map(|event| match event {
        egui::Event::Key {
            key: egui::Key::H,
            pressed: true,
            ..
        } => Some(egui::Event::PointerMoved(egui::pos2(570., 172.))),
        egui::Event::Key {
            key: egui::Key::J,
            pressed: true,
            ..
        } => Some(egui::Event::PointerGone),
        _ => None,
    });
    if let Some(event) = motion {
        input.events.push(event)
    }
}

// One synthetic input per requested frame. The test driver waits for the GL
// paint callback before sending the next event. No hooks in the gui build.
use std::io::BufRead;
use std::sync::mpsc::{Receiver, sync_channel};

pub struct Driver {
    ctx: egui::Context,
    events: Receiver<String>,
    sequence: u64,
    dense: bool,
}

impl Driver {
    pub fn new(ctx: egui::Context) -> Option<Self> {
        let mode = std::env::var("SHOAL_INTERACTION_TEST").ok()?;
        let zoom = ctx.clone();
        let (send, events) = sync_channel(1);
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Some(Self {
            ctx: zoom,
            events,
            sequence: 0,
            dense: mode == "dense",
        })
    }

    pub fn input(&mut self, input: &mut egui::RawInput) {
        use egui::{Event, Key, Modifiers, PointerButton};
        let Ok(line) = self.events.try_recv() else {
            return;
        };
        self.sequence += 1;
        let mut words = line.split_whitespace();
        let action = words.next().unwrap();
        if action == "scale125" {
            self.ctx.set_zoom_factor(1.25);
            return;
        }
        let modifiers = match action {
            "ctrl" => Modifiers::CTRL,
            "subtract" => Modifiers::CTRL | Modifiers::SHIFT,
            "add" | "unadd" => Modifiers::SHIFT,
            "larger" | "save" | "new" | "open" | "import" | "export" | "all" | "find" | "undo"
            | "redo" => Modifiers::COMMAND,
            _ => Modifiers::NONE,
        };
        let events = &mut input.events;
        let mut number = || words.next().unwrap().parse::<f32>().unwrap();
        match action {
            "pause" => std::thread::sleep(std::time::Duration::from_secs(2)),
            "frame" => {}
            "wheel" | "hwheel" | "hstart" => events.push(Event::MouseWheel {
                unit: if action == "hstart" {
                    egui::MouseWheelUnit::Point
                } else {
                    egui::MouseWheelUnit::Line
                },
                phase: if action == "hstart" {
                    egui::TouchPhase::Start
                } else {
                    egui::TouchPhase::Move
                },
                source: egui::MouseWheelSource::Unknown,
                delta: if action != "wheel" {
                    egui::vec2(number(), 0.)
                } else {
                    egui::vec2(0., number())
                },
                modifiers,
            }),
            "move" | "down" | "up" | "add" | "unadd" | "pan" | "end" | "right" | "release"
            | "ctrl" | "subtract" => {
                let pos = egui::pos2(number(), number());
                events.push(Event::PointerMoved(pos));
                if action != "move" {
                    let button = if matches!(action, "pan" | "end") {
                        PointerButton::Middle
                    } else if matches!(action, "right" | "release") {
                        PointerButton::Secondary
                    } else {
                        PointerButton::Primary
                    };
                    events.push(Event::PointerButton {
                        pos,
                        button,
                        pressed: matches!(
                            action,
                            "down" | "add" | "pan" | "right" | "ctrl" | "subtract"
                        ),
                        modifiers,
                    });
                }
            }
            "text" => events.push(Event::Text(line[5..].into())),
            _ => {
                let key = match action {
                    "delete" | "hold_delete" => Key::Delete,
                    "last_cell" => Key::End,
                    "larger" => Key::Plus,
                    "save" => Key::S,
                    "new" => Key::N,
                    "open" => Key::O,
                    "import" => Key::I,
                    "export" => Key::E,
                    "all" => Key::A,
                    "undo" => Key::Z,
                    "redo" => Key::Y,
                    "find" | "fit" => Key::F,
                    "escape" => Key::Escape,
                    "reset" => Key::Home,
                    "retry" => Key::R,
                    "enter" => Key::Enter,
                    "actual" => Key::Num1,
                    _ => panic!("unexpected test input"),
                };
                for pressed in [true, false] {
                    if !pressed && action == "hold_delete" {
                        break;
                    }
                    events.push(Event::Key {
                        key,
                        pressed,
                        repeat: false,
                        physical_key: None,
                        modifiers,
                    });
                }
            }
        }
    }

    pub fn replay(&self, view: &mut View) {
        if !self.dense {
            return;
        }
        let Some(graph) = &view.graph else { return };
        use crate::{
            graph::Graph,
            model::{Facts, Inventory},
        };
        // Five disjoint copies of the private M0 snapshot, all IDs remapped.
        let mut inv = Inventory::new(view.generation);
        let nodes = graph
            .cards
            .iter()
            .flat_map(|c| std::iter::once(&c.node).chain(&c.inputs).chain(&c.outputs));
        let items = graph
            .devices
            .iter()
            .chain(nodes)
            .chain(graph.wires.iter().map(|w| &w.link));
        for item in items {
            for copy in 0..5 {
                let mut r = item.record.clone();
                let shift = copy * 10000;
                r.id += shift;
                r.serial = r.serial.map(|s| s + u64::from(shift));
                match &mut r.facts {
                    Facts::Node { device, name, .. } => {
                        *device = device.map(|n| n + shift);
                        if let Some(name) = name {
                            name.push_str(&format!(" / {}", copy + 1));
                        }
                    }
                    Facts::Port { node, .. } => *node = node.map(|n| n + shift),
                    Facts::Link {
                        output_node,
                        input_node,
                        output_port,
                        input_port,
                        ..
                    } => {
                        for id in [output_node, input_node, output_port, input_port] {
                            *id += shift;
                        }
                    }
                    _ => {}
                }
                let token = inv.announce(r.id);
                inv.update(token, |_| r);
            }
        }
        view.graph = Some(Arc::new(Graph::project(&inv, inv.snapshot().unwrap())));
    }

    pub fn painted(
        &self,
        ui: &Ui,
        view: &View,
        nav: &super::navigation::Navigation,
        library: &super::sessions::Library,
    ) {
        let Some(graph) = &view.graph else { return };
        let ws = &nav.ws;
        let mut data = serde_json::json!({
            "mixer_focus":nav.mixer.as_ref().and_then(|p|p.focus),"scale":ui.ctx().zoom_factor(),"workspace":nav.mixer.as_ref().map(|p|p.id),"session":library.state(),"disabled":nav.patch.disabled,"seq":self.sequence,"generation":view.generation,"revision":view.revision,
            "camera":[ws.camera.scale,ws.camera.offset[0]+nav.origin.x,ws.camera.offset[1]+nav.origin.y],
            "size":nav.size,"positions":ws.positions.iter().map(|(k,p)|(k.id.to_string(),p)).collect::<std::collections::BTreeMap<_,_>>(),
            "selected":ws.selected.nodes().map(|k|k.id).collect::<Vec<_>>(),
            "selected_links":ws.selected.links().map(|k|k.id).collect::<Vec<_>>(),
            "port":ws.focus().and_then(|f|f.port.map(|k|k.id)),
            "highlighted":nav.highlighted,
            "submitted":nav.patch.sequence,"stereo":nav.patch.stereo,
            "invalid":nav.patch.invalid.as_ref().map(|(_,reason)|reason),
            "notice":nav.patch.notice.as_ref().map(|(reason,_)|reason),
            "preview":nav.patch.preview.iter().flat_map(|plan|plan.legs.iter().map(|l|[l.pair.0.1.id,l.pair.1.1.id])).collect::<Vec<_>>(),
            "cables":nav.patch.pending.len(),"modal":nav.patch.busy(),
            "completed":nav.patch.completed.id,"result":nav.patch.completed.lines,"operation":nav.patch.status.id,"phase":view.phase,"buttons":nav.patch.buttons,"patching":nav.patch.enabled,"owned":nav.patch.status.owned.iter().map(|t|t.id).collect::<Vec<_>>(),
            "pending":nav.patch.status.pending,"lines":nav.patch.status.lines,"wire":nav.wire().map(|t|t.id),
            "hover":nav.hover.and_then(|f|f.port.map(|k|k.id)),
            "query":nav.query,"search":nav.search,
            "links":graph.wires.len(),"ports":graph.cards.iter().map(|c|c.inputs.len()+c.outputs.len()).sum::<usize>(),
        });
        #[cfg(feature = "service-qa")]
        if let Some(panel) = nav.mixer.as_ref().and_then(|page| page.offline.as_ref()) {
            data["offline"] = panel.shown.clone();
        }
        #[cfg(feature = "studio")]
        if let Some(panel) = nav.mixer.as_ref().and_then(|page| page.studio.as_ref()) {
            data["plugin_feedback"] = panel.shown.clone();
        }
        if let Some(state) = nav.patch.rack_state() {
            let racks = state.racks.as_ref().unwrap();
            let labels = racks
                .names
                .iter()
                .map(|(t, n)| (t.id.to_string(), n))
                .collect::<std::collections::BTreeMap<_, _>>();
            data["racks"] = serde_json::json!({
                "workers":racks.workers, "labels":labels,
                "chains":state.doc.chains,"studio":state.data.get("studio"),"saved":state.doc.racks, "revision":state.doc.revision,
                "instance":state.data["instance"], "routes":state.data["routes"],
                "detail":nav.rack_detail, "list":nav.rack_list
            });
        }
        ui.painter().add(egui::PaintCallback {
            rect: ui.max_rect(),
            callback: Arc::new(CallbackFn::new(move |_, _| println!("{data}"))),
        });
    }
}
