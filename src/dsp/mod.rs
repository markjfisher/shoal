//! A rack has an immutable external boundary and a replaceable feed-forward
//! program. Indices exist only within a compiled program. Callers assign IDs.
mod compile;
mod control;
mod meter;
mod render;

pub use control::{Control, Feedback, Operation, Status, prepare};
pub use meter::{Levels, MeterFrame};
pub use render::{Input, Output, Renderer};

pub const MAX_PORTS: usize = 64; // per direction
pub const MAX_STAGES: usize = 128;
pub const MAX_SENDS: usize = 1024;
pub const MAX_FRAMES: usize = 2048;
pub const QUEUE: usize = 4;
pub const RETIRE: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(pub u128);

impl std::fmt::Display for Id {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let hex = format!("{:032x}", self.0);
        write!(
            f,
            "{}-{}-{}-{}-{}",
            &hex[..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..]
        )
    }
}
impl serde::Serialize for Id {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}
impl<'de> serde::Deserialize<'de> for Id {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = <String as serde::Deserialize>::deserialize(d)?;
        if text.len() == 36
            && let Ok(n) = u128::from_str_radix(&text.replace('-', ""), 16)
            && n != 0
            && Id(n).to_string() == text
        {
            return Ok(Id(n));
        }
        Err(serde::de::Error::custom("Expected nonzero canonical UUID"))
    }
}

#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize, Clone, Eq)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub struct Port {
    pub id: Id,
    pub label: String,
    pub channel: Option<String>,
}
impl Port {
    pub fn machine_name(&self) -> String {
        format!("port-{:032x}", self.id.0)
    }
}

#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize, Clone)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub struct Inlet {
    pub port: Port,
    pub gain_db: f32,
}
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub struct Send {
    pub source: Id,
    pub coefficient: f32,
}

#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize, Clone)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum Stage {
    Gain { source: Id, db: f32 },
    Mix(Vec<Send>),
}

#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize, Clone)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub struct Processor {
    pub id: Id,
    pub stage: Stage,
}

#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize, Clone)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub struct Outlet {
    pub port: Port,
    pub sends: Vec<Send>,
    pub trim_db: f32,
    pub mute: bool,
    #[serde(deserialize_with = "serde::Deserialize::deserialize")]
    pub dry_input: Option<Id>,
    pub bypass: bool,
}
impl Outlet {
    pub fn muted(port: Port) -> Self {
        Self {
            port,
            sends: vec![],
            trim_db: 0.,
            mute: true,
            dry_input: None,
            bypass: false,
        }
    }
}
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize, Clone)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub struct Rack {
    pub id: Id,
    pub inputs: Vec<Inlet>,
    pub stages: Vec<Processor>,
    pub outputs: Vec<Outlet>,
}

impl Rack {
    /// Set one target on a control-side draft. Validate the complete plan
    /// before publication, including changes to the matrix itself.
    pub fn set_target(
        &mut self,
        address: Address,
        value: Value,
        transient: bool,
    ) -> Result<(), Error> {
        if address.rack != self.id {
            return Err(Error::UnknownParameter);
        }
        let meta = Metadata::new(address);
        if (transient && !meta.adjustable) || (!transient && !meta.committable) {
            return Err(Error::WrongAccess);
        }
        meta.validate(value)?;
        let id = address.processor;
        let send = |sends: &mut [Send], source: Id, x: f32| {
            sends
                .iter_mut()
                .find(|s| s.source == source)
                .ok_or(Error::UnknownParameter)?
                .coefficient = x;
            Ok(())
        };
        if let Some(input) = self.inputs.iter_mut().find(|i| i.port.id == id)
            && let (Key::Gain, Value::Number(x)) = (address.key, value)
        {
            input.gain_db = x;
            return Ok(());
        }
        if let Some(stage) = self.stages.iter_mut().find(|p| p.id == id) {
            match (&mut stage.stage, address.key, value) {
                (Stage::Gain { db, .. }, Key::Gain, Value::Number(x)) => {
                    *db = x;
                    return Ok(());
                }
                (Stage::Mix(sends), Key::Send(src), Value::Number(x)) => {
                    return send(sends, src, x);
                }
                _ => return Err(Error::UnknownParameter),
            }
        }
        let out = self
            .outputs
            .iter_mut()
            .find(|o| o.port.id == id)
            .ok_or(Error::UnknownParameter)?;
        match (address.key, value) {
            (Key::Trim, Value::Number(x)) => out.trim_db = x,
            (Key::Mute, Value::Switch(x)) => out.mute = x,
            (Key::Bypass, Value::Switch(x)) => out.bypass = x,
            (Key::Send(src), Value::Number(x)) => return send(&mut out.sends, src, x),
            _ => return Err(Error::UnknownParameter),
        }
        Ok(())
    }

    /// Validate with the actual lowering pass. Charge one compiled renderer
    /// plan including its owned arrays, excluding queues and allocator overhead.
    pub fn plan_bytes(&self) -> Result<usize, Error> {
        let (_, catalog, program) = compile::compile(self)?;
        Ok(render::Engine::bytes(
            &program,
            catalog.metadata.len(),
            self.inputs.len(),
        ))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Key {
    Gain,
    Send(Id),
    Trim,
    Mute,
    Bypass,
}
/// Input gain and output strip processors use their port's stable ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Address {
    pub rack: Id,
    pub processor: Id,
    pub key: Key,
}
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum Value {
    Number(f32),
    Switch(bool),
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Unit {
    Decibels,
    Linear,
    Boolean,
}
#[derive(Debug, Clone, Copy)]
pub struct Metadata {
    pub address: Address,
    pub unit: Unit,
    pub range: Option<(f32, f32)>,
    pub default: Value,
    pub readable: bool,
    pub adjustable: bool,
    pub committable: bool,
}
impl Metadata {
    /// Parameter schema only. Rack::set_target also verifies the instance.
    pub fn new(address: Address) -> Self {
        let (unit, range, default) = match address.key {
            Key::Gain | Key::Trim => (Unit::Decibels, Some((-90., 24.)), Value::Number(0.)),
            Key::Send(_) => (Unit::Linear, Some((-1., 1.)), Value::Number(0.)),
            Key::Mute | Key::Bypass => {
                (Unit::Boolean, None, Value::Switch(address.key == Key::Mute))
            }
        };
        Self {
            address,
            unit,
            range,
            default,
            readable: true,
            adjustable: range.is_some(),
            committable: true,
        }
    }
    pub fn validate(&self, v: Value) -> Result<(), Error> {
        match (v, self.range) {
            (Value::Switch(_), None) => Ok(()),
            (Value::Number(n), Some((lo, hi))) if (lo..=hi).contains(&n) => Ok(()),
            _ => Err(Error::InvalidValue),
        }
    }
    // Convert dB only on the control thread.
    fn linear(&self, v: Value) -> f64 {
        match v {
            Value::Number(n) if self.unit == Unit::Decibels => 10_f64.powf(f64::from(n) / 20.),
            Value::Number(n) => f64::from(n),
            Value::Switch(b) => f64::from(b),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidId,
    InvalidPort,
    InvalidValue,
    UnknownParameter,
    WrongAccess,
    MissingSource,
    DuplicateSend,
    Cycle,
    Limit,
    BoundaryChanged,
    TransientActive,
    Busy,
    Faulted,
    InvalidRate,
    InvalidBlock,
    MissingBuffer,
    Discontinuity,
    SafetyStop,
}
