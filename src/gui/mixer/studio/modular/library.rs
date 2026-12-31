//! The library owns only a lightweight index and the inspected snapshot.
//! Paste is the sole exit into the normal supervised graph edit path.
use super::*;
use crate::{
    gui::files,
    session::store::{
        self,
        rack_library::{self as disk, Entry, Write},
    },
};
use std::{path::Path, sync::mpsc};

#[derive(Clone, Copy, PartialEq, Default)]
enum Mode {
    #[default]
    Browse,
    Save,
    Rename,
    Duplicate,
    Delete,
    Import,
    Export,
    Recover,
}

struct Preview {
    root: Node,
    chain: Chain,
    scope: KeyId,
    view: View,
    renderer: Editor,
}
impl Preview {
    fn new(t: Template) -> Result<Self> {
        t.validate()?;
        Ok(Self {
            scope: t.root.id,
            root: t.root,
            // The renderer distinguishes a subrack output from a top-level mixer
            // by comparing the graph ID to the enclosing rack.
            chain: Chain {
                rack: shoal::dsp::Id(0),
                network: None,
                processors: t.processors,
            },
            view: View::default(),
            renderer: Editor::default(),
        })
    }
    fn template(&self) -> Template {
        Template {
            version: 1,
            root: self.root.clone(),
            processors: self.chain.processors.clone(),
        }
    }
    fn contents(&mut self, ui: &mut Ui, p: &mut Patchbay, catalog: &mut catalog::Browser) -> bool {
        let Kind::Rack(root) = &self.root.kind else {
            unreachable!()
        };
        let g = root.scope(self.scope).unwrap_or(root);
        let mut next = None;
        ui.horizontal_wrapped(|ui| {
            ui.strong(&self.root.name);
            ui.colored_label(DIM, disk::summary(root));
            if g.id != root.id {
                if let Some(n) = root.node(g.id) {
                    ui.label(format!("/ {}", n.name));
                }
                if ui.button("Back to root").clicked() {
                    next = Some(root.id);
                }
            }
            if click(ui, p, true, "Fit", "lib_fit") {
                self.view.manual = false;
            }
            ui.small("Read only · wheel zoom · middle drag to pan");
        });
        let h = (ui.available_height() * 0.59).max(122.);
        ui.allocate_ui(vec2(ui.available_width(), h), |ui| {
            let mut action = None;
            self.renderer.canvas(
                ui,
                p,
                None,
                g,
                &self.chain,
                &mut self.view,
                false,
                &mut action,
                None,
            );
            if let Some(Action::Open(id)) = action {
                next = Some(id);
            }
        });
        let mut available = true;
        ScrollArea::vertical()
            .id_salt("rack_details")
            .show(ui, |ui| {
                if !self.chain.processors.is_empty() {
                    let meta = p
                        .rack_state()
                        .map(|s| &s.data["studio"]["catalog"])
                        .unwrap_or(&Value::Null);
                    catalog.refresh(ui, p, meta, &mut None);
                    for x in &self.chain.processors {
                        let d = &x.plugin;
                        let found = catalog.rows.iter().any(|row| {
                            let i = &row.info;
                            !i.ambiguous
                                && i.format == d.format
                                && i.label == d.label
                                && i.uid == d.uid
                                && i.sha256 == d.sha256
                        });
                        if !found {
                            available = false;
                            let why = if meta["generation"].as_str().is_none() {
                                "Connect to check plugins"
                            } else if catalog.busy() {
                                "Checking plugins"
                            } else {
                                "Missing, changed or ambiguous"
                            };
                            ui.colored_label(GOLD, format!("{why} · {} · {}", d.format, d.name));
                        }
                    }
                }
                ui.columns(2, |cols| {
                    let ports = &mut cols[0];
                    for (side, list) in [("Inputs", &g.inputs), ("Outputs", &g.outputs)] {
                        ports.strong(side);
                        if list.is_empty() {
                            ports.colored_label(DIM, "None");
                        }
                        for (i, port) in list.iter().enumerate() {
                            ports.label(format!(
                                "{} · {}  {}",
                                i + 1,
                                port.label,
                                port.channel.as_deref().unwrap_or("")
                            ));
                        }
                    }
                    let nodes = &mut cols[1];
                    nodes.strong("Processors and subracks");
                    if g.nodes.is_empty() {
                        nodes.colored_label(DIM, "No processors");
                    }
                    for n in &g.nodes {
                        let detail = match &n.kind {
                            Kind::Rack(child) => {
                                if nodes.button(format!("{} · Open subrack", n.name)).clicked() {
                                    next = Some(n.id);
                                }
                                nodes.small(disk::summary(child));
                                continue;
                            }
                            Kind::Plugin => {
                                let d = &instance(&self.chain, n.id).unwrap().plugin;
                                format!("{} · {}", d.format, d.name)
                            }
                            Kind::Gain(x) => format!("Gain × {x}"),
                            Kind::Mix => "Mix".into(),
                        };
                        nodes.label(format!("{} · {detail}", n.name));
                    }
                });
            });
        if let Some(id) = next {
            self.scope = id;
            self.view = View::default();
            self.renderer = Editor::default();
        }
        available
    }
}

