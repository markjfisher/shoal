//! Local view state and checked edits. No PipeWire endpoint or command here.
use super::*;
use shoal::{
    network::{Kind, Network, Node, Pin, Template},
    plugins::{Chain, Result},
};
use std::collections::{BTreeMap, HashMap, HashSet};
mod canvas;
mod edit;
mod inspector;
mod sends;
use edit::{Action, serial_next, snapshot, spliceable};
use sends::matrix;
pub(in crate::gui) mod library;
mod ports;
use ports::ChildPorts;
type Positions = BTreeMap<KeyId, [f32; 2]>;
fn fresh() -> Result<KeyId> {
    serde_json::from_value(json!(crate::session::uuid()?)).map_err(|e| e.to_string())
}
#[derive(Default)]
struct View {
    manual: bool,
    positioned: bool,
    inline: Option<KeyId>,
    camera: crate::workspace::Camera,
    positions: Positions,
    chosen: HashSet<KeyId>,
    wire: Option<usize>,
    open: HashSet<KeyId>,
    undo: Vec<Positions>,
    redo: Vec<Positions>,
}
#[derive(Default)]
pub(in crate::gui::mixer) struct Editor {
    pub graph: bool,
    pub initialized: bool,
    pub matrix: bool,
    path: Vec<KeyId>,
    views: HashMap<KeyId, View>,
    name: String,
    query: String,
    source: Option<Pin>,
    sink: Option<Pin>,
    error: String,
    notice: String,
    delete: bool,
    merge: bool,
    stereo: bool,
    gesture: Option<canvas::Gesture>,
    pending_control: Option<(Chain, KeyId, String, f32)>,
    history: Vec<(Chain, Chain)>,
    future: Vec<(Chain, Chain)>,
    boundary: Option<ChildPorts>,
    menu_target: Option<KeyId>,
    manage: Option<KeyId>,
    insert: Option<usize>,
    insert_base: Option<Chain>,
    revision: Option<u64>,
    group: bool,
    rename: String,
}
fn click(ui: &mut Ui, p: &mut Patchbay, enabled: bool, name: &str, key: &str) -> bool {
    p.clicked(ui.add_enabled(enabled, Button::new(name)), key)
}
fn instance(c: &Chain, id: KeyId) -> Option<&Instance> {
    c.processors.iter().find(|p| p.id == id)
}
impl Editor {
    pub fn busy(&self) -> bool {
        self.gesture.is_some()
            || self.delete
            || self.group
            || self.boundary.is_some()
            || !self.path.is_empty()
    }
    pub(in crate::gui::mixer) fn leave_canvas(&mut self) {
        self.gesture = None;
        self.boundary = None;
        self.delete = false;
        self.group = false;
        self.rename.clear();
    }
    fn scope(&self, c: &Chain) -> KeyId {
        self.path.last().copied().unwrap_or(c.rack)
    }
    // Scalar edits and graph edits share a chronological history, but undo
    // must use the parameter path to retain the processing instance.
    pub(super) fn track_parameter(&mut self, p: &Patchbay, c: &Chain) {
        if let Some((before, id, key, value)) = &self.pending_control {
            if c != before {
                if Self::scalar_change(before, c) == Some((*id, key.as_str(), *value)) {
                    if self.history.len() >= 16 {
                        self.history.remove(0);
                    }
                    self.history.push((before.clone(), c.clone()));
                    self.future.clear();
                }
                self.pending_control = None;
            } else if p.status.failed || p.status.unknown {
                self.pending_control = None;
            }
        }
        if let Some(("rack-plugin", arg, _)) = p.managed.as_ref().and_then(|a| a.action.as_ref())
            && let Ok(Edit::Set {
                rack,
                id,
                key,
                value,
                temporary: false,
            }) = serde_json::from_str(arg)
            && rack == c.rack
        {
            self.pending_control = Some((c.clone(), id, key, value));
        }
    }

