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

#[derive(Debug, Clone, PartialEq, Eq)]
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

#[derive(Debug, Clone)]
pub struct Inlet {
    pub port: Port,
    pub gain_db: f32,
}
#[derive(Debug, Clone, Copy)]
pub struct Send {
    pub source: Id,
    pub coefficient: f32,
}

#[derive(Debug, Clone)]
pub enum Stage {
    Gain { source: Id, db: f32 },
    Mix(Vec<Send>),
}

#[derive(Debug, Clone)]
pub struct Processor {
    pub id: Id,
    pub stage: Stage,
}

#[derive(Debug, Clone)]
pub struct Outlet {
    pub port: Port,
    pub sends: Vec<Send>,
    pub trim_db: f32,
    pub mute: bool,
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
#[derive(Debug, Clone)]
pub struct Rack {
    pub id: Id,
    pub inputs: Vec<Inlet>,
    pub stages: Vec<Processor>,
    pub outputs: Vec<Outlet>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Gain,
    Send(Id),
    Trim,
    Mute,
    Bypass,
}
/// Input gain and output strip processors use their port's stable ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Address {
    pub rack: Id,
    pub processor: Id,
    pub key: Key,
}
#[derive(Debug, Clone, Copy, PartialEq)]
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
    fn new(address: Address) -> Self {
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
