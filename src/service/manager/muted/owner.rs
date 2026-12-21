//! Additional restrictions on the one-run owner service. No IPC operation
//! can turn an ordinary or diagnostic invocation into an owner service.
use super::*;
use sha2::{Digest, Sha256};
use shoal::dsp::{Key, Value as Target};

// Local handover preferences never come from an imported session. Read once
// per supervisor so a change cannot relax a reviewed activation in flight.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Handover {
    block_processes: Vec<String>,
    block_nodes: Vec<String>,
}

impl Handover {
    fn load() -> Result<Self> {
        let path = PathBuf::from(
            std::env::var_os("XDG_CONFIG_HOME").ok_or("Missing owner config directory")?,
        )
        .join("shoal/handover.json");
        let data = store::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let policy: Self =
            serde_json::from_slice(&data).map_err(|e| format!("{}: {e}", path.display()))?;
        if policy
            .block_processes
            .iter()
            .chain(&policy.block_nodes)
            .any(|s| s.trim().is_empty() || s.trim() != s)
        {
            return Err("Invalid handover name".into());
        }
        Ok(policy)
    }

    fn check(&self, g: &Graph) -> Result<()> {
        for card in &g.cards {
            if let Facts::Node { name: Some(n), .. } = &card.node.record.facts
                && self.block_nodes.contains(n)
            {
                return Err(format!("Handover blocked by node {n}"));
            }
        }
        if !self.block_processes.is_empty() {
            for entry in fs::read_dir("/proc").map_err(|e| e.to_string())?.flatten() {
                if let Ok(meta) = entry.metadata()
                    && meta.uid() == rustix::process::geteuid().as_raw()
                    && let Ok(comm) = fs::read_to_string(entry.path().join("comm"))
                    && self
                        .block_processes
                        .iter()
                        .any(|name| name == comm.trim_end())
                {
                    return Err(format!("Handover blocked by process {}", comm.trim_end()));
                }
            }
        }
        Ok(())
    }
}

pub(super) struct Gate {
    pub(super) handover: Handover,
    pub(super) digest: String,
    pub(super) approved: Option<Vec<(Pair, Token)>>,
    pub(super) awaiting: Option<Token>,
    pub(super) generations: HashMap<Id, u64>,
}

// Local builds have no desktop profile unless explicitly provisioned. Keep
// hardware serials and plugin fingerprints in the private release directory.
const PROFILE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/studio.json"));

fn approved_profile(template: &[u8], current: &Session) -> Result<()> {
    let mut expected =
        Session::decode(template).map_err(|_| "Missing or invalid built-in owner profile")?;
    expected.revision = current.revision;
    for (old, new) in expected
        .racks
        .iter_mut()
        .flatten()
        .zip(current.racks.iter().flatten())
    {
        for (a, b) in old.plan.outputs.iter_mut().zip(&new.plan.outputs) {
            a.mute = b.mute;
            if b.trim_db <= 0. {
                a.trim_db = b.trim_db;
            }
        }
    }
    if expected != *current {
        return Err("Studio differs from the reviewed owner build".into());
    }
    Ok(())
}