#[derive(Default)]
pub(in crate::gui) struct Browser {
    close: bool,
    entries: Vec<Entry>,
    index: Option<mpsc::Receiver<Result<Vec<Entry>>>>,
    selected: Option<usize>,
    search: String,
    preview: Option<Preview>,
    catalog: catalog::Browser,
    mode: Mode,
    name: String,
    file: String,
    picker: Option<files::Browser>,
    error: String,
    notice: String,
    select_name: Option<String>,
}

impl Patchbay {
    pub(in crate::gui) fn open_rack_library(&mut self, save: Option<Template>) {
        let b = self.rack_library.get_or_insert_with(Box::default);
        if b.mode != Mode::Browse {
            return;
        }
        if let Some(t) = save {
            b.mode = Mode::Save;
            b.name = t.root.name.clone();
            b.preview = None;
            match Preview::new(t) {
                Ok(v) => b.preview = Some(v),
                Err(e) => b.error = e,
            }
        }
        b.refresh();
    }
    pub(in crate::gui) fn show_rack_library(
        &mut self,
        ctx: &Context,
        target: Option<(bool, bool)>,
    ) -> Option<Box<Template>> {
        if self.library_drawn {
            return None;
        }
        let mut b = self.rack_library.take()?;
        self.library_drawn = true;
        let mut open = true;
        let mut paste = None;
        Window::new("Rack library")
            .id(Id::unique("rack-library"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size(vec2(1020., 660.))
            .min_size(vec2(570., 390.))
            .frame(Frame::window(&ctx.style_of(Theme::Dark)).fill(PANEL))
            .show(ctx, |ui| {
                ui.spacing_mut().button_padding = vec2(9., 5.);
                ui.spacing_mut().item_spacing = vec2(8., 7.);
                b.poll(ui.ctx());
                if let Err(e) = b.page(ui, self, target, &mut paste) {
                    b.error = e
                }
            });
        if open && !b.close && paste.is_none() {
            self.rack_library = Some(b);
        }
        paste
    }
}

impl Browser {
    fn refresh(&mut self) {
        if self.index.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.index = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(store::library_dir().and_then(|d| disk::scan(&d)));
        });
    }
    fn poll(&mut self, ctx: &Context) {
        if let Some(rx) = &self.index {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(40))
                }
                answer => {
                    self.index = None;
                    self.selected = None;
                    if self.mode == Mode::Browse {
                        self.preview = None;
                    }
                    match answer.unwrap_or_else(|_| Err("Library scan interrupted".into())) {
                        Ok(entries) => self.entries = entries,
                        Err(e) => {
                            self.entries.clear();
                            self.error = e;
                        }
                    }
                }
            }
        }
        if let Some(picker) = &mut self.picker {
            match picker.poll(ctx) {
                Ok(None) => (),
                result => {
                    self.picker = None;
                    match result {
                        Ok(Some(path)) if !path.is_empty() => {
                            self.file = path;
                            if self.mode == Mode::Import
                                && let Err(e) = self.read_import()
                            {
                                self.error = e;
                            }
                        }
                        Err(e) => self.error = e,
                        _ => (),
                    }
                }
            }
        }
    }
    fn read_import(&mut self) -> Result<()> {
        self.preview = None;
        let t = disk::import(Path::new(&self.file))?;
        self.name = t.root.name.clone();
        self.preview = Some(Preview::new(t)?);
        self.error.clear();
        Ok(())
    }
    fn entry(&self) -> Result<&Entry> {
        self.selected
            .and_then(|i| self.entries.get(i))
            .ok_or("Select a rack".into())
    }
    fn select(&mut self, i: Option<usize>) {
        self.selected = i;
        self.preview = None;
        self.error.clear();
        if let Some(i) = i {
            match self.entries[i].load(false).and_then(Preview::new) {
                Ok(v) => self.preview = Some(v),
                Err(e) => self.error = e,
            }
        }
    }
    fn browse(&mut self) -> Result<()> {
        self.error.clear();
        self.picker = Some(files::Browser::rack(&self.file, self.mode == Mode::Export)?);
        Ok(())
    }
    fn start(&mut self, mode: Mode) -> Result<()> {
        self.error.clear();
        self.notice.clear();
        self.mode = mode;
        self.file.clear();
        self.name.clear();
        match mode {
            Mode::Import => {
                self.preview = None;
                self.browse()?;
            }
            Mode::Export => {
                self.file = files::home()
                    .join("shoal-rack.json")
                    .to_string_lossy()
                    .into_owned();
                self.browse()?;
            }
            Mode::Duplicate => self.name = format!("{} copy", self.entry()?.name),
            Mode::Rename => self.name = self.entry()?.name.clone(),
            Mode::Recover => {
                self.preview = None;
                let t = self.entry()?.load(true)?;
                self.name = format!("{} recovered", t.root.name);
                self.preview = Some(Preview::new(t)?);
            }
            _ => (),
        }
        Ok(())
    }
    fn commit(&mut self, replace: Option<&Entry>) -> Result<()> {
        let dir = store::library_dir()?;
        let name = self.name.trim().to_owned();
        match self.mode {
            Mode::Export => {
                self.entry()?.export(Path::new(&self.file))?;
                self.notice = "Exported snapshot".into();
            }
            Mode::Delete => {
                self.entry()?.delete()?;
                self.notice = "Deleted library entry".into();
            }
            _ => {
                let mut t = self
                    .preview
                    .as_ref()
                    .ok_or("Preview the snapshot first")?
                    .template();
                let op = match self.mode {
                    Mode::Rename => Write::Rename(self.entry()?),
                    Mode::Duplicate | Mode::Recover => {
                        Write::Copy(self.entry()?, self.mode == Mode::Recover)
                    }
                    Mode::Import | Mode::Save => {
                        if self.mode == Mode::Import && disk::import(Path::new(&self.file))? != t {
                            return Err("Import changed · preview it again".into());
                        }
                        replace.map_or(Write::New, Write::Replace)
                    }
                    _ => return Err("Select an action".into()),
                };
                t.root.name = name.clone();
                disk::save(&dir, &t, op)?;
                self.notice = format!("Saved {name}");
                self.select_name = Some(name);
            }
        }
        self.mode = Mode::Browse;
        self.search.clear();
        self.preview = None;
        self.selected = None;
        self.error.clear();
        self.refresh();
        Ok(())
    }
    fn form(&mut self, ui: &mut Ui, p: &mut Patchbay) -> Result<()> {
        let title = match self.mode {
            Mode::Delete => "Delete from library",
            Mode::Rename => "Rename snapshot",
            Mode::Duplicate => "Duplicate snapshot",
            Mode::Recover => "Recover previous as a copy",
            Mode::Import => "Import snapshot",
            Mode::Export => "Export snapshot",
            Mode::Save => "Save to rack library",
            Mode::Browse => unreachable!(),
        };
        ui.horizontal_wrapped(|ui| {
            ui.strong(title);
            if click(ui, p, true, "Cancel", "lib_cancel") {
                self.mode = Mode::Browse;
                self.picker = None;
                self.select(self.selected);
            }
        });
        if self.mode == Mode::Browse {
            return Ok(());
        }
        let file = matches!(self.mode, Mode::Export | Mode::Import);
        if file {
            ui.horizontal_wrapped(|ui| -> Result<()> {
                let field = ui.add_enabled(
                    self.picker.is_none(),
                    TextEdit::singleline(&mut self.file)
                        .desired_width(360.)
                        .hint_text("Absolute JSON path"),
                );
                if field.changed() && self.mode == Mode::Import {
                    self.preview = None;
                }
                p.clicked(field, "lib_path");
                if click(ui, p, self.picker.is_none(), "Browse…", "lib_browse") {
                    self.browse()?;
                }
                if self.mode == Mode::Import
                    && click(ui, p, self.picker.is_none(), "Preview", "lib_preview")
                {
                    self.read_import()?;
                }
                Ok(())
            })
            .inner?;
        }
        let mut valid = self.picker.is_none() && self.index.is_none();
        let mut replace = None;
        if self.mode == Mode::Delete {
            ui.colored_label(
                GOLD,
                format!(
                    "Delete “{}” and its previous version? Inserted racks stay unchanged.",
                    self.entry()?.name
                ),
            );
        } else if self.mode != Mode::Export {
            ui.horizontal(|ui| {
                ui.label("Library name");
                p.clicked(
                    ui.add(
                        TextEdit::singleline(&mut self.name)
                            .desired_width(310.)
                            .char_limit(256),
                    ),
                    "lib_name",
                );
            });
            valid &= self.preview.is_some() && !self.name.trim().is_empty();
            if let Some(old) = self.entries.iter().find(|e| e.name == self.name.trim()) {
                if matches!(self.mode, Mode::Save | Mode::Import) && old.info.is_ok() {
                    ui.colored_label(
                        GOLD,
                        "This replaces the saved snapshot for future inserts. The current version becomes the backup.",
                    );
                    replace = Some(old.clone());
                } else {
                    ui.colored_label(GOLD, "Name already in use · choose another name.");
                    valid = false;
                }
            }
        }
        let label = if replace.is_some() {
            "Replace snapshot"
        } else {
            title
        };
        if click(ui, p, valid, label, "lib_commit") {
            self.commit(replace.as_ref())?;
        }
        Ok(())
    }
    fn list(&mut self, ui: &mut Ui, p: &mut Patchbay) {
        let field = ui.add(
            TextEdit::singleline(&mut self.search)
                .desired_width(f32::INFINITY)
                .hint_text("Find a rack"),
        );
        let keyboard = field.has_focus()
            || (!ui.ctx().egui_wants_keyboard_input() && ui.ui_contains_pointer());
        p.clicked(field, "lib_search");
        let query = self.search.to_lowercase();
        let rows: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.name.to_lowercase().contains(&query))
            .map(|(i, _)| i)
            .collect();
        let mut choice = self
            .selected
            .filter(|s| rows.contains(s))
            .or_else(|| rows.first().copied());
        if let Some(wanted) = self.select_name.take() {
            choice = rows
                .iter()
                .find(|&&i| self.entries[i].name == wanted)
                .copied()
                .or(choice);
        }
        if keyboard && let Some(pos) = rows.iter().position(|i| Some(*i) == choice) {
            ui.input_mut(|i| {
                if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    choice = rows.get(pos + 1).copied().or(choice);
                }
                if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    choice = Some(rows[pos.saturating_sub(1)]);
                }
            });
        }
        ScrollArea::vertical().id_salt("library_list").show(ui, |ui| {
            if rows.is_empty() {
                ui.label(if query.is_empty() {
                    "No saved racks yet. Select a subrack and choose Save to rack library… or import a snapshot."
                } else {
                    "No matching racks."
                });
            }
            for i in rows {
                let e = &self.entries[i];
                let summary = e.info.as_deref().unwrap_or("Unavailable");
                let text = format!("{}\n{summary}", e.name);
                let row = ui.add_sized(
                    [ui.available_width(), 50.],
                    Button::new(text).selected(choice == Some(i)).wrap(),
                ).on_hover_text(e.path.display().to_string());
                if choice == Some(i) && choice != self.selected {
                    row.scroll_to_me(None);
                }
                if p.clicked(row, &format!("lib_row{i}")) {
                    choice = Some(i);
                    self.notice.clear();
                }
            }
        });
        if choice != self.selected {
            self.select(choice);
        }
    }
    fn page(
        &mut self,
        ui: &mut Ui,
        p: &mut Patchbay,
        target: Option<(bool, bool)>,
        paste: &mut Option<Box<Template>>,
    ) -> Result<()> {
        let browse = self.mode == Mode::Browse;
        if browse {
            ui.horizontal_wrapped(|ui| -> Result<()> {
                if click(ui, p, self.index.is_none(), "Import…", "lib_import") {
                    self.start(Mode::Import)?;
                }
                if click(ui, p, self.index.is_none(), "Refresh", "lib_refresh") {
                    self.select_name = self.entry().ok().map(|e| e.name.clone());
                    self.notice.clear();
                    self.error.clear();
                    self.refresh();
                }
                if self.index.is_some() {
                    ui.spinner();
                }
                if !self.notice.is_empty() {
                    ui.colored_label(MINT, &self.notice);
                }
                if click(ui, p, true, "Close", "lib_close") {
                    self.close = true;
                }
                Ok(())
            })
            .inner?;
        } else {
            self.form(ui, p)?;
        }
        ui.colored_label(
            DIM,
            concat!(
                "Independent subrack copies include ports, wiring, processors and saved plugin settings. ",
                "The parent mixer, devices and session routes stay separate."
            ),
        );
        if !self.error.is_empty() {
            ui.colored_label(GOLD, &self.error);
        }
        ui.separator();
        if self.index.is_some() {
            return Ok(());
        }
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        let mut right = area;
        if browse && self.mode == Mode::Browse {
            let w = (area.width() * 0.28).clamp(182., 320.);
            let mut left = ui.new_child(
                UiBuilder::new()
                    .id_salt("rack-list")
                    .max_rect(area.with_max_x(area.left() + w)),
            );
            self.list(&mut left, p);
            right.min.x += w + 16.;
        }
        let ui = &mut ui.new_child(UiBuilder::new().id_salt("library_preview").max_rect(right));
        ui.set_clip_rect(right.intersect(ui.clip_rect()));
        if self.mode == Mode::Browse && self.selected.is_some() {
            let valid = self.preview.is_some();
            let recover = self.entry()?.has_previous();
            ui.horizontal_wrapped(|ui| -> Result<()> {
                for (key, label, mode, allowed) in [
                    ("lib_rename", "Rename…", Mode::Rename, valid),
                    ("lib_duplicate", "Duplicate…", Mode::Duplicate, valid),
                    ("lib_export", "Export…", Mode::Export, valid),
                    ("lib_recover", "Recover previous…", Mode::Recover, recover),
                    ("lib_delete", "Delete…", Mode::Delete, true),
                ] {
                    if click(ui, p, allowed, label, key) {
                        self.start(mode)?;
                    }
                }
                Ok(())
            })
            .inner?;
        }
        if let Some(preview) = &mut self.preview {
            let footer = if self.mode == Mode::Browse { 52. } else { 0. };
            let rect = ui.available_rect_before_wrap();
            let mut child =
                ui.new_child(UiBuilder::new().max_rect(rect.with_max_y(rect.bottom() - footer)));
            child.set_clip_rect(child.max_rect().intersect(ui.clip_rect()));
            let ready = preview.contents(&mut child, p, &mut self.catalog);
            if self.mode == Mode::Browse {
                let mut bottom = ui.new_child(
                    UiBuilder::new().max_rect(rect.with_min_y(rect.bottom() - footer + 6.)),
                );
                let info = match target {
                    Some(_) if !ready => "Check the plugin dependencies below the preview.",
                    None => "Open a rack graph to insert a copy.",
                    Some((false, _)) => "Enable Managed Edit and finish other edits to insert.",
                    Some((_, true)) => "Insert on the selected cable.",
                    _ => "Insert an independent copy into the current graph.",
                };
                let allow = ready && target.is_some_and(|(enabled, _)| enabled);
                let insert = bottom
                    .horizontal_wrapped(|ui| {
                        let pressed = click(ui, p, allow, "Insert copy", "lib_insert");
                        ui.colored_label(DIM, info);
                        pressed
                    })
                    .inner;
                if insert {
                    *paste = Some(Box::new(self.entry()?.load(false)?));
                }
            }
        }
        Ok(())
    }
}
