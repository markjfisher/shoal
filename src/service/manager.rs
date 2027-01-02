#[cfg(feature = "production")]
mod devices;
#[cfg(feature = "production")]
mod library;
use super::*;
mod destination;
#[cfg(feature = "service-qa")]
mod lab;
mod model;
mod muted;
mod parameters;
#[cfg(feature = "studio")]
mod studio;
use ipc::{Listener, Message, Reply};
use plan::{Bound, Row};

const REVIEW: &str = "Interrupted operation · review before resume";
const HISTORY: usize = 128;

#[derive(serde::Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Outcome {
    Pending,
    Unknown,
    Failed,
    Complete,
}

struct Batch {
    destination: Option<Plan>,
    interrupted: bool,
    remaining: VecDeque<patch::Removal>,
    lines: Vec<String>,
    removed: HashSet<Token>,
}
struct Job {
    plan: Plan,
    replanned: bool,
    observation: u64,
    keys: Vec<String>,
    remove: bool,
    ticket: String,
}
struct Manager {
    #[cfg(feature = "studio")]
    canvas_view: std::cell::RefCell<Option<(u64, Value)>>,
    #[cfg(feature = "production")]
    checkpoint_changed: bool,
    #[cfg(feature = "production")]
    switching: Option<library::Transition>,
    #[cfg(feature = "production")]
    retiring: HashSet<u64>,
    #[cfg(feature = "production")]
    devices: devices::Devices,
    #[cfg(feature = "studio")]
    studio: Option<studio::Studio>,
    #[cfg(feature = "service-qa")]
    lab: Option<lab::Lab>,
    muted: Option<muted::Supervisor>,
    model: Option<model::Model>,
    remote: PathBuf,
    name: String,
    instance: String,
    sequence: u64,
    active: bool,
    fault: Option<String>,
    stopping: bool,
    editor: Editor,
    feed: Feed,
    view: View,
    peer: Arc<AtomicI32>,
    verified: i32,
    connected: u64,
    reconnect: Instant,
    pending: Option<Job>,
    moving: Option<destination::Handoff>,
    replaced: HashSet<Token>,
    owned: HashSet<Token>,
    bindings: HashMap<String, Vec<Bound>>,
    last: HashMap<String, String>,
    results: VecDeque<(String, String, Outcome)>,
    rows: Vec<Row>,
    dirty: bool,
    history_gap: bool,
    writes: u64,
    watchers: Vec<Reply>,
    batch: Option<Batch>,
    peak: usize,
    queue_peak: usize,
    dropped: usize,
}

fn connect(remote: &Path, generation: u64) -> (Feed, View, Arc<AtomicI32>) {
    let pid = Arc::new(AtomicI32::new(0));
    let view = View::initial(generation);
    let feed = Feed::subscribe(remote.into(), view.clone(), || {}, Some(pid.clone()));
    (feed, view, pid)
}

fn prepare(
    remote: PathBuf,
    name: &str,
    model: Option<bool>,
    fixture: Option<(i32, bool)>,
    studio: bool,
    live_hash: Option<&str>,
    generation: u64,
) -> Result<Manager> {
    let mut muted = fixture
        .map(|(pid, routing)| muted::Supervisor::new(&remote, pid, routing, live_hash.is_some()))
        .transpose()?;
    #[cfg(feature = "private-d5")]
    if let Some(s) = &mut muted {
        #[cfg(feature = "production")]
        if live_hash.is_some() {
            s.live_authorize(&remote)?;
        } else {
            s.authorize(&remote, studio)?;
        }
        #[cfg(not(feature = "production"))]
        s.authorize(&remote, studio)?;
    }

    let path = store::session_path(name)?;
    let mut editor = Editor::open(path.clone(), store::load(&path)?)?;
    #[cfg(feature = "production")]
    if let Some(hash) = live_hash {
        if editor.interrupted()? && !editor.recovery_armed() {
            return Err("Recovery marker mismatch · check session and backup".into());
        }
        muted
            .as_mut()
            .unwrap()
            .pin(&remote, &path, hash, &editor.base)?;
    }
    if editor.base.schema >= 4 && !cfg!(feature = "lv2") {
        return Err("Schema 4+ requires --features lv2".into());
    }
    if studio && !muted.as_ref().is_some_and(|s| s.routing) || (editor.base.schema >= 3) != studio {
        return Err("Schema 3–5 requires serve-studio PID --edit and vice versa".into());
    }
    if (model.is_some() || muted.is_some())
        && (!studio && editor.base.schema != 2
            || (!muted.as_ref().is_some_and(|s| s.routing) && editor.interrupted()?))
    {
        return Err(
            "Fixture or model requires a clean schema 2 session · review recovery first".into(),
        );
    }
    if model.is_none() && muted.is_none() && editor.base.has_racks() {
        return Err("Rack activation unavailable · use offline preview".into());
    }
    // Live startup has a verified document and a fresh observer. Reuse a
    // matching marker under the writer lock. Keep fixture recovery separate.
    let unclean = editor.interrupted()? && !muted.as_ref().is_some_and(|s| s.production());
    if let Some(s) = &mut muted {
        s.recover(&editor, unclean)?;
    }
    if unclean {
        let mut routes = editor.base.routes.clone();
        for r in &mut routes {
            r.paused
                .get_or_insert_with(|| "Unclean service exit · review before resume".into());
        }
        editor.routing(routes)?;
        editor.running(false)?;
    }
    let (feed, view, peer) = connect(&remote, generation);
    Ok(Manager {
        #[cfg(feature = "studio")]
        canvas_view: Default::default(),
        #[cfg(feature = "production")]
        checkpoint_changed: false,
        #[cfg(feature = "production")]
        switching: None,
        #[cfg(feature = "production")]
        retiring: HashSet::new(),
        #[cfg(feature = "production")]
        devices: devices::Devices::default(),
        #[cfg(feature = "studio")]
        studio: studio
            .then(|| studio::Studio::new(&path, &editor.base))
            .transpose()?,
        #[cfg(feature = "service-qa")]
        lab: lab::Lab::start(!studio && muted.as_ref().is_some_and(|s| s.routing))?,
        muted,
        model: model.map(model::Model::new),
        remote,
        name: name.into(),
        instance: session::uuid()?,
        sequence: 0,
        active: false,
        fault: None,
        stopping: false,
        editor,
        feed,
        view,
        peer,
        verified: 0,
        connected: 0,
        reconnect: Instant::now(),
        pending: None,
        moving: None,
        replaced: HashSet::new(),
        owned: HashSet::new(),
        bindings: HashMap::new(),
        last: HashMap::new(),
        results: VecDeque::new(),
        rows: vec![],
        dirty: true,
        history_gap: false,
        writes: 0,
        watchers: vec![],
        batch: None,
        peak: 0,
        queue_peak: 0,
        dropped: 0,
    })
}

pub fn run(
    remote: PathBuf,
    name: &str,
    model: Option<bool>,
    fixture: Option<(i32, bool)>,
    studio: bool,
    live_hash: Option<&str>,
) -> Result<()> {
    let mut listener = Listener::bind(&remote)?;
    let mut m = prepare(remote, name, model, fixture, studio, live_hash, 1)?;
    let mut sent = 0;
    loop {
        listener.accept();
        m.peak = listener.peak;
        #[cfg(feature = "studio")]
        let before = m.sequence;
        #[cfg(feature = "service-qa")]
        if std::env::var_os("SHOAL_TRACE_FEED").is_some()
            && m.fixture_routing()
            && !studio
            && m.muted.as_ref().is_some_and(|s| !s.has_workers())
            && m.remote.with_extension("hold").exists()
        {
            // QA barrier for the coordinator alone. The observer continues.
            use std::io::Read;
            println!("coordinator held");
            std::io::stdin()
                .read_exact(&mut [0u8])
                .map_err(|e| e.to_string())?;
        }
        m.poll();

        #[cfg(feature = "production")]
        m.bind_new();
        #[cfg(feature = "studio")]
        {
            m.studio_poll(before);
            m.finish_capture(sent);
            #[cfg(feature = "production")]
            m.poll_live_patch();
            #[cfg(feature = "production")]
            m.poll_handoff();
            #[cfg(feature = "production")]
            m.advance_switch(sent);
        }
        #[cfg(feature = "service-qa")]
        m.lab_poll();
        if m.muted.is_some()
            && !m.fixture_routing()
            && matches!(m.view.phase, Phase::Disconnected(_))
        {
            return Err("Fixture lost · children retired · restart with a verified server".into());
        }
        #[cfg(feature = "private-d5")]
        m.dispatch_native(sent);
        m.publish(&mut sent);

        // Handle at most one edit per iteration. A linearization point for
        // status, durable edits and watch updates, independent of socket I/O.
        let next = {
            let mut stats = listener.load.lock().unwrap();
            m.queue_peak = stats.1;
            listener.requests.try_recv().inspect(|_| stats.0 -= 1)
        };
        if let Ok((msg, reply)) = next {
            #[cfg(feature = "service-qa")]
            if msg.op == "offline-watch"
                && msg.remote == m.remote
                && msg.session == m.name
                && let Some(lab) = &mut m.lab
            {
                lab.subscribe(reply);
                continue;
            }
            #[cfg(feature = "studio")]
            if msg.op == "studio-watch"
                && msg.remote == m.remote
                && msg.session == m.name
                && let Some(studio) = &mut m.studio
            {
                studio.subscribe(reply);
                continue;
            }
            let watch = matches!(msg.op.as_str(), "watch" | "canvas");
            let response = m.command(msg, &reply);
            if response.is_null() {
                m.publish(&mut sent);
                continue;
            }
            let valid = response["code"].as_u64().is_some_and(|c| c <= 1)
                || (reply.canvas && ipc::incomplete_rack_view(&response).is_some());
            m.watchers.retain(|w| w.client.strong_count() != 0);
            if watch && valid && m.watchers.len() >= ipc::CLIENTS / 2 {
                let _ = reply.queue.try_send(ipc::frame(&error(4, "Watch limit")));
            } else {
                let _ = reply.queue.try_send(ipc::frame(&response));
                if watch && valid {
                    m.watchers.push(reply);
                }
            }
        }
        #[cfg(feature = "private-d5")]
        m.dispatch_native(sent);
        m.publish(&mut sent);
        if m.stopping {
            std::thread::sleep(Duration::from_millis(40));
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(4));
    }
}

