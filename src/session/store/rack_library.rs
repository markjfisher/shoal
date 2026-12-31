//! Version-one subrack snapshots. Names are stored inside their content,
//! with a deterministic filename, independent of processor identities.
use super::*;
use sha2::{Digest, Sha256};
use shoal::network::{Kind, Network, Template};
use std::collections::BTreeSet;

const MAX_ENTRIES: usize = 256;
type Stamp = [u8; 32];

#[derive(Clone)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub info: Result<String>,
    current: Result<Option<Stamp>>,
    backup: Result<Option<Stamp>>,
}
fn hash(name: &str) -> String {
    format!("{:x}", Sha256::digest(name.as_bytes()))
}
fn target(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{}.json", hash(name)))
}
fn ensure_regular(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => Ok(true),
        Ok(_) => Err("Expected a regular snapshot file, without a symbolic link".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}
fn bytes(path: &Path) -> Result<Option<Vec<u8>>> {
    ensure_regular(path)?.then(|| read(path)).transpose()
}
fn stamp(b: &[u8]) -> Stamp {
    Sha256::digest(b).into()
}
fn fingerprint(path: &Path) -> Result<Option<Stamp>> {
    Ok(bytes(path)?.as_deref().map(stamp))
}
fn decode(b: &[u8]) -> Result<Template> {
    let t: Template = serde_json::from_slice(b).map_err(|e| format!("Invalid rack file · {e}"))?;
    t.validate()?;
    Ok(t)
}
fn encode(t: &Template) -> Result<Vec<u8>> {
    t.validate()?;
    let data = serde_json::to_vec_pretty(t).map_err(|e| e.to_string())?;
    if data.len() > AUX_BYTES {
        return Err("Snapshot exceeds 8 MiB".into());
    }
    Ok(data)
}
pub fn import(path: &Path) -> Result<Template> {
    if !path.is_absolute() {
        return Err("Enter an absolute path".into());
    }
    decode(&bytes(path)?.ok_or("File not found")?)
}
pub fn summary(g: &Network) -> String {
    fn count(g: &Network) -> usize {
        g.nodes
            .iter()
            .map(|n| match &n.kind {
                Kind::Rack(c) => count(c),
                _ => 1,
            })
            .sum()
    }
    format!(
        "{} in · {} out · {} processors",
        g.inputs.len(),
        g.outputs.len(),
        count(g)
    )
}
impl Entry {
    fn inspect(path: PathBuf) -> Self {
        let data = bytes(&path);
        let current = data
            .as_ref()
            .map(|b| b.as_deref().map(stamp))
            .map_err(Clone::clone);
        let backup = fingerprint(&previous(&path));
        let mut name = format!(
            "Damaged · {}",
            path.file_stem()
                .unwrap()
                .to_string_lossy()
                .chars()
                .take(12)
                .collect::<String>()
        );
        let info = data.and_then(|b| {
            let t = decode(&b.ok_or("Current version missing")?)?;
            if target(path.parent().unwrap(), &t.root.name) != path {
                return Err("Filename mismatch · import the file as a named copy.".into());
            }
            name = t.root.name;
            let Kind::Rack(g) = t.root.kind else {
                unreachable!()
            };
            Ok(summary(&g))
        });
        Self {
            path,
            name,
            info,
            current,
            backup,
        }
    }
    pub fn has_previous(&self) -> bool {
        !matches!(self.backup, Ok(None))
    }
    fn check(&self) -> Result<()> {
        if fingerprint(&self.path)? != self.current.clone()?
            || fingerprint(&previous(&self.path))? != self.backup.clone()?
        {
            return Err("Rack library changed · refresh and try again".into());
        }
        Ok(())
    }
    pub fn load(&self, old: bool) -> Result<Template> {
        if !old {
            self.info.as_ref().map_err(Clone::clone)?;
        }
        let (path, expected) = if old {
            (previous(&self.path), &self.backup)
        } else {
            (self.path.clone(), &self.current)
        };
        let data = bytes(&path)?.ok_or("Snapshot missing · refresh the library")?;
        if Some(stamp(&data)) != expected.clone()? {
            return Err("Snapshot changed · refresh the library".into());
        }
        decode(&data)
    }
    pub fn export(&self, path: &Path) -> Result<()> {
        if !path.is_absolute() {
            return Err("Enter an absolute filename".into());
        }
        let parent = path
            .parent()
            .ok_or("Choose a file")?
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if parent.starts_with(
            self.path
                .parent()
                .unwrap()
                .canonicalize()
                .map_err(|e| e.to_string())?,
        ) {
            return Err("Choose an export location outside the rack library".into());
        }
        let _lock = LibraryLock::acquire(&self.path)?;
        let data = encode(&self.load(false)?)?;
        if ensure_regular(path)? {
            return Err("File exists · choose a new filename".into());
        }
        publish(path, &data, false, true, |_| Ok(())).map_err(String::from)
    }
    pub fn delete(&self) -> Result<()> {
        let _lock = LibraryLock::acquire(&self.path)?;
        self.check()?;
        if self.has_previous() {
            remove(&previous(&self.path))?;
        }
        if self.current != Ok(None) {
            remove(&self.path)?;
        }
        sync(self.path.parent().unwrap())
    }
}
fn remove(p: &Path) -> Result<()> {
    fs::remove_file(p).map_err(|e| e.to_string())
}
fn sync(dir: &Path) -> Result<()> {
    File::open(dir)
        .and_then(|f| f.sync_all())
        .map_err(|e| e.to_string())
}
fn paths(dir: &Path) -> Result<BTreeSet<PathBuf>> {
    let mut paths = BTreeSet::new();
    if !dir.try_exists().map_err(|e| e.to_string())? {
        return Ok(paths);
    }
    for file in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let file = file.map_err(|e| e.to_string())?;
        let name = file.file_name();
        let Some(stem) = name.to_str().and_then(|s| s.strip_suffix(".json")) else {
            continue;
        };
        let key = stem.strip_suffix(".previous").unwrap_or(stem);
        if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        paths.insert(dir.join(format!("{key}.json")));
        if paths.len() > MAX_ENTRIES {
            return Err("Rack library exceeds 256 entries".into());
        }
    }
    Ok(paths)
}
pub fn scan(dir: &Path) -> Result<Vec<Entry>> {
    let mut list: Vec<_> = paths(dir)?.into_iter().map(Entry::inspect).collect();
    list.sort_by_cached_key(|e| e.name.to_lowercase());
    Ok(list)
}
pub enum Write<'a> {
    New,
    Replace(&'a Entry),
    Copy(&'a Entry, bool),
    Rename(&'a Entry),
}
pub fn save(dir: &Path, t: &Template, op: Write<'_>) -> Result<()> {
    let data = encode(t)?;
    let path = target(dir, &t.root.name);
    // Serialise capacity checks. Per-name locks also coordinate with older writers.
    let _collection = LibraryLock::acquire(&dir.join("index"))?;
    let _dest = LibraryLock::acquire(&path)?;
    let mut source_lock = None;
    let mut rename = None;
    let replacing = matches!(op, Write::Replace(_));
    if let Write::Replace(old) = op {
        if old.path != path || old.info.is_err() {
            return Err("Select an intact version to replace".into());
        }
        old.check()?;
    } else {
        if ensure_regular(&path)? || ensure_regular(&previous(&path))? {
            return Err("Name already in use · choose another name".into());
        }
        if !matches!(op, Write::Rename(_)) && paths(dir)?.len() >= MAX_ENTRIES {
            return Err("Rack library full · 256 entries".into());
        }
        if let Write::Rename(old) | Write::Copy(old, _) = op {
            source_lock = Some(LibraryLock::acquire(&old.path)?);
            let mut expected = old.load(matches!(op, Write::Copy(_, true)))?;
            expected.root.name.clone_from(&t.root.name);
            if expected != *t {
                return Err("The source snapshot changed".into());
            }
            if matches!(op, Write::Rename(_)) {
                old.check()?;
                rename = Some(old);
            }
        }
    }
    publish(&path, &data, replacing, !replacing, |_| Ok(())).map_err(String::from)?;
    // The new primary is durable before retiring the old name. An interrupted
    // rename can leave an extra copy, never a missing last good snapshot.
    if let Some(old) = rename {
        if old.has_previous() {
            fs::hard_link(previous(&old.path), previous(&path)).map_err(|e| {
                format!("New copy saved · previous version retained at old name · {e}")
            })?;
            sync(dir)?;
        }
        remove(&old.path)?;
        if old.has_previous() {
            remove(&previous(&old.path))?;
        }
        sync(dir)?;
    }
    drop(source_lock);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use shoal::{
        dsp::Id,
        network::Node,
        plugins::{Instance, Pin, Port},
    };

    fn fixture() -> Template {
        let mut doc = crate::session::effect_session();
        let mut processors = doc.chains.take().unwrap().remove(0).processors;
        let p = &mut processors[0];
        p.plugin.ports.push(Port {
            name: "Control".into(),
            input: true,
            audio: false,
            min: Some(0.),
            max: Some(1.),
            default: 0.25,
            integer: false,
            toggle: false,
            logarithmic: false,
        });
        p.plugin.metadata.as_mut().unwrap().pins.push(Pin {
            key: "param-1".into(),
            kind: "control".into(),
            unit: "normalised".into(),
            ..Default::default()
        });
        p.controls = Instance::defaults(&p.plugin);
        p.presets.get_mut("Other").unwrap().controls = p.controls.clone();
        p.set("param-1", 0.75).unwrap();
        let mut g = Network::migrate(&doc.racks.unwrap()[0].plan, &mut processors).unwrap();
        for (i, o) in g.outputs.iter_mut().enumerate() {
            o.id = Id(903 + i as u128);
        }
        g.inputs[0].label = "Keys".into();
        g.outputs[0].label = "Return".into();
        g.cables[0].weight = 0.75;
        let node = Node {
            id: g.id,
            name: "Child".into(),
            kind: Kind::Rack(Box::new(g)),
        };
        let outer = Network {
            id: Id(890),
            inputs: vec![],
            outputs: vec![],
            nodes: vec![node],
            cables: vec![],
            positions: Default::default(),
            timing: vec![],
        };
        Template {
            version: 1,
            root: Node {
                id: outer.id,
                name: "Studio".into(),
                kind: Kind::Rack(Box::new(outer)),
            },
            processors,
        }
    }
    #[test]
    fn independent_nested_copies_survive_file_round_trip_and_deletion() {
        let base = std::env::temp_dir().join(crate::session::uuid().unwrap());
        let dir = base.join("racks");
        let t = fixture();
        save(&dir, &t, Write::New).unwrap();
        let entry = scan(&dir).unwrap().remove(0);
        assert_eq!(entry.load(false).unwrap(), t);
        let path = base.join("Saved rack.json");
        entry.export(&path).unwrap();
        assert!(entry.export(&path).is_err());
        let imported = import(&path).unwrap();
        assert_eq!(imported, t);
        let mut id = 1000;
        let mut fresh = || {
            id += 1;
            Ok(Id(id))
        };
        let mut a = imported.copy(&mut fresh).unwrap();
        let b = imported.copy(&mut fresh).unwrap();
        entry.delete().unwrap();
        assert!(scan(&dir).unwrap().is_empty());
        assert_ne!(a.root.id, b.root.id);
        for (i, p) in b.processors.iter().enumerate() {
            assert_ne!(p.id, a.processors[i].id);
            let mut orig = t.processors[i].clone();
            orig.id = p.id;
            assert_eq!(&orig, p);
        }
        a.processors[0].set("param-1", 0.125).unwrap();
        assert_ne!(a.processors[0].controls, b.processors[0].controls);
        a.validate().unwrap();
        b.validate().unwrap();
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn import_rejects_corrupt_state_oversize_and_symbolic_links() {
        let dir = std::env::temp_dir().join(crate::session::uuid().unwrap());
        fs::create_dir(&dir).unwrap();
        let file = dir.join("source.json");
        let mut t = fixture();
        fs::write(&file, encode(&t).unwrap()).unwrap();
        let link = dir.join("link.json");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert!(import(&link).is_err());
        t.processors[0].state.get_mut("component").unwrap().value = serde_json::json!("ff");
        fs::write(&file, serde_json::to_vec(&t).unwrap()).unwrap();
        assert!(import(&file).is_err());
        File::create(&file)
            .unwrap()
            .set_len(AUX_BYTES as u64 + 1)
            .unwrap();
        assert!(import(&file).unwrap_err().contains("8 MiB"));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn concurrent_edits_and_recovery_after_damage() {
        let dir = std::env::temp_dir().join(crate::session::uuid().unwrap());
        let t = fixture();
        save(&dir, &t, Write::New).unwrap();
        assert!(save(&dir, &t, Write::New).is_err());
        let old = scan(&dir).unwrap().remove(0);
        let held = LibraryLock::acquire(&old.path).unwrap();
        assert!(old.delete().is_err());
        let inherited = held.0.try_clone().unwrap();
        drop(held);
        // A completed edit releases its lock even while a child holds a duplicate.
        drop(LibraryLock::acquire(&old.path).unwrap());
        drop(inherited);
        let mut next = t.clone();
        next.processors[0].set("param-1", 0.5).unwrap();
        save(&dir, &next, Write::Replace(&old)).unwrap();
        assert!(old.load(false).is_err());
        assert!(old.delete().is_err());
        assert!(save(&dir, &t, Write::Replace(&old)).is_err());
        let mut rows = scan(&dir).unwrap();
        assert_eq!(rows.len(), 1);
        next.root.name = "Updated".into();
        save(&dir, &next, Write::Rename(&rows.remove(0))).unwrap();
        let renamed = scan(&dir).unwrap().remove(0);
        assert_eq!(renamed.load(false).unwrap(), next);
        fs::write(&renamed.path, b"{").unwrap();
        let damaged = scan(&dir).unwrap().remove(0);
        assert!(damaged.load(false).is_err());
        assert_eq!(damaged.load(true).unwrap(), t);
        fs::remove_file(&renamed.path).unwrap();
        let orphan = scan(&dir).unwrap().remove(0);
        assert!(orphan.info.is_err());
        save(&dir, &t, Write::Copy(&orphan, true)).unwrap();
        orphan.delete().unwrap();
        assert_eq!(scan(&dir).unwrap()[0].load(false).unwrap(), t);
        fs::remove_dir_all(dir).unwrap();
    }
}
