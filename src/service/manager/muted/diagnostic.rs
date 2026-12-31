//! Authority is local to one invocation of the instrumented service. It
//! cannot be acquired from a session, a reconnect, or a client request.
use super::super::studio::Studio;
use super::*;
use shoal::plugins::{
    Job, RATE,
    diagnostic::{Channel, Request, Scalar},
};

#[cfg(feature = "production")]
pub(super) mod patch;
impl Supervisor {
    pub(in crate::service::manager) fn authorize(
        &mut self,
        remote: &Path,
        studio: bool,
    ) -> Result<()> {
        let Some(permit) = std::env::var_os("SHOAL_D5_PRIVATE") else {
            return Ok(());
        };
        let root = remote.parent().unwrap();
        let expected = include_str!("../../../../tests/m0/fixture.conf").replace(
            "context.modules = [",
            "context.modules = [\n    { name = libpipewire-module-spa-node-factory }",
        ) + "\ncontext.objects = [\n    { factory = spa-node-factory args = {\n        factory.name = support.node.driver\n        node.name = Private-Driver\n        priority.driver = 20000\n    } }\n]\n";
        // The QA build can select one other exact fixture. Keep the full
        // byte comparison and per-invocation checks for both quanta.
        #[cfg(feature = "service-qa")]
        let expected = if std::env::var_os("SHOAL_QA_INITIAL_256").is_some() {
            expected.replace(
                "context.properties = {",
                "context.properties = {\n    default.clock.quantum = 256",
            )
        } else {
            expected
        };
        if !studio
            || !self.routing
            || permit != format!("{}:{}", remote.display(), self.pid).as_str()
            || [
                "HOME",
                "XDG_CONFIG_HOME",
                "PIPEWIRE_CONFIG_DIR",
                "PIPEWIRE_RUNTIME_DIR",
            ]
            .iter()
            .any(|k| std::env::var_os(k).as_deref() != Some(root.as_os_str()))
            || fs::read_to_string(root.join("fixture.conf")).ok() != Some(expected)
            || fs::read_to_string(root.join("client.conf")).ok().as_deref()
                != Some(include_str!("../../../../tests/m0/client.conf"))
            || !fs::read(format!("/proc/{}/environ", self.pid))
                .is_ok_and(|bytes| bytes.split(|b| *b == 0).any(|s| s == b"SHOAL_AUDIO_TEST=1"))
        {
            return Err(
                "D5 requires the exact disposable audio fixture, socket and server PID".into(),
            );
        }
        self.diagnostic = true;
        Ok(())
    }
    pub(in crate::service::manager) fn levels(&self, v: &mut Value, stamp: u64) {
        self.reports(v, stamp, false);
    }
    pub(in crate::service::manager) fn reports(
        &self,
        v: &mut Value,
        stamp: u64,
        timing_only: bool,
    ) {
        for (id, w) in &self.workers {
            let Some(l) = &w.native else { continue };
            if l.last.is_none_or(|(s, _, _)| s != stamp)
                || l.feedback["applied"] != l.sent
                || l.feedback["samples"] == 0
                || l.last_block.elapsed() > CONTROL
                || l.feedback["metadata_lost"] != l.feedback["progress"]["drops"]
                || !w.running
            {
                continue;
            }
            if timing_only {
                let r = &l.feedback;
                v["racks"][id.to_string()] = json!({"stamp":stamp,"report":{
                    "source":r["source"], "generation":r["generation"], "rate":r["rate"],
                    "peak_render_ns":r["peak_render_ns"], "late":r["late"],
                    "progress":{"xruns":r["progress"]["xruns"],"last":{"duration":r["progress"]["last"]["duration"]}}
                }});
                continue;
            }
            let mut frame = l.feedback.clone();
            frame["frames"] = frame["samples"].clone();
            v["racks"][id.to_string()] = json!({"stamp":stamp,"report":frame});
        }
    }
    pub(in crate::service::manager) fn live_failure(&self, id: Id) -> bool {
        self.production() && self.failures.contains_key(&id)
    }
    pub(in crate::service::manager) fn initializing(&self) -> bool {
        self.workers
            .values()
            .filter_map(|w| w.native.as_ref())
            .any(|l| l.queued || l.initializing())
    }
    pub(in crate::service::manager) fn player(&self, id: Id) -> bool {
        self.diagnostic && self.workers.contains_key(&id)
    }
}
pub(super) struct Link {
    #[cfg(feature = "production")]
    patch: patch::Patch,
    io: Channel,
    plan: Option<Job>,
    pub(super) queued: bool,
    pub(super) sent: u64,
    pub(super) feedback: Value,
    last: Option<(u64, u64, u64)>,
    progress: Instant,
    last_block: Instant,
    loading_until: Option<Instant>,
    retiring: bool,
    deferred_retirement: bool,
}
impl Link {
    pub(super) fn setup(cmd: &mut Command) -> Result<Self> {
        let (parent, child) = UnixStream::pair().map_err(|e| e.to_string())?;
        cmd.env("SHOAL_D5_CHILD", "1")
            .stderr(Stdio::from(OwnedFd::from(child)));
        Ok(Self {
            io: Channel::new(parent)?,
            plan: None,
            queued: false,
            sent: 0,
            feedback: Value::Null,
            #[cfg(feature = "production")]
            patch: Default::default(),
            last: None,
            progress: Instant::now(),
            last_block: Instant::now(),
            loading_until: None,
            retiring: false,
            deferred_retirement: false,
        })
    }
    pub(super) fn initializing(&self) -> bool {
        self.sent == 1 && self.loading_until.is_some()
    }
    pub(super) fn watchdog(&self, reason: &str) -> String {
        if self.initializing() {
            "Plugin initialisation timed out · 8 s · review plugins and restart rack".into()
        } else {
            reason.into()
        }
    }
    pub(super) fn loading(&self) -> bool {
        self.loading_until
            .is_some_and(|until| Instant::now() < until)
    }
    pub(super) fn resume(&mut self) {
        // An inactive rack may wait indefinitely for its first callback.
        // Arm once at resume, never extend the deadline on each heartbeat.
        if std::mem::take(&mut self.deferred_retirement) {
            self.loading_until = Some(Instant::now() + Duration::from_secs(8));
        }
    }
    pub(super) fn ready(&self) -> bool {
        self.feedback["received"].as_u64().is_some()
    }
    pub(super) fn pump(&mut self, generation: u64) -> Result<bool> {
        let old = (self.ready(), self.initializing());
        #[allow(unused_mut)]
        let mut changed = false;
        if !self.io.flush()? && self.progress.elapsed() > CONTROL {
            return Err("Diagnostic channel backpressure".into());
        }
        for _ in 0..8 {
            #[allow(unused_mut)]
            let Some(mut msg) = self.io.receive::<Value>()? else {
                break;
            };
            let monotone = |key: &str| {
                msg[key]
                    .as_u64()
                    .is_some_and(|v| v >= self.feedback[key].as_u64().unwrap_or_default())
            };
            let progress = &msg["progress"];
            let samples = msg["samples"].as_u64().unwrap_or_default();
            if msg["version"] != 2
                || msg["rate"] != RATE
                || !monotone("metadata_lost")
                || progress["drops"]
                    .as_u64()
                    .is_none_or(|d| Some(d) > msg["metadata_lost"].as_u64())
                || progress["samples"] != msg["samples"]
                || progress["first"] != msg["first"]
                || (msg["samples"] == self.feedback["samples"]
                    && *progress != self.feedback["progress"])
                || (progress["sequence"] == msg["applied"]
                    && msg["applied"] != 0
                    && msg["applied_at"] != progress["applied_at"])
                || progress["sequence"].as_u64().is_none_or(|s| {
                    s > self.sent || s < msg["applied"].as_u64().unwrap_or_default()
                })
                || (msg["applied"] != 0
                    && msg["applied_at"].as_u64().is_none_or(|at| at >= samples))
                || (samples > 0
                    && progress["last"]["duration"]
                        .as_u64()
                        .is_none_or(|n| n == 0 || n > 2048 || n > samples))
                || !monotone("received")
                || !monotone("applied")
                || !monotone("samples")
                || msg["applied"].as_u64() > msg["received"].as_u64()
                || msg["source"] != "private-native"
                || msg["generation"] != generation
                || msg["received"].as_u64().is_none_or(|s| s > self.sent)
                || msg["applied"].as_u64().is_none_or(|s| s > self.sent)
            {
                return Err("Unverified native feedback".into());
            }
            if msg["samples"] != self.feedback["samples"] {
                self.last_block = Instant::now();
            }
            if msg["applied"] == self.sent {
                self.retiring = false;
                self.deferred_retirement = false;
                self.loading_until = None;
            } else if msg["received"] == self.sent && (!self.retiring || self.deferred_retirement) {
                self.loading_until = None;
            }
            #[cfg(feature = "production")]
            {
                changed |= self.read_patch(&mut msg);
            }
            self.feedback = msg;
            self.progress = Instant::now();
        }
        if self.sent > 0 && self.progress.elapsed() > CONTROL && !self.loading() {
            return Err(self.watchdog("Native telemetry watchdog"));
        }
        Ok(changed || old != (self.ready(), self.initializing()))
    }
}

