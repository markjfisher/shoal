//! Live authority ends with the supervised Link. No recovery file, draft or
//! client socket survives as a publication authority.
use super::*;
use crate::service::manager::studio::Runner;
use shoal::plugins::{Snapshot, seal_streams};
use std::sync::Arc;
mod recovery;
pub(in crate::service::manager::muted) use recovery::Recovery;

pub(in crate::service::manager) fn enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("SHOAL_LIVE_PATCH").as_deref() == Ok("1"))
}
// Encoded payload budget across owners, plus at most one in-flight
// candidate. Recovery has a separate bounded sidecar.
pub(in crate::service::manager::muted) const BUDGET: usize = 4 * shoal::plugins::EFFECT_BYTES;
const QUIET: Duration = Duration::from_millis(120);
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Revision {
    program: u64,
    edit: u64,
}
#[derive(Default)]
pub(super) struct Patch {
    rev: Revision,
    snapshot: Option<Arc<Snapshot>>,
    bytes: usize,
    busy: bool,
    collecting: bool,
    awaiting: Option<u64>,
    eligible: Option<Instant>,
    saved: bool,
    dirty: Option<Instant>,
    checkpoint: bool,
    write_error: Option<String>,
    failure: Option<String>,
    serial: u64,
    checked: Option<u64>,
    releasing: Option<(u64, Arc<Snapshot>)>,
    released: Option<u64>,
}
impl Patch {
    pub(super) fn active(&self) -> bool {
        self.rev.program != 0
    }
    fn ready(&self) -> bool {
        self.snapshot.is_some() && !self.busy && self.awaiting.is_none() && self.releasing.is_none()
    }
    fn verified_for_graph(&self, program: u64) -> Result<Option<Arc<Snapshot>>> {
        if self.rev.program != program {
            return Err("Native program changed · review graph and retry".into());
        }
        if let Some(e) = &self.failure {
            return Err(format!("Graph unchanged · {e}"));
        }
        Ok(if self.saved && self.ready() {
            self.snapshot.clone()
        } else {
            None
        })
    }
    fn matches(&self, rev: Revision, candidate: &Arc<Snapshot>) -> bool {
        self.ready()
            && self.rev == rev
            && self
                .snapshot
                .as_ref()
                .is_some_and(|s| Arc::ptr_eq(s, candidate))
    }
    fn replace(&mut self, r: Revision) {
        self.rev = r;
        self.dirty.get_or_insert_with(Instant::now);
        self.checkpoint = false;
        self.write_error = None;
        self.failure = None;
        self.saved = false;
        self.checked = None;
        self.awaiting = None;
        self.eligible = Some(Instant::now() + QUIET);
    }
    fn invalidate(&mut self, e: String) {
        self.snapshot = None;
        self.bytes = 0;
        self.collecting = false;
        self.failure = Some(e);
        self.eligible = None;
        self.saved = false;
        self.checked = None;
        self.awaiting = None;
    }
    fn observe(&mut self, job: &Job, mut v: Value, answer: Value) -> Result<bool> {
        let [p] = job.processors.as_slice() else {
            return Err("Ambiguous plugin instance".into());
        };
        let r = Revision {
            program: v["program"].as_u64().ok_or("Missing program revision")?,
            edit: v["edit"].as_u64().ok_or("Missing edit revision")?,
        };
        if r.program == 0
            || v["identity"] != format!("{}:{}", p.id, p.plugin.sha256)
            || p.plugin.format != "VST3"
            || !p
                .plugin
                .metadata
                .as_ref()
                .is_some_and(|m| m.editor == Some(true) && m.midi)
            || !job.plan.midi.as_ref().is_some_and(|m| m.instrument)
            || job.network.is_none()
        {
            return Err("Unconfirmed live program owner".into());
        }
        let mut changed = false;
        if r.program != self.rev.program || self.collecting {
            if r.program < self.rev.program {
                return Err("Old program notification".into());
            }
            if self.collecting && self.rev == r && v["capturing"] == true {
                return Ok(false);
            }
            self.replace(r);
            self.snapshot = None;
            self.bytes = 0;
            self.collecting = v["capturing"] == true;
            if self.collecting {
                self.busy = true;
                return Ok(true);
            }
            if let Some(reason) = v["error"].as_str() {
                return Err(reason.chars().take(180).collect());
            }
            if r.edit != 0 {
                return Err("Missing initial bank".into());
            }
            let mut snap: Snapshot =
                serde_json::from_value(v["snapshot"].take()).map_err(|_| "Invalid live capture")?;
            seal_streams(&mut snap.state);
            p.plugin.check_snapshot(&snap.controls, &snap.state)?;
            // Allow for future changes in the printed length of each f32.
            self.bytes = serde_json::to_vec(&snap)
                .map_err(|_| "Cannot size live patch")?
                .len()
                + 24 * snap.controls.len();
            self.snapshot = Some(Arc::new(snap));
            changed = true;
        } else if self.snapshot.is_none() {
            return Ok(false);
        } else if let Some(reason) = v["error"].as_str() {
            return Err(reason.chars().take(180).collect());
        } else if r != self.rev {
            let port = v["port"].as_u64().ok_or("Missing applied parameter")? as usize;
            let x = v["value"].as_f64().ok_or("Missing applied value")? as f32;
            if r.edit != self.rev.edit + 1
                || port >= p.plugin.ports.len()
                || !p.plugin.editable(port)
                || !p.plugin.valid(port, x)
            {
                return Err("Invalid live edit acknowledgement".into());
            }
            Arc::make_mut(self.snapshot.as_mut().unwrap())
                .controls
                .insert(p.plugin.key(port), x);
            self.replace(r);
            changed = true;
        }
        let busy = v["busy"] == true;
        if busy != self.busy {
            self.busy = busy;
            changed = true;
            self.checked = None;
        }
        if let Some(n) = answer[0].as_u64()
            && n == self.serial
        {
            if answer[1] != true {
                self.awaiting = None;
                changed = true;
            } else if self.ready() {
                self.checked = Some(n)
            }
        }
        Ok(changed)
    }
}

