//! Shared control-side validation and publication. No audio acknowledgement.
use super::*;
use shoal::dsp::{Address, Rack, Value as Target};

pub(super) const MAX_LEASES: usize = ipc::CLIENTS / 3;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Change {
    pub address: Address,
    pub values: Vec<Target>,
}
impl Change {
    pub fn parse(arg: &str) -> Result<Self> {
        serde_json::from_str(arg).map_err(|e| e.to_string())
    }

    pub fn apply(&self, rack: &mut Rack, transient: bool, held: Option<&Lease>) -> Result<()> {
        if held.is_some_and(|l| l.address != self.address) {
            return Err("Commit the adjusted address or cancel first".into());
        }
        if self.values.is_empty()
            || self.values.len() > 256
            || (!transient && self.values.len() != 1)
        {
            return Err("Expected one commit value or 1–256 adjustment values".into());
        }
        for &value in &self.values {
            rack.set_target(self.address, value, transient)
                .map_err(|e| format!("Parameter · {e:?}"))?;
        }
        Ok(())
    }
}

pub(super) struct Lease {
    client: std::sync::Weak<()>,
    _hold: std::sync::mpsc::SyncSender<Arc<Vec<u8>>>,
    address: Address,
    target: Target,
    started: Instant,
    pub ticket: String,
}
impl Lease {
    pub fn new(c: &Change, reply: &Reply) -> Self {
        Self {
            client: reply.client.clone(),
            _hold: reply.queue.clone(),
            address: c.address,
            target: *c.values.last().unwrap(),
            started: Instant::now(),
            ticket: String::new(),
        }
    }
    pub fn expired(&self, limit: Option<Duration>) -> bool {
        self.client.strong_count() == 0 || limit.is_some_and(|max| self.started.elapsed() >= max)
    }
    pub fn report(&self) -> Value {
        json!({"address":self.address,"target":self.target})
    }
}

#[cfg(feature = "service-qa")]
pub(super) fn checkpoint(at: &str) {
    if std::env::var("SHOAL_INTERRUPT").as_deref() == Ok(at) {
        std::process::exit(72)
    }
}
#[cfg(not(feature = "service-qa"))]
pub(super) fn checkpoint(_: &str) {}

impl Manager {
    pub(super) fn publish_plan(&mut self, draft: &Session) -> Result<bool> {
        session::racks::diff(&self.editor.base, draft)?;
        if &self.editor.base == draft {
            return Ok(false);
        }
        #[cfg(feature = "private-d5")]
        self.check_diagnostic(draft)?;
        checkpoint("before-publication");
        if let Err(e) = self.editor.stage(draft) {
            self.active = false;
            self.fault = Some(e.clone());
            return Err(e);
        }
        checkpoint("before-dispatch");
        Ok(true)
    }
}
#[cfg(any(feature = "private-d5", feature = "service-qa"))]
impl Lease {
    pub(super) fn apply_to(&self, plan: &mut Rack) -> bool {
        plan.set_target(self.address, self.target, true).is_ok()
    }
}
