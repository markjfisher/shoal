//! One outstanding operation, with serial leg dispatch and verified compensation.
use super::*;
use crate::feed::{Phase, View};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Status {
    pub owned: HashSet<Token>,
    pub id: u64,
    pub pending: bool,
    pub unknown: bool,
    pub failed: bool,
    pub stale_before_dispatch: bool,
    // Observed at the failed proxy, never inferred from a later snapshot.
    pub retired_node: Option<Token>,
    pub lines: Vec<String>,
}
type Check = Box<dyn Fn(&Graph) -> Result<(), String> + Send>;
struct Submission {
    external: Option<External>,
    request: Request,
    check: Check,
}
pub struct Client {
    #[cfg(feature = "service")]
    pub volume: volume::Shared,
    pub destinations: mpsc::SyncSender<destination::Write>,
    send: mpsc::SyncSender<Submission>,
    status: Arc<Mutex<Status>>,
}
pub struct Server {
    #[cfg(feature = "service")]
    pub volume: volume::Shared,
    pub destinations: mpsc::Receiver<destination::Write>,
    recv: mpsc::Receiver<Submission>,
    status: Arc<Mutex<Status>>,
    wake: mpsc::SyncSender<()>,
}
pub fn channel(wake: mpsc::SyncSender<()>) -> (Client, Server) {
    let (tx, rx) = mpsc::sync_channel(1);
    let (send, recv) = mpsc::sync_channel(1);
    #[cfg(feature = "service")]
    let volume = volume::Shared::default();
    let status = Arc::default();
    (
        Client {
            #[cfg(feature = "service")]
            volume: volume.clone(),
            destinations: tx,
            send,
            status: Arc::clone(&status),
        },
        Server {
            #[cfg(feature = "service")]
            volume,
            destinations: rx,
            recv,
            status,
            wake,
        },
    )
}
impl Server {
    pub fn disconnected(&self) {
        let mut s = self.status.lock().unwrap();
        s.owned.clear();
        if s.pending {
            s.pending = false;
            s.unknown = true;
            for line in &mut s.lines {
                *line = format!("Outcome unknown · last report: {line}");
            }
        }
    }
}
impl Client {
    pub fn submit(&self, request: Request) -> Result<(), String> {
        self.submit_checked(request, Box::new(|_| Ok(())))
    }
    pub fn submit_checked(&self, request: Request, check: Check) -> Result<(), String> {
        self.enqueue(request, check, None)
    }
    #[cfg(feature = "service")]
    pub(crate) fn submit_external(&self, request: Request, review: External) -> Result<(), String> {
        self.enqueue(request, Box::new(|_| Ok(())), Some(review))
    }
    fn enqueue(
        &self,
        request: Request,
        check: Check,
        external: Option<External>,
    ) -> Result<(), String> {
        let mut s = self.status.lock().unwrap();
        if s.id != 0 {
            return Err("Busy. Acknowledge the previous operation first".into());
        }
        let id = request.id;
        let lines = request
            .plan
            .legs
            .iter()
            .map(|l| format!("Pending validation · {}", l.label))
            .collect();
        self.send
            .try_send(Submission {
                request,
                check,
                external,
            })
            .map_err(|_| "Patch worker unavailable")?;
        s.failed = false;
        s.stale_before_dispatch = false;
        s.retired_node = None;
        s.pending = true;
        s.id = id;
        s.lines = lines;
        Ok(())
    }
    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }
    pub fn acknowledge(&self, lost: bool) {
        let mut s = self.status.lock().unwrap();
        if !s.pending || lost {
            s.pending = false;
            s.unknown = false;
            s.id = 0;
            s.lines.clear()
        }
    }
}

