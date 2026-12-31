//! Native authority is tied to one verified service invocation and worker generation.
use super::*;
use sha2::{Digest, Sha256};
type Discovery = std::thread::JoinHandle<Result<(i32, Option<desktop::Server>)>>;

#[derive(Default)]
pub(super) struct Gate {
    pub(super) undo: Option<(Id, session::racks::ports::Inverse)>,
    pub(super) replacing: HashMap<Id, session::racks::ports::Inverse>,
    pub(super) discovery: Option<Discovery>,
    pub(super) generations: HashMap<Id, u64>,
}
impl Supervisor {
    pub(in crate::service::manager) fn live_authorize(&mut self, remote: &Path) -> Result<()> {
        if desktop(remote) {
            if std::env::var_os("SHOAL_D5_PRIVATE").is_some() {
                return Err("Cannot mix live and diagnostic grants".into());
            }
            self.diagnostic = true;
        } else {
            self.authorize(remote, true)?;
            if !self.diagnostic {
                return Err("Private rehearsal requires verified fixture grant".into());
            }
        }
        Ok(())
    }
    pub(in crate::service::manager) fn pin(
        &mut self,
        _remote: &Path,
        path: &Path,
        digest: &str,
        s: &Session,
    ) -> Result<()> {
        let data = store::document(path)?;
        if format!("{:x}", Sha256::digest(&data)) != digest || Session::decode(&data)? != *s {
            return Err("Review the current session digest".into());
        }

        self.live_gate = Some(Gate::default());
        Ok(())
    }
}

impl Manager {
    // Only enabled definitions can auto-bind. A failed launch, explicit
    // stop or lost authority cannot become a restart loop.
    pub(in crate::service::manager) fn bind_new(&mut self) {
        if self.active && self.live() && self.pending.is_none() && self.fault.is_none() {
            self.finish_ports();
        }
        let Some(sup) = self.muted.as_ref().filter(|s| s.production()) else {
            return;
        };
        if !self.active || !self.live() || self.fault.is_some() || self.pending.is_some() {
            return;
        }
        let Some(g) = self.view.graph.as_deref() else {
            return;
        };
        let s = &self.editor.base;
        let Some(d) = s.racks.iter().flatten().find(|d| {
            let id = d.plan.id;
            !d.plan.portless()
                && !sup.held.contains(&id)
                && !sup.workers.contains_key(&id)
                && !sup.failures.contains_key(&id)
                && named(g, &name(&s.uuid, id)).is_empty()
        }) else {
            return;
        };
        let id = d.plan.id;
        let generation = sup.next + 1;
        let result = Worker::spawn(self, d, generation, sup.pid);
        let sup = self.muted.as_mut().unwrap();
        sup.next = generation;
        match result {
            Ok(w) => {
                sup.workers.insert(id, w);
            }
            Err(e) => {
                sup.failures.insert(id, e);
            }
        }
        self.dirty = true;
    }
    pub(super) fn authorize_generations(&mut self, published: u64) {
        let sup = self.muted.as_mut().unwrap();
        let gate = sup.live_gate.as_mut().unwrap();
        gate.generations.retain(|id, generation| {
            sup.workers
                .get(id)
                .is_some_and(|w| w.generation == *generation)
        });
        // A wire may be visible before the create acknowledgement. Never
        // release an unconfirmed generation on that intermediate snapshot.
        if self.pending.is_some()
            || self.history_gap
            || self.rows.len() != self.editor.base.routes.len()
        {
            return;
        }
        for (&id, w) in &sup.workers {
            if w.binding.is_none()
                || w.server != self.view.generation
                || gate.generations.contains_key(&id)
            {
                continue;
            }
            let key = id.to_string();
            let ready =
                self.editor
                    .base
                    .routes
                    .iter()
                    .zip(&self.rows)
                    .all(|(r, row)| {
                        if r.output.node != key && r.input.node != key {
                            return true;
                        }
                        if r.paused.is_some()
                            || plan::application_selector(&self.editor.base, r).is_some()
                        {
                            return true;
                        }
                        // A deliberately idle branch has no link to acknowledge.
                        // Keep its route waiting for normal reconciliation when the
                        // peer starts. Never exempt a starting or ambiguous endpoint.
                        if row.state == "waiting"
                            && !row.feedback
                            && row.pair.is_none()
                            && row.links.is_empty()
                        {
                            let peer = if r.output.node == key {
                                &r.input.node
                            } else {
                                &r.output.node
                            };
                            let session = &self.editor.base;
                            if let Some(session::Selector::Rack { id: other }) = session
                                .nodes
                                .iter()
                                .find(|n| n.key == *peer)
                                .map(|n| &n.selector)
                                && sup.held.contains(other)
                                && !sup.workers.contains_key(other)
                                && !sup.failures.contains_key(other)
                                && self.view.graph.as_deref().is_some_and(|g| {
                                    named(g, &name(&session.uuid, *other)).is_empty()
                                })
                            {
                                return true;
                            }
                        }
                        row.state == "satisfied"
                            && !row.feedback
                            && row.links.len() == 1
                            && row.links[0]["state"] == "active"
                            && row.link.is_some_and(|t| self.owned.contains(&t))
                    });
            if ready {
                gate.generations.insert(id, w.generation);
                // Poll and all authorizations in this pass share one snapshot.
                self.sequence = published + 1;
            }
        }
    }
}

impl Manager {
    fn finish_ports(&mut self) {
        let Some(sup) = self.muted.as_mut().filter(|s| s.production()) else {
            return;
        };
        let gate = sup.live_gate.as_mut().unwrap();
        let mut done = None;
        gate.replacing.retain(|id, _| {
            if sup.failures.contains_key(id) {
                return true;
            }
            if sup.held.contains(id) {
                return false;
            }
            if sup.workers.get(id).is_some_and(|w| {
                w.binding.is_some()
                    && w.native.as_ref().is_some_and(|n| {
                        n.sent > 0
                            && n.feedback["received"] == n.sent
                            && (!w.running || n.feedback["applied"] == n.sent)
                    })
            }) {
                done = Some(*id);
            }
            true
        });
        if let Some(id) = done {
            gate.undo = gate.replacing.remove(&id).map(|u| (id, u));
            self.dirty = true;
        }
        let Some(id) = gate
            .replacing
            .keys()
            .copied()
            .find(|id| sup.failures.contains_key(id))
        else {
            return;
        };
        let inverse = gate.replacing.remove(&id).unwrap();
        let pending = sup.recovery.pending(id);
        let result = (|| -> Result<()> {
            if pending {
                return Err("Review pending native recovery".into());
            }
            let (old, _) = inverse.apply(&self.editor.base)?;
            self.preflight(&old)?;
            self.editor.stage(&old)
        })();
        let sup = self.muted.as_mut().unwrap();
        // Never clear a watchdog hold or repeatedly retry a faulty worker.
        let reason = sup.failures.get_mut(&id).unwrap();
        match result {
            Ok(()) => {
                reason.push_str(" · previous ports restored · Restart to retry");
                if !sup.local_faults.contains(&id) && !sup.held.contains(&id) {
                    sup.failures.remove(&id);
                }
            }
            Err(e) => reason.push_str(&format!(
                " · rollback refused ({e}) · review the previous save before Restart"
            )),
        }
        if sup.failures.contains_key(&id) {
            sup.local_faults.insert(id);
        }
        self.sequence += 1;
        self.dirty = true;
    }
}
