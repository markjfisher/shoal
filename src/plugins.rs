//! Portable processor contracts. A document cannot nominate executable paths.
use crate::dsp::{Id, Rack};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
};
/// Wine probes PulseAudio devices even during discovery. Those temporary
/// streams can wake hardware and change its quantum before the racks bind.
/// Plugin audio travels through host buffers. Keep native PipeWire available
/// for the worker and leave the desktop environment alone.
pub fn plugin_audio_env(cmd: &mut std::process::Command) {
    cmd.env("PULSE_SERVER", "unix:/dev/null");
}

pub fn helper_command() -> std::io::Result<std::process::Command> {
    let mut cmd =
        std::process::Command::new(std::env::current_exe()?.with_file_name("shoal-ladspa"));
    plugin_audio_env(&mut cmd);
    cmd.env("SHOAL_STUDIO_PARENT", std::process::id().to_string());
    Ok(cmd)
}

/// Opt-in control-thread diagnostics. Never pass plugin strings, values or payloads.
pub fn patch_timing(stage: &'static str, start: std::time::Instant) {
    if std::env::var_os("SHOAL_PATCH_TIMINGS").as_deref() == Some(std::ffi::OsStr::new("1")) {
        eprintln!(
            "shoal patch {stage} elapsed_us={}",
            start.elapsed().as_micros()
        );
    }
}