impl Link {
    pub(in crate::service::manager::muted) fn retained_bytes(&self) -> usize {
        self.patch.bytes
    }
    pub(in crate::service::manager::muted) fn reserve_patch(&mut self, remaining: &mut usize) {
        if let Some(left) = remaining.checked_sub(self.patch.bytes) {
            *remaining = left;
        } else {
            self.patch.invalidate(
                "Live patch budget full · reselect after stopping another instrument".into(),
            );
        }
    }
    pub(super) fn read_patch(&mut self, frame: &mut Value) -> bool {
        let Some(row) = frame.as_object_mut() else {
            return false;
        };
        let answer = row.remove("answer").unwrap_or_default();
        if let Some((n, _)) = &self.patch.releasing
            && answer[0] == *n
        {
            let p = &mut self.patch;
            let (n, s) = p.releasing.take().unwrap();
            p.awaiting = None;
            if answer[1] == true {
                // The worker adopted this exact verified bank as its schedule
                // baseline. Mirror that acknowledgement even if the client left.
                let proc = &mut self.plan.as_mut().unwrap().processors[0];
                proc.controls.clone_from(&s.controls);
                proc.state.clone_from(&s.state);
                *p = Patch {
                    serial: n,
                    released: Some(n),
                    ..Patch::default()
                };
                return true;
            }
        }
        let Some(v) = row.remove("live_patch") else {
            return false;
        };
        if !enabled() {
            return false;
        }
        let Some(job) = &self.plan else { return false };
        match self.patch.observe(job, v, answer) {
            Ok(changed) => changed,
            Err(reason) => {
                self.patch.invalidate(reason);
                true
            }
        }
    }
    pub(in crate::service::manager) fn patch_report(&self) -> Value {
        let p = &self.patch;
        if !p.active() {
            return Value::Null;
        }
        let Some(job) = self.plan.as_ref().filter(|j| j.processors.len() == 1) else {
            return Value::Null;
        };
        json!({"id":job.processors[0].id,"generation":job.generation,"program":p.rev.program,"edit":p.rev.edit,
            "checkpoint":p.checkpoint,"write_error":p.write_error,"capturing":p.collecting,"valid":p.snapshot.is_some(),"busy":!p.ready(),"saved":p.saved,"error":p.failure})
    }
    fn command(&mut self, mut v: Value) -> Result<u64> {
        let p = &mut self.patch;
        p.serial += 1;
        p.checked = None;
        v["serial"] = json!(p.serial);
        v["generation"] = json!(self.plan.as_ref().unwrap().generation);
        self.io.send(&json!({"live_command":v}))?;
        Ok(p.serial)
    }
}
pub(in crate::service::manager) struct Check {
    rack: Id,
    pid: u32,
    generation: u64,
    rev: Revision,
    // Holding the immutable captured object also fences A → B → A, even if
    // values or opaque streams compare equal. Edits use copy-on-write.
    candidate: Arc<Snapshot>,
    session: String,
    base: shoal::plugins::Chain,
    plan: shoal::dsp::Rack,
    runner: Runner,
    challenge: Option<(u64, Instant)>,
    started: Instant,
}
impl Check {
    fn matches(&self, w: &Worker, base: &Session) -> bool {
        w.binding.is_some()
            && w.adjustment.is_none()
            && w.generation == self.generation
            && w.child.id() == self.pid
            && w.native.as_ref().is_some_and(|l| {
                l.patch.matches(self.rev, &self.candidate)
                    && l.feedback["applied"] == l.sent
                    && l.plan.as_ref().is_some_and(|j| j.plan == self.plan)
            })
            && self.session == base.uuid
            && base.chains.iter().flatten().any(|c| c == &self.base)
            && base.racks.iter().flatten().any(|r| r.plan == self.plan)
    }
}
impl Supervisor {
    pub(in crate::service::manager) fn patch_active(&self, id: Id) -> bool {
        self.workers
            .get(&id)
            .and_then(|w| w.native.as_ref())
            .is_some_and(|l| l.patch.active())
    }
    pub(in crate::service::manager) fn patch_owner(&self, id: Id) -> Option<(u64, u64)> {
        let w = self.workers.get(&id)?;
        let p = &w.native.as_ref()?.patch;
        p.active().then_some((w.generation, p.rev.program))
    }

