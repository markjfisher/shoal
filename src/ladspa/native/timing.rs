// Callback-owned. No transport timestamp is an index into DSP state.
use serde::Serialize;

#[repr(C)]
#[derive(Default, Copy, Clone, Serialize, Debug, PartialEq)]
pub(super) struct Cycle {
    pub position: u64,
    pub nsec: u64,
    pub driver: u32,
    pub duration: u32,
    pub flags: u32,
    pub stream: u32,
}

#[derive(Default, Copy, Clone, Serialize)]
struct Incident {
    at: u64,
    previous: Cycle,
    current: Cycle,
}

#[derive(Default, Copy, Clone, Serialize)]
pub(super) struct Progress {
    pub samples: u64,
    pub applied_at: u64,
    pub sequence: u64,
    pub schedule: u64,
    pub mixer: u64,
    pub queued: u64,
    pub drops: u64,
    pub first: u64,
    pub last: Cycle,
    pub interval: u64,
    changes: u64,
    discontinuities: u64,
    xruns: u64,
    wakes: u64,
    jumps: u64,
    first_event: Option<Incident>,
}
impl Progress {
    pub fn observe(&mut self, c: Cycle) {
        let previous = self.last;
        let started = self.samples != 0;
        let changed = started && previous.driver != c.driver;
        let wake = started && previous.stream != c.stream;
        let discontinuity = c.flags & 16 != 0; // SPA_IO_CLOCK_FLAG_DISCONT
        let xrun = c.flags & 2 != 0; // SPA_IO_CLOCK_FLAG_XRUN_RECOVER
        let jump = started
            && !changed
            && !wake
            && previous.position.checked_add(previous.duration.into()) != Some(c.position);
        if !started {
            self.first = c.position;
        }
        self.changes += u64::from(changed);
        self.wakes += u64::from(wake);
        self.discontinuities += u64::from(discontinuity);
        self.xruns += u64::from(xrun);
        self.jumps += u64::from(jump);
        let event = changed || wake || discontinuity || jump || xrun;
        if event && self.first_event.is_none() {
            self.first_event = Some(Incident {
                at: self.samples,
                previous,
                current: c,
            });
        }
        self.interval += u64::from(!started || event);
        self.last = c;
        self.samples += u64::from(c.duration);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clock_observation_is_independent_of_render_progress() {
        let mut p = Progress::default();
        for (driver, position, duration, flags, stream) in [
            (14, 12, 31, 0, 1),
            (74, 43, 32, 0, 1),
            (74, 75, 127, 16, 1),
            (74, 202, 128, 2, 1),
            (74, 202, 256, 0, 1),
            (74, 0, 1, 0, 1),
            (74, 9, 2048, 0, 1),
            (74, u64::MAX, 1, 0, 2),
            (74, 0, 1, 0, 2),
        ] {
            p.observe(Cycle {
                driver,
                position,
                duration,
                flags,
                stream,
                nsec: 0,
            });
        }
        assert_eq!(
            (p.changes, p.discontinuities, p.xruns, p.wakes, p.jumps),
            (1, 1, 1, 1, 4)
        );
        assert_eq!(p.first_event.unwrap().at, 31);
        assert_eq!(p.samples, 2625);
    }
}

#[cfg(test)]
#[test]
fn archived_handoffs_and_direct_controls() {
    for chain in ["gain", "mixed"] {
        for route in ["direct", "fanout"] {
            let file = format!("docs/reports/D5-investigation/{chain}-{route}.json");
            let trace: serde_json::Value =
                serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
            let rows = trace["callbacks"]["rack"].as_array().unwrap();
            let mut p = Progress::default();
            for r in rows {
                p.observe(Cycle {
                    driver: r["driver"].as_u64().unwrap() as u32,
                    position: r["position"].as_u64().unwrap(),
                    duration: r["duration"].as_u64().unwrap() as u32,
                    flags: r["flags"].as_u64().unwrap() as u32,
                    nsec: r["clock_ns"].as_u64().unwrap(),
                    stream: 0,
                });
            }
            assert_eq!(p.samples, rows.len() as u64 * 1024);
            assert_eq!(p.changes, u64::from(route == "fanout"));
            assert_eq!(p.jumps, 0);
            if route == "fanout" {
                assert_eq!(rows[1]["status"], 24);
                assert_eq!(p.first_event.unwrap().at, 1024);
            }
        }
    }
}