    fn scalar_change<'a>(from: &Chain, to: &'a Chain) -> Option<(KeyId, &'a str, f32)> {
        let (index, (old, new)) = from
            .processors
            .iter()
            .zip(&to.processors)
            .enumerate()
            .find(|(_, (a, b))| a.controls != b.controls)?;
        let (key, &value) = new
            .controls
            .iter()
            .find(|(k, v)| old.controls.get(*k) != Some(*v))?;
        let mut expected = from.clone();
        let changed = &mut expected.processors[index];
        changed.set(key, value).ok()?;
        // LV2 captures a new state alongside the edited control.
        if !changed.plugin.modern() {
            changed.state.clone_from(&new.state);
        }
        (expected == *to).then_some((new.id, key, value))
    }

    fn restore(p: &mut Patchbay, from: &Chain, to: &Chain) {
        if let Some((id, key, value)) = Self::scalar_change(from, to) {
            send(
                p,
                Edit::Set {
                    rack: from.rack,
                    id,
                    key: key.into(),
                    value,
                    temporary: false,
                },
            );
            return;
        }
        send(
            p,
            Edit::Modular {
                chain: Box::new(to.clone()),
                unity: false,
            },
        );
    }

    pub(super) fn history_buttons(&mut self, ui: &mut Ui, p: &mut Patchbay, c: &Chain, edit: bool) {
        if click(
            ui,
            p,
            edit && self.history.last().is_some_and(|(_, b)| b == c),
            "Undo edit",
            "graph_undo",
        ) {
            let pair = self.history.pop().unwrap();
            Self::restore(p, c, &pair.0);
            self.future.push(pair)
        }
        if click(
            ui,
            p,
            edit && self.future.last().is_some_and(|(a, _)| a == c),
            "Redo edit",
            "graph_redo",
        ) {
            let pair = self.future.pop().unwrap();
            Self::restore(p, c, &pair.1);
            self.history.push(pair)
        }
    }
    fn publish(&mut self, p: &mut Patchbay, old: &Chain, new: Chain, r: &Rack, unity: bool) {
        if old == &new && !unity {
            return;
        }
        let g = new.network.as_ref().unwrap();
        if let Err(e) = g.compile(r, &new.processors) {
            self.error = e;
            return;
        }
        if !unity {
            if self.history.len() >= 16 {
                self.history.remove(0);
            }
            self.history.push((old.clone(), new.clone()));
        } else {
            self.history.clear()
        }
        self.future.clear();
        self.error.clear();
        send(
            p,
            Edit::Modular {
                chain: Box::new(new),
                unity,
            },
        );
    }
    pub(super) fn plugin(
        &mut self,
        ui: &mut Ui,
        p: &mut Patchbay,
        c: &Chain,
        t: &Instance,
        ready: bool,
        r: &Rack,
    ) -> bool {
        let id = self.scope(c);
        if self.insert_base.as_ref() != Some(c) {
            ui.label("Graph changed. Return to Graph and select the insertion point again.");
            return false;
        }
        let Some(g) = c.network.as_ref().unwrap().scope(id) else {
            ui.label("Scope changed. Reopen Graph.");
            return false;
        };
        let ni = t.plugin.audio(true).count();
        let no = t.plugin.audio(false).count();
        let connect = t.plugin.midi()
            && id == r.id
            && r.midi.is_some()
            && g.outputs.len() == 2
            && g.nodes.is_empty()
            && g.timing.is_empty()
            && g.cables.is_empty()
            && no >= 1;
        if t.plugin.midi() {
            if r.midi.is_none() {
                ui.colored_label(GOLD, "Enable MIDI input in Manage ports or create an Instrument rack to play from a keyboard.");
            } else {
                ui.colored_label(MINT, "Receives the rack’s MIDI input automatically.");
            }
        }
        ui.label(format!("{ni} audio inputs   /   {no} audio outputs"));
        for b in t.plugin.audio(true) {
            ui.label(format!("In   {}", b.name));
        }
        for b in t.plugin.audio(false) {
            ui.label(format!("Out   {}", b.name));
        }
        if self.insert.is_some() && ui.small_button("Place off the cable instead").clicked() {
            self.insert = None
        }
        if let Some(i) = self.insert {
            if let Some(e) = g.cables.get(i) {
                ui.colored_label(
                    MINT,
                    format!(
                        "Insert on {}  to  {}",
                        title(g, e.from, true),
                        title(g, e.to, false)
                    ),
                );
            }
            if ni != 1 || no != 1 {
                ui.label("Multiple pins · place unconnected and patch the intended channels.");

                return false;
            }
        } else {
            ui.label(if connect && no == 1 {
                "Feed both mixer returns from the mono output."
            } else if connect {
                "Connect the first stereo output pair to the mixer returns."
            } else {
                "Patch audio pins in Graph."
            });
        }
        if !self.error.is_empty() {
            ui.colored_label(GOLD, &self.error);
        }
        if click(ui, p, ready, "Insert processor", "plugin_insert") {
            let mut t = t.clone();
            t.inputs.clear();
            t.outputs.clear();
            let node = Node {
                id: t.id,
                name: t.plugin.name.clone(),
                kind: Kind::Plugin,
            };
            let mut next = c.clone();
            let g = next.network.as_mut().unwrap().scope_mut(id).unwrap();
            if let Err(e) = g.insert(node, self.insert) {
                self.error = e;
                return false;
            }
            if connect {
                for i in 0..2 {
                    g.cables.push(shoal::network::Cable::unity(
                        Pin(t.id, i.min(no - 1)),
                        Pin(id, i),
                    ));
                }
            }
            self.views.entry(id).or_default().select(t.id);
            next.processors.push(t);
            self.publish(p, c, next, r, false);
            return self.error.is_empty();
        }
        false
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn show(
        &mut self,
        panel: &mut Panel,
        ui: &mut Ui,
        side: &mut Ui,
        p: &mut Patchbay,
        state: &State,
        r: &Rack,
        chain: Option<&Chain>,
        ready: bool,
        free: bool,
    ) {
        let edit = ready && free;
        #[cfg(feature = "lv2")]
        let edit = edit && !p.native.graph_busy(r.id);
        if self.boundary.is_some() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.boundary = None;
        } else if ui.input(|i| i.key_pressed(Key::Escape)) && !ui.ctx().egui_wants_keyboard_input()
        {
            if self.gesture.is_none() && !self.delete && !self.group && self.boundary.is_none() {
                self.path.pop();
            }
            self.delete = false;
            self.group = false;
            self.boundary = None;
            self.rename.clear()
        }
        let Some(c) = chain.filter(|c| c.network.is_some()) else {
            ui.heading("Open as a modular graph");
            let mut next = chain.cloned().unwrap_or(Chain {
                rack: r.id,
                processors: vec![],
                network: None,
            });
            let graph = match Network::migrate(r, &mut next.processors) {
                Ok(g) => g,
                Err(e) => {
                    ui.label(e);
                    return;
                }
            };
            ui.label(format!(
                "{} processors   ·   {} cables   ·   {} mixer returns",
                graph.nodes.len(),
                graph.cables.len(),
                graph.outputs.len()
            ));
            ui.label("Preserve port identities, gain order, dry paths, mixer and plugin settings. Offline processing history restarts.");
            if state.doc.schema < 5 {
                ui.colored_label(GOLD,format!("Schema {} to 5   ·   previous revision backed up   ·   older builds cannot open the upgraded copy",state.doc.schema));
            }
            side.heading("Signal paths");
            for e in &graph.cables {
                side.label(format!(
                    "{}  to  {}",
                    title(&graph, e.from, true),
                    title(&graph, e.to, false)
                ));
            }
            if click(ui, p, edit, "Enable graph editing", "modular") {
                next.network = Some(graph);
                send(
                    p,
                    Edit::Modular {
                        chain: Box::new(next),
                        unity: false,
                    },
                );
            }
            return;
        };
        let root = c.network.as_ref().unwrap();
        let mut parent = root;
        self.path.retain(|id| {
            if let Some(Node {
                kind: Kind::Rack(child),
                ..
            }) = parent.node(*id)
            {
                parent = child;
                true
            } else {
                false
            }
        });
        let scope = self.scope(c);
        let g = root.scope(scope).unwrap();
        let mut view = self.views.remove(&scope).unwrap_or_default();
        if self.revision != Some(state.doc.revision) {
            for v in self.views.values_mut() {
                v.wire = None;
            }
            self.gesture = None;
            self.delete = false;
            self.group = false;
            view.wire = None;
            self.source = None;
            self.sink = None;
            self.revision = Some(state.doc.revision);
            view.chosen.retain(|id| g.node(*id).is_some());
            self.views.retain(|key, v| {
                if let Some(sub) = root.scope(*key) {
                    v.chosen.retain(|id| sub.node(*id).is_some());
                    true
                } else {
                    false
                }
            });
            if !view.manual {
                view.camera.scale = 0.;
            }
            self.boundary = None;
            self.rename.clear();
        }
        if let Some(id) = self.manage.take() {
            if id == r.id {
                if let Some(d) = state.doc.racks.iter().flatten().find(|d| d.plan.id == id) {
                    p.open_boundary(state, "rack-edit", Some(d), ui.ctx())
                }
            } else {
                // A boundary inside the current subrack also has pins in its parent.
                let parent = if id == scope {
                    self.path
                        .iter()
                        .rev()
                        .nth(1)
                        .and_then(|k| root.scope(*k))
                        .unwrap_or(root)
                } else {
                    g
                };
                self.boundary = ChildPorts::existing(parent, id);
            }
        }
        self.source = self.source.filter(|k| k.1 < pins(g, c, k.0, true).len());
        self.sink = self.sink.filter(|k| k.1 < pins(g, c, k.0, false).len());
        let mut save_layout = false;
        let mut unity = false;
        let mut action = None;
        toolbar::strip(ui, toolbar::Strip::Structure, |ui| {
            if p.clicked(ui.selectable_label(scope == r.id, "Rack"), "root_scope") {
                self.path.clear()
            }
            let mut parent = root;
            let mut truncate = None;
            for (i, &id) in self.path.iter().enumerate() {
                let Some(n) = parent.node(id) else { break };
                ui.label("/");
                if ui.selectable_label(scope == id, &n.name).clicked() {
                    truncate = Some(i + 1)
                }
                parent = parent.scope(id).unwrap();
            }
            if let Some(n) = truncate {
                self.path.truncate(n)
            }
            if scope != r.id && click(ui, p, true, "‹ Back", "parent_scope") {
                self.path.pop();
            }
            if scope != r.id && click(ui, p, true, "Manage subrack ports…", "child_ports") {
                self.manage = Some(scope)
            }
            toolbar::divider(ui);
            if click(ui, p, edit, "+ Plugin", "plugin_add") {
                panel.browse = true;
                panel.candidate = None;
                panel.search.clear();
                self.insert_base = Some(c.clone());
                self.insert = view.wire.or_else(|| {
                    if g.cables.len() == 1 {
                        return Some(0);
                    }
                    if self.graph {
                        return None;
                    }
                    let mut ends = g.cables.iter().enumerate().filter(|(_, e)| e.to.0 == g.id);
                    let (i, _) = ends.next()?;
                    ends.next().is_none().then_some(i)
                });
            }
            if click(ui, p, edit, "+ Gain", "add_gain") {
                action = Some(Action::Add(Kind::Gain(1.)))
            }
            if click(ui, p, edit, "+ Mix", "add_mix") {
                action = Some(Action::Add(Kind::Mix))
            }
            let adding = self.boundary.as_ref().is_some_and(|b| b.create);
            if p.clicked(
                ui.add_enabled(edit, Button::new("+ Rack").selected(adding)),
                "child_add",
            ) {
                match ChildPorts::new(scope) {
                    Ok(b) => self.boundary = Some(b),
                    Err(e) => self.error = e,
                }
            }
            if click(ui, p, true, "Rack library…", "rack_library") {
                p.open_rack_library(None);
            }
            let group = !view.chosen.is_empty();
            if click(ui, p, edit && group, "Group as rack", "group") {
                self.group = true;
                self.merge = true;
                self.name.clear()
            }
            if p.clicked(ui.selectable_label(self.matrix, "Sends"), "sends") {
                self.leave_canvas();
                self.matrix = !self.matrix
            }
            toolbar::divider(ui);
            self.history_buttons(ui, p, c, edit);
        });
        if self.scope(c) != scope {
            self.views.insert(scope, view);
            self.source = None;
            self.sink = None;
            return;
        }
        if self.graph && !self.matrix {
            toolbar::strip(ui, toolbar::Strip::Layout, |ui| {
                let fit = ui.button("Fit").on_hover_text(
                    "Fit graph to view\nDrag pins to connect · Middle-drag to pan · Scroll to zoom",
                );
                if p.clicked(fit, "internal_fit") {
                    view.camera = Default::default();
                    view.camera.scale = 0.;
                }
                ui.checkbox(&mut self.stereo, "Stereo");
                ui.menu_button("Select", |ui| {
                    if ui.button("Clear").clicked() {
                        view.chosen.clear();
                        view.wire = None
                    }
                    for (i, n) in g.nodes.iter().enumerate() {
                        let mut yes = view.chosen.contains(&n.id);
                        if ui
                            .checkbox(&mut yes, format!("{}   {}", i + 1, n.name))
                            .changed()
                        {
                            view.wire = None;
                            if yes {
                                view.chosen.insert(n.id);
                            } else {
                                view.chosen.remove(&n.id);
                            }
                        }
                    }
                });
                ui.add(
                    TextEdit::singleline(&mut self.query)
                        .hint_text("Find processor")
                        .desired_width(135.),
                );
                toolbar::divider(ui);
                if click(
                    ui,
                    p,
                    !view.positions.is_empty() && edit,
                    "Save positions",
                    "save_positions",
                ) {
                    save_layout = true;
                }
                if ui
                    .add_enabled(!view.undo.is_empty(), Button::new("Undo move"))
                    .clicked()
                {
                    view.redo.push(std::mem::replace(
                        &mut view.positions,
                        view.undo.pop().unwrap(),
                    ))
                }
                if ui
                    .add_enabled(!view.redo.is_empty(), Button::new("Redo move"))
                    .clicked()
                {
                    view.undo.push(std::mem::replace(
                        &mut view.positions,
                        view.redo.pop().unwrap(),
                    ))
                }
                if ui
                    .add_enabled(view.chosen.len() > 1, Button::new("Align"))
                    .clicked()
                {
                    view.align()
                }
                let pending = p.status.pending && !panel.adjusting_parameter();
                #[cfg(feature = "lv2")]
                let pending = pending && !p.native.in_rack(r.id);
                ui.add_sized(
                    [82., 20.],
                    Label::new(RichText::new(if pending { "Saving…" } else { "" }).color(GOLD))
                        .truncate(),
                );
            });
        }
        if !self.error.is_empty() {
            ui.colored_label(GOLD, &self.error);
        }
        if !self.notice.is_empty() {
            ui.colored_label(MINT, &self.notice);
        }
        let timing =
            serde_json::from_value::<shoal::latency::Summary>(panel.shown["timing"].clone()).ok();
        if self.matrix {
            let preview = if timing.is_none() {
                shoal::latency::Plan::preview(r, root, &c.processors).ok()
            } else {
                None
            };
            if timing.is_none() {
                ui.colored_label(GOLD, "Preview · waiting for live reports");
            } else if panel.shown["settling"] == true {
                ui.colored_label(GOLD, "Updating delays · target values shown");
            }
            matrix(
                ui,
                g,
                &mut view,
                edit,
                &mut action,
                p,
                timing.as_ref().or(preview.as_ref()),
                r,
                c,
            )
        } else if self.graph {
            self.canvas(
                ui,
                p,
                Some(r),
                g,
                c,
                &mut view,
                edit,
                &mut action,
                timing.as_ref(),
            );
        } else {
            ScrollArea::vertical()
                .id_salt(("cards", scope))
                .show(ui, |ui| {
                    let levels = canvas::levels(g);
                    let mut list: Vec<_> = g.nodes.iter().enumerate().collect();
                    list.sort_by_key(|(_, n)| levels[&n.id]);
                    for (index, n) in list {
                        Frame::new()
                            .fill(PANEL)
                            .corner_radius(8)
                            .inner_margin(12)
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal_wrapped(|ui| {
                                    if ui
                                        .selectable_label(
                                            view.chosen.contains(&n.id),
                                            RichText::new(&n.name).strong().size(18.),
                                        )
                                        .clicked()
                                    {
                                        view.select(n.id);
                                    }
                                    if ui.button("Show in graph").clicked() {
                                        view.select(n.id);
                                        self.graph = true;
                                    }
                                    for e in g.cables.iter().filter(|e| e.to.0 == n.id) {
                                        ui.colored_label(
                                            DIM,
                                            format!("from {}", title(g, e.from, true)),
                                        );
                                    }
                                    if let Some(t) = instance(c, n.id) {
                                        let open = panel.expanded.contains(&n.id);
                                        if click(
                                            ui,
                                            p,
                                            true,
                                            if open { "Collapse" } else { "Expand" },
                                            &format!("expand{index}"),
                                        ) {
                                            if open {
                                                panel.expanded.remove(&t.id);
                                            } else {
                                                panel.expanded.insert(t.id);
                                                view.select(t.id)
                                            }
                                        }
                                    }
                                    if matches!(n.kind, Kind::Rack(_))
                                        && ui.button("Open").clicked()
                                    {
                                        action = Some(Action::Open(n.id))
                                    }
                                    if let Some(prev) = g
                                        .nodes
                                        .iter()
                                        .find(|b| serial_next(g, c, b.id) == Some(n.id))
                                        && ui.add_enabled(edit, Button::new("Up")).clicked()
                                    {
                                        action = Some(Action::Swap(prev.id, n.id))
                                    }
                                    if let Some(to) = serial_next(g, c, n.id)
                                        && ui.add_enabled(edit, Button::new("Down")).clicked()
                                    {
                                        action = Some(Action::Swap(n.id, to))
                                    }
                                });
                                if let Some(t) = instance(c, n.id) {
                                    panel.inline(
                                        ui,
                                        p,
                                        state,
                                        edit,
                                        t,
                                        index,
                                        panel.expanded.contains(&n.id),
                                    );
                                } else {
                                    simple(ui, n, edit, &mut action, p)
                                }
                            });
                        ui.add_space(5.);
                    }
                });
        }
        ScrollArea::vertical()
            .id_salt(("graph_side", scope))
            .show(side, |ui| {
                self.inspector(
                    ui,
                    panel,
                    &mut view,
                    p,
                    state,
                    r,
                    c,
                    g,
                    edit,
                    ready,
                    &mut action,
                    &mut unity,
                )
            });
        let can_insert = edit
            && action.is_none()
            && !self.group
            && !self.delete
            && self.boundary.is_none()
            && self.gesture.is_none();
        if let Some(t) = p.show_rack_library(ui.ctx(), Some((can_insert, view.wire.is_some()))) {
            action = Some(Action::Paste(t));
        }
        if let Some(draft) = self.boundary.take() {
            // Keep the Inspector and graph visible. Only the modal may submit an edit.
            action = None;
            unity = false;
            save_layout = false;
            if let Some(parent) = root.scope(draft.parent) {
                self.boundary = draft.show(ui.ctx(), p, parent, edit, &mut action);
            }
        }
        if action.is_some() || unity || save_layout {
            let mut next = c.clone();
            if save_layout {
                let x = next.network.as_mut().unwrap().scope_mut(scope).unwrap();
                x.positions = view
                    .positions
                    .iter()
                    .filter(|(id, _)| g.node(**id).is_some())
                    .map(|(id, v)| (*id, *v))
                    .collect();
            }
            let mut copies = Vec::new();
            if let Some(op) = action {
                self.error.clear();
                self.notice.clear();
                match self.apply(op, &mut next, scope, &mut view) {
                    Ok(ids) => copies = ids,
                    Err(e) => {
                        self.error = e;
                        self.views.insert(scope, view);
                        return;
                    }
                }
            }
            if edit && (next != *c || unity) {
                if save_layout {
                    // Local layout history must never roll back a processor edit.
                    for (a, b) in self.history.iter_mut().chain(&mut self.future) {
                        for t in [a, b] {
                            if let Some(inner) = t.network.as_mut().and_then(|n| n.scope_mut(scope))
                            {
                                inner.positions = view
                                    .positions
                                    .iter()
                                    .filter(|(id, _)| inner.node(**id).is_some())
                                    .map(|(id, v)| (*id, *v))
                                    .collect()
                            }
                        }
                    }
                    send(
                        p,
                        Edit::Modular {
                            chain: Box::new(next),
                            unity: false,
                        },
                    );
                } else {
                    self.publish(p, c, next, r, unity);
                }
                if !copies.is_empty() && self.error.is_empty() {
                    let (sources, targets) = copies.into_iter().unzip();
                    p.managed
                        .as_mut()
                        .unwrap()
                        .pins
                        .snapshot(&state.doc, sources, Some(targets));
                }
            }
        }
        self.views.insert(scope, view);
    }
}
fn pins(g: &Network, c: &Chain, id: KeyId, src: bool) -> Vec<(String, Option<String>)> {
    let ports = if id == g.id {
        if src { &g.inputs } else { &g.outputs }
    } else {
        match g.node(id).map(|n| &n.kind) {
            Some(Kind::Rack(sub)) => {
                if src {
                    &sub.outputs
                } else {
                    &sub.inputs
                }
            }
            Some(Kind::Plugin) => {
                return instance(c, id)
                    .into_iter()
                    .flat_map(|p| {
                        p.plugin
                            .ports
                            .iter()
                            .enumerate()
                            .filter(move |(_, port)| port.audio && port.input != src)
                            .map(move |(i, port)| {
                                let channel = p.plugin.metadata.as_ref().and_then(|d| {
                                    match d.pins[i].designation.as_str() {
                                        "http://lv2plug.in/ns/ext/port-groups#left" => {
                                            Some("FL".to_owned())
                                        }
                                        "http://lv2plug.in/ns/ext/port-groups#right" => {
                                            Some("FR".to_owned())
                                        }
                                        _ => None,
                                    }
                                });
                                (port.name.clone(), channel)
                            })
                    })
                    .collect();
            }
            Some(_) => return vec![(if src { "Out" } else { "In" }.into(), None)],
            None => return vec![],
        }
    };
    ports
        .iter()
        .map(|p| (p.label.clone(), p.channel.clone()))
        .collect()
}
fn title(g: &Network, k: Pin, src: bool) -> String {
    let ports = if k.0 == g.id {
        Some(if src { &g.inputs } else { &g.outputs })
    } else if let Some(Node {
        kind: Kind::Rack(sub),
        ..
    }) = g.node(k.0)
    {
        Some(if src { &sub.outputs } else { &sub.inputs })
    } else {
        None
    };
    let name = g
        .node(k.0)
        .map_or(if src { "Input" } else { "Return" }, |n| n.name.as_str());
    let suffix = if g.nodes.iter().filter(|n| n.name == name).count() > 1 {
        format!(" [{}]", &k.0.to_string()[..8])
    } else {
        String::new()
    };
    format!(
        "{name}{suffix} · {}",
        ports
            .and_then(|p| p.get(k.1))
            .map_or_else(|| (k.1 + 1).to_string(), |p| p.label.clone())
    )
}
fn select_pin(ui: &mut Ui, c: &Chain, g: &Network, src: bool, value: &mut Option<Pin>) {
    ComboBox::from_id_salt(("pin", src))
        .selected_text(value.map_or_else(
            || if src { "Source" } else { "Destination" }.into(),
            |k| title(g, k, src),
        ))
        .show_ui(ui, |ui| {
            for id in std::iter::once(g.id).chain(g.nodes.iter().map(|n| n.id)) {
                for (i, (label, _)) in pins(g, c, id, src).iter().enumerate() {
                    let k = Pin(id, i);
                    ui.selectable_value(value, Some(k), format!("{}   {label}", title(g, k, src)));
                }
            }
        });
}
impl View {
    fn select(&mut self, k: KeyId) {
        self.chosen = HashSet::from([k]);
        self.wire = None
    }
    fn single(&self) -> Option<KeyId> {
        self.chosen
            .iter()
            .copied()
            .next()
            .filter(|_| self.chosen.len() == 1)
    }
    fn toggle(&mut self, k: KeyId) {
        if !self.open.remove(&k) {
            self.open.insert(k);
        }
    }
    fn record(&mut self, b: Positions) {
        if self.undo.len() >= 32 {
            self.undo.remove(0);
        }
        self.undo.push(b);
        self.redo.clear();
    }
    fn align(&mut self) {
        self.manual = true;
        self.positioned = true;
        self.record(self.positions.clone());
        let x = self
            .chosen
            .iter()
            .filter_map(|k| self.positions.get(k))
            .map(|p| p[0])
            .fold(f32::INFINITY, f32::min);
        for k in &self.chosen {
            if let Some(p) = self.positions.get_mut(k) {
                p[0] = x;
            }
        }
    }
}
fn number(ui: &mut Ui, p: &mut Patchbay, key: &str, x: f32, edit: bool) -> Option<f32> {
    let id = ui.make_persistent_id(key);
    let mut y = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(x);
    let r = ui.add_enabled(
        edit,
        DragValue::new(&mut y)
            .speed(0.01)
            .range(-16.0..=16.)
            .max_decimals(6),
    );
    p.clicked(r.clone(), key);
    if r.dragged() || r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, y));
        None
    } else {
        ui.data_mut(|d| d.remove::<f32>(id));
        (edit && y != x && (r.drag_stopped() || r.lost_focus() || r.changed())).then_some(y)
    }
}
fn simple(ui: &mut Ui, n: &Node, edit: bool, action: &mut Option<Action>, p: &mut Patchbay) {
    if let Kind::Gain(x) = n.kind {
        ui.push_id(n.id, |ui| {
            ui.horizontal(|ui| {
                ui.label("Gain  ×");
                if let Some(y) = number(ui, p, "gain", x, edit) {
                    *action = Some(Action::Gain(n.id, y))
                }
            })
        });
    }
}
fn weight(ui: &mut Ui, i: usize, x: f32, edit: bool, a: &mut Option<Action>, p: &mut Patchbay) {
    ui.label("Send  ×");
    if let Some(y) = number(ui, p, &format!("weight{i}"), x, edit) {
        *a = Some(Action::Weight(i, y))
    }
}
