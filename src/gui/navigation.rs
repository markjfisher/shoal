//! Translate gestures into local view changes or validated patch proposals.
use super::canvas::{DIM, MINT, PANEL, TEXT};
use crate::{
    graph::{Card, Graph, Item},
    model::{Facts, Token},
    workspace::{
        Arrange, Combine, Member, Selection, Target, Workspace, friendly,
        geometry::{Bounds, SceneGeometry},
    },
};
use eframe::egui::*;
mod definitions;
mod gestures;
mod menu;
mod racks;
use gestures::Press;
use menu::Menu;

#[derive(Default)]
pub struct Navigation {
    pub(super) defs: definitions::Definitions,
    pub mixer: Option<super::mixer::Page>,
    last_click: Option<Token>,
    pub patch: super::patchbay::Patchbay,
    pub ws: Workspace,
    #[cfg(feature = "gui-qa")]
    pub highlighted: Vec<u32>,
    pub hover: Option<Target>,
    pub origin: Pos2,
    pub size: [f32; 2],
    pub query: String,
    pub search: bool,
    pub open_views: bool,
    pub(super) inspector: bool,
    pub rack_list: bool,
    pub rack_detail: Option<shoal::dsp::Id>,
    pub(super) viewport: Vec2,
    deferred_inspector: Option<(Target, f64)>,
    pub(super) manual_camera: bool,
    revision: Option<u64>,
    focus_search: bool,
    pending_center: Option<Target>,
    press: Option<Press>,
    menu: Option<Menu>,
    canvas_focus: bool,
    pub marquee: Option<Rect>,
}

impl Navigation {
    pub fn idle(&self) -> bool {
        self.press.is_none() && self.menu.is_none()
    }
    pub fn reset_session(&mut self, restore: bool) {
        self.cancel_press();
        self.clear();
        self.search = false;
        self.pending_center = None;
        self.menu = None;
        self.patch.enabled = false;
        self.patch.stereo = false;
        self.defs = Default::default();
        if restore {
            self.revision = None;
        } else {
            self.ws.clear_history();
        }
    }
    pub fn resize(&mut self, graph: &Graph, size: Vec2) {
        if self.viewport != size {
            self.cancel_press();
            if !self.manual_camera {
                self.fit_all(graph);
            }
            self.viewport = size;
        }
    }
    pub fn sync(&mut self, graph: &Graph, revision: u64, body: Rect, live: bool) {
        self.origin = body.min + vec2(34., 56.);
        self.size = [
            (body.width() - 68.).max(1.),
            (body.height() - 76. - if graph.devices.is_empty() { 0. } else { 46. }).max(1.),
        ];
        if !live {
            self.cancel_press();
            self.menu = None;
            self.hover = None;
        }
        if self.revision != Some(revision) {
            self.cancel_stale(graph);
            self.menu = None;
            self.ws.sync(graph, self.size);
            self.check_geometry(graph);
            if self.ws.selected.is_empty() && self.ws.port.is_none() {
                self.inspector = false;
            }
            self.revision = Some(revision);
        }
    }

