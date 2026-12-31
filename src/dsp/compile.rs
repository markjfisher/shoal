//! Control-side validation, ordering and lowering. Nothing here runs on RT.
use super::*;
use std::collections::{HashMap, HashSet};

#[derive(PartialEq)]
pub(super) struct Boundary {
    rack: Id,
    pub inputs: Vec<(Id, Option<String>)>,
    pub returns: Vec<Id>,
    pub outputs: Vec<(Id, Option<String>)>,
}

pub(super) struct Catalog {
    pub metadata: Vec<Metadata>,
    pub committed: Vec<Value>,
    pub desired: Vec<Value>,
}

pub(super) struct Tap {
    pub slot: usize,
    pub gain: usize,
}
pub(super) struct Sum {
    pub first: usize,
    pub end: usize,
}
pub(super) enum Instruction {
    Gain(Tap),
    Mix(Sum),
}
pub(super) struct Strip {
    pub wet: Sum,
    pub dry: Option<usize>,
    pub trim: usize,
    pub bypass: usize,
    pub mute: usize,
}
pub(super) struct Program {
    pub stages: Box<[Instruction]>,
    pub taps: Box<[Tap]>,
    pub outputs: Box<[Strip]>,
    pub master_gain: usize,
    pub master_mute: usize,
}
struct Compiler {
    rack: Id,
    slots: HashMap<Id, usize>,
    taps: Vec<Tap>,
    metadata: Vec<Metadata>,
    values: Vec<Value>,
}
impl Compiler {
    fn parameter(&mut self, processor: Id, key: Key, value: Value) -> Result<usize, Error> {
        let meta = Metadata::new(Address {
            rack: self.rack,
            processor,
            key,
        });
        meta.validate(value)?;
        let index = self.values.len();
        self.metadata.push(meta);
        self.values.push(value);
        Ok(index)
    }
    fn slot(&self, id: Id) -> Result<usize, Error> {
        self.slots.get(&id).copied().ok_or(Error::MissingSource)
    }
    fn mix(&mut self, id: Id, sends: &[Send]) -> Result<Sum, Error> {
        let first = self.taps.len();
        let mut seen = HashSet::new();
        for &Send {
            source,
            coefficient,
        } in sends
        {
            if !seen.insert(source) {
                return Err(Error::DuplicateSend);
            }
            let slot = self.slot(source)?;
            let gain = self.parameter(id, Key::Send(source), Value::Number(coefficient))?;
            self.taps.push(Tap { slot, gain });
        }
        Ok(Sum {
            first,
            end: self.taps.len(),
        })
    }
}
fn validate(r: &Rack) -> Result<(), Error> {
    if r.inputs.len() > MAX_PORTS
        || r.outputs.len() > MAX_PORTS
        || r.returns().len() > MAX_PORTS
        || r.returns.is_none() && (r.inputs.is_empty() || r.outputs.is_empty())
        || r.returns.is_some() && r.inputs.iter().any(|i| i.gain_db != 0.)
        || r.stages.len() > MAX_STAGES
    {
        return Err(Error::Limit);
    }
    let mut total = 0usize;
    for n in r
        .outputs
        .iter()
        .map(|o| o.sends.len())
        .chain(r.stages.iter().map(|p| match &p.stage {
            Stage::Mix(m) => m.len(),
            Stage::Gain { .. } => 0,
        }))
    {
        total = total.checked_add(n).ok_or(Error::Limit)?;
        if total > MAX_SENDS {
            return Err(Error::Limit);
        }
    }
    if let Some(m) = &r.midi
        && (m.listen > 16
            || m.send > 16
            || !(-48..=48).contains(&m.transpose)
            || r.midi_ports().any(|p| p.channel.is_some())
            || r.returns.is_some() && (m.instrument || m.audio_inputs)
            || r.returns.is_none() && m.output.is_some() && !m.instrument
            || r.external(true).count() > MAX_PORTS
            || m.audio_inputs && (!m.instrument || m.output.is_some())
            || m.instrument && (r.inputs.len() != 2 || r.outputs.len() != 2)
            || r.external(false).count() > MAX_PORTS)
    {
        return Err(Error::InvalidPort);
    }
    let mut ids = HashSet::new();
    for id in std::iter::once(r.id)
        .chain(r.midi_ports().map(|p| p.id))
        .chain(r.inputs.iter().map(|i| i.port.id))
        .chain(r.returns.iter().flatten().map(|i| i.port.id))
        .chain(r.stages.iter().map(|p| p.id))
        .chain(r.outputs.iter().map(|o| o.port.id))
    {
        if id.0 == 0 || !ids.insert(id) {
            return Err(Error::InvalidId);
        }
    }
    for p in r
        .inputs
        .iter()
        .map(|i| &i.port)
        .chain(r.returns.iter().flatten().map(|i| &i.port))
        .chain(r.outputs.iter().map(|o| &o.port))
        .chain(r.midi_ports())
    {
        for text in std::iter::once(&p.label).chain(p.channel.as_ref()) {
            if text.len() > 128 || text.trim().is_empty() || text.chars().any(char::is_control) {
                return Err(Error::InvalidPort);
            }
        }
    }
    Ok(())
}

