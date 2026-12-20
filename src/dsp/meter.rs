//! Audio writes one atomic snapshot per 100 ms. A reader overlapping a
//! publication skips the read. Neither side needs retries or reader leases.
use super::MAX_PORTS;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};

#[derive(Default, Debug, Clone, Copy, serde::Serialize)]
pub struct Levels {
    pub peak: f64,
    pub rms: f64,
    pub hold: f64,
    pub over_range: bool,
}
pub struct MeterFrame {
    pub window: u64,
    pub inputs: Vec<Levels>,
    pub outputs: Vec<Levels>,
}

#[derive(Default)]
struct Lane {
    peak: AtomicU64,
    rms: AtomicU64,
    hold: AtomicU64,
}
impl Lane {
    fn read(&self) -> Levels {
        let hold = f64::from_bits(self.hold.load(SeqCst));
        Levels {
            peak: f64::from_bits(self.peak.load(SeqCst)),
            rms: f64::from_bits(self.rms.load(SeqCst)),
            hold,
            over_range: hold > 1.,
        }
    }
}

const WIDTH: usize = MAX_PORTS * 2;
pub(super) struct Mailbox {
    version: AtomicU64,
    read_version: AtomicU64,
    missed: AtomicU64,
    lanes: [Lane; WIDTH],
}
impl Default for Mailbox {
    fn default() -> Self {
        Self {
            version: 0.into(),
            read_version: 0.into(),
            missed: 0.into(),
            lanes: std::array::from_fn(|_| Lane::default()),
        }
    }
}
impl Mailbox {
    pub fn overwritten(&self) -> u64 {
        self.missed.load(SeqCst)
    }
    pub fn read(&self, n: usize, m: usize) -> Option<MeterFrame> {
        let v = self.version.load(SeqCst);
        if v == 0 || !v.is_multiple_of(2) {
            return None;
        }
        let frame = MeterFrame {
            window: v / 2,
            inputs: self.lanes[..n].iter().map(Lane::read).collect(),
            outputs: self.lanes[n..n + m].iter().map(Lane::read).collect(),
        };
        if self.version.load(SeqCst) != v {
            return None;
        }
        self.read_version.store(v, SeqCst);
        Some(frame)
    }
}

#[derive(Clone, Copy, Default)]
struct Accumulator {
    peak: f64,
    squares: f64,
    hold: f64,
}
pub(super) struct Meter {
    len: u32,
    count: u32,
    lanes: [Accumulator; WIDTH],
}
impl Meter {
    pub fn new(rate: u32) -> Self {
        Self {
            len: rate / 10,
            count: 0,
            lanes: [Accumulator::default(); WIDTH],
        }
    }
    pub fn sample(&mut self, i: usize, x: f64) {
        let a = &mut self.lanes[i];
        a.peak = a.peak.max(x.abs());
        a.squares += x * x;
    }
    pub fn advance(&mut self, mail: &Mailbox, width: usize) {
        self.count += 1;
        if self.count != self.len {
            return;
        }
        self.count = 0;
        let v = mail.version.fetch_add(1, SeqCst);
        if mail.read_version.load(SeqCst) != v {
            mail.missed.fetch_add(1, SeqCst);
        }
        for (a, l) in self.lanes[..width].iter_mut().zip(&mail.lanes) {
            a.hold = a.hold.max(a.peak);
            l.peak.store(a.peak.to_bits(), SeqCst);
            l.rms
                .store((a.squares / f64::from(self.len)).sqrt().to_bits(), SeqCst);
            l.hold.store(a.hold.to_bits(), SeqCst);
            a.peak = 0.;
            a.squares = 0.;
        }
        mail.version.fetch_add(1, SeqCst);
    }
}
