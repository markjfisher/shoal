//! A matrix gesture owns at most one temporary target and one in-flight request.
//! Preset and topology edits use the reviewed map. Single levels retain their DSP ramps.
mod presets;
use super::*;
use crate::{
    gui::racks::Worker,
    session::racks::{MapEdit, OutputMap},
};
use shoal::dsp::{Address, Key as Parameter, Metadata, Value};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Level {
    Send(KeyId, KeyId),
    Trim(KeyId, Option<KeyId>),
}
pub(super) use Level::Send as Cell;

impl Level {
    fn address(self, r: &Rack) -> Address {
        let (processor, key) = match self {
            Self::Send(source, out) => (out, Parameter::Send(source)),
            Self::Trim(out, _) => (out, Parameter::Trim),
        };
        Address {
            rack: r.id,
            processor,
            key,
        }
    }
    fn peer(self, r: &Rack) -> Option<Address> {
        let Self::Trim(_, Some(processor)) = self else {
            return None;
        };
        Some(Address {
            processor,
            ..self.address(r)
        })
    }
    fn peer_level(self, r: &Rack) -> Option<f32> {
        let peer = self.peer(r)?;
        r.outputs
            .iter()
            .find(|o| o.port.id == peer.processor)
            .map(|o| o.trim_db)
    }
    fn saved(self, r: &Rack) -> Option<(usize, f32)> {
        let id = self.address(r).processor;
        let (i, out) = r
            .outputs
            .iter()
            .enumerate()
            .find(|(_, o)| o.port.id == id)?;
        match self {
            Self::Trim(..) => Some((i, out.trim_db)),
            Self::Send(src, _) => out
                .sends
                .iter()
                .enumerate()
                .find(|(_, s)| s.source == src)
                .map(|(i, s)| (i, s.coefficient)),
        }
    }
    fn level(self, r: &Rack) -> Option<f32> {
        self.saved(r).map(|(_, n)| n)
    }
    fn scalar(self, r: &Rack, n: f32, ticket: Option<&str>, peer_trim_db: Option<f32>) -> String {
        serde_json::json!({"address":self.address(r),"values":[n],"continuation":ticket,"peer":self.peer(r),"peer_trim_db":peer_trim_db})
            .to_string()
    }
    fn change(self, r: &Rack, value: Option<f32>, index: Option<usize>) -> Change {
        Change {
            cell: self,
            value,
            index,
            previous: self.saved(r),
            previous_peer: self.peer_level(r),
            peer_trim_db: None,
        }
    }
}

#[derive(Clone, Copy)]
struct Change {
    cell: Level,
    value: Option<f32>,
    index: Option<usize>,
    previous: Option<(usize, f32)>,
    previous_peer: Option<f32>,
    peer_trim_db: Option<f32>,
}
impl Change {
    fn inverse(self, r: &Rack) -> Option<Self> {
        if self.cell.level(r) != self.value
            || self.cell.peer_level(r) != self.previous_peer.and(self.peer_trim_db.or(self.value))
        {
            return None;
        }
        let mut inverse = self.cell.change(
            r,
            self.previous.map(|(_, n)| n),
            self.previous.map(|(i, _)| i),
        );
        inverse.peer_trim_db = self.previous_peer;
        Some(inverse)
    }
    fn command(self, r: &Rack, ticket: Option<&str>) -> Option<(&'static str, String)> {
        let c = self.cell;
        let old = c.saved(r);
        if old != self.previous
            || c.peer_level(r) != self.previous_peer
            || (old.map(|(_, n)| n) == self.value
                && self
                    .previous_peer
                    .is_none_or(|v| Some(v) == self.peer_trim_db.or(self.value)))
        {
            return None;
        }
        if let Some(n) = self.value {
            Metadata::new(c.address(r))
                .validate(Value::Number(n))
                .ok()?;
            if old.is_some() {
                return Some(("rack-commit", c.scalar(r, n, ticket, self.peer_trim_db)));
            }
        }
        let Cell(source, out) = c else { return None };
        let mut row = OutputMap::from(r.outputs.iter().find(|o| o.port.id == out)?);
        if let Some(n) = self.value {
            let at = self.index.unwrap_or(row.sends.len());
            if at > row.sends.len() {
                return None;
            }
            row.sends.insert(
                at,
                Send {
                    source,
                    coefficient: n,
                },
            );
        } else {
            row.sends.remove(old?.0);
        }
        let diff = MapEdit {
            matrix: false,
            rack: r.id,
            outputs: vec![row],
        };
        Some(("rack-map", serde_json::to_string(&diff).ok()?))
    }
}