impl Manager {
    fn publish(&mut self, sent: &mut u64) {
        if let Some(s) = &mut self.muted
            && let Err(e) = s.flush_faults(&self.editor, &self.remote)
        {
            self.active = false;
            self.fault = Some(format!("Cannot persist rack recovery · {e}"));
            self.dirty = true;
        }
        let levels_changed = std::mem::take(&mut self.feed.1.volume.lock().unwrap().changed);
        // Checkpoint progress updates the inspector without invalidating
        // an edit ticket for the same live program and verified session.
        #[cfg(feature = "production")]
        let levels_changed = std::mem::take(&mut self.checkpoint_changed) || levels_changed;
        if (self.sequence != *sent || levels_changed) && !self.watchers.is_empty() {
            let status = self.snapshot(None);
            let bytes = ipc::frame(&status);
            let canvas = self
                .watchers
                .iter()
                .any(|w| w.canvas)
                .then(|| ipc::frame(&self.canvas(status, &self.editor.base)));
            self.watchers.retain(|w| {
                if !w.canvas && self.sequence == *sent {
                    return true;
                }
                if w.queue
                    .try_send(if w.canvas {
                        canvas.clone().unwrap()
                    } else {
                        bytes.clone()
                    })
                    .is_err()
                {
                    self.dropped += 1;
                    false
                } else {
                    true
                }
            });
        }
        *sent = self.sequence;
    }
    fn expect(&self) -> String {
        format!(
            "{}.{}.{}.{}.{}",
            self.instance,
            self.view.generation,
            self.view.revision,
            self.editor.base.revision,
            self.sequence
        )
    }
    fn remember(&mut self, ticket: String, outcome: String, kind: Outcome) {
        self.results.retain(|(id, _, _)| id != &ticket);
        if self.results.len() == HISTORY {
            self.results.pop_front();
        }
        self.results.push_back((ticket, outcome, kind));
    }
    fn save(&mut self, routes: Vec<Route>) -> Result<()> {
        if let Some(e) = &self.fault {
            return Err(e.clone());
        }
        let mut draft = self.editor.base.clone();
        draft.routes = routes.clone();
        if let Err(e) = self
            .preflight(&draft)
            .and_then(|()| self.editor.routing(routes))
        {
            self.fault = Some(e.clone());
            self.active = false;
            return Err(e);
        }
        self.dirty = true;
        Ok(())
    }
    fn refresh(&mut self) {
        self.rows = if let Some(g) = &self.view.graph {
            self.planned(&self.editor.base, g)
        } else {
            vec![]
        };
    }
    // Witnesses can rule out a hidden link-only loss. Never apply edits
    // against these snapshots, and never bridge an unknown publication.
    fn witnessed(&self, latest: &View, skipped: &[View]) -> bool {
        if latest.phase != Phase::Live
            || latest.revision - self.view.revision != skipped.len() as u64 + 1
        {
            return false;
        }
        skipped.iter().enumerate().all(|(i, v)| {
            if v.phase != Phase::Live
                || v.generation != latest.generation
                || v.revision != self.view.revision + 1 + i as u64
            {
                return false;
            }
            let Some(g) = v.graph.as_deref() else {
                return false;
            };
            let doc = &self.editor.base;
            let rows = self.planned(doc, g);
            doc.routes.iter().zip(rows).all(|(r, row)| {
                self.bindings.get(&r.key).into_iter().flatten().all(|old| {
                    let present = patch::endpoint(g, old.pair.0, true).is_ok()
                        && patch::endpoint(g, old.pair.1, false).is_ok();
                    let safe = if present {
                        row.attached()
                            .any(|b| b.link == old.link && b.pair == old.pair)
                    } else {
                        (plan::application_selector(doc, r).is_some()
                            || (matches!(row.state, "waiting" | "ready") && row.links.is_empty()))
                            && !g.wires.iter().any(|w| w.link.key == old.link)
                    };
                    #[cfg(feature = "service-qa")]
                    if std::env::var_os("SHOAL_TRACE_FEED").is_some() {
                        eprintln!(
                            "witness {}.{} {} old_endpoints={} state={} safe={}",
                            v.generation, v.revision, r.key, present, row.state, safe
                        );
                    }
                    safe
                })
            })
        })
    }
    fn receive(&mut self) {
        // Once retired, no further observation from this feed is authoritative.
        if matches!(self.view.phase, Phase::Disconnected(_)) {
            return;
        }
        if let Some((view, skipped)) = self.feed.observations() {
            self.history_gap |= self.fixture_routing()
                && self.live()
                && view.generation == self.view.generation
                && view.revision > self.view.revision + 1
                && !self.witnessed(&view, &skipped);
            #[cfg(feature = "service-qa")]
            if std::env::var_os("SHOAL_TRACE_FEED").is_some() {
                eprintln!(
                    "take {}.{} {:?} gap={}",
                    view.generation, view.revision, view.phase, self.history_gap
                );
            }
            self.view = view;
            self.dirty = true;
            if matches!(self.view.phase, Phase::Disconnected(_)) {
                self.reconnect = Instant::now() + Duration::from_millis(200);
                self.owned.clear();
                if let Some(j) = self.pending.take() {
                    // Non-lingering automatic links expire with this connection.
                    // Replan saved intent, retaining review for uncertain edits.
                    let automatic = j.ticket.starts_with("auto-") || j.ticket.starts_with("scope-");
                    if !automatic || !self.muted.as_ref().is_some_and(|s| s.production()) {
                        self.hold_unconfirmed(&j.keys);
                    }
                    for key in j.keys {
                        self.last.insert(key, "Unknown · server lost".into());
                    }
                    self.finish_batch(j.ticket, "Unknown · server lost".into(), Outcome::Unknown);
                }
                if let Some(s) = self.muted.as_mut().filter(|s| s.production()) {
                    s.retire_server();
                    // Finish pending level changes as unconfirmed, never replay them.
                    self.feed.1.volume.lock().unwrap().levels.clear();
                    self.bindings.clear();
                    self.replaced.clear();
                    self.history_gap = false;
                    self.verified = 0;
                    self.view.graph = None;
                    if let Phase::Disconnected(reason) = &mut self.view.phase {
                        eprintln!("PipeWire disconnected · {reason}");
                        *reason =
                            format!("Waiting for PipeWire · retrying automatically · {reason}");
                    }
                }
            }
        }
    }
    fn poll(&mut self) {
        if let Some(model) = &mut self.model
            && model.expire()
        {
            self.dirty = true;
        }
        self.receive();
        self.poll_destination();
        let level = self.feed.1.volume.lock().unwrap().finish();
        if let Some((ticket, status)) = level {
            use patch::volume::Confirmation;
            let (text, outcome) = match status {
                Confirmation::Applied => ("Level confirmed", Outcome::Complete),
                Confirmation::Rejected => (
                    "Level rejected or stale · check current values",
                    Outcome::Failed,
                ),
                Confirmation::Unconfirmed => {
                    ("Level unconfirmed · check current values", Outcome::Unknown)
                }
            };
            self.remember(ticket, text.into(), outcome);
            self.sequence += 1;
        }
        if (self.muted.is_none() || self.fixture_routing())
            && matches!(self.view.phase, Phase::Disconnected(_))
            && Instant::now() >= self.reconnect
        {
            if let Some(s) = &mut self.muted {
                match s.replacement(&self.remote) {
                    Ok(true) => (),
                    Ok(false) => return,
                    Err(e) => {
                        self.reconnect = Instant::now() + Duration::from_millis(500);
                        if s.production() {
                            let phase = Phase::Disconnected(format!(
                                "Waiting for PipeWire · {e} · check pipewire.service · retrying automatically"
                            ));
                            if self.view.phase != phase {
                                self.view.phase = phase;
                                self.dirty = true;
                            }
                        }
                        return;
                    }
                }
            }
            (self.feed, self.view, self.peer) = connect(&self.remote, self.view.generation + 1);
            self.dirty = true;
        }
        if self.live() {
            let pid = self.peer.load(Ordering::Acquire);
            if self.connected != self.view.generation
                && self
                    .muted
                    .as_ref()
                    .is_some_and(|s| s.production() && !s.verify_connection(&self.remote, pid))
            {
                // The server changed again between discovery and registry sync.
                self.view.phase = Phase::Disconnected(
                    "PipeWire identity changed during connection · retrying automatically".into(),
                );
                self.view.graph = None;
                self.reconnect = Instant::now() + Duration::from_millis(500);
                self.dirty = true;
                return;
            } else if self.muted.as_ref().is_some_and(|s| s.pid != pid) {
                self.active = false;
                self.fault = Some("Fixture peer mismatch".into());
            }
            if pid != self.verified || self.view.generation != self.connected {
                self.on_connection(pid);
            }
            #[cfg(feature = "production")]
            self.poll_devices();
            let status = self.feed.1.status();
            if self.owned != status.owned {
                self.owned = status.owned.clone();
                self.dirty = true;
            }
            if self.pending.is_some() && status.id != 0 && !status.pending {
                // Take a confirmation snapshot published before the worker
                // result even if it arrived between polls.
                self.receive();
                if self.live() {
                    self.finish(status);
                }
            } else if status.unknown
                && let Some(job) = &self.pending
            {
                let id = job.ticket.clone();
                if self
                    .results
                    .back()
                    .is_none_or(|(_, _, kind)| *kind != Outcome::Unknown)
                {
                    if let Some(b) = &mut self.batch {
                        b.interrupted = true;
                    }
                    self.remember(
                        id,
                        "Unknown · awaiting worker confirmation".into(),
                        Outcome::Unknown,
                    );
                    self.dirty = true;
                }
            }
        }
        if let Some(s) = &mut self.muted
            && s.poll(&self.view, self.verified, &self.editor.base)
        {
            self.dirty = true;
        }
        if self.dirty {
            self.refresh();
            if self.active && self.live() && self.fault.is_none() {
                if self.moving.is_none() {
                    self.reconcile();
                    self.history_gap = false;
                }
                self.refresh();
            }
            // One published revision per main loop. Commands can also
            // invalidate a ticket between two observation publications.
            self.sequence += 1;
            self.dirty = false;
        }
    }
    fn live(&self) -> bool {
        matches!(self.view.phase, Phase::Live)
    }
    fn on_connection(&mut self, pid: i32) {
        if self.verified != 0
            && self.active
            && (pid == self.verified
                || Path::new(&format!("/proc/{}", self.verified))
                    .try_exists()
                    .unwrap_or(true))
        {
            let mut routes = self.editor.base.routes.clone();
            for r in &mut routes {
                r.paused
                    .get_or_insert_with(|| "Server continuity uncertain · review".into());
            }
            let _ = self.save(routes);
            self.active = false;
        }
        self.history_gap = false;
        self.bindings.clear();
        self.verified = pid;
        self.connected = self.view.generation;
    }
    fn hold_unconfirmed(&mut self, keys: &[String]) {
        let mut routes = self.editor.base.routes.clone();
        for r in &mut routes {
            if keys.contains(&r.key) && r.paused.is_none() {
                r.paused = Some(REVIEW.into());
            }
        }
        if routes != self.editor.base.routes {
            let _ = self.save(routes);
        }
    }
    fn reconcile(&mut self) {
        #[cfg(feature = "production")]
        if !self.retiring.is_empty() {
            let g = self.view.graph.as_ref().unwrap();
            self.retiring.retain(|serial| {
                g.wires
                    .iter()
                    .any(|w| w.link.record.serial == Some(*serial))
            });
            if !self.retiring.is_empty() {
                return;
            }
        }
        #[cfg(feature = "production")]
        if self.devices.restoring() {
            return;
        }
        let g = self.view.graph.as_ref().unwrap().clone();
        let mut routes = self.editor.base.routes.clone();
        let mut eligible = None;
        let mut excluded = Vec::new();
        let mut withdrawing = HashSet::new();
        for (r, row) in routes.iter_mut().zip(&self.rows) {
            if r.paused.is_some()
                || self
                    .pending
                    .as_ref()
                    .is_some_and(|j| j.keys.contains(&r.key))
            {
                continue;
            }
            // Intentional detach must not trigger divergence or an immediate
            // reconnect while the sink waits for WirePlumber to suspend it.
            #[cfg(feature = "production")]
            if self.devices.retiring(&g, row) {
                self.bindings.remove(&r.key);
                continue;
            }
            if self.fixture_routing() && row.feedback {
                r.paused = Some(format!("Unsafe · {}", row.reason));
                continue;
            }
            let mut retain = vec![];
            for old in self.bindings.get(&r.key).into_iter().flatten() {
                let endpoints = patch::endpoint(&g, old.pair.0, true).is_ok()
                    && patch::endpoint(&g, old.pair.1, false).is_ok();
                // A stream may be retargeted in place, or the user may
                // narrow its scope. Release only the exact owned incarnation.
                if endpoints
                    && !self.history_gap
                    && row.member(old.pair).is_none()
                    && plan::application_selector(&self.editor.base, r).is_some()
                    && g.wires.iter().any(|w| w.link.key == old.link)
                    && let Ok((source, _)) = patch::endpoint(&g, old.pair.0, true)
                    && session::resolve::playback_target(source).is_some()
                {
                    if self.owned.contains(&old.link) {
                        if self.pending.is_some() {
                            retain.push(*old);
                            continue;
                        }
                        if !self
                            .rows
                            .iter()
                            .any(|other| other.member(old.pair).is_some())
                        {
                            excluded.push(old.link);
                            withdrawing.insert(r.key.clone());
                        }
                    }
                    continue;
                }
                // Retirement may lead the registry. An intact old wire on an
                // invalidated rack is not evidence of an external disconnect.
                let retiring = self.fixture_routing()
                    && row.state == "waiting"
                    && g.wires.iter().any(|w| w.link.key == old.link);
                #[cfg(feature = "service-qa")]
                if !endpoints && std::env::var_os("SHOAL_TRACE_FEED").is_some() {
                    eprintln!(
                        "retired {}.{} {} link={} endpoints={:?} gap={}",
                        self.view.generation,
                        self.view.revision,
                        r.key,
                        old.link.id,
                        old.pair,
                        self.history_gap
                    );
                }
                if self.history_gap && !endpoints {
                    r.paused = Some("Uncertain link loss across observation gap · review".into());
                    continue;
                }
                if endpoints
                    && !retiring
                    && !row
                        .attached()
                        .any(|b| b.pair == old.pair && b.link == old.link)
                {
                    r.paused = Some(format!(
                        "Diverged · previous link #{} changed with endpoints present · {}",
                        old.link.id,
                        if row.state == "ready" {
                            "link missing"
                        } else {
                            &row.reason
                        }
                    ));
                    break;
                }
            }
            if r.paused.is_some() {
                continue;
            }
            self.bindings
                .insert(r.key.clone(), row.attached().chain(retain).collect());
            if eligible.is_none()
                && let Some(member) = row.instances().iter().find(|m| m.state == "ready")
            {
                eligible = Some((r.key.clone(), member.pair.unwrap()));
            }
        }
        // A running session already has a durable interruption marker.
        // Pending automatic work is runtime state. Persist real pauses only.
        if routes != self.editor.base.routes && self.save(routes).is_err() {
            return;
        }
        if !excluded.is_empty() {
            let ticket = format!("scope-{}", self.expect());
            match patch::disconnect(&g, &excluded, &self.owned) {
                Ok(p) => self.dispatch(withdrawing.into_iter().collect(), p, ticket, None),
                Err(e) => {
                    self.hold_unconfirmed(&withdrawing.into_iter().collect::<Vec<_>>());
                    self.remember(ticket, e, Outcome::Failed);
                }
            }
            return;
        }
        if self.pending.is_none()
            && let Some((key, pair)) = eligible
            && let Ok(plan) = patch::plan(&g, pair, false, None, &self.owned)
        {
            self.dispatch(vec![key], plan, format!("auto-{}", self.expect()), None);
        } else if self.pending.is_none() {
            self.replace_ready(&g);
        }
    }
    fn dispatch(&mut self, keys: Vec<String>, plan: Plan, ticket: String, removed: Option<Route>) {
        if ticket.starts_with("auto-") || ticket.starts_with("scope-") {
            if !self.editor.recovery_armed() {
                self.active = false;
                self.fault = Some("Missing service recovery marker".into());
                return;
            }
            // Retain the stale-writer and preflight checks before dispatch.
            if self.save(self.editor.base.routes.clone()).is_err() {
                return;
            }
        }
        #[cfg(feature = "service-qa")]
        if std::env::var("SHOAL_INTERRUPT").as_deref()
            == Ok(if plan.remove { "deletion" } else { "creation" })
        {
            std::process::exit(72);
        }
        #[cfg(feature = "service-qa")]
        if std::env::var_os("SHOAL_DELAY_DISPATCH").is_some() {
            // A QA-only dispatch signal independent of session persistence.
            if let Some(path) = std::env::var_os("SHOAL_DISPATCH_SIGNAL") {
                let _ = std::fs::File::create_new(path);
            }
            std::thread::sleep(Duration::from_millis(350));
        }
        self.writes += 1;
        let remove = plan.remove;
        // Resolve exact semantic membership on the PipeWire worker, including
        // a stereo companion between legs. Never trust a captured numeric ID.
        let mut preview = self.editor.base.clone();
        let mut targets = Vec::new();
        // For a release, carry the reviewed selectors to the worker even
        // though the durable document no longer contains that route.
        preview.routes.extend(removed);
        {
            for r in &mut preview.routes {
                if keys.contains(&r.key) {
                    r.paused = None;
                }
            }
            let graph = self.view.graph.as_deref().unwrap();
            let rows = self.planned(&preview, graph);
            for leg in plan.legs.iter().filter(|l| remove || l.existing.is_none()) {
                if let Some(i) = rows.iter().position(|r| r.member(leg.pair).is_some()) {
                    targets.push((i, leg.pair));
                }
            }
        }
        let count = plan
            .legs
            .iter()
            .filter(|l| remove || l.existing.is_none())
            .count();
        let proofs = self.proofs();
        let fixture = self.fixture_routing();
        let withdrawal = ticket
            .starts_with("scope-")
            .then(|| plan.legs.iter().map(|l| l.pair).collect::<Vec<_>>());
        let check = move |g: &Graph| {
            let rows = plan::indexed(
                &preview,
                g,
                &HashSet::new(),
                &proofs.index(&preview, g),
                fixture,
            );
            if let Some(pairs) = &withdrawal {
                for pair in pairs {
                    let (source, _) = patch::endpoint(g, pair.0, true)?;
                    if session::resolve::playback_target(source).is_none()
                        || rows.iter().any(|row| row.member(*pair).is_some())
                    {
                        return Err("Destination changed · review scope".into());
                    }
                }
                return Ok(());
            }
            if targets.len() != count
                || targets.iter().any(|(i, p)| {
                    rows[*i]
                        .member(*p)
                        .is_none_or(|m| m.state == "blocked" && !(remove && fixture && m.feedback))
                })
            {
                return Err("Selector membership or safety changed".into());
            }
            Ok(())
        };
        let request = patch::Request {
            id: self.writes,
            generation: self.view.generation,
            revision: self.view.revision,
            plan: plan.clone(),
        };
        let outcome = match self.feed.1.submit_checked(request, Box::new(check)) {
            Ok(()) => {
                self.pending = Some(Job {
                    plan,
                    replanned: false,
                    observation: self.view.revision,
                    keys: keys.clone(),
                    remove,
                    ticket: ticket.clone(),
                });
                "Pending".to_owned()
            }
            Err(e) => {
                self.hold_unconfirmed(&keys);
                format!("Not submitted · {e}")
            }
        };
        for k in keys {
            self.last.insert(k, outcome.clone());
        }
        if self.pending.is_none() {
            self.finish_batch(ticket, outcome, Outcome::Failed)
        } else {
            self.remember(ticket, outcome, Outcome::Pending)
        }
        self.dirty = true;
    }
    fn finish(&mut self, status: patch::Status) {
        let job = self.pending.take().unwrap();
        self.feed.1.acknowledge(false);
        self.refresh();
        if self.moving.is_some() {
            self.released(status);
            return;
        }
        if job.ticket.starts_with("scope-") {
            let confirmed = !status.failed
                && !status.unknown
                && self.live()
                && self.view.graph.as_ref().is_some_and(|g| {
                    job.plan
                        .legs
                        .iter()
                        .all(|l| !g.wires.iter().any(|w| Some(w.link.key) == l.existing))
                });
            let mut routes = self.editor.base.routes.clone();
            for r in &mut routes {
                if job.keys.contains(&r.key) && r.paused.is_none() {
                    r.paused = (!confirmed)
                        .then(|| "Unconfirmed scope change · inspect before resume".into());
                }
            }
            let saved = self.save(routes);
            self.remember(
                job.ticket,
                status.lines.join(" / "),
                if confirmed && saved.is_ok() {
                    Outcome::Complete
                } else {
                    Outcome::Unknown
                },
            );
            self.dirty = true;
            return;
        }
        if job.keys.is_empty() {
            let kind = if status.unknown {
                Outcome::Unknown
            } else if status.failed {
                Outcome::Failed
            } else {
                Outcome::Complete
            };
            self.finish_batch(job.ticket, status.lines.join(" / "), kind);
            self.dirty = true;
            return;
        }
        // No document edit for a retired or never-dispatched automatic job. A dispatched job
        // requires positive retirement evidence from the worker's live view
        // and the same absent stream incarnation at the manager.
        if self.active
            && (status.stale_before_dispatch || status.retired_node.is_some())
            && job.ticket.starts_with("auto-")
            && !job.remove
            && job.keys.len() == 1
            && job.plan.legs.len() == 1
            && let Some(i) = self
                .editor
                .base
                .routes
                .iter()
                .position(|r| r.key == job.keys[0] && r.paused.is_none())
            && let Some(app) =
                plan::application_selector(&self.editor.base, &self.editor.base.routes[i])
            && (status.stale_before_dispatch || {
                let Pair(output, input) = job.plan.legs[0].pair;
                let stream = match app {
                    session::Selector::Application { class, .. }
                        if class == "Stream/Output/Audio" =>
                    {
                        output.0
                    }
                    _ => input.0,
                };
                status.failed
                    && !status.unknown
                    && status.retired_node == Some(stream)
                    && self
                        .view
                        .graph
                        .as_ref()
                        .is_some_and(|g| !g.cards.iter().any(|c| c.node.key == stream))
            })
        {
            let reason = if status.stale_before_dispatch {
                "Not dispatched · re-evaluate current application streams"
            } else {
                "Stream retired during creation · re-evaluate remaining streams"
            }
            .to_owned();
            self.last.insert(job.keys[0].clone(), reason.clone());
            self.remember(job.ticket, reason, Outcome::Failed);
            return;
        }
        // Policy can replace the source port while the first automatic
        // request is queued. Only a proven pre-factory refusal and loss of
        // the original endpoint permit a return to ordinary resolution.
        // Never substitute a new token into the stale operation.
        if self.fixture_routing()
            && self.active
            && status.stale_before_dispatch
            && job.ticket.starts_with("auto-")
            && !job.remove
            && let Some(g) = self.view.graph.as_deref()
            && let Some(leg) = job.plan.legs.first()
            && (patch::endpoint(g, leg.pair.0, true).is_err()
                || patch::endpoint(g, leg.pair.1, false).is_err())
            && self
                .editor
                .base
                .routes
                .iter()
                .any(|r| r.key == job.keys[0] && r.paused.is_none())
        {
            let reason = "Not dispatched · endpoint retired before creation".to_owned();
            self.last.insert(job.keys[0].clone(), reason.clone());
            self.remember(job.ticket, reason, Outcome::Failed);
            return;
        }
        // Never replay a client request. M2 allows one fresh automatic
        // plan. In the managed fixture, policy can publish several newer
        // snapshots during negotiation. Replan at most once per advancing
        // observation, only before any factory call, for an identical plan
        // with unchanged tokens, companions and contributors.
        if status.stale_before_dispatch
            && (!job.replanned || (self.fixture_routing() && self.view.revision > job.observation))
            && job.ticket.starts_with("auto-")
            && self.active
            && let Some(i) = self
                .editor
                .base
                .routes
                .iter()
                .position(|r| r.key == job.keys[0])
            && self.rows[i].pair == Some(job.plan.legs[0].pair)
            && self.rows[i].state == "ready"
            && let Some(g) = &self.view.graph
            && let Ok(plan) = patch::plan(g, job.plan.legs[0].pair, false, None, &self.owned)
            && plan == job.plan
        {
            self.dispatch(job.keys, plan, job.ticket, None);
            if let Some(j) = &mut self.pending {
                j.replanned = true;
            }
            return;
        }
        let mut result = status.lines.join(" / ").replace("Temporary ·", "Service ·");
        let mut failed = status.failed;
        if !job.remove {
            let mut routes = self.editor.base.routes.clone();
            // Confirm exactly the requested members. Other streams for the
            // same rule can still be waiting for their own dispatch.
            let targets = job
                .plan
                .legs
                .iter()
                .filter(|leg| leg.existing.is_none())
                .collect::<Vec<_>>();
            let mut accepted = Vec::new();
            for (key, leg) in job.keys.iter().zip(&targets) {
                if let Some((_, row)) = routes.iter().zip(&self.rows).find(|(r, _)| &r.key == key)
                    && let Some(bound) = row.attached().find(|b| b.pair == leg.pair)
                    && ((!status.failed && self.owned.contains(&bound.link))
                        || (status.stale_before_dispatch
                            && job.plan.legs.len() == 1
                            && !self.owned.contains(&bound.link)))
                {
                    accepted.push((key, bound));
                }
            }
            let confirmed = accepted.len() == job.keys.len() && targets.len() == job.keys.len();
            if confirmed {
                if status.failed {
                    result = "Satisfied by concurrent external link · no creation".into();
                }
                for (key, bound) in accepted {
                    let bindings = self.bindings.entry(key.clone()).or_default();
                    bindings.retain(|b| b.pair != bound.pair);
                    bindings.push(bound);
                }
            }
            for r in routes.iter_mut().filter(|r| job.keys.contains(&r.key)) {
                r.paused =
                    (!confirmed).then(|| "Unconfirmed creation · inspect before resume".into());
            }
            failed = !confirmed;
            if !confirmed {
                result = format!("Failed or unconfirmed · {result}");
            }
            #[cfg(feature = "service-qa")]
            if confirmed && std::env::var("SHOAL_INTERRUPT").as_deref() == Ok("confirmation") {
                std::process::exit(72);
            }
            if let Err(e) = self.save(routes) {
                failed = true;
                result = format!("Storage failure · inspect residuals · {e} · {result}");
            }
        } else if status.failed {
            result = format!("Intent removed · inspect residual link · {result}");
        }
        for k in job.keys {
            if job.remove {
                self.last.remove(&k);
            } else {
                self.last.insert(k, result.clone());
            }
        }
        self.finish_batch(
            job.ticket,
            result,
            if failed {
                Outcome::Failed
            } else {
                Outcome::Complete
            },
        );
        self.dirty = true;
    }
    fn start_batch(&mut self, plan: Plan, ticket: &str) -> Result<String> {
        let mut remaining = VecDeque::new();
        for leg in plan.legs {
            if self
                .rows
                .iter()
                .any(|row| row.instances().len() > 1 && row.member(leg.pair).is_some())
            {
                return Err(
                    "Shared application rule · use Routes to forget all matching streams".into(),
                );
            }
            let mut matches = self.rows.iter().enumerate().filter(|(_, row)| {
                row.link == leg.existing && row.pair == Some(leg.pair) && row.links.len() == 1
            });
            let (i, _) = matches
                .next()
                .ok_or("No unique managed intent for selected link")?;
            if matches.next().is_some() {
                return Err("Conflicting managed intents".into());
            }
            remaining.push_back(patch::Removal {
                route: Some(self.editor.base.routes[i].key.clone()),
                leg,
                external_serial: None,
            });
        }
        self.begin_removals(remaining, ticket)
    }
    fn check_removal(&self, item: &patch::Removal) -> Result<()> {
        let token = item.leg.existing.ok_or("Missing selected link")?;
        let mut matches = self
            .rows
            .iter()
            .zip(&self.editor.base.routes)
            .filter(|(row, _)| row.member(item.leg.pair).is_some());
        let route = if let Some((row, r)) = matches.next() {
            let m = row.member(item.leg.pair).unwrap();
            if matches.next().is_some() || m.links.len() != 1 || m.links[0]["token"] != json!(token)
            {
                return Err("Conflicting binding · review selected links".into());
            }
            Some(r.key.clone())
        } else {
            None
        };
        let g = self.view.graph.as_deref().ok_or("Graph unavailable")?;
        if patch::Removal::snapshot(g, token, &self.owned, route)? != *item {
            return Err("Selected link or saved route changed".into());
        }
        Ok(())
    }
    fn begin_removals(
        &mut self,
        remaining: VecDeque<patch::Removal>,
        ticket: &str,
    ) -> Result<String> {
        if remaining.is_empty() {
            return Err("Select connections first".into());
        }
        let mut seen = HashSet::new();
        for item in &remaining {
            self.check_removal(item)?;
            if !seen.insert(item.leg.existing) {
                return Err("Repeated link".into());
            }
        }
        self.batch = Some(Batch {
            destination: None,
            interrupted: false,
            remaining,
            lines: vec![],
            removed: HashSet::new(),
        });
        if let Err(e) = self.release_next(ticket) {
            self.batch = None;
            return Err(e);
        }
        Ok("Managed removal accepted".into())
    }
    fn release_next(&mut self, ticket: &str) -> Result<()> {
        let batch = self.batch.as_ref().unwrap();
        if let Some(p) = &batch.destination {
            let g = self.view.graph.as_ref().ok_or("Graph unavailable")?;
            let (stream, old) = (p.legs[0].pair.0.0, batch.remaining[0].leg.pair.1.0);
            if patch::destination::fixed_target(g, stream) != Some(old)
                || !patch::destination::connected(g, p)
            {
                return Err("Playback changed during replacement".into());
            }
        }
        let mut item = batch.remaining.front().unwrap().clone();
        item.leg.contributors.retain(|k| !batch.removed.contains(k));
        self.check_removal(&item)?;
        let k = item.leg.existing.unwrap();
        let external = item.external_serial.map(|serial| patch::External {
            token: k,
            serial,
            leg: item.leg.clone(),
        });
        let plan = Plan {
            legs: vec![item.leg],
            remove: true,
            stereo: false,
        };
        if let Some(key) = item.route {
            let mut routes = self.editor.base.routes.clone();
            let i = routes
                .iter()
                .position(|r| r.key == key)
                .ok_or("Intent changed")?;
            let forgotten = routes.remove(i);
            self.save(routes)?;
            self.bindings.remove(&key);
            self.last.remove(&key);
            // A shared rule is forgotten once. Never expand the selection to
            // its other live streams. Their existing links stay connected.
            for other in &mut self.batch.as_mut().unwrap().remaining {
                if other.route.as_ref() == Some(&key) {
                    other.route = None;
                }
            }
            if external.is_none() {
                self.dispatch(vec![key], plan, ticket.into(), Some(forgotten));
                return Ok(());
            }
        }
        self.once(plan, external, ticket).map(|_| ())
    }
    fn finish_batch(&mut self, ticket: String, result: String, mut kind: Outcome) {
        let Some(batch) = self.batch.as_mut() else {
            return self.remember(ticket, result, kind);
        };
        let leg = batch.remaining.pop_front().unwrap().leg;
        let k = leg.existing.unwrap();
        batch.lines.push(format!("#{} · {result}", k.id));
        batch.removed.insert(k);
        if kind == Outcome::Complete && !batch.interrupted && !batch.remaining.is_empty() {
            match self.release_next(&ticket) {
                Ok(()) => return,
                Err(e) => self
                    .batch
                    .as_mut()
                    .unwrap()
                    .lines
                    .push(format!("Stopped · {e}")),
            }
        }
        let mut batch = self.batch.take().unwrap();
        if !batch.remaining.is_empty() && kind == Outcome::Complete {
            kind = Outcome::Failed;
        }
        for l in batch.remaining {
            batch
                .lines
                .push(format!("#{} · unattempted", l.leg.existing.unwrap().id))
        }
        self.remember(ticket, batch.lines.join(" / "), kind);
    }
    fn canvas(&self, mut v: Value, doc: &Session) -> Value {
        #[cfg(feature = "service-qa")]
        if let Some(lab) = &self.lab {
            v["offline_rack"] = json!(lab.id);
        }
        if self.live() && self.fault.is_some() && v["code"] == 4 {
            v["code"] = json!(1);
        }
        v["volumes"] = json!(
            self.feed
                .1
                .volume
                .lock()
                .unwrap()
                .levels
                .values()
                .collect::<Vec<_>>()
        );
        #[cfg(feature = "studio")]
        if doc.chains.is_some() {
            v["canvas_version"] = json!(2);
            // The manager owns one session. Only committed revisions may be
            // cached. Preflight often has a draft at the very same revision.
            v["session_view"] = if std::ptr::eq(doc, &self.editor.base) {
                let mut cache = self.canvas_view.borrow_mut();
                if cache.as_ref().is_none_or(|(rev, _)| *rev != doc.revision) {
                    *cache = Some((doc.revision, transfer::view(doc)));
                }
                cache.as_ref().unwrap().1.clone()
            } else {
                transfer::view(doc)
            };
        } else {
            v["document"] = json!(doc);
        }
        #[cfg(not(feature = "studio"))]
        {
            v["document"] = json!(doc);
        }
        #[cfg(feature = "production")]
        if let Some(sup) = &self.muted {
            sup.canvas_patches(&mut v);
        }
        v["projection"] = self
            .view
            .graph
            .as_deref()
            .map(canvas::projection)
            .unwrap_or_default();
        v["latest"] = json!(self.results.back().map(|(_, s, _)| s));
        v
    }
    fn snapshot(&self, only: Option<&str>) -> Value {
        self.snapshot_for(only, &self.editor.base, &self.rows)
    }
    fn snapshot_for(&self, only: Option<&str>, s: &Session, rows: &[Row]) -> Value {
        let mut code = if self.live() && self.fault.is_none() {
            0
        } else {
            4
        };
        let mut routes = vec![];
        let nodes = s
            .nodes
            .iter()
            .map(|n| (&n.key, &n.selector))
            .collect::<HashMap<_, _>>();
        for (i, r) in s.routes.iter().enumerate() {
            if only.is_some_and(|key| r.key != key) {
                continue;
            }
            let mut out = if let Some(row) = rows.get(i) {
                if code == 0 && r.paused.is_none() && !matches!(row.state, "ready" | "satisfied") {
                    code = 1;
                }
                if code == 0
                    && plan::application_selector(s, r).is_some()
                    && (r.paused.is_some() || row.state != "satisfied")
                {
                    code = 1;
                }
                let mut report = row.report(r, self.last.get(&r.key));
                // The send can be satisfied before the old pair is released.
                // Preserve planner bindings, but report the observable outcome.
                if r.replace
                    && row.state == "satisfied"
                    && let Some(g) = self.view.graph.as_ref()
                    && row.attached().any(|b| {
                        let src = b.pair.0.0;
                        patch::destination::fixed_target(g, src).is_some_and(|old| {
                            g.wires.iter().any(|w| w.from.0 == src && w.to.0 == old)
                        })
                    })
                {
                    report["state"] = json!("waiting");
                    report["reason"] = json!("Original output still connected");
                    report["next"] = json!("Check the application outputs");
                    if code == 0 {
                        code = 1;
                    }
                }
                report
            } else {
                json!({"intent":r,"state":"unknown","reason":"No snapshot","next":"Reconnect"})
            };
            out["desired"] = json!(if r.paused.is_some() {
                "paused"
            } else {
                "enabled"
            });
            out["selectors"] = json!([nodes[&r.output.node], nodes[&r.input.node]]);
            if let Some(reason) = &r.paused {
                out["observed"] = out["state"].take();
                out["observed_reason"] = out["reason"].take();
                out["state"] = json!("paused");
                out["reason"] = json!(reason);
                out["next"] = json!("Review and resume explicitly");
            }
            routes.push(out);
        }
        let pending = self
            .pending
            .as_ref()
            .map(|j| {
                let status = self.feed.1.status();
                json!({"request":j.ticket, "keys":j.keys, "remove":j.remove,
                "unknown":status.unknown,"diagnostics":status.lines})
            })
            .or_else(|| {
                self.moving.as_ref().map(|h| {
                    json!({"request":h.ticket,"keys":h.keys,"remove":false,
                "unknown":false,"diagnostics":["Checking desktop destination"]})
                })
            });
        let mut links = vec![];
        let mut ports = vec![];
        if let Some(g) = &self.view.graph {
            for w in &g.wires {
                links.push(json!({"token":w.link.key,"from":w.from,"to":w.to,"owned":self.owned.contains(&w.link.key),"serial":w.link.record.serial,"facts":w.link.record.facts}));
            }
            for c in &g.cards {
                ports.push(json!({"node":c.node.key,"inputs":c.inputs.iter().map(|p|p.key).collect::<Vec<_>>(),"outputs":c.outputs.iter().map(|p|p.key).collect::<Vec<_>>()}));
            }
        }
        let mut status = json!({"version":1,"code":code,"session":self.name,"uuid":s.uuid,"instance":self.instance,
            "service":if self.active{"active"}else{"inactive"},"generation":self.view.generation,"observation":self.view.revision,
            "revision":s.revision,"sequence":self.sequence,"phase":self.view.phase,"expect":self.expect(),"routes":routes,
            "pending":pending,"submissions":self.writes,"fault":self.fault,"links":links,"nodes":ports,"explain":only.is_some(),
            "limits":{"clients":ipc::CLIENTS,"peak_clients":self.peak,"queue_peak":self.queue_peak,"queue":ipc::QUEUE,"frame":ipc::FRAME,"history":HISTORY,"disconnected_watchers":self.dropped}});
        if let Some(sup) = &self.muted {
            for route in status["routes"].as_array_mut().unwrap() {
                if !sup.routing && route["state"] != "paused" {
                    route["next"] = json!("Routing inhibited in muted fixture");
                }
            }
            sup.report(s, &mut status);
            #[cfg(feature = "production")]
            if sup.production() {
                status["virtual_devices"] = self.devices.status(self.view.graph.as_deref());
            }
            #[cfg(feature = "studio")]
            if let Some(st) = &self.studio {
                status["studio"] = st.report(s);
            }
        }
        if let Some(m) = &self.model {
            m.report(s, &mut status);
        }
        status
    }
    fn preflight(&self, s: &Session) -> Result<()> {
        s.validate()?;
        self.check_canvas(s)
    }
    fn check_canvas(&self, s: &Session) -> Result<()> {
        let g = self.view.graph.as_deref().ok_or("No topology")?;
        let rows = self.planned(s, g);
        let mut canvas = self.canvas(self.snapshot_for(None, s, &rows), s);
        // Allow any stopped model to start without growing beyond the
        // budget, including a new target larger than the previous ack.
        if let Some(racks) = canvas["racks"].as_array_mut() {
            for r in racks {
                let size = |v: &Value| serde_json::to_vec(v).unwrap().len();
                if size(&r["committed"]) > size(&r["model_ack"]["target"]) {
                    r["model_ack"] = json!({"target":r["committed"]});
                }
            }
        }
        // Reserve counters, result text, and bounded lease fields.
        let reserve = 8192 + s.racks.as_ref().map_or(0, |r| r.len() * 1024);
        if serde_json::to_vec(&canvas)
            .map_err(|e| e.to_string())?
            .len()
            + reserve
            >= ipc::FRAME
        {
            return Err("Proposed canvas exceeds IPC frame budget".into());
        }
        Ok(())
    }
    fn command(&mut self, msg: Message, reply: &Reply) -> Value {
        #[cfg(feature = "studio")]
        if msg.remote == self.remote && msg.op == "canvas-details" {
            if msg.session != self.name {
                return error(3, "Session changed");
            }
            let cache = self.canvas_view.borrow();
            let Some((_, view)) = cache
                .as_ref()
                .filter(|(revision, _)| *revision == self.editor.base.revision)
            else {
                return error(3, "Session changed");
            };
            return transfer::details(&self.editor.base, view, &self.instance, &msg)
                .unwrap_or_else(|e| error(2, &e));
        }
        if msg.remote != self.remote || msg.session != self.name {
            return error(2, "Wrong remote or session");
        }
        #[cfg(feature = "private-d5")]
        if msg.op == "performance"
            && !msg.edit
            && let Some(s) = &self.muted
            && s.diagnostic
        {
            let mut v = json!({"version":1,"code":0,"instance":self.instance,"racks":{}});
            s.reports(&mut v, self.sequence, true);
            return v;
        }
        #[cfg(feature = "studio")]
        if matches!(msg.op.as_str(), "catalog-index" | "catalog-descriptor") {
            return match &self.studio {
                Some(st) => st.lookup(&msg).unwrap_or_else(|e| error(2, &e)),
                None => error(2, "Plugin discovery unavailable"),
            };
        }
        #[cfg(feature = "service-qa")]
        if matches!(msg.op.as_str(), "offline" | "offline-test") {
            return self.lab_command(&msg);
        }
        if msg.edit
            && msg.op != "stop"
            && self.muted.as_ref().is_some_and(|s| s.production())
            && let Err(e) = self.verify_fixture()
        {
            return error(2, &e);
        }
        #[cfg(feature = "production")]
        if matches!(msg.op.as_str(), "session-switch" | "session-rename") {
            return self
                .library_edit(&msg, reply)
                .unwrap_or_else(|e| error(2, &e));
        }
        #[cfg(feature = "production")]
        if self.switching.is_some() && msg.edit && msg.op != "stop" {
            return error(2, "Switch in progress");
        }
        #[cfg(feature = "production")]
        if msg.op == "virtual-device" {
            return self.device_edit(&msg);
        }
        if self.editor.base.schema >= 3
            && !(self.muted.as_ref().is_some_and(|s| s.diagnostic)
                && matches!(
                    msg.op.as_str(),
                    "activate"
                        | "rack-stop"
                        | "rack-restart"
                        | "rack-adjust"
                        | "rack-cancel"
                        | "add"
                        | "resume"
                        | "narrow"
                        | "pause"
                        | "forget"
                        | "manage"
                        | "patch"
                        | "patch-once"
                        | "node-volume"
                        | "destination"
                        | "disconnect"
                        | "unlink-external"
                ))
            && !matches!(
                msg.op.as_str(),
                "studio-document"
                    | "status"
                    | "canvas"
                    | "watch"
                    | "result"
                    | "explain"
                    | "stop"
                    | "layout"
                    | "rack-preview"
                    | "rack-create"
                    | "rack-edit"
                    | "rack-remove"
                    | "rack-commit"
                    | "rack-map"
                    | "rack-map-preview"
                    | "rack-plugin"
                    | "rack-plugin-adjust"
            )
        {
            return error(2, "Offline studio · native operation unavailable");
        }
        let plugin = matches!(msg.op.as_str(), "rack-plugin" | "rack-plugin-adjust");
        if plugin && self.editor.base.schema < 3 {
            return error(2, "Requires offline studio");
        }
        if msg.op == "studio-document" && self.editor.base.schema >= 3 {
            return json!({"version":1,"code":0,"document":self.editor.base});
        }
        let arg = msg.argument.as_deref();
        let rack = msg.op.starts_with("rack-");
        let parameter = plugin
            || matches!(
                msg.op.as_str(),
                "rack-adjust" | "rack-cancel" | "rack-commit" | "rack-map"
            );
        let definition = matches!(msg.op.as_str(), "rack-create" | "rack-edit" | "rack-remove");
        if rack && self.model.is_none() && self.muted.is_none() {
            return error(2, "Requires serve-model");
        }
        if msg.op == "rack-map" && self.muted.is_none() {
            return error(2, "Require private manager");
        }
        if msg.op == "rack-map-preview" {
            let edit: session::racks::MapEdit = match serde_json::from_str(arg.unwrap_or("")) {
                Ok(m) => m,
                Err(e) => return error(2, &e.to_string()),
            };
            if let Err(e) = self.map_draft(&edit) {
                return error(2, &e);
            }
            let plan = &self
                .editor
                .base
                .racks
                .iter()
                .flatten()
                .find(|d| d.plan.id == edit.rack)
                .unwrap()
                .plan;
            let mut lines = vec![
                if self.muted.as_ref().is_some_and(|s| s.diagnostic) {
                    "Private diagnostic · review dry sources before applying"
                } else {
                    "Safety mute enforced · review dry sources, including active bypass"
                }
                .to_string(),
            ];
            for m in &edit.outputs {
                let o = plan.outputs.iter().find(|o| o.port.id == m.output).unwrap();
                lines.push(format!(
                    "{} · bypass {} · mute {} · trim {} dB",
                    o.port.label, o.bypass, o.mute, o.trim_db
                ));
                lines.push(format!(
                    "Before {}",
                    json!(session::racks::OutputMap::from(o))
                ));
                lines.push(format!("After {}", json!(m)));
            }
            let token = self.expect();
            let mut v = self.snapshot(None);
            v["plan"] = json!(lines);
            if serde_json::to_vec(&v).unwrap().len() >= ipc::FRAME {
                return error(2, "Map review too large");
            }
            let sup = self.muted.as_mut().unwrap();
            sup.review(&token);
            sup.map_review = Some((token, edit));
            return v;
        }
        // A lost registry cannot supply a topology preview. Permit only
        // explicit shutdown of this instance, with no graph edits or replay.
        if msg.op == "rack-preview"
            && msg.release
            && arg.is_none()
            && !self.live()
            && self.muted.as_ref().is_some_and(|s| s.production())
        {
            let ticket = self.expect();
            self.muted
                .as_mut()
                .unwrap()
                .review(&format!("stop:{ticket}"));
            return json!({"version":1,"code":0,"instance":self.instance,"expect":ticket,
                "plan":["Disconnected · stop only · keep interrupted session for recovery"]});
        }
        if msg.op == "rack-preview" {
            if self.muted.is_some() && (arg.is_some() || !self.live()) {
                return error(2, "Require synchronized read-only rack preview");
            }
            let Some(g) = self.view.graph.as_deref() else {
                return error(4, "No topology");
            };
            let mut v = self.snapshot(None);
            let plan = if let Some(input) = arg {
                match self.preview_definition(input) {
                    Ok(lines) => lines,
                    Err(e) => return error(2, &e),
                }
            } else if self.muted.is_some() {
                let mut lines = session::racks::describe(&self.editor.base);
                lines[0] = if self.muted.as_ref().is_some_and(|s|s.diagnostic) {"Private diagnostic · activation permits non-silent processing"}else if self.fixture_routing() {
                    "Safety mute enforced · activation restores eligible routes · stopping removes incident links"
                } else {
                    "Muted fixture · links are never created or restored · stopping removes any incident links"
                }.into();
                lines.extend(session::resolve::rack_feedback(
                    &self.editor.base,
                    g,
                    &self.proofs().index(&self.editor.base, g),
                ));
                lines
            } else {
                session::resolve::preview(&self.editor.base, g, &self.owned)
            };
            v["plan"] = json!(plan);
            if let Some(sup) = &mut self.muted
                && serde_json::to_vec(&v).unwrap().len() < ipc::FRAME
            {
                sup.review(v["expect"].as_str().unwrap());
            }
            return v;
        }
        match (msg.op.as_str(), arg) {
            ("canvas", None) => return self.canvas(self.snapshot(None), &self.editor.base),
            ("status" | "watch", None) => return self.snapshot(None),
            ("explain", Some(key)) if self.editor.base.routes.iter().any(|r| r.key == key) => {
                return self.snapshot(Some(key));
            }
            ("result", Some(id)) => {
                return match self.results.iter().find(|(ticket, _, _)| ticket == id) {
                    Some((_, result, kind)) => {
                        json!({"version":1,"code":0,"id":id,"outcome":kind,"result":result,"instance":self.instance})
                    }
                    None => error(1, "Unknown request · expired, restarted or never accepted"),
                };
            }
            (_, Some(_)) if rack => {}
            ("activate" | "stop", None)
            | (
                "layout" | "patch" | "patch-once" | "node-volume" | "destination" | "disconnect"
                | "unlink-external" | "manage" | "add" | "pause" | "resume" | "narrow" | "forget",
                Some(_),
            ) => {}
            _ => {
                return error(
                    2,
                    "Expected status, watch, explain ID, result TOKEN or an edit with --expect TOKEN",
                );
            }
        }
        if self.muted.is_some()
            && (!msg.edit
                || (!self.fixture_routing() || rack && !definition && !parameter)
                    && !matches!(
                        (msg.op.as_str(), arg),
                        ("activate" | "stop", None) | ("rack-restart" | "rack-stop", Some(_))
                    ))
        {
            return error(
                2,
                "Require --edit and a permitted command · routing requires serve-muted PID --edit",
            );
        }
        if let Some(model) = &self.model {
            if !msg.edit || (!model.edit && msg.op != "stop") {
                return error(
                    2,
                    "Read-only · require serve-model --edit and client --edit",
                );
            }
            if !rack && !matches!(msg.op.as_str(), "layout" | "pause" | "forget" | "stop") {
                return error(2, "Routing disabled in model mode");
            }
        }
        let ticket = self.expect();
        if msg.expect.as_ref() != Some(&ticket) {
            return error(
                3,
                "Stale, replayed or missing --expect · request fresh status",
            );
        }
        if self.pending.is_some() || self.moving.is_some() && msg.op != "stop" {
            return error(3, "Operation pending · inspect result and resync");
        }
        if let Some(s) = &self.muted
            && (rack || matches!(msg.op.as_str(), "activate" | "stop"))
            && !s.reviewed(&ticket)
            && !(msg.op == "stop"
                && msg.release
                && !self.live()
                && s.reviewed(&format!("stop:{ticket}")))
        {
            return error(3, "Run rack-preview before authorising");
        }
        #[cfg(feature = "studio")]
        if self.studio.as_ref().is_some_and(|s| s.capture.is_some()) {
            return error(3, "Preparing plugin · retry after confirmation");
        }
        if msg.op == "stop" {
            if let Some(s) = &self.muted
                && !msg.release
                && s.has_workers()
            {
                return error(
                    2,
                    "Stopping will remove rack ports and any external links · review and pass --release",
                );
            }
            #[cfg(feature = "production")]
            if let Err(e) = self.flush_patches() {
                return error(4, &e);
            }
            if let Some(s) = &self.muted
                && let Err(e) = s.save_holds(&self.editor)
            {
                return error(4, &e);
            }
            if self.live()
                && self.editor.interrupted().unwrap_or(false)
                && self.fault.is_none()
                && let Err(e) = self.editor.running(false)
            {
                return error(4, &e);
            }
            self.stopping = true;
            return error(0, "Stopping · service links will expire");
        }
        if !self.live() || self.fault.is_some() {
            return error(4, "Writes frozen · verify connection and storage");
        }
        let path = store::session_path(&self.name).unwrap();
        let current = if matches!(msg.op.as_str(), "rack-adjust" | "rack-plugin-adjust") {
            self.editor.current_for_preview(&path)
        } else {
            store::load(&path).map(|doc| doc == self.editor.base)
        };
        match current {
            Ok(true) => {}
            Ok(_) => return error(3, "Stale session on disk · restart and review"),
            Err(e) => return error(4, &e),
        }
        self.sequence += 1;
        let result = if self.muted.is_some() && (rack || msg.op == "activate") {
            if plugin {
                #[cfg(feature = "studio")]
                {
                    self.plugin_edit(&msg, reply)
                }
                #[cfg(not(feature = "studio"))]
                {
                    unreachable!()
                }
            } else if msg.op == "rack-map" {
                self.map_edit(&msg)
            } else if parameter {
                self.muted_parameter(&msg, reply)
            } else {
                #[cfg(feature = "production")]
                {
                    self.port_edit(&msg, reply)
                }
                #[cfg(not(feature = "production"))]
                {
                    self.muted_edit(&msg)
                }
            }
        } else if rack {
            self.model_edit(&msg, reply, &ticket)
        } else {
            self.edit(&msg, &ticket)
        };
        #[cfg(feature = "production")]
        if (plugin || definition)
            && result.is_ok()
            && self.studio.as_ref().is_some_and(|s| s.waiting(&msg))
        {
            self.refresh();
            return Value::Null;
        }
        #[cfg(feature = "studio")]
        if plugin && self.studio.as_ref().is_some_and(|s| s.capture.is_some()) {
            return Value::Null;
        }
        if (self.model.is_some() || self.fixture_routing() && (definition || parameter))
            && self.fault.is_none()
            && let Err(e) = &result
        {
            // Refusal before any publication or model change.
            self.sequence -= 1;
            return error(2, e);
        }
        self.refresh();
        // Pin satisfied matches at the instant of the reviewed edit. A loss
        // before the next poll must not turn into a new creation request.
        if self.active && result.is_ok() {
            for (r, row) in self.editor.base.routes.iter().zip(&self.rows) {
                if r.paused.is_none() {
                    let pinned = self.bindings.entry(r.key.clone()).or_default();
                    for b in row.attached() {
                        if !pinned.iter().any(|old| old.pair == b.pair) {
                            pinned.push(b)
                        }
                    }
                }
            }
        }
        // A scalar target changes no possible paths. Never trigger routing
        // reconciliation merely because someone adjusted a slider.
        if !parameter && msg.op != "node-volume" {
            self.dirty = self.model.is_none() && (self.muted.is_none() || self.fixture_routing());
        }
        match result {
            Ok(text) => {
                if self.pending.is_none()
                    && self.moving.is_none()
                    && self.results.back().is_none_or(|(id, _, _)| id != &ticket)
                {
                    self.remember(ticket.clone(), text.clone(), Outcome::Complete);
                }
                json!({"version":1,"code":0,"id":ticket,"message":format!("{text} · result {ticket}"),"revision":self.editor.base.revision,"instance":self.instance})
            }
            Err(e) => {
                self.remember(ticket, e.clone(), Outcome::Failed);
                error(if self.fault.is_some() { 4 } else { 2 }, &e)
            }
        }
    }
    fn edit(&mut self, msg: &Message, ticket: &str) -> Result<String> {
        let s = self.editor.base.clone();
        if msg.op == "activate" {
            if !self.active && !self.editor.interrupted()? {
                self.editor.running(true)?;
            }
            self.active = true;
            return Ok("Activation accepted · inspect status for individual routes".into());
        }
        let arg = msg.argument.as_ref().unwrap();
        let g = self.view.graph.as_deref().unwrap();
        if msg.op == "layout" {
            #[cfg(feature = "studio")]
            let draft = transfer::decode_layout(arg, &s)?;
            #[cfg(not(feature = "studio"))]
            let draft = Session::decode(arg.as_bytes())?;
            if !s.layout_only(&draft) || draft.revision != s.revision {
                return Err("Stale layout · review changes".into());
            }
            self.preflight(&draft)?;
            if let Err(e) = self.editor.save(&draft) {
                self.fault = Some(e.clone());
                self.active = false;
                return Err(e);
            }
            return Ok("Layout saved".into());
        }
        if msg.op == "node-volume" {
            let edit: patch::volume::Edit =
                serde_json::from_str(arg).map_err(|_| "Invalid volume request")?;
            if !msg.edit
                || !self.active
                || !self.muted.as_ref().is_some_and(|s| s.production())
                || !g.cards.iter().any(|c| {
                    c.node.key == edit.before.token && c.node.record.permissions & 0o300 == 0o300
                })
            {
                return Err("Live editing and a writable audio node required".into());
            }
            self.feed
                .1
                .volume
                .lock()
                .unwrap()
                .begin(edit, ticket.into())?;
            self.remember(ticket.into(), "Adjusting level".into(), Outcome::Pending);
            return Ok("Adjusting level".into());
        }
        if msg.op == "destination" {
            if !msg.edit
                || !msg.release
                || !self.active
                || !self.muted.as_ref().is_some_and(|s| s.production())
            {
                return Err("Explicit destination confirmation in live edit mode required".into());
            }
            return self.destination(arg, ticket);
        }
        if msg.op == "disconnect" {
            if !msg.edit || !msg.release || !self.active {
                return Err("Explicit disconnect in edit mode required".into());
            }
            return self.begin_removals(
                serde_json::from_str(arg).map_err(|e| e.to_string())?,
                ticket,
            );
        }
        if msg.op == "unlink-external" {
            if !msg.edit || !msg.release || !self.active {
                return Err("Explicit external disconnect confirmation required".into());
            }
            let review: patch::External = serde_json::from_str(arg).map_err(|e| e.to_string())?;
            if patch::External::review(g, review.token, &self.owned)? != review {
                return Err("Review the current external link".into());
            }
            if self
                .rows
                .iter()
                .any(|row| row.member(review.leg.pair).is_some())
            {
                return Err("Saved route · forget its intent first".into());
            }
            return self.once(review.plan(), Some(review), ticket);
        }
        if matches!(msg.op.as_str(), "patch" | "manage" | "patch-once") {
            if !self.active {
                return Err("Activate first".into());
            }
            let (plan, consent): (Plan, Option<session::Selector>) =
                if msg.op == "patch" && arg.starts_with('[') {
                    let (p, s): (Plan, session::Selector) =
                        serde_json::from_str(arg).map_err(|e| e.to_string())?;
                    (p, Some(s))
                } else {
                    (serde_json::from_str(arg).map_err(|e| e.to_string())?, None)
                };
            plan.validate(g, &self.owned)?;
            if msg.op == "patch-once" {
                if !msg.edit
                    || msg.release != plan.remove
                    || plan
                        .legs
                        .iter()
                        .any(|l| self.rows.iter().any(|r| r.pair == Some(l.pair)))
                {
                    return Err(
                        "Temporary edits require edit permission and unsaved connections".into(),
                    );
                }
                return self.once(plan, None, ticket);
            }
            if plan.remove {
                if msg.op != "patch" || !msg.release {
                    return Err("Explicit managed removal required".into());
                }
                return self.start_batch(plan, ticket);
            }
            let claim = msg.op == "manage";
            let mut next = canvas::addition(&s, g, &plan, claim, &self.proofs().index(&s, g))?;
            let start = next.routes.len()
                - plan
                    .legs
                    .iter()
                    .filter(|l| l.existing.is_some() == claim)
                    .count();
            if next.routes[start..]
                .iter()
                .any(|r| r.include_target != consent)
            {
                return Err("Review this declared destination before saving".into());
            }
            let rows = self.planned(&next, g);
            let mut keys = vec![];
            for ((r, row), leg) in next
                .routes
                .iter_mut()
                .zip(rows)
                .skip(start)
                .zip(plan.legs.iter().filter(|l| l.existing.is_some() == claim))
            {
                let row = row.member(leg.pair).ok_or("Changed endpoint")?;
                let invalid = if claim {
                    row.state != "satisfied"
                        || row.link != leg.existing
                        || self.owned.contains(&row.link.unwrap())
                } else {
                    row.state != "ready"
                };
                if invalid {
                    return Err("Conflicting, unsafe or changed endpoint".into());
                }
                if !claim {
                    r.paused = Some(REVIEW.into());
                    keys.push(r.key.clone())
                }
            }
            self.preflight(&next)?;
            if let Err(e) = self.editor.stage(&next) {
                self.fault = Some(e.clone());
                self.active = false;
                return Err(e);
            }
            if !claim {
                self.dispatch(keys, plan, ticket.into(), None)
            }
            return Ok("Route recorded".into());
        }
        if msg.op == "add" {
            if !self.active {
                return Err("Activate first".into());
            }
            let added: Vec<Route> = serde_json::from_str(arg).map_err(|e| e.to_string())?;
            if !(1..=2).contains(&added.len()) || added.iter().any(|r| r.paused.is_some()) {
                return Err("Supply one enabled route or an explicit FL/FR pair".into());
            }
            let mut next = s.clone();
            next.routes.extend(added.clone());
            next.validate()?;
            let rows = self.planned(&next, g);
            let new = &rows[s.routes.len()..];
            if new
                .iter()
                .any(|r| !matches!(r.state, "ready" | "satisfied"))
            {
                return Err("Missing, conflicting or unsafe route".into());
            }
            let plan = patch::plan(
                g,
                new[0]
                    .pair
                    .ok_or("Select an explicit stream on the canvas")?,
                new.len() == 2,
                None,
                &self.owned,
            )?;
            if plan.legs.len() != new.len()
                || !plan
                    .legs
                    .iter()
                    .zip(new)
                    .all(|(leg, row)| Some(leg.pair) == row.pair)
            {
                return Err("Require exact FL then FR".into());
            }
            let mut keys = vec![];
            for (r, row) in next.routes[s.routes.len()..].iter_mut().zip(new) {
                if row.state == "ready" {
                    r.paused = Some(REVIEW.into());
                    keys.push(r.key.clone());
                }
            }
            self.save(next.routes)?;
            if !keys.is_empty() {
                self.dispatch(keys, plan, ticket.into(), None);
            }
            return Ok("Addition recorded · inspect result".into());
        }
        let i = s
            .routes
            .iter()
            .position(|r| &r.key == arg)
            .ok_or("Unknown route")?;
        let row = &self.rows[i];
        let mut routes = s.routes;
        match msg.op.as_str() {
            "narrow" => {
                if !self.active
                    || routes[i].paused.is_some()
                    || routes[i].replace
                    || routes[i].include_target.take().is_none()
                {
                    return Err("Review an active scoped route first".into());
                }
                self.save(routes)?;
                return Ok("Default playback only · inspect remaining links".into());
            }
            "pause" => routes[i].paused = Some("Owner paused".into()),
            "resume" => {
                if !(self.active) || !matches!(row.state, "satisfied" | "ready" | "waiting") {
                    return Err("Activate and resolve conflicts first".into());
                }
                if self.bindings.get(arg).is_some_and(|bs| {
                    bs.iter().any(|b| {
                        self.owned.contains(&b.link) && !row.attached().any(|m| m.link == b.link)
                    })
                }) {
                    return Err("Previously owned binding still present".into());
                }
                routes[i].paused = None;
            }
            "forget" => {
                if row.instances().iter().any(|m| m.links.len() > 1) {
                    return Err("Conflicting links · review first".into());
                }
                let keys: Vec<_> = row
                    .instances()
                    .iter()
                    .filter_map(|m| m.link)
                    .filter(|k| self.owned.contains(k))
                    .collect();
                if self
                    .bindings
                    .get(arg)
                    .into_iter()
                    .flatten()
                    .any(|b| self.owned.contains(&b.link) && !keys.contains(&b.link))
                {
                    return Err("Changed binding · review first".into());
                }
                let removal = if keys.is_empty() {
                    None
                } else {
                    if !msg.release {
                        return Err("Owned link · pass --release to forget and disconnect".into());
                    }
                    Some(patch::disconnect(g, &keys, &self.owned)?)
                };
                let forgotten = routes.remove(i);
                self.save(routes)?;
                self.bindings.remove(arg);
                self.last.remove(arg);
                if let Some(plan) = removal {
                    self.dispatch(vec![arg.clone()], plan, ticket.into(), Some(forgotten));
                    return Ok("Intent removed · inspect release result".into());
                }
                return Ok("Intent removed · external links untouched".into());
            }
            _ => unreachable!(),
        }
        self.save(routes)?;
        if msg.op == "resume" {
            self.bindings.remove(arg);
        }
        Ok(format!("{} committed", msg.op))
    }
}

impl Manager {
    // Live-only edits use the normal single-flight queue, observation fence
    // and result ticket. They must never enter durable reconciliation.
    fn once(
        &mut self,
        plan: Plan,
        external: Option<patch::External>,
        ticket: &str,
    ) -> Result<String> {
        self.writes += 1;
        let request = patch::Request {
            id: self.writes,
            generation: self.view.generation,
            revision: self.view.revision,
            plan: plan.clone(),
        };
        if let Some(review) = external {
            self.feed.1.submit_external(request, review)?;
        } else {
            self.feed.1.submit(request)?;
        }
        self.pending = Some(Job {
            keys: vec![],
            remove: plan.remove,
            plan,
            ticket: ticket.to_owned(),
            observation: self.view.revision,
            replanned: false,
        });
        self.remember(
            ticket.to_owned(),
            "Awaiting PipeWire".into(),
            Outcome::Pending,
        );
        Ok("Live edit submitted".into())
    }
}

#[cfg(test)]
mod destination_test;
