//! Studio-independent, explicitly managed virtual stereo devices.
use super::*;
use serde::{Deserialize, Serialize};
mod native;

const SINK: &str = "Audio/Sink";
const MIC: &str = "Audio/Source/Virtual";
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Device {
    uuid: String,
    name: String,
    label: String,
    class: String,
    channels: [String; 2],
    channel_volumes: Option<bool>,
    passthrough: Option<bool>,
    imported: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<PathBuf>,
    enabled: bool,
}
#[derive(Default)]
struct Action {
    create: HashSet<String>,
    remove: HashMap<String, u64>,
}

impl Device {
    fn new(name: String, label: String, class: String) -> Result<Self> {
        let d = Self {
            uuid: session::uuid()?,
            name,
            label,
            class,
            channels: ["FL".into(), "FR".into()],
            channel_volumes: Some(true),
            passthrough: Some(true),
            imported: false,
            source: None,
            enabled: true,
        };
        d.validate()?;
        Ok(d)
    }
    fn validate(&self) -> Result<()> {
        session::text(&self.label)?;
        if self.imported != self.source.is_some() {
            return Err("Missing or inconsistent virtual device import source".into());
        }
        if let Some(path) = &self.source {
            migration::validate_path(path)?;
        }
        if self.name.is_empty()
            || self.name.len() > 96
            || !self
                .name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
            || self.name.starts_with("shoal-")
        {
            return Err("Use up to 96 letters, digits, periods, dashes or underscores for the PipeWire name. shoal- is reserved.".into());
        }
        if self.label.trim() != self.label
            || self.label.len() > 128
            || !matches!(self.class.as_str(), SINK | MIC)
            || self.channels != ["FL", "FR"]
            || self.uuid.len() != 36
            || !self.uuid.bytes().enumerate().all(|(i, b)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    b == b'-'
                } else {
                    b.is_ascii_hexdigit()
                }
            })
        {
            return Err(format!(
                "{} · invalid device identity, label or stereo format",
                self.name
            ));
        }
        Ok(())
    }
}
impl Action {
    fn restore(devices: &[Device]) -> Self {
        Self {
            create: devices
                .iter()
                .filter(|d| d.enabled)
                .map(|d| d.uuid.clone())
                .collect(),
            ..Default::default()
        }
    }
}
const MAX: usize = 64;
#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Library {
    devices: Vec<Device>,
}
impl Library {
    fn validate(&self) -> Result<()> {
        let mut names = HashSet::new();
        let mut ids = HashSet::new();
        if self.devices.len() > MAX {
            return Err(format!("Up to {MAX} virtual devices"));
        }
        for d in &self.devices {
            d.validate()?;
            if !names.insert(&d.name) || !ids.insert(&d.uuid) {
                return Err(format!("Duplicate virtual device · {}", d.name));
            }
        }
        Ok(())
    }
    fn load() -> Result<Self> {
        let path = store::device_path()?;
        if !path.try_exists().map_err(|e| e.to_string())? {
            return Ok(Self::default());
        }
        let mut data: Self = serde_json::from_slice(&store::read(&path)?)
            .map_err(|e| format!("{} · {e}", path.display()))?;
        // The original importer accepted exactly one path and stored no provenance.
        for d in &mut data.devices {
            if d.imported && d.source.is_none() {
                let config = path
                    .parent()
                    .and_then(Path::parent)
                    .ok_or("Missing config root")?;
                d.source = Some(config.join("pipewire/pipewire.conf.d/99-custom-sinks.conf"));
            }
        }
        data.validate()?;
        Ok(data)
    }
    fn save(&self, previous: &Self) -> Result<()> {
        self.validate()?;
        let path = store::device_path()?;
        let exists = path.try_exists().map_err(|e| e.to_string())?;
        if Self::load()? != *previous {
            return Err("Device definitions changed on disk · reopen the studio".into());
        }
        store::save_devices(
            &path,
            &serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?,
            exists,
        )
    }
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Edit {
    Create {
        name: String,
        label: String,
        class: String,
    },
    Rename {
        uuid: String,
        label: String,
    },
    MonitorChannels {
        uuid: String,
        linked: bool,
    },
    Remove {
        uuid: String,
    },
    Retry {
        uuid: String,
    },
    Inspect {
        source: PathBuf,
    },
    Stage {
        source: PathBuf,
        digest: String,
        names: Option<Vec<String>>,
    },
    Activate {
        source: PathBuf,
    },
    Deactivate {
        source: PathBuf,
    },
    Refresh,
}
#[derive(Default)]
pub(super) struct Devices {
    pub(super) generation: u64,
    library: Library,
    observed: native::Observed,
    job: Option<std::thread::JoinHandle<Result<native::Observed>>>,
    removing: HashMap<String, u64>,
    forget: Option<String>,
    error: Option<String>,
}
impl Devices {
    fn begin(&mut self, sup: &muted::Supervisor, remote: &Path, action: Action) -> Result<()> {
        if self.library.devices.is_empty() {
            self.observed = Default::default();
            return Ok(());
        }
        self.spawn(sup.verified_socket(remote)?, action)
    }
    fn spawn(&mut self, socket: std::os::unix::net::UnixStream, action: Action) -> Result<()> {
        let devices = self.library.devices.clone();
        let removing = action.remove.clone();
        self.job = Some(
            std::thread::Builder::new()
                .name("shoal-devices".into())
                .spawn(move || native::apply(socket, &devices, &action))
                .map_err(|e| e.to_string())?,
        );
        self.removing = removing;
        Ok(())
    }
    fn commit(&mut self, next: Library) -> Result<()> {
        if self.library != next {
            next.save(&self.library)?;
            self.library = next;
        }
        Ok(())
    }
    fn complete(&mut self) -> Result<()> {
        self.removing.clear();
        let forget = self.forget.take();
        self.observed = self
            .job
            .take()
            .unwrap()
            .join()
            .map_err(|_| "Virtual device operation failed")??;
        if let Some(id) = forget
            && !self.observed.owned.contains_key(&id)
        {
            let mut next = self.library.clone();
            next.devices.retain(|d| d.uuid != id);
            self.commit(next)?;
        }
        Ok(())
    }
    pub(super) fn restoring(&self) -> bool {
        self.job.is_some() && self.removing.is_empty()
    }
    pub(super) fn retiring(&self, graph: &Graph, row: &Row) -> bool {
        !self.removing.is_empty()
            && row
                .instances()
                .iter()
                .filter_map(|m| m.pair)
                .any(|Pair((src, _), (dst, _))| {
                    graph.cards.iter().any(|c| {
                        (c.node.key == src || c.node.key == dst)
                            && c.node
                                .record
                                .serial
                                .is_some_and(|s| self.removing.values().any(|v| *v == s))
                    })
                })
    }
    pub(super) fn status(&self, graph: Option<&Graph>) -> Value {
        let mut owned = self.observed.owned.clone();
        owned.retain(|_, serial| {
            graph.is_some_and(|g| {
                g.cards
                    .iter()
                    .any(|c| c.node.record.serial == Some(*serial))
            })
        });
        json!({"devices":self.library.devices,"owned":owned,"removing":self.removing,"busy":self.job.is_some(),"error":self.error,"issues":self.observed.issues})
    }
    fn edit(
        &mut self,
        edit: Edit,
        g: &Graph,
        sup: &muted::Supervisor,
        remote: &Path,
    ) -> Result<Value> {
        if self.job.is_some() {
            return Err("Waiting for PipeWire".into());
        }
        let mut next = self.library.clone();
        let mut action = Action::default();
        let mut forget = None;
        let present = |name: &str| {
            g.cards
                .iter()
                .any(|c| matches!(&c.node.record.facts,Facts::Node{name:Some(n),..} if n==name))
        };
        let absent = |name: &str| {
            if present(name) {
                Err(format!(
                    "{name} is still present · leave the existing device untouched"
                ))
            } else {
                Ok(())
            }
        };
        let find = |id: &str| {
            next.devices
                .iter()
                .position(|d| d.uuid == id)
                .ok_or("Definition changed · refresh devices")
        };
        match edit {
            Edit::Create { name, label, class } => {
                let d = Device::new(name, label, class)?;
                absent(&d.name)?;
                action.create.insert(d.uuid.clone());
                next.devices.push(d);
            }
            Edit::Rename { uuid, label } => {
                let i = find(&uuid)?;
                next.devices[i].label = label;
                self.commit(next)?;
                return Ok(json!("Display name saved"));
            }
            Edit::MonitorChannels { uuid, linked } => {
                let i = find(&uuid)?;
                let d = &mut next.devices[i];
                if !d.imported
                    || d.class != SINK
                    || d.enabled
                    || self.observed.owned.contains_key(&uuid)
                {
                    return Err(
                        "Only inactive imported playback devices can change monitor settings"
                            .into(),
                    );
                }
                d.channel_volumes = Some(linked);
                self.commit(next)?;
                return Ok(json!("Monitor setting saved for activation"));
            }
            Edit::Retry { uuid } => {
                let i = find(&uuid)?;
                let d = &mut next.devices[i];
                if !d.enabled {
                    return Err("Use Activate for staged definitions".into());
                }
                absent(&d.name)?;
                action.create.insert(uuid);
            }
            Edit::Remove { uuid } => {
                let i = find(&uuid)?;
                let d = &mut next.devices[i];
                if let Some(&serial) = self.observed.owned.get(&uuid)
                    && present(&d.name)
                {
                    action.remove.insert(uuid.clone(), serial);
                    forget = Some(uuid);
                    d.enabled = false;
                } else {
                    next.devices.remove(i);
                }
            }
            Edit::Inspect { source } => return migration::preview(&source),
            Edit::Stage {
                source,
                digest,
                names,
            } => {
                let (batch, hash) = migration::read(&source)?;
                if hash != digest {
                    return Err("Drop-in changed · preview again".into());
                }
                next.devices.extend(migration::selected(batch, names)?);
                next.validate()?;
                self.commit(next)?;
                return Ok(json!("Staged · external devices unchanged"));
            }
            Edit::Activate { source } => {
                migration::validate_path(&source)?;
                if let Some(loaded) = migration::configured_path(&source)? {
                    return Err(format!(
                        "Back up and disable {} and reload PipeWire first",
                        loaded.display()
                    ));
                }
                for d in next
                    .devices
                    .iter_mut()
                    .filter(|d| d.source.as_ref() == Some(&source) && !d.enabled)
                {
                    absent(&d.name)?;
                    d.enabled = true;
                    action.create.insert(d.uuid.clone());
                }
                if action.create.is_empty() {
                    return Err("No staged devices from this file".into());
                }
            }
            Edit::Deactivate { source } => {
                let mut found = false;
                for d in next
                    .devices
                    .iter_mut()
                    .filter(|d| d.source.as_ref() == Some(&source))
                {
                    found = true;
                    if let Some(&serial) = self.observed.owned.get(&d.uuid) {
                        action.remove.insert(d.uuid.clone(), serial);
                    }
                    d.enabled = false;
                }
                if !found {
                    return Err("No devices from this file".into());
                }
            }
            Edit::Refresh => (),
        }
        self.commit(next)?;
        self.forget = forget;
        self.error = self.begin(sup, remote, action).err();
        Ok(json!(""))
    }
}

impl Manager {
    pub(super) fn poll_devices(&mut self) {
        let Some(sup) = self.muted.as_ref().filter(|s| s.production()) else {
            return;
        };
        if !self.live() || self.connected != self.view.generation {
            return;
        }
        let devices = &mut self.devices;
        if devices.generation != self.connected {
            *devices = Devices {
                generation: self.connected,
                ..Default::default()
            };
            devices.error = Library::load()
                .and_then(|l| {
                    devices.library = l;
                    devices.begin(sup, &self.remote, Action::restore(&devices.library.devices))
                })
                .err();
            self.dirty = true;
        } else if devices.job.as_ref().is_some_and(|j| j.is_finished()) {
            devices.error = devices.complete().err();
            self.dirty = true;
        }
    }
    pub(super) fn device_edit(&mut self, msg: &Message) -> Value {
        let Some(sup) = self.muted.as_ref().filter(|s| s.production()) else {
            return error(2, "Require the live service");
        };
        if !self.live()
            || self.pending.is_some()
            || self.moving.is_some()
            || msg.expect.as_ref() != Some(&self.expect())
        {
            return error(3, "Graph changed");
        }
        let edit = match serde_json::from_str(msg.argument.as_deref().unwrap_or("")) {
            Ok(e) => e,
            Err(e) => return error(2, &e.to_string()),
        };
        if !msg.edit && !matches!(edit, Edit::Inspect { .. }) {
            return error(2, "Enable editing");
        }
        let creating = matches!(&edit, Edit::Create { .. });
        match self
            .devices
            .edit(edit, self.view.graph.as_ref().unwrap(), sup, &self.remote)
        {
            Err(e) => error(2, &e),
            Ok(result) => {
                if msg.edit {
                    self.sequence += 1;
                }
                let mut reply = json!({"version":1,"code":0,"value":result});
                // A successful Create appends exactly one definition. Its
                // PipeWire node may arrive before or after this reply.
                if creating && let Some(device) = self.devices.library.devices.last() {
                    reply["created"] = json!(device.uuid);
                }
                reply
            }
        }
    }
}
mod migration;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_unsupported_or_colliding_devices() {
        let device = Device::new("example".into(), "Example".into(), SINK.into()).unwrap();
        assert!(
            Library {
                devices: vec![device.clone(), device]
            }
            .validate()
            .is_err()
        );
        assert!(Device::new("bad name".into(), "Bad".into(), SINK.into()).is_err());
        assert!(Device::new("device".into(), "Device".into(), "Audio/Source".into()).is_err());
    }
    #[test]
    #[ignore = "private PipeWire and policy only"]
    fn virtual_device_lifecycle() {
        let root = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap());
        assert!(
            root.starts_with("/tmp")
                && root
                    .file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .starts_with("shoal-devices-")
        );
        let apply = |ds: &[Device], a: &Action| {
            native::apply(
                std::os::unix::net::UnixStream::connect(root.join("pipewire-0")).unwrap(),
                ds,
                a,
            )
            .unwrap()
        };
        let devices = [
            Device::new("demo".into(), "Demo".into(), SINK.into()).unwrap(),
            Device::new("mic".into(), "My mic".into(), MIC.into()).unwrap(),
        ];
        let external = [Device::new("external".into(), "External".into(), SINK.into()).unwrap()];
        let clash = apply(&external, &Action::restore(&external));
        assert!(clash.owned.is_empty() && !clash.issues.is_empty());
        let first = apply(&devices, &Action::restore(&devices));
        assert_eq!(first.owned.len(), 2);
        std::thread::sleep(Duration::from_millis(500));
        use std::io::{BufRead, BufReader, Write};
        use std::process::{Command, Stdio};
        let mut player = Command::new("python3")
            .arg(
                if std::env::var("SHOAL_DEVICE_TEST").as_deref() == Ok("chromium") {
                    "tests/production/device_chromium.py"
                } else {
                    "tests/production/device_samples.py"
                },
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut output = BufReader::new(player.stdout.take().unwrap()).lines();
        loop {
            let line = output
                .next()
                .expect("private playback setup failed")
                .unwrap();
            if line == "ready" {
                break;
            }
            println!("{line}");
        }
        let second = apply(&devices, &Action::restore(&devices));
        assert_eq!(first.owned, second.owned);
        let mut stale = Action::default();
        stale.remove.insert(devices[0].uuid.clone(), u64::MAX);
        assert!(
            native::apply(
                std::os::unix::net::UnixStream::connect(root.join("pipewire-0")).unwrap(),
                &devices,
                &stale
            )
            .is_err()
        );
        assert_eq!(apply(&devices, &Action::default()).owned, first.owned);
        let mut remove = Action::default();
        let mut ds = devices;
        ds[0].enabled = false;
        remove
            .remove
            .insert(ds[0].uuid.clone(), first.owned[&ds[0].uuid]);
        let mut manager = Devices {
            library: Library {
                devices: ds.to_vec(),
            },
            observed: first,
            ..Default::default()
        };
        manager
            .spawn(
                std::os::unix::net::UnixStream::connect(root.join("pipewire-0")).unwrap(),
                remove,
            )
            .unwrap();
        assert!(!manager.restoring());
        assert_eq!(
            manager.status(None)["removing"][&ds[0].uuid],
            manager.observed.owned[&ds[0].uuid]
        );
        manager.complete().unwrap();
        assert!(manager.removing.is_empty());
        let after = manager.observed;
        writeln!(player.stdin.take().unwrap(), "removed").unwrap();
        assert!(player.wait().unwrap().success());
        assert!(after.issues.is_empty(), "{:?}", after.issues);
        assert_eq!(after.owned.len(), 1);
        ds[1].enabled = false;
        let mut remove = Action {
            remove: after.owned,
            ..Default::default()
        };
        assert!(apply(&ds, &remove).owned.is_empty());
        remove.remove.clear();
        let gone = apply(&ds, &remove);
        assert!(gone.owned.is_empty() && gone.issues.is_empty());
    }
}