    pub(in crate::service::manager) fn handoff(
        &mut self,
        chain: &shoal::plugins::Chain,
        (generation, program): (u64, u64),
        sent: &mut Option<u64>,
    ) -> Result<bool> {
        let id = chain.rack;
        let w = self
            .workers
            .get_mut(&id)
            .filter(|w| {
                w.generation == generation
                    && w.binding.is_some()
                    && self.live_gate.as_ref().and_then(|g| g.generations.get(&id))
                        == Some(&generation)
            })
            .ok_or("Live worker changed")?;
        let l = w.native.as_mut().ok_or("Missing live worker")?;
        let p = &l.patch;
        if let Some(n) = *sent {
            if p.releasing.as_ref().is_some_and(|r| r.0 == n) {
                return Ok(false);
            }
            return if p.released == Some(n)
                && !p.active()
                && l.plan.as_ref().is_some_and(|j| {
                    j.processors.len() == 1
                        && chain.processors.len() == 1
                        && j.processors[0] == chain.processors[0].processing_copy()
                }) {
                Ok(true)
            } else {
                Err("Live controls changed during graph edit · retry".into())
            };
        }
        let Some(s) = p.verified_for_graph(program)? else {
            return Ok(false);
        };
        if l.feedback["applied"] != l.sent {
            return Ok(false);
        }
        let [proc] = chain.processors.as_slice() else {
            return Err("Instrument changed".into());
        };
        if proc.controls != s.controls || proc.state != s.state {
            return Err("Verified patch changed".into());
        }
        let n = l.command(json!({"release":&*s,"program":program,"edit":p.rev.edit}))?;
        l.patch.releasing = Some((n, s));
        l.patch.awaiting = Some(n);
        *sent = Some(n);
        Ok(false)
    }
    pub(in crate::service::manager) fn canvas_patches(&self, v: &mut Value) {
        for (rack, w) in &self.workers {
            if let Some(link) = &w.native
                && let Some(s) = &link.patch.snapshot
                && !link.patch.saved
            {
                v["live_controls"][rack.to_string()] =
                    json!(s.controls.values().collect::<Vec<_>>());
            }
        }
    }
    pub(in crate::service::manager) fn live_edit(&mut self, mut v: Value) -> Result<String> {
        let rack = serde_json::from_value(v["rack"].take()).map_err(|_| "Missing rack")?;
        let w = self
            .workers
            .get_mut(&rack)
            .filter(|w| w.binding.is_some())
            .ok_or("Missing owner")?;
        let l = w.native.as_mut().ok_or("Not live")?;
        let p = &mut l.patch;
        if !enabled()
            || self
                .live_gate
                .as_ref()
                .and_then(|g| g.generations.get(&rack))
                != Some(&w.generation)
            || !p.ready()
            || v["id"] != l.plan.as_ref().unwrap().processors[0].id.to_string()
            || v["generation"] != w.generation
            || v["program"] != p.rev.program
            || v["edit"] != p.rev.edit
        {
            return Err("Live patch changed. Check controls.".into());
        }
        if v["retry"] == true && p.failure.is_some() {
            p.failure = None;
            p.write_error = None;
            p.eligible = Some(Instant::now());
            return Ok("Retrying live patch verification".into());
        }
        let instance = &l.plan.as_ref().unwrap().processors[0];
        let d = &instance.plugin;
        let i = (0..d.ports.len())
            .find(|&i| d.editable(i) && v["key"] == d.key(i))
            .ok_or("Unknown parameter")?;
        let x = v["value"].as_f64().ok_or("Invalid value")? as f32;
        if !d.valid(i, x) {
            return Err("Invalid live parameter".into());
        }
        let serial =
            l.command(json!({"program":v["program"],"edit":v["edit"],"port":i,"value":x}))?;
        l.patch.awaiting = Some(serial);
        Ok("Live edit requested · awaiting audio confirmation".into())
    }
}

