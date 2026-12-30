//! Serialize probes away from the coordinator. Cache success and quarantine
//! failures by bytes, never by a document-supplied location.
use super::*;
use std::{collections::BTreeSet, env, fs, io::BufReader, thread};
type Cache = HashMap<String, Result<Vec<Descriptor>>>;
use shoal::plugins::{CATALOG_ENTRIES, CatalogRow};
const LIBRARIES: usize = 1024;
const BUDGET: usize = 16 * 1024 * 1024;
const CACHE_BYTES: usize = 20 * 1024 * 1024;
const PAGE: usize = 256 * 1024;
#[derive(Default)]
struct Inventory {
    rows: Vec<CatalogRow>,
    sizes: Vec<usize>,
    libraries: usize,
    used: usize,
    skipped: usize,
    examples: Vec<String>,
    exhausted: BTreeSet<&'static str>,
    notes: usize,
}
// Only a search-order hint. Never open these paths or infer a build from them.
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct DiskCache<T> {
    hints: Vec<(PathBuf, String)>,
    results: T,
}

impl Inventory {
    fn refusal(&mut self, path: &Path, reason: &'static str) {
        self.exhausted.insert(reason);
        if self.examples.len() < 3 {
            self.examples.push(
                format!("{reason} · {}", path.display())
                    .chars()
                    .take(320)
                    .collect(),
            );
        }
        self.skipped += 1;
    }
    fn admit(&mut self, path: &Path, entries: usize, count: usize, charge: usize) -> bool {
        if self.used + charge > BUDGET {
            self.refusal(path, "metadata");
        } else if entries + count > CATALOG_ENTRIES {
            self.refusal(path, "descriptors");
        } else {
            self.used += charge;
            return true;
        }
        false
    }
}

#[test]
fn exact_catalogue_limits() {
    let mut inv = Inventory::default();
    let path = Path::new("plugin");
    assert!(!inv.admit(path, CATALOG_ENTRIES - 1, 2, 1));
    assert!(inv.admit(path, CATALOG_ENTRIES - 1, 1, BUDGET));
    assert!(!inv.admit(path, 0, 1, 1));
    assert_eq!(inv.used, BUDGET);
    assert_eq!(inv.skipped, 2);
    assert_eq!(inv.exhausted, BTreeSet::from(["descriptors", "metadata"]));
}

struct Completed {
    catalog: Catalog,
    cache: Cache,
    inventory: Inventory,
}
pub(super) struct Scan {
    pub catalog: Catalog,
    pub(super) cache_path: PathBuf,
    cache: Cache,
    inventory: Inventory,
    required: BTreeSet<String>,
    generation: String,
    pending: Option<thread::JoinHandle<Completed>>,
}
#[test]
fn bounded_legacy_cache() {
    let path = std::env::temp_dir().join(session::uuid().unwrap());
    let mut file = fs::File::create_new(&path).unwrap();
    use std::io::Write;
    file.write_all(br#"{"a":{"Err":"Probe failed"}}"#).unwrap();
    let c = read_cache(&path).unwrap();
    assert!(c.hints.is_empty() && c.results["a"].is_err());
    file.set_len(CACHE_BYTES as u64 + 1).unwrap();
    assert_eq!(read_cache(&path).err().unwrap(), "Cache exceeds 20 MiB");
    fs::remove_file(path).unwrap();
}
fn read_cache(path: &Path) -> Result<DiskCache<Cache>> {
    use std::io::Read;
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(DiskCache::default());
    }
    if !path.is_file() {
        return Err("Expected regular cache file".into());
    }
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Expected regular cache file".into());
    }
    let mut b = Vec::new();
    file.take(CACHE_BYTES as u64 + 1)
        .read_to_end(&mut b)
        .map_err(|e| e.to_string())?;
    if b.len() > CACHE_BYTES {
        return Err("Cache exceeds 20 MiB".into());
    }
    serde_json::from_slice(&b)
        .or_else(|_| {
            serde_json::from_slice(&b).map(|results| DiskCache {
                hints: vec![],
                results,
            })
        })
        .map_err(|e| e.to_string())
}
pub(super) fn persist(path: &Path, value: &impl serde::Serialize) -> Result<()> {
    let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    persist_bytes(path, &bytes)
}
fn persist_bytes(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_added_extension(session::uuid()?);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    use std::io::Write;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .and_then(|_| fs::rename(&tmp, path))
        .and_then(|_| fs::File::open(path.parent().unwrap())?.sync_all())
        .map_err(|e| e.to_string())
}
pub(super) enum Folder {
    Trust(PathBuf),
    Forget(PathBuf),
}

