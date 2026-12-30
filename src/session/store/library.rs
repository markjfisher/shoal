//! A library name owns a document and its sidecars. Camera and meter
//! preferences follow the immutable UUID, never the file name.
use super::*;
use toml_edit::DocumentMut;
const PARTS: &[&str] = &[
    "json",
    "previous.json",
    "holds",
    "pending-patches",
    "running",
    "failed",
    "ladspa-cache",
];

fn config() -> Result<PathBuf> {
    Ok(env::var_os("SHOAL_CONFIG_FILE")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or(interface_path()?.with_file_name("config.toml")))
}
fn read_config(path: &Path) -> Result<DocumentMut> {
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(DocumentMut::new());
    }
    fs::read_to_string(path)
        .map_err(|e| e.to_string())?
        .parse()
        .map_err(|e| format!("Check config.toml · {e}"))
}
pub fn startup() -> Result<Option<PathBuf>> {
    let path = config()?;
    let doc = read_config(&path)?;
    let Some(v) = doc.get("session").and_then(|s| s.get("default")) else {
        return Ok(None);
    };
    let s = v.as_str().ok_or("Invalid startup selection")?;
    let mut p = if s.contains('/') {
        path.parent().unwrap().join(s)
    } else {
        root(false)?.join("sessions").join(s)
    };
    if p.extension().is_none() {
        p.set_extension("json");
    }
    Ok(Some(p.canonicalize().unwrap_or(p)))
}
// Serialize cross-document changes to the startup pointer with cleanup.
fn library_lock() -> Result<File> {
    let path = root(false)?.join("sessions");
    directory(&path)?;
    Editor::lock(&path.join(".library"))
}
fn select(path: &Path) -> Result<()> {
    let file = config()?;
    directory(file.parent().unwrap())?;
    let mut doc = read_config(&file)?;
    if file.is_symlink() {
        return Err("Cannot replace a linked configuration file".into());
    }
    if doc.get("session").is_some_and(|v| !v.is_table_like()) {
        return Err("Invalid session configuration".into());
    }
    doc["session"]["default"] = toml_edit::value(path.to_str().ok_or("Invalid library path")?);
    if file.exists() {
        publish(
            &file.with_extension("previous.toml"),
            &read(&file)?,
            false,
            false,
            |_| Ok(()),
        )?;
    }
    publish(&file, doc.to_string().as_bytes(), false, false, |_| Ok(())).map_err(Into::into)
}
pub fn checked(name: &str, id: &str, rev: u64) -> Result<Editor> {
    let path = session_path(name)?;
    if path.is_symlink() {
        return Err("Choose an actual session file".into());
    }
    let doc = load(&path)?;
    if doc.uuid != id || doc.revision != rev {
        return Err("Session changed · select it again".into());
    }
    Editor::open(path, doc)
}
pub fn use_at_startup(name: &str, s: &Session) -> Result<()> {
    let _guard = library_lock()?;
    if s.schema < 3 {
        return Err("Choose a studio with rack support for startup".into());
    }
    let path = session_path(name)?;
    if path.is_symlink() || load(&path)? != *s {
        return Err("Session changed on disk".into());
    }
    select(&path)
}
impl Editor {
    pub fn rename(&mut self, new: &str, notify: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
        let _guard = library_lock()?;
        let target = session_path(new)?;
        if self.path.parent() != target.parent() || self.path.is_symlink() {
            return Err("Rename only sessions in this library".into());
        }
        let lock = Self::lock(&target)?;
        if load(&self.path)? != self.base {
            return Err("Session changed on disk".into());
        }
        let selected = startup()?.as_ref() == Some(&self.path);
        let mut moved = vec![];
        let change = (|| -> Result<()> {
            for ext in PARTS {
                let from = self.path.with_extension(ext);
                let to = target.with_extension(ext);
                if to.exists() || to.is_symlink() {
                    return Err("Name already in use".into());
                }
                if from.is_symlink() {
                    return Err("Cannot rename linked files".into());
                }
                if from.try_exists().map_err(|e| e.to_string())? {
                    fs::hard_link(&from, &to).map_err(|e| e.to_string())?;
                    moved.push((from, to));
                }
            }
            if selected {
                select(&target)?;
            }
            notify(&target)?;
            Ok(())
        })();
        if let Err(e) = change {
            if selected && startup()?.as_ref() == Some(&target) {
                select(&self.path)?;
            }
            for (_, to) in moved {
                fs::remove_file(to).map_err(|e| e.to_string())?;
            }
            return Err(e);
        }
        // From this point the supervisor and startup pointer use the new
        // name. Never revert just the in-memory identity after publication.
        self.path = target;
        for (from, _) in moved {
            if let Err(e) = fs::remove_file(&from) {
                eprintln!("Could not retire {} after rename: {e}", from.display());
            }
        }
        self._lock = lock;
        Ok(())
    }
    #[cfg(feature = "production")]
    pub fn path(&self) -> &Path {
        &self.path
    }
}
pub fn trash(entries: &[(String, String, u64)]) -> Result<()> {
    let _guard = library_lock()?;
    let locked = entries
        .iter()
        .map(|(name, id, rev)| checked(name, id, *rev))
        .collect::<Result<Vec<_>>>()?;
    let default = startup()?;
    for editor in &locked {
        if default.as_ref() == Some(&editor.path) {
            return Err("Choose another startup session first".into());
        }
        if editor.interrupted()? {
            return Err("Review interrupted sessions before removing them".into());
        }
    }
    let bundle = root(false)?
        .join("sessions")
        .join(format!("Shoal sessions {}", uuid()?));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&bundle)
        .map_err(|e| e.to_string())?;
    let mut moved = vec![];
    let result = (|| -> Result<()> {
        for editor in &locked {
            for ext in PARTS {
                let path = editor.path.with_extension(ext);
                if path.is_symlink() {
                    return Err("Cannot trash linked files".into());
                }
                if path.try_exists().map_err(|e| e.to_string())? {
                    let dest = bundle.join(path.file_name().unwrap());
                    fs::rename(&path, &dest).map_err(|e| e.to_string())?;
                    moved.push((path, dest));
                }
            }
        }
        let status = std::process::Command::new("gio")
            .arg("trash")
            .arg(&bundle)
            .output()
            .map_err(|e| format!("Trash unavailable · {e}"))?;
        if !status.status.success() {
            return Err(String::from_utf8_lossy(&status.stderr).into_owned());
        }
        Ok(())
    })();
    if result.is_err() {
        for (from, to) in moved {
            fs::rename(&to, &from).map_err(|e| {
                format!("Restore {} from {} · {e}", from.display(), bundle.display())
            })?;
        }
        let _ = fs::remove_dir(bundle);
    }
    result
}
#[cfg(feature = "production")]
pub fn running_path(instance: &str, target: &Path) -> Result<()> {
    let Some(file) = env::var_os("SHOAL_RUNTIME_INFO").map(PathBuf::from) else {
        return Ok(());
    };
    let mut v: serde_json::Value =
        serde_json::from_slice(&read(&file)?).map_err(|e| e.to_string())?;
    if v["instance"] != instance || v["pid"] != std::process::id() {
        return Err("Launcher identity changed".into());
    }
    v["file"] = serde_json::json!(target);
    publish(
        &file,
        &serde_json::to_vec(&v).map_err(|e| e.to_string())?,
        false,
        false,
        |_| Ok(()),
    )
    .map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn library_round_trip() {
        // Run once in an isolated profile without changing the parallel test process.
        if env::var_os("SHOAL_LIBRARY_TEST_CHILD").is_none() {
            let tmp = env::temp_dir().join(uuid().unwrap());
            fs::create_dir(&tmp).unwrap();
            let result = std::process::Command::new(env::current_exe().unwrap())
                .args([
                    "--exact",
                    std::thread::current().name().unwrap(),
                    "--nocapture",
                ])
                .env_clear()
                .env("PATH", "/usr/bin")
                .env("HOME", &tmp)
                .env("XDG_DATA_HOME", &tmp)
                .env("SHOAL_LIBRARY_TEST_CHILD", "1")
                .status()
                .unwrap();
            fs::remove_dir_all(tmp).unwrap();
            assert!(result.success());
            return;
        }
        let mut doc = Session::new().unwrap();
        doc.schema = 3;
        doc.chains = Some(vec![]);
        doc.racks = Some(vec![]);
        let old = session_path("old").unwrap();
        let mut editor = Editor::create(old.clone(), doc.clone()).unwrap();
        fs::copy(&old, previous(&old)).unwrap();
        let prefs = Interface {
            scale: Some(1.3),
            meters: vec![(
                doc.uuid.clone(),
                Selector::Virtual {
                    name: "music".into(),
                    class: "Audio/Sink".into(),
                },
            )],
            ..Default::default()
        };
        prefs.save().unwrap();
        use_at_startup("old", &doc).unwrap();
        assert!(
            editor
                .rename("invalid", |_| Err("publisher failure".into()))
                .is_err()
        );
        assert_eq!(startup().unwrap().unwrap(), old);
        assert!(!session_path("invalid").unwrap().exists());
        editor.rename("new", |_| Ok(())).unwrap();
        let new = session_path("new").unwrap();
        assert_eq!(startup().unwrap().unwrap(), new);
        assert_eq!(load(&new).unwrap(), doc);
        assert_eq!(load(&previous(&new)).unwrap(), doc);
        assert_eq!(Interface::load().unwrap().meters, prefs.meters);
        assert_eq!(Interface::load().unwrap().scale, prefs.scale);
        let copy = import_open(&new, "copy", &doc).unwrap();
        let copied = copy.base.clone();
        assert_ne!(doc.uuid, copied.uuid);
        let rows = [
            ("copy".to_owned(), copied.uuid.clone(), copied.revision),
            ("new".into(), doc.uuid.clone(), doc.revision),
        ];
        assert!(trash(&rows[..1]).is_err());
        drop(editor);
        drop(copy);
        assert!(trash(&rows).is_err());
        assert_eq!(load(&session_path("copy").unwrap()).unwrap(), copied);
        assert_eq!(load(&new).unwrap(), doc);
        use_at_startup("copy", &copied).unwrap();
        if Path::new("/usr/bin/gio").exists() {
            trash(&rows[1..]).unwrap();
            assert!(!new.exists() && !previous(&new).exists());
            assert_eq!(load(&session_path("copy").unwrap()).unwrap(), copied);
        }
    }
}
