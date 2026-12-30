//! Presentation only. Indices are local to one exact descriptor. Edits use
//! Panel::parameter and therefore the same draft, validation and service path.
use super::*;
use crate::gui::pins::{self, Pin};
use std::collections::HashMap;

const INLINE: usize = 32;
fn reading(t: &Instance, i: usize) -> bool {
    let b = &t.plugin.ports[i];
    !b.audio
        && !b.input
        && t.plugin
            .metadata
            .as_ref()
            .is_none_or(|l| l.pins[i].kind != "sequence")
}

#[derive(Clone)]
struct Bank {
    session: String,
    revision: u64,
    signature: String,
    generation: u64,
    editable: usize,
    readings: usize,
    pins: Vec<Pin>,
    positions: HashMap<String, usize>,
    order: Vec<usize>,
    stale: bool,
}
impl Bank {
    fn load(store: &mut pins::Store, state: &State, t: &Instance, signature: String) -> Self {
        let (pins, mut stale) = store.get(&state.doc.uuid, t.id, &signature);
        let mut editable = 0;
        let mut keys = HashMap::new();
        for i in 0..t.plugin.ports.len() {
            let edit = t.plugin.editable(i);
            editable += usize::from(edit);
            if !pins.is_empty() && (edit || reading(t, i)) {
                keys.insert(t.plugin.key(i), i);
            }
        }
        let order: Vec<_> = pins
            .iter()
            .filter_map(|p| keys.get(&p.key).copied())
            .collect();
        stale |= order.len() != pins.len();
        Self {
            session: state.doc.uuid.clone(),
            revision: state.doc.revision,
            signature,
            generation: store.generation,
            editable,
            readings: (0..t.plugin.ports.len()).filter(|&i| reading(t, i)).count(),
            positions: pins
                .iter()
                .enumerate()
                .map(|(i, p)| (p.key.clone(), i))
                .collect(),
            pins,
            order,
            stale,
        }
    }
    fn custom(&self) -> bool {
        self.editable > INLINE || !self.order.is_empty()
    }
    fn alias(&self, key: &str) -> Option<&str> {
        let alias = &self.pins[*self.positions.get(key)?].alias;
        (!alias.is_empty()).then_some(alias.as_str())
    }
}

