//! File workflows operate on a reviewed saved revision.
use super::*;
use std::path::Path;

fn suggested(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .take(100)
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}
fn destination(name: &str) -> Result<PathBuf> {
    let target = store::session_path(name)?;
    if target.try_exists().map_err(|e| e.to_string())? || store::previous(&target).exists() {
        return Err("Session name already in use · choose a different name".into());
    }
    Ok(target)
}

impl Library {
    fn choose_file(&mut self, ui: &mut Ui, nav: &mut Navigation, export: bool) -> Result<bool> {
        let mut submit = false;
        let mut changed = false;
        let mut selected = false;
        if let Some(browser) = &mut self.browser {
            let result = browser.poll(ui.ctx());
            if matches!(result, Ok(None)) {
                ui.label("Waiting for the desktop file chooser…");
                return Ok(false);
            }
            self.browser = None;
            self.focus_field = true;

            if let Some(file) = result?
                && !file.is_empty()
            {
                self.last_folder = Path::new(&file).parent().map(Path::to_owned);
                self.file = if export && Path::new(&file).extension().is_none() {
                    format!("{file}.json")
                } else {
                    file
                };
                selected = true;
                changed = true;
            }
        }
        ui.horizontal(|ui| {
            let field = ui.add(
                TextEdit::singleline(&mut self.file)
                    .desired_width((ui.available_width() - 106.).max(100.))
                    .hint_text("Absolute file path"),
            );
            if std::mem::take(&mut self.focus_field) {
                field.request_focus();
            }
            submit = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            changed |= field.changed();
            nav.patch.clicked(field, "path");
            if action(ui, nav, "Browse…", "browse", true) {
                self.browser = Some(files::Browser::session(&self.file, export)?);
                ui.ctx().request_repaint();
            }
            Ok::<_, String>(())
        })
        .inner?;
        if changed {
            self.message.clear();
            self.preview = None;
            if !export {
                self.name = suggested(Path::new(&self.file));
            }
        }
        if !export {
            submit |= selected;
            submit |= action(
                ui,
                nav,
                "Preview file",
                "preview_file",
                !self.file.is_empty(),
            );
        }
        Ok(submit && self.browser.is_none())
    }
    pub(super) fn name_field(&mut self, ui: &mut Ui, nav: &mut Navigation) {
        ui.horizontal(|ui| {
            ui.label("Session name");
            let field = ui.text_edit_singleline(&mut self.name);
            if std::mem::take(&mut self.focus_field) {
                field.request_focus();
            }
            if field.changed() {
                self.message.clear();
            }
            nav.patch.clicked(field, "session_name");
        });
    }
    fn export_saved(&mut self, ui: &mut Ui, nav: &mut Navigation) -> Result<()> {
        if self.selected_dirty() {
            ui.colored_label(
                Color32::LIGHT_YELLOW,
                "Unsaved changes will be excluded. Save layout first to include them.",
            );
        }
        let submit = self.choose_file(ui, nav, true)?;
        if self.browser.is_some() {
            return Ok(());
        }
        let (name, doc) = self.desk.selected.as_ref().ok_or("Select a session")?;
        let path = Path::new(&self.file);
        let problem = if !path.is_absolute() || !path.parent().is_some_and(Path::is_dir) {
            Some("Choose an existing folder and enter an absolute file path.")
        } else if path.try_exists().map_err(|e| e.to_string())? {
            Some("Destination exists · choose another filename.")
        } else {
            None
        };
        ui.label(format!(
            "Export {} · saved revision {}. Existing files are protected.",
            name, doc.revision
        ));
        if let Some(msg) = problem {
            ui.colored_label(Color32::LIGHT_YELLOW, msg);
        }
        if action(
            ui,
            nav,
            "Export saved copy",
            "export_saved",
            problem.is_none(),
        ) || submit && problem.is_none()
        {
            if store::load(&store::session_path(name)?)? != *doc {
                return Err("Session changed on disk · reopen to verify".into());
            }
            store::export(doc, path)?;
            let revision = doc.revision;
            self.sessions();
            self.message = format!("Exported saved revision {revision}");
        }
        Ok(())
    }
    pub(super) fn operation(
        &mut self,
        ui: &mut Ui,
        nav: &mut Navigation,
        _v: &View,
        g: &Graph,
        page: Page,
    ) -> Result<()> {
        match page {
            Page::Export => return self.export_saved(ui, nav),
            Page::Discard | Page::Switch | Page::Rename | Page::Trash => {
                return self.review(ui, nav, g, page);
            }
            Page::New => {
                ui.label("An empty session has no racks or routes. Switching can silence audio. Shared devices stay available.");
            }
            Page::Import => {
                if self.choose_file(ui, nav, false)? {
                    let path = PathBuf::from(&self.file);
                    if !path.is_absolute() {
                        return Err("Select an absolute path".into());
                    }
                    self.preview = Some(Preview {
                        data: store::load(&path)?,
                        path,
                    });
                }
                if self.preview.is_none() {
                    return Ok(());
                }
            }
            Page::SaveAs => {
                let (name, s) = self.desk.selected.as_ref().ok_or("Select a session")?;
                ui.label(format!(
                    "Copy {name} from saved revision {}. The copy has its own identity.",
                    s.revision
                ));
                if self.selected_dirty() {
                    ui.colored_label(Color32::LIGHT_YELLOW,"Unsaved positions and named views are excluded. Save layout first to include them.");
                }
            }
            Page::Recovery => {}
            _ => unreachable!(),
        }
        if let Some(p) = &self.preview {
            ui.label(format!(
                "{} · revision {}",
                p.path.display(),
                p.data.revision
            ));
            super::preview::graph(ui, &p.data, nav, g, 170.);
        }
        self.name_field(ui, nav);
        let name = self.name.trim().to_owned();
        let target = destination(&name);
        if !name.is_empty()
            && let Err(e) = &target
        {
            ui.colored_label(Color32::LIGHT_YELLOW, e);
        }
        let create = page == Page::New;
        let edit = !self.attached || nav.patch.enabled;
        if create && !edit && ui.button("Enable editing to switch").clicked() {
            nav.patch.enabled = true;
        }
        let switch = create
            && action(
                ui,
                nav,
                if self.dirty() {
                    "Create and review switch…"
                } else {
                    "Create and switch"
                },
                "create_switch",
                edit && target.is_ok(),
            );
        let label = match page {
            Page::New => "Create only",
            Page::Recovery => "Restore as copy",
            Page::Import => "Import copy",
            _ => "Duplicate",
        };
        if switch
            || action(
                ui,
                nav,
                label,
                if create { "create" } else { "save_copy" },
                target.is_ok(),
            )
        {
            let editor = if create {
                let mut doc = Session::new()?;
                if self.attached {
                    doc.schema = 3;
                    doc.racks = Some(vec![]);
                    doc.chains = Some(vec![]);
                }
                Editor::create(target?, doc)?
            } else if let Some(p) = &self.preview {
                store::import_open(&p.path, &name, &p.data)?
            } else {
                let (source, doc) = self.desk.selected.as_ref().ok_or("Select a session")?;
                store::import_open(&store::session_path(source)?, &name, doc)?
            };
            drop(editor);
            self.select_copy(&name)?;
            if switch {
                self.begin(Page::Switch);
                self.desk.fresh = true;
                if !self.dirty() {
                    self.switch(ui, nav)?;
                }
            }
        }
        Ok(())
    }
}
