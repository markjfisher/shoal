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
pub struct Midi {
    pub input: Port,
    pub output: Option<Port>,
    /// Instrument and MIDI-through presets retain a stereo pair of mixer lanes.
    pub instrument: bool,
    /// Publish the instrument's existing lanes as audio inputs alongside MIDI.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub audio_inputs: bool,
    /// Zero accepts all channels or preserves the incoming channel.
    pub listen: u8,
    pub send: u8,
    pub transpose: i8,
}
#[derive(Debug, Default, PartialEq, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Master {
    pub gain_db: f32,
    pub mute: bool,
}
impl Master {
    fn neutral(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Rack {
    #[serde(default, skip_serializing_if = "Master::neutral")]
    pub master: Master,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi: Option<Midi>,
    pub id: Id,
    pub inputs: Vec<Inlet>,
    /// Schema 8. Legacy racks use the input IDs and gains as wet sources.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returns: Option<Vec<Inlet>>,
    pub stages: Vec<Processor>,
    pub outputs: Vec<Outlet>,
}

impl Rack {
    pub fn returns(&self) -> &[Inlet] {
        self.returns.as_deref().unwrap_or(&self.inputs)
    }
    pub fn portless(&self) -> bool {
        self.inputs.is_empty() && self.outputs.is_empty() && self.midi.is_none()
    }
    pub fn midi_ports(&self) -> impl Iterator<Item = &Port> {
        self.midi
            .iter()
            .flat_map(|m| std::iter::once(&m.input).chain(&m.output))
    }
    pub fn is_midi(&self, p: &Port) -> bool {
        self.midi_ports().any(|m| m.id == p.id)
    }
    pub fn has_audio_inputs(&self) -> bool {
        self.returns.is_some()
            || self
                .midi
                .as_ref()
                .is_none_or(|m| !m.instrument || m.audio_inputs)
    }
    pub fn has_audio_outputs(&self) -> bool {
        !self.outputs.is_empty()
            && (self.returns.is_some() || self.midi.as_ref().is_none_or(|m| m.output.is_none()))
    }
    pub fn external(&self, out: bool) -> impl Iterator<Item = &Port> {
        let event = self.midi.as_ref().and_then(|m| {
            if out {
                m.output.as_ref()
            } else {
                Some(&m.input)
            }
        });
        let audio = if out {
            self.has_audio_outputs()
        } else {
            self.has_audio_inputs()
        };
        self.inputs
            .iter()
            .map(|i| &i.port)
            .take(if !out && audio { usize::MAX } else { 0 })
            .chain(self.outputs.iter().map(|o| &o.port).take(if out && audio {
                usize::MAX
            } else {
                0
            }))
            .chain(event)
    }

    /// One wet return per output, in output order. Never guess an anonymous
    /// multichannel order or overwrite even a partial hand-built mix.
    pub fn default_returns(&self) -> Option<Vec<Id>> {
        if self.returns.is_some()
            || !self.stages.is_empty()
            || self.outputs.is_empty()
            || self
                .outputs
                .iter()
                .any(|o| !o.sends.is_empty() || o.dry_input.is_some() || o.bypass)
        {
            return None;
        }
        if let [input] = self.inputs.as_slice() {
            match self.outputs.as_slice() {
                [_] => return Some(vec![input.port.id]),
                [a, b]
                    if matches!(
                        (a.port.channel.as_deref(), b.port.channel.as_deref()),
                        (None, None) | (Some("FL"), Some("FR")) | (Some("FR"), Some("FL"))
                    ) =>
                {
                    return Some(vec![input.port.id; 2]);
                }
                _ => return None,
            }
        }
        if self.inputs.len() != self.outputs.len() {
            return None;
        }
        let mut sources = Vec::with_capacity(self.outputs.len());
        for output in &self.outputs {
            let channel = output.port.channel.as_deref()?;
            let mut matching = self
                .inputs
                .iter()
                .filter(|i| i.port.channel.as_deref() == Some(channel));
            let id = matching.next()?.port.id;
            if matching.next().is_some() || sources.contains(&id) {
                return None;
            }
            sources.push(id);
        }
        Some(sources)
    }

    pub fn connect_returns(&mut self) -> bool {
        let Some(sources) = self.default_returns() else {
            return false;
        };
        for (o, source) in self.outputs.iter_mut().zip(sources) {
            o.sends.push(Send {
                source,
                coefficient: 1.,
            });
        }
        true
    }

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
        // Rack and strip IDs are disjoint. A master never has a stereo peer.
        if id == self.id && self.has_audio_outputs() {
            match (address.key, value) {
                (Key::Trim, Value::Number(x)) => self.master.gain_db = x,
                (Key::Mute, Value::Switch(x)) => self.master.mute = x,
                _ => return Err(Error::UnknownParameter),
            }
            return Ok(());
        }
        let send = |sends: &mut [Send], source: Id, x: f32| {
            sends
                .iter_mut()
                .find(|s| s.source == source)
                .ok_or(Error::UnknownParameter)?
                .coefficient = x;
            Ok(())
        };
        if let Some(input) = self
            .returns
            .as_mut()
            .unwrap_or(&mut self.inputs)
            .iter_mut()
            .find(|i| i.port.id == id)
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
            self.returns().len(),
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
/// Return gain and output strip processors use their port's stable ID.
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
            Key::Mute | Key::Bypass => (
                Unit::Boolean,
                None,
                Value::Switch(address.key == Key::Mute && address.processor != address.rack),
            ),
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

pub fn same_layout(a: &Rack, b: &Rack) -> bool {
    if a.inputs
        .iter()
        .map(|x| x.port.id)
        .ne(b.inputs.iter().map(|x| x.port.id))
    {
        return false;
    }
    a.returns()
        .iter()
        .map(|x| x.port.id)
        .eq(b.returns().iter().map(|x| x.port.id))
        && a.stages.len() == b.stages.len()
        && a.stages.iter().zip(&b.stages).all(|(x, y)| {
            x.id == y.id
                && match (&x.stage, &y.stage) {
                    (Stage::Gain { source: a, .. }, Stage::Gain { source: b, .. }) => a == b,
                    (Stage::Mix(a), Stage::Mix(b)) => {
                        a.iter().map(|s| s.source).eq(b.iter().map(|s| s.source))
                    }
                    _ => false,
                }
        })
        && a.outputs.len() == b.outputs.len()
        && a.outputs.iter().zip(&b.outputs).all(|(x, y)| {
            x.port.id == y.port.id
                && x.dry_input == y.dry_input
                && x.sends
                    .iter()
                    .map(|s| s.source)
                    .eq(y.sends.iter().map(|s| s.source))
        })
}

// Match timing slots to the actual lowered mixer, including intermediate mixes.
pub(crate) fn mixer_timing(
    r: &Rack,
    wet: &[crate::latency::Age],
    t: &mut crate::latency::Plan,
) -> crate::plugins::Result<()> {
    use crate::{
        latency::{Age, Join, NONE},
        network::Pin,
    };
    let (_, meta, code) = compile::compile(r).map_err(|e| format!("{e:?}"))?;
    t.taps.resize(code.taps.len(), NONE);
    let sources = |s: &compile::Sum, slots: &[Age]| {
        code.taps[s.first..s.end]
            .iter()
            .map(|tap| {
                let Key::Send(k) = meta.metadata[tap.gain].address.key else {
                    unreachable!()
                };
                (Pin(k, 0), slots[tap.slot])
            })
            .collect::<Vec<_>>()
    };
    let mut slots = wet.to_vec();
    for op in &code.stages {
        let total = match op {
            compile::Instruction::Gain(tap) => slots[tap.slot],
            compile::Instruction::Mix(s) if s.first == s.end => Age::Empty,
            compile::Instruction::Mix(s) => {
                let id = meta.metadata[code.taps[s.first].gain].address.processor;
                let (age, lines) = t.join(Join::Mixer(id), &sources(s, &slots));
                t.taps[s.first..s.end].copy_from_slice(&lines);
                age
            }
        };
        slots.push(total);
    }
    for (o, out) in code.outputs.iter().zip(&r.outputs) {
        let mut xs = sources(&o.wet, &slots);
        if let Some(k) = out.dry_input {
            xs.push((Pin(k, 1), Age::Known(0)))
        }
        let (age, mut lines) = t.join(Join::Mixer(out.port.id), &xs);
        t.dry.push(if o.dry.is_some() {
            lines.pop().unwrap()
        } else {
            NONE
        });
        t.taps[o.wet.first..o.wet.end].copy_from_slice(&lines);
        t.summary.outputs.push(age);
    }
    Ok(())
}

#[cfg(test)]
mod mapping_tests {
    use super::*;

    fn rack(ins: &[&str], outs: &[&str]) -> Rack {
        let port = |id, channel: &str| Port {
            id: Id(id),
            label: id.to_string(),
            channel: (!channel.is_empty()).then(|| channel.into()),
        };
        Rack {
            master: Default::default(),
            returns: None,
            midi: None,
            id: Id(500),
            stages: vec![],
            inputs: ins
                .iter()
                .enumerate()
                .map(|(i, ch)| Inlet {
                    port: port(i as u128 + 1, ch),
                    gain_db: 0.,
                })
                .collect(),
            outputs: outs
                .iter()
                .enumerate()
                .map(|(i, ch)| Outlet::muted(port(i as u128 + 100, ch)))
                .collect(),
        }
    }

    #[test]
    fn automatic_returns_follow_channels_not_row_numbers() {
        assert_eq!(rack(&[""], &[""]).default_returns(), Some(vec![Id(1)]));
        assert_eq!(
            rack(&[""], &["FL", "FR"]).default_returns(),
            Some(vec![Id(1), Id(1)])
        );
        assert_eq!(
            rack(&["FL", "FR"], &["FL", "FR"]).default_returns(),
            Some(vec![Id(1), Id(2)])
        );
        assert_eq!(
            rack(&["FL", "FR", "FC"], &["FC", "FR", "FL"]).default_returns(),
            Some(vec![Id(3), Id(2), Id(1)])
        );
    }

    #[test]
    fn ambiguous_or_custom_mixes_are_untouched() {
        for mut r in [
            rack(&["", ""], &["", ""]),
            rack(&["FL", "FR"], &[""]),
            rack(&["FL", "FL"], &["FL", "FR"]),
            rack(&["FL", "FR"], &["FR", "FR"]),
            rack(&[""], &["FC", "LFE"]),
        ] {
            let original = r.clone();
            assert!(!r.connect_returns());
            assert_eq!(r, original);
        }
        let mut r = rack(&[""], &["FL", "FR"]);
        r.outputs[0].dry_input = Some(Id(1));
        assert!(!r.connect_returns());
        r.outputs[0].dry_input = None;
        assert!(r.connect_returns());
        r.outputs[0].sends.clear();
        r.outputs[1].sends[0].coefficient = 0.3;
        let original = r.clone();
        assert!(!r.connect_returns());
        assert_eq!(r, original);
    }
}