struct Row {
    key: String,
    label: String,
    search: String,
    reading: bool,
}
fn index(t: &Instance) -> Vec<Option<Row>> {
    let mut counts = HashMap::new();
    for b in &t.plugin.ports {
        *counts.entry(&b.name).or_insert(0) += 1;
    }
    t.plugin
        .ports
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let read = reading(t, i);
            if !read && !t.plugin.editable(i) {
                return None;
            }
            let key = t.plugin.key(i);
            let group = t
                .plugin
                .metadata
                .as_ref()
                .map_or("", |l| l.pins[i].group.as_str());
            let (short, _, unit) = card::units(t, i);
            let mut label = if counts[&b.name] > 1 {
                format!("[{}]  {}", key.rsplit(':').next().unwrap(), b.name)
            } else {
                b.name.clone()
            };
            for s in [group, unit] {
                if !s.is_empty() && !s.eq_ignore_ascii_case("normalised") {
                    label.push_str("  ·  ");
                    label.push_str(s);
                }
            }
            let search = format!("{label} {short} {key} {unit}").to_lowercase();
            Some(Row {
                key,
                label,
                search,
                reading: read,
            })
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Filter {
    #[default]
    All,
    Pinned,
    Readings,
}
struct Browser {
    id: KeyId,
    signature: String,
    session: String,
    rows: Vec<Option<Row>>,
    query: String,
    filter: Filter,
    matches: Vec<usize>,
    selected: Option<usize>,
    alias: String,
    generation: u64,
    reset_scroll: bool,
}

impl Browser {
    fn new(t: &Instance, b: &Bank) -> Self {
        let mut window = Self {
            id: t.id,
            signature: b.signature.clone(),
            session: b.session.clone(),
            rows: index(t),
            query: String::new(),
            filter: Filter::All,
            matches: vec![],
            selected: None,
            alias: String::new(),
            generation: b.generation,
            reset_scroll: true,
        };
        window.filter(b);
        window
    }
    fn filter(&mut self, b: &Bank) {
        let q = self.query.trim().to_lowercase();
        let keep = |i: &usize| {
            self.rows[*i].as_ref().is_some_and(|row| {
                (self.filter != Filter::Readings || row.reading)
                    && (row.search.contains(&q)
                        || b.alias(&row.key)
                            .is_some_and(|a| a.to_lowercase().contains(&q)))
            })
        };
        self.matches = if self.filter == Filter::Pinned {
            b.order.iter().copied().filter(keep).collect()
        } else {
            (0..self.rows.len()).filter(keep).collect()
        };
        self.generation = b.generation;
    }
    fn select(&mut self, i: usize, b: &Bank) {
        if self.selected != Some(i) {
            self.selected = Some(i);
            self.alias = b
                .alias(&self.rows[i].as_ref().unwrap().key)
                .unwrap_or_default()
                .into();
        }
    }
}

#[derive(Default)]
pub(super) struct Parameters {
    banks: HashMap<KeyId, Arc<Bank>>,
    window: Option<Browser>,
}
impl Parameters {
    fn bank(&mut self, p: &mut Patchbay, state: &State, t: &Instance) -> Arc<Bank> {
        let store = &mut p.managed.as_mut().unwrap().pins;
        if let Some(b) = self.banks.get_mut(&t.id)
            && b.session == state.doc.uuid
            && b.generation == store.generation
        {
            if b.revision == state.doc.revision {
                return b.clone();
            }
            if b.signature == pins::signature(t) {
                Arc::make_mut(b).revision = state.doc.revision;
                return b.clone();
            }
        }
        let b = Arc::new(Bank::load(store, state, t, pins::signature(t)));
        self.banks.insert(t.id, b.clone());
        b
    }
    pub(super) fn name<'a>(&'a self, t: &Instance, i: usize, original: &'a str) -> &'a str {
        self.banks
            .get(&t.id)
            .and_then(|b| b.alias(&t.plugin.key(i)))
            .unwrap_or(original)
    }
    pub(super) fn focus(&mut self, id: KeyId, i: usize) {
        if let Some(w) = &mut self.window
            && w.id == id
            && let Some(b) = self.banks.get(&id)
        {
            w.select(i, b);
        }
    }
    pub(super) fn readings(&mut self, ui: &mut Ui, t: &Instance) -> bool {
        let b = &self.banks[&t.id];
        if b.readings == 0 || b.editable + b.readings <= INLINE {
            return false;
        }
        if ui
            .button(format!("Browse {} readings…", b.readings))
            .clicked()
        {
            let mut w = Browser::new(t, b);
            w.filter = Filter::Readings;
            w.filter(b);
            self.window = Some(w);
            ui.ctx().request_repaint();
        }
        true
    }

    pub(super) fn counts(
        &mut self,
        p: &mut Patchbay,
        state: &State,
        t: &Instance,
    ) -> (usize, usize) {
        let b = self.bank(p, state, t);
        (b.editable, b.readings)
    }

    pub(super) fn order(
        &mut self,
        ui: &mut Ui,
        p: &mut Patchbay,
        state: &State,
        t: &Instance,
        inline: bool,
    ) -> Option<Vec<usize>> {
        let b = self.bank(p, state, t);
        if !inline || b.custom() {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Browse parameters…").clicked() {
                    ui.ctx().request_repaint();
                    self.window = Some(Browser::new(t, &b));
                }
                if b.custom() {
                    ui.small(format!(
                        "{} pinned · {} editable",
                        b.order.len(),
                        b.editable
                    ));
                }
            });
            if b.stale {
                ui.colored_label(GOLD, "Unmatched pins retained · review the plugin build.");
            }
            if let Some(e) = &p.managed.as_ref().unwrap().pins.error {
                ui.colored_label(GOLD, e);
            }
        }
        b.custom().then(|| b.order.clone())
    }
}

fn toggle(pins: &mut Vec<Pin>, key: &str) {
    if let Some(i) = pins.iter().position(|p| p.key == key) {
        pins.remove(i);
    } else {
        pins.push(Pin {
            key: key.into(),
            alias: String::new(),
        });
    }
}
fn reorder(pins: &mut Vec<Pin>, from: usize, to: usize) {
    let pin = pins.remove(from);
    pins.insert(to, pin);
}
struct Drag(KeyId, usize);

