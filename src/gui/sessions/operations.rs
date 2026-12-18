//! Exclusive file workflows. Each preview is tied to one document and graph.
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
        let mut changed = false;
        ui.horizontal(|ui| {
            let field = ui.add(
                TextEdit::singleline(&mut self.file)
                    .desired_width(ui.available_width() - 106.)
                    .hint_text("Absolute file path"),
            );
            changed = field.changed();
            nav.patch.clicked(field, "path");
            if action(ui, nav, "Browse…", "browse", true) {
                self.browser = Some(files::Browser::new(&self.file)?);
            }
            Ok::<_, String>(())
        })
        .inner?;
        if let Some(browser) = &mut self.browser {
            let prior = self.file.clone();
            if browser.show(ui, nav, export, &mut self.file)? {
                self.browser = None;
                changed |= prior != self.file;
            }
        }
        if changed {
            self.message.clear();
            self.preview = None;
            if !export {
                self.name = suggested(Path::new(&self.file));
            }
        }
        Ok(self.browser.is_none())
    }
    fn name_field(&mut self, ui: &mut Ui, nav: &mut Navigation) {
        ui.horizontal(|ui| {
            ui.label("Session name");
            let field = ui.text_edit_singleline(&mut self.name);
            if field.changed() {
                self.message.clear();
            }
            nav.patch.clicked(field, "session_name");
        });
    }
    fn export_saved(&mut self, ui: &mut Ui, nav: &mut Navigation) -> Result<()> {
        if self.dirty() {
            ui.colored_label(
                Color32::LIGHT_YELLOW,
                "Unsaved changes will be excluded. Save layout first to include them.",
            );
        }
        if !self.choose_file(ui, nav, true)? {
            return Ok(());
        }
        let doc = self.active.as_ref().ok_or("Open a session first")?;
        let path = Path::new(&self.file);
        let problem = if !path.is_absolute() || !path.parent().is_some_and(Path::is_dir) {
            Some("Choose an existing folder and enter an absolute file path.")
        } else if path.try_exists().map_err(|e| e.to_string())? {
            Some("Destination exists · choose another filename.")
        } else {
            None
        };
        ui.label(format!(
            "Export the saved copy of {}. Existing files are protected.",
            doc.name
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
        ) {
            if store::load(&store::session_path(&doc.name)?)? != doc.editor.base {
                return Err("Session changed on disk · reopen to verify".into());
            }
            store::export(&doc.editor.base, path)?;
            self.sessions();
            self.message = "Saved copy exported".into();
        }
        Ok(())
    }
    pub(super) fn operation(
        &mut self,
        ui: &mut Ui,
        nav: &mut Navigation,
        v: &View,
        g: &Graph,
        page: Page,
    ) -> Result<()> {
        if page == Page::Export {
            return self.export_saved(ui, nav);
        }
        if self.dirty() {
            ui.label("Save or discard layout changes before switching sessions.");
            return Ok(());
        }
        let recovery = page == Page::Recovery;
        let import = page == Page::Import || recovery;
        let mut source = None;
        match page {
            Page::New => {
                ui.label(
                    "Keep the current arrangement in a new session. Connections stay temporary.",
                );
                self.name_field(ui, nav);
            }
            Page::Import => {
                ui.label("Choose a session file to validate and preview. Import creates a separate copy.");
                if !self.choose_file(ui, nav, false)? {
                    return Ok(());
                }
                if !self.file.is_empty() {
                    source = Some(PathBuf::from(&self.file));
                }
            }
            Page::Recovery | Page::Open => {
                ui.label(if recovery {
                    "Select a previous save to recover under a new name."
                } else {
                    "Select a session to preview its layout."
                });
                let mut choices = Vec::new();
                for name in store::names()? {
                    let mut path = store::session_path(&name)?;
                    if recovery {
                        path = store::previous(&path);
                    }
                    if path.is_file() {
                        choices.push((name, path));
                    }
                }
                if choices.is_empty() {
                    ui.label(if recovery {
                        "No previous saves available."
                    } else {
                        "No saved sessions yet."
                    });
                }
                ScrollArea::vertical()
                    .id_salt("sessions list")
                    .max_height(130.)
                    .show(ui, |ui| {
                        for (name, path) in choices {
                            let selected = self.preview.as_ref().is_some_and(|p| p.path == path);
                            let current =
                                !recovery && self.active.as_ref().is_some_and(|d| d.name == name);
                            let label = if current {
                                format!("{name}   ·   Open")
                            } else {
                                name.clone()
                            };
                            let item =
                                ui.add_enabled(!current, Button::selectable(selected, label));
                            if nav.patch.clicked(item, &format!("open_{name}")) {
                                self.name = if recovery {
                                    format!("{name}-recovered")
                                } else {
                                    name
                                };
                                source = Some(path);
                                self.message.clear();
                            }
                        }
                    });
            }
            _ => unreachable!(),
        }
        let version = (v.generation, v.revision);
        if let Some(path) = source
            && self.preview.as_ref().is_none_or(|p| p.path != path)
        {
            self.preview = None;
            if !path.is_absolute() || !path.is_file() {
                ui.label("Select an existing file or enter its absolute path.");
                return Ok(());
            }
            match store::load(&path) {
                Ok(data) => {
                    self.message.clear();
                    self.preview = Some(Preview {
                        path,
                        data,
                        version,
                    })
                }
                Err(e) => {
                    ui.colored_label(Color32::LIGHT_YELLOW, format!("Invalid session · {e}"));
                    return Ok(());
                }
            }
        }
        if page != Page::New {
            let Some(p) = &self.preview else {
                return Ok(());
            };
            if p.version != version || store::load(&p.path).as_ref() != Ok(&p.data) {
                self.preview = None;
                return Err("Preview expired · review the source again".into());
            }
            ui.separator();
            ui.colored_label(
                MINT,
                "Valid session   /   Restore preview   ·   No link changes",
            );
            ScrollArea::vertical()
                .id_salt("preview lines")
                .max_height(210.)
                .show(ui, |ui| {
                    for line in resolve::preview(&p.data, g, &nav.patch.status.owned) {
                        ui.label(line);
                    }
                });
            if import {
                self.name_field(ui, nav);
            }
        }
        let name = self.name.trim().to_owned();
        let target = if page == Page::Open {
            store::session_path(&name)
        } else {
            destination(&name)
        };
        if let Err(e) = &target {
            ui.colored_label(Color32::LIGHT_YELLOW, e);
        }
        let (label, key) = match page {
            Page::Open => ("Open layout", "open_layout"),
            Page::Import => ("Import and open", "import_open"),
            Page::Recovery => ("Recover and open", "recover_open"),
            _ => ("Create session", "create"),
        };
        if action(ui, nav, label, key, target.is_ok()) {
            if let Some(doc) = &mut self.active {
                doc.flush()?;
            }
            let editor = if page == Page::New {
                Editor::create(target?, Session::new()?)?
            } else {
                let p = self.preview.as_ref().unwrap();
                if import {
                    store::import_open(&p.path, &name, &p.data)?
                } else {
                    Editor::open(target?, p.data.clone())?
                }
            };
            self.activate(nav, name, editor, page != Page::New);
            ui.ctx().request_repaint();
        }
        Ok(())
    }
}