// Imported sessions and per-session caches have no authority to extend the
// search path. Re-read under a short lock to merge concurrent studio changes.
fn preferences(edit: Option<Folder>, format: &str) -> Result<Vec<PathBuf>> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let root = ["SHOAL_PLUGIN_CONFIG_HOME", "XDG_CONFIG_HOME"]
        .into_iter()
        .filter_map(env::var_os)
        .map(PathBuf::from)
        .find(|p| p.is_absolute())
        .or_else(|| {
            home()
                .ok()
                .filter(|p| p.is_absolute())
                .map(|p| p.join(".config"))
        })
        .ok_or("Missing plugin configuration directory")?
        .join("shoal");
    let file = root.join(format!("{format}-folders.json"));
    let _lock = if edit.is_some() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&root)
            .map_err(|e| e.to_string())?;
        let lock = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(root.join("ladspa-folders.lock"))
            .map_err(|e| e.to_string())?;
        lock.try_lock()
            .map_err(|_| "Folder preferences busy · try again")?;
        Some(lock)
    } else {
        None
    };
    let mut paths: Vec<PathBuf> = if file.try_exists().map_err(|e| e.to_string())? {
        serde_json::from_slice(&store::read(&file)?)
            .map_err(|e| format!("Invalid {} · {e}", file.display()))?
    } else {
        vec![]
    };
    if paths.len() > 16
        || paths
            .iter()
            .any(|p| !p.is_absolute() || p.as_os_str().len() > 1024)
    {
        return Err(format!("Invalid folder list · {}", file.display()));
    }
    match edit {
        None => return Ok(paths),
        Some(Folder::Trust(path)) => {
            let path = if let Ok(rest) = path.strip_prefix("~") {
                home()?.join(rest)
            } else {
                path
            };
            if !path.is_absolute() || !path.is_dir() {
                return Err("Enter an existing absolute folder".into());
            }
            let path = path.canonicalize().map_err(|e| e.to_string())?;
            if paths.contains(&path) {
                return Ok(paths);
            }
            if path.to_str().is_none_or(|p| p.len() > 1024) || paths.len() >= 16 {
                return Err("Limit 16 folders · 1024 bytes per path".into());
            }
            paths.push(path);
        }
        Some(Folder::Forget(path)) => paths.retain(|p| *p != path),
    }
    persist(&file, &paths)?;
    Ok(paths)
}
impl Scan {
    pub fn new(path: &Path, session: &Session) -> Result<Self> {
        let mut s = Self {
            catalog: Catalog::default(),
            cache_path: path.with_extension("ladspa-cache"),
            cache: Cache::new(),
            inventory: Inventory::default(),
            required: BTreeSet::new(),
            generation: String::new(),
            pending: None,
        };
        s.prioritise(session);
        s.start(None, false, false)?;
        Ok(s)
    }
    pub fn prioritise(&mut self, session: &Session) {
        self.required = session
            .chains
            .iter()
            .flatten()
            .flat_map(|c| &c.processors)
            .map(|p| p.plugin.sha256.clone())
            .collect();
    }
    pub fn summary(&self) -> Value {
        let c = &self.catalog;
        let i = &self.inventory;
        json!({"generation":self.generation,"count":c.entries.len(),"libraries":i.libraries,"used":i.used,
            "limits":{"libraries":LIBRARIES,"entries":CATALOG_ENTRIES,"bytes":BUDGET},
            "skipped":i.skipped,"examples":i.examples,"exhausted":i.exhausted,"notes":i.notes,
            "folders":c.folders,"lv2_folders":c.lv2_folders,"vst3_folders":c.vst3_folders,"clap_folders":c.clap_folders,
            "diagnostics":c.diagnostics.iter().take(32).map(|s|s.chars().take(320).collect::<String>()).collect::<Vec<_>>()})
    }
    pub fn lookup(&self, msg: &Message) -> Result<Value> {
        if self.generation.is_empty() || msg.expect.as_deref() != Some(&self.generation) {
            return Err("Catalogue changed · select the plugin again".into());
        }
        let offset: usize = msg
            .argument
            .as_deref()
            .and_then(|s| s.parse().ok())
            .ok_or("Invalid catalogue offset")?;
        let mut reply = json!({"version":1,"code":0,"generation":self.generation,"offset":offset});
        if msg.op == "catalog-descriptor" {
            let (_, d) = self
                .catalog
                .entries
                .get(offset)
                .ok_or("Unknown catalogue entry")?;
            reply["descriptor"] = json!(d);
        } else {
            let i = &self.inventory;
            let mut bytes = 256;
            let mut end = offset;
            for n in i.sizes.get(offset..).ok_or("Unknown catalogue page")? {
                if bytes + n + 1 > PAGE {
                    break;
                }
                bytes += n + 1;
                end += 1;
            }
            if end == offset && end < i.rows.len() {
                return Err("Catalogue row exceeds page budget".into());
            }
            reply["count"] = json!(i.rows.len());
            reply["rows"] = json!(i.rows[offset..end]);
        }
        Ok(reply)
    }
    pub fn effect_folder(&mut self, folder: Folder, clap: bool) -> Result<()> {
        if self.busy() {
            return Err("Scan already running".into());
        }
        preferences(Some(folder), if clap { "clap" } else { "vst3" })?;
        self.start(None, false, false)
    }
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn start(&mut self, folder: Option<Folder>, retry: bool, lv2: bool) -> Result<()> {
        if self.busy() {
            return Err("Scan already running".into());
        }
        let (a, b) = if lv2 { (None, folder) } else { (folder, None) };
        self.catalog.folders = preferences(a, "ladspa")?;
        if cfg!(feature = "lv2") {
            self.catalog.lv2_folders = preferences(b, "lv2")?;
            self.catalog.vst3_folders = preferences(None, "vst3")?;
            self.catalog.clap_folders = preferences(None, "clap")?;
        }

        let mut cache = std::mem::take(&mut self.cache);
        let catalog = Catalog {
            folders: self.catalog.folders.clone(),
            lv2_folders: self.catalog.lv2_folders.clone(),
            vst3_folders: self.catalog.vst3_folders.clone(),
            clap_folders: self.catalog.clap_folders.clone(),
            ..Default::default()
        };
        let mut preferred: BTreeSet<_> = self
            .catalog
            .entries
            .iter()
            .filter(|(_, d)| self.required.contains(&d.sha256))
            .map(|(p, _)| p.clone())
            .collect();
        let required = self.required.clone();
        let cache_path = self.cache_path.clone();
        let cold = self.generation.is_empty() || cache.is_empty();
        self.pending = Some(thread::spawn(move || {
            let mut catalog = catalog;
            if cold {
                match read_cache(&cache_path) {
                    Ok(c) => {
                        preferred.extend(
                            c.hints
                                .into_iter()
                                .filter(|(_, hash)| required.contains(hash))
                                .map(|(path, _)| path),
                        );
                        cache = c.results;
                    }
                    Err(e) => catalog
                        .diagnostics
                        .push(format!("Rebuilding discovery cache · {e}")),
                }
            }
            if retry {
                cache.retain(|_, r| r.is_ok());
            }
            let mut done = scan(catalog, cache, &required, &preferred);
            let hints = done
                .inventory
                .rows
                .iter()
                .map(|row| (row.path.clone(), row.sha256.clone()))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let saved = serde_json::to_vec(&DiskCache {
                hints,
                results: &done.cache,
            })
            .map_err(|e| e.to_string())
            .and_then(|b| {
                if b.len() > CACHE_BYTES {
                    return Err("Cache exceeds 20 MiB".into());
                }
                persist_bytes(&cache_path, &b)
            });
            if let Err(e) = saved {
                done.catalog
                    .diagnostics
                    .insert(0, format!("Catalog save failed · {e}"));
            }
            done.inventory.notes = done.catalog.diagnostics.len();
            done.catalog
                .diagnostics
                .sort_by_key(|s| s.starts_with("Shared ID") || s.starts_with("Ambiguous "));
            done.catalog.diagnostics.truncate(32);
            done
        }));
        Ok(())
    }
    pub fn poll(&mut self) -> bool {
        if !self.pending.as_ref().is_some_and(|t| t.is_finished()) {
            return false;
        }
        match (self.pending.take().unwrap().join(), session::uuid()) {
            (Ok(done), Ok(generation)) => {
                self.catalog = done.catalog;
                self.cache = done.cache;
                self.inventory = done.inventory;
                self.generation = generation;
            }
            _ => {
                self.catalog
                    .diagnostics
                    .insert(0, "Discovery interrupted · rescan".into());
                self.inventory.notes += 1;
            }
        }
        true
    }
}
fn home() -> Result<PathBuf> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or("Missing HOME".into())
}
fn scan(
    mut c: Catalog,
    mut cache: Cache,
    required: &BTreeSet<String>,
    preferred: &BTreeSet<PathBuf>,
) -> Completed {
    let mut files = BTreeSet::new();
    let mut dirs = c.folders.clone();
    if let Ok(p) = home() {
        dirs.push(p.join(".ladspa"))
    }
    if let Some(paths) = env::var_os("LADSPA_PATH") {
        dirs.extend(env::split_paths(&paths))
    }
    dirs.extend(
        [
            "/usr/lib/ladspa",
            "/usr/local/lib/ladspa",
            "/usr/lib64/ladspa",
        ]
        .map(PathBuf::from),
    );
    for dir in dirs.into_iter().filter(|p| p.is_absolute()).take(128) {
        let custom = c.folders.contains(&dir);
        if custom && (dir.canonicalize().as_ref().ok() != Some(&dir) || !dir.is_dir()) {
            c.diagnostics.push(format!(
                "Trusted folder missing or redirected · {}",
                dir.display()
            ));
            continue;
        }
        for f in fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .take(4096)
            .flatten()
        {
            if f.path().extension().is_some_and(|x| x == "so")
                && let Ok(p) = f.path().canonicalize()
                && (!custom || p.parent() == Some(dir.as_path()))
                && p.is_file()
                && p.to_str().is_some_and(|p| p.len() <= 1024)
            {
                files.insert(p);
            }
        }
    }
    #[cfg(feature = "lv2")]
    {
        let mut roots = c.lv2_folders.clone();
        if let Ok(p) = home() {
            roots.push(p.join(".lv2"))
        }
        if let Some(v) = env::var_os("LV2_PATH") {
            roots.extend(env::split_paths(&v))
        }
        roots.extend(["/usr/lib/lv2", "/usr/local/lib/lv2", "/usr/lib64/lv2"].map(PathBuf::from));
        for root in roots.into_iter().filter(|p| p.is_absolute()).take(128) {
            let custom = c.lv2_folders.contains(&root);
            if custom && (root.canonicalize().ok().as_ref() != Some(&root) || !root.is_dir()) {
                c.diagnostics.push(format!(
                    "Missing or redirected LV2 folder · {}",
                    root.display()
                ));
                continue;
            }
            let Ok(root) = root.canonicalize() else {
                continue;
            };
            let bundles = if root.extension().is_some_and(|s| s == "lv2") {
                vec![root]
            } else {
                fs::read_dir(root)
                    .into_iter()
                    .flatten()
                    .take(4096)
                    .flatten()
                    .map(|f| f.path())
                    .collect()
            };
            for path in bundles {
                if path.extension().is_some_and(|s| s == "lv2")
                    && path.to_str().is_some_and(|s| s.len() <= 1024)
                    && !path.is_symlink()
                    && (custom
                        || fs::read_dir(&path)
                            .into_iter()
                            .flatten()
                            .take(256)
                            .flatten()
                            .any(|f| f.path().extension().is_some_and(|s| s == "so")))
                {
                    files.insert(path);
                }
            }
        }
    }
    // Keep established LADSPA/LV2 installations first under catalog pressure.
    #[allow(unused_mut)]
    let mut files: Vec<_> = files.into_iter().collect();
    #[cfg(feature = "lv2")]
    files.extend(modern_files(&mut c));
    let mut seen = HashSet::new();
    let mut kept = HashSet::new();
    let mut inv = Inventory::default();
    files.sort_by_key(|p| !preferred.contains(p));
    for path in files.iter().skip(LIBRARIES) {
        inv.refusal(path, "libraries");
    }
    let mut builds = Vec::new();
    for path in files.into_iter().take(LIBRARIES) {
        inv.libraries += 1;
        let result = if path.is_dir() {
            #[cfg(feature = "lv2")]
            {
                shoal::plugins::bundle_fingerprint(&path)
            }
            #[cfg(not(feature = "lv2"))]
            {
                continue;
            }
        } else {
            fs::File::open(&path)
                .map_err(|e| e.to_string())
                .and_then(|mut f| fingerprint(&mut f))
                .map(|hash| (hash, false))
        };

        let (hash, bridged) = match result {
            Ok(hash) => hash,
            Err(reason) => {
                c.diagnostics
                    .push(format!("Unreadable {} · {reason}", path.display()));
                continue;
            }
        };
        // Event support changes the signature and eligibility of modern plugins.
        builds.push((path, hash, bridged));
    }
    // On cold startup admit the session's exact builds before optional entries.
    // Paths still have to be discovered in trusted roots and fingerprinted.
    builds.sort_by_key(|(_, hash, _)| !required.contains(hash));
    for (path, hash, bridged) in builds {
        let cache_key = if matches!(
            path.extension().and_then(|s| s.to_str()),
            Some("vst3" | "clap")
        ) {
            format!("events-2-{hash}")
        } else {
            hash.clone()
        };
        if cache.get(&cache_key).is_some_and(|r| match r {
            Ok(ds) => !valid_descriptors(ds, &hash),
            Err(e) => e.len() > 1024,
        }) {
            cache.remove(&cache_key);
        }
        let result = cached_probe(&mut cache, cache_key.clone(), bridged, |seconds| {
            probe(&path, &hash, seconds)
        });
        let charge = serde_json::to_vec(&result).unwrap().len()
            + path.as_os_str().len() * result.as_ref().map_or(1, Vec::len);
        let count = result.as_ref().map_or(0, Vec::len);
        if !inv.admit(&path, c.entries.len(), count, charge) {
            // A full catalogue must never trigger retries of known probe failures.
            if result.is_err() {
                kept.insert(cache_key);
            } else if !kept.contains(&cache_key) {
                cache.remove(&cache_key);
            }
            continue;
        }
        kept.insert(cache_key);
        match result {
            Err(reason) => c
                .diagnostics
                .push(format!("Quarantined {} · {reason}", path.display())),
            Ok(list) => {
                for d in list {
                    if !seen.insert(if d.metadata.is_some() {
                        format!("{}:{}", d.format, d.label)
                    } else {
                        d.uid.to_string()
                    }) {
                        c.diagnostics.push(if d.metadata.is_some() {
                            format!("Ambiguous {} ID · {}", d.format, d.label)
                        } else {
                            format!("Shared ID {} · verify label and file · {}", d.uid, d.label)
                        })
                    }
                    c.entries.push((path.clone(), d.clone()))
                }
            }
        }
    }
    cache.retain(|key, _| kept.contains(key));
    for (path, d) in &c.entries {
        let row = CatalogRow {
            path: path.clone(),
            name: d.name.clone(),
            maker: d.maker.clone(),
            label: d.label.clone(),
            format: d.format.clone(),
            uid: d.uid,
            sha256: d.sha256.clone(),
            inputs: d.audio(true).count(),
            outputs: d.audio(false).count(),
            midi: d.midi(),
            editor: d.metadata.as_ref().is_some_and(|m| m.editor == Some(true)),
            ambiguous: c.resolve(d).is_err(),
        };
        inv.sizes.push(serde_json::to_vec(&row).unwrap().len());
        inv.rows.push(row);
    }
    Completed {
        catalog: c,
        cache,
        inventory: inv,
    }
}
fn cached_probe(
    cache: &mut Cache,
    key: String,
    bridged: bool,
    run: impl FnOnce(u64) -> Result<Vec<Descriptor>>,
) -> &mut Result<Vec<Descriptor>> {
    // Wine startup can consume most of the old deadline. Migrate only this
    // refusal, keeping crashes and subsequent timeouts quarantined.
    if bridged && matches!(cache.get(&key), Some(Err(reason)) if reason == "Probe timeout · 5 s") {
        cache.remove(&key);
    }
    cache
        .entry(key)
        .or_insert_with(|| run(if bridged { 15 } else { 5 }))
}