fn handle(ui: &mut Ui, id: KeyId, pos: usize) {
    let (rect, response) = ui.allocate_exact_size(vec2(18., 24.), Sense::drag());
    let color = if response.hovered() || response.dragged() {
        MINT
    } else {
        DIM
    };
    for x in [-2.5, 2.5] {
        for y in [-5., 0., 5.] {
            ui.painter()
                .circle_filled(rect.center() + vec2(x, y), 1.4, color);
        }
    }
    response
        .on_hover_text("Drag to reorder pinned controls")
        .on_hover_cursor(CursorIcon::Grab)
        .dnd_set_drag_payload(Drag(id, pos));
}

fn dropped(ui: &Ui, response: &Response, id: KeyId, b: &Bank, to: usize) -> Option<Vec<Pin>> {
    if response
        .dnd_hover_payload::<Drag>()
        .is_some_and(|d| d.0 == id)
    {
        ui.painter().hline(
            response.rect.x_range(),
            response.rect.top(),
            Stroke::new(2., MINT),
        );
    }
    let drag = response.dnd_release_payload::<Drag>()?;
    if drag.0 != id || drag.1 >= b.pins.len() || drag.1 == to {
        return None;
    }
    let mut next = b.pins.clone();
    reorder(&mut next, drag.1, to);
    Some(next)
}

impl Panel {
    pub(super) fn inspector_row(
        &mut self,
        ui: &mut Ui,
        p: &mut Patchbay,
        t: &Instance,
        i: usize,
        stopped: bool,
    ) {
        let b = self.parameters.banks[&t.id].clone();
        let key = t.plugin.key(i);
        let pos = b.positions.get(&key).filter(|_| b.order.len() > 1).copied();
        let response = ui
            .push_id((t.id, i), |ui| {
                ui.horizontal(|ui| {
                    if let Some(pos) = pos {
                        handle(ui, t.id, pos);
                    }
                    if !t.plugin.editable(i) {
                        self.feedback_row(ui, t, i, p.status.pending);
                        return;
                    }
                    let (original, scale, unit) = card::units(t, i);
                    let label = self.parameters.name(t, i, original).to_owned();
                    let (status, mismatch) = self.control_status(t, i, &key, stopped);
                    let shown = self.display_value(t, i);
                    let editing = self
                        .field
                        .as_ref()
                        .is_some_and(|(id, k)| *id == t.id && *k == key);
                    let row =
                        values::row(ui, &label, &shown, status, Some(editing)).on_hover_ui(|ui| {
                            ui.strong(original);
                            if self.draft.as_ref().is_some_and(|a| a.matches(t.id, &key)) {
                                ui.label(format!(
                                    "Saved   {} {unit}",
                                    card::display(t.controls[&key], scale)
                                ));
                            } else {
                                ui.label(format!("Current   {shown}"));
                            }
                            if let Some(v) = mismatch {
                                ui.label(format!("Confirmed   {} {unit}", card::display(v, scale)));
                            }
                            ui.small("Select to edit the exact value");
                        });
                    if p.clicked(row, &format!("control{i}")) {
                        self.field = (!editing).then(|| (t.id, key.clone()));
                        self.parameters.focus(t.id, i);
                    }
                })
                .response
            })
            .inner;
        if let Some(to) = pos
            && let Some(next) = dropped(ui, &response, t.id, &b, to)
        {
            p.managed
                .as_mut()
                .unwrap()
                .pins
                .set(&b.session, t.id, &b.signature, next);
            ui.ctx().request_repaint();
        }
    }
}