pub trait Creation {
    fn removed_cleanly(&self) -> bool {
        false
    }
    fn global(&self) -> Result<Option<u32>, String>;
}
enum Step<H> {
    Dispatch,
    Creating(H),
    Removing,
    Rollback(Vec<Token>),
}
struct Job<H> {
    check: Check,
    request: Request,
    index: usize,
    step: Step<H>,
    lines: Vec<String>,
    created: Vec<Token>,
    started: Instant,
    late: bool,
    invalidated: bool,
    failure: Option<String>,
    failed: bool,
}
pub struct Worker<H = native::Handle> {
    owned: HashMap<Token, (Pair, H)>,
    job: Option<Job<H>>,
}
impl<H> Default for Worker<H> {
    fn default() -> Self {
        Self {
            owned: HashMap::new(),
            job: None,
        }
    }
}
impl<H: Creation> Worker<H> {
    pub fn removing(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|j| matches!(j.step, Step::Removing))
    }
    pub fn reject_removal(&mut self, reason: String) {
        if let Some(job) = &mut self.job
            && matches!(job.step, Step::Removing)
        {
            job.failed = true;
            job.lines[job.index] = reason;
            job.index = job.lines.len();
        }
    }
    #[cfg(test)]
    pub fn tick(
        &mut self,
        view: &View,
        server: &Server,
        create: impl FnMut(Pair, usize) -> Result<H, String>,
    ) -> bool {
        self.tick_registry(view, server, create, |_| Err("No registry".into()))
    }
    pub fn tick_registry(
        &mut self,
        view: &View,
        server: &Server,
        mut create: impl FnMut(Pair, usize) -> Result<H, String>,
        mut destroy: impl FnMut(u32) -> Result<(), String>,
    ) -> bool {
        let mut refresh = false;
        let live = matches!(view.phase, Phase::Live);
        let Some(g) = view.graph.as_deref() else {
            return false;
        };
        if live {
            self.owned.retain(|key, (p, h)| {
                h.global() == Ok(Some(key.id))
                    && g.wires.iter().any(|w| w.link.key == *key && p.matches(w))
            });
        }
        if self.job.is_none()
            && let Ok(Submission {
                request,
                check,
                external,
            }) = server.recv.try_recv()
        {
            let lines = request
                .plan
                .legs
                .iter()
                .map(|l| format!("Pending · {}", l.label))
                .collect();
            let mut job = Job {
                check,
                request,
                index: 0,
                step: Step::Dispatch,
                lines,
                created: vec![],
                started: Instant::now(),
                late: false,
                invalidated: false,
                failure: None,
                failed: false,
            };
            let r = &job.request;
            let valid = if !live || r.generation != view.generation || r.revision != view.revision {
                server.status.lock().unwrap().stale_before_dispatch =
                    live && r.generation == view.generation;
                Err("Stale preview. Review the latest live graph".into())
            } else if let Some(review) = external {
                let owned = self.owned.keys().copied().collect();
                External::review(g, review.token, &owned).and_then(|now| {
                    if now != review || review.plan() != r.plan {
                        return Err("External link changed".into());
                    }
                    destroy(review.token.id)?;
                    job.step = Step::Removing;
                    Ok(())
                })
            } else {
                r.plan.validate(g, &self.owned.keys().copied().collect())
            };
            if let Err(msg) = valid {
                job.failed = true;
                for line in &mut job.lines {
                    *line = format!("Refused · {msg} · {line}")
                }
                job.index = job.lines.len();
            }
            self.job = Some(job)
        }
        let mut done = false;
        if let Some(job) = &mut self.job {
            // Own link announcements also pass through incomplete until bind info arrives.
            job.invalidated |= !live && matches!(job.step, Step::Dispatch);
            if !job.late && job.started.elapsed() >= Duration::from_secs(5) {
                refresh = true;
                job.late = true
            }
            // Fixture-only delay of the proxy acknowledgement. Keep registry
            // publication and the real five-second watchdog running.
            #[cfg(feature = "service-qa")]
            let live = live
                && !(matches!(job.step, Step::Creating(_))
                    && job.started.elapsed() < Duration::from_secs(6)
                    && std::env::var_os("SHOAL_TEST_LATE_CONFIRM").is_some());
            // Private fixture barrier after a real factory dispatch.
            #[cfg(feature = "service-qa")]
            let live = live
                && !(matches!(job.step, Step::Creating(_))
                    && std::env::var_os("SHOAL_CONFIRM_BARRIER")
                        .is_some_and(|p| std::path::Path::new(&p).exists()));
            if live && job.index < job.lines.len() {
                if let Step::Creating(h) = &job.step
                    && h.removed_cleanly()
                    && !job.late
                    && !job.invalidated
                    && job.request.generation == view.generation
                    && let [leg] = job.request.plan.legs.as_slice()
                    && leg.existing.is_none()
                    && !job.request.plan.remove
                    && !g.wires.iter().any(|w| leg.pair.matches(w))
                {
                    let Pair(a, b) = leg.pair;
                    let absent = |id| !g.cards.iter().any(|c| c.node.key == id);
                    server.status.lock().unwrap().retired_node = match (absent(a.0), absent(b.0)) {
                        (true, false) if super::endpoint(g, b, false).is_ok() => Some(a.0),
                        (false, true) if super::endpoint(g, a, true).is_ok() => Some(b.0),
                        _ => None,
                    };
                }
                job.advance(g, &mut self.owned, &mut create);
            }
            done = job.index == job.lines.len();
        }
        let mut s = server.status.lock().unwrap();
        let old = s.clone();
        s.owned = self.owned.keys().copied().collect();
        if let Some(job) = &self.job {
            s.failed = job.failed;
            s.pending = !done;
            s.unknown = job.late && !done;
            s.lines = job.lines.clone();
            if job.late && !done && job.request.plan.remove {
                for (i, line) in s.lines.iter_mut().enumerate().skip(job.index) {
                    let leg = &job.request.plan.legs[i];
                    let state = if i == job.index && matches!(job.step, Step::Removing) {
                        "Unknown"
                    } else {
                        "Unattempted"
                    };
                    *line = format!("{state} · #{} · {}", leg.existing.unwrap().id, leg.label);
                }
            }
            if let Some(reason) = &job.failure {
                s.lines.push(reason.clone());
            }
            if job.late {
                s.lines.push(
                    if done {
                        "Late observation · inspect current links"
                    } else {
                        "Outcome unknown after 5 s · retries blocked until resolved"
                    }
                    .into(),
                );
            }
        }
        if done {
            self.job = None
        }
        if old != *s {
            let _ = server.wake.try_send(());
        }
        refresh
    }
}
fn observed(w: &Wire) -> Result<String, String> {
    let Facts::Link { state, error, .. } = &w.link.record.facts else {
        unreachable!()
    };
    match state.as_deref() {
        Some("error" | "unlinked") => Err(error.clone().unwrap_or("Server rejected link".into())),
        Some(s) => Ok(format!("#{} · {s}", w.link.key.id)),
        None => Err("Unknown link state".into()),
    }
}
impl<H: Creation> Job<H> {
    fn advance(
        &mut self,
        g: &Graph,
        owned: &mut HashMap<Token, (Pair, H)>,
        create: &mut impl FnMut(Pair, usize) -> Result<H, String>,
    ) {
        let i = self.index;
        let plan = &self.request.plan;
        let leg = &plan.legs[i];
        let p = leg.pair;
        let wire = |key: Token| g.wires.iter().find(|w| w.link.key == key);
        let step = std::mem::replace(&mut self.step, Step::Dispatch);
        if let Step::Rollback(keys) = step {
            let remaining: Vec<_> = keys.into_iter().filter(|k| wire(*k).is_some()).collect();
            for (j, key) in self.created.iter().enumerate() {
                let idx = plan
                    .legs
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| l.existing.is_none())
                    .nth(j)
                    .unwrap()
                    .0;
                self.lines[idx] = if remaining.contains(key) {
                    format!("Cleanup pending · #{} still present", key.id)
                } else {
                    format!("Rolled back #{} · absent", key.id)
                };
            }
            if remaining.is_empty() {
                self.index = self.lines.len()
            } else {
                self.step = Step::Rollback(remaining)
            }
            return;
        }
        let result = (|| -> Result<Option<String>, String> {
            match step {
                Step::Dispatch => {
                    (self.check)(g)?;
                    if self.invalidated {
                        return Err("Topology became incomplete. Review again".into());
                    }
                    if self.late {
                        return Err("Expired before dispatch".into());
                    }
                    if plan.stereo {
                        super::stereo_pair(g, plan.legs[0].pair, plan.legs[1].pair)?;
                    }
                    for (j, l) in plan.legs.iter().enumerate() {
                        if j < i && plan.remove {
                            continue;
                        }
                        let current = super::plan(
                            g,
                            l.pair,
                            false,
                            if plan.remove { l.existing } else { None },
                            &owned.keys().copied().collect(),
                        )?;
                        let now = &current.legs[0];
                        // A previous confirmed release can be a contributor to this input.
                        if plan.remove && i > 0 {
                            let mut expected = l.clone();
                            expected.contributors.retain(|k| {
                                !plan.legs[..i].iter().any(|done| done.existing == Some(*k))
                            });
                            if now != &expected {
                                return Err("Selected endpoints or contributors changed".into());
                            }
                            continue;
                        }
                        if j < i && l.existing.is_none() {
                            if now.contributors != l.contributors
                                || !now.existing.is_some_and(|k| {
                                    self.created.contains(&k) && owned.contains_key(&k)
                                })
                            {
                                return Err("First leg disappeared or changed".into());
                            }
                        } else if now != l {
                            return Err("Endpoints or contributors changed".into());
                        }
                    }
                    if plan.remove {
                        let key = leg.existing.unwrap();
                        owned.remove(&key).ok_or("Link is no longer owned")?;
                        self.step = Step::Removing;
                    } else if let Some(key) = leg.existing {
                        return Ok(Some(format!(
                            "Already present · {}",
                            observed(wire(key).ok_or("Link vanished")?)?
                        )));
                    } else {
                        self.step = Step::Creating(create(p, i)?)
                    }
                }
                Step::Creating(handle) => {
                    if let Some(id) = handle.global()?
                        && let Some(w) = g.wires.iter().find(|w| w.link.key.id == id)
                    {
                        if !p.matches(w) {
                            return Err("Bound endpoints do not match".into());
                        }
                        let key = w.link.key;
                        self.created.push(key);
                        owned.insert(key, (p, handle));
                        (self.check)(g)?;
                        if self.invalidated {
                            return Err("Topology became incomplete during creation".into());
                        }
                        if plan.stereo {
                            super::stereo_pair(g, plan.legs[0].pair, plan.legs[1].pair)?;
                        }
                        if i == 1 {
                            let left = &plan.legs[0];
                            let first = left.existing.unwrap_or(self.created[0]);
                            let prior =
                                wire(first).ok_or("First leg disappeared during creation")?;
                            if !left.pair.matches(prior)
                                || (left.existing.is_none() && !owned.contains_key(&first))
                            {
                                return Err("First leg changed".into());
                            }
                            observed(prior)?;
                        }
                        let state = observed(w)?;
                        let now = super::plan(g, p, false, None, &HashSet::new())?;
                        if now.legs[0].contributors != leg.contributors
                            || g.wires.iter().filter(|w| p.matches(w)).count() != 1
                        {
                            return Err("Concurrent input change".into());
                        }
                        if !matches!(&w.link.record.facts,Facts::Link{state:Some(s),..} if s=="paused"||s=="active")
                        {
                            self.step = Step::Creating(owned.remove(&key).unwrap().1);
                            self.created.pop();
                            self.lines[i] = format!("Pending · {state}");
                            return Ok(None);
                        }
                        return Ok(Some(format!("Temporary · {state}")));
                    }
                    self.step = Step::Creating(handle);
                }
                Step::Removing => {
                    let k = leg.existing.unwrap();
                    if wire(k).is_none() {
                        return Ok(Some(format!("Removed #{} · absent", k.id)));
                    }
                    self.lines[i] = format!("Removal pending · #{} still present", k.id);
                    self.step = Step::Removing;
                }
                Step::Rollback(_) => unreachable!(),
            }
            Ok(None)
        })();
        match result {
            Ok(None) => {}
            Ok(Some(text)) => {
                self.lines[i] = format!("{text} · {}", leg.label);
                self.index += 1
            }
            Err(reason) => {
                self.failed = true;
                for (j, l) in plan.legs.iter().enumerate().skip(i) {
                    let residual = l
                        .existing
                        .map(|k| {
                            format!(
                                " · #{} {}",
                                k.id,
                                if wire(k).is_some() {
                                    "present"
                                } else {
                                    "absent"
                                }
                            )
                        })
                        .unwrap_or_default();
                    self.lines[j] = format!(
                        "{} · {reason}{residual}",
                        if j == i { "Failed" } else { "Skipped" }
                    );
                }
                if self.created.is_empty() {
                    self.index = self.lines.len()
                } else {
                    if self.created.len()
                        > plan.legs[..i]
                            .iter()
                            .filter(|l| l.existing.is_none())
                            .count()
                    {
                        self.failure = Some(format!("Failed · {reason}"));
                    }
                    #[cfg(feature = "service-qa")]
                    if std::env::var("SHOAL_INTERRUPT").as_deref() == Ok("compensation") {
                        std::process::exit(72);
                    }
                    for k in &self.created {
                        // QA keeps the real proxy until an observer removes
                        // the residual, exercising unknown cleanup over IPC.
                        #[cfg(feature = "service-qa")]
                        if std::env::var_os("SHOAL_TEST_HOLD_ROLLBACK").is_some() {
                            continue;
                        }
                        owned.remove(k);
                    }
                    self.step = Step::Rollback(self.created.clone());
                    for line in &mut self.lines {
                        if line.starts_with("Temporary") {
                            *line = format!("Cleanup pending · {line}")
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