    pub fn area(&self, body: Rect) -> Rect {
        if self.search || self.inspector || self.rack_list || self.rack_detail.is_some() {
            let width = if self.patch.rack_state().is_some() {
                398.
            } else {
                346.
            };
            body.with_max_x(body.right() - (body.width() * 0.4).min(width))
        } else {
            body
        }
    }
    pub(super) fn focus(&mut self, graph: &Graph, target: Target) {
        if let Some(card) = graph.cards.iter().find(|c| c.node.key == target.node) {
            self.manual_camera = true;
            self.ws.center(card, target, self.size);
        }
    }
    fn clear(&mut self) {
        self.rack_detail = None;
        self.rack_list = false;
        self.ws.selected = Selection::default();
        self.ws.port = None;
        self.inspector = false;
    }
    pub fn toolbar(&mut self, ui: &mut Ui, top: Rect, graph: &Graph) {
        let wide = top.width() >= if self.patch.enabled { 1450. } else { 1080. };
        let bar = top.shrink2(vec2(if wide { 275. } else { 122. }, 12.));
        let mut controls = ui.new_child(
            UiBuilder::new()
                .max_rect(bar)
                .layout(Layout::left_to_right(Align::Center)),
        );
        controls.spacing_mut().button_padding = vec2(10., 6.);
        let search = controls
            .selectable_label(self.search, "Search")
            .on_hover_text("Search nodes and ports   Ctrl+F");
        let open = self.press.is_none()
            && self.menu.is_none()
            && !self.patch.busy()
            && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F));
        if search.clicked() || open {
            self.search = open || !self.search;
            self.focus_search = self.search;
        }
        if controls
            .button("Fit all")
            .on_hover_text("Frame all nodes   F")
            .clicked()
        {
            self.manual_camera = false;
            self.fit_all(graph);
        }
        if controls
            .button("Reset")
            .on_hover_text("Restore initial layout and camera   Home")
            .clicked()
        {
            self.manual_camera = false;
            self.ws.reset(graph, self.size);
        }
        if wide {
            controls.separator();
            if controls
                .add_enabled(self.ws.can_undo(), Button::new("Undo"))
                .on_hover_text("Undo layout   Ctrl+Z")
                .clicked()
            {
                self.ws.undo();
            }
            if controls
                .add_enabled(self.ws.can_redo(), Button::new("Redo"))
                .on_hover_text("Redo layout   Ctrl+Shift+Z")
                .clicked()
            {
                self.ws.redo();
            }
            controls.separator();
        }
        if controls
            .button(format!("{:.0}%", self.ws.camera.scale * 100.))
            .on_hover_text("Actual size   1")
            .clicked()
        {
            self.manual_camera = true;
            self.ws.zoom_center(1., self.size)
        }
        if self.patch.enabled {
            self.patch.stereo_control(&mut controls);
        }
        self.racks_button(&mut controls);
        self.routes_button(&mut controls);
        if top.width() > if self.patch.enabled { 1740. } else { 1480. } {
            let n = graph.cards.len();
            let p: usize = graph
                .cards
                .iter()
                .map(|c| c.inputs.len() + c.outputs.len())
                .sum();
            if self.ws.camera.scale < crate::workspace::MIN_PIN_SCALE {
                controls.label(RichText::new("Double-click a node to inspect ports").color(MINT));
            }
            controls.add_space(16.);
            controls.label(
                RichText::new(format!(
                    "{n} nodes   /   {p} ports   /   {} links",
                    graph.wires.len()
                ))
                .color(DIM),
            );
        }
    }

    pub fn panel(&mut self, ui: &mut Ui, body: Rect, graph: &Graph) {
        if let Some((t, deadline)) = self.deferred_inspector {
            if self.ws.focus() != Some(t)
                || self.search
                || self.rack_list
                || self.last_click != Some(t.node)
            {
                self.deferred_inspector = None;
            } else if self.idle() && ui.input(|i| i.time >= deadline) {
                self.deferred_inspector = None;
                self.inspector = true;
                self.pending_center = Some(t);
            }
        }
        if self.inspector
            && let Some(state) = self.patch.rack_state()
        {
            self.rack_list = false;
            self.rack_detail = self
                .ws
                .focus()
                .and_then(|t| state.racks.as_ref()?.worker(t.node))
                .map(|w| w.id);
        }
        let edge = self.area(body).right();
        if edge >= body.right() {
            return;
        }
        let rect = body.with_min_x(edge);
        ui.painter().rect_filled(rect, 0, PANEL);
        let mut panel = ui.new_child(
            UiBuilder::new()
                .max_rect(rect.shrink(16.))
                .layout(Layout::top_down(Align::Min)),
        );
        panel.visuals_mut().override_text_color = Some(TEXT);
        panel.set_clip_rect(rect.shrink(8.));
        panel.spacing_mut().item_spacing = vec2(8., 9.);
        let ui = &mut panel;
        let mut close = false;
        ui.horizontal(|ui| {
            ui.heading(if self.search {
                "Search"
            } else if self.rack_list || self.rack_detail.is_some() {
                "Racks"
            } else {
                "Inspector"
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = ui.button("Close").clicked()
            });
        });
        if close {
            if self.search {
                self.search = false;
            } else {
                self.inspector = false;
                self.rack_detail = None;
                self.rack_list = false;
            }
            return;
        }
        ui.separator();
        let mut jump = None;
        if self.search {
            let response = ui.add(
                TextEdit::singleline(&mut self.query)
                    .hint_text("Name, description, port or ID")
                    .desired_width(f32::INFINITY),
            );
            if self.focus_search {
                response.request_focus();
                self.focus_search = false;
            }
            let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let matches = results(graph, &self.query, &self.patch);
            let q = self.query.to_lowercase();
            let offline: Vec<_> = self
                .patch
                .rack_state()
                .into_iter()
                .flat_map(|st| {
                    st.doc
                        .racks
                        .iter()
                        .flatten()
                        .zip(&st.racks.as_ref().unwrap().workers)
                })
                .filter(|(d, w)| {
                    w.binding.is_none()
                        && (d.name.to_lowercase().contains(&q)
                            || w.id.to_string().contains(&q)
                            || crate::session::racks::ports(&d.plan)
                                .any(|(_, p)| p.label.to_lowercase().contains(&q)))
                })
                .map(|(d, w)| (w.id, d.name.clone()))
                .collect();
            for (id, name) in &offline {
                if ui.button(format!("Rack   /   {name}   ·   Open")).clicked()
                    || enter && matches.is_empty() && *id == offline[0].0
                {
                    self.enter_rack(ui.ctx(), *id);
                    break;
                }
            }
            ui.label(
                RichText::new(if matches.is_empty() && offline.is_empty() {
                    "No matches".into()
                } else {
                    format!("{} matches", matches.len() + offline.len())
                })
                .color(DIM),
            );
            if enter {
                jump = matches.first().map(|m| m.0);
            }
            ScrollArea::vertical().id_salt("results").show(ui, |ui| {
                for (target, label) in matches {
                    if ui
                        .add_sized([ui.available_width(), 36.], Button::new(label).wrap())
                        .clicked()
                    {
                        jump = Some(target);
                    }
                }
            });
        } else if self.rack_list || self.rack_detail.is_some() {
            self.racks(ui, graph);
        } else if let Some(k) = self.wire() {
            let single =
                self.ws.selected.nodes().next().is_none() && self.ws.selected.links().count() == 1;
            self.patch.wire_details(ui, graph, k, single);
        } else if let Some(target) = self.ws.focus()
            && let Some(card) = graph.cards.iter().find(|c| c.node.key == target.node)
        {
            ScrollArea::vertical().id_salt(target.node).show(ui, |ui| {
                super::copyable(ui, friendly(graph, card));
                if ui.button("Centre node").clicked() {
                    jump = Some(target);
                }
                if let Some(primary) = crate::patch::destination::selected(graph, card.node.key)
                    && let Some(peer) = graph.cards.iter().find(|c| c.node.key == primary)
                {
                    ui.label(format!("Desktop target · {}", friendly(graph, peer)));
                    if self.patch.available()
                        && self.patch.managed.is_some()
                        && ui
                            .add_enabled(!self.patch.temporary, Button::new("Return to default"))
                            .on_disabled_hover_text(
                                "Enable Remember to clear the desktop preference",
                            )
                            .clicked()
                    {
                        self.patch
                            .review_destination(ui.ctx(), graph, card.node.key, None);
                    }
                }
                details(ui, &card.node);
                if let Facts::Node {
                    device: Some(id), ..
                } = card.node.record.facts
                    && let Some(device) = graph.devices.iter().find(|d| d.key.id == id)
                {
                    details(ui, device);
                }
                if let Some(port) = target
                    .port
                    .and_then(|k| card.inputs.iter().chain(&card.outputs).find(|p| p.key == k))
                {
                    ui.separator();
                    details(ui, port);
                }
                ui.separator();
                ui.label(RichText::new("CONNECTIONS").color(MINT));
                let mut count = 0;
                for wire in &graph.wires {
                    let (dir, end) = if target.matches(wire.from) {
                        ("To", wire.to)
                    } else if target.matches(wire.to) {
                        ("From", wire.from)
                    } else {
                        continue;
                    };
                    let peer = graph.cards.iter().find(|c| c.node.key == end.0).unwrap();
                    let Facts::Link { state, error, .. } = &wire.link.record.facts else {
                        unreachable!()
                    };
                    ui.label(format!(
                        "Link #{}    {}    #{} to #{}",
                        wire.link.key.id,
                        state.as_deref().unwrap_or("Unknown"),
                        wire.from.1.id,
                        wire.to.1.id
                    ));
                    ui.colored_label(DIM, self.patch.ownership(wire.link.key));
                    if let Some(err) = error {
                        ui.colored_label(Color32::LIGHT_RED, err);
                    }
                    let title = format!(
                        "{dir} {}  #{}\n{}  #{}",
                        self.patch
                            .rack_name(end.0)
                            .map(str::to_owned)
                            .unwrap_or_else(|| friendly(graph, peer)),
                        end.0.id,
                        self.patch
                            .rack_name(end.1)
                            .unwrap_or_else(|| port_name(peer, end.1)),
                        end.1.id
                    );
                    if ui
                        .add_sized([ui.available_width(), 38.], Button::new(title).wrap())
                        .clicked()
                    {
                        jump = Some(Target {
                            node: end.0,
                            port: Some(end.1),
                        });
                    }
                    if ui
                        .button(format!("Inspect link #{}", wire.link.key.id))
                        .clicked()
                    {
                        self.pick(Member::Link(wire.link.key), false);
                    }
                    count += 1;
                }
                if count == 0 {
                    ui.label("Unlinked");
                }
            });
        } else {
            ui.label("Selection unavailable");
        }
        if let Some(target) = jump {
            self.search = false;
            self.inspector = true;
            self.pending_center = Some(target);
            ui.ctx().request_repaint();
        }
    }

    pub fn input(&mut self, ui: &Ui, clip: Rect, graph: &Graph) {
        if let Some(target) = self.pending_center.take() {
            self.focus(graph, target);
        }
        if self.patch.busy() || self.menu.is_some() {
            if ui.input(|i| i.events.contains(&Event::WindowFocused(false))) {
                self.canvas_focus = false;
            }

            self.hover = None;
            self.patch.hovered = None;
            return;
        }
        self.events(ui, clip, graph);
        if std::mem::take(&mut self.ws.stale_history) {
            self.patch
                .warn(ui.ctx(), "Layout edit skipped · a node disappeared".into());
        }
        if self.marquee.is_some() {
            self.hover = None;
            self.patch.hovered = None;
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            return;
        }
        self.hover = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|p| clip.contains(*p))
            .and_then(|p| self.target_at(graph, p));
        if let Some((start, rev, origin)) = self.patch.drag
            && let Some(pos) = ui.input(|i| i.pointer.hover_pos())
            && origin.distance(pos) > 5.
            && let Some(t) = self.hover
            && let Some(port) = t.port
        {
            let end = (t.node, port);
            match self
                .patch
                .candidate(graph, crate::patch::Pair(start, end), rev)
            {
                Ok(plan) => self.patch.preview = plan,
                Err(reason) => {
                    self.patch.invalid = Some((end, reason));
                    self.hover = None;
                    ui.ctx().set_cursor_icon(CursorIcon::NotAllowed);
                }
            }
        }
        self.patch.hovered = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|p| {
                clip.contains(*p)
                    && self.hover.is_none()
                    && !self.ws.dragging()
                    && self.patch.drag.is_none()
            })
            .and_then(|p| self.wires_at(graph, p).first().copied());
        if self.patch.hovered.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if self.ws.dragging() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }
    }

    fn zoom(&mut self, ui: &Ui, clip: Rect, factor: f32) {
        if self.press.is_none()
            && let Some(p) = ui.input(|i| i.pointer.hover_pos())
            && clip.contains(p)
        {
            self.manual_camera = true;
            self.ws
                .camera
                .zoom((p - self.origin).into(), self.ws.camera.scale * factor);
        }
    }
}