impl Panel {
    pub(in crate::gui) fn browsing_parameters(&self) -> bool {
        self.parameters.window.is_some()
    }
    #[allow(clippy::too_many_arguments)]
    pub(in crate::gui::mixer) fn parameter_window(
        &mut self,
        ctx: &Context,
        p: &mut Patchbay,
        state: &State,
        r: &Rack,
        rack_name: &str,
        current: bool,
        adjusting: bool,
    ) {
        let Some(mut w) = self.parameters.window.take() else {
            return;
        };
        if w.session != state.doc.uuid || self.mixer {
            return;
        }
        let Some(c) = state.doc.chains.iter().flatten().find(|c| c.rack == r.id) else {
            return;
        };
        let Some(t) = c.processors.iter().find(|t| t.id == w.id) else {
            return;
        };
        let b = self.parameters.bank(p, state, t);
        if b.signature != w.signature {
            return;
        }
        let mut open = true;
        let ready = current
            && p.enabled
            && !p.status.pending
            && p.managed.as_ref().is_some_and(|a| a.action.is_none())
            && state.data["studio"]["temporary"][r.id.to_string()].is_null();
        let mut changes = None;
        let title = c
            .network
            .as_ref()
            .and_then(|g| processor_name(g, t.id))
            .unwrap_or(&t.plugin.name);
        Window::new(format!("Parameters · {rack_name} / {title}"))
            .id(Id::unique("rack-parameters"))
            .open(&mut open)
            .collapsible(false)
            .default_size([680., 490.])
            .min_size([320., 300.])
            .resizable(true)
            .show(ctx, |ui| {
                ui.push_id((w.id, &b.signature), |ui| {
                    ui.set_min_size(ui.available_size());
                    let scroll =
                        w.header(ui, &b, p.managed.as_ref().unwrap().pins.error.as_deref());
                    changes = self.parameter_list(
                        ui,
                        &mut w,
                        &b,
                        t,
                        scroll,
                        p.status.pending,
                        stopped(state, r.id),
                    );
                    w.details(ui, &b, t, self, p, state, ready, &mut changes);
                });
            });
        if let Some(pins) = changes {
            if let Some(i) = w.selected
                && !pins
                    .iter()
                    .any(|x| x.key == w.rows[i].as_ref().unwrap().key)
            {
                w.alias.clear();
            }
            p.managed
                .as_mut()
                .unwrap()
                .pins
                .set(&w.session, w.id, &w.signature, pins);
            ctx.request_repaint();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) && !adjusting {
            open = false;
        }
        if open {
            self.parameters.window = Some(w);
        }
    }
}

