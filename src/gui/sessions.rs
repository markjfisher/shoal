//! Local layout and viewport editor. No routing command handle.
use super::{
    canvas::{DIM, MINT, PANEL, TEXT},
    navigation::Navigation,
};
use crate::{
    feed::{Phase, View},
    graph::Graph,
    session::{layout::Layout, resolve::Index, store::Editor, *},
};
use eframe::egui::*;
use std::{path::PathBuf, time::Duration};

struct Document {
    name: String,
    editor: Editor,
    layout: Layout,
    synced: Option<(u64, u64)>,
    edit: u64,
    restore: bool,
    last: Option<CameraView>,
    deadline: Option<f64>,
}
impl Document {
    fn new(name: String, editor: Editor, restore: bool) -> Self {
        let mut layout = Layout::new(editor.base.clone());
        layout.unsaved = !restore;
        Self {
            name,
            editor,
            layout,
            synced: None,
            edit: 0,
            restore,
            last: None,
            deadline: None,
        }
    }
    fn save(&mut self, nav: &Navigation) -> Result<()> {
        self.layout.unsaved = true;
        self.layout.capture(&nav.ws)?;
        self.editor.save(&self.layout.draft)?;
        self.layout.draft = self.editor.base.clone();
        self.layout.unsaved = false;
        Ok(())
    }
    fn flush(&mut self) -> Result<()> {
        if let Some(view) = self.last {
            self.deadline = None;
            store::save_camera(&self.editor.base, view)?;
        }
        Ok(())
    }
}

