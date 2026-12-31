//! Read-only device associations. A device may expose several nodes or none.
use super::*;

#[derive(Default)]
pub(super) struct Devices {
    pub open: bool,
    pub(super) audio: super::virtual_audio::Panel,
    query: String,
    hide_empty: bool,
}

struct Device<'a> {
    item: &'a Item,
    title: &'a str,
    nodes: Vec<&'a Card>,
}

fn text(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|v| !v.trim().is_empty())
}

fn role(card: &Card) -> &str {
    let Facts::Node { class, .. } = &card.node.record.facts else {
        unreachable!()
    };
    match text(class) {
        Some("Audio/Sink") => "Audio playback",
        Some("Audio/Source") => "Audio capture",
        Some("Video/Source") => "Video capture",
        Some("Video/Sink") => "Video playback",
        other => other.unwrap_or("Node"),
    }
}

fn matches(item: &Item, q: &str) -> bool {
    let (Facts::Device {
        name,
        description,
        class,
        ..
    }
    | Facts::Node {
        name,
        description,
        class,
        ..
    }) = &item.record.facts
    else {
        return false;
    };
    format!("#{}", item.key.id).contains(q)
        || [name, description, class]
            .into_iter()
            .filter_map(text)
            .any(|s| s.to_lowercase().contains(q))
}

impl Devices {
    fn inventory<'a>(&self, graph: &'a Graph) -> Vec<Device<'a>> {
        let q = self.query.trim().to_lowercase();
        let mut devices = Vec::new();
        for item in &graph.devices {
            let Facts::Device {
                name, description, ..
            } = &item.record.facts
            else {
                continue;
            };
            let mut nodes: Vec<_> = graph.cards.iter().filter(|card| {
                matches!(card.node.record.facts, Facts::Node { device: Some(id), .. } if id == item.key.id)
            }).collect();
            if self.hide_empty && nodes.is_empty() {
                continue;
            }
            if !q.is_empty()
                && !matches(item, &q)
                && !nodes
                    .iter()
                    .any(|c| matches(&c.node, &q) || role(c).to_lowercase().contains(&q))
            {
                continue;
            }
            nodes.sort_by_key(|c| (role(c), c.node.key.id));
            let title = text(description)
                .or_else(|| text(name))
                .unwrap_or("Unknown device");
            devices.push(Device { item, title, nodes });
        }
        devices.sort_by_key(|d| (d.nodes.is_empty(), d.title, d.item.key.id));
        devices
    }
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        graph: &Graph,
        patch: &crate::gui::patchbay::Patchbay,
    ) -> Option<Target> {
        if self.audio.show(ui, graph, patch) {
            return self.audio.locate.take();
        }
        let mut jump = None;
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.query)
                    .hint_text("Device, node, type or ID")
                    .desired_width((ui.available_width() - 62.).max(80.)),
            );
            if ui.small_button("Clear").clicked() {
                self.query.clear();
                self.hide_empty = false;
            }
        });
        ui.checkbox(&mut self.hide_empty, "Hide devices without nodes");
        let devices = self.inventory(graph);
        ui.colored_label(
            DIM,
            format!("{} of {} devices", devices.len(), graph.devices.len()),
        );
        if devices.is_empty() {
            ui.label(if graph.devices.is_empty() {
                "No devices reported by PipeWire."
            } else {
                "No matching devices."
            });
        }
        let searching = !self.query.trim().is_empty();
        ScrollArea::vertical()
            .id_salt(("device_list", searching, self.hide_empty))
            .show(ui, |ui| {
                for Device { item, title, nodes } in devices {
                    let Facts::Device { name, class, .. } = &item.record.facts else {
                        unreachable!()
                    };
                    ui.separator();
                    ui.push_id(item.key, |ui| {
                        let count = nodes.len();
                        let unit = if count == 1 { "node" } else { "nodes" };
                        let color = if count == 0 { DIM } else { MINT };
                        let mut kinds = nodes.iter().map(|n| role(n)).collect::<Vec<_>>();
                        kinds.dedup();
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(DIM, format!("#{}", item.key.id));
                            ui.colored_label(color, format!("{count} {unit}"));
                            if count > 0 {
                                ui.small(kinds.join("  ·  "));
                            }
                        });
                        CollapsingHeader::new(RichText::new(title).strong().color(TEXT))
                            .wrap_mode(TextWrapMode::Wrap)
                            .id_salt(("device", searching))
                            .default_open(searching)
                            .show_unindented(ui, |ui| {
                                inspector::table(
                                    ui,
                                    [
                                        (
                                            "Raw name".into(),
                                            text(name).unwrap_or("Unknown").to_owned(),
                                        ),
                                        (
                                            "Media class".into(),
                                            text(class).unwrap_or("Unknown").to_owned(),
                                        ),
                                    ],
                                    false,
                                );
                                for card in nodes {
                                    ui.push_id(card.node.key, |ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            if ui
                                                .button("Locate")
                                                .on_hover_text(
                                                    "Select and centre this node on the graph",
                                                )
                                                .clicked()
                                            {
                                                jump = Some(Target::node(card.node.key));
                                            }
                                            ui.colored_label(MINT, role(card));
                                            ui.colored_label(DIM, format!("#{}", card.node.key.id));
                                        });
                                        ui.label(friendly(graph, card));
                                    });
                                }
                            });
                    });
                }
            });
        jump
    }
}

#[cfg(feature = "gui-qa")]
pub(in crate::gui) fn inventory_items(graph: &Graph) -> impl Iterator<Item = &Item> {
    Devices::default()
        .inventory(graph)
        .into_iter()
        .map(|device| device.item)
}

impl Navigation {
    pub(super) fn devices_button(&mut self, ui: &mut Ui, _graph: &Graph) {
        let button = ui
            .selectable_label(self.devices.open, "Devices")
            .on_hover_text("Manage virtual audio or locate hardware");
        if self.patch.clicked(button, "devices") {
            if self.devices.open {
                self.devices.close();
            } else {
                self.devices.open = true;
            }
        }
    }
    pub(in crate::gui) fn devices_open(&self) -> bool {
        self.devices.open
    }
    pub(super) fn devices_window(&mut self, ui: &Ui, graph: &Graph) {
        if !self.devices.open {
            return;
        }
        let mut open = true;
        let mut locate = None;
        Window::new("Devices")
            .open(&mut open)
            .collapsible(false)
            .default_size([760., 490.])
            .min_size([440., 260.])
            .resizable(true)
            .frame(Frame::window(ui.style()).fill(PANEL).inner_margin(14.))
            .show(ui.ctx(), |ui| {
                ui.visuals_mut().override_text_color = Some(TEXT);
                ui.spacing_mut().item_spacing = vec2(10., 8.);
                ui.set_min_size(ui.available_size());
                locate = self.devices.show(ui, graph, &self.patch);
            });
        if !open
            || locate.is_some()
            || ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.devices.close();
        }
        if let Some(t) = locate {
            self.ws.select(t, false);
            self.pending_center = Some(t);
            self.search = false;
            self.inspector = true;
            ui.ctx().request_repaint();
        }
    }
}
impl Devices {
    pub(super) fn close(&mut self) {
        self.open = false;
        self.audio.dismiss();
    }
}
