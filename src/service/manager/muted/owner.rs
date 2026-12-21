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

pub(super) struct RequiredEdge {
    pair: Pair,
    token: Token,
    workers: [Option<Id>; 2],
}

pub(super) struct Gate {
    pub(super) handover: Handover,
    pub(in crate::service::manager) required: usize,
    pub(super) digest: String,
    pub(super) approved: Option<Vec<RequiredEdge>>,
    pub(super) generations: HashMap<Id, u64>,
}

// Local builds have no desktop profile unless explicitly provisioned. Keep
// hardware serials and plugin fingerprints in the private release directory.
const PROFILE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/studio.json"));

fn approved_profile(template: &[u8], current: &Session) -> Result<usize> {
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
    // A divergence pause can only narrow authority. It survives a restart
    // and still prevents staging until explicitly reviewed.
    for (old, new) in expected.routes.iter_mut().zip(&current.routes) {
        if new.paused.is_some() {
            old.paused.clone_from(&new.paused);
        }
    }
    // Layout and bookmarks carry no rendering or routing authority.
    expected.bookmarks.clone_from(&current.bookmarks);
    for (old, new) in expected.nodes.iter_mut().zip(&current.nodes) {
        old.position = new.position;
    }
    // Only the additive application suffix may vary across desktop starts.
    // The entire reviewed prefix, including all hardware selectors, stays pinned.
    if current.nodes.len() < expected.nodes.len()
        || current.routes.len() < expected.routes.len()
        || current.nodes[expected.nodes.len()..].iter().any(|n| {
            !matches!(
                n.selector,
                session::Selector::Virtual { .. } | session::Selector::Application { .. }
            ) && (n.position.is_none()
                || current
                    .routes
                    .iter()
                    .any(|r| r.output.node == n.key || r.input.node == n.key))
        })
        || current.routes[expected.routes.len()..]
            .iter()
            .any(|r| !canvas::application_route(current, r))
    {
        return Err("Invalid application routing extension".into());
    }
    let required = expected.routes.len();
    expected
        .nodes
        .extend_from_slice(&current.nodes[expected.nodes.len()..]);
    expected
        .routes
        .extend_from_slice(&current.routes[expected.routes.len()..]);
    if expected != *current {
        return Err("Studio differs from the reviewed owner build".into());
    }
    Ok(required)
}

