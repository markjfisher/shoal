//! Rack inspection shares the canvas selection, centering and side panel.
use super::*;
use crate::{
    gui::{managed::State, racks::Worker},
    session::{self, racks::Definition},
};
const GOLD: Color32 = Color32::from_rgb(255, 190, 108);
const BLUE: Color32 = Color32::from_rgb(122, 184, 255);

fn status(w: &Worker) -> (&'static str, Color32) {
    match w.state.as_str() {
        "bound" => ("Bound", MINT),
        "starting" => ("Starting", BLUE),
        "quarantined" => ("Quarantined", Color32::LIGHT_RED),
        _ => ("Stopped", DIM),
    }
}
fn shape(d: &Definition) -> String {
    format!(
        "{} in   /   {} out",
        d.plan.external(false).count(),
        d.plan.external(true).count()
    )
}
fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(4.);
    ui.label(RichText::new(text).size(12.).strong().color(DIM));
}
impl Navigation {
    pub(super) fn racks_button(&mut self, ui: &mut Ui) {
        let Some(s) = self.patch.rack_state() else {
            return;
        };
        let workers = &s.racks.as_ref().unwrap().workers;
        let bound = workers.iter().filter(|w| w.binding.is_some()).count();
        let color = if workers.iter().any(|w| w.fault.is_some()) {
            Color32::LIGHT_RED
        } else {
            MINT
        };
        let r = ui
            .selectable_label(
                self.rack_list || self.rack_detail.is_some(),
                RichText::new(if s.diagnostic() {
                    format!("Native racks   {bound}/{}", workers.len())
                } else if s.doc.schema >= 3 {
                    format!("Racks   {}   ·   Offline", workers.len())
                } else {
                    format!("Racks   {bound}/{}", workers.len())
                })
                .color(color),
            )
            .on_hover_text("Inspect racks and verified ports");
        if self.patch.clicked(r, "racks") {
            self.rack_list = !self.rack_list || self.search;
            self.rack_detail = None;
            self.inspector = false;
            self.search = false;
        }
    }
    pub(super) fn racks(&mut self, ui: &mut Ui, g: &Graph) {
        let Some(state) = self.patch.managed.as_ref().and_then(|a| a.state.clone()) else {
            return;
        };
        let Some(racks) = &state.racks else { return };
        let defs = state.doc.racks.as_deref().unwrap();
        if let Some(id) = self.patch.created {
            if defs.iter().any(|d| d.plan.id == id) {
                self.rack_list = false;
                self.rack_detail = Some(id);
                self.patch.created = None;
            } else if !self.patch.status.pending {
                self.patch.created = None;
            }
        }
        let mut jump = None;
        ScrollArea::vertical()
            .id_salt(("racks", self.rack_detail))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if state.diagnostic() {
                        ui.colored_label(GOLD, state.native_label());
                        return;
                    }
                    ui.colored_label(GOLD, "Safety mute");
                    ui.colored_label(DIM, "All rack outputs are silent");
                });
                self.rack_controls(ui, &state);
                if let Some(i) = racks
                    .workers
                    .iter()
                    .position(|w| Some(w.id) == self.rack_detail)
                {
                    let w = &racks.workers[i];
                    let d = &defs[i];
                    if self.patch.clicked(ui.button("‹  All racks"), "rack_back") {
                        self.inspector = false;
                        self.rack_detail = None;
                        self.rack_list = true;
                        return;
                    }
                    jump = self.rack_info(ui, g, &state, d, w);
                } else {
                    heading(ui, "SESSION RACKS");
                    for (i, (w, d)) in racks.workers.iter().zip(defs).enumerate() {
                        let (label, color) = status(w);
                        ui.horizontal(|ui| {
                            let button = Button::new(RichText::new(&d.name).size(16.).color(TEXT))
                                .min_size(vec2((ui.available_width() - 110.).max(70.), 38.))
                                .wrap();
                            if self.patch.clicked(ui.add(button), &format!("rack{i}")) {
                                self.rack_detail = Some(w.id);
                                self.rack_list = false;
                                jump = w.binding.as_ref().map(|b| Target::node(b.node));
                            }
                            if self
                                .patch
                                .clicked(ui.button("Open rack"), &format!("open_rack{i}"))
                            {
                                self.enter_rack(ui.ctx(), d.plan.id);
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(color, label);
                            ui.colored_label(DIM, shape(d));
                            if let Some(b) = &w.binding {
                                let n = g
                                    .wires
                                    .iter()
                                    .filter(|l| l.from.0 == b.node || l.to.0 == b.node)
                                    .count();
                                ui.label(format!("{n} linked"));
                            }
                        });
                        ui.separator();
                    }
                    ui.colored_label(
                        DIM,
                        if state.data["fixture_routing"] != true {
                            "Observation only · use the manager CLI."
                        } else if !self.patch.enabled {
                            "View only. Enable editing in this window to manage racks and routes."
                        } else if defs.is_empty() {
                            "Create a rack to declare its inputs and outputs."
                        } else if state.data["live_studio"].is_object() {
                            state.native_label()
                        } else if state.diagnostic() {
                            "Private server only · active racks process their connected inputs."
                        } else if state.doc.schema >= 3 {
                            "Open a rack for offline processing · native audio disabled"
                        } else if state.data["service"] == "active" {
                            "Choose a rack to inspect its ports and saved routes."
                        } else {
                            "Review activation to start the racks and restore eligible routes."
                        },
                    );
                }
            });
        if let Some(t) = jump {
            self.inspector = true;
            self.pending_center = Some(t);
            ui.ctx().request_repaint();
        }
    }
    fn rack_controls(&mut self, ui: &mut Ui, state: &State) {
        let ready = !self.patch.status.pending && !self.patch.busy();
        if state.data["fixture_routing"] == true {
            if !self.patch.enabled {
                let button=ui.add_enabled(ready,Button::new("Enable editing")).on_hover_text("Allow rack changes and managed routing in this window. Changes save immediately.");
                if self.patch.clicked(button, "rack_enable") {
                    self.patch.enabled = true;
                }
            } else {
                ui.horizontal_wrapped(|ui| {
                    if self
                        .patch
                        .clicked(ui.add_enabled(ready, Button::new("+ New rack")), "new_rack")
                    {
                        self.patch
                            .open_boundary(state, "rack-create", None, ui.ctx());
                    }
                    if state.doc.schema < 3
                        && !state.active()
                        && self.patch.clicked(
                            ui.add_enabled(ready, Button::new("Review activation…")),
                            "rack_activate",
                        )
                    {
                        self.patch.open_boundary(state, "activate", None, ui.ctx());
                    }
                });
                ui.colored_label(
                    DIM,
                    "Racks and routes save immediately. Save positions with Ctrl+S.",
                );
            }
            ui.separator();
        }
    }
    #[cfg(feature = "studio")]
    fn duplicate_rack(&mut self, ui: &mut Ui, s: &State, w: &Worker, key: &str) -> bool {
        if self.patch.enabled
            && s.doc
                .chains
                .iter()
                .flatten()
                .any(|c| c.rack == w.id && c.network.is_some())
            && self.patch.clicked(
                ui.add_enabled(
                    self.patch.available(),
                    Button::new("Duplicate rack").shortcut_text("muted"),
                ),
                key,
            )
        {
            self.patch
                .managed
                .as_mut()
                .unwrap()
                .pins
                .duplicate_rack(&s.doc, w.id);
            self.patch.managed.as_mut().unwrap().action = Some((
                "rack-plugin",
                serde_json::to_string(&shoal::plugins::Edit::Duplicate { rack: w.id }).unwrap(),
                false,
            ));
            return true;
        }

        false
    }
    pub(super) fn rack_menu(
        &mut self,
        ui: &mut Ui,
        id: shoal::dsp::Id,
        direct: bool,
        declaration: bool,
    ) -> bool {
        let Some(s) = self.patch.managed.as_ref().and_then(|a| a.state.clone()) else {
            return false;
        };
        let Some(w) = s
            .racks
            .as_ref()
            .and_then(|r| r.workers.iter().find(|w| w.id == id))
        else {
            return false;
        };
        let Some(d) = s.doc.racks.iter().flatten().find(|d| d.plan.id == w.id) else {
            return false;
        };
        if declaration {
            if w.binding.is_some() {
                return true;
            }
            ui.colored_label(MINT, &d.name);
            if ui.button("Inspect rack").clicked() {
                self.rack_detail = Some(id);
                self.rack_list = false;
                self.search = false;
                self.inspector = false;
                return true;
            }
        }
        if self.patch.clicked(ui.button("Open rack"), "menu_open") {
            self.enter_rack(ui.ctx(), w.id);
            return true;
        }
        #[cfg(feature = "studio")]
        if self.duplicate_rack(ui, &s, w, "menu_duplicate") {
            return true;
        }
        let mut boundary = |op, title: String| {
            if ui
                .add_enabled(
                    self.patch.available() && w.state != "starting",
                    Button::new(title),
                )
                .on_disabled_hover_text("Requires Managed Edit and no pending operation")
                .clicked()
            {
                self.patch.open_boundary(&s, op, Some(d), ui.ctx());
                return true;
            }
            false
        };
        if boundary("rack-edit", "Name and ports…".into()) {
            return true;
        }
        if !direct {
            return false;
        }
        if declaration && s.active() {
            let label = if w.restart_required {
                "Restart…"
            } else {
                "Start…"
            };
            if boundary("rack-restart", label.into()) {
                return true;
            }
        } else if !declaration && boundary("rack-stop", format!("Stop “{}”…", d.name)) {
            return true;
        }
        boundary("rack-remove", format!("Remove “{}”…", d.name))
    }
    fn rack_info(
        &mut self,
        ui: &mut Ui,
        g: &Graph,
        s: &State,
        d: &Definition,
        w: &Worker,
    ) -> Option<Target> {
        let mut jump = None;
        let live = w.binding.as_ref();
        let selected = self
            .ws
            .focus()
            .filter(|t| live.is_some_and(|b| b.node == t.node))
            .and_then(|t| t.port);
        let (state, color) = status(w);
        ui.heading(&d.name);
        if let Some(b) = live {
            if let Some(c) = g.cards.iter().find(|c| c.node.key == b.node)
                && let Facts::Node {
                    state: Some(status),
                    ..
                } = &c.node.record.facts
            {
                ui.small(format!("Node #{} · {status}", b.node.id));
            }
            self.meter_toggle(ui, g, b.node);
        }
        self.level_inspector(ui, s, w, &d.plan);
        CollapsingHeader::new("Rack and port identifiers")
            .id_salt(("identifiers", w.id))
            .show_unindented(ui, |ui| {
                let ids = [
                    ("Rack ID".into(), w.id.to_string()),
                    ("Node name".into(), format!("shoal-{}-{}", s.doc.uuid, w.id)),
                ];
                let ports = session::racks::ports(&d.plan).map(|(out, p)| {
                    let dir = if out { "Out" } else { "In" };
                    let key = if p.label.starts_with(&format!("{dir} ")) {
                        p.label.clone()
                    } else {
                        format!("{dir} · {}", p.label)
                    };
                    (key, p.machine_name())
                });
                inspector::table(ui, ids.into_iter().chain(ports), true);
            });
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(color, state);
            ui.label(shape(d));
            if self.patch.clicked(ui.button("Open rack"), "inspect_open") {
                self.enter_rack(ui.ctx(), d.plan.id);
            }
            #[cfg(feature = "studio")]
            self.duplicate_rack(ui, s, w, "duplicate_rack");
            if let Some(b) = live
                && ui.button("Centre node").clicked()
            {
                jump = Some(Target::node(b.node));
            }
        });
        if self.patch.enabled {
            let ready = !self.patch.status.pending && !self.patch.busy() && w.state != "starting";
            ui.horizontal_wrapped(|ui| {
                let buttons = if live.is_some() {
                    [("rack-edit", "Name and ports…"), ("rack-stop", "Stop…")]
                } else {
                    [("rack-edit", "Name and ports…"), ("rack-remove", "Remove…")]
                };
                for (op, title) in buttons {
                    if self
                        .patch
                        .clicked(ui.add_enabled(ready, Button::new(title)), op)
                    {
                        self.patch.open_boundary(s, op, Some(d), ui.ctx());
                    }
                }
                if live.is_none()
                    && s.active()
                    && self.patch.clicked(
                        ui.add_enabled(
                            ready,
                            Button::new(if w.restart_required {
                                "Restart…"
                            } else {
                                "Start…"
                            }),
                        ),
                        "rack-restart",
                    )
                {
                    self.patch
                        .open_boundary(s, "rack-restart", Some(d), ui.ctx());
                }
            });
        }
        if let Some(f) = &w.fault {
            ui.colored_label(Color32::LIGHT_RED, f);
        }
        if live.is_none() {
            ui.label(if w.restart_required {
                "Restoration is on hold. Check this rack, then enable editing and choose Restart to restore its eligible connections."
            } else if w.state == "starting" {
                "Waiting for a verified boundary."
            } else if !s.active() {
                "Routing is inactive. Review the session before restoring."
            } else {
                "Review activation or start this rack in edit mode."
            });
        }
        let pins = || {
            session::racks::ports(&d.plan)
                .enumerate()
                .map(|(i, (out, p))| (out, p, live.map(|b| b.ports[i].1)))
        };
        let n = d.plan.external(false).count() + d.plan.external(true).count();
        heading(
            ui,
            &format!(
                "PORTS     {} / {n} VERIFIED",
                if live.is_some() { n } else { 0 }
            ),
        );
        for (i, (out, p, pin)) in pins().enumerate() {
            let active = pin.is_some() && selected == pin;
            let ch = p.channel.as_deref().unwrap_or("");
            let dir = if out { "Out" } else { "In" };
            let mut caption = p.label.clone();
            if !caption.starts_with(&format!("{dir} ")) {
                caption = format!("{dir}  ·  {caption}");
            }
            if !ch.is_empty() && caption.split_whitespace().last() != Some(ch) {
                caption.push_str(&format!("  ·  {ch}"));
            }
            let response = ui
                .add_enabled(
                    pin.is_some(),
                    Button::new(caption)
                        .selected(active)
                        .min_size(vec2(ui.available_width(), 26.))
                        .wrap(),
                )
                .on_hover_text(p.machine_name());
            if self.patch.clicked(response, &format!("rack_pin{i}"))
                && let Some(b) = live
            {
                jump = Some(Target {
                    node: b.node,
                    port: pin,
                });
            }
        }
        if let Some(b) = live {
            jump = self
                .connections(
                    ui,
                    g,
                    Target {
                        node: b.node,
                        port: selected,
                    },
                )
                .or(jump);
        }
        let key = w.id.to_string();
        let mut connected = Vec::new();
        let mut first = true;
        for (i, r) in s.doc.routes.iter().enumerate() {
            let end = if r.output.node == key {
                &r.output
            } else if r.input.node == key {
                &r.input
            } else {
                continue;
            };
            let Some((_, p)) =
                session::racks::ports(&d.plan).find(|(_, p)| p.machine_name() == end.port)
            else {
                continue;
            };
            let row = &s.data["routes"][i];
            let reason = row["reason"].as_str().unwrap_or_default();
            let pending = s.data["pending"]["keys"]
                .as_array()
                .is_some_and(|keys| keys.iter().any(|k| k == &r.key));
            if !pending && row["state"] == "satisfied" {
                connected.push((p.label.clone(), r.key.clone()));
                continue;
            }
            if first {
                heading(ui, "ROUTES TO REVIEW");
                first = false;
            }
            let (label, color) = if pending {
                ("Pending", GOLD)
            } else {
                match row["state"].as_str() {
                    Some("paused") if reason.starts_with("Diverged") => ("Diverged", GOLD),
                    Some("paused") => ("Paused", GOLD),
                    Some("waiting") => ("Waiting", DIM),
                    Some("ready") => ("Ready", BLUE),
                    _ => ("Blocked", Color32::LIGHT_RED),
                }
            };
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(color, label);
                ui.label(format!("{}   ·   {}", r.key, p.label));
            });
            if pending {
                ui.colored_label(DIM, "Await manager confirmation before acting.");
            } else {
                ui.colored_label(DIM, reason.replace(&key, &d.name))
                    .on_hover_text(reason);
                if r.paused.is_some() {
                    ui.label("Review this route in Routes before choosing Resume.");
                } else if live.is_some() {
                    ui.label(row["next"].as_str().unwrap_or_default());
                }
            }
        }
        if !connected.is_empty() {
            connected.sort();
            CollapsingHeader::new(format!("Connected saved routes   {}", connected.len()))
                .id_salt(("connected", w.id))
                .show_unindented(ui, |ui| {
                    inspector::table(ui, connected, true);
                });
        }
        ui.separator();
        ui.push_id(w.id, |ui| {
            let diagnostics = CollapsingHeader::new("Diagnostics").show_unindented(ui, |ui| {
                inspector::table(
                    ui,
                    [
                        ("Session".into(), s.doc.uuid.to_string()),
                        ("Rack".into(), w.id.to_string()),
                        (
                            "Manager".into(),
                            s.data["instance"].as_str().unwrap_or_default().to_owned(),
                        ),
                    ],
                    true,
                );
                ui.label(format!("Server generation  {}", s.data["generation"]));
                if let (Some(pid), Some(gen_id)) = (w.pid, w.generation) {
                    ui.label(format!("Worker PID {pid}   ·   Generation {gen_id}"));
                }
                if live.is_none() {
                    ui.label(format!("Declared node  shoal-{}-{}", s.doc.uuid, w.id));
                }
                if let Some(b) = live
                    && let Some(c) = g.cards.iter().find(|c| c.node.key == b.node)
                {
                    details(ui, &c.node);
                    ui.label(format!("{:?}", b.node));
                }
                // Show the inspected port first, retaining the complete boundary below.
                for (out, p, pin) in pins()
                    .filter(|(_, _, k)| *k == selected)
                    .chain(pins().filter(|(_, _, k)| *k != selected))
                {
                    ui.separator();
                    ui.colored_label(
                        MINT,
                        format!("{}   ·   {}", if out { "Output" } else { "Input" }, p.label),
                    );
                    ui.label(p.id.to_string());
                    if let Some(k) = pin
                        && let Some(item) = g
                            .cards
                            .iter()
                            .flat_map(|c| c.inputs.iter().chain(&c.outputs))
                            .find(|item| item.key == k)
                    {
                        details(ui, item);
                        ui.label(format!("{k:?}"));
                    } else {
                        ui.label(p.machine_name());
                    }
                }
            });
            self.patch
                .clicked(diagnostics.header_response, "rack_diagnostics");
        });
        jump
    }
}
