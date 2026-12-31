//! Single control owner. Collection, compilation and snapshot publication
//! belong on this side, including teardown of the stopped renderer.
use super::{
    compile::{Boundary, Catalog},
    meter::Mailbox,
    render::Engine,
    *,
};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::*},
    },
};

pub(super) enum Update {
    Parameters(Box<[f64]>),
    Replace(Engine),
}
pub(super) struct Packet {
    pub sequence: u64,
    pub update: Update,
}
#[derive(Default)]
pub(super) struct Shared {
    pub stop: AtomicBool,
    pub started: AtomicBool,
    pub applied: AtomicU64,
    pub settled: AtomicU64,
    pub late_blocks: AtomicU64,
    pub invalid_inputs: AtomicU64,
    pub invalid_outputs: AtomicU64,
    pub retired_peak: AtomicU64,
    pub meters: Mailbox,
}
#[derive(Clone, Copy, Debug)]
pub enum Operation {
    Adjust(Value),
    Cancel,
    /// In-memory baseline only. The future session owner must persist first.
    Commit(Value),
}
#[derive(Clone, Copy, Debug)]
pub struct Feedback {
    pub committed: Value,
    pub desired: Value,
    pub applied_target: Option<Value>,
    pub sequence: u64,
}
#[derive(Debug, Default)]
pub struct Status {
    pub faulted: bool,
    pub published: u64,
    pub applied: u64,
    pub settled: u64,
    pub ramping: bool,
    pub staged: bool,
    pub queue_peak: usize,
    pub retired_peak: u64,
    pub late_blocks: u64,
    pub coalesced: u64,
    pub refused: u64,
    pub invalid_inputs: u64,
    pub invalid_outputs: u64,
    pub overwritten_windows: u64,
}
struct Snapshot {
    sequence: u64,
    targets: Vec<(Address, Value)>,
}
impl Catalog {
    fn snapshot(&self, sequence: u64) -> Snapshot {
        Snapshot {
            sequence,
            targets: self
                .metadata
                .iter()
                .map(|m| m.address)
                .zip(self.desired.iter().copied())
                .collect(),
        }
    }
    pub(super) fn linear(&self) -> Box<[f64]> {
        self.metadata
            .iter()
            .zip(&self.desired)
            .map(|(m, &v)| m.linear(v))
            .collect()
    }
}
pub struct Control {
    boundary: Boundary,
    catalog: Catalog,
    shared: Arc<Shared>,
    tx: Producer<Packet>,
    returned: Consumer<Update>,
    history: VecDeque<Snapshot>,
    sequence: u64,
    staged: Vec<bool>,
    coalesced: u64,
    refused: u64,
    peak: usize,
}
pub fn prepare(r: &Rack, rate: u32) -> Result<(Control, Renderer), Error> {
    if !matches!(rate, 44100 | 48000 | 96000) {
        return Err(Error::InvalidRate);
    }
    let (boundary, catalog, program) = compile::compile(r)?;
    let (tx, rx) = RingBuffer::new(QUEUE);
    let (retire, returned) = RingBuffer::new(RETIRE);
    let shared = Arc::new(Shared::default());
    let engine = Engine::new(program, &catalog, r.inputs.len(), r.returns().len());
    let renderer = Renderer::new(rate, engine, rx, retire, shared.clone());
    let control = Control {
        boundary,
        tx,
        returned,
        shared,
        history: VecDeque::from([catalog.snapshot(0)]),
        sequence: 0,
        staged: vec![false; catalog.metadata.len()],
        catalog,
        coalesced: 0,
        refused: 0,
        peak: 0,
    };
    Ok((control, renderer))
}

