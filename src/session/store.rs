//! Single local editor. Immutable reads and validation never create directories.
use super::*;
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

// Sidecars, preferences, checkpoints and rack templates retain their old limit.
const AUX_BYTES: usize = 8 * 1024 * 1024;
fn root(state: bool) -> Result<PathBuf> {
    let (key, fallback) = if state {
        ("XDG_STATE_HOME", ".local/state")
    } else {
        ("XDG_DATA_HOME", ".local/share")
    };
    env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            env::var_os("HOME")
                .map(|p| PathBuf::from(p).join(fallback))
                .filter(|p| p.is_absolute())
        })
        .map(|p| p.join("shoal"))
        .ok_or_else(|| format!("No absolute {key} or HOME"))
}
pub fn session_path(name: &str) -> Result<PathBuf> {
    #[cfg(feature = "production")]
    if let Some(path) = env::var_os("SHOAL_SESSION_FILE").map(PathBuf::from)
        && path.is_absolute()
        && path.extension().is_some_and(|x| x == "json")
        && path.file_stem().and_then(|s| s.to_str()) == Some(name)
    {
        return Ok(path);
    }
    if name.is_empty()
        || name.len() > 100
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    {
        return Err(
            "Use 1–100 letters, digits, hyphens or underscores for the session name".into(),
        );
    }
    Ok(root(false)?.join("sessions").join(format!("{name}.json")))
}
pub fn names() -> Result<Vec<String>> {
    let dir = root(false)?.join("sessions");
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.to_string()),
    };
    let mut names = std::collections::BTreeSet::new();
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        if let Some(file) = path.file_name().and_then(|n| n.to_str())
            && let Some(name) = file
                .strip_suffix(".previous.json")
                .or_else(|| file.strip_suffix(".json"))
            && session_path(name).is_ok()
        {
            names.insert(name.to_owned());
        }
    }
    Ok(names.into_iter().collect())
}

pub fn previous(path: &Path) -> PathBuf {
    path.with_extension("previous.json")
}
fn directory(path: &Path) -> Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
        .map_err(|e| e.to_string())
}
#[cfg(feature = "production")]
pub(crate) fn checkpoint(path: &Path, bytes: &[u8]) -> Result<()> {
    if bytes.len() > AUX_BYTES {
        return Err("Patch recovery budget full".into());
    }
    publish(path, bytes, false, false, |_| Ok(())).map_err(String::from)
}