fn port_name(card: &Card, key: Token) -> &str {
    card.inputs
        .iter()
        .chain(&card.outputs)
        .find_map(|p| match &p.record.facts {
            Facts::Port { name, .. } if p.key == key => name.as_deref(),
            _ => None,
        })
        .unwrap_or("Unnamed")
}

fn details(ui: &mut Ui, item: &Item) {
    let id = item.key.id;
    let serial = item
        .record
        .serial
        .map(|s| s.to_string())
        .unwrap_or_else(|| "unknown".into());
    let field = |ui: &mut Ui, key: &str, value: &Option<String>| {
        super::copyable(ui, key);
        super::copyable(ui, value.as_deref().unwrap_or("Unknown"));
    };
    match &item.record.facts {
        Facts::Node {
            name,
            description,
            class,
            ..
        }
        | Facts::Device {
            name,
            description,
            class,
            ..
        } => {
            let node = matches!(item.record.facts, Facts::Node { .. });
            super::copyable(
                ui,
                format!(
                    "{} #{id}    ·    Serial {serial}",
                    if node { "Node" } else { "Device" }
                ),
            );
            field(ui, "Raw name", name);
            field(ui, "Description", description);
            field(ui, "Media class", class);
            if let Facts::Node { state, .. } = &item.record.facts {
                field(ui, "State", state);
            }
        }
        Facts::Port {
            name,
            local_id,
            direction,
            format,
            channel,
            ..
        } => {
            super::copyable(ui, format!("{direction:?} #{id}    ·    Serial {serial}"));
            super::copyable(
                ui,
                format!(
                    "Local ID {}",
                    local_id.map_or("Unknown".into(), |id| id.to_string())
                ),
            );
            field(ui, "Port name", name);
            field(ui, "Channel", channel);
            field(ui, "Format", format);
        }
        _ => {}
    }
}