impl Control {
    pub fn metadata(&self) -> &[Metadata] {
        &self.catalog.metadata
    }
    pub fn safety_stop(&self) {
        self.shared.stop.store(true, Release)
    }
    pub fn status(&self) -> Status {
        let s = &self.shared;
        let settled = s.settled.load(Acquire);
        let applied = s.applied.load(Acquire);
        let faulted = s.stop.load(Acquire) || self.tx.is_abandoned();
        Status {
            faulted,
            published: self.sequence,
            applied,
            settled,
            ramping: !faulted && (applied != settled || !s.started.load(Acquire)),
            staged: self.staged.contains(&true),
            queue_peak: self.peak,
            retired_peak: s.retired_peak.load(Relaxed),
            late_blocks: s.late_blocks.load(Relaxed),
            coalesced: self.coalesced,
            refused: self.refused,
            invalid_inputs: s.invalid_inputs.load(Relaxed),
            invalid_outputs: s.invalid_outputs.load(Relaxed),
            overwritten_windows: s.meters.overwritten(),
        }
    }
    pub fn meters(&self) -> Option<MeterFrame> {
        if self.status().faulted {
            return None;
        }
        self.shared
            .meters
            .read(self.boundary.inputs.len(), self.boundary.outputs.len())
    }
    /// Drop retired buffers and programs here, never on the audio thread.
    pub fn collect(&mut self) -> usize {
        let count = self.returned.slots();
        for _ in 0..count {
            drop(self.returned.pop());
        }
        count
    }
    fn index(&self, a: Address) -> Result<usize, Error> {
        self.metadata()
            .iter()
            .position(|m| m.address == a)
            .ok_or(Error::UnknownParameter)
    }
    // Keep the applied snapshot plus outstanding commands. Addresses survive
    // replacement even when a different compiler order changes every index.
    fn prune(&mut self) {
        let seq = self.shared.applied.load(Acquire);
        while self.history.get(1).is_some_and(|s| s.sequence <= seq) {
            self.history.pop_front();
        }
    }
    pub fn feedback(&mut self, a: Address) -> Result<Feedback, Error> {
        let i = self.index(a)?;
        self.prune();
        let snapshot = &self.history[0];
        Ok(Feedback {
            committed: self.catalog.committed[i],
            desired: self.catalog.desired[i],
            applied_target: snapshot.targets.iter().find(|t| t.0 == a).map(|t| t.1),
            sequence: snapshot.sequence,
        })
    }
    pub fn validate(&self, a: Address, op: Operation) -> Result<(), Error> {
        let m = &self.metadata()[self.index(a)?];
        match op {
            Operation::Adjust(v) if m.adjustable => m.validate(v),
            Operation::Commit(v) if m.committable => m.validate(v),
            Operation::Cancel if m.adjustable => Ok(()),
            _ => Err(Error::WrongAccess),
        }
    }
    /// Adjust is staging only. Flush at a bounded control cadence. Discrete
    /// operations publish immediately, including any earlier adjustments.
    pub fn apply(&mut self, a: Address, op: Operation) -> Result<Option<u64>, Error> {
        self.validate(a, op)?;
        let i = self.index(a)?;
        if self.shared.stop.load(Acquire) || self.tx.is_abandoned() {
            return Err(Error::Faulted);
        }
        if let Operation::Adjust(v) = op {
            if self.staged[i] {
                self.coalesced = self.coalesced.saturating_add(1)
            }
            self.catalog.desired[i] = v;
            self.staged[i] = true;
            return Ok(None);
        }
        self.reserve()?;
        let value = match op {
            Operation::Commit(v) => v,
            _ => self.catalog.committed[i],
        };
        self.catalog.desired[i] = value;
        self.catalog.committed[i] = value;
        Ok(Some(
            self.publish(Update::Parameters(self.catalog.linear())),
        ))
    }
    pub fn flush(&mut self) -> Result<Option<u64>, Error> {
        if !self.staged.contains(&true) {
            return Ok(None);
        }
        self.reserve()?;
        Ok(Some(
            self.publish(Update::Parameters(self.catalog.linear())),
        ))
    }
    /// Preserve tap history when the worker has verified the same routing.
    pub fn retarget(&mut self, r: &Rack) -> Result<u64, Error> {
        let (boundary, catalog, _) = compile::compile(r)?;
        if boundary != self.boundary
            || catalog.metadata.iter().map(|m| m.address).ne(self
                .catalog
                .metadata
                .iter()
                .map(|m| m.address))
        {
            return Err(Error::BoundaryChanged);
        }
        self.reserve()?;
        self.catalog = catalog;
        Ok(self.publish(Update::Parameters(self.catalog.linear())))
    }
    pub fn replace(&mut self, r: &Rack) -> Result<u64, Error> {
        if self.catalog.desired != self.catalog.committed || self.staged.contains(&true) {
            return Err(Error::TransientActive);
        }
        let (boundary, catalog, program) = compile::compile(r)?;
        if boundary != self.boundary {
            return Err(Error::BoundaryChanged);
        }
        self.reserve()?;
        let engine = Engine::new(program, &catalog, r.inputs.len(), r.returns().len());
        self.staged.resize(catalog.metadata.len(), false);
        self.catalog = catalog;
        Ok(self.publish(Update::Replace(engine)))
    }
    fn reserve(&mut self) -> Result<(), Error> {
        if self.shared.stop.load(Acquire) || self.tx.is_abandoned() {
            return Err(Error::Faulted);
        }
        if self.sequence == u64::MAX {
            return Err(Error::Limit);
        }
        if self.tx.is_full() {
            self.refused = self.refused.saturating_add(1);
            return Err(Error::Busy);
        }
        self.prune();
        Ok(())
    }
    fn publish(&mut self, update: Update) -> u64 {
        self.sequence += 1;
        self.history.push_back(self.catalog.snapshot(self.sequence));
        self.staged.fill(false);
        self.peak = self.peak.max(QUEUE - self.tx.slots() + 1);
        // Only this producer can consume the slot checked by reserve().
        assert!(
            self.tx
                .push(Packet {
                    sequence: self.sequence,
                    update
                })
                .is_ok()
        );
        self.sequence
    }
}
