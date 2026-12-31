//! Local layout, viewport and session library. The service owns live handover.
use super::{
    canvas::{DIM, MINT, PANEL, TEXT},
    navigation::Navigation,
};
use crate::{
    feed::{Phase, View},
    graph::Graph,
    session::{layout::Layout, store::Editor, *},
};
use eframe::egui::*;
use std::{path::PathBuf, time::Duration};

use super::files;
mod desk;
mod menu_strip;
mod operations;
mod preview;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Session,
    Settings,
    Views,
    Diagnostics,
    New,
    SaveAs,
    Switch,
    Rename,
    Discard,
    Import,
    Export,
    Recovery,
}

use super::managed::{Authority, State};
struct Writer {
    base: Session,
    local: Option<Editor>,
    remote: Option<(Authority, String)>,
    conflict: bool,
}
struct Document {
    name: String,
    editor: Writer,
    layout: Layout,
    synced: Option<(u64, u64, bool)>,
    edit: u64,
    restore: bool,
    last: Option<CameraView>,
    deadline: Option<f64>,
}
impl Document {
    fn new(name: String, editor: Editor, restore: bool) -> Self {
        Self::from_writer(
            name,
            Writer {
                base: editor.base.clone(),
                local: Some(editor),
                remote: None,
                conflict: false,
            },
            restore,
        )
    }
    fn from_writer(name: String, editor: Writer, restore: bool) -> Self {
        let layout = Layout::new(editor.base.clone());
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
    fn dirty(&self) -> bool {
        self.layout.changed(&self.editor.base)
    }
    fn save(&mut self, nav: &Navigation) -> Result<()> {
        if !self.dirty() {
            return Ok(());
        }
        self.layout.capture(&nav.ws)?;
        if let Some(local) = &mut self.editor.local {
            local.save(&self.layout.draft)?;
            self.editor.base = local.base.clone();
        } else {
            if self.editor.conflict {
                return Err("Layout changed elsewhere · discard local changes to reload".into());
            }
            let (authority, token) = self.editor.remote.as_ref().ok_or(
                "Layout changed elsewhere or disconnected · review and discard or reconnect",
            )?;
            let rack = nav.patch.rack_state().is_some();
            // The service validates this as layout-only even on a rack session.
            let rev = authority.save(&self.layout.draft, token.clone(), rack)?;
            self.editor.base = self.layout.draft.clone();
            self.editor.base.revision = rev;
        }
        self.layout.draft = self.editor.base.clone();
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
    path: PathBuf,
    data: Session,
}
#[derive(Default)]
pub struct Library {
    active: Option<Document>,
    desk: desk::Desk,
    attached: bool,
    page: Option<Page>,
    browser: Option<files::Browser>,
    last_folder: Option<PathBuf>,
    closing: bool,
    camera_failed: bool,
    name: String,
    bookmark: String,
    file: String,
    focus_field: bool,
    preview: Option<Preview>,
    remap: Option<(String, Option<Selector>, u64)>,
    pub(super) interface: store::Interface,
    message: String,
    old_size: Option<[f32; 2]>,
}
impl Library {
    pub fn show_video(&self) -> bool {
        self.interface.show_video_nodes
    }
    pub fn reconnect(&mut self) {
        if let Some(d) = &mut self.active {
            d.synced = None;
        }
    }
    pub fn offline(&mut self) {
        if let Some(d) = &mut self.active {
            d.editor.remote = None;
        }
    }
    pub fn observe(&mut self, a: &Authority, state: &State, ws: &mut crate::workspace::Workspace) {
        self.attached = true;
        let remote = Some((a.clone(), state.token()));
        let next = state.doc.as_ref();
        if let Some(d) = &mut self.active {
            let old = &d.editor.base;
            if old.uuid == next.uuid && old.revision > next.revision {
                return;
            }
            if d.editor.conflict
                || old.uuid != next.uuid
                || old.layouts() != next.layouts()
                || old.placements != next.placements
                || old.bookmarks != next.bookmarks
            {
                if d.dirty() {
                    d.editor.conflict = true;
                    d.editor.remote = remote;
                    self.message="Layout changed in another client. Save blocked. Discard local edits to reload.".into();
                    d.editor.base = next.clone();
                    self.page = Some(Page::Session);
                    return;
                }
                d.editor.conflict = false;
                d.layout.discard(next, ws);
                d.synced = None;
            } else {
                // A routing edit can introduce a selector already positioned
                // in the unsaved local layout. Adopt its durable key only.
                let draft = &mut d.layout.draft;
                draft.revision = next.revision;
                draft.schema = next.schema;
                draft.routes = next.routes.clone();
                draft.racks.clone_from(&next.racks);
                draft.chains.clone_from(&next.chains);
                draft.nodes.retain(|n| {
                    !matches!(n.selector, Selector::Rack { .. })
                        || next.nodes.iter().any(|b| b.selector == n.selector)
                });
                for n in &next.nodes {
                    if let Some(local) = draft.nodes.iter_mut().find(|m| m.selector == n.selector) {
                        local.key.clone_from(&n.key)
                    } else if matches!(n.selector, Selector::Rack { .. })
                        || next
                            .routes
                            .iter()
                            .any(|r| r.output.node == n.key || r.input.node == n.key)
                    {
                        let mut n = n.clone();
                        n.position = None;
                        draft.nodes.push(n);
                    }
                }
            }
            d.editor.base = next.clone();
            d.editor.remote = remote;
        } else {
            self.active = Some(Document::from_writer(
                a.name.clone(),
                Writer {
                    base: next.clone(),
                    local: None,
                    remote,
                    conflict: false,
                },
                true,
            ));
        }
    }
    pub fn start(name: Option<String>) -> Result<Self> {
        // Invalid preferences must not prevent attaching to the live studio.
        // Settings reloads the file and shows any error before allowing edits.
        let mut lib = Self {
            interface: store::Interface::load().unwrap_or_default(),
            ..Self::default()
        };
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
        if self.desk.pending.is_some() && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            return true;
        }
        if ctx.input(|i| i.viewport().close_requested())
            && let Some(doc) = &mut self.active
        {
            if !self.camera_failed
                && let Err(e) = doc.flush()
            {
                self.camera_failed = true;
                self.closing = true;
                self.message = e;
                self.page = Some(Page::Session);
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                return true;
            }
            if doc.dirty() {
                self.browser = None;
                self.page = Some(Page::Session);
                self.closing = true;
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                return true;
            }
        }
        false
    }
    pub fn sync(&mut self, view: &View, nav: &mut Navigation, g: &Graph) {
        let Some(doc) = &mut self.active else { return };
        let size = nav.size;
        let version = (
            view.generation,
            view.revision,
            self.interface.show_video_nodes,
        );
        if doc.synced != Some(version) {
            let first = doc
                .synced
                .is_none_or(|(generation, _, _)| generation != view.generation);
            if first && doc.restore {
                nav.ws = Default::default();
            }
            doc.layout
                .reconcile_indexed(g, &mut nav.ws, size, nav.patch.rack_index(g));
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
                if !doc.restore
                    && let Err(e) = doc.layout.capture_initial(&nav.ws)
                {
                    self.message = e;
                    self.page = Some(Page::Session);
                }
                doc.restore = true;
                doc.edit = nav.ws.edit;
            }
            self.remap = None;
            doc.synced = Some(version);
        }
        if let Some(old) = self.old_size
            && nav.manual_camera
            && old != [nav.viewport.x, nav.viewport.y]
            && let Some(last) = doc.last
        {
            nav.ws.camera = last.restore(size);
        }
        self.old_size = Some([nav.viewport.x, nav.viewport.y]);
    }
    pub fn track(&mut self, ctx: &Context, nav: &Navigation) {
        let Some(doc) = &mut self.active else { return };
        if doc.synced.is_none() || nav.ws.dragging() {
            return;
        }
        if doc.edit != nav.ws.edit {
            doc.edit = nav.ws.edit;
            if let Err(e) = doc
                .layout
                .capture(&nav.ws)
                .and_then(|_| nav.defs.capture(&mut doc.layout.draft))
            {
                self.message = e;
                self.page = Some(Page::Session);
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
                    self.page = Some(Page::Session);
                }
            } else {
                ctx.request_repaint_after(Duration::from_secs_f64(deadline - now));
            }
        }
    }
    fn activate(&mut self, nav: &mut Navigation, name: String, editor: Editor, restore: bool) {
        self.active = Some(Document::new(name, editor, restore));
        self.dismiss();
        self.remap = None;
        self.old_size = None;
        nav.reset_session(restore);
        self.bookmark.clear();
    }

    fn details(&mut self, ui: &mut Ui, nav: &mut Navigation, v: &View, g: &Graph) -> Result<()> {
        ui.label(format!(
            "PipeWire connection {} · revision {}",
            v.generation, v.revision
        ));
        let Some(doc) = self.active.as_mut() else {
            return Ok(());
        };
        ui.label(format!(
            "{} · revision {} · {}",
            doc.name, doc.editor.base.revision, doc.editor.base.uuid
        ));
        if store::load(&store::session_path(&doc.name)?).as_ref() != Ok(&doc.editor.base) {
            self.remap = None;
            return Err(
                "Session changed or unreadable on disk · preview expired, reopen to verify".into(),
            );
        }
        ui.separator();
        ui.colored_label(MINT, "Restore preview   /   No link changes");
        let index = nav.patch.rack_index(g);
        if let Some(state) = nav.patch.rack_state() {
            let layout = doc.layout.draft.layouts();
            let matched = layout.keys().filter(|s| index.unique(s).is_ok()).count();
            ui.label(format!("Layout {matched}/{} matched · {} saved routes. Review routing separately in Routes.",layout.len(),state.doc.routes.len()));
        } else {
            for line in resolve::preview(&doc.layout.draft, g, &nav.patch.status.owned) {
                ui.label(line);
            }
        }
        ui.collapsing("Review live identities and positions", |ui| {
            let mut entries: Vec<_> = index.eligible().collect();
            entries.sort_by_key(|(_, k)| k.id);
            for (s, k) in entries {
                let [x, y] = nav.ws.positions[&k];
                ui.label(format!("#{}   {x:.1}, {y:.1}   {s:?}", k.id));
            }
        });
        ui.label(format!(
            "{} peripheral positions in this layout",
            doc.layout.draft.placements.len()
        ));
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

    pub fn visible(&self) -> bool {
        self.page.is_some()
    }
    fn exclusive(&self) -> bool {
        self.closing
            || !self.desk.trash.is_empty()
            || self.desk.pending.is_some()
            || self.page.is_some_and(|p| {
                !matches!(
                    p,
                    Page::Session | Page::Settings | Page::Views | Page::Diagnostics
                )
            })
    }
    fn dismiss(&mut self) {
        self.desk.trash.clear();
        self.desk.saved = None;
        self.page = None;
        self.closing = false;
        self.camera_failed = false;
        self.preview = None;
        self.browser = None;
        self.remap = None;
        self.message.clear();
    }
    fn begin(&mut self, page: Page) {
        self.dismiss();
        self.page = Some(page);
        if page == Page::Session {
            self.desk.refresh = true;
            self.desk.detail = false;
        }
        if matches!(page, Page::Export | Page::SaveAs) && self.desk.selected.is_none() {
            self.desk.selected = self
                .active
                .as_ref()
                .map(|d| (d.name.clone(), d.editor.base.clone()));
        }
        self.focus_field = true;
        self.file.clear();
        self.name.clear();
        if page == Page::Settings {
            match store::Interface::load() {
                Ok(settings) => self.interface = settings,
                Err(e) => self.message = e,
            }
        }
        if matches!(page, Page::Import | Page::Export) {
            let export = page == Page::Export;
            let folder = self
                .last_folder
                .clone()
                .filter(|p| p.is_dir())
                .unwrap_or_else(files::home);
            if export && let Some((name, _)) = &self.desk.selected {
                self.file = folder.join(format!("{name}.json")).display().to_string();
            }
            let initial = if export {
                self.file.clone()
            } else {
                format!("{}/", folder.display())
            };
            match files::Browser::session(&initial, export) {
                Ok(browser) => self.browser = Some(browser),
                Err(e) => self.message = e,
            }
        }
    }
    pub fn sessions(&mut self) {
        self.begin(Page::Session);
    }
    #[cfg(feature = "gui-qa")]
    pub fn state(&self) -> serde_json::Value {
        serde_json::json!({"name":self.active.as_ref().map(|d|&d.name),"dirty":self.dirty(),"visible":self.visible(),"exclusive":self.exclusive(),"message":self.message,"candidate":self.name,"file":self.file})
    }
    fn dirty(&self) -> bool {
        self.active.as_ref().is_some_and(Document::dirty)
    }
    fn save(&mut self, nav: &Navigation) {
        if let Some(d) = &mut self.active {
            self.message.clear();
            if let Err(e) = d.save(nav) {
                self.sessions();
                self.message = e;
            } else if self
                .desk
                .selected
                .as_ref()
                .is_some_and(|(name, _)| name == &d.name)
            {
                self.desk.selected = Some((d.name.clone(), d.editor.base.clone()));
            }
        }
    }
    pub fn blocks_input(&self, ui: &Ui) -> bool {
        self.exclusive()
            || (self.visible() || Popup::is_any_open(ui.ctx()))
                && (ui.ctx().egui_wants_keyboard_input()
                    || ui
                        .input(|i| i.pointer.hover_pos())
                        .and_then(|p| ui.ctx().layer_id_at(p))
                        .is_some_and(|id| id != ui.layer_id()))
    }
    pub fn footer(&mut self, ui: &mut Ui, bottom: Rect, nav: &mut Navigation, live: bool) -> f32 {
        let available = live && !nav.patch.busy() && nav.idle() && !self.exclusive();
        let title = self.active.as_ref().map_or_else(
            || "Sessions".into(),
            |d| {
                format!(
                    "{}   ·   {}",
                    d.name,
                    if d.dirty() {
                        "Unsaved changes"
                    } else {
                        "Saved"
                    }
                )
            },
        );
        let rect = Rect::from_center_size(
            pos2(bottom.left() + 94., bottom.center().y),
            vec2(188., 27.),
        );
        let button = ui
            .put(
                rect,
                Button::new(RichText::new(title).color(MINT)).truncate(),
            )
            .on_hover_text(
                "Alt  Toggle menus    Ctrl+N  New    Ctrl+O  Open    Ctrl+S  Save layout",
            );
        if nav.patch.clicked(button, "sessions") && available {
            if self.page == Some(Page::Session) {
                self.dismiss()
            } else {
                self.sessions()
            }
        }
        if self.active.is_some() {
            let rect = Rect::from_center_size(
                pos2(rect.right() + 8. + 38., bottom.center().y),
                vec2(76., 27.),
            );
            if nav
                .patch
                .clicked(ui.put(rect, Button::new("Views")), "views")
                && available
            {
                if self.page == Some(Page::Views) {
                    self.dismiss()
                } else {
                    self.begin(Page::Views);
                }
            }
            return rect.right();
        }
        rect.right()
    }
    pub fn show(&mut self, ctx: &Context, nav: &mut Navigation, v: &View) {
        let Some(page) = self.page else { return };
        if self.closing && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.dismiss();
            return;
        }

        let title = if self.closing {
            "Unsaved layout"
        } else {
            match page {
                Page::Session => "Sessions",
                Page::Settings => "Preferences",
                Page::Views => "Named views",
                Page::Diagnostics => "Session diagnostics",
                Page::Discard => "Discard layout changes",
                Page::Switch => "Switch session",
                Page::Rename => "Rename session",
                Page::New => "New session",
                Page::SaveAs => "Duplicate session",
                Page::Import => "Import session",
                Page::Export => "Export saved session",
                Page::Recovery => "Restore previous save as copy",
            }
        };
        let mut open = true;
        let closing = self.closing;
        let mut body = |ui: &mut Ui| {
            if !closing {
                ui.set_min_size(ui.available_size());
            }
            ui.visuals_mut().override_text_color = Some(TEXT);
            ui.spacing_mut().button_padding = vec2(9., 5.);
            ui.spacing_mut().item_spacing = vec2(8., 7.);
            if !self.message.is_empty() {
                ui.colored_label(Color32::LIGHT_YELLOW, &self.message);
            }
            if (self.desk.pending.is_some() || self.desk.waiting.is_some()) && !self.closing {
                ui.spinner();
                ui.label("Waiting for confirmation…");
                return;
            }
            if self.exclusive()
                && self.desk.trash.is_empty()
                && !self.closing
                && !matches!(page, Page::Switch | Page::Rename | Page::Discard)
                && ui.button("‹ Sessions").clicked()
            {
                self.sessions();
                return;
            }
            let result = if page == Page::Session || self.closing {
                self.contents(ui, nav, v)
            } else {
                ScrollArea::vertical()
                    .id_salt(title)
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.contents(ui, nav, v))
                    .inner
            };
            if let Err(e) = result
                && self.message != e
            {
                self.message = e;
                ctx.request_repaint();
            }
        };
        let frame = Frame::new()
            .inner_margin(14.)
            .corner_radius(7.)
            .stroke(Stroke::new(1., DIM.gamma_multiply(0.5)))
            .fill(PANEL);
        if closing {
            Modal::new(Id::unique(title)).frame(frame).show(ctx, |ui| {
                ui.set_width(430.);
                ui.heading(title);
                body(ui);
            });
        } else {
            let large = !matches!(page, Page::Settings | Page::Diagnostics | Page::Views);
            Window::new(title)
                .id(Id::unique(("sessions", large)))
                .frame(frame)
                .collapsible(false)
                .resizable(true)
                .default_size(if large {
                    vec2(860., 510.)
                } else {
                    vec2(520., 360.)
                })
                .min_size(vec2(370., 280.))
                .open(&mut open)
                .show(ctx, body);
        }
        if !open {
            self.dismiss();
        } else if !closing && !self.desk.trash.is_empty() {
            self.confirm_trash(ctx);
        }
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
            ui.label("Save node positions and named views before closing?");
            ui.label(if self.attached {
                "Audio continues. Routing and processing changes are already saved."
            } else {
                "Temporary connections are handled separately."
            });
            let (save, discard, cancel) = ui
                .with_layout(eframe::egui::Layout::right_to_left(Align::Center), |ui| {
                    let save = nav.patch.clicked(ui.button("Save and close"), "save_exit");
                    let cancel = nav.patch.clicked(ui.button("Cancel"), "session_close");
                    let discard = nav
                        .patch
                        .clicked(ui.button("Discard and close"), "discard_exit");
                    (save, discard, cancel)
                })
                .inner;
            if cancel {
                self.dismiss();
                return Ok(());
            } else if save {
                doc.save(nav)?;
            } else if discard {
                doc.layout.discard(&doc.editor.base, &mut nav.ws);
                if let Some(g) = v.graph.as_deref() {
                    doc.layout
                        .reconcile_indexed(g, &mut nav.ws, nav.size, nav.patch.rack_index(g));
                }
            } else {
                return Ok(());
            }
            self.dismiss();
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            return Ok(());
        }
        if self.page == Some(Page::Settings) {
            ui.heading("Interface");
            ui.horizontal(|ui| -> Result<()> {
                ui.label("Interface scale");
                let zoom = ui.ctx().zoom_factor();
                for (label, next) in [
                    ("Smaller", zoom - 0.1),
                    ("100%", 1.),
                    ("Larger", zoom + 0.1),
                ] {
                    if ui.button(label).clicked() {
                        let scale = next.clamp(0.75, 2.);
                        let mut prefs = store::Interface::load()?;
                        prefs.scale = Some(scale);
                        prefs.save()?;
                        self.interface = prefs;
                        ui.ctx().set_zoom_factor(scale);
                    }
                }
                ui.label(format!("{:.0}%", 100. * zoom));
                Ok(())
            })
            .inner?;
            ui.heading("Graph visibility");
            let mut video = self.interface.show_video_nodes;
            let checkbox = ui.add_enabled(
                self.message.is_empty(),
                Checkbox::new(&mut video, "Show video-only nodes"),
            );
            if nav.patch.clicked(checkbox, "show_video") {
                let next = store::Interface {
                    show_video_nodes: video,
                    ..store::Interface::load()?
                };
                next.save()?;
                self.interface = next;
                ui.ctx().request_repaint();
            }
            ui.label("Hiding video leaves audio nodes and existing connections unchanged.");
            ui.separator();
            let mut enabled = !self.interface.pause_meters;
            if ui
                .add_enabled(
                    self.message.is_empty(),
                    Checkbox::new(&mut enabled, "Show enabled level meters"),
                )
                .changed()
            {
                let mut next = store::Interface::load()?;
                next.pause_meters = !enabled;
                next.save()?;
                self.interface = next;
                ui.ctx().request_repaint();
            }
            ui.label("Choose meters on individual cards. Switching this off stops monitoring and keeps your choices.");
            ui.separator();
            let mut hold = self.interface.hold_peaks;
            if ui
                .add_enabled(
                    self.message.is_empty(),
                    Checkbox::new(&mut hold, "Hold peaks until cleared"),
                )
                .changed()
            {
                let mut next = store::Interface::load()?;
                next.hold_peaks = hold;
                next.save()?;
                self.interface = next;
                ui.ctx().request_repaint();
            }
            ui.label(
                "Double-click a meter to clear its peaks. With this off, peak markers last 650 ms.",
            );
            ui.separator();
            ui.heading("Connections");
            let mut confirm = self.interface.confirm_external_disconnect;
            let checkbox = ui.add_enabled(
                self.message.is_empty(),
                Checkbox::new(
                    &mut confirm,
                    "Confirm before disconnecting external connections",
                ),
            );
            if nav.patch.clicked(checkbox, "confirm_external") {
                let next = store::Interface {
                    confirm_external_disconnect: confirm,
                    ..store::Interface::load()?
                };
                next.save()?;
                self.interface = next;
            }
            ui.label("In Edit mode, select wires and press Delete. This removes their saved rules too. Other applications may reconnect their wires.");
            ui.label("Applies to all sessions. Changes save immediately.");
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
        match self.page {
            Some(Page::Session) => self.menu(ui, nav, g),
            Some(Page::Diagnostics) => self.details(ui, nav, v, g),
            Some(Page::Views) => self.views(ui, nav),
            Some(page) => self.operation(ui, nav, v, g, page),
            None => Ok(()),
        }
    }
    fn views(&mut self, ui: &mut Ui, nav: &mut Navigation) -> Result<()> {
        let Some(doc) = self.active.as_mut() else {
            return Ok(());
        };
        let current = CameraView::capture(nav.ws.camera, nav.size);
        if doc.dirty() {
            ui.colored_label(
                Color32::LIGHT_YELLOW,
                "Unsaved draft · Ctrl+S saves positions and named views together.",
            );
        } else {
            ui.label("Recall changes only your camera. Ctrl+S saves positions and named views.");
        }
        let name = self.bookmark.trim();
        let valid =
            text(name).is_ok() && !doc.layout.draft.bookmarks.iter().any(|b| b.name == name);
        if !name.is_empty() && !valid {
            ui.label("Choose a unique view name.");
        }
        ui.horizontal(|ui| {
            nav.patch.clicked(
                ui.add(
                    TextEdit::singleline(&mut self.bookmark)
                        .desired_width(240.)
                        .hint_text("New name or rename to…"),
                ),
                "bookmark_name",
            );
            if action(ui, nav, "Add view", "bookmark", valid) {
                doc.layout.bookmark(&self.bookmark, current, false)?;
                self.bookmark.clear();
            }
            if action(ui, nav, "Save layout", "save_layout", doc.dirty()) {
                doc.save(nav)?;
            }
            Ok::<_, String>(())
        })
        .inner?;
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
                    if !doc.editor.base.bookmarks.contains(&b) {
                        ui.colored_label(Color32::LIGHT_YELLOW, "Draft");
                    }
                    if nav
                        .patch
                        .clicked(ui.button("Recall"), &format!("recall{i}"))
                    {
                        Some(Edit::Recall)
                    } else if action(ui, nav, "Rename", &format!("rename{i}"), valid) {
                        Some(Edit::Rename)
                    } else if action(
                        ui,
                        nav,
                        "Replace with current",
                        &format!("replace{i}"),
                        b.view != current,
                    ) {
                        Some(Edit::Replace)
                    } else if action(ui, nav, "Delete", &format!("delete_view{i}"), true) {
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
                    return Ok(());
                }
                Some(Edit::Rename) => {
                    doc.layout.rename(i, &self.bookmark)?;
                    self.bookmark.clear();
                }
                Some(Edit::Replace) => doc.layout.bookmark(&b.name, current, true)?,
                Some(Edit::Delete) => {
                    doc.layout.draft.bookmarks.remove(i);
                    break;
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn action(ui: &mut Ui, nav: &mut Navigation, label: &str, id: &str, enabled: bool) -> bool {
    nav.patch
        .clicked(ui.add_enabled(enabled, Button::new(label)), id)
}
