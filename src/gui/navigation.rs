//! Translate gestures into local view changes or validated patch proposals.
use super::canvas::{DIM, MINT, PANEL, TEXT};
use crate::{
    graph::{Card, Graph, Item},
    model::{Facts, Token},
    workspace::{Target, Workspace, friendly},
};
use eframe::egui::*;

#[derive(Default)]
pub struct Navigation {
    pub patch: super::patchbay::Patchbay,
    pub ws: Workspace,
    #[cfg(feature = "gui-qa")]
    pub highlighted: Vec<u32>,
    pub hover: Option<Target>,
    pub origin: Pos2,
    pub size: [f32; 2],
    pub query: String,
    pub search: bool,
    inspector: bool,
    viewport: Vec2,
    manual_camera: bool,
    revision: Option<u64>,
    focus_search: bool,
    pending_center: Option<Target>,
    button: Option<PointerButton>,
    pressed_target: Option<Target>,
    pressed_revision: u64,
}

impl Navigation {
    pub fn resize(&mut self, graph: &Graph, size: Vec2) {
        if self.viewport != size {
            if !self.manual_camera {
                self.ws.fit(graph, self.size);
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
            self.ws.cancel();
            self.hover = None;
            self.button = None;
        }
        if self.revision != Some(revision) {
            self.ws.sync(graph, self.size);
            self.revision = Some(revision);
        }
    }

    pub fn area(&self, body: Rect) -> Rect {
        if self.search || self.inspector || self.patch.wire.is_some() {
            body.with_max_x(body.right() - (body.width() * 0.4).min(346.))
        } else {
            body
        }
    }
    fn focus(&mut self, graph: &Graph, target: Target) {
        if let Some(card) = graph.cards.iter().find(|c| c.node.key == target.node) {
            self.manual_camera = true;
            self.ws.center(card, target, self.size);
        }
    }
    fn clear(&mut self) {
        self.patch.wire = None;
        self.ws.selected.clear();
        self.ws.focus = None;
        self.inspector = false;
    }
    pub fn toolbar(&mut self, ui: &mut Ui, top: Rect, graph: &Graph) {
        let wide = top.width() >= 1080.;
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
        let open = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F));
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
            self.ws.fit(graph, self.size);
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
        if top.width() > 1480. {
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
            ui.heading(if self.search { "Search" } else { "Inspector" });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = ui.button("Close").clicked()
            });
        });
        if close {
            if self.search {
                self.search = false;
            } else {
                self.inspector = false;
                self.patch.wire = None;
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
            let matches = results(graph, &self.query);
            ui.label(
                RichText::new(if matches.is_empty() {
                    "No matches".into()
                } else {
                    format!("{} matches", matches.len())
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
        } else if let Some(k) = self.patch.wire {
            self.patch.wire_details(ui, graph, k);
        } else if let Some(target) = self.ws.focus
            && let Some(card) = graph.cards.iter().find(|c| c.node.key == target.node)
        {
            ScrollArea::vertical().id_salt(target.node).show(ui, |ui| {
                if self.ws.selected.len() > 1 {
                    ui.label(format!("{} nodes selected", self.ws.selected.len()));
                }
                ui.label(RichText::new(friendly(graph, card)).size(19.).color(TEXT));
                if ui.button("Centre node").clicked() {
                    jump = Some(target);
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
                    if let Some(err) = error {
                        ui.colored_label(Color32::LIGHT_RED, err);
                    }
                    let title = format!(
                        "{dir} {}  #{}\n{}  #{}",
                        friendly(graph, peer),
                        end.0.id,
                        port_name(peer, end.1),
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
                    if self.patch.status.owned.contains(&wire.link.key)
                        && ui
                            .button(format!("Inspect temporary link #{}", wire.link.key.id))
                            .clicked()
                    {
                        self.patch.wire = Some(wire.link.key);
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
            self.patch.wire = None;
            self.pending_center = Some(target);
            ui.ctx().request_repaint();
        }
    }

    pub fn input(&mut self, ui: &Ui, clip: Rect, graph: &Graph) {
        if let Some(target) = self.pending_center.take() {
            self.focus(graph, target);
        }
        if self.patch.busy() {
            self.hover = None;
            self.patch.hovered = None;
            return;
        }
        let events = ui.input(|i| i.events.clone());
        for event in events {
            match event {
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                } => {
                    if self.patch.drag.take().is_some() {
                        self.button = None
                    } else if self.ws.dragging() {
                        self.ws.cancel();
                        self.button = None;
                    } else if self.search {
                        self.search = false;
                    } else {
                        self.clear();
                    }
                }
                Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    repeat: false,
                    ..
                } if !self.search => match key {
                    Key::Z if modifiers.command && modifiers.shift => self.ws.redo(),
                    Key::Z if modifiers.command => self.ws.undo(),
                    Key::Y if modifiers.command => self.ws.redo(),
                    Key::F if !modifiers.command => {
                        self.manual_camera = false;
                        self.ws.fit(graph, self.size)
                    }
                    Key::Home => {
                        self.manual_camera = false;
                        self.ws.reset(graph, self.size)
                    }
                    Key::Num1 => {
                        self.manual_camera = true;
                        self.ws.zoom_center(1., self.size)
                    }
                    Key::Enter if let Some(t) = self.ws.focus => self.focus(graph, t),
                    _ => {}
                },
                Event::PointerButton {
                    pos,
                    button,
                    pressed: true,
                    modifiers,
                } if clip.contains(pos) && self.button.is_none() => {
                    let at = (pos - self.origin).into();
                    let hit = self.ws.hit(graph, at);
                    if button == PointerButton::Middle
                        || (button == PointerButton::Primary
                            && (hit.is_none() || ui.input(|i| i.key_down(Key::Space))))
                    {
                        self.manual_camera = true;
                        self.ws.pan_start(at);
                    } else if button == PointerButton::Primary
                        && let Some(t) = hit
                    {
                        self.patch.wire = None;
                        if self.patch.enabled
                            && let Some(k) = t.port
                        {
                            self.patch.notice = None;
                            self.patch.drag = Some(((t.node, k), self.patch.revision, pos));
                        }
                        let multi = modifiers.shift || modifiers.command;
                        if !multi && t.port.is_none() && self.ws.selected.contains(&t.node) {
                            self.ws.focus = Some(t);
                        } else {
                            self.ws.select(t, multi);
                        }
                        if t.port.is_none() && self.ws.selected.contains(&t.node) {
                            self.ws.move_start(at);
                        }
                    } else {
                        continue;
                    }
                    self.pressed_revision = self.patch.revision;
                    self.pressed_target = hit;
                    self.button = Some(button);
                }
                Event::PointerMoved(pos) => self.ws.motion((pos - self.origin).into()),
                Event::PointerButton {
                    pos,
                    button,
                    pressed: false,
                    modifiers,
                } if self.button == Some(button) => {
                    self.button = None;
                    let at = (pos - self.origin).into();
                    self.ws.motion(at);
                    self.ws.release();
                    if let Some((start, rev, origin)) = self.patch.drag.take()
                        && origin.distance(pos) > 5.
                    {
                        if clip.contains(pos)
                            && let Some(t) = self.ws.hit(graph, at)
                            && let Some(port) = t.port
                        {
                            match self.patch.candidate(
                                graph,
                                crate::patch::Pair(start, (t.node, port)),
                                rev,
                            ) {
                                Ok(Some(plan)) => self.patch.queue(plan),
                                Ok(None) => {}
                                Err(reason) => self.patch.warn(ui.ctx(), reason),
                            }
                        }
                        continue;
                    }
                    if button == PointerButton::Primary
                        && ui.input(|i| i.pointer.primary_clicked())
                        && clip.contains(pos)
                        && self.pressed_target == self.ws.hit(graph, at)
                    {
                        if let Some(t) = self.ws.hit(graph, at) {
                            if !modifiers.shift && !modifiers.command {
                                self.ws.select(t, false);
                                let opening = !self.inspector && !self.search;
                                self.inspector = true;
                                self.search = false;
                                if (opening && pos.x > self.area(clip).right())
                                    || ui.input(|i| i.pointer.button_double_clicked(button))
                                {
                                    self.pending_center = Some(t);
                                }
                            }
                        } else {
                            self.clear();
                            if self.pressed_revision != self.patch.revision {
                                continue;
                            }
                            let hits = self.wires_at(graph, pos);
                            if hits.len() == 1 {
                                self.patch.wire = Some(hits[0]);
                            } else {
                                self.patch.hits = hits;
                            }
                        }
                        ui.ctx().request_repaint();
                    }
                }
                Event::WindowFocused(false) => {
                    self.patch.drag = None;
                    self.ws.cancel();
                    self.button = None;
                }
                Event::MouseWheel { unit, delta, .. } => {
                    let units = match unit {
                        MouseWheelUnit::Point => delta.y / 220.,
                        MouseWheelUnit::Line => delta.y * 0.15,
                        MouseWheelUnit::Page => delta.y,
                    };
                    self.zoom(ui, clip, units.exp());
                }
                Event::Zoom(factor) => self.zoom(ui, clip, factor),
                _ => {}
            }
        }
        self.hover = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|p| clip.contains(*p))
            .and_then(|p| self.ws.hit(graph, (p - self.origin).into()));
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
        if !self.ws.dragging()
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
        ui.label(RichText::new(key).small().color(DIM));
        ui.label(value.as_deref().unwrap_or("Unknown"));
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
        } => {
            let node = matches!(item.record.facts, Facts::Node { .. });
            ui.label(format!(
                "{} #{id}    ·    Serial {serial}",
                if node { "Node" } else { "Device" }
            ));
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
            ui.label(format!("{direction:?} #{id}    ·    Serial {serial}"));
            ui.label(format!(
                "Local ID {}",
                local_id.map_or("Unknown".into(), |id| id.to_string())
            ));
            field(ui, "Port name", name);
            field(ui, "Channel", channel);
            field(ui, "Format", format);
        }
        _ => {}
    }
}

pub fn results(graph: &Graph, query: &str) -> Vec<(Target, String)> {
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
        let title = friendly(graph, card);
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
            let mut text = port_name(card, port.key).to_owned();
            if let Facts::Port {
                channel: Some(ch), ..
            } = &port.record.facts
                && !text.ends_with(ch)
            {
                text.push_str(&format!(" {ch}"));
            }
            text.push_str(&format!("  #{}", port.key.id));
            if !needle.is_empty() && text.to_lowercase().contains(&needle) {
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