pub(crate) fn read(path: &Path) -> Result<Vec<u8>> {
    read_bounded(path, AUX_BYTES)
}
pub(crate) fn document(path: &Path) -> Result<Vec<u8>> {
    read_bounded(path, BYTES)
}
fn read_bounded(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let f = regular(path)?;
    let mut buf = Vec::new();
    f.take(limit as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    if buf.len() > limit {
        return Err(format!("File exceeds {} MiB", limit / (1024 * 1024)));
    }
    Ok(buf)
}
fn regular(path: &Path) -> Result<File> {
    if !fs::metadata(path)
        .map_err(|e| format!("{} · {e}", path.display()))?
        .is_file()
    {
        return Err("Expected a regular file".into());
    }
    let f = File::open(path).map_err(|e| format!("{} · {e}", path.display()))?;
    if !f.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Expected a regular file".into());
    }
    Ok(f)
}
#[cfg(feature = "service")]
fn matches_document(path: &Path, mut expected: &[u8]) -> Result<bool> {
    let mut file = regular(path)?;
    let mut buf = [0u8; 65536];
    loop {
        match file.read(&mut buf) {
            Ok(0) => return Ok(expected.is_empty()),
            Ok(n) => match expected.strip_prefix(&buf[..n]) {
                Some(rest) => expected = rest,
                None => return Ok(false),
            },
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
}
pub fn load(path: &Path) -> Result<Session> {
    Session::decode(&document(path)?)
}

#[derive(PartialEq, Clone, Copy, Debug)]
enum Stage {
    Write,
    Sync,
    Backup,
    Publish,
    Directory,
}
enum WriteError {
    Unchanged(String),
    Uncertain(String),
}
impl From<String> for WriteError {
    fn from(e: String) -> Self {
        Self::Unchanged(e)
    }
}
impl From<WriteError> for String {
    fn from(e: WriteError) -> Self {
        match e {
            WriteError::Unchanged(e) => format!("Save failed · {e}"),
            WriteError::Uncertain(e) => {
                format!("Durability unknown · reopen and verify before saving again · {e}")
            }
        }
    }
}
fn publish(
    path: &Path,
    bytes: &[u8],
    backup: bool,
    exclusive: bool,
    mut check: impl FnMut(Stage) -> std::io::Result<()>,
) -> std::result::Result<(), WriteError> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let tmp = dir.join(format!(".{}.tmp", uuid()?));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    let mut published = false;
    let result = (|| -> std::io::Result<()> {
        let parent = File::open(dir)?;
        check(Stage::Write)?;
        f.write_all(bytes)?;
        check(Stage::Sync)?;
        f.sync_all()?;
        if backup {
            check(Stage::Backup)?;
            let link = tmp.with_extension("old");
            fs::hard_link(path, &link)?;
            if let Err(e) = fs::rename(&link, previous(path)) {
                let _ = fs::remove_file(link);
                return Err(e);
            }
            // A retry may rename two hard links to the same inode (a no-op).
            let _ = fs::remove_file(link);
            parent.sync_all()?;
        }
        check(Stage::Publish)?;
        if exclusive {
            fs::hard_link(&tmp, path)?;
        } else {
            fs::rename(&tmp, path)?;
        }
        published = true;
        check(Stage::Directory)?;
        parent.sync_all()
    })();
    if exclusive || !published {
        let _ = fs::remove_file(tmp);
    }
    result.map_err(|e| {
        if published {
            WriteError::Uncertain(e.to_string())
        } else {
            WriteError::Unchanged(e.to_string())
        }
    })
}

pub fn export(session: &Session, path: &Path) -> Result<()> {
    publish(path, &session.encode()?, false, true, |_| Ok(())).map_err(Into::into)
}
pub fn camera(session: &Session) -> Result<CameraView> {
    let data = read(&root(true)?.join(format!("{}.json", session.uuid)))?;
    let view: CameraView = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    view.validate()?;
    Ok(view)
}
pub fn save_camera(session: &Session, view: CameraView) -> Result<()> {
    view.validate()?;
    let dir = root(true)?;
    directory(&dir)?;
    publish(
        &dir.join(format!("{}.json", session.uuid)),
        &serde_json::to_vec(&view).map_err(|e| e.to_string())?,
        false,
        false,
        |_| Ok(()),
    )
    .map_err(Into::into)
}
pub fn import(file: &Path, name: &str) -> Result<()> {
    import_open(file, name, &load(file)?)?;
    Ok(())
}

pub fn import_open(file: &Path, name: &str, expected: &Session) -> Result<Editor> {
    let mut session = load(file)?;
    if &session != expected {
        return Err("Source changed · review the file again".into());
    }
    session.uuid = uuid()?;
    session.revision = 0;
    Editor::create(session_path(name)?, session)
}
pub struct Editor {
    _lock: File,
    path: PathBuf,
    pub base: Session,
    // Exact bytes decoded or successfully published for this base. No
    // assumption about timestamp precision, atomic external writers or JSON layout.
    validated: Box<[u8]>,
    uncertain: bool,
}
impl Editor {
    fn lock(path: &Path) -> Result<File> {
        directory(path.parent().ok_or("Invalid session path")?)?;
        let f = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .open(path.with_extension("lock"))
            .map_err(|e| e.to_string())?;
        f.try_lock()
            .map_err(|e| format!("Another editor or lock error · {e}"))?;
        Ok(f)
    }
    pub fn open(path: PathBuf, expected: Session) -> Result<Self> {
        let lock = Self::lock(&path)?;
        let bytes = document(&path)?;
        if Session::decode(&bytes)? != expected {
            return Err("Session changed · preview again".into());
        }
        Ok(Self {
            _lock: lock,
            validated: bytes.into_boxed_slice(),
            path,
            base: expected,
            uncertain: false,
        })
    }
    pub fn create(path: PathBuf, session: Session) -> Result<Self> {
        let lock = Self::lock(&path)?;
        let bytes = session.encode()?;
        publish(&path, &bytes, false, true, |_| Ok(()))?;
        Ok(Self {
            _lock: lock,
            validated: bytes.into_boxed_slice(),
            path,
            base: session,
            uncertain: false,
        })
    }
    /// Temporary edits must see even an in-place rewrite with unchanged
    /// length and timestamps. Compare directly without materialising a second
    /// document. Retain semantic equality and validation for external rewrites.
    #[cfg(feature = "service")]
    pub fn current_for_preview(&mut self, path: &Path) -> Result<bool> {
        if self.uncertain {
            return Err("Reopen to verify storage".into());
        }
        if matches_document(path, &self.validated)? {
            return Ok(true);
        }
        let bytes = document(path)?;
        if Session::decode(&bytes)? != self.base {
            return Ok(false);
        }
        self.validated = bytes.into_boxed_slice();
        Ok(true)
    }
    pub fn upgrade(&mut self) -> Result<()> {
        self.upgrade_checked(|_| Ok(()))
    }
    fn upgrade_checked(&mut self, check: impl FnMut(Stage) -> std::io::Result<()>) -> Result<()> {
        if self.interrupted()? {
            return Err("Unclean service exit · review recovery before upgrading".into());
        }
        let next = self.base.upgraded()?;
        self.commit(&next, true, check)
    }
    pub fn save(&mut self, draft: &Session) -> Result<()> {
        self.commit(draft, false, |_| Ok(()))
    }
    #[cfg(feature = "service")]
    pub fn routing(&mut self, routes: Vec<Route>) -> Result<()> {
        let mut next = self.base.clone();
        next.routes = routes;
        self.stage(&next)
    }
    #[cfg(feature = "service")]
    pub fn stage(&mut self, next: &Session) -> Result<()> {
        self.commit(next, true, |_stage| {
            #[cfg(feature = "service-qa")]
            if _stage == Stage::Directory
                && std::env::var("SHOAL_MODEL_FAILURE").as_deref() == Ok("durability")
            {
                return Err(std::io::Error::other("Injected directory sync failure"));
            }
            Ok(())
        })
    }
    pub fn interrupted(&self) -> Result<bool> {
        self.path
            .with_extension("running")
            .try_exists()
            .map_err(|e| e.to_string())
    }
    #[cfg(feature = "service")]
    pub fn save_holds(&self, held: &HashSet<shoal::dsp::Id>) -> Result<()> {
        let bytes = serde_json::to_vec(&(&self.base.uuid, held)).map_err(|e| e.to_string())?;
        publish(
            &self.path.with_extension("holds"),
            &bytes,
            false,
            false,
            |_| Ok(()),
        )
        .map_err(String::from)
    }
    #[cfg(feature = "service")]
    pub fn holds(&self) -> Result<HashSet<shoal::dsp::Id>> {
        let path = self.path.with_extension("holds");
        if !path.try_exists().map_err(|e| e.to_string())? {
            return Ok(HashSet::new());
        }
        let (uuid, held): (String, HashSet<shoal::dsp::Id>) =
            serde_json::from_slice(&read(&path)?).map_err(|e| e.to_string())?;
        if uuid != self.base.uuid {
            return Err("Rack recovery belongs to another session".into());
        }
        Ok(held)
    }
    #[cfg(feature = "service")]
    pub fn recovery_armed(&self) -> bool {
        read(&self.path.with_extension("running")).is_ok_and(|id| id == self.base.uuid.as_bytes())
    }
    #[cfg(feature = "service")]
    pub fn running(&self, active: bool) -> Result<()> {
        let path = self.path.with_extension("running");
        if active {
            publish(&path, self.base.uuid.as_bytes(), false, true, |_| Ok(()))
                .map_err(String::from)?;
        } else {
            fs::remove_file(&path)
                .and_then(|_| File::open(path.parent().unwrap())?.sync_all())
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    fn commit(
        &mut self,
        draft: &Session,
        routing: bool,
        check: impl FnMut(Stage) -> std::io::Result<()>,
    ) -> Result<()> {
        if self.uncertain {
            return Err("Reopen to verify storage".into());
        }
        if (!routing && !self.base.layout_only(draft))
            || draft.revision != self.base.revision
            || load(&self.path)? != self.base
        {
            return Err("Stale session or routing edit refused · reopen a current preview".into());
        }
        // Check the on-disk base even for an unchanged save.
        if draft == &self.base {
            return Ok(());
        }
        let mut next = draft.clone();
        next.revision = next.revision.checked_add(1).ok_or("Revision exhausted")?;
        let bytes = next.encode()?;
        if let Err(e) = publish(&self.path, &bytes, true, false, check) {
            self.uncertain = matches!(e, WriteError::Uncertain(_));
            return Err(e.into());
        }
        self.validated = bytes.into_boxed_slice();
        self.base = next;
        Ok(())
    }
}

#[cfg(feature = "studio")]
pub fn library_dir() -> Result<PathBuf> {
    #[cfg(feature = "production")]
    {
        Ok(root(false)?.join("racks"))
    }
    #[cfg(not(feature = "production"))]
    Ok(env::var_os("SHOAL_PLUGIN_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("shoal"))
        .unwrap_or(root(false)?)
        .join("racks"))
}
#[cfg(feature = "studio")]
pub mod rack_library;
#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    struct Temp(PathBuf);
    impl Temp {
        fn path() -> Self {
            Self(
                env::temp_dir()
                    .join(format!("shoal-test-{}", uuid().unwrap()))
                    .join("one.json"),
            )
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.0.parent().unwrap());
        }
    }
    #[cfg(feature = "studio")]
    #[test]
    fn large_save_failure_keeps_verified_document_and_sidecar_limit() {
        use shoal::plugins::{Snapshot, seal_streams};
        let tmp = Temp::path();
        let initial = super::super::effect_session();
        let mut editor = Editor::create(tmp.0.clone(), initial.clone()).unwrap();
        let mut draft = initial.clone();
        let p = &mut draft.chains.as_mut().unwrap()[0].processors[0];
        let mut state = p.state.clone();
        let prop = state.get_mut("component").unwrap();
        prop.kind = "bytes-v1".into();
        prop.value = serde_json::json!("00".repeat(446_100));
        seal_streams(&mut state);
        for n in 0..10 {
            p.presets.insert(
                n.to_string(),
                Snapshot {
                    controls: p.controls.clone(),
                    state: state.clone(),
                },
            );
        }
        editor.stage(&draft).unwrap();
        assert!(read(&tmp.0).is_err());
        assert_eq!(load(&tmp.0).unwrap(), editor.base);
        assert_eq!(load(&previous(&tmp.0)).unwrap(), initial);
        let mut next = editor.base.clone();
        next.chains.as_mut().unwrap()[0].processors[0]
            .presets
            .remove("0");
        assert!(
            editor
                .commit(&next, true, |at| if at == Stage::Sync {
                    Err(std::io::Error::from_raw_os_error(28))
                } else {
                    Ok(())
                })
                .is_err()
        );
        assert_eq!(load(&tmp.0).unwrap(), editor.base);
        assert_eq!(load(&previous(&tmp.0)).unwrap(), initial);
        editor.stage(&next).unwrap();
        assert_eq!(load(&tmp.0).unwrap(), editor.base);
    }
    fn session() -> Session {
        Session::decode(include_bytes!("../../tests/m2/sessions/v1.json")).unwrap()
    }

    #[cfg(feature = "service")]
    #[test]
    fn preview_checks_exact_bytes_and_tracks_only_validated_revisions() {
        let tmp = Temp::path();
        let p = &tmp.0;
        let original = session();
        let mut editor = Editor::create(p.clone(), original.clone()).unwrap();
        assert!(editor.current_for_preview(p).unwrap());
        // Same inode, length, mtime, UUID and revision. A different valid layout
        // must still be rejected, even if the changed byte is in a later chunk.
        let mut draft = original.clone();
        draft.nodes[0].position = Some([10., 42.]);
        editor.save(&draft).unwrap();
        assert!(editor.current_for_preview(p).unwrap());
        let mut data = document(p).unwrap();
        data.extend(vec![b' '; 65536]);
        data.rotate_right(65536);
        fs::write(p, &data).unwrap();
        assert!(editor.current_for_preview(p).unwrap());
        assert_eq!(&*editor.validated, data);
        let time = fs::metadata(p).unwrap().modified().unwrap();
        let mut different = editor.base.clone();
        different.nodes[0].position = Some([11., 42.]);
        let mut changed = vec![b' '; 65536];
        changed.extend(different.encode().unwrap());
        assert_eq!(changed.len(), data.len());
        fs::write(p, &changed).unwrap();
        File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(time)
            .unwrap();
        assert!(!editor.current_for_preview(p).unwrap());
        let replacement = p.with_extension("new");
        fs::write(&replacement, &changed).unwrap();
        fs::rename(&replacement, p).unwrap();
        assert!(!editor.current_for_preview(p).unwrap());
        data.push(b'!');
        fs::write(p, &data).unwrap();
        assert!(editor.current_for_preview(p).is_err());
        fs::write(p, b"{").unwrap();
        assert!(editor.current_for_preview(p).is_err());
        fs::remove_file(p).unwrap();
        assert!(editor.current_for_preview(p).is_err());
        data.pop();
        fs::write(p, &data).unwrap();
        assert!(editor.current_for_preview(p).unwrap());
        draft.revision += 1;
        drop(editor);
        assert!(
            Editor::open(p.clone(), draft)
                .unwrap()
                .current_for_preview(p)
                .unwrap()
        );
    }

    #[test]
    fn roundtrip_lock_revision_route_guard_and_corruption() {
        let tmp = Temp::path();
        let p = &tmp.0;
        let mut initial = session();
        let mut editor = Editor::create(p.clone(), initial.clone()).unwrap();
        assert!(Editor::open(p.clone(), initial.clone()).is_err());
        for i in 1..=10 {
            let mut draft = initial.clone();
            draft.nodes[0].position = Some([-(i as f32), 42.]);
            editor.save(&draft).unwrap();
            assert_eq!(load(&previous(p)).unwrap(), initial);
            drop(editor);
            draft.revision += 1;
            assert_eq!(load(p).unwrap(), draft);
            editor = Editor::open(p.clone(), draft.clone()).unwrap();
            editor
                .commit(&draft, false, |_| {
                    panic!("unchanged save reached publication")
                })
                .unwrap();
            assert_eq!(load(&previous(p)).unwrap(), initial);
            assert_eq!(load(p).unwrap(), draft);
            initial = draft;
        }
        assert_eq!(fs::metadata(p).unwrap().permissions().mode() & 0o777, 0o600);
        let mut bad = initial.clone();
        bad.routes.clear();
        assert!(editor.save(&bad).is_err());
        bad = initial.clone();
        bad.nodes[0].selector = initial.nodes[1].selector.clone();
        assert!(!initial.layout_only(&bad));
        let mut external = initial.clone();
        external.revision += 1;
        fs::write(p, external.encode().unwrap()).unwrap();
        assert!(editor.save(&initial).is_err());
        assert_eq!(load(p).unwrap(), external);
        fs::write(p, b"broken").unwrap();
        assert!(editor.save(&initial).is_err());
        assert_eq!(fs::read(p).unwrap(), b"broken");
        assert!(load(&previous(p)).is_ok());
        assert!(export(&initial, p).is_err());
    }

    #[cfg(feature = "production")]
    #[test]
    fn recovery_checkpoint_failures_never_rotate_verified_saves() {
        let tmp = Temp::path();
        let editor = Editor::create(tmp.0.clone(), session()).unwrap();
        let side = tmp.0.with_extension("pending-patches");
        let backup = previous(&tmp.0);
        fs::write(&backup, b"previous").unwrap();
        checkpoint(&side, b"old").unwrap();
        assert!(checkpoint(&side, &vec![0; AUX_BYTES + 1]).is_err());
        for failure in [Stage::Write, Stage::Sync, Stage::Publish, Stage::Directory] {
            let result = publish(&side, b"new", false, false, |at| {
                if at == failure {
                    Err(std::io::Error::from_raw_os_error(28))
                } else {
                    Ok(())
                }
            });
            if failure == Stage::Directory {
                assert!(matches!(result, Err(WriteError::Uncertain(_))));
                assert_eq!(read(&side).unwrap(), b"new");
            } else {
                assert!(matches!(result, Err(WriteError::Unchanged(_))));
                assert_eq!(read(&side).unwrap(), b"old");
            }
            assert_eq!(load(&tmp.0).unwrap(), editor.base);
            assert_eq!(read(&backup).unwrap(), b"previous");
        }
    }

    #[test]
    fn injected_save_failures_leave_complete_revisions() {
        for failure in [
            Stage::Write,
            Stage::Sync,
            Stage::Backup,
            Stage::Publish,
            Stage::Directory,
        ] {
            let tmp = Temp::path();
            let p = &tmp.0;
            let old = session();
            let mut editor = Editor::create(p.clone(), old.clone()).unwrap();
            let mut new = old.clone();
            new.bookmarks.clear();
            let e = editor
                .commit(&new, false, |stage| {
                    if stage == failure {
                        Err(std::io::Error::from_raw_os_error(28))
                    } else {
                        Ok(())
                    }
                })
                .unwrap_err();
            if failure == Stage::Directory {
                #[cfg(feature = "service")]
                assert!(editor.current_for_preview(p).is_err());
                assert!(e.contains("Durability unknown"));
                assert!(editor.save(&old).is_err());
                new.revision += 1;
                assert_eq!(load(p).unwrap(), new);
            } else {
                assert_eq!(load(p).unwrap(), old);
                #[cfg(feature = "service")]
                assert!(editor.current_for_preview(p).unwrap());
                editor.save(&new).unwrap();
            }
            assert_eq!(load(&previous(p)).unwrap(), old);
            assert_eq!(fs::read_dir(p.parent().unwrap()).unwrap().count(), 3);
        }
    }

    #[test]
    fn explicit_upgrade_failure_boundaries() {
        for failure in [
            Stage::Write,
            Stage::Sync,
            Stage::Backup,
            Stage::Publish,
            Stage::Directory,
        ] {
            let tmp = Temp::path();
            let p = &tmp.0;
            let old = session();
            let mut editor = Editor::create(p.clone(), old.clone()).unwrap();
            let mut next = old.upgraded().unwrap();
            assert!(editor.save(&next).is_err());
            let before = fs::read(p).unwrap();
            let err = editor
                .upgrade_checked(|at| {
                    if failure == at {
                        Err(std::io::Error::other("interrupted"))
                    } else {
                        Ok(())
                    }
                })
                .unwrap_err();
            if failure == Stage::Directory {
                assert!(err.contains("Durability unknown"));
                assert!(editor.upgrade().unwrap_err().contains("Reopen"));
            } else {
                assert_eq!(load(p).unwrap(), old);
                editor.upgrade().unwrap();
            }
            next.revision += 1;
            assert_eq!(load(p).unwrap(), next);
            assert_eq!(fs::read(previous(p)).unwrap(), before);
            drop(editor);
            let mut editor = Editor::open(p.clone(), next).unwrap();
            editor
                .upgrade_checked(|_| panic!("unchanged migration wrote storage"))
                .unwrap();
            assert_eq!(fs::read(previous(p)).unwrap(), before);
        }
    }

    #[test]
    fn v2_layout_roundtrip_preserves_rack_state() {
        let tmp = Temp::path();
        let p = &tmp.0;
        let mut s = Session::decode(include_bytes!("../../tests/m3/sessions/studio.json")).unwrap();
        let mut editor = Editor::create(p.clone(), s.clone()).unwrap();
        let mut bad = s.clone();
        bad.racks.as_mut().unwrap()[0].plan.outputs[0].mute = false;
        assert!(editor.save(&bad).is_err());
        for i in 1..=10 {
            let old = s.clone();
            s.nodes.last_mut().unwrap().position = Some([i as f32, 20.]);
            editor.save(&s).unwrap();
            drop(editor);
            s.revision += 1;
            assert_eq!(load(&previous(p)).unwrap(), old);
            assert_eq!(load(p).unwrap(), s);
            editor = Editor::open(p.clone(), s.clone()).unwrap();
            editor.commit(&s, false, |_| panic!("no-op save")).unwrap();
        }
    }
}

#[cfg(feature = "studio")]
pub(crate) fn pins_path() -> Result<PathBuf> {
    Ok(interface_path()?.with_file_name("parameter-pins.json"))
}

#[cfg(feature = "studio")]
pub(crate) fn save_pins(path: &Path, data: &[u8]) -> Result<()> {
    if data.len() > AUX_BYTES {
        return Err("Parameter preferences are too large".into());
    }
    directory(path.parent().unwrap())?;
    publish(path, data, false, false, |_| Ok(())).map_err(Into::into)
}

fn interface_path() -> Result<PathBuf> {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            env::var_os("HOME")
                .map(|p| PathBuf::from(p).join(".config"))
                .filter(|p| p.is_absolute())
        })
        .map(|p| p.join("shoal/interface.json"))
        .ok_or_else(|| "No absolute configuration directory".into())
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Interface {
    pub scale: Option<f32>,
    pub confirm_external_disconnect: bool,
    pub show_video_nodes: bool,
    pub pause_meters: bool,
    pub hold_peaks: bool,
    pub meters: Vec<(String, Selector)>,
}
impl Interface {
    pub fn load() -> Result<Self> {
        let path = interface_path()?;
        if !path.try_exists().map_err(|e| e.to_string())? {
            return Ok(Self::default());
        }
        serde_json::from_slice(&read(&path)?).map_err(|e| format!("{} · {e}", path.display()))
    }
    pub fn save(&self) -> Result<()> {
        let path = interface_path()?;
        directory(path.parent().unwrap())?;
        let data = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        publish(&path, &data, false, false, |_| Ok(())).map_err(Into::into)
    }
}

#[cfg(feature = "production")]
pub(crate) fn device_path() -> Result<PathBuf> {
    Ok(interface_path()?.with_file_name("virtual-devices.json"))
}

#[cfg(feature = "production")]
pub(crate) fn save_devices(path: &Path, bytes: &[u8], exists: bool) -> Result<()> {
    directory(path.parent().unwrap())?;
    publish(path, bytes, exists, !exists, |_| Ok(())).map_err(Into::into)
}

#[cfg(feature = "gui")]
pub mod library;

// The GUI owns this small reusable library independently of session locks.
#[cfg(feature = "gui")]
pub(crate) fn matrix_library() -> Result<PathBuf> {
    Ok(root(false)?.join("matrix-presets.json"))
}

// A concurrent process launch can inherit a duplicate until exec. Closing
// only our descriptor then leaves a completed library edit locked.
#[cfg(any(feature = "studio", feature = "gui"))]
struct LibraryLock(File);
#[cfg(any(feature = "studio", feature = "gui"))]
impl LibraryLock {
    fn acquire(path: &Path) -> Result<Self> {
        Editor::lock(path).map(Self)
    }
}
#[cfg(any(feature = "studio", feature = "gui"))]
impl Drop for LibraryLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

#[cfg(feature = "gui")]
pub(crate) fn replace_matrix_library(path: &Path, expected: &[u8], bytes: &[u8]) -> Result<()> {
    let _lock = LibraryLock::acquire(path)?;
    let exists = path.try_exists().map_err(|e| e.to_string())?;
    if path.is_symlink() || (if exists { read(path)? } else { vec![] }) != expected {
        return Err("Preset library changed · reopen Matrix presets".into());
    }
    if bytes.len() > AUX_BYTES {
        return Err("Preset library full · remove unused presets".into());
    }
    publish(path, bytes, false, !exists, |_| Ok(())).map_err(String::from)
}