#[test]
fn retry_only_legacy_bridge_timeout() {
    let mut cache = Cache::new();
    for (bridged, reason, retry) in [
        (false, "Probe timeout · 5 s", false),
        (true, "Probe timeout · 5 s", true),
        (true, "Probe timeout · 15 s", false),
        (true, "Probe failed", false),
    ] {
        cache.insert("key".into(), Err(reason.into()));
        let result = cached_probe(&mut cache, "key".into(), bridged, |seconds| {
            assert_eq!(seconds, 15);
            Ok(vec![])
        });
        assert_eq!(result.is_ok(), retry);
        cached_probe(&mut cache, "key".into(), bridged, |_| panic!("cached"))
            .as_ref()
            .ok();
    }
    cached_probe(&mut cache, "native".into(), false, |seconds| {
        assert_eq!(seconds, 5);
        Ok(vec![])
    })
    .as_ref()
    .unwrap();
}

fn valid_descriptors(ds: &[Descriptor], hash: &str) -> bool {
    (1..=64).contains(&ds.len()) && ds.iter().all(|d| d.sha256 == hash && d.validate().is_ok())
}

fn probe(path: &Path, hash: &str, seconds: u64) -> Result<Vec<Descriptor>> {
    let mut child = helper()?
        .arg("probe")
        .arg(path)
        .arg(hash)
        .stdin(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let read = thread::spawn(move || ipc::read(&mut reader));
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Ok(Some(status)) = child.try_wait()
            && read.is_finished()
        {
            let bytes = read
                .join()
                .map_err(|_| "Probe interrupted")?
                .map_err(|_| format!("Probe {status}"))?;
            if !status.success() {
                let v: Value = serde_json::from_slice(&bytes).unwrap_or_default();
                let reason: String = v["error"]
                    .as_str()
                    .unwrap_or("Invalid descriptor")
                    .chars()
                    .take(160)
                    .collect();
                return Err(format!("Probe {status} · {reason}"));
            }
            let ds: Vec<Descriptor> = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            if !valid_descriptors(&ds, hash) {
                return Err("Invalid descriptors".into());
            }
            return Ok(ds);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("Probe timeout · {seconds} s"));
        }
        thread::sleep(Duration::from_millis(10))
    }
}