pub(super) fn compile(r: &Rack) -> Result<(Boundary, Catalog, Program), Error> {
    validate(r)?;
    let mut c = Compiler {
        rack: r.id,
        slots: HashMap::new(),
        taps: vec![],
        metadata: vec![],
        values: vec![],
    };
    // The first N scalar slots and gain parameters always correspond to the
    // declared wet return order, regardless of which inputs will be connected.
    for (i, input) in r.returns().iter().enumerate() {
        c.slots.insert(input.port.id, i);
        c.parameter(input.port.id, Key::Gain, Value::Number(input.gain_db))?;
    }
    let mut pending = r.stages.iter().collect::<Vec<_>>();
    let mut stages = Vec::new();
    while !pending.is_empty() {
        let Some(index) = pending.iter().position(|p| match &p.stage {
            Stage::Gain { source, .. } => c.slots.contains_key(source),
            Stage::Mix(sends) => sends.iter().all(|s| c.slots.contains_key(&s.source)),
        }) else {
            let missing = |id| !c.slots.contains_key(&id) && !pending.iter().any(|p| p.id == id);
            return Err(
                if pending.iter().any(|p| match &p.stage {
                    Stage::Gain { source, .. } => missing(*source),
                    Stage::Mix(sends) => sends.iter().any(|s| missing(s.source)),
                }) {
                    Error::MissingSource
                } else {
                    Error::Cycle
                },
            );
        };
        let p = pending.remove(index);
        let op = match &p.stage {
            Stage::Gain { source, db } => Instruction::Gain(Tap {
                slot: c.slot(*source)?,
                gain: c.parameter(p.id, Key::Gain, Value::Number(*db))?,
            }),
            Stage::Mix(sends) => Instruction::Mix(c.mix(p.id, sends)?),
        };
        c.slots.insert(p.id, r.returns().len() + stages.len());
        stages.push(op);
    }
    let mut outputs = Vec::new();
    for o in &r.outputs {
        let id = o.port.id;
        let dry = o
            .dry_input
            .map(|key| {
                r.inputs
                    .iter()
                    .position(|i| i.port.id == key)
                    .ok_or(Error::MissingSource)
            })
            .transpose()?;
        outputs.push(Strip {
            wet: c.mix(id, &o.sends)?,
            dry,
            trim: c.parameter(id, Key::Trim, Value::Number(o.trim_db))?,
            bypass: c.parameter(id, Key::Bypass, Value::Switch(o.bypass))?,
            mute: c.parameter(id, Key::Mute, Value::Switch(o.mute))?,
        });
    }
    // Append after the strip parameters so the return gain slots stay first.
    let master_gain = c.parameter(r.id, Key::Trim, Value::Number(r.master.gain_db))?;
    let master_mute = c.parameter(r.id, Key::Mute, Value::Switch(r.master.mute))?;
    let boundary = Boundary {
        returns: r.returns().iter().map(|i| i.port.id).collect(),
        rack: r.id,
        inputs: r
            .inputs
            .iter()
            .map(|i| (i.port.id, i.port.channel.clone()))
            .collect(),
        outputs: r
            .outputs
            .iter()
            .map(|o| (o.port.id, o.port.channel.clone()))
            .collect(),
    };
    let catalog = Catalog {
        metadata: c.metadata,
        desired: c.values.clone(),
        committed: c.values,
    };
    let program = Program {
        master_gain,
        master_mute,
        stages: stages.into_boxed_slice(),
        taps: c.taps.into_boxed_slice(),
        outputs: outputs.into_boxed_slice(),
    };
    Ok((boundary, catalog, program))
}

#[cfg(test)]
mod ownership {
    use super::*;
    use std::cell::Cell;
    thread_local! {static DROPS:Cell<usize>=const{Cell::new(0)};}
    impl Drop for Program {
        fn drop(&mut self) {
            DROPS.set(DROPS.get() + 1)
        }
    }

    #[test]
    fn destruction_thread_and_final_sample() {
        let port = |id| Port {
            id: Id(id),
            label: "x".into(),
            channel: None,
        };
        let rack = Rack {
            master: Default::default(),
            returns: None,
            midi: None,
            id: Id(1),
            inputs: vec![Inlet {
                port: port(2),
                gain_db: 0.,
            }],
            stages: vec![],
            outputs: vec![Outlet::muted(port(3))],
        };
        let (mut c, mut e) = prepare(&rack, 48000).unwrap();
        c.replace(&rack).unwrap();
        DROPS.set(0);
        for n in [239, 1] {
            e = std::thread::spawn(move || {
                e.render(
                    48000,
                    n,
                    true,
                    &[Input::Disconnected],
                    &mut [Output::Disconnected],
                )
                .unwrap();
                assert_eq!(DROPS.get(), 0);
                e
            })
            .join()
            .unwrap();
            assert_eq!(DROPS.get(), 0);
            let count = usize::from(n == 1);
            assert_eq!(c.collect(), count);
            assert_eq!(DROPS.get(), count);
        }
        drop(e);
        assert_eq!(DROPS.get(), 2);
    }
}
