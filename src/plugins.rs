//! Portable processor contracts. A document cannot nominate executable paths.
use crate::dsp::{Id, Rack};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
};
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
    pub format: String,
    pub sha256: String,
    pub uid: u64,
    pub label: String,
    pub name: String,
    pub maker: String,
    pub ports: Vec<Port>,
}
impl Descriptor {
    pub fn audio(&self, input: bool) -> impl Iterator<Item = &Port> {
        self.ports
            .iter()
            .filter(move |p| p.audio && p.input == input)
    }
    pub fn validate(&self) -> Result<()> {
        let text =
            |s: &str| !s.trim().is_empty() && s.len() <= 256 && !s.chars().any(char::is_control);
        if self.format != "LADSPA"
            || self.uid == 0
            || !text(&self.label)
            || !text(&self.name)
            || self.maker.len() > 256
            || self.sha256.len() != 64
            || !self.sha256.bytes().all(|c| c.is_ascii_hexdigit())
            || self.ports.len() > 128
            || self.audio(true).next().is_none()
            || self.audio(false).next().is_none()
            || self
                .ports
                .iter()
                .any(|p| !text(&p.name) || p.editable() && !p.valid(p.default))
        {
            return Err("Unsupported descriptor or control bounds".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Instance {
    pub id: Id,
    pub plugin: Descriptor,
    // Ordered audio pins read and replace named wet lanes. None supplies silence.
    pub inputs: Vec<Option<Id>>,
    pub outputs: Vec<Id>,
    pub controls: BTreeMap<String, f32>,
}
impl Instance {
    pub fn defaults(d: &Descriptor) -> BTreeMap<String, f32> {
        d.ports
            .iter()
            .enumerate()
            .filter(|(_, p)| p.editable())
            .map(|(i, p)| (format!("p{i}"), p.default))
            .collect()
    }
    pub fn set(&mut self, key: &str, value: f32) -> Result<()> {
        let i = key
            .strip_prefix('p')
            .and_then(|s| s.parse::<usize>().ok())
            .ok_or("Invalid port key")?;
        if !self
            .plugin
            .ports
            .get(i)
            .is_some_and(|p| p.editable() && p.valid(value))
        {
            return Err("Invalid value or read-only control".into());
        }
        *self.controls.get_mut(key).ok_or("Unknown port")? = value;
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
            || self.inputs.iter().all(Option::is_none)
        {
            return Err("Select input lanes and distinct output lanes".into());
        }
        if self.controls.len() != Self::defaults(&self.plugin).len()
            || self.plugin.ports.iter().enumerate().any(|(i, p)| {
                p.editable()
                    && !self
                        .controls
                        .get(&format!("p{i}"))
                        .is_some_and(|x| p.valid(*x))
            })
        {
            return Err("Missing or invalid plugin target".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chain {
    pub rack: Id,
    pub processors: Vec<Instance>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Catalog {
    pub folders: Vec<PathBuf>,
    pub entries: Vec<(PathBuf, Descriptor)>,
    pub diagnostics: Vec<String>,
}
impl Catalog {
    pub fn resolve(&self, d: &Descriptor) -> Result<PathBuf> {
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

#[derive(Serialize, Deserialize)]
pub struct Job {
    pub plan: Rack,
    pub processors: Vec<Instance>,
    pub paths: Vec<PathBuf>,
    pub generation: u64,
    pub rate: u32,
    #[serde(default)]
    pub samples: Option<Vec<Vec<f32>>>,
}

pub fn can_map(r: &Rack) -> bool {
    r.stages.is_empty()
        && r.inputs.len() == r.outputs.len()
        && r.outputs.iter().zip(&r.inputs).all(|(o, i)| {
            o.sends.is_empty()
                && o.dry_input.is_none()
                && !o.bypass
                && (r.inputs.len() == 1
                    || (i.port.channel.is_some()
                        && i.port.channel == o.port.channel
                        && r.inputs
                            .iter()
                            .filter(|p| p.port.channel == i.port.channel)
                            .count()
                            == 1))
        })
}