#[cfg(feature = "lv2")]
fn modern_files(c: &mut Catalog) -> BTreeSet<PathBuf> {
    let mut files = BTreeSet::new();
    for ext in ["vst3", "clap"] {
        let mut roots = vec![];
        for dir in if ext == "clap" {
            &c.clap_folders
        } else {
            &c.vst3_folders
        } {
            if dir.canonicalize().as_ref().ok() == Some(dir) && dir.is_dir() {
                roots.push(dir.clone());
            } else {
                c.diagnostics.push(format!(
                    "Missing or redirected {ext} folder · {}",
                    dir.display()
                ));
            }
        }
        if let Ok(h) = home() {
            roots.push(h.join(format!(".{ext}")));
        }
        if let Some(paths) = env::var_os(format!("{}_PATH", ext.to_uppercase())) {
            roots.extend(env::split_paths(&paths))
        }
        for lib in ["/usr/local/lib", "/usr/lib", "/usr/lib64"] {
            roots.push(Path::new(lib).join(ext))
        }
        let mut left = 8192;
        let mut dirs: Vec<_> = roots
            .into_iter()
            .filter(|p| p.is_absolute())
            .take(128)
            .filter_map(|p| p.canonicalize().ok().map(|x| (x, 0)))
            .collect();
        let mut seen = HashSet::new();
        while let Some((dir, depth)) = dirs.pop() {
            if !seen.insert(dir.clone()) {
                continue;
            }
            for f in fs::read_dir(dir).into_iter().flatten().flatten() {
                if left == 0 {
                    break;
                }
                left -= 1;
                let Ok(kind) = f.file_type() else { continue };
                let p = f.path();
                if p.to_str().is_none_or(|s| s.len() > 1024) {
                    continue;
                }
                if p.extension().is_some_and(|x| x == ext) {
                    if (ext == "vst3" && kind.is_dir()) || (ext == "clap" && kind.is_file()) {
                        files.insert(p);
                    }
                } else if kind.is_dir() && depth < 8 {
                    dirs.push((p, depth + 1));
                }
            }
        }
    }
    files
}
