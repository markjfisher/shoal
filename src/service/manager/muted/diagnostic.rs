//! Authority is local to one invocation of the instrumented service. It
//! cannot be acquired from a session, a reconnect, or a client request.
use super::super::studio::Studio;
use super::*;
use shoal::plugins::{
    Job, RATE,
    diagnostic::{Channel, Request, compatible},
};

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
    pub(in crate::service::manager) fn player(&self, id: Id) -> bool {
        self.diagnostic && self.workers.contains_key(&id)
    }
}
pub(super) struct Link {
    io: Channel,
    pub(super) sent: u64,
    pub(super) feedback: Value,
    last: Option<(u64, u64, u64)>,
    progress: Instant,
}
impl Link {
    pub(super) fn setup(cmd: &mut Command) -> Result<Self> {
        let (parent, child) = UnixStream::pair().map_err(|e| e.to_string())?;
        cmd.env("SHOAL_D5_CHILD", "1")
            .stderr(Stdio::from(OwnedFd::from(child)));
        Ok(Self {
            io: Channel::new(parent)?,
            sent: 0,
            feedback: Value::Null,
            last: None,
            progress: Instant::now(),
        })
    }
    pub(super) fn ready(&self) -> bool {
        self.feedback["received"].as_u64().is_some()
    }
    pub(super) fn pump(&mut self, generation: u64) -> Result<bool> {
        let old = self.ready();
        if !self.io.flush()? && self.progress.elapsed() > CONTROL {
            return Err("Diagnostic channel backpressure".into());
        }
        for _ in 0..8 {
            let Some(msg) = self.io.receive::<Value>()? else {
                break;
            };
            if msg["source"] != "private-native"
                || msg["generation"] != generation
                || msg["received"].as_u64().is_none_or(|s| s > self.sent)
                || msg["applied"].as_u64().is_none_or(|s| s > self.sent)
            {
                return Err("Unverified native feedback".into());
            }
            self.feedback = msg;
            self.progress = Instant::now();
        }
        if self.sent > 0 && self.progress.elapsed() > CONTROL {
            return Err("Native telemetry watchdog".into());
        }
        Ok(old != self.ready())
    }
}

impl Manager {
    pub(in crate::service::manager) fn check_diagnostic(&self, draft: &Session) -> Result<()> {
        let Some(sup) = self.muted.as_ref().filter(|s| s.diagnostic) else {
            return Ok(());
        };
        for id in sup.workers.keys() {
            let find = |s: &Session| s.chains.iter().flatten().find(|c| c.rack == *id).cloned();
            match (find(&self.editor.base),find(draft)){
                (None,None)=>(),
                (Some(a),Some(b)) if a.network.is_some()==b.network.is_some() &&compatible(&a.processors,&b.processors)=>(),
                _=>return Err("Stop this diagnostic rack before changing plugin instances, mappings or saved state".into())
            }
        }
        Ok(())
    }
    pub(in crate::service::manager) fn dispatch_native(&mut self) {
        if !self
            .muted
            .as_ref()
            .is_some_and(|s| s.diagnostic && s.has_workers())
        {
            return;
        }
        let base = &self.editor.base;
        let graph = self.view.graph.as_deref();
        let safe = self.fault.is_none()
            && self.active
            && self.live()
            && graph.is_some_and(|g| {
                session::resolve::rack_feedback(base, g, &self.proofs_for_check().index(base, g))
                    .is_empty()
            });
        let sup = self.muted.as_mut().unwrap();
        let st = self.studio.as_ref().unwrap();
        sup.workers.retain(|id, w| {
            let result = if !safe {
                Err("Unsafe topology or lost authority".to_string())
            } else {
                w.dispatch(base, graph.unwrap(), st, self.sequence)
            };
            if let Err(e) = result {
                self.dirty = true;
                sup.failures.insert(*id, e);
                return false;
            }
            true
        });
    }
}
impl Worker {
    fn dispatch(&mut self, s: &Session, g: &Graph, studio: &Studio, sequence: u64) -> Result<()> {
        let Some(b) = self.binding.as_ref() else {
            return Ok(());
        };
        let link = self.native.as_mut().unwrap();
        if link.sent > 0 && link.feedback["received"] != link.sent {
            return Ok(());
        }
        let id = s
            .racks
            .iter()
            .flatten()
            .find(|d| name(&s.uuid, d.plan.id) == self.name)
            .unwrap()
            .plan
            .id;
        let d = s.racks.iter().flatten().find(|d| d.plan.id == id).unwrap();
        let mut inputs = 0;
        let mut outputs = 0;
        for (i, (_, t, _)) in b.ports.iter().enumerate() {
            if i < d.plan.inputs.len() {
                if g.wires.iter().any(|w| w.to.1 == *t) {
                    inputs |= 1 << i
                }
            } else if g.wires.iter().any(|w| w.from.1 == *t) {
                outputs |= 1 << (i - d.plan.inputs.len())
            }
        }
        let key = (sequence, inputs, outputs);
        if link.last == Some(key) {
            return Ok(());
        }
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
        link.sent += 1;
        link.io.send(&Request {
            job,
            sequence: link.sent,
            inputs,
            outputs,
        })?;
        link.last = Some(key);
        link.progress = Instant::now();
        Ok(())
    }
}
