//! Serialize probes away from the coordinator. Cache success and quarantine
//! failures by bytes, never by a document-supplied location.
use super::*;
use std::{collections::BTreeSet, env, fs, io::BufReader, thread};
type Cache = HashMap<String, Result<Vec<Descriptor>>>;
pub(super) struct Scan {
    pub catalog: Catalog,
    settings: PathBuf,
    cache: Cache,
    pending: Option<thread::JoinHandle<(Catalog, Cache)>>,
}
pub(super) fn persist(path: &Path, value: &impl serde::Serialize) -> Result<()> {
    let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    let tmp = path.with_added_extension(session::uuid()?);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    use std::io::Write;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .and_then(|_| fs::rename(&tmp, path))
        .and_then(|_| fs::File::open(path.parent().unwrap())?.sync_all())
        .map_err(|e| e.to_string())
}
impl Scan {
    pub fn new(path: &Path) -> Result<Self> {
        let settings = path.with_extension("ladspa");
        let mut s = Self {
            catalog: Catalog::default(),
            settings,
            cache: Cache::new(),
            pending: None,
        };
        if s.settings.exists() {
            (s.catalog.folders, s.cache) =
                serde_json::from_slice(&store::read(&s.settings)?).map_err(|e| e.to_string())?;
        }
        s.start(None, false)?;
        Ok(s)
    }
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn start(&mut self, folder: Option<PathBuf>, retry: bool) -> Result<()> {
        if self.busy() {
            return Err("Scan already running".into());
        }
        if let Some(path) = folder {
            let path = if let Ok(rest) = path.strip_prefix("~") {
                home()?.join(rest)
            } else {
                path
            };
            if !path.is_absolute()
                || !path.is_dir()
                || path.as_os_str().len() > 1024
                || self.catalog.folders.len() >= 16
            {
                return Err("Enter an existing absolute folder · limit 16".into());
            }
            let path = path.canonicalize().map_err(|e| e.to_string())?;
            if !self.catalog.folders.contains(&path) {
                self.catalog.folders.push(path)
            }
        }
        let mut cache = std::mem::take(&mut self.cache);
        if retry {
            cache.retain(|_, r| r.is_ok());
        }
        let folders = self.catalog.folders.clone();
        self.pending = Some(thread::spawn(move || scan(folders, cache)));
        Ok(())
    }
    pub fn poll(&mut self) -> bool {
        if !self.pending.as_ref().is_some_and(|t| t.is_finished()) {
            return false;
        }
        let folders = self.catalog.folders.clone();
        (self.catalog, self.cache) = self.pending.take().unwrap().join().unwrap_or_else(|_| {
            (
                Catalog {
                    folders,
                    diagnostics: vec!["Discovery interrupted".into()],
                    entries: vec![],
                },
                Cache::new(),
            )
        });
        if let Err(e) = persist(&self.settings, &(&self.catalog.folders, &self.cache)) {
            self.catalog
                .diagnostics
                .push(format!("Catalog save failed · {e}"))
        }
        true
    }
}
fn home() -> Result<PathBuf> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or("Missing HOME".into())
}
fn scan(folders: Vec<PathBuf>, mut cache: Cache) -> (Catalog, Cache) {
    let mut files = BTreeSet::new();
    let mut dirs = folders.clone();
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
    let mut c = Catalog {
        folders,
        ..Default::default()
    };
    for dir in dirs.into_iter().filter(|p| p.is_absolute()).take(128) {
        for f in fs::read_dir(dir).into_iter().flatten().take(4096).flatten() {
            if f.path().extension().is_some_and(|x| x == "so")
                && let Ok(p) = f.path().canonicalize()
                && p.is_file()
                && p.to_str().is_some_and(|p| p.len() <= 1024)
            {
                files.insert(p);
            }
        }
    }
    let mut seen = HashSet::new();
    let mut used = 0;
    let mut kept = Cache::new();
    if files.len() > 256 {
        c.diagnostics.push("Scan limited to 256 libraries".into())
    }
    for path in files.into_iter().take(256) {
        let Ok(hash) = fs::File::open(&path)
            .map_err(|e| e.to_string())
            .and_then(|mut f| fingerprint(&mut f))
        else {
            c.diagnostics.push(format!("Unreadable {}", path.display()));
            continue;
        };
        let result = cache
            .entry(hash.clone())
            .or_insert_with(|| probe(&path, &hash));
        used += serde_json::to_vec(&result).unwrap().len()
            + path.as_os_str().len() * result.as_ref().map_or(1, Vec::len);
        if used > 512 * 1024 {
            c.diagnostics.push("Catalog budget exhausted".into());
            break;
        }
        kept.insert(hash, result.clone());
        match result {
            Err(reason) => c
                .diagnostics
                .push(format!("Quarantined {} · {reason}", path.display())),
            Ok(list) => {
                for d in list {
                    if !seen.insert(d.uid) {
                        c.diagnostics.push(format!(
                            "Shared ID {} · verify label and file · {}",
                            d.uid, d.label
                        ))
                    }
                    c.entries.push((path.clone(), d.clone()))
                }
            }
        }
    }
    (c, kept)
}
fn probe(path: &Path, hash: &str) -> Result<Vec<Descriptor>> {
    let mut child = helper()?
        .arg("probe")
        .arg(path)
        .arg(hash)
        .stdin(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let read = thread::spawn(move || ipc::read(&mut reader));
    let deadline = Instant::now() + Duration::from_secs(5);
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
            if ds.is_empty()
                || ds.len() > 64
                || ds.iter().any(|d| d.sha256 != hash || d.validate().is_err())
            {
                return Err("Invalid descriptors".into());
            }
            return Ok(ds);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Probe timeout · 5 s".into());
        }
        thread::sleep(Duration::from_millis(10))
    }
}