struct Preview {
    name: String,
    path: PathBuf,
    data: Session,
    backup: bool,
    version: (u64, u64),
}
#[derive(Default)]
pub struct Library {
    active: Option<Document>,
    pub visible: bool,
    closing: bool,
    camera_failed: bool,
    name: String,
    bookmark: String,
    file: String,
    preview: Option<Preview>,
    remap: Option<(String, Option<Selector>, u64)>,
    message: String,
    old_size: Option<[f32; 2]>,
}
impl Library {
    pub fn start(name: Option<String>) -> Result<Self> {
        let mut lib = Self::default();
        if let Some(name) = name {
            let path = store::session_path(&name)?;
            let data = store::load(&path)?;
            let editor = Editor::open(path, data)?;
            lib.name = name.clone();
            lib.active = Some(Document::new(name, editor, true));
        }
        Ok(lib)
    }
    pub fn before_close(&mut self, ctx: &Context) -> bool {
        if ctx.input(|i| i.viewport().close_requested())
            && let Some(doc) = &mut self.active
        {
            if !self.camera_failed
                && let Err(e) = doc.flush()
            {
                self.camera_failed = true;
                self.closing = true;
                self.message = e;
                self.visible = true;
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                return true;
            }
            if doc.layout.unsaved {
                self.visible = true;
                self.closing = true;
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                return true;
            }
        }
        false
    }
    pub fn footer(&mut self, ui: &mut Ui, bottom: Rect, nav: &mut Navigation) {
        let title = self.active.as_ref().map_or("Sessions".into(), |d| {
            format!("{}{}", if d.layout.unsaved { "* " } else { "" }, d.name)
        });
        let rect = Rect::from_center_size(
            pos2(bottom.left() + 230., bottom.center().y),
            vec2(124., 27.),
        );
        let button = ui
            .put(
                rect,
                Button::new(RichText::new(title).color(MINT)).truncate(),
            )
            .on_hover_text("Layout, bookmarks and read-only restore preview");
        if nav.patch.clicked(button, "sessions") && !nav.patch.busy() {
            self.visible = true;
        }
    }
    pub fn sync(&mut self, view: &View, nav: &mut Navigation, g: &Graph) {
        let Some(doc) = &mut self.active else { return };
        let size = nav.size;
        let version = (view.generation, view.revision);
        if doc.synced != Some(version) {
            let first = doc
                .synced
                .is_none_or(|(generation, _)| generation != view.generation);
            if first && doc.restore {
                nav.ws = Default::default();
            }
            doc.layout.reconcile(g, &mut nav.ws, size);
            if first {
                if doc.restore {
                    if let Some(view) = doc.last.or_else(|| store::camera(&doc.editor.base).ok()) {
                        nav.ws.camera = view.restore(size);
                        nav.manual_camera = true;
                    } else {
                        nav.ws.fit(g, size);
                        nav.manual_camera = false;
                    }
                }
                doc.restore = true;
                doc.edit = nav.ws.edit;
            }
            self.remap = None;
            doc.synced = Some(version);
        }
        if let Some(old) = self.old_size
            && nav.manual_camera
            && old != size
            && let Some(last) = doc.last
        {
            nav.ws.camera = last.restore(size);
        }
        self.old_size = Some(size);
    }
    pub fn track(&mut self, ctx: &Context, nav: &Navigation) {
        let Some(doc) = &mut self.active else { return };
        if doc.synced.is_none() || nav.ws.dragging() {
            return;
        }
        if doc.edit != nav.ws.edit {
            doc.edit = nav.ws.edit;
            doc.layout.unsaved = true;
            if let Err(e) = doc.layout.capture(&nav.ws) {
                self.message = e;
                self.visible = true;
            }
        }
        let view = CameraView::capture(nav.ws.camera, nav.size);
        let now = ctx.input(|i| i.time);
        if doc.last != Some(view) {
            doc.last = Some(view);
            doc.deadline = Some(now + 0.4);
        }
        if let Some(deadline) = doc.deadline {
            if now >= deadline {
                if let Err(e) = doc.flush() {
                    self.message = e;
                    self.visible = true;
                }
            } else {
                ctx.request_repaint_after(Duration::from_secs_f64(deadline - now));
            }
        }
    }
    fn activate(
        &mut self,
        nav: &mut Navigation,
        name: String,
        editor: Editor,
        restore: bool,
    ) -> Result<()> {
        if let Some(d) = &mut self.active {
            d.flush()?
        }
        self.active = Some(Document::new(name, editor, restore));
        self.preview = None;
        self.remap = None;
        self.old_size = None;
        nav.reset_session(restore);
        self.message = "Layout session open · no routing changes".into();
        Ok(())
    }
    pub fn show(&mut self, ctx: &Context, nav: &mut Navigation, v: &View) {
        if !self.visible {
            return;
        }
        Modal::new(Id::unique("sessions"))
            .frame(Frame::new().inner_margin(20.).fill(PANEL))
            .show(ctx, |ui| {
                ui.set_max_height((ctx.content_rect().height() - 85.).max(250.));
                ui.set_width((ctx.content_rect().width() - 96.).clamp(320., 780.));
                ui.visuals_mut().override_text_color = Some(TEXT);
                ui.spacing_mut().button_padding = vec2(10., 6.);
                ui.spacing_mut().item_spacing = vec2(8., 8.);
                ui.horizontal(|ui| {
                    ui.heading(if self.closing {
                        "Unsaved layout"
                    } else {
                        "Sessions   /   Layout & views"
                    });
                    ui.with_layout(eframe::egui::Layout::right_to_left(Align::Center), |ui| {
                        if nav.patch.clicked(
                            ui.button(if self.closing { "Cancel" } else { "Close" }),
                            "session_close",
                        ) || ui.input(|i| i.key_pressed(Key::Escape))
                        {
                            self.visible = false;
                            self.closing = false;
                            self.camera_failed = false;
                            self.preview = None;
                            self.remap = None;
                            self.message.clear();
                        }
                    });
                });
                if !self.visible {
                    return;
                }
                if !self.message.is_empty() {
                    ui.colored_label(Color32::LIGHT_YELLOW, &self.message);
                }
                ui.separator();
                ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 190.).max(160.))
                    .show(ui, |ui| {
                        if let Err(e) = self.contents(ui, nav, v) {
                            self.message = e;
                        }
                    });
            });
    }
    fn transfer(&mut self, ui: &mut Ui, name: &str) -> Result<()> {
        enum Action {
            Import,
            Export,
        }
        let response = ui.collapsing("Import or export a copy", |ui| {
            ui.label(concat!(
                "Import under the session name above. Export copies the last saved ",
                "revision of the open session. Existing files are protected."
            ));
            ui.add(
                TextEdit::singleline(&mut self.file)
                    .desired_width(f32::INFINITY)
                    .hint_text("/path/to/session.json"),
            );
            ui.horizontal(|ui| {
                if ui.button("Import as new session").clicked() {
                    Some(Action::Import)
                } else if ui
                    .add_enabled(self.active.is_some(), Button::new("Export saved copy"))
                    .clicked()
                {
                    Some(Action::Export)
                } else {
                    None
                }
            })
            .inner
        });
        let Some(action) = response.body_returned.flatten() else {
            return Ok(());
        };
        let path = std::path::Path::new(self.file.trim());
        if !path.is_absolute() {
            return Err("Supply an absolute file path".into());
        }
        match action {
            Action::Import => {
                store::import(path, name)?;
                self.message = format!("Imported {name} · use Open preview to inspect");
            }
            Action::Export => {
                let d = self.active.as_ref().ok_or("Open a session first")?;
                store::export(&d.editor.base, path)?;
                self.message = format!("Exported {} revision {}", d.name, d.editor.base.revision);
            }
        }
        Ok(())
    }
    fn contents(&mut self, ui: &mut Ui, nav: &mut Navigation, v: &View) -> Result<()> {
        if self.closing {
            let doc = self.active.as_mut().unwrap();
            if self.camera_failed {
                ui.colored_label(
                    Color32::LIGHT_RED,
                    "Camera save failed. Closing now will lose this camera change.",
                );
            }
            ui.label("Save node positions and bookmarks before closing? Temporary links are handled separately.");
            if nav.patch.clicked(ui.button("Save and close"), "save_exit") {
                doc.save(nav)?;
            } else if nav
                .patch
                .clicked(ui.button("Discard and close"), "discard_exit")
            {
                doc.layout.unsaved = false;
            } else {
                return Ok(());
            }
            self.visible = false;
            self.closing = false;
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            return Ok(());
        }
        let Some(g) = v
            .graph
            .as_deref()
            .filter(|_| matches!(v.phase, Phase::Live))
        else {
            ui.label("Waiting for a complete PipeWire snapshot.");
            return Ok(());
        };
        let dirty = self.active.as_ref().is_some_and(|d| d.layout.unsaved);
        let mut new = false;
        let mut preview = false;
        let mut previous = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Session");
            let edit = ui.add(
                TextEdit::singleline(&mut self.name)
                    .hint_text("Name")
                    .desired_width(170.),
            );
            nav.patch.clicked(edit.clone(), "session_name");
            if edit.changed() {
                self.preview = None;
            }
            ui.add_enabled_ui(!dirty, |ui| {
                new = nav.patch.clicked(ui.button("New"), "new");
                preview = nav.patch.clicked(ui.button("Open preview"), "open_preview");
                previous = ui.button("Inspect previous").clicked();
            });
        });
        let name = self.name.trim().to_owned();
        if dirty {
            ui.colored_label(DIM, "Save or discard changes before switching sessions.");
        }
        if new {
            let editor = Editor::create(store::session_path(&name)?, Session::new()?)?;
            self.activate(nav, name, editor, false)?;
            return Ok(());
        }
        if preview || previous {
            self.preview = None;
            let mut path = store::session_path(&name)?;
            if previous {
                path = store::previous(&path);
            }
            let data = store::load(&path)?;
            self.preview = Some(Preview {
                name: name.clone(),
                path,
                data,
                backup: previous,
                version: (v.generation, v.revision),
            });
            self.message.clear();
        }
        if let Some(p) = &self.preview {
            if p.version != (v.generation, v.revision)
                || store::load(&p.path).as_ref() != Ok(&p.data)
            {
                self.preview = None;
                return Err("Preview expired · refresh before opening".into());
            }
            ui.colored_label(
                MINT,
                format!("{} · revision {} · preview only", p.name, p.data.revision),
            );
            if p.backup {
                ui.label(format!(
                    "Inspect only · recover with --import {} NEW_NAME",
                    p.path.display()
                ));
            } else if nav.patch.clicked(ui.button("Open layout"), "open_layout") {
                if self.active.as_ref().is_some_and(|doc| doc.name == p.name) {
                    self.preview = None;
                    self.message =
                        "Already open · use Discard changes to reload an edited layout".into();
                    return Ok(());
                }
                let editor = Editor::open(p.path.clone(), p.data.clone())?;
                self.activate(nav, p.name.clone(), editor, true)?;
                return Ok(());
            }
            for line in resolve::preview(&p.data, g, &nav.patch.status.owned) {
                ui.label(line);
            }
            if ui.button("Dismiss preview").clicked() {
                self.preview = None;
            }
            return Ok(());
        }
        self.transfer(ui, &name)?;
        let Some(doc) = self.active.as_mut() else {
            ui.label("Create a named session to keep this arrangement, or preview a saved session. Opening a layout never patches audio.");
            return Ok(());
        };
        if doc.synced.is_none() {
            ui.ctx().request_repaint();
            return Ok(());
        }
        ui.separator();
        ui.colored_label(
            MINT,
            format!(
                "{}   /   revision {}   ·   {}",
                doc.name,
                doc.editor.base.revision,
                if dirty {
                    "Unsaved changes"
                } else {
                    "Committed"
                }
            ),
        );
        ui.label("Review the identities below before saving. Only unique matches are saved. Temporary connections are never captured.");
        let mut save = false;
        let mut discard = false;
        ui.horizontal(|ui| {
            save = nav.patch.clicked(ui.button("Save layout"), "save_layout");
            discard = dirty && ui.button("Discard changes").clicked();
        });
        if save {
            doc.save(nav)?;
            self.message = format!(
                "Layout and bookmarks saved · revision {}",
                doc.editor.base.revision
            );
        }
        if discard {
            doc.layout = Layout::new(doc.editor.base.clone());
            doc.synced = None;
            nav.reset_session(true);
            self.remap = None;
            return Ok(());
        }
        ui.separator();
        ui.colored_label(MINT, "Named views");
        let current = CameraView::capture(nav.ws.camera, nav.size);
        let mut add = false;
        ui.horizontal(|ui| {
            let field = ui.add(
                TextEdit::singleline(&mut self.bookmark)
                    .desired_width(220.)
                    .hint_text("New name or rename to…"),
            );
            nav.patch.clicked(field, "bookmark_name");
            add = nav.patch.clicked(ui.button("Add view"), "bookmark");
        });
        if add {
            doc.layout.bookmark(&self.bookmark, current, false)?;
            self.bookmark.clear();
        }
        enum Edit {
            Recall,
            Rename,
            Replace,
            Delete,
        }
        for i in 0..doc.layout.draft.bookmarks.len() {
            let b = doc.layout.draft.bookmarks[i].clone();
            let action = ui
                .horizontal_wrapped(|ui| {
                    ui.label(&b.name);
                    if nav
                        .patch
                        .clicked(ui.button("Recall"), &format!("recall{i}"))
                    {
                        Some(Edit::Recall)
                    } else if ui.button("Rename").clicked() {
                        Some(Edit::Rename)
                    } else if ui.button("Replace with current").clicked() {
                        Some(Edit::Replace)
                    } else if ui.button("Delete").clicked() {
                        Some(Edit::Delete)
                    } else {
                        None
                    }
                })
                .inner;
            match action {
                Some(Edit::Recall) => {
                    nav.ws.camera = b.view.restore(nav.size);
                    nav.manual_camera = true;
                    self.visible = false;
                    return Ok(());
                }
                Some(Edit::Rename) => {
                    doc.layout.rename(i, &self.bookmark)?;
                    self.bookmark.clear();
                }
                Some(Edit::Replace) => doc.layout.bookmark(&b.name, current, true)?,
                Some(Edit::Delete) => {
                    doc.layout.draft.bookmarks.remove(i);
                    doc.layout.unsaved = true;
                    break;
                }
                _ => {}
            }
        }
        if store::load(&store::session_path(&doc.name)?).as_ref() != Ok(&doc.editor.base) {
            self.remap = None;
            return Err(
                "Session changed or unreadable on disk · preview expired, reopen to verify".into(),
            );
        }
        ui.separator();
        ui.colored_label(MINT, "Restore preview   /   No link changes");
        for line in resolve::preview(&doc.layout.draft, g, &nav.patch.status.owned) {
            ui.label(line);
        }
        let index = Index::new(g);
        ui.collapsing("Review live identities and positions", |ui| {
            for c in &g.cards {
                let k = c.node.key;
                if let Ok(s) = resolve::candidate(g, c)
                    && index.unique(&s).is_ok()
                {
                    let [x, y] = nav.ws.positions[&k];
                    ui.label(format!("#{}   {x:.1}, {y:.1}   {s:?}", k.id));
                }
            }
        });
        for reason in &doc.layout.blocked {
            ui.colored_label(Color32::LIGHT_YELLOW, format!("Not saved · {reason}"));
        }
        if let Some((key, target, revision)) = &self.remap {
            if *revision != v.revision
                || store::load(&store::session_path(&doc.name)?)? != doc.editor.base
            {
                self.remap = None;
                return Err("Remap expired".into());
            }
            let old = doc
                .layout
                .draft
                .nodes
                .iter()
                .find(|n| n.key == *key)
                .ok_or("Position changed")?;
            ui.label(format!(
                "Saved position {:?} · {:?}",
                old.position, old.selector
            ));
            if let Some(s) = target {
                let k = index.unique(s)?.node.key;
                ui.label(format!(
                    "Replace {:?} at {:?} with the saved position. Routing stays unchanged.",
                    s, nav.ws.positions[&k]
                ));
            } else {
                ui.label("Forget this position only. Routing stays unchanged.");
            }
            if ui.button("Confirm position change").clicked() {
                doc.layout.remap(key, target.clone())?;
                if let Some(s) = target {
                    let k = index.unique(s)?.node.key;
                    nav.ws.positions.insert(k, doc.layout.draft.layouts()[s]);
                }
                self.remap = None;
            } else if ui.button("Cancel change").clicked() {
                self.remap = None;
            }
        } else {
            for n in &doc.layout.draft.nodes {
                if n.position.is_some() && index.unique(&n.selector).is_err() {
                    ui.collapsing(format!("Resolve position · {}", n.key), |ui| {
                        if ui.button("Forget position").clicked() {
                            self.remap = Some((n.key.clone(), None, v.revision));
                        }
                        for (s, _) in index.eligible() {
                            if ui.button(format!("Move to {s:?}")).clicked() {
                                self.remap = Some((n.key.clone(), Some(s.clone()), v.revision));
                            }
                        }
                    });
                }
            }
        }
        Ok(())
    }
}