struct Entry {
    cell: Level,
    inline: bool,
    text: String,
    token: String,
}

struct Drag {
    cell: Level,
    value: f32,
    revision: u64,
    generation: Option<u64>,
    preview: Option<(String, f32)>,
    released: bool,
    cancelled: bool,
}

#[derive(Clone)]
enum Edit {
    Level(Change),
    Matrix(presets::Transaction),
}
impl Edit {
    fn inverse(&self, r: &Rack) -> Option<Self> {
        match self {
            Self::Level(c) => c.inverse(r).map(Self::Level),
            Self::Matrix(m) => m.inverse(r).map(Self::Matrix),
        }
    }
    fn command(&self, r: &Rack, ticket: Option<&str>) -> Option<(&'static str, String)> {
        match self {
            Self::Level(c) => c.command(r, ticket),
            Self::Matrix(m) => m.command(r),
        }
    }
    fn trim(&self) -> bool {
        matches!(
            self,
            Self::Level(Change {
                cell: Level::Trim(..),
                ..
            })
        )
    }
}

struct Save {
    change: Edit,
    revision: u64,
    undo: bool,
    started: std::time::Instant,
}

#[derive(Default)]
pub(super) struct Editor {
    entry: Option<Entry>,
    drag: Option<Drag>,
    flight: Option<u64>,
    saving: Option<Save>,
    undo: Option<(u64, Edit)>,
    dialog: Option<presets::Dialog>,
    request: Option<(Edit, bool)>,
    error: Option<String>,
    enabled: bool,
    revision: u64,
    generation: Option<u64>,
    token: String,
    db: bool,
    hide_help: bool,
    cancelled_until_release: bool,
    released_preview: Option<String>,
}
impl Editor {
    pub fn busy(&self) -> bool {
        self.drag.is_some()
            || self.flight.is_some()
            || self.saving.is_some()
            || self.request.is_some()
    }
    pub fn output_editable(&self) -> bool {
        self.enabled && !self.busy() && !self.typing()
    }
    pub fn trimming(&self) -> bool {
        self.drag
            .as_ref()
            .is_some_and(|d| matches!(d.cell, Level::Trim(..)))
            || self.saving.as_ref().is_some_and(|s| s.change.trim())
            || self.request.as_ref().is_some_and(|(c, _)| c.trim())
    }
    pub fn trim(
        &mut self,
        ui: &mut Ui,
        p: &mut Patchbay,
        r: &Rack,
        out: KeyId,
        peer: Option<KeyId>,
    ) {
        let target = Level::Trim(out, peer);
        let Some(mut db) = self.displayed(target, r) else {
            return;
        };
        ui.horizontal(|ui| {
            ui.label("Trim");
            self.field(ui, p, r, target, None);
            ui.label("dB");
        });
        ui.spacing_mut().slider_width = (ui.available_width() - 10.).max(80.);
        let dragging = self
            .drag
            .as_ref()
            .is_some_and(|d| d.cell == target && !d.cancelled);
        let slider = ui.add_enabled(
            self.enabled || dragging,
            Slider::new(&mut db, -90.0..=24.0)
                .show_value(false)
                .max_decimals(3)
                .clamping(SliderClamping::Edits),
        );
        p.clicked(slider.clone(), "slider");
        if slider.changed() {
            if ui.input(|i| i.pointer.primary_down()) || dragging {
                self.adjust(target, db);
            } else {
                self.submit(target, r, Some(db));
            }
        }
        if p.clicked(
            ui.add_enabled(self.enabled, Button::new("Reset to 0 dB")),
            "default",
        ) {
            self.submit(target, r, Some(0.));
        }
        if r.outputs
            .iter()
            .any(|o| (o.port.id == out || Some(o.port.id) == peer) && o.bypass)
        {
            ui.colored_label(GOLD, "Bypassed outputs skip trim.");
        }
    }
    pub fn routing_busy(&self, worker: &Worker) -> bool {
        // A cancelled preview can still appear in the last worker snapshot.
        // Keep the same row until it clears, without hiding other clients' previews.
        self.busy()
            || worker
                .transient
                .as_ref()
                .is_some_and(|t| self.released_preview.as_ref() == Some(&t.ticket))
    }
    pub fn locked_focus(&self) -> bool {
        self.flight.is_some()
            || self.saving.is_some()
            || self.drag.as_ref().is_some_and(|d| d.preview.is_some())
    }
    pub fn clear_entry(&mut self) {
        self.entry = None;
    }
    pub fn typing(&self) -> bool {
        self.entry.is_some()
    }
    pub fn refresh(
        &mut self,
        ctx: &Context,
        p: &mut Patchbay,
        state: &State,
        w: &Worker,
        r: &Rack,
        available: bool,
    ) {
        let revision = state.doc.revision;
        self.revision = revision;
        self.cancelled_until_release &= ctx.input(|i| i.pointer.primary_down());
        self.generation = w.generation;
        self.token = state.token();
        let allowed = available
            && p.enabled
            && state.data["fixture_routing"] == true
            && !w.restart_required
            && matches!(w.state.as_str(), "bound" | "stopped");
        if self.undo.as_ref().is_some_and(|(rev, _)| *rev != revision) {
            self.undo = None
        }
        if let Some(seq) = self.flight
            && !p.status.pending
        {
            self.flight = None;
            let Some(a) = p.managed.as_mut() else {
                self.saving = None;
                self.drag = None;
                self.error = Some("Disconnected · check saved levels".into());
                return;
            };
            if seq != p.status.id || p.status.failed || p.status.unknown {
                self.error = Some(
                    p.status
                        .lines
                        .first()
                        .cloned()
                        .unwrap_or("Edit not confirmed · check saved levels".into()),
                );
                self.saving = None;
                self.cancelled_until_release = self.drag.is_some();
                self.drag = None;
                a.hold = None;
            } else if self.saving.is_some() {
                a.hold = None;
            }
        }
        if self.flight.is_none()
            && let Some(save) = &self.saving
        {
            if revision != save.revision {
                self.undo = if !save.undo && revision == save.revision + 1 {
                    save.change.inverse(r).map(|change| (revision, change))
                } else {
                    None
                };
                self.saving = None;
            } else if save.started.elapsed() > Duration::from_secs(5) {
                self.error = Some("Waiting for updated session · check the saved mix".into());
                self.saving = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(50))
            }
        }
        self.enabled = allowed
            && !p.status.pending
            && !self.busy()
            && w.transient.is_none()
            && p.managed
                .as_ref()
                .is_some_and(|a| a.action.is_none() && a.hold.is_none());
        if self.typing() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.clear_entry();
            self.error = None;
        }
        if self
            .entry
            .as_ref()
            .is_some_and(|e| !self.enabled || e.token != self.token)
        {
            self.entry = None;
            self.error = Some("Session changed · enter the level again".into());
        }
        if let Some(d) = &mut self.drag {
            d.cancelled |= !allowed
                || d.revision != revision
                || d.generation != w.generation
                || ctx.input(|i| {
                    i.events.contains(&Event::WindowFocused(false)) || i.key_pressed(Key::Escape)
                });
            d.released |= ctx.input(|i| !i.pointer.primary_down());
            self.cancelled_until_release |= d.cancelled;
        }
    }
    pub fn finish(&mut self, ctx: &Context, p: &mut Patchbay, state: &State, w: &Worker, r: &Rack) {
        if self.flight.is_some() {
            return;
        }
        let Some(a) = p.managed.as_mut() else {
            self.drag = None;
            self.request = None;
            return;
        };
        let mut continuation = None;
        if let Some(d) = self.drag.take() {
            // A preview reply can precede its watch snapshot. Wait for the
            // matching ticket before extending it or committing on release.
            let held = a.hold.as_ref().map(|h| h.0.as_str());
            if d.cancelled {
                self.released_preview = d.preview.map(|v| v.0);
                a.hold = None;
                return;
            }
            if a.action.is_some() || held != d.preview.as_ref().map(|v| v.0.as_str()) {
                self.cancelled_until_release = true;
                self.error = Some("Preview ended · check the saved level".into());
                return;
            }
            if held == Some(self.token.as_str()) || p.status.pending {
                self.drag = Some(d);
                ctx.request_repaint_after(Duration::from_millis(32));
                return;
            }
            if w.transient.as_ref().map(|t| t.ticket.as_str()) != held {
                a.hold = None;
                self.cancelled_until_release = true;
                self.error = Some("Preview changed · check the saved level".into());
                return;
            }
            if !d.released {
                let mut d = d;
                if w.binding.is_some()
                    && d.preview.as_ref().map(|v| v.1).or_else(|| d.cell.level(r)) != Some(d.value)
                {
                    a.action = Some(("rack-adjust", d.cell.scalar(r, d.value, held, None), false));
                    d.preview = Some((self.token.clone(), d.value));
                    self.flight = Some(p.sequence + 1);
                }
                self.drag = Some(d);
                return;
            }
            self.released_preview = d.preview.map(|v| v.0);
            continuation = held;
            self.request = Some((Edit::Level(d.cell.change(r, Some(d.value), None)), false));
        }
        if let Some((change, undo)) = self.request.take() {
            self.entry = None;
            self.error = None;
            if a.action.is_some() || p.status.pending {
                self.error = Some("Another edit is pending · try again".into());
                a.hold = None;
                return;
            }
            if let Some((op, arg)) = change.command(r, continuation) {
                a.action = Some((op, arg, false));
                self.flight = Some(p.sequence + 1);
                self.saving = Some(Save {
                    change,
                    undo,
                    revision: state.doc.revision,
                    started: std::time::Instant::now(),
                });
            } else {
                a.hold = None
            }
        }
    }
    fn submit(&mut self, c: Level, r: &Rack, value: Option<f32>) {
        if self.enabled {
            self.request = Some((Edit::Level(c.change(r, value, None)), false));
        }
    }
    fn displayed(&self, c: Level, r: &Rack) -> Option<f32> {
        if let Some(d) = &self.drag
            && d.cell == c
        {
            return Some(d.value);
        }
        if let Some(s) = &self.saving
            && let Edit::Level(change) = &s.change
            && change.cell == c
        {
            return change.value;
        }
        c.level(r)
    }
    pub fn modal(&self) -> bool {
        self.dialog.is_some()
    }
    pub fn tools(&mut self, ui: &mut Ui, p: &mut Patchbay, r: &Rack) {
        if p.clicked(
            ui.add_enabled(
                self.output_editable() && !r.outputs.is_empty(),
                Button::new("Matrix presets…"),
            ),
            "matrix_presets",
        ) {
            self.dialog = Some(presets::Dialog::new(r, self.revision, self.generation));
        }
        if let Some(mut dialog) = self.dialog.take() {
            let (keep, change) =
                dialog.show(ui.ctx(), p, r, self.enabled, self.revision, self.generation);
            if keep {
                self.dialog = Some(dialog);
            }
            if let Some(m) = change {
                self.request = Some((Edit::Matrix(m), false));
            }
            self.enabled = false;
        }
        let can_undo = self.enabled && self.undo.is_some();
        let label = match &self.undo {
            Some((_, Edit::Matrix(_))) => "Undo matrix",
            Some((_, c)) if c.trim() => "Undo trim",
            _ => "Undo send",
        };
        let shortcut = can_undo
            && !self.typing()
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z));
        let undo = ui
            .add_enabled(can_undo, Button::new(label))
            .on_hover_text("Undo the last matrix, send or trim edit · Ctrl+Z");
        if (p.clicked(undo, "undo_send") || shortcut)
            && let Some((_, change)) = self.undo.clone()
        {
            self.request = Some((change, true));
        }
        display_switch(ui, p, &mut self.db);
        let (color, text) = if let Some(error) = &self.error {
            (GOLD, error.as_str())
        } else if self.saving.is_some() {
            (DIM, "Saving…")
        } else if !p.enabled {
            (DIM, "Enable Managed Edit to change levels")
        } else {
            return;
        };
        ui.add(Label::new(RichText::new(text).color(color)).truncate())
            .on_hover_text(text);
    }

    pub fn help(&mut self, ui: &mut Ui, p: &mut Patchbay) {
        let button = super::super::navigation::inspector_help(
            ui,
            "Mixer help",
            self.hide_help,
            &[
                ("Type -1 to +1", "Negative levels invert polarity"),
                ("Enter / Esc", "Save or cancel"),
                ("Double-click", "Add a unity send"),
                ("Drag sideways", "Hold Shift to fine-tune"),
                ("Delete", "Remove a send"),
                ("Ctrl+Z", "Undo the last matrix, send or trim edit"),
                ("Arrow keys", "Move between cells"),
                ("Home / End", "First or last cell"),
            ],
        );
        if p.clicked(button, "mix_help") {
            self.hide_help = !self.hide_help;
        }
    }
    pub fn keyboard(&mut self, ui: &Ui, r: &Rack, focus: Focus) {
        if !self.enabled || self.typing() || ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let Focus::Cell(src, out) = focus else { return };
        let c = Cell(src, out);
        if ui.input(|i| i.key_pressed(Key::Delete)) {
            self.submit(c, r, None)
        } else if ui.input(|i| {
            i.events.iter().any(|event| match event {
                Event::Text(t) | Event::Paste(t) => {
                    t.starts_with(|x: char| x.is_ascii_digit() || matches!(x, '.' | '+' | '-'))
                }
                _ => false,
            })
        }) {
            self.error = None;
            self.entry = Some(Entry {
                cell: c,
                inline: true,
                text: String::new(),
                token: self.token.clone(),
            });
            ui.memory_mut(|m| m.request_focus(Id::unique(("level", c, true))));
        }
    }
    fn field(&mut self, ui: &mut Ui, p: &mut Patchbay, r: &Rack, c: Level, rect: Option<Rect>) {
        let trim = matches!(c, Level::Trim(..));
        let inline = rect.is_some();
        let active = self
            .entry
            .as_ref()
            .is_some_and(|e| e.cell == c && e.inline == inline);
        let mut text = if active {
            self.entry.as_ref().unwrap().text.clone()
        } else {
            self.displayed(c, r)
                .map(|v| v.to_string())
                .unwrap_or_default()
        };
        let field = TextEdit::singleline(&mut text)
            .id(Id::unique(("level", c, inline)))
            .char_limit(24)
            .desired_width(105.)
            .hint_text(if trim { "dB" } else { "No send" });
        let response = if let Some(rect) = rect {
            ui.put(rect, field)
        } else {
            ui.add_enabled(self.enabled, field)
        };
        p.clicked(
            response.clone(),
            if trim {
                "value"
            } else if inline {
                "inline_send"
            } else {
                "send_value"
            },
        );
        if active || response.gained_focus() || response.changed() {
            let n = text.trim().parse::<f32>().ok().filter(|n| {
                Metadata::new(c.address(r))
                    .validate(Value::Number(*n))
                    .is_ok()
            });
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                self.entry = None;
                self.error = None;
                response.surrender_focus();
            } else if ui.input(|i| i.key_pressed(Key::Enter)) {
                if let Some(n) = n {
                    self.submit(c, r, Some(n));
                    response.surrender_focus();
                } else {
                    self.error = Some(
                        if trim {
                            "Enter -90 to +24 dB"
                        } else {
                            "Enter a number from -1 to +1"
                        }
                        .into(),
                    );
                    response.request_focus();
                    self.entry = Some(Entry {
                        cell: c,
                        inline,
                        text,
                        token: self.token.clone(),
                    });
                }
            } else if response.lost_focus() {
                self.entry = None;
                self.error = None;
            } else {
                self.entry = Some(Entry {
                    cell: c,
                    inline,
                    text,
                    token: self.token.clone(),
                });
            }
        }
    }
    fn adjust(&mut self, c: Level, n: f32) {
        if let Some(d) = &mut self.drag {
            if d.cell == c && !d.cancelled {
                d.value = n
            }
        } else if self.enabled && !self.cancelled_until_release {
            self.entry = None;
            self.error = None;
            self.drag = Some(Drag {
                cell: c,
                value: n,
                revision: self.revision,
                generation: self.generation,
                preview: None,
                released: false,
                cancelled: false,
            });
        }
    }
}