impl Supervisor {
    pub(in crate::service::manager) fn owner_authorize(&mut self, remote: &Path) -> Result<()> {
        if desktop(remote) {
            if std::env::var_os("SHOAL_D5_PRIVATE").is_some() {
                return Err("Cannot mix owner and diagnostic grants".into());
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
        remote: &Path,
        path: &Path,
        digest: &str,
        s: &Session,
    ) -> Result<()> {
        let data = store::read(path)?;
        if format!("{:x}", Sha256::digest(&data)) != digest || Session::decode(&data)? != *s {
            return Err("Review the current session digest".into());
        }
        if desktop(remote) {
            approved_profile(PROFILE, s)?;
        }
        let racks = s.racks.as_ref().ok_or("Missing owner racks")?;
        if racks.is_empty()
            || s.routes.is_empty()
            || racks.iter().any(|d| {
                d.plan
                    .outputs
                    .iter()
                    .any(|o| o.bypass || o.dry_input.is_some() || o.trim_db > 0.)
                    || d.plan.inputs.iter().any(|i| i.gain_db > 0.)
            })
        {
            return Err("Require wet-only studio with non-boosting trims".into());
        }
        self.owner = Some(Gate {
            handover: Handover::load()?,
            digest: digest.into(),
            approved: None,
            awaiting: None,
            generations: HashMap::new(),
        });
        Ok(())
    }
}

impl Manager {
    pub(in crate::service::manager) fn owner_mode(&self) -> bool {
        self.muted.as_ref().is_some_and(|s| s.owner.is_some())
    }

    pub(in crate::service::manager) fn owner_command(&self, msg: &Message) -> Result<()> {
        match msg.op.as_str() {
            "status" | "watch" | "canvas" | "result" | "explain" | "stop" | "studio-document"
            | "rack-preview" | "owner-arm" | "rack-cancel" => Ok(()),
            "rack-restart" if self.active && msg.argument.is_some() => Ok(()),
            "activate" if !self.active => self.owner_preflight(),
            "rack-commit" | "rack-adjust"
                if self
                    .muted
                    .as_ref()
                    .unwrap()
                    .owner
                    .as_ref()
                    .unwrap()
                    .approved
                    .is_some() =>
            {
                let change = Change::parse(msg.argument.as_deref().ok_or("Missing parameter")?)?;
                if change.values.iter().all(|v| match (change.address.key, v) {
                    (Key::Trim, Target::Number(x)) => *x <= 0.,
                    (Key::Mute, Target::Switch(_)) => true,
                    _ => false,
                }) {
                    return Ok(());
                }
                Err("Owner preview allows output attenuation and mute only".into())
            }
            _ => Err("Owner preview locks wiring, plugin state and dry paths".into()),
        }
    }

    fn owner_preflight(&self) -> Result<()> {
        if let Some(server) = &self.muted.as_ref().unwrap().server {
            server.verify(&self.remote)?;
        }
        let g = self.view.graph.as_deref().ok_or("No live graph")?;
        self.muted
            .as_ref()
            .unwrap()
            .owner
            .as_ref()
            .unwrap()
            .handover
            .check(g)?;
        let s = &self.editor.base;
        let index = session::resolve::Index::new(g);
        let nodes = s
            .nodes
            .iter()
            .map(|n| (n.key.as_str(), &n.selector))
            .collect::<HashMap<_, _>>();
        for r in &s.routes {
            if r.paused.is_some() {
                return Err(format!("Paused route {}", r.key));
            }
            for (e, out) in [(&r.output, true), (&r.input, false)] {
                if !matches!(nodes[e.node.as_str()], session::Selector::Rack { .. }) {
                    index.endpoint(&nodes, e, out)?;
                }
            }
        }
        // Direct Discord monitor is outside the rack output inhibit. Do not
        // make a previously absent live hardware feed during staging.
        if desktop(&self.remote)
            && s.routes.iter().zip(&self.rows).any(|(r, row)| {
                r.input.node == "playback"
                    && r.output.node == "discord_sink"
                    && row.state != "satisfied"
            })
        {
            return Err("Discord hardware monitor must already be externally established".into());
        }
        let studio = self.studio.as_ref().unwrap();
        for c in s.chains.iter().flatten() {
            studio.owner_ready(c)?;
        }
        Ok(())
    }

    fn allowed_application(&self, g: &Graph, src: Token) -> bool {
        g.cards.iter().any(|c|c.node.key==src && matches!(&c.node.record.facts,Facts::Node{class:Some(k),..} if k=="Stream/Output/Audio"))
    }

    fn owner_edges(&self) -> Result<Vec<(Pair, Token)>> {
        if !self.live()
            || !self.active
            || self.fault.is_some()
            || self.pending.is_some()
            || self.history_gap
        {
            return Err("Need complete stable routing".into());
        }
        let sup = self.muted.as_ref().unwrap();
        if sup.workers.len() != self.editor.base.racks.as_ref().unwrap().len()
            || sup
                .workers
                .values()
                .any(|w| w.binding.is_none() || w.server != self.view.generation)
        {
            return Err("Incomplete worker generation".into());
        }
        let g = self.view.graph.as_deref().ok_or("Missing graph")?;
        let mut edges = vec![];
        for row in &self.rows {
            if row.state != "satisfied"
                || row.feedback
                || row.links.len() != 1
                || row.links[0]["state"] != "active"
            {
                return Err(format!("Unconfirmed route · {}", row.reason));
            }
            edges.push((row.pair.ok_or("No pair")?, row.link.ok_or("No link")?));
        }
        if edges.len() != self.editor.base.routes.len() {
            return Err("Route count changed".into());
        }
        let bound = |node| {
            sup.workers
                .values()
                .any(|w| w.binding.as_ref().unwrap().node == node)
        };
        for wire in &g.wires {
            let bus_stream = self.allowed_application(g, wire.from.0);

            if edges.iter().any(|(_, t)| *t == wire.link.key) {
                if (bound(wire.from.0) || bound(wire.to.0)) && !self.owned.contains(&wire.link.key)
                {
                    return Err("External rack connection".into());
                }
            } else if bound(wire.from.0)
                || bound(wire.to.0)
                || edges
                    .iter()
                    .zip(&self.editor.base.routes)
                    .any(|((p, _), r)| {
                        (p.0 == wire.from && r.output.node == "capture")
                            || (p.1 == wire.to && !(r.input.node == "games_sink" && bus_stream))
                    })
            {
                return Err("Unexpected contributor or rack connection".into());
            }
        }
        Ok(edges)
    }

    pub(in crate::service::manager) fn owner_arm(&mut self) -> Result<()> {
        self.owner_preflight()?;
        let edges = self.owner_edges()?;

        let s = self.muted.as_mut().unwrap();
        let gate = s.owner.as_mut().unwrap();
        let workers = s
            .workers
            .iter()
            .map(|(&id, w)| (id, w.generation))
            .collect();
        if gate.approved.is_some() && gate.generations == workers {
            return Err("Already armed".into());
        }
        gate.approved = Some(edges);
        gate.generations = workers;
        Ok(())
    }
    // A registry observation can precede completion of the checked creation.
    // This exception protects only surviving generations. It never supplies
    // ownership, a binding, or permission to render on the replacement.
    fn pending_replacement(
        &self,
        changed: &HashSet<String>,
        approved: &[(Pair, Token)],
        token: Token,
    ) -> bool {
        let Some(job) = &self.pending else {
            return false;
        };
        let ([key], [leg]) = (job.keys.as_slice(), job.plan.legs.as_slice()) else {
            return false;
        };
        if job.remove || leg.existing.is_some() {
            return false;
        }
        let Some(i) = self.editor.base.routes.iter().position(|r| r.key == *key) else {
            return false;
        };
        let route = &self.editor.base.routes[i];
        let row = &self.rows[i];
        let old = approved[i].0;
        let new = leg.pair;
        let sup = self.muted.as_ref().unwrap();
        let replacement = |name: &str, node| {
            changed.contains(name)
                && sup.workers.iter().any(|(id, w)| {
                    id.to_string() == name
                        && w.server == self.view.generation
                        && w.binding.as_ref().is_some_and(|b| b.node == node)
                })
        };
        let source = replacement(&route.output.node, new.0.0);
        let sink = replacement(&route.input.node, new.1.0);
        route.paused.as_deref() == Some(REVIEW)
            && (source || sink)
            && (source || old.0 == new.0)
            && (sink || old.1 == new.1)
            && row.pair == Some(new)
            && row.link == Some(token)
            && row.links.len() == 1
            && !row.feedback
            && sup
                .owner
                .as_ref()
                .unwrap()
                .awaiting
                .is_none_or(|t| t == token)
    }

    // A failed worker cannot pass its authority to a replacement. Unrelated
    // generations retain authority only for the original physical link set.
    pub(super) fn owner_dispatch(&mut self) -> bool {
        let sup = self.muted.as_ref().unwrap();
        let gate = sup.owner.as_ref().unwrap();
        let Some(approved) = &gate.approved else {
            return true;
        };
        if self.owner_edges().as_ref().ok() == Some(approved) {
            return true;
        }
        let mut awaiting = None;
        if self.live()
            && self.active
            && self.fault.is_none()
            && !self.history_gap
            && let Some(g) = self.view.graph.as_deref()
        {
            let changed = gate
                .generations
                .iter()
                .filter(|(id, n)| sup.workers.get(id).is_none_or(|w| w.generation != **n))
                .map(|(id, _)| id.to_string())
                .collect::<HashSet<_>>();
            if !changed.is_empty()
                && self.rows.len() == approved.len()
                && self
                    .rows
                    .iter()
                    .zip(approved)
                    .zip(&self.editor.base.routes)
                    .all(|((row, (pair, t)), r)| {
                        if changed.contains(&r.output.node) || changed.contains(&r.input.node) {
                            return true;
                        }
                        row.pair == Some(*pair)
                            && row.link == Some(*t)
                            && row.state == "satisfied"
                            && !row.feedback
                            && row.links.len() == 1
                            && row.links[0]["state"] == "active"
                    })
                && g.wires.iter().all(|w| {
                    approved.iter().any(|(_, t)| *t == w.link.key)
                        || self.owned.contains(&w.link.key)
                        || (!approved
                            .iter()
                            .zip(&self.editor.base.routes)
                            .any(|((p, _), r)| {
                                (p.0 == w.from && r.output.node == "capture")
                                    || p.1 == w.to
                                        && !(r.input.node == "games_sink"
                                            && self.allowed_application(g, w.from.0))
                            })
                            && !sup.workers.values().any(|r| {
                                r.binding
                                    .as_ref()
                                    .is_some_and(|b| b.node == w.to.0 || b.node == w.from.0)
                            }))
                        || (awaiting.is_none()
                            && self.pending_replacement(&changed, approved, w.link.key)
                            && {
                                awaiting = Some(w.link.key);
                                true
                            })
                })
            {
                if gate.awaiting != awaiting {
                    if let Some(t) = awaiting {
                        eprintln!(
                            "Recovery · protected wire #{} visible before service ownership · pending {} · replacement inhibited",
                            t.id,
                            self.pending.as_ref().unwrap().keys[0]
                        );
                    }
                    self.muted
                        .as_mut()
                        .unwrap()
                        .owner
                        .as_mut()
                        .unwrap()
                        .awaiting = awaiting;
                }
                return true;
            }
        }
        let s = self.muted.as_mut().unwrap();
        s.workers.clear();
        s.owner.as_mut().unwrap().approved = None;
        self.active = false;
        self.fault = Some("Owner binding lost · disarmed · review before restart".into());
        self.dirty = true;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn immutable_profile() {
        let data = include_bytes!("../../../../tests/m3/sessions/studio.json");
        let mut s = Session::decode(data).unwrap();
        s.revision += 1;
        let out = &mut s.racks.as_mut().unwrap()[0].plan.outputs[0];
        out.trim_db = -12.;
        out.mute = true;
        approved_profile(data, &s).unwrap();
        assert!(approved_profile(b"", &s).is_err());
        s.routes.remove(0);
        assert!(approved_profile(data, &s).is_err());
    }
}