fn results(graph: &Graph, query: &str, patch: &super::patchbay::Patchbay) -> Vec<(Target, String)> {
    let needle = query.trim().to_lowercase();
    let mut hits = vec![];
    for card in &graph.cards {
        let Facts::Node {
            name,
            description,
            device,
            ..
        } = &card.node.record.facts
        else {
            unreachable!()
        };
        let title = patch
            .rack_name(card.node.key)
            .map(str::to_owned)
            .unwrap_or_else(|| friendly(graph, card));
        let id = card.node.key.id;
        let label = format!("{title}  #{id}");
        let mut keywords = format!(
            "{label} {} {}",
            name.as_deref().unwrap_or(""),
            description.as_deref().unwrap_or("")
        );
        if let Some(hw) = graph.devices.iter().find(|d| Some(d.key.id) == *device)
            && let Facts::Device {
                name, description, ..
            } = &hw.record.facts
        {
            keywords.push_str(&format!(
                " {} {}",
                name.as_deref().unwrap_or(""),
                description.as_deref().unwrap_or("")
            ));
        }
        if keywords.to_lowercase().contains(&needle) {
            hits.push((Target::node(card.node.key), label.clone()));
        }
        for port in card.inputs.iter().chain(&card.outputs) {
            let raw = port_name(card, port.key);
            let mut text = patch.rack_name(port.key).unwrap_or(raw).to_owned();
            if let Facts::Port {
                channel: Some(ch), ..
            } = &port.record.facts
                && !text.ends_with(ch)
            {
                text.push_str(&format!(" {ch}"));
            }
            text.push_str(&format!("  #{}", port.key.id));
            if !needle.is_empty()
                && (text.to_lowercase().contains(&needle) || raw.to_lowercase().contains(&needle))
            {
                hits.push((
                    Target {
                        node: card.node.key,
                        port: Some(port.key),
                    },
                    format!("{label}\n{text}"),
                ));
            }
        }
    }
    hits
}