fn display_switch(ui: &mut Ui, p: &mut Patchbay, db: &mut bool) {
    let font = FontSelection::Default.resolve(ui.style());
    let label = |text: &str| ui.painter().layout_no_wrap(text.into(), font.clone(), TEXT);
    let linear = label("Linear");
    let decibels = label("dB");
    let width = linear.size().x + decibels.size().x + 56.;
    let (area, response) = ui.allocate_exact_size(vec2(width, 32.), Sense::click());
    let track = Rect::from_center_size(
        pos2(area.left() + linear.size().x + 28., area.center().y),
        vec2(38., 20.),
    );
    if p.clicked(response.clone(), "mix_display") {
        *db = match response.interact_pointer_pos() {
            Some(pos) if pos.x < track.left() => false,
            Some(pos) if pos.x > track.right() => true,
            _ => !*db,
        };
    }
    response.widget_info(|| {
        WidgetInfo::selected(Role::Switch, ui.is_enabled(), *db, "Display sends in dB")
    });
    let t = ui.ctx().animate_bool(response.id, *db);
    let painter = ui.painter();
    painter.rect_filled(
        track,
        10,
        if response.hovered() || response.has_focus() {
            Color32::from_rgb(39, 102, 107)
        } else {
            Color32::from_rgb(47, 68, 85)
        },
    );
    painter.circle_filled(track.center() + vec2(18. * (t - 0.5), 0.), 7., MINT);
    painter.galley_with_override_text_color(
        area.left_center() - vec2(0., linear.size().y / 2.),
        linear,
        if *db { DIM } else { MINT },
    );
    painter.galley_with_override_text_color(
        area.right_center() - vec2(decibels.size().x, decibels.size().y / 2.),
        decibels,
        if *db { MINT } else { DIM },
    );
    response.on_hover_text(
        "Display send levels in linear units or dB with polarity. Numeric entry stays linear.",
    );
}