/// Independent transfer ceiling, including both hex streams and controls.
pub const EDITOR_BYTES: usize = 2 * 1024 * 1024 + 4096;
pub const STREAM_BYTES: usize = 512 * 1024;
pub const VST3_PARAMETERS: usize = 4096;
pub const RENDER_FEEDBACK: usize = 256 * 1024;
pub const RATE: u32 = 48000;
pub const MAX_INSTANCES: usize = 16;
pub type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Port {
    pub name: String,
    pub audio: bool,
    pub input: bool,
    pub min: Option<f32>,
    pub max: Option<f32>,
    pub default: f32,
    pub integer: bool,
    pub toggle: bool,
    pub logarithmic: bool,
}
impl Port {
    pub fn editable(&self) -> bool {
        self.input && !self.audio && self.name != "Placeholder"
    }
    fn valid_for(&self, x: f32, format: &str) -> bool {
        // A VST3 step count describes the switch UI. Some controllers
        // retain fractional normalised values in their native state.
        if format == "VST3" && self.toggle && self.min == Some(0.) && self.max == Some(1.) {
            return (0.0..=1.0).contains(&x);
        }
        self.valid(x)
    }
    pub fn valid(&self, x: f32) -> bool {
        x.is_finite()
            && self.min.is_none_or(|m| x >= m)
            && self.max.is_none_or(|m| x <= m)
            && (!self.integer || x.fract() == 0.)
            && (!self.toggle || x == 0. || x == 1.)
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Descriptor {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    // Keep the existing wire name so older LV2 documents round trip.
    #[serde(rename = "lv2")]
    pub metadata: Option<Metadata>,
    pub format: String,
    pub sha256: String,
    pub uid: u64,
    pub label: String,
    pub name: String,
    pub maker: String,
    pub ports: Vec<Port>,
}
pub type Controls = BTreeMap<String, f32>;
pub type State = BTreeMap<String, Property>;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Property {
    pub kind: String,
    pub value: serde_json::Value,
}
#[cfg(feature = "studio")]
pub fn seal_streams(state: &mut State) {
    use sha2::{Digest, Sha256};
    for prop in state.values_mut() {
        if prop.kind == "bytes-v1"
            && let Some(hex) = prop.value.as_str()
        {
            prop.kind = format!("bytes-v1:{:x}", Sha256::digest(hex.as_bytes()));
        }
    }
}
impl Property {
    fn valid(&self) -> bool {
        let Some(kind) = self.kind.strip_prefix("http://lv2plug.in/ns/ext/atom#") else {
            return false;
        };
        match kind {
            "Bool" => self.value.is_boolean(),
            "Int" => self
                .value
                .as_i64()
                .is_some_and(|v| i32::try_from(v).is_ok()),
            "Long" => self.value.is_i64(),
            "Float" => self.value.as_f64().is_some_and(|v| (v as f32).is_finite()),
            "Double" => self.value.is_f64() || self.value.is_number(),
            "String" => self
                .value
                .as_str()
                .is_some_and(|s| s.len() <= 16384 && !s.contains('\0')),
            _ => false,
        }
    }
}
fn uri(s: &str) -> bool {
    s.len() <= 512
        && (s.starts_with("http://") || s.starts_with("https://") || s.starts_with("urn:"))
        && !s.chars().any(char::is_whitespace)
}
pub fn check_state(s: &State) -> Result<()> {
    if s.len() > 128
        || s.iter().any(|(k, v)| !uri(k) || !v.valid())
        || serde_json::to_vec(s).unwrap().len() > 32768
    {
        return Err("Non-portable or oversized LV2 state".into());
    }
    Ok(())
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub controls: Controls,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub state: State,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Pin {
    pub key: String,
    pub kind: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub designation: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub group: String,
    pub unit: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<(f32, String)>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Metadata {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub midi: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editor: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency: Option<u32>,
    pub pins: Vec<Pin>,
    pub factory: BTreeMap<String, Snapshot>,
    pub stateful: bool,
}
pub const RN: &str = "https://github.com/werman/noise-suppression-for-voice#mono";

fn bridge_link(path: &std::path::Path) -> bool {
    path.file_name()
        .is_some_and(|name| path.join("Contents/x86_64-win").join(name).is_symlink())
}

impl Descriptor {
    /// Timing hint only, for a resolved plugin. Wine can block on startup and
    /// teardown independently of bank size. Never use this to authorise a path.
    pub fn slow_lifecycle(&self, path: &std::path::Path) -> bool {
        self.format == "VST3" && (self.ports.len() > 1024 || bridge_link(path))
    }
    pub fn midi(&self) -> bool {
        self.modern() && self.metadata.as_ref().is_some_and(|m| m.midi)
    }
    pub fn modern(&self) -> bool {
        matches!(self.format.as_str(), "VST3" | "CLAP")
    }
    pub fn key(&self, i: usize) -> String {
        self.metadata
            .as_ref()
            .map_or_else(|| format!("p{i}"), |l| l.pins[i].key.clone())
    }
    pub fn editable(&self, i: usize) -> bool {
        self.ports[i].editable()
            && self.metadata.as_ref().is_none_or(|l| {
                l.pins[i].kind != "sequence" && !l.pins[i].designation.ends_with("#freeWheeling")
            })
    }
    pub fn valid(&self, i: usize, x: f32) -> bool {
        // RNNoise 1.10 rounds to whole percentages and 10 ms ticks.
        // Refuse an unrepresentable edit before it reaches a running owner.
        if self.label == RN && self.metadata.is_some() {
            match self.key(i).strip_prefix(RN) {
                Some(":vad_threshold") if (x * 100.).round() / 100. != x => return false,
                Some(":vad_grace_period" | ":vad_retroactive_grace_period") if x.fract() != 0. => {
                    return false;
                }
                _ => (),
            }
        }
        self.ports[i].valid_for(x, &self.format)
            && self.metadata.as_ref().is_none_or(|l| {
                l.pins[i].choices.is_empty() || l.pins[i].choices.iter().any(|(v, _)| *v == x)
            })
    }
    pub fn check_snapshot(&self, c: &Controls, s: &State) -> Result<()> {
        let expected = (0..self.ports.len()).filter(|&i| self.editable(i)).count();
        if c.len() != expected {
            return Err(format!(
                "Invalid processor snapshot · expected {expected} controls, received {}",
                c.len()
            ));
        }
        for (i, port) in self.ports.iter().enumerate() {
            if !self.editable(i) {
                continue;
            }
            let key = self.key(i);
            let Some(&x) = c.get(&key) else {
                return Err(format!("Missing parameter · {key}"));
            };
            if !self.valid(i, x) {
                let reason = if !x.is_finite() {
                    "non-finite value"
                } else if port.min.is_some_and(|min| x < min) || port.max.is_some_and(|max| x > max)
                {
                    "outside declared range"
                } else if port.toggle {
                    "expected Off or On"
                } else if port.integer {
                    "expected whole number"
                } else {
                    "unsupported choice or step"
                };
                return Err(format!("Invalid parameter {key} · {reason}"));
            }
        }
        if !s.is_empty() && !self.metadata.as_ref().is_some_and(|l| l.stateful) {
            return Err("Plugin does not advertise state support".into());
        }
        if self.modern() {
            for (key, prop) in s {
                let ok = match self.format.as_str() {
                    "VST3" => matches!(key.as_str(), "component" | "controller"),
                    _ => key == "clap",
                };
                if prop
                    .value
                    .as_str()
                    .is_some_and(|v| v.len() > STREAM_BYTES * 2)
                {
                    return Err("Plugin state exceeds 512 KiB per stream".into());
                }
                if !ok
                    || !prop
                        .kind
                        .strip_prefix("bytes-v1:")
                        .is_some_and(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
                    || !prop.value.as_str().is_some_and(|v| {
                        v.len() % 2 == 0 && v.bytes().all(|c| c.is_ascii_hexdigit())
                    })
                {
                    return Err("Invalid plugin state stream".into());
                }
                #[cfg(feature = "studio")]
                {
                    use sha2::{Digest, Sha256};
                    if prop.kind
                        != format!(
                            "bytes-v1:{:x}",
                            Sha256::digest(prop.value.as_str().unwrap().as_bytes())
                        )
                    {
                        return Err("Damaged plugin state".into());
                    }
                }
            }
            return Ok(());
        }
        check_state(s)
    }

    pub fn audio(&self, input: bool) -> impl Iterator<Item = &Port> {
        self.ports
            .iter()
            .filter(move |p| p.audio && p.input == input)
    }
    pub fn validate(&self) -> Result<()> {
        let text =
            |s: &str| !s.trim().is_empty() && s.len() <= 256 && !s.chars().any(char::is_control);
        if let Some(l) = &self.metadata {
            let mut keys = HashSet::new();
            if !self.modern() && (self.format != "LV2" || !uri(&self.label))
                || self.uid != 0
                || l.pins.len() != self.ports.len()
                || l.pins
                    .iter()
                    .any(|p| !text(&p.key) || !keys.insert(&p.key) || p.choices.len() > 128)
                || l.factory.len() > 64
            {
                return Err("Invalid plugin descriptor".into());
            }
            for (name, preset) in &l.factory {
                if !text(name) {
                    return Err("Invalid preset name".into());
                }
                self.check_snapshot(&preset.controls, &preset.state)?;
            }
        }
        if (self.metadata.is_none() && (self.format != "LADSPA" || self.uid == 0))
            || !text(&self.label)
            || !text(&self.name)
            || self.maker.len() > 256
            || self.sha256.len() != 64
            || !self.sha256.bytes().all(|c| c.is_ascii_hexdigit())
            || match self.format.as_str() {
                "VST3" => {
                    self.ports.len() > VST3_PARAMETERS + 128
                        || self.ports.iter().filter(|p| !p.audio).count() > VST3_PARAMETERS
                }
                "CLAP" => self.ports.len() > 1152,
                _ => self.ports.len() > 128,
            }
            || !self.midi() && self.audio(true).next().is_none()
            || self.audio(false).next().is_none()
            || self
                .ports
                .iter()
                .any(|p| !text(&p.name) || p.editable() && !p.valid_for(p.default, &self.format))
        {
            return Err("Unsupported descriptor or control bounds".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Instance {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub state: State,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub presets: BTreeMap<String, Snapshot>,
    pub id: Id,
    pub plugin: Descriptor,
    // Ordered audio pins read and replace named wet lanes. None supplies silence.
    pub inputs: Vec<Option<Id>>,
    pub outputs: Vec<Id>,
    pub controls: BTreeMap<String, f32>,
}
impl Instance {
    /// Processing and editor helpers never own the session's preset library.
    pub fn processing_copy(&self) -> Self {
        Self {
            id: self.id,
            inputs: self.inputs.clone(),
            outputs: self.outputs.clone(),
            plugin: self.plugin.clone(),
            controls: self.controls.clone(),
            state: self.state.clone(),
            presets: Default::default(),
        }
    }
    pub fn defaults(d: &Descriptor) -> BTreeMap<String, f32> {
        d.ports
            .iter()
            .enumerate()
            .filter(|(i, _)| d.editable(*i))
            .map(|(i, p)| (d.key(i), p.default))
            .collect()
    }
    pub fn set(&mut self, key: &str, value: f32) -> Result<()> {
        self.check_set(key, value)?;
        *self.controls.get_mut(key).ok_or("Unknown port")? = value;
        Ok(())
    }
    pub fn check_set(&self, key: &str, value: f32) -> Result<()> {
        let i = (0..self.plugin.ports.len())
            .find(|&i| match &self.plugin.metadata {
                Some(meta) => meta.pins[i].key == key,
                None => self.plugin.key(i) == key,
            })
            .ok_or("Invalid port key")?;
        if !self.plugin.editable(i) || !self.plugin.valid(i, value) {
            return Err("Invalid value or read-only control".into());
        }
        self.controls.get(key).ok_or("Unknown port")?;
        Ok(())
    }
    pub fn validate(&self, r: &Rack) -> Result<()> {
        self.plugin.validate()?;
        let lane = |id: &Id| r.inputs.iter().any(|x| x.port.id == *id);
        let mut used = HashSet::new();
        if self.inputs.len() != self.plugin.audio(true).count()
            || self.outputs.len() != self.plugin.audio(false).count()
            || !self.inputs.iter().flatten().all(lane)
            || !self.outputs.iter().all(|k| lane(k) && used.insert(k))
            || !self.plugin.midi() && self.inputs.iter().all(Option::is_none)
        {
            return Err("Select input lanes and distinct output lanes".into());
        }
        self.validate_controls()
    }
    pub fn validate_controls(&self) -> Result<()> {
        self.plugin.validate()?;
        self.plugin.check_snapshot(&self.controls, &self.state)?;
        if self.presets.len() > 16 {
            return Err("Preset limit".into());
        }
        for (name, preset) in &self.presets {
            if name.trim().is_empty() || name.len() > 64 || name.chars().any(char::is_control) {
                return Err("Invalid preset name".into());
            }
            self.plugin
                .check_snapshot(&preset.controls, &preset.state)?;
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chain {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<crate::network::Network>,
    pub rack: Id,
    pub processors: Vec<Instance>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Catalog {
    #[serde(default)]
    pub lv2_folders: Vec<PathBuf>,
    #[serde(default)]
    pub vst3_folders: Vec<PathBuf>,
    #[serde(default)]
    pub clap_folders: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
    #[serde(default)]
    pub entries: Vec<(PathBuf, Descriptor)>,
    pub diagnostics: Vec<String>,
}
/// Browser metadata only. An offset is meaningful only within its scan generation.
#[derive(Serialize, Deserialize)]
pub struct CatalogRow {
    pub path: PathBuf,
    pub name: String,
    pub label: String,
    pub format: String,
    pub maker: String,
    pub uid: u64,
    pub sha256: String,
    pub inputs: usize,
    pub outputs: usize,
    pub midi: bool,
    pub editor: bool,
    pub ambiguous: bool,
}
pub const CATALOG_ENTRIES: usize = 2048;
impl Catalog {
    pub fn resolve(&self, d: &Descriptor) -> Result<PathBuf> {
        if d.metadata.is_some()
            && self
                .entries
                .iter()
                .filter(|(_, p)| p.format == d.format && p.label == d.label)
                .count()
                > 1
        {
            return Err(format!("Ambiguous plugin ID · {}", d.label));
        }
        let mut files = self.entries.iter().filter(|(_, p)| p == d);
        let path = files
            .next()
            .ok_or_else(|| format!("Missing or changed · {}", d.name))?;
        if files.next().is_some() {
            return Err(format!("Ambiguous copies · {}", d.name));
        }
        Ok(path.0.clone())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum Edit {
    Duplicate {
        rack: Id,
    },
    Modular {
        chain: Box<Chain>,
        unity: bool,
    },
    EffectFolder {
        folder: PathBuf,
        forget: bool,
        clap: bool,
    },
    Lv2Folder {
        folder: PathBuf,
        forget: bool,
    },
    Upgrade {
        uuid: String,
        revision: u64,
    },
    PluginState {
        rack: Id,
        id: Id,
        state: State,
        controls: Controls,
    },
    SavePreset {
        rack: Id,
        id: Id,
        name: String,
    },
    ApplyPreset {
        rack: Id,
        id: Id,
        name: String,
        factory: bool,
    },
    Insert {
        rack: Id,
        instance: Box<Instance>,
        unity: bool,
    },
    Move {
        rack: Id,
        id: Id,
        to: usize,
    },
    Remove {
        rack: Id,
        id: Id,
    },
    Set {
        rack: Id,
        id: Id,
        key: String,
        value: f32,
        temporary: bool,
    },
    Cancel {
        rack: Id,
    },
    Recover {
        rack: Id,
    },
    ForgetFolder {
        folder: PathBuf,
    },
    Scan {
        folder: Option<PathBuf>,
        retry: bool,
    },
}
#[cfg(feature = "studio")]
pub fn fingerprint(file: &mut std::fs::File) -> Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::{Read, Seek};
    let mut hash = Sha256::new();
    let mut buf = [0; 65536];
    let mut bytes = 0;
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        bytes += n;
        if bytes > 256 * 1024 * 1024 {
            return Err("Plugin exceeds 256 MiB".into());
        }
        hash.update(&buf[..n]);
    }
    file.rewind().map_err(|e| e.to_string())?;
    Ok(format!("{:x}", hash.finalize()))
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Job {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub restart: Vec<Id>,
    #[serde(default)]
    pub network: Option<crate::network::Network>,
    pub plan: Rack,
    pub processors: Vec<Instance>,
    pub paths: Vec<PathBuf>,
    pub generation: u64,
    pub rate: u32,
    #[serde(default)]
    pub samples: Option<Vec<Vec<f32>>>,
}

pub fn can_map(r: &Rack) -> bool {
    r.default_returns().is_some()
}

#[cfg(feature = "lv2")]
mod bundle;
#[cfg(feature = "lv2")]
pub use bundle::{bundle_files, bundle_fingerprint, bundle_hash};

#[cfg(feature = "private-d5")]
pub mod diagnostic {
    use super::*;
    use std::{
        io::{ErrorKind, Read, Write},
        os::unix::net::UnixStream,
    };
    #[derive(Serialize, Deserialize)]
    pub struct Request {
        #[serde(default)]
        pub idle: bool,
        pub job: Job,
        pub sequence: u64,
        pub inputs: u64,
        pub outputs: u64,
    }
    // Only between consecutive publications on the same private worker
    // channel. The receiver reconstructs the ordinary request on its control
    // thread, so validation, scheduling and applied acknowledgements stay put.
    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Scalar {
        generation: u64,
        rack: Id,
        sequence: u64,
        idle: bool,
        inputs: u64,
        outputs: u64,
        processor: Id,
        key: String,
        before: f32,
        value: f32,
    }
    impl Scalar {
        pub fn between(old: &Job, next: &Request) -> Option<Self> {
            let job = &next.job;
            let (i, (a, b)) = old
                .processors
                .iter()
                .zip(&job.processors)
                .enumerate()
                .find(|(_, (a, b))| a.controls != b.controls)?;
            let (key, &value) = b
                .controls
                .iter()
                .find(|(k, v)| a.controls.get(*k) != Some(*v))?;
            let mut expected = old.clone();
            expected.processors[i].set(key, value).ok()?;
            if expected != *job {
                return None;
            }
            Some(Self {
                generation: job.generation,
                rack: job.plan.id,
                sequence: next.sequence,
                idle: next.idle,
                inputs: next.inputs,
                outputs: next.outputs,
                processor: a.id,
                key: key.clone(),
                before: a.controls[key],
                value,
            })
        }

        pub fn expand(self, base: &Request) -> Result<Request> {
            if base.sequence.checked_add(1) != Some(self.sequence)
                || base.job.generation != self.generation
                || base.job.plan.id != self.rack
            {
                return Err("Stale worker control revision".into());
            }
            let mut job = base.job.clone();
            let p = job
                .processors
                .iter_mut()
                .find(|p| p.id == self.processor)
                .ok_or("Unknown worker processor")?;
            if p.controls.get(&self.key) != Some(&self.before) {
                return Err("Worker control changed".into());
            }
            p.set(&self.key, self.value)?;
            Ok(Request {
                idle: self.idle,
                job,
                sequence: self.sequence,
                inputs: self.inputs,
                outputs: self.outputs,
            })
        }
    }
    // Independent of the supervisor's fixed-size heartbeat. One outbound
    // message at a time and bounded work even for a stalled peer.
    pub struct Channel {
        socket: UnixStream,
        input: Vec<u8>,
        output: Vec<u8>,
        offset: usize,
    }
    impl Channel {
        pub fn new(socket: UnixStream) -> Result<Self> {
            socket.set_nonblocking(true).map_err(|e| e.to_string())?;
            Ok(Self {
                socket,
                input: vec![],
                output: vec![],
                offset: 0,
            })
        }
        pub fn send(&mut self, msg: &impl Serialize) -> Result<()> {
            if !self.output.is_empty() {
                return Err("Diagnostic backpressure".into());
            }
            self.output = serde_json::to_vec(msg).map_err(|e| e.to_string())?;
            if self.output.len() >= 4194304 {
                return Err("Oversize diagnostic command".into());
            }
            self.output.push(b'\n');
            self.flush().map(drop)
        }
        pub fn flush(&mut self) -> Result<bool> {
            if self.output.is_empty() {
                return Ok(true);
            }
            match self.socket.write(&self.output[self.offset..]) {
                Ok(0) => return Err("Closed diagnostic stream".into()),
                Ok(n) => self.offset += n,
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(false),
                Err(e) => return Err(e.to_string()),
            }
            if self.offset != self.output.len() {
                return Ok(false);
            }
            self.output.clear();
            self.offset = 0;
            Ok(true)
        }
        pub fn receive<T: serde::de::DeserializeOwned>(&mut self) -> Result<Option<T>> {
            let mut buf = [0; 16384];
            for _ in 0..16 {
                if let Some(end) = self.input.iter().position(|&b| b == b'\n') {
                    let msg =
                        serde_json::from_slice(&self.input[..end]).map_err(|e| e.to_string())?;
                    self.input.drain(..=end);
                    return Ok(Some(msg));
                }
                if self.input.len() >= 4194304 {
                    return Err("Oversize diagnostic reply".into());
                }
                match self.socket.read(&mut buf) {
                    Ok(0) => return Err("Closed diagnostic stream".into()),
                    Ok(n) => self.input.extend_from_slice(&buf[..n]),
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(e) => return Err(e.to_string()),
                }
            }
            Ok(None)
        }
    }
    pub fn compatible(old: &[Instance], new: &[Instance]) -> bool {
        old.len() == new.len()
            && old.iter().zip(new).all(|(a, b)| {
                a.id == b.id
                    && a.plugin == b.plugin
                    && a.inputs == b.inputs
                    && a.outputs == b.outputs
                    && a.state == b.state
            })
    }
}

pub fn live_instrument(midi: bool, modular: bool, p: &Instance) -> bool {
    midi && modular
        && p.plugin.format == "VST3"
        && p.plugin
            .metadata
            .as_ref()
            .is_some_and(|m| m.editor == Some(true) && m.midi)
}
