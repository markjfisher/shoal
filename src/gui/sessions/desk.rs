//! Selection is inert. Only an acknowledged service snapshot changes the workspace.
use super::preview::graph;
use super::*;
use std::{collections::BTreeSet, sync::mpsc};
use store::library as fileset;

#[derive(Default)]
pub(super) struct Desk {
    pub(super) selected: Option<(String, Session)>,
    pub(super) pending: Option<mpsc::Receiver<Result<Option<String>>>>,
    pub(super) refresh: bool,
    pub(super) detail: bool,
    expected: Option<String>,
    pub(super) saved: Option<std::time::Instant>,
    pub(super) fresh: bool,
    scaled: bool,
    strip: menu_strip::Strip,
    names: Vec<String>,
    startup: Option<PathBuf>,
    query: String,
    marked: BTreeSet<String>,
    pub(super) trash: Vec<(String, String, u64)>,
    pub(super) waiting: Option<(String, String, std::time::Instant)>,
}
impl Library {
    pub(in crate::gui) fn handover(&mut self, name: &str, next: &Session) -> bool {
        let Some(d) = &mut self.active else {
            return false;
        };
        if d.editor.base.uuid != next.uuid {
            self.active = None;
            self.old_size = None;
            self.dismiss();
            self.desk.selected = None;
            self.desk.marked.clear();
            return true;
        }
        if d.name != name {
            d.name = name.into();
            self.desk.refresh = true;
        }
        false
    }
    fn select(&mut self, name: &str) -> Result<()> {
        self.desk.selected = None;
        self.desk.fresh = false;
        let path = store::session_path(name)?;
        let doc = match store::load(&path) {
            Ok(doc) => doc,
            Err(e) if store::previous(&path).is_file() => {
                let path = store::previous(&path);
                let data = store::load(&path)?;
                self.begin(Page::Recovery);
                self.message =
                    format!("Could not open {name} · {e}. The previous save is available.");
                self.preview = Some(Preview { path, data });
                self.name = format!("{name}-recovered");
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        self.desk.selected = Some((name.into(), doc));
        Ok(())
    }
    pub(super) fn select_copy(&mut self, name: &str) -> Result<()> {
        self.sessions();
        self.desk.query.clear();
        self.select(name)?;
        self.desk.detail = true;
        Ok(())
    }
    pub(super) fn selected_dirty(&self) -> bool {
        self.dirty()
            && self.active.as_ref().is_some_and(|d| {
                self.desk
                    .selected
                    .as_ref()
                    .is_some_and(|(_, s)| s.uuid == d.editor.base.uuid)
            })
    }
    fn current(&self) -> String {
        self.active
            .as_ref()
            .map(|d| d.name.clone())
            .unwrap_or_default()
    }
    fn poll_library(&mut self, ctx: &Context) {
        if let Some(rx) = &self.desk.pending {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(100));
                    return;
                }
                r => {
                    self.desk.pending = None;
                    match r.unwrap_or_else(|_| Err("Operation interrupted".into())) {
                        Ok(Some(name)) => {
                            let id = self.desk.expected.take().unwrap();
                            self.desk.waiting = Some((name, id, std::time::Instant::now()));
                        }
                        Ok(None) => {
                            self.desk.marked.clear();
                            self.desk.selected = None;
                            if self.visible() {
                                self.sessions();
                            }
                        }
                        Err(e) => {
                            self.sessions();
                            self.message = e;
                        }
                    }
                }
            }
        }
        if let Some((name, id, start)) = &self.desk.waiting {
            if self
                .active
                .as_ref()
                .is_some_and(|d| d.name == *name && d.editor.base.uuid == *id)
            {
                let name = name.clone();
                self.desk.waiting = None;
                if self.visible() {
                    self.dismiss();
                }
                self.desk.query.clear();
                self.desk.refresh = true;
                self.desk.detail = false;
                self.desk.marked.clear();
                self.desk.selected = self.active.as_ref().map(|d| (name, d.editor.base.clone()));
            } else if start.elapsed() > Duration::from_secs(6) {
                self.desk.waiting = None;
                self.sessions();
                self.message =
                    "Waiting for the service to report the active session. Check Diagnostics."
                        .into();
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
    }
    pub(in crate::gui) fn menubar(&mut self, ui: &mut Ui, nav: &mut Navigation) -> f32 {
        if !std::mem::replace(&mut self.desk.scaled, true)
            && let Some(scale) = self.interface.scale
        {
            ui.ctx().set_zoom_factor(scale.clamp(0.75, 2.));
        }
        self.poll_library(ui.ctx());
        if self.visible()
            && self.desk.trash.is_empty()
            && !self.closing
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.dismiss();
        }
        let ready = !self.exclusive() && !nav.patch.busy() && self.desk.waiting.is_none();
        let mut page = None;
        let mut save = false;
        let mut discard = false;
        let active = self.active.is_some();
        if ready && !ui.ctx().egui_wants_keyboard_input() {
            for (key, p) in [
                (Key::N, Page::New),
                (Key::O, Page::Session),
                (Key::I, Page::Import),
                (Key::E, Page::Export),
            ] {
                if (active || p != Page::Export)
                    && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, key))
                {
                    page = Some(p);
                }
            }
            save = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S));
        }
        let dirty = self.dirty();
        let height = self.desk.strip.show(ui, |ui| {
            if !ready {
                ui.disable();
            }
            ui.menu_button("Session", |ui| {
                for (title, p) in [
                    ("Sessions…      Ctrl+O", Page::Session),
                    ("New session…      Ctrl+N", Page::New),
                    ("Duplicate…", Page::SaveAs),
                    ("Import…      Ctrl+I", Page::Import),
                    ("Export saved session…      Ctrl+E", Page::Export),
                ] {
                    if ui
                        .add_enabled(
                            active || !matches!(p, Page::Export | Page::SaveAs),
                            Button::new(title),
                        )
                        .clicked()
                    {
                        page = Some(p);
                        ui.close();
                    }
                }
                ui.separator();
                if ui
                    .add_enabled(dirty, Button::new("Save layout      Ctrl+S"))
                    .clicked()
                {
                    save = true;
                    ui.close();
                }
                if ui
                    .add_enabled(dirty, Button::new("Discard layout changes…"))
                    .clicked()
                {
                    discard = true;
                    ui.close();
                }
            });
            ui.menu_button("View", |ui| {
                if ui
                    .add_enabled(active, Button::new("Named views…"))
                    .clicked()
                {
                    page = Some(Page::Views);
                    ui.close();
                }
                if ui.button("Inspector").clicked() {
                    nav.mixer = None;
                    nav.inspector = true;
                    ui.close();
                }
                if ui.button("Devices…").clicked() {
                    nav.inventory();
                    ui.close();
                }
                if ui.button("Performance…").clicked() {
                    nav.performance_panel(ui.ctx());
                    ui.close();
                }
            });
            ui.menu_button("Tools", |ui| {
                #[cfg(feature = "studio")]
                if ui.button("Rack library…").clicked() {
                    nav.patch.open_rack_library(None);
                    ui.close();
                }
                if ui.button("Diagnostics…").clicked() {
                    page = Some(Page::Diagnostics);
                    ui.close();
                }
                if let Some(a) = &mut nav.patch.managed
                    && ui.button("Service status and recovery…").clicked()
                {
                    nav.mixer = None;
                    a.open = true;
                    ui.close();
                }
            });
            ui.menu_button("Shoal", |ui| {
                if ui.button("Preferences…").clicked() {
                    page = Some(Page::Settings);
                    ui.close();
                }
                if ui.button("Close window").clicked() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                    ui.close();
                }
            });
            if self.desk.pending.is_some() || self.desk.waiting.is_some() {
                ui.spinner();
                ui.label("Updating sessions…");
            } else if dirty && ui.button("Save layout").clicked() {
                save = true;
            }
        });
        if let Some(p) = page {
            self.desk.fresh = false;
            self.desk.selected = None;
            self.begin(p);
        }
        if save {
            self.save(nav);
        }
        if discard {
            self.begin(Page::Discard);
        }
        height
    }
    fn request(&mut self, ui: &Ui, op: &str, name: String, id: &str, rev: u64) -> Result<()> {
        let doc = self.active.as_mut().ok_or("No running session")?;
        doc.flush()?;
        let (a, token) = doc.editor.remote.as_ref().ok_or("Service disconnected")?;
        let mut msg = a.message(
            op,
            Some(serde_json::to_string(&(&name, id, rev)).unwrap()),
            Some(token.clone()),
            false,
        );
        msg.edit = true;
        self.desk.expected = Some(id.into());
        self.submit(ui.ctx(), move || Authority::call(msg).map(|_| Some(name)));
        Ok(())
    }
    fn submit(
        &mut self,
        ctx: &Context,
        work: impl FnOnce() -> Result<Option<String>> + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        self.desk.pending = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
    }
    pub(super) fn switch(&mut self, ui: &Ui, nav: &mut Navigation) -> Result<()> {
        let (name, s) = self.desk.selected.as_ref().ok_or("Select a session")?;
        let path = store::session_path(name)?;
        if store::load(&path)? != *s {
            return Err("Saved revision changed. Refresh the library.".into());
        }
        if self.attached {
            return self.request(
                ui,
                "session-switch",
                name.clone(),
                &s.uuid.clone(),
                s.revision,
            );
        }
        let editor = Editor::open(path, s.clone())?;
        if let Some(d) = &mut self.active {
            d.flush()?;
        }
        self.activate(nav, name.clone(), editor, !self.desk.fresh);
        Ok(())
    }
    pub(super) fn review(
        &mut self,
        ui: &mut Ui,
        nav: &mut Navigation,
        g: &Graph,
        page: Page,
    ) -> Result<()> {
        if let Some(t) = self.desk.saved
            && page == Page::Switch
        {
            if nav.patch.rack_state().is_some_and(|s| {
                self.active
                    .as_ref()
                    .is_some_and(|d| d.editor.base.revision == s.doc.revision)
            }) {
                self.desk.saved = None;
                return self.switch(ui, nav);
            }
            if t.elapsed() > Duration::from_secs(6) {
                self.desk.saved = None;
                return Err(
                    "Could not confirm the saved revision. Review the current session.".into(),
                );
            }
            ui.ctx().request_repaint_after(Duration::from_millis(100));
            ui.label("Confirming saved layout…");
            return Ok(());
        }
        if page == Page::Discard {
            ui.label(
                "Restore saved positions and named views? Routing and processing are unchanged.",
            );
            if ui.button("Discard layout changes").clicked() {
                let d = self.active.as_mut().ok_or("Session closed")?;
                d.editor.conflict = false;
                d.layout.discard(&d.editor.base, &mut nav.ws);
                d.layout
                    .reconcile_indexed(g, &mut nav.ws, nav.size, nav.patch.rack_index(g));
                self.dismiss();
            }
        } else if page == Page::Rename {
            self.name_field(ui, nav);
            let (old, s) = self.desk.selected.as_ref().ok_or("Select a session")?;
            ui.label(format!(
                "Rename {old} and its previous save. Startup and meter choices follow the session."
            ));
            if ui.button("Rename").clicked() {
                let name = self.name.trim().to_owned();
                if self.current() == *old && self.attached {
                    return self.request(ui, "session-rename", name, &s.uuid.clone(), s.revision);
                }
                if self.current() == *old {
                    let d = self.active.as_mut().unwrap();
                    d.editor.local.as_mut().unwrap().rename(&name, |_| Ok(()))?;
                    d.name = name.clone();
                } else {
                    fileset::checked(old, &s.uuid, s.revision)?.rename(&name, |_| Ok(()))?;
                }
                self.select_copy(&name)?;
            }
        } else {
            let (name, s) = self.desk.selected.as_ref().ok_or("Select a session")?;
            let old = self.current();
            ui.heading(if old.is_empty() {
                format!("Open {name}?")
            } else {
                format!("Switch from {old} to {name}?")
            });
            if self.attached {
                ui.label("Audio may be interrupted. The current racks and saved connections will be replaced. Shared devices and startup selection stay unchanged.");
            }
            if let Some(d) = &self.active {
                ui.label(format!("Leaving {old} · {}", summary(&d.editor.base)));
            }
            ui.label(format!("Loading {name} · {}", summary(s)));
            if self.attached {
                let paused = s.routes.iter().filter(|r| r.paused.is_some()).count();
                if paused > 0 {
                    ui.label(format!("Paused routes stay paused · {paused}"));
                }
                if s.chains.iter().flatten().next().is_some() {
                    ui.label("Shoal will check the processors before closing the current racks.");
                }
            }
            let index = nav.patch.rack_index(g.routing());
            let missing = s
                .nodes
                .iter()
                .filter(|n| {
                    !matches!(n.selector, Selector::Rack { .. })
                        && index.unique(&n.selector).is_err()
                })
                .count();
            if missing > 0 {
                ui.colored_label(
                    Color32::LIGHT_RED,
                    format!("{missing} endpoints unavailable or ambiguous. Their routes may wait."),
                );
            }
            if self.attached && s.schema < 3 {
                ui.label("This is a legacy layout. Upgrade a copy to a studio before switching.");
                return Ok(());
            }
            if self.attached && !nav.patch.enabled {
                if ui.button("Enable editing").clicked() {
                    nav.patch.enabled = true;
                }
                return Ok(());
            }
            if self.dirty() {
                ui.colored_label(
                    Color32::LIGHT_YELLOW,
                    format!("{old} has unsaved positions or named views."),
                );
                if ui.button("Save layout and switch").clicked() {
                    self.active.as_mut().unwrap().save(nav)?;
                    if self.attached {
                        self.desk.saved = Some(std::time::Instant::now());
                        ui.ctx().request_repaint();
                        return Ok(());
                    }
                    return self.switch(ui, nav);
                }
                if ui.button("Discard layout changes and switch").clicked() {
                    return self.switch(ui, nav);
                }
            } else if ui.button(format!("Switch to {name}")).clicked() {
                return self.switch(ui, nav);
            }
        }
        if ui.button("Cancel").clicked() {
            self.sessions();
        }
        Ok(())
    }
    fn start_trash(&mut self, names: Vec<String>) -> Result<()> {
        self.desk.trash = names
            .into_iter()
            .map(|name| {
                let s = store::load(&store::session_path(&name)?)?;
                Ok((name, s.uuid, s.revision))
            })
            .collect::<Result<_>>()?;
        self.message.clear();
        Ok(())
    }
    pub(super) fn confirm_trash(&mut self, ctx: &Context) {
        let warning = Color32::from_rgb(255, 186, 94);
        let frame = Frame::new()
            .fill(PANEL)
            .inner_margin(20.)
            .corner_radius(10.)
            .stroke(Stroke::new(1., warning.gamma_multiply(0.65)));
        let modal = Modal::new(Id::unique("confirm-session-trash"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 70.).clamp(230., 410.));
                ui.spacing_mut().item_spacing = vec2(12., 9.);
                ui.horizontal_top(|ui| {
                    // Draw the icon directly so it works with the bundled fonts.
                    let (rect, _) = ui.allocate_exact_size(vec2(28., 26.), Sense::hover());
                    let p = ui.painter_at(rect);
                    p.add(Shape::convex_polygon(
                        vec![rect.center_top(), rect.right_bottom(), rect.left_bottom()],
                        warning,
                        Stroke::NONE,
                    ));
                    let c = rect.center();
                    p.line_segment(
                        [c - vec2(0., 5.), c + vec2(0., 3.)],
                        Stroke::new(2.5, PANEL),
                    );
                    p.circle_filled(c + vec2(0., 7.5), 1.5, PANEL);
                    ui.vertical(|ui| {
                        let title = match self.desk.trash.as_slice() {
                            [(name, _, _)] => format!("Move “{name}” to Trash?"),
                            rows => format!("Move {} selected sessions to Trash?", rows.len()),
                        };
                        ui.add(
                            Label::new(RichText::new(title).size(18.).strong().color(TEXT)).wrap(),
                        );
                        let detail = concat!(
                            "Previous saves will also move to Trash. ",
                            "Shared devices, presets and exports stay in place."
                        );
                        ui.label(RichText::new(detail).size(13.).color(DIM));
                    });
                });
                ui.add_space(4.);
                ui.spacing_mut().button_padding = vec2(13., 7.);
                ui.with_layout(eframe::egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Cancel").clicked() {
                        ui.close();
                    }
                    ui.add(
                        Button::new(RichText::new("Move to Trash").strong().color(PANEL))
                            .fill(warning),
                    )
                    .clicked()
                })
                .inner
            });
        if modal.inner {
            let rows = std::mem::take(&mut self.desk.trash);
            self.submit(ctx, move || fileset::trash(&rows).map(|_| None));
        } else if modal.should_close() {
            self.desk.trash.clear();
        }
    }
    pub(super) fn menu(&mut self, ui: &mut Ui, nav: &mut Navigation, g: &Graph) -> Result<()> {
        let active = self.current();
        if std::mem::take(&mut self.desk.refresh) {
            self.desk.names = store::names()?;
            if !active.is_empty() && !self.desk.names.contains(&active) {
                self.desk.names.push(active.clone());
            }
            self.desk.startup = fileset::startup()?;
            self.desk.marked.clear();
            let name = self
                .desk
                .selected
                .as_ref()
                .map(|p| p.0.clone())
                .unwrap_or_else(|| active.clone());
            self.desk.names.sort();
            if self.desk.names.contains(&name) {
                self.select(&name)?;
            } else if let Some(first) = self.desk.names.first().cloned() {
                self.select(&first)?;
            } else {
                self.desk.selected = None;
            }
        }
        let compact = ui.available_width() < 650.;
        let show_list = !compact || !self.desk.detail;
        let width = ui.available_width();
        let pane = if compact {
            width
        } else {
            (width * 0.36).clamp(238., 420.)
        };
        ui.horizontal_wrapped(|ui| {
            if !show_list && ui.button("‹ All sessions").clicked() {
                self.desk.detail = false;
            }
            if ui.button("New session…").clicked() {
                self.begin(Page::New);
            }
            if ui.button("Import…").clicked() {
                self.begin(Page::Import);
            }
            if ui.button("Refresh").clicked() {
                self.desk.refresh = true;
            }
            if show_list {
                ui.add(
                    TextEdit::singleline(&mut self.desk.query)
                        .hint_text("Find a session")
                        .desired_width(155.),
                );
            }
        });
        ui.separator();
        let h = (ui.available_height() - 48.).max(135.);
        let rect = ui.allocate_space(vec2(width, h)).1;
        if show_list {
            let mut list = ui
                .new_child(UiBuilder::new().max_rect(Rect::from_min_size(rect.min, vec2(pane, h))));
            list.strong("Sessions");
            list.spacing_mut().interact_size.y = 26.;
            list.spacing_mut().button_padding.y = 3.;
            list.spacing_mut().item_spacing.y = 2.;
            let q = self.desk.query.to_lowercase();
            let mut pick = None;
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .id_salt("library")
                .show(&mut list, |ui| {
                    let mut count = 0;
                    for name in &self.desk.names {
                        if !name.to_lowercase().contains(&q) {
                            continue;
                        }
                        count += 1;
                        let running = *name == active;
                        let startup = self.desk.startup.is_some()
                            && store::session_path(name).ok() == self.desk.startup;
                        let mut checked = self.desk.marked.contains(name);
                        let selected = self.desk.selected.as_ref().is_some_and(|p| p.0 == *name);
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(
                                    !running && !startup,
                                    Checkbox::without_text(&mut checked),
                                )
                                .on_hover_text("Select for Trash")
                                .changed()
                            {
                                if checked {
                                    self.desk.marked.insert(name.clone());
                                } else {
                                    self.desk.marked.remove(name);
                                }
                            }
                            let status = match (running, startup) {
                                (true, true) => "Running · Startup",
                                (true, false) => "Running",
                                (false, true) => "Startup",
                                _ => "",
                            };
                            let b = Button::selectable(selected, name)
                                .truncate()
                                .right_text(RichText::new(status).small().color(MINT))
                                .min_size(vec2(ui.available_width(), ui.spacing().interact_size.y));
                            if ui.add(b).on_hover_text(name).clicked() {
                                pick = Some(name.clone());
                            }
                        });
                    }
                    if count == 0 {
                        ui.label("No matching sessions");
                    }
                });
            if let Some(name) = pick {
                self.message.clear();
                self.select(&name)?;
                self.desk.detail = true;
            }
        }
        if !show_list || !compact {
            let mut r = rect;
            if !compact {
                r.min.x += pane + 16.;
            }
            let mut right = ui.new_child(UiBuilder::new().max_rect(r));
            ScrollArea::vertical()
                .id_salt("saved")
                .auto_shrink([false, false])
                .show(&mut right, |ui| self.selection(ui, nav, g, h))
                .inner?;
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| -> Result<()> {
            if !self.desk.marked.is_empty() {
                if ui
                    .button(format!("Move {} to Trash…", self.desk.marked.len()))
                    .clicked()
                {
                    self.start_trash(self.desk.marked.iter().cloned().collect())?;
                }
                if ui.button("Clear selection").clicked() {
                    self.desk.marked.clear();
                }
            } else if let Some((name, _)) = &self.desk.selected
                && (!compact || !show_list)
            {
                if name == &active {
                    if ui.button("Return to graph").clicked() {
                        self.dismiss();
                    }
                } else if self.attached && !nav.patch.enabled {
                    if ui.button("Enable editing to switch").clicked() {
                        nav.patch.enabled = true;
                    }
                } else if ui
                    .add(Button::new(format!("Switch to {name}…")).truncate())
                    .clicked()
                {
                    self.begin(Page::Switch);
                }
            }
            if !active.is_empty() {
                ui.colored_label(MINT, format!("Running · {active}"));
            }
            if self.dirty() {
                ui.label("Unsaved layout");
            }
            Ok(())
        })
        .inner
    }
    fn selection(&mut self, ui: &mut Ui, nav: &mut Navigation, g: &Graph, h: f32) -> Result<()> {
        let Some((name, s)) = &self.desk.selected else {
            ui.label("Select a session to see its saved graph.");
            return Ok(());
        };
        ui.add(Label::new(RichText::new(name).heading()).truncate())
            .on_hover_text(name);
        ui.label(summary(s));
        if self.selected_dirty() {
            ui.small("Preview uses saved positions and named views.");
        }
        let actions_top = ui.cursor().top();
        ui.horizontal_wrapped(|ui| -> Result<()> {
            let Some((name, _)) = &self.desk.selected else {
                return Ok(());
            };
            if ui.button("Duplicate…").clicked() {
                self.begin(Page::SaveAs);
                return Ok(());
            }
            if ui.button("Export…").clicked() {
                self.begin(Page::Export);
                return Ok(());
            }
            let name = name.clone();
            let path = store::session_path(&name)?;
            let startup = Some(&path) == self.desk.startup.as_ref();
            let running = self.current() == name;
            if running
                && self.attached
                && !nav.patch.enabled
                && ui.button("Enable editing").clicked()
            {
                nav.patch.enabled = true;
            }
            if ui
                .add_enabled(
                    !running || !self.attached || nav.patch.enabled,
                    Button::new("Rename…"),
                )
                .clicked()
            {
                self.begin(Page::Rename);
                self.name = name.clone();
            }
            if ui
                .add_enabled(!startup, Button::new("Use at startup"))
                .clicked()
            {
                fileset::use_at_startup(&name, &self.desk.selected.as_ref().unwrap().1)?;
                self.desk.startup = Some(path.clone());
            }
            let prev = store::previous(&path);
            if ui
                .add_enabled(prev.is_file(), Button::new("Restore previous…"))
                .on_hover_text("Restore the previous save as an independent copy")
                .clicked()
            {
                let data = store::load(&prev)?;
                self.begin(Page::Recovery);
                self.preview = Some(Preview { path: prev, data });
                self.name = format!("{name}-recovered");
            }
            if ui
                .add_enabled(
                    !startup && !running && self.desk.marked.is_empty(),
                    Button::new("Move to Trash…"),
                )
                .clicked()
            {
                self.start_trash(vec![name])?;
            }
            Ok(())
        })
        .inner?;
        let s = &self.desk.selected.as_ref().unwrap().1;
        ui.small(format!("Saved graph · revision {}", s.revision));
        let actions_height = ui.cursor().top() - actions_top;
        graph(ui, s, nav, g, (h - 118. - actions_height).max(105.));
        ui.collapsing("Details", |ui| {
            for line in resolve::preview(s, g, &nav.patch.status.owned) {
                ui.label(line);
            }
        });
        Ok(())
    }
}
fn summary(s: &Session) -> String {
    let count = |n, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    format!(
        "{}    ·    {}    ·    {}",
        count(s.racks.as_ref().map_or(0, Vec::len), "rack"),
        count(s.routes.len(), "route"),
        count(s.bookmarks.len(), "named view")
    )
}
