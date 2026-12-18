//! In-window file chooser on the same Wayland surface as the canvas.
use super::*;
use std::{env, fs, path::Path};

pub(super) fn home() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::current_dir().ok())
        .unwrap_or_else(|| "/".into())
}
pub(super) struct Browser {
    directory: PathBuf,
    entries: Vec<(bool, String)>,
}
impl Browser {
    pub(super) fn new(file: &str) -> Result<Self> {
        let path = Path::new(file);
        let dir = if path.is_dir() {
            Some(path)
        } else {
            path.parent()
        };
        Self::read(
            dir.filter(|p| p.is_dir())
                .map(Path::to_owned)
                .unwrap_or_else(home),
        )
    }
    fn read(directory: PathBuf) -> Result<Self> {
        let mut entries = vec![];
        for entry in fs::read_dir(&directory)
            .map_err(|e| e.to_string())?
            .flatten()
        {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let p = entry.path();
            if p.is_dir() {
                entries.push((false, name))
            } else if p.is_file() {
                entries.push((true, name))
            }
        }
        entries.sort();
        Ok(Self { directory, entries })
    }
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        nav: &mut Navigation,
        export: bool,
        file: &mut String,
    ) -> Result<bool> {
        let mut next = None;
        let mut done = false;
        ui.horizontal_wrapped(|ui| {
            if ui.button("Home").clicked() {
                next = Some(home());
            }
            if ui
                .add_enabled(self.directory.parent().is_some(), Button::new("Up"))
                .clicked()
            {
                next = self.directory.parent().map(Path::to_owned);
            }
            if export && action(ui, nav, "Use folder", "choose_folder", true) {
                let filename = Path::new(file)
                    .file_name()
                    .unwrap_or_else(|| std::ffi::OsStr::new("layout.json"));
                *file = self.directory.join(filename).display().to_string();
                done = true;
            }
            if action(ui, nav, "Back", "browser_back", true) {
                done = true;
            }
        });
        ui.label(self.directory.display().to_string());
        ScrollArea::vertical()
            .id_salt(&self.directory)
            .max_height(230.)
            .show_rows(ui, 30., self.entries.len(), |ui, range| {
                for i in range {
                    let (is_file, name) = &self.entries[i];
                    let response = ui.add_sized(
                        [ui.available_width(), 30.],
                        Button::new(if *is_file {
                            name.clone()
                        } else {
                            format!("{name}   /")
                        })
                        .truncate()
                        .frame(false),
                    );
                    if nav.patch.clicked(response, &format!("entry{i}")) {
                        let path = self.directory.join(name);
                        if *is_file {
                            *file = path.display().to_string();
                            done = true;
                        } else {
                            next = Some(path);
                        }
                    }
                }
            });
        if let Some(path) = next {
            *self = Self::read(path)?;
        }
        Ok(done)
    }
}