pub(in crate::service::manager) fn check_layout(remote: &Path, s: &Session) -> Result<()> {
    if desktop(remote) {
        approved_profile(PROFILE, s)?;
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
        let required = if desktop(remote) {
            approved_profile(PROFILE, s)?
        } else {
            s.routes
                .iter()
                .position(|r| canvas::application_route(s, r))
                .unwrap_or(s.routes.len())
        };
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
            required,
            digest: digest.into(),
            approved: None,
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
        if msg.edit
            && msg.op != "stop"
            && let Some(server) = &self.muted.as_ref().unwrap().server
        {
            server.verify(&self.remote)?;
        }
        match msg.op.as_str() {
            "status" | "watch" | "canvas" | "result" | "explain" | "stop" | "studio-document"
            | "rack-preview" | "owner-arm" | "rack-cancel" => Ok(()),
            "resume"
                if msg.edit
                    && self
                        .editor
                        .base
                        .routes
                        .iter()
                        .take(self.owner_required())
                        .any(|r| r.paused.is_some() && Some(&r.key) == msg.argument.as_ref()) =>
            {
                Ok(())
            }
            "rack-restart" if self.active && msg.argument.is_some() => Ok(()),
            "patch" | "manage" | "patch-once" | "unlink-external" | "resume" | "pause"
            | "forget"
                if self.active && msg.edit =>
            {
                let sup = self.muted.as_ref().unwrap();
                let gate = sup.owner.as_ref().unwrap();

                if matches!(msg.op.as_str(), "resume" | "pause" | "forget")
                    && !self
                        .editor
                        .base
                        .routes
                        .iter()
                        .skip(gate.required)
                        .any(|r| Some(&r.key) == msg.argument.as_ref())
                {
                    return Err("Pinned studio route · review the studio before changing it".into());
                }
                if gate.approved.is_none() && !matches!(msg.op.as_str(), "forget" | "pause") {
                    return Err("Arm the reviewed studio before patching applications".into());
                }
                Ok(())
            }
            "layout" if msg.edit => Ok(()),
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
        for r in s.routes.iter().take(self.owner_required()) {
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

    pub(in crate::service::manager) fn owner_required(&self) -> usize {
        self.muted
            .as_ref()
            .and_then(|s| s.owner.as_ref())
            .map_or(0, |g| g.required)
    }

    fn owner_edges(&self) -> Result<Vec<RequiredEdge>> {
        if !self.live() || !self.active || self.fault.is_some() {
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
        let mut edges = vec![];
        for (r, row) in self
            .editor
            .base
            .routes
            .iter()
            .zip(&self.rows)
            .take(self.owner_required())
        {
            if row.state != "satisfied"
                || row.feedback
                || row.links.len() != 1
                || row.links[0]["state"] != "active"
            {
                return Err(format!(
                    "{} · {} → {} · {}",
                    r.key, r.output.port, r.input.port, row.reason
                ));
            }
            let pair = row.pair.ok_or("No pair")?;
            let token = row.link.ok_or("No link")?;
            let workers = [pair.0.0, pair.1.0].map(|node| {
                sup.workers
                    .iter()
                    .find_map(|(&id, w)| (w.binding.as_ref()?.node == node).then_some(id))
            });
            if workers.iter().any(Option::is_some) && !self.owned.contains(&token) {
                return Err(format!(
                    "Required rack link #{} replaced by an external link",
                    token.id
                ));
            }
            edges.push(RequiredEdge {
                pair,
                token,
                workers,
            });
        }
        if edges.len() != self.owner_required() {
            return Err("Required route count changed".into());
        }
        Ok(edges)
    }

    pub(in crate::service::manager) fn owner_arm(&mut self) -> Result<()> {
        if self.pending.is_some() || self.history_gap {
            return Err("Wait for stable routing before arming".into());
        }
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
    // Authority belongs to a reviewed worker generation. Never grant it by
    // seeing a wire, including a replacement visible before its create ack.
    // owner_arm checks every required wire and its ownership again.
    pub(super) fn owner_dispatch(&mut self) -> bool {
        let live = self.live() && self.active && self.fault.is_none();
        let sup = self.muted.as_mut().unwrap();
        let gate = sup.owner.as_mut().unwrap();
        let Some(approved) = &gate.approved else {
            return true;
        };
        if !live || self.rows.len() < approved.len() {
            sup.workers.clear();
            gate.approved = None;
            gate.generations.clear();
            self.active = false;
            self.fault.get_or_insert_with(|| {
                "Disarmed · lost studio observation · stop and review before restarting".into()
            });
            self.dirty = true;
            return false;
        }
        for ((r, row), edge) in self.editor.base.routes.iter().zip(&self.rows).zip(approved) {
            let RequiredEdge {
                pair,
                token,
                workers,
            } = *edge;
            // Losing a peer retires its ports. A surviving peer may continue
            // processing its remaining inputs. Native feedback checks still
            // cover all observed links, including unsaved paths.
            if workers.iter().flatten().any(|id| {
                sup.workers
                    .get(id)
                    .is_none_or(|w| gate.generations.get(id) != Some(&w.generation))
            }) {
                continue;
            }
            if row.pair == Some(pair)
                && row.link == Some(token)
                && row.state == "satisfied"
                && !row.feedback
                && self.owned.contains(&token)
            {
                continue;
            }
            // Routes entirely outside the workers reconcile independently.
            for id in workers.into_iter().flatten() {
                if sup.workers.remove(&id).is_some() {
                    let detail =
                        format!("{} · expected link #{} · {}", r.key, token.id, row.reason);
                    sup.failures.insert(
                        id,
                        format!("{detail} · inspect Saved routing and restart rack, then arm"),
                    );
                    self.dirty = true;
                }
            }
        }
        true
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
        s.nodes[0].position = Some([12., 20.]);
        s.bookmarks.push(session::Bookmark {
            name: "Desk".into(),
            view: session::CameraView {
                center: [3., 7.],
                zoom: 1.2,
            },
        });
        s.validate().unwrap();
        approved_profile(data, &s).unwrap();
        let out = &mut s.racks.as_mut().unwrap()[0].plan.outputs[0];
        out.trim_db = -12.;
        out.mute = true;
        approved_profile(data, &s).unwrap();
        assert!(approved_profile(b"", &s).is_err());
        s.routes[0].paused = Some("Diverged".into());
        assert_eq!(approved_profile(data, &s).unwrap(), s.routes.len());
        let mut extra = s.routes[0].clone();
        extra.key = "extra".into();
        extra.input.node = "record".into();
        let required = s.routes.len();
        s.routes.push(extra);
        s.validate().unwrap();
        assert_eq!(approved_profile(data, &s).unwrap(), required);
        s.routes.last_mut().unwrap().input.node = "interface".into();
        assert!(approved_profile(data, &s).is_err());
        s.routes.pop();
        s.routes[0].input.port.push('X');
        assert!(approved_profile(data, &s).is_err());
        s.routes[0].input.port.pop();
        s.routes.remove(0);
        assert!(approved_profile(data, &s).is_err());
    }
}
