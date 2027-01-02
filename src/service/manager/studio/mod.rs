//! Offline only. Process lifetime follows committed signal structure, never
//! windows, individual scalar edits or native worker generations.
use super::muted::PathEdit;
use super::*;
use shoal::{
    dsp::Id,
    plugins::{Catalog, Chain, Descriptor, Edit, RATE, fingerprint, patch_timing},
};
use std::process::{Command, Stdio};
mod discovery;
#[cfg(feature = "production")]
mod handoff;
mod runner;
pub(super) use runner::Runner;
#[cfg(feature = "production")]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RecoveryRequest {
    patch_recovery: RecoveryAction,
}
#[cfg(feature = "production")]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RecoveryAction {
    pub rack: Id,
    pub token: String,
    pub discard: bool,
}
fn processing(instances: &[shoal::plugins::Instance]) -> Vec<shoal::plugins::Instance> {
    instances
        .iter()
        .map(shoal::plugins::Instance::processing_copy)
        .collect()
}
fn helper() -> Result<Command> {
    let mut cmd = shoal::plugins::helper_command().map_err(|e| e.to_string())?;
    cmd.stdout(Stdio::piped()).stderr(Stdio::null());
    Ok(cmd)
}
struct Adjustment {
    id: Id,
    key: String,
    value: f32,
    reply: Reply,
    started: Instant,
    ticket: String,
}
// A fresh disposable owner verifies restore, processing and capture while
// all live offline renderers keep advancing on their last committed plans.
pub(super) struct Capture {
    runner: Runner,
    draft: Session,
    rack: Id,
    keys: Vec<Id>,
    structural: bool,
    reply: Reply,
    ticket: String,
    expected: String,
}
pub(super) struct Studio {
    pub(super) capture: Option<Capture>,
    #[cfg(feature = "production")]
    handoff: Option<handoff::Pending>,
    awaiting_activation: bool,
    scan: discovery::Scan,
    generation: u64,
    jobs: HashMap<Id, Runner>,
    temporary: HashMap<Id, Adjustment>,
    faults: HashMap<Id, String>,
    holds: PathBuf,
    subscribers: Vec<Reply>,
    broadcast: Instant,
}
impl Studio {
    #[cfg(feature = "production")]
    pub(super) fn catalog(&self) -> &Catalog {
        &self.scan.catalog
    }
    pub fn new(path: &Path, session: &Session) -> Result<Self> {
        let holds = path.with_extension("failed");
        let faults = if holds.exists() {
            serde_json::from_slice(&store::read(&holds)?).map_err(|e| e.to_string())?
        } else {
            HashMap::new()
        };
        Ok(Self {
            capture: None,
            #[cfg(feature = "production")]
            handoff: None,
            awaiting_activation: std::env::var("SHOAL_AUTO_ACTIVATE").as_deref() == Ok("1"),
            scan: discovery::Scan::new(path, session)?,
            jobs: HashMap::new(),
            temporary: HashMap::new(),
            generation: 0,
            faults,
            holds,
            subscribers: vec![],
            broadcast: Instant::now(),
        })
    }
    pub fn subscribe(&mut self, r: Reply) {
        if self.subscribers.len() < ipc::CLIENTS / 2 {
            self.subscribers.push(r)
        } else {
            let _ = r
                .queue
                .try_send(ipc::frame(&error(4, "Studio watch limit")));
        }
    }
    pub(super) fn lookup(&self, msg: &Message) -> Result<Value> {
        self.scan.lookup(msg)
    }
    pub fn report(&self, session: &Session) -> Value {
        let mut v = json!({"lv2":cfg!(feature="lv2"),"catalog":self.scan.summary(),"scanning":self.scan.busy(),"runners":{},"temporary":{},"faults":self.faults});
        #[cfg(feature = "production")]
        if let Some(h) = &self.handoff {
            v["waiting_graph"] = json!(h.base.rack);
        }
        if let Some(c) = &self.capture {
            v["preparing_rack"] = json!(c.rack);
        }
        // Editors and precision helpers need only exact session bindings,
        // including when the browser has never been opened.
        for i in session.chains.iter().flatten().flat_map(|c| &c.processors) {
            let binding = match self.scan.catalog.resolve(&i.plugin) {
                Ok(path) => json!({"path":path}),
                Err(reason) => json!({"error":reason}),
            };
            v["bindings"][i.id.to_string()] = binding;
        }
        for (k, r) in &self.jobs {
            v["runners"][k.to_string()] = json!({"pid":r.pid(),"generation":r.generation});
        }
        for (k, t) in &self.temporary {
            v["temporary"][k.to_string()] =
                json!({"id":t.id,"key":t.key,"value":t.value,"ticket":t.ticket});
        }
        v
    }
    #[cfg(feature = "private-d5")]
    pub(in crate::service::manager) fn validate_native(
        &self,
        c: &Chain,
        plan: &shoal::dsp::Rack,
    ) -> Result<()> {
        if self.faults.contains_key(&c.rack) {
            return Err("Plugin unavailable".into());
        }
        self.check_publication(c, plan)
    }
    #[cfg(feature = "private-d5")]
    fn check_publication(&self, c: &Chain, plan: &shoal::dsp::Rack) -> Result<()> {
        // A compact edit still has to fit a complete publication after
        // worker replacement. Check maximum-width counters before commit.
        let request = shoal::plugins::diagnostic::Request {
            idle: false,
            inputs: u64::MAX,
            outputs: u64::MAX,
            sequence: u64::MAX,
            job: shoal::plugins::Job {
                generation: u64::MAX,
                plan: plan.clone(),
                network: c.network.clone(),
                paths: self.paths(c)?,
                processors: processing(&c.processors),
                rate: RATE,
                samples: None,
                restart: vec![],
            },
        };
        if serde_json::to_vec(&request)
            .map_err(|e| e.to_string())?
            .len()
            >= ipc::FRAME
        {
            return Err("Rack processing request exceeds 4 MiB · split the rack".into());
        }
        Ok(())
    }
    #[cfg(feature = "private-d5")]
    pub(in crate::service::manager) fn slow_start(&self, c: &Chain) -> bool {
        c.processors.iter().any(|p| {
            p.plugin.format == "VST3"
                && self
                    .scan
                    .catalog
                    .resolve(&p.plugin)
                    .is_ok_and(|path| p.plugin.slow_lifecycle(&path))
        })
    }
    #[cfg(feature = "private-d5")]
    pub(in crate::service::manager) fn offline_starting(&self) -> bool {
        self.jobs.values().any(Runner::starting)
    }
    #[cfg(feature = "production")]
    pub(in crate::service::manager) fn retry_live(
        &mut self,
        c: &Chain,
        plan: &shoal::dsp::Rack,
    ) -> Result<()> {
        if self.faults.contains_key(&c.rack) {
            self.check_publication(c, plan)?;
            self.recover_offline(c)?;
        }
        Ok(())
    }
    fn recover_offline(&mut self, c: &Chain) -> Result<()> {
        if self.scan.busy() || !self.faults.contains_key(&c.rack) {
            return Err("Wait for discovery or no failure".into());
        }
        self.paths(c)?;
        let mut remaining = self.faults.clone();
        remaining.remove(&c.rack);
        discovery::persist(&self.holds, &remaining)?;
        self.faults = remaining;
        Ok(())
    }
    fn paths(&self, c: &Chain) -> Result<Vec<PathBuf>> {
        c.processors
            .iter()
            .map(|p| self.scan.catalog.resolve(&p.plugin))
            .collect()
    }
    #[cfg(feature = "private-d5")]
    pub(super) fn prepare_native(&self, c: &Chain, job: &mut shoal::plugins::Job) -> Result<()> {
        if self.faults.contains_key(&c.rack) {
            return Err(
                "Offline plugin failure · review the rack and choose Recover and restart".into(),
            );
        }
        job.paths = self.paths(c)?;
        job.network = c.network.clone();
        job.processors = processing(&c.processors);
        if let Some(a) = self.temporary.get(&c.rack) {
            job.processors
                .iter_mut()
                .find(|p| p.id == a.id)
                .ok_or("Missing temporary control")?
                .set(&a.key, a.value)?;
        }
        Ok(())
    }
    fn start(&mut self, c: &Chain, boundary: Vec<Id>) -> Result<()> {
        let paths = self.paths(c)?;
        self.generation += 1;
        self.jobs
            .insert(c.rack, Runner::start(self.generation, paths, boundary)?);
        Ok(())
    }
    fn fail(&mut self, id: Id, e: String) {
        self.jobs.remove(&id);
        self.temporary.remove(&id);
        self.faults.insert(id, e.chars().take(256).collect());
    }
}
impl Manager {
    pub(super) fn studio_poll(&mut self, before: u64) {
        let Some(st) = &mut self.studio else { return };
        let mut changed = self.sequence != before;
        let scanned = st.scan.poll();
        // The launcher waits for discovery before activating. Don't race it
        // by instantiating a second, offline copy of every instrument.
        st.awaiting_activation &= !self.active;
        let base = &self.editor.base;
        let chains = base.chains.as_ref().unwrap();
        let exists = |id: &Id| chains.iter().any(|c| c.rack == *id);
        let old = st.faults.len();
        st.faults.retain(|id, _| exists(id));
        let mut save = old != st.faults.len();
        let prev = (st.jobs.len(), st.temporary.len());
        st.jobs.retain(|id, _| exists(id));
        st.temporary.retain(|id, a| {
            exists(id)
                && a.reply.client.strong_count() != 0
                && a.started.elapsed() < Duration::from_secs(30)
        });
        if scanned || prev != (st.jobs.len(), st.temporary.len()) {
            changed = true
        }
        for c in chains {
            let id = c.rack;
            #[cfg(feature = "private-d5")]
            if self
                .muted
                .as_ref()
                .is_some_and(|s| s.player(id) || s.live_failure(id))
            {
                st.jobs.remove(&id);
                continue;
            }
            if st.faults.contains_key(&id) {
                continue;
            }
            let plan = &base
                .racks
                .iter()
                .flatten()
                .find(|d| d.plan.id == id)
                .unwrap()
                .plan;
            let result = (|| {
                let boundary = || session::racks::ports(plan).map(|(_, p)| p.id);
                if st
                    .jobs
                    .get(&id)
                    .is_some_and(|r| boundary().ne(r.boundary.iter().copied()))
                {
                    st.jobs.remove(&id);
                    st.temporary.remove(&id);
                    changed = true;
                }
                if !st.jobs.contains_key(&id) {
                    if st.scan.busy() || st.awaiting_activation {
                        return Ok(());
                    }
                    #[cfg(feature = "private-d5")]
                    if self.muted.as_ref().is_some_and(|s| {
                        s.production() && (s.initializing() || st.offline_starting())
                    }) && st.slow_start(c)
                    {
                        return Ok(());
                    }
                    st.start(c, boundary().collect())?;
                    changed = true;
                } else if scanned {
                    // A running job is pinned to a verified file. A new
                    // duplicate elsewhere only blocks future resolution.
                    st.jobs[&id].verify(c, &st.scan.catalog)?;
                }
                st.jobs
                    .get_mut(&id)
                    .unwrap()
                    .poll(plan, c, st.temporary.get(&id), self.sequence)
            })();
            if let Err(e) = result {
                st.fail(id, e);
                save = true;
                changed = true
            }
        }
        // Offline helpers can also lose the desktop during shutdown.
        if save
            && !muted::system_stopping(&self.remote)
            && let Err(e) = discovery::persist(&st.holds, &st.faults)
        {
            self.fault = Some(e);
            changed = true
        }
        self.sequence = before + u64::from(changed);
        if st.broadcast.elapsed() >= Duration::from_millis(100) && !st.subscribers.is_empty() {
            let mut v = json!({"version":1,"code":0,"instance":self.instance,"racks":{}});
            for (id, r) in &st.jobs {
                if r.fresh() && r.frame["stamp"] == self.sequence {
                    v["racks"][id.to_string()] = r.frame.clone();
                }
            }
            #[cfg(feature = "private-d5")]
            if let Some(s) = &self.muted
                && s.diagnostic
            {
                s.levels(&mut v, self.sequence);
            }
            let bytes = ipc::frame(&v);
            st.subscribers
                .retain(|s| s.client.strong_count() > 0 && s.queue.try_send(bytes.clone()).is_ok());
            st.broadcast = Instant::now()
        }
    }
    pub(super) fn plugin_edit(&mut self, msg: &Message, reply: &Reply) -> Result<String> {
        self.verify_fixture()?;
        #[cfg(feature = "production")]
        if msg.op == "rack-plugin" {
            #[derive(serde::Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Live {
                live_patch: Value,
            }
            if let Ok(arg) = serde_json::from_str::<Live>(msg.argument.as_deref().unwrap_or("")) {
                return self
                    .muted
                    .as_mut()
                    .ok_or("Missing owner")?
                    .live_edit(arg.live_patch);
            }
        }
        let argument = msg.argument.as_deref().unwrap_or("");
        let edit = transfer::decode_edit(argument, &self.editor.base);
        #[cfg(feature = "production")]
        let edit = if edit.is_err()
            && msg.op == "rack-plugin"
            && let Ok(request) = serde_json::from_str::<RecoveryRequest>(argument)
        {
            let Some(edit) = self.recover_patch(request.patch_recovery)? else {
                return Ok("Recovery copy discarded".into());
            };
            Ok(edit)
        } else {
            edit
        };
        let edit = edit?;
        if matches!(
            edit,
            Edit::Set {
                temporary: true,
                ..
            }
        ) != (msg.op == "rack-plugin-adjust")
        {
            return Err("Wrong adjustment lifetime".into());
        }
        self.apply_plugin_edit(edit, msg.expect.as_deref().unwrap(), reply)
    }
    fn apply_plugin_edit(&mut self, edit: Edit, ticket: &str, reply: &Reply) -> Result<String> {
        let expected = self.expect();
        let st = self.studio.as_mut().unwrap();
        if matches!(
            edit,
            Edit::Scan { .. }
                | Edit::ForgetFolder { .. }
                | Edit::Lv2Folder { .. }
                | Edit::EffectFolder { .. }
        ) {
            st.scan.prioritise(&self.editor.base);
        }
        let id = match edit {
            Edit::Duplicate { rack } => {
                if !cfg!(feature = "lv2") || st.temporary.contains_key(&rack) {
                    return Err("Cancel the temporary adjustment first".into());
                }
                let mut draft = self.editor.base.clone();
                let id = session::racks::duplicate(&mut draft, rack)?;
                let c = draft.chains.as_ref().unwrap().last().unwrap();
                let job = shoal::plugins::Job {
                    restart: vec![],
                    network: c.network.clone(),
                    plan: draft.racks.as_ref().unwrap().last().unwrap().plan.clone(),
                    processors: processing(&c.processors),
                    paths: st.paths(c)?,
                    generation: 1,
                    rate: RATE,
                    samples: None,
                };
                self.validate_paths(&draft, id, PathEdit::Structure)?;
                self.studio.as_mut().unwrap().capture = Some(Capture {
                    runner: Runner::prepare(job, false)?,
                    draft,
                    rack: id,
                    keys: vec![],
                    structural: true,
                    expected,
                    ticket: ticket.to_owned(),
                    reply: Reply {
                        client: reply.client.clone(),
                        queue: reply.queue.clone(),
                        canvas: false,
                    },
                });
                return Ok(String::new());
            }
            Edit::Upgrade { uuid, revision } => {
                let mut draft = self.editor.base.clone();
                if !cfg!(feature = "lv2")
                    || draft.schema != 3
                    || draft.uuid != uuid
                    || draft.revision != revision
                    || !st.temporary.is_empty()
                {
                    return Err("Review session upgrade first".into());
                }
                draft.schema = 4;
                self.preflight(&draft)?;
                if let Err(e) = self.editor.stage(&draft) {
                    self.active = false;
                    self.fault = Some(e.clone());
                    return Err(e);
                }
                return Ok("Session upgraded · previous revision backed up".into());
            }
            Edit::EffectFolder {
                folder,
                forget,
                clap,
            } => {
                if !cfg!(feature = "lv2") {
                    return Err("Requires the studio kit".into());
                }
                st.scan.effect_folder(
                    if forget {
                        discovery::Folder::Forget(folder)
                    } else {
                        discovery::Folder::Trust(folder)
                    },
                    clap,
                )?;
                return Ok("Effect folders updated · rescanning".into());
            }
            Edit::Lv2Folder { folder, forget } => {
                if !cfg!(feature = "lv2") {
                    return Err("Rebuild with --features lv2".into());
                }
                st.scan.start(
                    Some(if forget {
                        discovery::Folder::Forget(folder)
                    } else {
                        discovery::Folder::Trust(folder)
                    }),
                    false,
                    true,
                )?;
                return Ok("LV2 preferences updated · rescanning".into());
            }
            Edit::SavePreset { rack, .. } | Edit::ApplyPreset { rack, .. } => rack,
            Edit::ForgetFolder { folder } => {
                st.scan
                    .start(Some(discovery::Folder::Forget(folder)), false, false)?;
                return Ok("Removed custom folder · rescanning".into());
            }
            Edit::Scan { folder, retry } => {
                st.scan
                    .start(folder.map(discovery::Folder::Trust), retry, false)?;
                return Ok("Scanning trusted folders".into());
            }
            Edit::Modular { ref chain, .. } => chain.rack,
            Edit::Insert { rack, .. }
            | Edit::Move { rack, .. }
            | Edit::Remove { rack, .. }
            | Edit::PluginState { rack, .. }
            | Edit::Set { rack, .. }
            | Edit::Cancel { rack }
            | Edit::Recover { rack } => rack,
        };
        #[cfg(feature = "production")]
        if !matches!(edit, Edit::Modular { .. })
            && self.muted.as_ref().is_some_and(|sup| sup.patch_active(id))
        {
            return Err("Use live controls for this program".into());
        }
        if let Some(a) = st.temporary.get(&id)
            && !matches!(&edit, Edit::Cancel { .. })
            && !matches!(&edit,Edit::Set{id,key,..}if *id==a.id&&key==&a.key)
        {
            return Err("Cancel temporary adjustment first".into());
        }
        // A preview only leases a scalar. The published bank and processing
        // topology remain immutable until the ordinary commit path runs.
        if let Edit::Set {
            id: key,
            key: port,
            value,
            temporary: true,
            ..
        } = edit
        {
            let base = &self.editor.base;
            if !base.racks.iter().flatten().any(|r| r.plan.id == id) {
                return Err("Unknown rack".into());
            }
            let processor = base
                .chains
                .iter()
                .flatten()
                .find(|c| c.rack == id)
                .and_then(|c| c.processors.iter().find(|p| p.id == key))
                .ok_or("Unknown processor")?;
            processor.check_set(&port, value)?;

            let available = st.jobs.contains_key(&id);
            #[cfg(feature = "private-d5")]
            let available = available || self.muted.as_ref().is_some_and(|s| s.player(id));
            if !available
                || (!st.temporary.contains_key(&id) && st.temporary.len() >= parameters::MAX_LEASES)
            {
                return Err("Offline target unavailable".into());
            }
            st.temporary.insert(
                id,
                Adjustment {
                    id: key,
                    key: port,
                    value,
                    started: Instant::now(),
                    ticket: ticket.to_owned(),
                    reply: Reply {
                        client: reply.client.clone(),
                        queue: reply.queue.clone(),
                        canvas: false,
                    },
                },
            );
            return Ok("Temporary adjustment · 30 seconds".into());
        }
        let mut draft = self.editor.base.clone();
        let plan = &mut draft
            .racks
            .iter_mut()
            .flatten()
            .find(|d| d.plan.id == id)
            .ok_or("Unknown rack")?
            .plan;
        let chains = draft.chains.as_mut().unwrap();
        if !chains.iter().any(|c| c.rack == id) {
            chains.push(Chain {
                network: None,
                rack: id,
                processors: vec![],
            })
        }
        let c = chains.iter_mut().find(|c| c.rack == id).unwrap();
        if let Edit::Modular { chain, unity } = edit {
            if !cfg!(feature = "lv2") || st.temporary.contains_key(&id) || chain.network.is_none() {
                return Err("Requires LV2 studio and no temporary adjustment".into());
            }
            if c.network.is_none() {
                let mut expected = c.clone();
                expected.network = Some(shoal::network::Network::migrate(
                    plan,
                    &mut expected.processors,
                )?);
                if *chain != expected || unity {
                    return Err("Review the exact migration before editing".into());
                }
                *c = expected;
                let upgrade = draft.schema < 5;
                draft.schema = draft.schema.max(5);
                self.validate_paths(&draft, id, PathEdit::SavedProcessor)?;
                if upgrade {
                    if let Err(e) = self.editor.stage(&draft) {
                        self.active = false;
                        self.fault = Some(e.clone());
                        return Err(e);
                    }
                    self.studio.as_mut().unwrap().jobs.remove(&id);
                    return Ok(
                        "Schema 5 · previous revision backed up · offline history restarted".into(),
                    );
                }
                return self.save_chain(draft, id, true);
            }
            #[cfg(feature = "production")]
            if st.handoff.as_ref().is_some_and(|h| h.base.rack == id) {
                return Err("Graph edit already pending".into());
            }
            for new in &chain.processors {
                if let Some(old) = c.processors.iter().find(|p| p.id == new.id)
                    && old != new
                {
                    return Err("Use the parameter editor for existing processors".into());
                }
            }
            #[cfg(feature = "production")]
            if let Some(owner) = self.muted.as_ref().and_then(|sup| sup.patch_owner(id)) {
                if st.handoff.is_some() {
                    return Err("Another graph edit is pending".into());
                }
                st.handoff = Some(handoff::Pending {
                    target: handoff::Target::Graph { chain, unity },
                    owner,
                    sent: None,
                    started: Instant::now(),
                    base: c.clone(),
                    session: draft.uuid.clone(),
                    plan: plan.clone(),
                    ticket: ticket.to_owned(),
                    reply: Reply {
                        client: reply.client.clone(),
                        queue: reply.queue.clone(),
                        canvas: false,
                    },
                });
                return Ok(String::new());
            }
            if unity && !plan.connect_returns() {
                return Err("Review mixer assignment".into());
            }
            let structural = c.processors != chain.processors;
            let keys = chain
                .processors
                .iter()
                .filter(|p| {
                    p.plugin.metadata.is_some()
                        && p.state.is_empty()
                        && !c.processors.iter().any(|o| o.id == p.id)
                })
                .map(|p| p.id)
                .collect();
            *c = *chain;
            let job = if structural && !c.processors.is_empty() {
                if st.scan.busy() {
                    return Err("Wait for discovery".into());
                }
                Some(shoal::plugins::Job {
                    restart: vec![],
                    network: c.network.clone(),
                    plan: plan.clone(),
                    processors: processing(&c.processors),
                    paths: st.paths(c)?,
                    generation: 1,
                    rate: RATE,
                    samples: None,
                })
            } else {
                None
            };
            self.validate_paths(&draft, id, PathEdit::SavedProcessor)?;
            if let Some(job) = job {
                self.studio.as_mut().unwrap().capture = Some(Capture {
                    runner: Runner::prepare(job, false)?,
                    draft,
                    rack: id,
                    keys,
                    structural,
                    expected,
                    ticket: ticket.to_owned(),
                    reply: Reply {
                        client: reply.client.clone(),
                        queue: reply.queue.clone(),
                        canvas: false,
                    },
                });
                return Ok(String::new());
            }
            return self.save_chain(draft, id, structural);
        }
        if c.network.is_some()
            && matches!(
                edit,
                Edit::Insert { .. } | Edit::Remove { .. } | Edit::Move { .. }
            )
        {
            return Err("Use Graph for modular edits".into());
        }
        let list = &mut c.processors;
        let index = |key| {
            list.iter()
                .position(|p| p.id == key)
                .ok_or("Unknown processor")
        };
        let editor_snapshot = matches!(edit, Edit::PluginState { .. });
        let structural = !matches!(edit, Edit::Set { .. } | Edit::SavePreset { .. });
        let prepare = match &edit {
            Edit::Insert { instance, .. } => Some(instance.id),
            Edit::PluginState { id, .. } | Edit::ApplyPreset { id, .. } => Some(*id),
            Edit::Set { id, .. } if !list[index(*id)?].plugin.modern() => Some(*id),
            _ => None,
        };
        match edit {
            Edit::Duplicate { .. } | Edit::Modular { .. } => unreachable!(),
            Edit::PluginState {
                id: key,
                state,
                controls,
                ..
            } => {
                let i = index(key)?;
                let p = &mut list[i];
                if !p.plugin.modern() {
                    return Err("Wrong state format".into());
                }
                p.plugin.check_snapshot(&controls, &state)?;
                p.controls = controls;
                p.state = state;
            }
            Edit::SavePreset { id: key, name, .. } => {
                let i = index(key)?;
                let p = &mut list[i];
                if p.presets.contains_key(&name) {
                    return Err("Choose a new preset name".into());
                }
                p.presets.insert(
                    name,
                    shoal::plugins::Snapshot {
                        controls: p.controls.clone(),
                        state: p.state.clone(),
                    },
                );
            }
            Edit::ApplyPreset {
                id: key,
                name,
                factory,
                ..
            } => {
                let i = index(key)?;
                let p = &mut list[i];
                let snap = if factory {
                    p.plugin
                        .metadata
                        .as_ref()
                        .and_then(|l| l.factory.get(&name))
                } else {
                    p.presets.get(&name)
                }
                .ok_or("Unknown preset")?;
                p.controls.clone_from(&snap.controls);
                p.state.clone_from(&snap.state);
            }
            Edit::EffectFolder { .. }
            | Edit::Lv2Folder { .. }
            | Edit::Upgrade { .. }
            | Edit::Scan { .. }
            | Edit::ForgetFolder { .. } => unreachable!(),
            Edit::Cancel { .. } => {
                st.temporary.remove(&id);
                return Ok("Restored saved target".into());
            }
            Edit::Recover { .. } => {
                st.recover_offline(c)?;
                return Ok("Offline restart requested".into());
            }
            Edit::Insert {
                instance, unity, ..
            } => {
                if st.scan.busy() {
                    return Err("Wait for discovery".into());
                }
                st.scan.catalog.resolve(&instance.plugin)?;
                if unity && (!list.is_empty() || !plan.connect_returns()) {
                    return Err("Review mixer mapping".into());
                }
                list.push(*instance);
            }
            Edit::Move { id: key, to, .. } => {
                if to >= list.len() {
                    return Err("Invalid destination".into());
                }
                let from = index(key)?;
                let p = list.remove(from);
                list.insert(to, p);
            }
            Edit::Remove { id: key, .. } => {
                let i = index(key)?;
                list.remove(i);
            }
            Edit::Set {
                id: key,
                key: port,
                value,
                ..
            } => {
                let i = index(key)?;
                list[i].set(&port, value)?;
            }
        }
        let job = if let Some(p) = list.iter().find(|p| {
            Some(p.id) == prepare
                && (p.plugin.metadata.is_some()
                    || (structural && self.muted.as_ref().is_some_and(|s| s.production())))
        }) {
            if st.scan.busy() {
                return Err("Wait for discovery".into());
            }
            Some((
                p.plugin.metadata.as_ref().map(|_| p.id),
                shoal::plugins::Job {
                    restart: vec![],
                    network: c.network.clone(),
                    plan: plan.clone(),
                    processors: if c.network.is_some() {
                        processing(list)
                    } else {
                        vec![p.processing_copy()]
                    },
                    paths: if c.network.is_some() {
                        list.iter()
                            .map(|p| st.scan.catalog.resolve(&p.plugin))
                            .collect::<Result<_>>()?
                    } else {
                        vec![st.scan.catalog.resolve(&p.plugin)?]
                    },
                    generation: 1,
                    rate: RATE,
                    samples: None,
                },
            ))
        } else {
            None
        };
        chains.retain(|c| c.network.is_some() || !c.processors.is_empty());
        self.validate_paths(&draft, id, PathEdit::SavedProcessor)?;
        if let Some((key, job)) = job {
            self.studio.as_mut().unwrap().capture = Some(Capture {
                runner: Runner::prepare(job, editor_snapshot)?,
                draft,
                rack: id,
                // Verify restore in the disposable runner, but preserve the
                // original editor bytes. Re-serialisation can change them.
                keys: key.into_iter().filter(|_| !editor_snapshot).collect(),
                structural,
                expected,
                ticket: ticket.to_owned(),
                reply: Reply {
                    client: reply.client.clone(),
                    queue: reply.queue.clone(),
                    canvas: false,
                },
            });
            return Ok(String::new());
        }
        self.save_chain(draft, id, structural)
    }
    pub(super) fn finish_capture(&mut self, published: u64) {
        let Some(s) = self.studio.as_mut() else {
            return;
        };
        let Some(state) = s.capture.as_mut().and_then(|c| c.runner.capture()) else {
            return;
        };
        let verification_start = s.capture.as_ref().and_then(|c| c.runner.verification_start);
        let Capture {
            mut draft,
            rack,
            keys,
            structural,
            reply,
            ticket,
            expected,
            ..
        } = s.capture.take().unwrap();
        if let Some(at) = verification_start {
            patch_timing(
                if state.is_ok() {
                    "verified"
                } else {
                    "verification-failed"
                },
                at,
            );
        }
        let finish = Instant::now();
        let result = (|| {
            #[cfg(feature = "production")]
            if self
                .muted
                .as_ref()
                .is_some_and(|sup| sup.patch_active(rack))
            {
                return Err("Live program changed".into());
            }
            if reply.client.strong_count() == 0
                || self.expect() != expected
                || !self.live()
                || self.fault.is_some()
            {
                return Err("Stale preparation · review and retry".into());
            }
            self.verify_fixture()?;
            let mut states = state.map_err(|reason| format!("Rack unchanged. {reason}"))?;
            for key in keys {
                draft
                    .chains
                    .iter_mut()
                    .flatten()
                    .find(|c| c.rack == rack)
                    .unwrap()
                    .processors
                    .iter_mut()
                    .find(|p| p.id == key)
                    .unwrap()
                    .state = states.remove(&key).ok_or("Missing state confirmation")?;
            }
            self.validate_paths(&draft, rack, PathEdit::SavedProcessor)?;
            self.save_chain(draft, rack, structural)
        })();
        if verification_start.is_some() {
            patch_timing(
                if result.is_ok() {
                    "published"
                } else {
                    "unconfirmed"
                },
                finish,
            );
        }
        self.sequence = published + 1;
        self.refresh();
        self.graph_reply(result, ticket, reply);
    }
    fn graph_reply(&mut self, result: Result<String>, ticket: String, reply: Reply) {
        let v = match result {
            Ok(text) => {
                self.remember(ticket.clone(), text.clone(), Outcome::Complete);
                json!({"version":1,"code":0,"id":ticket,"message":text,"revision":self.editor.base.revision,"instance":self.instance})
            }
            Err(e) => {
                self.remember(ticket, e.clone(), Outcome::Failed);
                error(if self.fault.is_some() { 4 } else { 2 }, &e)
            }
        };
        let _ = reply.queue.try_send(ipc::frame(&v));
    }
    fn save_chain(&mut self, draft: Session, id: Id, structural: bool) -> Result<String> {
        let st = self.studio.as_ref().unwrap();
        let transition = if structural
            && let Some(runner) = st.jobs.get(&id)
            && let Some(old) = self
                .editor
                .base
                .chains
                .iter()
                .flatten()
                .find(|c| c.rack == id && c.network.is_some())
            && let Some(new) = draft
                .chains
                .iter()
                .flatten()
                .find(|c| c.rack == id && c.network.is_some())
        {
            Some(runner.transition(old, new, st.paths(new)?)?)
        } else {
            None
        };
        let changed = self.publish_plan(&draft)?;
        let st = self.studio.as_mut().unwrap();
        st.temporary.remove(&id);
        if changed && let Some(t) = transition {
            st.jobs.get_mut(&id).unwrap().commit(t);
            return Ok("Graph saved · unchanged processors kept their history".into());
        }
        if changed && structural {
            st.jobs.remove(&id);
        }
        Ok(if self.muted.as_ref().is_some_and(|s| s.production()) {
            "Processor chain saved · check applied revision"
        } else if changed && structural {
            "Processor chain saved · offline history restarted"
        } else {
            "Processor chain saved"
        }
        .into())
    }
}

#[cfg(feature = "production")]
impl Studio {
    pub(super) fn relocate(&mut self, path: &Path) {
        self.holds = path.with_extension("failed");
        self.scan.cache_path = path.with_extension("ladspa-cache");
    }
    pub(super) fn scanning(&self) -> bool {
        self.scan.busy()
    }
    pub(super) fn scan_candidate(&mut self) -> bool {
        self.scan.poll();
        self.scan.busy()
    }
}
