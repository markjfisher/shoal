//! GUI-only preferences. Never send a layout to the service or use it for restore.
use crate::session::{Session, store};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use shoal::{dsp::Id, plugins::Instance};
use std::path::Path;

type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    pub key: String,
    pub alias: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Layout {
    session: String,
    processor: Id,
    signature: String,
    pins: Vec<Pin>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    layouts: Vec<Layout>,
}

impl File {
    fn load(path: &Path) -> Result<Self> {
        if !path.try_exists().map_err(|e| e.to_string())? {
            return Ok(Self {
                version: 1,
                layouts: vec![],
            });
        }
        let file: Self = serde_json::from_slice(&store::read(path)?).map_err(|e| e.to_string())?;
        if file.version != 1 {
            return Err("Unsupported parameter preferences version".into());
        }
        Ok(file)
    }
    fn replace(&mut self, layout: Layout) {
        self.layouts.retain(|x| {
            x.session != layout.session
                || x.processor != layout.processor
                || x.signature != layout.signature
        });
        if !layout.pins.is_empty() {
            self.layouts.push(layout);
        }
    }
    fn write(&self, path: &Path) -> Result<()> {
        store::save_pins(path, &serde_json::to_vec(self).map_err(|e| e.to_string())?)
    }
}

pub fn signature(t: &Instance) -> String {
    format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&t.plugin).expect("serializable descriptor"))
    )
}

#[derive(Default)]
pub struct Store {
    #[cfg(test)]
    pub path: Option<std::path::PathBuf>,
    file: Option<File>,
    pub generation: u64,
    pub error: Option<String>,
    pub notice: Option<String>,
    pending: Option<CopyPlan>,
}

// Template::copy preserves processor order even for nested racks. Keep the
// snapshot at click time, but wait for both acceptance and the published IDs.
struct CopyPlan {
    session: String,
    revision: u64,
    existing: Vec<Id>,
    targets: Option<Vec<Id>>,
    sources: Vec<Id>,
    layouts: Vec<Layout>,
    accepted: bool,
}

impl Store {
    fn path(&self) -> Result<std::path::PathBuf> {
        #[cfg(test)]
        if let Some(path) = &self.path {
            return Ok(path.clone());
        }
        store::pins_path()
    }
    fn report(&mut self, e: String) {
        let message = format!("Parameter preferences · {e}");
        self.notice = Some(message.clone());
        self.error = Some(message);
    }
    fn load(&mut self) {
        if self.file.is_none() && self.error.is_none() {
            match self.path().and_then(|path| File::load(&path)) {
                Ok(f) => self.file = Some(f),
                Err(e) => self.report(e),
            }
        }
    }
    pub fn get(&mut self, session: &str, id: Id, sig: &str) -> (Vec<Pin>, bool) {
        self.load();
        let mut stale = false;
        let mut pins = vec![];
        for x in self
            .file
            .iter()
            .flat_map(|f| &f.layouts)
            .filter(|x| x.session == session && x.processor == id)
        {
            if x.signature == sig {
                pins = x.pins.clone()
            } else {
                stale = true
            }
        }
        (pins, stale)
    }
    fn commit(&mut self, changes: Vec<Layout>) {
        let result = self.path().and_then(|path| {
            let mut f = File::load(&path)?;
            for l in changes {
                f.replace(l);
            }
            f.write(&path)?;
            Ok(f)
        });
        match result {
            Ok(f) => {
                self.file = Some(f);
                self.generation += 1;
                self.error = None;
            }
            Err(e) => self.report(e),
        }
    }
    pub fn set(&mut self, session: &str, processor: Id, signature: &str, pins: Vec<Pin>) {
        self.commit(vec![Layout {
            session: session.into(),
            processor,
            signature: signature.into(),
            pins,
        }]);
    }
    pub fn duplicate_rack(&mut self, doc: &Session, rack: Id) {
        if let Some(c) = doc.chains.iter().flatten().find(|c| c.rack == rack) {
            self.snapshot(doc, c.processors.iter().map(|t| t.id).collect(), None);
        }
    }
    pub fn snapshot(&mut self, doc: &Session, sources: Vec<Id>, targets: Option<Vec<Id>>) {
        self.load();
        let layouts: Vec<_> = self
            .file
            .iter()
            .flat_map(|f| &f.layouts)
            .filter(|l| l.session == doc.uuid && sources.contains(&l.processor))
            .cloned()
            .collect();
        self.pending = (!layouts.is_empty()).then(|| CopyPlan {
            session: doc.uuid.clone(),
            revision: doc.revision,
            existing: doc.chains.iter().flatten().map(|c| c.rack).collect(),
            sources,
            targets,
            layouts,
            accepted: false,
        });
    }
    pub fn observe(&mut self, doc: &Session, complete: bool, failed: bool) {
        let Some(plan) = &mut self.pending else {
            return;
        };
        if failed || doc.uuid != plan.session {
            self.pending = None;
            return;
        }
        plan.accepted |= complete;
        if !plan.accepted || doc.revision <= plan.revision {
            return;
        }
        let plan = self.pending.take().unwrap();
        let chains = || doc.chains.iter().flatten();
        let targets = plan.targets.unwrap_or_else(|| {
            let mut added = chains().filter(|c| !plan.existing.contains(&c.rack));
            match (added.next(), added.next()) {
                (Some(c), None) => c.processors.iter().map(|t| t.id).collect(),
                _ => vec![],
            }
        });
        let find = |id: &Id| chains().flat_map(|c| &c.processors).find(|t| t.id == *id);
        if targets.len() != plan.sources.len()
            || plan.sources.iter().zip(&targets).any(|(a, b)| {
                a == b || !matches!((find(a),find(b)), (Some(x),Some(y)) if x.plugin==y.plugin)
            })
        {
            self.report("Could not match duplicated processors".into());
            return;
        }
        self.commit(
            plan.layouts
                .into_iter()
                .map(|mut l| {
                    l.processor = targets[plan
                        .sources
                        .iter()
                        .position(|id| *id == l.processor)
                        .unwrap()];
                    l
                })
                .collect(),
        );
    }
}