impl Manager {
    pub(in crate::service::manager) fn check_diagnostic(&self, draft: &Session) -> Result<()> {
        let Some(sup) = self.muted.as_ref().filter(|s| s.diagnostic) else {
            return Ok(());
        };
        for chain in draft
            .chains
            .iter()
            .flatten()
            .filter(|c| sup.workers.contains_key(&c.rack))
        {
            if self
                .editor
                .base
                .chains
                .iter()
                .flatten()
                .find(|c| c.rack == chain.rack)
                != Some(chain)
            {
                let rack = draft
                    .racks
                    .iter()
                    .flatten()
                    .find(|r| r.plan.id == chain.rack)
                    .ok_or("Missing processor rack")?;
                self.studio
                    .as_ref()
                    .unwrap()
                    .validate_native(chain, &rack.plan)?;
            }
        }
        Ok(())
    }
    pub(in crate::service::manager) fn dispatch_native(&mut self, _published: u64) {
        if !self
            .muted
            .as_ref()
            .is_some_and(|s| s.diagnostic && s.has_workers())
        {
            return;
        }
        #[cfg(feature = "production")]
        if self.muted.as_ref().unwrap().live_gate.is_some() {
            self.authorize_generations(_published);
        }
        let base = &self.editor.base;
        let graph = self.view.graph.as_deref();
        let safe = self.fault.is_none() && self.active && self.live() && graph.is_some();
        let risks = graph
            .map(|g| {
                let edges =
                    session::resolve::rack_edges(base, g, &self.proofs_for_check().index(base, g));
                session::racks::feedback_racks(base, &edges)
            })
            .unwrap_or_default();
        let sup = self.muted.as_mut().unwrap();
        let st = self.studio.as_ref().unwrap();
        // Only the fixed diagnostic graph promises buffers on every linked
        // port. Live cables can disappear before the registry event arrives.
        // The callback zeroes absent inputs and queues only borrowed outputs.
        let required = if sup.production() { None } else { graph };
        // Queue only the initial expensive publication. Workers already
        // own their ports and keep reporting heartbeats while output is
        // inhibited. The slot belongs to the worker generation, so death,
        // stop or replacement cannot orphan it.
        if sup.production() {
            let busy = sup
                .workers
                .values()
                .filter_map(|w| w.native.as_ref())
                .any(Link::initializing)
                || st.offline_starting();
            let mut next = None;
            for (id, w) in &mut sup.workers {
                let Some(link) = w.native.as_mut() else {
                    continue;
                };
                if w.binding.is_none() || link.sent != 0 {
                    continue;
                }
                link.queued = link.queued
                    || base
                        .chains
                        .iter()
                        .flatten()
                        .find(|c| c.rack == *id)
                        .is_some_and(|c| st.slow_start(c));
                if link.queued && !busy && next.is_none_or(|(g, _)| w.generation < g) {
                    next = Some((w.generation, *id));
                }
            }
            if let Some((_, id)) = next {
                sup.workers
                    .get_mut(&id)
                    .unwrap()
                    .native
                    .as_mut()
                    .unwrap()
                    .queued = false;
                self.dirty = true;
            }
        }
        sup.workers.retain(|id, w| {
            let result = if !safe || risks.iter().any(|(rack, _)| rack == id) {
                Err("Unsafe topology or lost authority".to_string())
            } else if w.native.as_ref().is_some_and(|l| l.queued) {
                return true;
            } else {
                w.dispatch(*id, base, required, st, self.sequence, {
                    #[cfg(feature = "production")]
                    {
                        sup.live_gate
                            .as_ref()
                            .is_some_and(|g| g.generations.get(id) != Some(&w.generation))
                    }
                    #[cfg(not(feature = "production"))]
                    {
                        false
                    }
                })
            };
            if let Err(e) = result {
                self.dirty = true;
                if safe {
                    sup.local_faults.insert(*id);
                }
                sup.failures.insert(*id, e);
                return false;
            }
            true
        });
    }
}
impl Worker {
    fn dispatch(
        &mut self,
        id: Id,
        s: &Session,
        required: Option<&Graph>,
        studio: &Studio,
        sequence: u64,
        inhibit: bool,
    ) -> Result<()> {
        let Some(b) = self.binding.as_ref() else {
            return Ok(());
        };
        let link = self.native.as_mut().unwrap();
        if link.sent > 0 && link.feedback["received"] != link.sent {
            return Ok(());
        }
        let d = s.racks.iter().flatten().find(|d| d.plan.id == id).unwrap();
        if link.last.is_some_and(|(stamp, _, _)| stamp == sequence) {
            return Ok(());
        }
        let mut inputs = 0;
        let mut outputs = 0;
        if let Some(g) = required {
            for (id, t, _) in &b.ports {
                if let Some(i) = d.plan.inputs.iter().position(|x| x.port.id == *id)
                    && g.wires.iter().any(|w| w.to.1 == *t)
                {
                    inputs |= 1 << i;
                }
                if let Some(i) = d.plan.outputs.iter().position(|x| x.port.id == *id)
                    && g.wires.iter().any(|w| w.from.1 == *t)
                {
                    outputs |= 1 << i;
                }
            }
        }
        let key = (sequence, inputs, outputs);

        let mut job = Job {
            generation: self.generation,
            plan: d.plan.clone(),
            network: None,
            processors: vec![],
            paths: vec![],
            rate: RATE,
            samples: None,
            restart: vec![],
        };
        if let Some(a) = &self.adjustment
            && !a.apply_to(&mut job.plan)
        {
            return Err("Expired diagnostic adjustment".into());
        }
        if let Some(c) = s.chains.iter().flatten().find(|c| c.rack == id) {
            studio.prepare_native(c, &mut job)?;
        }
        if inhibit {
            for o in &mut job.plan.outputs {
                o.mute = true;
            }
        }
        let previous = link.plan.as_ref();
        if let Some(old) = previous {
            // A promoted program already runs on this owner. Never replay a
            // complete bank into it while dispatching an unrelated mixer edit.
            #[cfg(feature = "production")]
            if link.patch.active()
                && old.processors.len() == 1
                && old.network == job.network
                && old.paths == job.paths
                && job.processors.len() == 1
                && old.processors[0].id == job.processors[0].id
                && old.processors[0].plugin == job.processors[0].plugin
            {
                job.processors.clone_from(&old.processors);
            }
            let mixer = old.plan != job.plan;
            let graph = old.paths != job.paths
                || old.network != job.network
                || old.processors != job.processors;
            if !mixer
                && !graph
                && link
                    .last
                    .is_some_and(|(_, i, o)| (i, o) == (inputs, outputs))
            {
                link.last = Some(key);
                return Ok(());
            }
            if (mixer || graph) && link.feedback["applied"] != link.sent && self.running {
                return Ok(());
            }
        }
        // Both preparing and retiring a bridged controller can block the
        // worker main loop. Retirement happens after receipt, at the audio
        // swap. Keep the same bounded deadline through applied feedback.
        let changed_slow = |from: &Job, to: &Job| {
            from.processors.iter().zip(&from.paths).any(|(p, path)| {
                !to.processors.iter().any(|o| {
                    o.id == p.id
                        && o.plugin == p.plugin
                        && o.state == p.state
                        && o.inputs == p.inputs
                        && o.outputs == p.outputs
                }) && p.plugin.slow_lifecycle(path)
            })
        };
        let retiring = previous.is_some_and(|old| changed_slow(old, &job));
        link.retiring |= retiring;
        link.deferred_retirement |= retiring && !self.running;
        if retiring
            || previous.map_or_else(
                || {
                    job.processors
                        .iter()
                        .zip(&job.paths)
                        .any(|(p, path)| p.plugin.slow_lifecycle(path))
                },
                |old| changed_slow(&job, old),
            )
        {
            link.loading_until = Some(Instant::now() + Duration::from_secs(8));
        }
        let request = Request {
            idle: !self.running,
            job,
            sequence: link.sent + 1,
            inputs,
            outputs,
        };
        if let Some(change) = previous.and_then(|old| Scalar::between(old, &request)) {
            link.io.send(&change)?;
        } else {
            link.io.send(&request)?;
        }
        link.plan = Some(request.job);
        link.sent = request.sequence;
        link.last = Some(key);
        link.progress = Instant::now();
        Ok(())
    }
}