fn processor_name(g: &shoal::network::Network, id: KeyId) -> Option<&str> {
    g.nodes.iter().find_map(|n| match &n.kind {
        shoal::network::Kind::Rack(sub) => processor_name(sub, id),
        _ if n.id == id => Some(n.name.as_str()),
        _ => None,
    })
}
impl Browser {
    fn header(&mut self, ui: &mut Ui, b: &Bank, error: Option<&str>) -> ScrollArea {
        let filter = self.filter;
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            changed = ui
                .add(
                    TextEdit::singleline(&mut self.query)
                        .hint_text("Search name, alias, ID or unit")
                        .desired_width(210.),
                )
                .changed();
            for (f, title) in [
                (Filter::All, "All"),
                (Filter::Pinned, "Pinned"),
                (Filter::Readings, "Readings"),
            ] {
                ui.selectable_value(&mut self.filter, f, title);
            }
        });
        let reset_scroll = self.reset_scroll || changed || filter != self.filter;
        if reset_scroll || self.generation != b.generation {
            self.filter(b);
        }
        if let Some(e) = error {
            ui.colored_label(GOLD, e);
        }
        ui.small(format!(
            "{} results  ·  {} pinned  ·  Focus a row and press P to toggle a pin",
            self.matches.len(),
            b.order.len()
        ));
        let mut scroll = ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height((ui.available_height() - 148.).max(70.));
        self.reset_scroll = false;
        if reset_scroll {
            scroll = scroll.vertical_scroll_offset(0.);
        }

        scroll
    }
    #[allow(clippy::too_many_arguments)]
    fn details(
        &mut self,
        ui: &mut Ui,
        b: &Bank,
        t: &Instance,
        panel: &mut Panel,
        p: &mut Patchbay,
        state: &State,
        ready: bool,
        changes: &mut Option<Vec<Pin>>,
    ) {
        ui.separator();
        if let Some(i) = self.selected {
            let row = self.rows[i].as_ref().unwrap();
            ui.add(Label::new(format!("{}  ·  {}", row.label, row.key)).truncate())
                .on_hover_ui(|ui| {
                    ui.label(&row.key);
                    let (_, _, unit) = card::units(t, i);
                    if let Some(raw) = t.controls.get(&row.key) {
                        ui.label(format!("Stored value   {raw} {unit}"));
                    } else {
                        ui.label(format!("Read only   {unit}"));
                    }
                });
            let pos = b.positions.get(&row.key).copied();
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button(if pos.is_some() { "Unpin" } else { "Pin" })
                    .clicked()
                {
                    toggle(changes.get_or_insert_with(|| b.pins.clone()), &row.key);
                }
                if let Some(pos) = pos
                    && changes.is_none()
                {
                    let alias = ui.add(
                        TextEdit::singleline(&mut self.alias)
                            .char_limit(64)
                            .hint_text("Optional alias")
                            .desired_width(140.),
                    );
                    if ui
                        .add_enabled(self.alias.trim() != b.pins[pos].alias, Button::new("Apply"))
                        .clicked()
                        || alias.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
                    {
                        changes.get_or_insert_with(|| b.pins.clone())[pos].alias =
                            self.alias.trim().into();
                    }
                    for (title, to) in [("Up", pos.wrapping_sub(1)), ("Down", pos + 1)] {
                        if ui
                            .add_enabled(to < b.pins.len(), Button::new(title))
                            .on_hover_text("On a focused row use Alt + Up or Down")
                            .clicked()
                        {
                            reorder(changes.get_or_insert_with(|| b.pins.clone()), pos, to);
                        }
                    }
                }
            });
            if row.reading {
                panel.feedback_row(ui, t, i, p.status.pending);
            } else {
                let shown = panel.display_value(t, i);
                ui.add_enabled_ui(ready || panel.draft.is_some(), |ui| {
                    panel.parameter(ui, p, state, t, i, None, &shown)
                });
                if !p.enabled {
                    ui.small("Enable editing to change sound.");
                }
            }
        } else {
            ui.small("Pin controls and read-only readings here. Drag rows in Pinned to reorder.");
        }
    }
}
impl Panel {
    #[allow(clippy::too_many_arguments)]
    fn parameter_list(
        &mut self,
        ui: &mut Ui,
        w: &mut Browser,
        b: &Bank,
        t: &Instance,
        scroll: ScrollArea,
        pending: bool,
        stopped: bool,
    ) -> Option<Vec<Pin>> {
        let mut changes = None;
        scroll.show_rows(ui, 28., w.matches.len(), |ui, range| {
            for n in range {
                let i = w.matches[n];
                let row = w.rows[i].as_ref().unwrap();
                let pos = b.positions.get(&row.key).copied();
                let label = if let Some(alias) = b.alias(&row.key) {
                    format!("{alias}  ·  {}", row.label)
                } else {
                    row.label.clone()
                };
                let value = if row.reading {
                    self.reading_value(t, i, pending).0
                } else {
                    self.display_value(t, i)
                };
                let mut select = false;
                let response = ui
                    .push_id(i, |ui| {
                        ui.horizontal(|ui| {
                            if w.filter == Filter::Pinned
                                && let Some(pos) = pos
                            {
                                handle(ui, w.id, pos);
                            }
                            if ui
                                .add_sized(
                                    [55., 24.],
                                    Button::new(if pos.is_some() { "Unpin" } else { "Pin" }),
                                )
                                .clicked()
                            {
                                toggle(changes.get_or_insert_with(|| b.pins.clone()), &row.key);
                                select = true;
                            }
                            let status = if row.reading {
                                Some("Read only")
                            } else {
                                self.control_status(t, i, &row.key, stopped).0
                            };
                            let item = values::row(
                                ui,
                                &label,
                                &value,
                                status,
                                Some(w.selected == Some(i)),
                            )
                            .on_hover_text(format!("{label} · {}", row.key));
                            if item.clicked() {
                                item.request_focus();
                                select = true;
                            }
                            if item.has_focus()
                                && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::P))
                            {
                                toggle(changes.get_or_insert_with(|| b.pins.clone()), &row.key);
                                select = true;
                            }
                            if item.has_focus()
                                && let Some(from) = pos
                            {
                                for (key, to) in [
                                    (Key::ArrowUp, from.wrapping_sub(1)),
                                    (Key::ArrowDown, from + 1),
                                ] {
                                    if to < b.pins.len()
                                        && ui.input_mut(|i| i.consume_key(Modifiers::ALT, key))
                                    {
                                        reorder(
                                            changes.get_or_insert_with(|| b.pins.clone()),
                                            from,
                                            to,
                                        );
                                        select = true;
                                    }
                                }
                            }
                        })
                        .response
                    })
                    .inner;
                if w.filter == Filter::Pinned
                    && let Some(to) = pos
                    && let Some(next) = dropped(ui, &response, w.id, b, to)
                {
                    changes = Some(next);
                }
                if select {
                    w.select(i, b);
                    self.field = t.plugin.editable(i).then(|| (t.id, t.plugin.key(i)));
                }
            }
        });

        changes
    }
}

#[cfg(test)]
mod tests;