impl Manager {
    pub(in crate::service::manager) fn poll_live_patch(&mut self) {
        let Some(sup) = self.muted.as_mut() else {
            return;
        };
        if !sup.production() || self.stopping || !enabled() {
            return;
        }
        self.checkpoint_changed |= sup.checkpoint(&self.editor, false);
        // Keep enforcing helper deadlines during other service operations.
        let occupied = self.pending.is_some() || self.moving.is_some();
        if let Some(mut check) = sup.check.take() {
            let id = check.rack;
            let Some(w) = sup.workers.get_mut(&id) else {
                return;
            };
            let Some(l) = w.native.as_mut() else { return };
            let result = if let Some((n, sent)) = check.challenge {
                if l.patch.checked == Some(n) {
                    Some(Ok(()))
                } else if l.patch.serial != n || l.patch.rev != check.rev || l.patch.busy {
                    return;
                } else if sent.elapsed() > CONTROL {
                    Some(Err("Live revision unconfirmed".into()))
                } else {
                    None
                }
            } else {
                check.runner.capture().map(|r| {
                    shoal::plugins::patch_timing(
                        if r.is_ok() {
                            "live-verified"
                        } else {
                            "live-verification-failed"
                        },
                        check.started,
                    );
                    r.map(drop)
                })
            };
            let Some(mut result) = result else {
                sup.check = Some(check);
                return;
            };
            if occupied
                || !check.matches(w, &self.editor.base)
                || sup.live_gate.as_ref().and_then(|g| g.generations.get(&id))
                    != Some(&w.generation)
                || self.studio.as_ref().is_none_or(|s| s.capture.is_some())
                || !self.active
                || self.fault.is_some()
            {
                return;
            }
            if result.is_ok() && check.challenge.is_none() {
                match w.native.as_mut().unwrap().command(json!({"check":true})) {
                    Ok(n) => {
                        check.challenge = Some((n, Instant::now()));
                        sup.check = Some(check);
                        return;
                    }
                    Err(e) => result = Err(e),
                }
            }
            let at = Instant::now();
            let result = result.and_then(|()| self.promote(&check));
            let sup = self.muted.as_mut().unwrap();
            let l = sup.workers.get_mut(&id).unwrap().native.as_mut().unwrap();
            l.patch.saved = result.is_ok();
            l.patch.failure = result
                .err()
                .map(|e| format!("Not saved · {}", e.chars().take(240).collect::<String>()));
            l.patch.eligible = None;
            if l.patch.saved {
                l.patch.checkpoint = false;
                l.patch.dirty = None;
                // An identical program can complete without incrementing
                // the session revision. Reconcile its checkpoint as well.
                sup.recovery.scan(&self.editor);
            }
            self.sequence += 1;
            self.refresh();
            shoal::plugins::patch_timing("live-publication", at);
            return;
        }
        let Some(st) = self.studio.as_ref() else {
            return;
        };
        if occupied || st.capture.is_some() || self.fault.is_some() || !self.active {
            return;
        }
        let Some((&id, w)) = sup
            .workers
            .iter_mut()
            .filter(|(_, w)| w.binding.is_some() && w.adjustment.is_none())
            .filter_map(|(id, w)| {
                let l = w.native.as_ref()?;
                let due = l.patch.eligible?;
                if sup.live_gate.as_ref()?.generations.get(id) != Some(&w.generation) {
                    return None;
                }
                if !l.patch.ready() || due > Instant::now() || l.feedback["applied"] != l.sent {
                    return None;
                }
                let job = l.plan.as_ref()?;
                if !self
                    .editor
                    .base
                    .racks
                    .iter()
                    .flatten()
                    .any(|r| r.plan == job.plan)
                    || !self.editor.base.chains.iter().flatten().any(|c| {
                        c.rack == *id
                            && c.network == job.network
                            && c.processors.len() == 1
                            && c.processors[0].id == job.processors[0].id
                            && c.processors[0].plugin == job.processors[0].plugin
                    })
                {
                    return None;
                }
                Some((due, id, w))
            })
            .min_by_key(|(due, _, _)| *due)
            .map(|(_, id, w)| (id, w))
        else {
            return;
        };
        let Some(l) = w.native.as_mut() else { return };
        let mut job = l.plan.clone().unwrap();
        let Some(c) = self
            .editor
            .base
            .chains
            .iter()
            .flatten()
            .find(|c| c.rack == id)
        else {
            return;
        };
        let s = l.patch.snapshot.as_ref().unwrap();
        let proc = &mut job.processors[0];
        proc.state.clone_from(&s.state);
        proc.controls.clone_from(&s.controls);
        let plan = job.plan.clone();
        let started = Instant::now();
        match Runner::prepare(job, true) {
            Ok(runner) => {
                sup.check = Some(Check {
                    rack: id,
                    pid: w.child.id(),
                    generation: w.generation,
                    rev: l.patch.rev,
                    candidate: s.clone(),
                    session: self.editor.base.uuid.clone(),
                    base: c.clone(),
                    plan,
                    runner,
                    started,
                    challenge: None,
                })
            }
            Err(e) => {
                l.patch.failure = Some(e);
                l.patch.eligible = None;
                if l.patch.saved {
                    self.muted.as_mut().unwrap().recovery.scan(&self.editor);
                }
                self.sequence += 1
            }
        }
    }
    fn promote(&mut self, c: &Check) -> Result<()> {
        self.verify_fixture()?;
        if store::load(&store::session_path(&self.name)?)? != self.editor.base {
            return Err("Stale session on disk".into());
        }
        let mut draft = self.editor.base.clone();
        let chain = draft
            .chains
            .iter_mut()
            .flatten()
            .find(|x| x.rack == c.rack)
            .ok_or("Changed rack")?;
        c.runner
            .verify(chain, self.studio.as_ref().unwrap().catalog())?;
        let snap = &c.candidate;
        chain.processors[0].controls.clone_from(&snap.controls);
        chain.processors[0].state.clone_from(&snap.state);
        self.validate_paths(&draft, c.rack, PathEdit::SavedProcessor)?;
        self.publish_plan(&draft)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn job() -> Job {
        let id = Id(1);
        let mut plan = serde_json::from_str::<Value>(include_str!(
            "../../../../../tests/m3/sessions/studio.json"
        ))
        .unwrap()["racks"][0]["plan"]
            .take();
        plan["midi"] = json!({"input":{"id":Id(22),"label":"MIDI In","channel":null},"output":null,"instrument":true,"listen":1,"send":2,"transpose":0});
        let pin = json!({"name":"Volume","audio":false,"input":true,"min":0,"max":1,"default":0.5,"integer":false,"toggle":false,"logarithmic":false});
        let plugin = json!({"name":"Synth","format":"VST3","maker":"Test","label":"test","uid":1,"sha256":"a".repeat(64),"ports":[pin],
            "lv2":{"pins":[{"key":"param-7","kind":"control"}],"editor":true,"midi":true,"stateful":true,"factory":{}}});
        serde_json::from_value(json!({"plan":plan,"network":{"id":plan["id"],"inputs":[],"outputs":[],"nodes":[],"cables":[]},
            "processors":[{"id":id,"plugin":plugin,"controls":{"param-7":0.5},"inputs":[],"outputs":[]}],
            "generation":1,"rate":RATE,"paths":["/test"]})).unwrap()
    }
    fn frame(program: u64, edit: u64) -> Value {
        json!({"identity":format!("{}:{}",Id(1),"a".repeat(64)), "program":program,"edit":edit,"busy":false})
    }
    fn capture(program: u64, x: f32) -> Value {
        let mut v = frame(program, 0);
        v["snapshot"] = json!({"controls":{"param-7":x}});
        v
    }
    #[test]
    fn graph_waits_for_latest_verified_bank_and_refuses_supersession() {
        let j = job();
        let mut p = Patch::default();
        p.observe(&j, capture(1, 0.75), Value::Null).unwrap();
        assert!(p.verified_for_graph(1).unwrap().is_none());
        p.saved = true;
        p.awaiting = Some(2);
        assert!(p.verified_for_graph(1).unwrap().is_none());
        let mut edit = frame(1, 1);
        edit["port"] = json!(0);
        edit["value"] = json!(0.25);
        p.observe(&j, edit, Value::Null).unwrap();
        assert!(p.verified_for_graph(1).unwrap().is_none());
        p.saved = true;
        assert_eq!(
            p.verified_for_graph(1).unwrap().unwrap().controls["param-7"],
            0.25
        );
        p.observe(&j, capture(2, 0.25), Value::Null).unwrap();
        assert!(p.verified_for_graph(1).is_err());
        p.failure = Some("Restore failed".into());
        assert!(p.verified_for_graph(2).is_err());
        assert!(p.active());
    }
    #[test]
    fn only_matching_worker_release_adopts_bank_without_replay() {
        let mut link = Link::setup(&mut std::process::Command::new("unused")).unwrap();
        let j = job();
        link.patch
            .observe(&j, capture(1, 0.75), Value::Null)
            .unwrap();
        link.plan = Some(j);
        link.patch.saved = true;
        for n in [2, 3] {
            link.patch.serial = n;
            link.patch.releasing = Some((n, link.patch.snapshot.clone().unwrap()));
            link.patch.awaiting = Some(n);
            assert!(!link.read_patch(&mut json!({"answer":[n-1,true]})));
            assert!(link.patch.active());
            assert_eq!(
                link.plan.as_ref().unwrap().processors[0].controls["param-7"],
                0.5
            );
            link.read_patch(&mut json!({"answer":[n,n==3]}));
        }
        assert!(!link.patch.active());
        assert_eq!(link.patch.released, Some(3));
        assert_eq!(
            link.plan.as_ref().unwrap().processors[0].controls["param-7"],
            0.75
        );
    }

    #[test]
    fn verification_is_bound_to_the_exact_program_and_acknowledged_edits() {
        let j = job();
        let mut p = Patch::default();
        p.observe(&j, capture(1, 0.5), Value::Null).unwrap();
        let rev = p.rev;
        let original = p.snapshot.clone().unwrap();
        assert!(p.matches(rev, &original));
        p.awaiting = Some(1);
        assert!(!p.matches(rev, &original));
        let mut ack = frame(1, 1);
        ack["port"] = json!(0);
        ack["value"] = json!(0.25);
        p.observe(&j, ack, Value::Null).unwrap();
        assert!(p.ready() && !p.matches(rev, &original));
        assert_eq!(original.controls["param-7"], 0.5);
        assert_eq!(p.snapshot.as_ref().unwrap().controls["param-7"], 0.25);
        for n in 2..=80 {
            p.observe(&j, capture(n, 0.5), Value::Null).unwrap();
            assert!(!p.matches(rev, &original));
            assert!(!p.saved && p.failure.is_none() && p.eligible.is_some());
        }
        let mut replacement = Patch::default();
        replacement
            .observe(&j, capture(1, 0.5), Value::Null)
            .unwrap();
        assert!(!replacement.matches(rev, &original));
    }
    #[test]
    fn invalid_bank_is_fenced_and_only_a_fresh_capture_can_recover() {
        let j = job();
        let mut p = Patch::default();
        p.observe(&j, capture(1, 0.5), Value::Null).unwrap();
        let err = p.observe(&j, capture(2, 1.2), Value::Null).unwrap_err();
        assert!(err.contains("param-7"));
        p.invalidate(err);
        assert!(!p.ready() && p.eligible.is_none());
        assert!(!p.observe(&j, capture(2, 0.5), Value::Null).unwrap());
        assert!(p.observe(&j, capture(3, 0.5), Value::Null).unwrap());
        let mut wrong = frame(3, 0);
        wrong["identity"] = json!("wrong");
        assert!(p.observe(&j, wrong, Value::Null).is_err());
        assert!(p.observe(&j, frame(3, 3), Value::Null).is_err());
        p.serial = 5;
        p.observe(&j, frame(3, 0), json!([4, true])).unwrap();
        assert!(p.checked.is_none());
        p.observe(&j, frame(3, 0), json!([5, true])).unwrap();
        assert_eq!(p.checked, Some(5));
        p.observe(&j, capture(4, 0.5), Value::Null).unwrap();
        assert!(p.checked.is_none());
    }
}