fn level_label(n: f32, db: bool) -> String {
    if !db {
        return format!("{n:+}");
    }
    if n == 0. {
        return "Silent".into();
    }
    format!(
        "{:.1} dB · {}",
        20. * n.abs().log10(),
        if n < 0. { "Inverted" } else { "Normal" }
    )
}

impl Editor {
    pub fn cell(
        &mut self,
        ui: &mut Ui,
        p: &mut Patchbay,
        r: &Rack,
        focus: &mut Focus,
        cell: Level,
        (rect, name): (Rect, &str),
    ) {
        let Cell(src, out) = cell else { return };
        let key = Focus::Cell(src, out);
        let selected = *focus == key;
        let level = self.displayed(cell, r);
        let rect = rect.shrink2(vec2(5., 6.));
        if selected
            && self
                .entry
                .as_ref()
                .is_some_and(|e| e.inline && e.cell == cell)
        {
            self.field(ui, p, r, cell, Some(rect));
            return;
        }
        let on_axis = matches!(*focus,Focus::Cell(k,_)|Focus::Source(k) if k==src)
            || matches!(*focus,Focus::Cell(_,k)|Focus::Output(k) if k==out);
        let fill = match (level.is_some(), on_axis) {
            (true, true) => Color32::from_rgb(25, 85, 85),
            (true, false) => Color32::from_rgb(28, 60, 65),
            (false, true) => Color32::from_rgb(35, 49, 64),
            (false, false) => BG,
        };
        let label = level
            .map(|v| level_label(v, self.db))
            .unwrap_or_else(|| "—".into());
        let color = match level {
            Some(n) if n < 0. => GOLD,
            Some(_) => MINT,
            None => DIM,
        };
        let mut b = Button::new(RichText::new(label).size(16.).color(color))
            .fill(fill)
            .truncate();
        if selected {
            b = b.stroke(Stroke::new(2., MINT))
        }
        if level.is_some() && (self.enabled || self.drag.is_some()) {
            b = b.sense(Sense::click_and_drag())
        }
        let resp = ui.push_id((src, out), |ui| ui.put(rect, b)).inner;
        let resp = match level {
            None => resp.on_hover_text("No send · double-click to add unity"),
            Some(0.) => resp.on_hover_text("Connected · silent"),
            _ => resp,
        };
        if p.clicked(resp.clone(), name) || resp.drag_started() {
            *focus = key;
            self.error = None;
        }
        if selected && resp.double_clicked() && level.is_none() {
            self.submit(cell, r, Some(1.))
        }
        if let Some(n) = level
            && resp.dragged()
        {
            let scale = if ui.input(|i| i.modifiers.shift) {
                0.0005
            } else {
                0.005
            };
            let dx = resp.drag_delta().x;
            if dx != 0. {
                let next = (n + dx * scale).clamp(-1., 1.);
                self.adjust(cell, (next * 100_000.).round() / 100_000.);
            }
        }
    }
    pub fn inspector(&mut self, ui: &mut Ui, p: &mut Patchbay, r: &Rack, c: Level) {
        let level = self.displayed(c, r);
        let mut n = level.unwrap_or_default();
        ui.scope(|ui| {
            // Reserve the text field's padded height before placing the first label.
            let font = FontSelection::Default.resolve(ui.style());
            ui.spacing_mut().interact_size.y =
                ui.fonts_mut(|fonts| fonts.row_height(&font)) + 2. * ui.spacing().button_padding.y;
            let readout = |ui: &mut Ui| {
                if let Some(n) = level {
                    ui.colored_label(if n < 0. { GOLD } else { DIM }, level_label(n, true));
                }
            };
            // Reserve room for either polarity so the slider stays put through zero.
            let stacked = ui.available_width() < 350.;
            ui.spacing_mut().item_spacing.y = 4.;
            ui.horizontal_wrapped(|ui| {
                ui.label("Send level");
                self.field(ui, p, r, c, None);
                if !stacked {
                    readout(ui);
                }
            });
            if stacked {
                readout(ui);
            }
        });
        ui.spacing_mut().slider_width = (ui.available_width() - 10.).max(80.);
        let slider = ui.add_enabled(
            level.is_some() && (self.enabled || self.drag.is_some()),
            Slider::new(&mut n, -1. ..=1.)
                .show_value(false)
                .max_decimals(4),
        );
        p.clicked(slider.clone(), "send_slider");
        if slider.changed() {
            if ui.input(|i| i.pointer.primary_down()) {
                self.adjust(c, n);
            } else if let Some(d) = &mut self.drag {
                d.value = n
            } else {
                self.submit(c, r, Some(n))
            }
        }
        ui.horizontal_wrapped(|ui| {
            if p.clicked(
                ui.add_enabled(
                    self.enabled && level != Some(1.),
                    Button::new(if level.is_some() {
                        "Reset to unity"
                    } else {
                        "Add unity send"
                    }),
                ),
                "send_unity",
            ) {
                self.submit(c, r, Some(1.))
            }
            if p.clicked(
                ui.add_enabled(self.enabled && level.is_some(), Button::new("Remove send")),
                "send_remove",
            ) {
                self.submit(c, r, None)
            }
        });
    }
}
