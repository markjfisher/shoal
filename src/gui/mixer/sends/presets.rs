//! A preset describes an ordered rectangle. Only the reviewed output diff
//! crosses the service boundary, including for undo.
use super::*;
use crate::session::store;
use serde::{Deserialize, Serialize};
use shoal::dsp::{MAX_PORTS, MAX_SENDS, MAX_STAGES};
use std::collections::HashSet;
use std::path::PathBuf;

type Result<T> = std::result::Result<T, String>;
type Axis = Vec<(KeyId, String)>;
type Selection = Vec<Option<KeyId>>;

struct Stereo(&'static str, &'static str, [[f32; 2]; 2]);
const STEREO: &[Stereo] = &[
    Stereo(
        "Stereo (identity)",
        "Send left to left and right to right at unity.",
        [[1., 0.], [0., 1.]],
    ),
    Stereo(
        "Mono",
        "Average both channels into both outputs. Opposite polarities cancel.",
        [[0.5, 0.5], [0.5, 0.5]],
    ),
    Stereo(
        "Swap left/right",
        "Exchange left and right without changing their levels.",
        [[0., 1.], [1., 0.]],
    ),
    Stereo(
        "Narrow stereo",
        "Blend 25% of the opposite channel into each side. The centre stays at unity.",
        [[0.75, 0.25], [0.25, 0.75]],
    ),
    Stereo(
        "Wide stereo",
        "Subtract 25% of the opposite channel. The centre drops by 6 dB relative to stereo differences, including in mono.",
        [[0.75, -0.25], [-0.25, 0.75]],
    ),
    Stereo(
        "Centre cancellation (L-R)",
        "Send half the left minus right difference to both outputs. Common audio cancels. This can reduce centred vocals, bass and other instruments.",
        [[0.5, 0.5], [-0.5, -0.5]],
    ),
    Stereo(
        "Mid/Side encode",
        "Convert left and right to Mid (half sum) and Side (half difference) for independent processing.",
        [[0.5, 0.5], [0.5, -0.5]],
    ),
    Stereo(
        "Mid/Side decode",
        "Restore left as Mid + Side and right as Mid - Side. Allow up to 6 dB of headroom after processing.",
        [[1., 1.], [1., -1.]],
    ),
    Stereo(
        "Invert both polarities",
        "Reverse both waveforms. They can cancel against a parallel dry signal.",
        [[-1., 0.], [0., -1.]],
    ),
    Stereo(
        "Invert left polarity",
        "Reverse only the left waveform. Common audio cancels when summed to mono.",
        [[-1., 0.], [0., 1.]],
    ),
    Stereo(
        "Invert right polarity",
        "Reverse only the right waveform. Common audio cancels when summed to mono.",
        [[1., 0.], [0., -1.]],
    ),
];

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
struct Preset {
    name: String,
    sources: Axis,
    outputs: Axis,
    // In summation order per output. Preserve explicit zero-level sends.
    columns: Vec<Vec<(usize, f32)>>,
}
fn axes(r: &Rack) -> (Axis, Axis) {
    (
        Sources::new(r)
            .0
            .into_iter()
            .map(|s| (s.id, s.name))
            .collect(),
        r.outputs
            .iter()
            .map(|o| (o.port.id, o.port.label.clone()))
            .collect(),
    )
}
fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 128 && !name.chars().any(char::is_control)
}
impl Preset {
    fn capture(name: String, r: &Rack) -> Self {
        let (sources, outputs) = axes(r);
        let columns = r
            .outputs
            .iter()
            .map(|o| {
                o.sends
                    .iter()
                    .map(|s| {
                        (
                            sources
                                .iter()
                                .position(|p| p.0 == s.source)
                                .expect("validated source"),
                            s.coefficient,
                        )
                    })
                    .collect()
            })
            .collect();
        Self {
            name,
            sources,
            outputs,
            columns,
        }
    }
    fn validate(&self) -> Result<()> {
        let mut seen = HashSet::new();
        if !valid_name(&self.name)
            || self.sources.len() > MAX_PORTS + MAX_STAGES
            || self.outputs.len() > MAX_PORTS
            || self.columns.len() != self.outputs.len()
            || self.columns.iter().map(Vec::len).sum::<usize>() > MAX_SENDS
            || self
                .sources
                .iter()
                .chain(&self.outputs)
                .any(|(id, _)| !seen.insert(*id))
        {
            return Err("Invalid preset name or dimensions".into());
        }
        for column in &self.columns {
            let mut rows = HashSet::new();
            if column.iter().any(|(i, v)| {
                *i >= self.sources.len() || !rows.insert(*i) || !(-1.0..=1.0).contains(v)
            }) {
                return Err("Invalid preset sends".into());
            }
        }
        Ok(())
    }
}
struct Library {
    path: PathBuf,
    data: Vec<u8>,
    items: Vec<Preset>,
}
impl Library {
    fn load(path: PathBuf) -> Result<Self> {
        let (data, items) = if path.try_exists().map_err(|e| e.to_string())? {
            let data = store::read(&path)?;
            let items = serde_json::from_slice(&data)
                .map_err(|e| format!("Cannot read matrix presets · {e}"))?;
            (data, items)
        } else {
            (vec![], vec![])
        };
        Self::check(&items)?;
        Ok(Self { path, data, items })
    }
    fn check(items: &[Preset]) -> Result<()> {
        let mut names = HashSet::new();
        for item in items {
            item.validate()?;
            if !names.insert(item.name.to_lowercase()) {
                return Err("Choose a different preset name".into());
            }
        }
        Ok(())
    }
    fn update(&mut self, edit: impl FnOnce(&mut Vec<Preset>)) -> Result<()> {
        let mut next = self.items.clone();
        edit(&mut next);
        Self::check(&next)?;
        let data = serde_json::to_vec(&next).map_err(|e| e.to_string())?;
        store::replace_matrix_library(&self.path, &self.data, &data)?;
        self.items = next;
        self.data = data;
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Choice {
    Stereo(usize),
    Identity,
    Clear,
    User(usize),
}

#[derive(Clone)]
pub(super) struct Transaction {
    before: MapEdit,
    after: MapEdit,
}
impl Transaction {
    pub(super) fn inverse(&self, r: &Rack) -> Option<Self> {
        self.matches(r, &self.after).then(|| Self {
            before: self.after.clone(),
            after: self.before.clone(),
        })
    }
    fn matches(&self, r: &Rack, map: &MapEdit) -> bool {
        map.rack == r.id
            && map
                .outputs
                .iter()
                .all(|m| r.outputs.iter().any(|o| OutputMap::from(o) == *m))
    }
    pub(super) fn command(&self, r: &Rack) -> Option<(&'static str, String)> {
        if !self.matches(r, &self.before) {
            return None;
        }
        self.after.propose(r).ok()?;
        Some(("rack-map", serde_json::to_string(&self.after).ok()?))
    }
}
fn resolve(selection: &Selection, available: &Axis, count: usize) -> Result<Vec<KeyId>> {
    if count > available.len() {
        return Err("This rack has too few sources or outputs for the preset.".into());
    }
    if selection.len() != count {
        return Err("Mapping changed · select the preset again".into());
    }
    let mut used = HashSet::new();
    selection
        .iter()
        .map(|slot| {
            let id = slot.ok_or("Choose a destination for each saved port or map by position.")?;
            if !available.iter().any(|p| p.0 == id) || !used.insert(id) {
                return Err("Choose distinct, available sources and outputs.".into());
            }
            Ok(id)
        })
        .collect()
}

fn plan(
    r: &Rack,
    rows: &Selection,
    cols: &Selection,
    sends: &[Vec<(usize, f32)>],
    count: usize,
) -> Result<Transaction> {
    let (sources, outputs) = axes(r);
    let src = resolve(rows, &sources, count)?;
    let dst = resolve(cols, &outputs, sends.len())?;
    let mut before = MapEdit {
        matrix: true,
        rack: r.id,
        outputs: vec![],
    };
    let mut after = before.clone();
    for (id, column) in dst.iter().zip(sends) {
        let old = OutputMap::from(
            r.outputs
                .iter()
                .find(|o| o.port.id == *id)
                .ok_or("Missing output")?,
        );
        let mut next = old.clone();
        let mut replacement = column.iter().map(|&(i, coefficient)| Send {
            source: src[i],
            coefficient,
        });
        // Keep unrelated sends in order, filling selected slots in preset order.
        next.sends = old
            .sends
            .iter()
            .filter_map(|s| {
                if src.contains(&s.source) {
                    replacement.next()
                } else {
                    Some(*s)
                }
            })
            .collect();
        next.sends.extend(replacement);
        if old != next {
            before.outputs.push(old);
            after.outputs.push(next);
        }
    }
    if !after.outputs.is_empty() {
        after.propose(r)?;
    }
    Ok(Transaction { before, after })
}

fn stereo_columns(Stereo(_, _, matrix): &Stereo) -> Vec<Vec<(usize, f32)>> {
    (0..2)
        .map(|j| {
            matrix
                .iter()
                .enumerate()
                .filter_map(|(i, row)| (row[j] != 0.).then_some((i, row[j])))
                .collect()
        })
        .collect()
}
fn by_id(saved: &Axis, available: &Axis) -> Selection {
    saved
        .iter()
        .map(|(id, _)| available.iter().any(|p| p.0 == *id).then_some(*id))
        .collect()
}
fn first(axis: &Axis, n: usize) -> Selection {
    axis.iter().take(n).map(|p| Some(p.0)).collect()
}

pub(super) struct Dialog {
    revision: u64,
    generation: Option<u64>,
    sources: Axis,
    outputs: Axis,
    rows: Selection,
    cols: Selection,
    choice: Choice,
    library: Result<Library>,
    name: String,
    error: Option<String>,
    deleting: bool,
}
impl Dialog {
    pub(super) fn new(r: &Rack, revision: u64, generation: Option<u64>) -> Self {
        let (sources, outputs) = axes(r);
        let stereo = sources.len() >= 2 && outputs.len() >= 2;
        Self {
            revision,
            generation,
            rows: first(&sources, 2),
            cols: first(&outputs, 2),
            sources,
            outputs,
            choice: if stereo {
                Choice::Stereo(0)
            } else {
                Choice::Identity
            },
            library: store::matrix_library().and_then(Library::load),
            name: String::new(),
            error: None,
            deleting: false,
        }
    }
    fn choose(&mut self, choice: Choice) {
        self.error = None;
        self.deleting = false;
        self.name.clear();
        match choice {
            Choice::User(i) => {
                let saved = &self.library.as_ref().unwrap().items[i];
                self.rows = by_id(&saved.sources, &self.sources);
                self.cols = by_id(&saved.outputs, &self.outputs);
                self.name.clone_from(&saved.name);
            }
            Choice::Stereo(_) if matches!(self.choice, Choice::Stereo(_)) => (),
            _ => {
                let n = if matches!(choice, Choice::Stereo(_)) {
                    2
                } else {
                    usize::MAX
                };
                self.rows = first(&self.sources, n);
                self.cols = first(&self.outputs, n);
            }
        }
        self.choice = choice;
    }
    fn selector(&mut self, ui: &mut Ui, p: &mut Patchbay) {
        let mut choice = self.choice;
        let stereo = self.sources.len() >= 2 && self.outputs.len() >= 2;
        let title = match choice {
            Choice::Stereo(i) => STEREO[i].0,
            Choice::Clear => "Clear matrix",
            Choice::Identity => "Identity mapping",
            Choice::User(i) => &self.library.as_ref().unwrap().items[i].name,
        };
        let menu = ComboBox::from_id_salt("presets")
            .width(ui.available_width().min(400.))
            .height(430.)
            .selected_text(title)
            .show_ui(ui, |ui| {
                if let Ok(lib) = &self.library
                    && !lib.items.is_empty()
                {
                    ui.strong("My presets");
                    for (i, item) in lib.items.iter().enumerate() {
                        p.clicked(
                            ui.selectable_value(&mut choice, Choice::User(i), &item.name),
                            &format!("user_matrix{i}"),
                        );
                    }
                    ui.separator();
                }
                ui.strong("Stereo");
                ui.add_enabled_ui(stereo, |ui| {
                    for (i, preset) in STEREO.iter().enumerate() {
                        p.clicked(
                            ui.selectable_value(&mut choice, Choice::Stereo(i), preset.0)
                                .on_hover_text(preset.1),
                            &format!("stereo{i}"),
                        );
                    }
                });
                ui.separator();
                ui.strong("Whole matrix");
                p.clicked(
                    ui.selectable_value(&mut choice, Choice::Identity, "Identity mapping"),
                    "matrix_identity",
                );
                p.clicked(
                    ui.selectable_value(&mut choice, Choice::Clear, "Clear matrix"),
                    "matrix_clear",
                );
            });
        p.clicked(menu.response, "matrix_selector");
        if choice != self.choice {
            self.choose(choice);
        }
        match self.choice {
            Choice::Stereo(i) => {
                ui.label(STEREO[i].1);
                let inputs = if i == 7 {
                    ["Mid", "Side"]
                } else {
                    ["Left", "Right"]
                };
                let outputs = if i == 6 {
                    ["Mid", "Side"]
                } else {
                    ["Left", "Right"]
                };
                Grid::new("stereo_axes").show(ui, |ui| {
                    ui.label("");
                    ui.strong("Source");
                    ui.strong("Output");
                    ui.end_row();
                    for n in 0..2 {
                        ui.label((n + 1).to_string());
                        pick(ui, ("row", n), inputs[n], &self.sources, &mut self.rows[n]);
                        pick(ui, ("col", n), outputs[n], &self.outputs, &mut self.cols[n]);
                        ui.end_row();
                    }
                });
                ui.colored_label(
                    DIM,
                    "Only these four cells change. Other sends stay in the mix.",
                );
            }
            Choice::Identity => {
                ui.colored_label(GOLD, "Replace the entire matrix. Connect sources to outputs in order at unity and disconnect unmatched ports.");
            }
            Choice::Clear => {
                ui.colored_label(
                    GOLD,
                    "Disconnect every send. Bypassed outputs still use their dry sources.",
                );
            }
            Choice::User(i) => {
                let saved = &self.library.as_ref().unwrap().items[i];
                if self.sources.len() == saved.sources.len()
                    && self.outputs.len() == saved.outputs.len()
                {
                    ui.colored_label(
                        GOLD,
                        "This preset covers the entire matrix. Check the mapping before applying.",
                    );
                } else {
                    ui.label("Replace only the mapped cells. Other sends stay in the mix.");
                }
                if saved.sources.len() > self.sources.len()
                    || saved.outputs.len() > self.outputs.len()
                {
                    return;
                }
                if p.clicked(
                    ui.button("Map by position").on_hover_text(
                        "Assign the saved rows and columns in their original order starting at 1",
                    ),
                    "matrix_position",
                ) {
                    self.rows = first(&self.sources, saved.sources.len());
                    self.cols = first(&self.outputs, saved.outputs.len());
                }
                for (side, old, available, selection) in [
                    ("Sources", &saved.sources, &self.sources, &mut self.rows),
                    ("Outputs", &saved.outputs, &self.outputs, &mut self.cols),
                ] {
                    ui.strong(format!("{side} · saved to current"));
                    Grid::new(side).show(ui, |ui| {
                        for (j, (_, name)) in old.iter().enumerate() {
                            caption(ui, &format!("{} · {name}", j + 1));
                            pick(ui, (side, j), "", available, &mut selection[j]);
                            ui.end_row();
                        }
                    });
                }
            }
        }
    }
    fn transaction(&self, r: &Rack) -> Result<Transaction> {
        match self.choice {
            Choice::Stereo(i) => plan(r, &self.rows, &self.cols, &stereo_columns(&STEREO[i]), 2),
            Choice::Identity | Choice::Clear => {
                let columns: Vec<_> = (0..self.outputs.len())
                    .map(|i| {
                        if self.choice == Choice::Identity && i < self.sources.len() {
                            vec![(i, 1.)]
                        } else {
                            vec![]
                        }
                    })
                    .collect();
                plan(r, &self.rows, &self.cols, &columns, self.sources.len())
            }
            Choice::User(i) => {
                let saved = &self.library.as_ref().unwrap().items[i];
                plan(
                    r,
                    &self.rows,
                    &self.cols,
                    &saved.columns,
                    saved.sources.len(),
                )
            }
        }
    }

    fn manage(&mut self, ui: &mut Ui, p: &mut Patchbay, r: &Rack) -> Result<()> {
        ui.separator();
        ui.label("My presets · save the current rack mix, excluding the preview");
        ui.horizontal_wrapped(|ui| -> Result<()> {
            let lib = self.library.as_mut().map_err(|e| e.clone())?;
            p.clicked(
                ui.add(
                    TextEdit::singleline(&mut self.name)
                        .hint_text("Preset name")
                        .desired_width(170.)
                        .char_limit(128),
                ),
                "matrix_name",
            );
            let name = self.name.trim().to_string();
            let valid = valid_name(&name);
            if p.clicked(
                ui.add_enabled(
                    valid && !lib.items.iter().any(|v| v.name == name),
                    Button::new("Save current"),
                ),
                "matrix_save",
            ) {
                lib.update(|items| items.push(Preset::capture(name, r)))?;
                let index = lib.items.len() - 1;
                self.choose(Choice::User(index));
            } else if let Choice::User(i) = self.choice {
                if p.clicked(
                    ui.add_enabled(valid && name != lib.items[i].name, Button::new("Rename")),
                    "matrix_rename",
                ) {
                    lib.update(|items| items[i].name = name)?;
                    self.error = None;
                }
                if p.clicked(
                    ui.button(if self.deleting {
                        "Confirm delete"
                    } else {
                        "Delete…"
                    }),
                    "matrix_delete",
                ) {
                    if self.deleting {
                        lib.update(|items| {
                            items.remove(i);
                        })?;
                        self.choose(Choice::Identity);
                    } else {
                        self.deleting = true;
                    }
                }
            }
            Ok(())
        })
        .inner
    }
    pub(super) fn show(
        &mut self,
        ctx: &Context,
        p: &mut Patchbay,
        r: &Rack,
        enabled: bool,
        revision: u64,
        generation: Option<u64>,
    ) -> (bool, Option<Transaction>) {
        let mut close = false;
        let mut request = None;
        let response =
            crate::gui::boundary::port_modal(Id::unique("matrix presets")).show(ctx, |ui| {
                crate::gui::boundary::port_layout(ui);
                ui.set_width((ctx.content_rect().width() - 70.).clamp(310., 680.));
                ui.heading("Matrix presets");
                let mut ready = None;
                ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 210.).max(120.))
                    .show(ui, |ui| {
                        if self.revision != revision || self.generation != generation || {
                            let (a, b) = axes(r);
                            a != self.sources || b != self.outputs
                        } {
                            ui.colored_label(
                                GOLD,
                                "Rack changed · close and reopen to review the latest mix.",
                            );
                            return;
                        }
                        self.selector(ui, p);
                        ui.separator();
                        match self.transaction(r) {
                            Err(e) => {
                                ui.colored_label(GOLD, e);
                            }
                            Ok(tx) => {
                                self.preview(ui, r, &tx);
                                if tx.after.outputs.is_empty() {
                                    ui.colored_label(DIM, "Already applied");
                                } else if enabled {
                                    ready = Some(tx);
                                } else {
                                    ui.colored_label(
                                        GOLD,
                                        "Wait for the current edit or reconnect to apply.",
                                    );
                                }
                            }
                        }
                        let previewed = self.choice;
                        if let Err(e) = self.manage(ui, p, r) {
                            self.error = Some(e)
                        }
                        if self.choice != previewed {
                            ready = None;
                        }
                        if let Some(msg) = &self.error {
                            ui.colored_label(GOLD, msg);
                        }
                    });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    close = p.clicked(ui.button("Cancel"), "matrix_cancel");
                    let label = match self.choice {
                        Choice::Clear => "Clear entire matrix",
                        Choice::Identity => "Replace entire matrix",
                        Choice::User(_)
                            if self.rows.len() == self.sources.len()
                                && self.cols.len() == self.outputs.len() =>
                        {
                            "Replace entire matrix"
                        }
                        _ => "Apply to selection",
                    };
                    if p.clicked(
                        ui.add_enabled(ready.is_some(), Button::new(label)),
                        "matrix_apply",
                    ) {
                        request = ready;
                    }
                });
            });
        (
            !close && !response.should_close() && request.is_none(),
            request,
        )
    }
    fn preview(&self, ui: &mut Ui, r: &Rack, tx: &Transaction) {
        ui.strong("Preview · sources down, outputs across");
        ScrollArea::both()
            .id_salt("matrix preview")
            .max_height(240.)
            .show(ui, |ui| {
                Grid::new("preview_grid").striped(true).show(ui, |ui| {
                    caption(ui, "Source");
                    let columns: Vec<_> = self
                        .cols
                        .iter()
                        .flatten()
                        .map(|id| {
                            let o = r.outputs.iter().find(|o| o.port.id == *id).unwrap();
                            caption(ui, &o.port.label);
                            tx.after
                                .outputs
                                .iter()
                                .find(|m| m.output == *id)
                                .map_or(&o.sends, |m| &m.sends)
                        })
                        .collect();
                    ui.end_row();
                    for id in self.rows.iter().flatten() {
                        caption(ui, &self.sources.iter().find(|p| p.0 == *id).unwrap().1);
                        for sends in &columns {
                            let value = match sends.iter().find(|s| s.source == *id) {
                                Some(s) => RichText::new(format!("{:+}", s.coefficient))
                                    .color(if s.coefficient < 0. { GOLD } else { MINT }),
                                None => RichText::new("—").color(DIM),
                            };
                            ui.add_sized([138., 24.], Label::new(value));
                        }
                        ui.end_row();
                    }
                });
            });
        ui.colored_label(
            DIM,
            "— disconnected · Negative values invert polarity. Summed signals can clip.",
        );
    }
}
fn caption(ui: &mut Ui, text: &str) {
    ui.add_sized([138., 24.], Label::new(text).truncate())
        .on_hover_text(text);
}
fn pick(ui: &mut Ui, id: (&str, usize), role: &str, available: &Axis, slot: &mut Option<KeyId>) {
    let title = |i: usize| format!("{} · {}", i + 1, available[i].1);
    let text = available
        .iter()
        .position(|p| Some(p.0) == *slot)
        .map_or("Choose…".into(), title);
    ComboBox::from_id_salt(id)
        .width(215.)
        .selected_text(format!("{role}  {text}"))
        .show_ui(ui, |ui| {
            for (i, (key, _)) in available.iter().enumerate() {
                ui.selectable_value(slot, Some(*key), title(i));
            }
        });
}

#[cfg(test)]
mod tests;
