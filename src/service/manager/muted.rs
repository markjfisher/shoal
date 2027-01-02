//! Verified private workers. Managed routing is separately opted in at launch.
use super::parameters::{Change, Lease, MAX_LEASES};
use super::*;
const TTL: Duration = Duration::from_secs(30);
use crate::model::{Direction, Media};
use session::racks::Definition;
use shoal::dsp::Id;
use std::{
    fs,
    io::{Read, Write},
    os::{
        fd::OwnedFd,
        unix::{fs::MetadataExt, net::UnixStream},
    },
    process::{Child, Command, Stdio},
};

#[cfg(feature = "production")]
mod desktop;
#[cfg(feature = "private-d5")]
mod diagnostic;
#[cfg(feature = "production")]
pub(super) mod live;
const CONTROL: Duration = Duration::from_millis(600);
const CALLBACK: Duration = Duration::from_millis(750);
const CALLBACK_FAULT: &str = "Callback watchdog";
const SHARED_STALL: &str = "Several racks stalled together · check the PipeWire clock and audio interface before restarting racks";

// Describe correlated symptoms without weakening the watchdog or assuming
// the server failed. An explicit restart remains necessary for each hold.
fn record_stall(
    failures: &mut HashMap<Id, String>,
    last: &mut Option<(Id, Instant)>,
    id: Id,
    now: Instant,
) {
    let mut reason = CALLBACK_FAULT;
    if let Some((other, when)) = last.replace((id, now))
        && other != id
        && now.duration_since(when) <= CALLBACK
        && let Some(previous) = failures.get_mut(&other)
        && matches!(previous.as_str(), CALLBACK_FAULT | SHARED_STALL)
    {
        *previous = SHARED_STALL.into();
        reason = SHARED_STALL;
    }
    failures.insert(id, reason.into());
}

#[test]
fn concurrent_callback_faults_suggest_clock_checks() {
    let mut failures = HashMap::new();
    let mut last = None;
    let now = Instant::now();
    record_stall(&mut failures, &mut last, Id(1), now);
    assert_eq!(failures[&Id(1)], CALLBACK_FAULT);
    record_stall(&mut failures, &mut last, Id(2), now + CONTROL);
    assert_eq!(failures[&Id(1)], SHARED_STALL);
    assert_eq!(failures[&Id(2)], SHARED_STALL);
    record_stall(&mut failures, &mut last, Id(3), now + LAUNCH);
    assert_eq!(failures[&Id(3)], CALLBACK_FAULT);
    failures.remove(&Id(3));
    record_stall(&mut failures, &mut last, Id(4), now + LAUNCH);
    assert_eq!(failures[&Id(4)], CALLBACK_FAULT);
}

const LAUNCH: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, PartialEq)]
pub(super) enum PathEdit {
    Temporary,
    Mixer,
    Structure,
    #[cfg(feature = "studio")]
    SavedProcessor,
}

impl PathEdit {
    fn allowed_stopped(
        self,
        _production: bool,
        held: bool,
        failed: bool,
        _rack_changed: bool,
    ) -> bool {
        if !held && !failed {
            return self != Self::Temporary;
        }
        // A held rack cannot auto-bind. Editing its processor graph
        // leaves the hold in place, including across asynchronous capture.
        match self {
            #[cfg(feature = "studio")]
            // A processor request can also create a rack or add mixer sends.
            Self::SavedProcessor => _production && held && !_rack_changed,
            _ => false,
        }
    }
}

pub(super) struct Supervisor {
    #[cfg(feature = "production")]
    live_gate: Option<live::Gate>,
    #[cfg(feature = "production")]
    server: Option<desktop::Server>,
    pub(super) routing: bool,
    pub(super) diagnostic: bool,
    pub(super) pid: i32,
    held: HashSet<Id>,
    local_faults: HashSet<Id>,
    last_stall: Option<(Id, Instant)>,
    next: u64,
    workers: HashMap<Id, Worker>,
    #[cfg(feature = "production")]
    check: Option<diagnostic::patch::Check>,
    #[cfg(feature = "production")]
    recovery: diagnostic::patch::Recovery,
    failures: HashMap<Id, String>,
    reviewed: Option<String>,
    pub(super) map_review: Option<(String, session::racks::MapEdit)>,
}

fn desktop(remote: &Path) -> bool {
    cfg!(feature = "production")
        && remote
            == Path::new(&format!(
                "/run/user/{}/pipewire-0",
                rustix::process::geteuid().as_raw()
            ))
}

// PID 1 starts tearing down audio before the user manager stops Shoal.
// Probe only on the fault path, never on a render thread or a healthy poll.
// is-system-running exits nonzero for both "degraded" and "stopping".
pub(super) fn system_stopping(remote: &Path) -> bool {
    if !desktop(remote) {
        return false;
    }
    Command::new("/usr/bin/timeout")
        .env_clear()
        .args([
            "-s",
            "KILL",
            "0.2",
            "/usr/bin/systemctl",
            "--system",
            "is-system-running",
        ])
        .output()
        .is_ok_and(|result| stopping_reply(result.status.code(), &result.stdout))
}

fn stopping_reply(code: Option<i32>, reply: &[u8]) -> bool {
    code == Some(1) && reply == b"stopping\n"
}

#[test]
fn only_confirmed_system_shutdown_suppresses_new_fault_holds() {
    assert!(stopping_reply(Some(1), b"stopping\n"));
    for state in ["degraded", "running", "starting", "unknown", "offline", ""] {
        assert!(!stopping_reply(Some(1), format!("{state}\n").as_bytes()));
    }
    for code in [None, Some(124), Some(137)] {
        assert!(!stopping_reply(code, b"stopping\n"));
    }
    assert!(!system_stopping(Path::new("/tmp/private/shoal-m0")));
}

fn socket(remote: &Path, pid: i32) -> Result<UnixStream> {
    let stream = UnixStream::connect(remote).map_err(|e| e.to_string())?;
    let peer = rustix::net::sockopt::socket_peercred(&stream).map_err(|e| e.to_string())?;
    if peer.pid.as_raw_pid() != pid || peer.uid != rustix::process::geteuid() {
        return Err("PipeWire socket peer PID or UID mismatch".into());
    }
    if !desktop(remote)
        && fs::read_link(format!("/proc/{pid}/exe")).ok() != Some(remote.with_file_name("server"))
    {
        return Err("Private server PID or executable mismatch".into());
    }
    Ok(stream)
}

impl Supervisor {
    pub(super) fn verified_socket(&self, remote: &Path) -> Result<UnixStream> {
        let stream = socket(remote, self.pid)?;
        #[cfg(feature = "production")]
        if let Some(server) = &self.server {
            server.verify(remote)?;
        }
        Ok(stream)
    }
    pub fn recover(&mut self, editor: &Editor, unclean: bool) -> Result<()> {
        #[cfg(feature = "production")]
        if self.production() && diagnostic::patch::enabled() {
            self.recovery.scan(editor);
        }
        if self.routing {
            self.held = editor.holds()?;
            if unclean {
                self.held
                    .extend(editor.base.racks.iter().flatten().map(|d| d.plan.id));
                self.save_holds(editor)?;
            }
        }
        Ok(())
    }
    pub fn save_holds(&self, editor: &Editor) -> Result<()> {
        if self.routing {
            let mut held = self.held.clone();
            if self.production() {
                if editor.holds()? == held {
                    return Ok(());
                }
            } else {
                held.extend(self.failures.keys().copied());
            }
            editor.save_holds(&held)?;
        }
        Ok(())
    }
    // Stops are durable before acknowledgement. Only a successful explicit
    // restart may release one. A lost server is not a per-rack fault.
    fn set_hold(&mut self, editor: &Editor, key: Id, stop: bool) -> Result<()> {
        if self.held.contains(&key) != stop {
            let mut next = self.held.clone();
            if stop {
                next.insert(key);
            } else {
                next.remove(&key);
            }
            if self.production() {
                editor.save_holds(&next)?;
            }
            self.held = next;
        }
        Ok(())
    }
    pub fn flush_faults(&mut self, editor: &Editor, remote: &Path) -> Result<()> {
        if self.local_faults.is_empty() {
            return Ok(());
        }
        // Keep the in-memory failure (no retry). Leave explicit stops and
        // previously persisted failures intact across an orderly poweroff.
        if self.production() && self.verified_socket(remote).is_ok() && !system_stopping(remote) {
            self.held.extend(self.local_faults.drain());
            self.save_holds(editor)?;
        } else {
            self.local_faults.clear();
        }
        Ok(())
    }
    pub fn production(&self) -> bool {
        #[cfg(feature = "production")]
        {
            self.live_gate.is_some()
        }
        #[cfg(not(feature = "production"))]
        {
            false
        }
    }
    // A server outage retires a whole generation. Do not turn that into
    // independent rack failures or clear genuine faults and explicit stops.
    pub fn retire_server(&mut self) {
        self.last_stall = None;
        self.workers.clear();
        // A worker can lose its socket before the observer reports EOF.
        // Verified rack faults are held by flush_faults. A launch or channel
        // failure on an unavailable server applies only to that generation.
        self.failures.retain(|id, _| self.held.contains(id));
        self.reviewed = None;
        self.map_review = None;
        #[cfg(feature = "production")]
        if let Some(gate) = &mut self.live_gate {
            gate.generations.clear();
        }
    }
    pub(super) fn verify_connection(&self, remote: &Path, peer: i32) -> bool {
        if peer != self.pid {
            return false;
        }
        #[cfg(feature = "production")]
        if let Some(server) = &self.server {
            return server.verify(remote).is_ok();
        }
        self.verified_socket(remote).is_ok()
    }
    fn listener_pid(remote: &Path) -> Result<i32> {
        let stream = UnixStream::connect(remote).map_err(|e| e.to_string())?;
        let peer = rustix::net::sockopt::socket_peercred(&stream).map_err(|e| e.to_string())?;
        Ok(peer.pid.as_raw_pid())
    }
    pub fn replacement(&mut self, remote: &Path) -> Result<bool> {
        #[cfg(feature = "production")]
        if let Some(gate) = &mut self.live_gate {
            // Socket activation can retain the listener and peer PID across a
            // restart. Rediscover the actual process off the command loop so
            // neither a full socket queue nor systemctl can block shutdown.
            if let Some(job) = &gate.discovery {
                if !job.is_finished() {
                    return Ok(false);
                }
                let (pid, server) = gate
                    .discovery
                    .take()
                    .unwrap()
                    .join()
                    .map_err(|_| "PipeWire discovery failed")??;
                self.server = server;
                self.pid = pid;
                return Ok(true);
            }
            let path = remote.to_owned();
            gate.discovery = Some(
                std::thread::Builder::new()
                    .name("pipewire-discovery".into())
                    .spawn(move || {
                        let pid = Self::listener_pid(&path)?;
                        let mut candidate = Self::new(&path, pid, true, true)?;
                        candidate.live_authorize(&path)?;
                        Ok((pid, candidate.server))
                    })
                    .map_err(|e| e.to_string())?,
            );
            return Ok(false);
        }
        if self.diagnostic {
            return Err("Diagnostic grant expired".into());
        }
        let pid = Self::listener_pid(remote)?;
        Self::new(remote, pid, true, false)?;
        self.pid = pid;
        Ok(true)
    }
    pub fn review(&mut self, ticket: &str) {
        self.reviewed = Some(ticket.to_owned())
    }
    pub fn reviewed(&self, ticket: &str) -> bool {
        self.reviewed.as_deref() == Some(ticket)
    }
    pub fn has_workers(&self) -> bool {
        !self.workers.is_empty()
    }
    pub fn new(remote: &Path, pid: i32, routing: bool, owner: bool) -> Result<Self> {
        let root = remote.parent().ok_or("Missing private root")?;
        let meta = fs::symlink_metadata(root).map_err(|e| e.to_string())?;
        if owner && desktop(remote) {
            if cfg!(feature = "service-qa")
                || cfg!(feature = "gui-qa")
                || pid <= 1
                || std::env::var_os("XDG_RUNTIME_DIR").as_deref() != Some(root.as_os_str())
                || meta.uid() != rustix::process::geteuid().as_raw()
                || meta.mode() & 0o077 != 0
            {
                return Err("Invalid owner runtime".into());
            }
        } else {
            if pid <= 1
                || remote.file_name().is_none_or(|n| n != "shoal-m0")
                || root.parent() != Some(Path::new("/tmp"))
                || !root
                    .file_name()
                    .is_some_and(|n| n.as_encoded_bytes().starts_with(b"shoal-"))
                || meta.uid() != rustix::process::geteuid().as_raw()
                || meta.mode() & 0o077 != 0
                || fs::canonicalize(root).ok().as_deref() != Some(root)
            {
                return Err("Require private M0 socket".into());
            }
            for (key, expected) in [
                ("XDG_RUNTIME_DIR", root.into()),
                ("XDG_DATA_HOME", root.join("data")),
                ("XDG_STATE_HOME", root.into()),
            ] {
                if std::env::var_os(key).as_deref() != Some(expected.as_os_str()) {
                    return Err(format!("Expected {key}={}", expected.display()));
                }
            }
        }
        #[cfg(feature = "production")]
        let endpoint = if owner && desktop(remote) {
            Some(desktop::endpoint(remote)?)
        } else {
            None
        };
        socket(remote, pid)?;
        #[cfg(feature = "production")]
        let server = endpoint
            .map(|id| desktop::Server::discover(remote, pid, id))
            .transpose()?;
        Ok(Self {
            #[cfg(feature = "production")]
            live_gate: None,
            #[cfg(feature = "production")]
            server,
            pid,
            routing,
            diagnostic: false,
            held: HashSet::new(),
            local_faults: HashSet::new(),
            last_stall: None,
            next: 0,
            workers: HashMap::new(),
            #[cfg(feature = "production")]
            check: None,
            #[cfg(feature = "production")]
            recovery: Default::default(),
            failures: HashMap::new(),
            reviewed: None,
            map_review: None,
        })
    }
    pub fn report(&self, s: &Session, v: &mut Value) {
        #[cfg(feature = "production")]
        self.recovery.report(v);
        #[cfg(feature = "production")]
        if let Some(gate) = &self.live_gate
            && let Some((id, undo)) = &gate.undo
            && undo.revision == s.revision
            && !gate.replacing.contains_key(id)
        {
            v["undo_ports"] = json!(id);
        }
        let mut rows = vec![];
        for d in s.racks.iter().flatten() {
            let id = d.plan.id;
            let w = self.workers.get(&id);
            let fault = self.failures.get(&id);
            let state = match w {
                Some(w) if w.binding.is_some() => "bound",
                Some(_) => "starting",
                _ if fault.is_some() => "quarantined",
                _ => "stopped",
            };
            let binding = w.and_then(|w| w.binding.as_ref());
            let links = v["links"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|l| {
                    binding.is_some_and(|b| {
                        l["from"][0]["id"] == b.node.id || l["to"][0]["id"] == b.node.id
                    })
                })
                .map(|l| l["token"].clone())
                .collect::<Vec<_>>();
            rows.push(json!({"id":id,"name":d.name,"state":state,"fault":fault,
              "pid":w.map(|w|w.child.id()),"generation":w.map(|w|w.generation),
              "binding":binding,"links":links,"callbacks":w.map(|w|w.beats),
              "control":w.map(|w|w.messages),"restart_required":self.held.contains(&id)||fault.is_some(),"safety_mute":true,"render_permitted":false,
              "transient":w.and_then(|w|w.adjustment.as_ref()).map(|l|{let mut v=l.report(); v["ticket"]=json!(l.ticket); v}),
              "coalesced":w.map_or(0,|w|w.superseded),
              "audio_applied":null,"applied_sequence":null,"ramp":"unavailable",
              "next":if w.is_some(){"rack-stop"}else{"rack-restart"}}))
        }
        #[cfg(feature = "private-d5")]
        if self.diagnostic {
            v["private_diagnostic"] = json!(true);
            #[cfg(feature = "production")]
            if self.live_gate.is_some() {
                v["live_studio"] = json!({"engine_pid":std::process::id()});
                if let Some(server) = &self.server {
                    v["live_studio"]["server_pid"] = json!(server.pid);
                    v["live_studio"]["socket_peer_pid"] = json!(self.pid);
                    v["live_studio"]["socket_activated"] = json!(server.activated());
                }
                v["private_diagnostic"] = json!(false);
            }
            for row in &mut rows {
                let id = serde_json::from_value::<Id>(row["id"].clone()).unwrap();
                if let Some(link) = self.workers.get(&id).and_then(|w| w.native.as_ref()) {
                    row["native"] = link.feedback.clone();
                    if link.queued {
                        row["plugin_startup"] = json!("queued");
                    } else if link.initializing() {
                        row["plugin_startup"] = json!("loading");
                    }
                    #[cfg(feature = "production")]
                    {
                        let p = link.patch_report();
                        if !p.is_null() {
                            v["patches"][id.to_string()] = p;
                        }
                    }
                    let allowed = link.sent != 0;
                    #[cfg(feature = "production")]
                    let allowed = allowed
                        && self.live_gate.as_ref().is_none_or(|g| {
                            g.generations.get(&id) == Some(&self.workers[&id].generation)
                        });
                    row["safety_mute"] = json!(!allowed);
                    row["render_permitted"] = json!(allowed);
                    row["applied_sequence"] = link.feedback["applied"].clone();
                    row["requested_sequence"] = json!(link.sent);
                    row["ramp"] = link.feedback["ramping"].clone();
                }
            }
        }
        v["limits"]["adjustments"] = json!(MAX_LEASES);
        v["limits"]["adjustment_seconds"] = json!(TTL.as_secs());
        v["muted_workers"] = json!(rows);
        v["fixture_routing"] = json!(self.routing);
        v["fixture_pid"] = json!(self.pid);
    }
    pub fn poll(&mut self, view: &View, peer: i32, s: &Session) -> bool {
        let mut changed = false;
        #[cfg(feature = "production")]
        let mut remaining = diagnostic::patch::BUDGET
            - self
                .workers
                .values()
                .filter_map(|w| w.native.as_ref())
                .map(diagnostic::Link::retained_bytes)
                .sum::<usize>();
        self.workers.retain(|id, w| {
            let old = w.binding.is_some();
            let lost = peer != self.pid
                || view.generation != w.server
                || matches!(view.phase, Phase::Disconnected(_));
            let result = if lost {
                Err("Server identity lost".into())
            } else {
                let d = s.racks.iter().flatten().find(|d| d.plan.id == *id).unwrap();
                w.poll(view, d).and_then(|()| {
                    #[cfg(feature = "private-d5")]
                    if let Some(native) = &mut w.native {
                        #[cfg(feature = "production")]
                        let prior = native.retained_bytes();
                        if native.pump(w.generation)? {
                            changed = true;
                            #[cfg(feature = "production")]
                            {
                                remaining += prior;
                                native.reserve_patch(&mut remaining);
                            }
                        }
                    }
                    Ok(())
                })
            };
            if let Err(reason) = result {
                if !lost {
                    self.local_faults.insert(*id);
                }
                if reason == CALLBACK_FAULT {
                    record_stall(
                        &mut self.failures,
                        &mut self.last_stall,
                        *id,
                        Instant::now(),
                    );
                } else {
                    self.failures.insert(*id, reason);
                }
                changed = true;
                return false;
            }
            if w.adjustment
                .as_ref()
                .is_some_and(|l| w.binding.is_none() || l.expired(Some(TTL)))
            {
                w.adjustment = None;
                changed = true;
            }
            changed |= old != w.binding.is_some();
            true
        });
        changed
    }
}

#[derive(Clone, serde::Serialize, PartialEq)]
struct Binding {
    node: Token,
    serial: u64,
    ports: Vec<(Id, Token, u64)>,
}

struct Worker {
    #[cfg(feature = "private-d5")]
    native: Option<diagnostic::Link>,
    child: Child,
    channel: UnixStream,
    generation: u64,
    server: u64,
    launch: String,
    name: String,
    started: Instant,
    control: Instant,
    progress: Instant,
    messages: u64,
    beats: u32,
    node: Option<u32>,
    checked: Option<u64>,
    running: bool,
    binding: Option<Binding>,
    adjustment: Option<Lease>,
    superseded: u64,
    used: usize,
    buffer: [u8; 64],
}

impl Drop for Worker {
    fn drop(&mut self) {
        // SIGKILL also handles SIGSTOP and a wedged data loop.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn name(session: &str, id: Id) -> String {
    format!("shoal-{session}-{id}")
}
fn named(g: &Graph, key: &str) -> Vec<usize> {
    g.cards
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            matches!(&c.node.record.facts,Facts::Node{name:Some(n),..} if n==key).then_some(i)
        })
        .collect()
}

impl Worker {
    fn spawn(m: &Manager, d: &Definition, generation: u64, pid: i32) -> Result<Self> {
        let core = m.muted.as_ref().unwrap().verified_socket(&m.remote)?;
        let (mut control, child) = UnixStream::pair().map_err(|e| e.to_string())?;
        let launch = session::uuid()?;
        control
            .write_all(launch.as_bytes())
            .map_err(|e| e.to_string())?;
        control.set_nonblocking(true).map_err(|e| e.to_string())?;
        let key = name(&m.editor.base.uuid, d.plan.id);
        let root = m.remote.parent().unwrap();
        let diag = m.muted.as_ref().unwrap().diagnostic;
        let path = std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name(if diag { "shoal-ladspa" } else { "shoal-muted" });
        let mut cmd = Command::new(path);
        cmd.env_clear()
            .env("XDG_RUNTIME_DIR", root)
            .env("HOME", root)
            .env("PIPEWIRE_CONFIG_DIR", root)
            .stdin(Stdio::from(OwnedFd::from(child)))
            .stdout(Stdio::from(OwnedFd::from(core)))
            .arg(std::process::id().to_string())
            .arg(pid.to_string())
            .arg(&key)
            .arg(format!(
                "Shoal · {} · {}",
                d.name,
                if desktop(&m.remote) {
                    "live"
                } else if diag {
                    "private diagnostic"
                } else {
                    "muted"
                }
            ))
            .arg(&launch);
        #[cfg(feature = "production")]
        if m.muted.as_ref().is_some_and(|s| s.live_gate.is_some()) {
            shoal::plugins::plugin_audio_env(&mut cmd);
            cmd.env("SHOAL_LIVE_WORKER", "1");
            if diagnostic::patch::enabled() {
                cmd.env("SHOAL_LIVE_PATCH", "1");
            }
            // The yabridge chainloader requires PATH even when installed in
            // XDG_DATA_HOME. Keep the worker's private HOME and clean environment.
            cmd.env("PATH", "/usr/bin:/bin");
            if let Some(data) = std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .or_else(|| {
                    std::env::var_os("HOME")
                        .map(PathBuf::from)
                        .filter(|p| p.is_absolute())
                        .map(|p| p.join(".local/share"))
                })
            {
                cmd.env("XDG_DATA_HOME", data);
            }
            // Some VST3 toolkits cache the X connection at component initialization.
            // Waiting for the GUI's editor handshake leaves those views blank.
            if let Ok(display) = std::env::var("DISPLAY")
                && let Some(local) = display.strip_prefix(':')
                && !local.is_empty()
                && local.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            {
                cmd.env("DISPLAY", display);
                if let Some(auth) = std::env::var_os("XAUTHORITY") {
                    cmd.env("XAUTHORITY", auth);
                }
            }
            if desktop(&m.remote) {
                cmd.env_remove("PIPEWIRE_CONFIG_DIR")
                    .env("SHOAL_LIVE_SOCKET", &m.remote);
            }
        }
        #[cfg(feature = "service-qa")]
        for var in [
            "SHOAL_EARLY_EXIT",
            "SHOAL_STALE",
            "SHOAL_REORDER",
            "SHOAL_PARTIAL",
        ] {
            if std::env::var_os(var).is_some() {
                cmd.env(var, "1");
            }
        }
        for (out, p) in session::racks::ports(&d.plan) {
            let name = p.machine_name();
            if let Some(m) = &d.plan.midi
                && d.plan.is_midi(p)
            {
                cmd.arg(if out { "midi-out" } else { "midi-in" })
                    .arg(name)
                    .arg(format!("{},{},{}", m.listen, m.send, m.transpose));
            } else {
                cmd.arg(if out { "out" } else { "in" })
                    .arg(name)
                    .arg(p.channel.as_deref().unwrap_or(""));
            }
        }
        let now = Instant::now();
        Ok(Self {
            #[cfg(feature = "private-d5")]
            native: diag
                .then(|| diagnostic::Link::setup(&mut cmd))
                .transpose()?,
            child: cmd.spawn().map_err(|e| format!("Muted worker · {e}"))?,
            channel: control,
            generation,
            server: m.view.generation,
            name: key,
            launch,
            started: now,
            control: now,
            progress: now,
            messages: 0,
            beats: 0,
            node: None,
            checked: None,
            running: false,
            binding: None,
            adjustment: None,
            superseded: 0,
            buffer: [0; 64],
            used: 0,
        })
    }
    fn read(&mut self) -> Result<()> {
        for _ in 0..32 {
            match self.channel.read(&mut self.buffer[self.used..]) {
                Ok(0) => return Err("Worker channel closed".into()),
                Ok(n) => self.used += n,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e.to_string()),
            }
            if self.used < 64 {
                continue;
            }
            self.used = 0;
            let mut parts = std::str::from_utf8(&self.buffer)
                .map_err(|e| e.to_string())?
                .trim_end_matches('\0')
                .split_whitespace();
            if parts.next() != Some(&self.launch) {
                return Err("Stale worker acknowledgement".into());
            }
            let mut number = || {
                parts
                    .next()
                    .and_then(|v| v.parse::<u32>().ok())
                    .ok_or("Malformed heartbeat")
            };
            let id = number()?;
            let beats = number()?;
            if self.node.is_some_and(|old| old != id) {
                return Err("Worker changed node".into());
            }
            self.node = (id != u32::MAX).then_some(id);
            self.control = Instant::now();
            self.messages += 1;
            if beats != self.beats {
                self.progress = self.control;
                self.beats = beats
            }
        }
        Ok(())
    }
    fn poll(&mut self, view: &View, d: &Definition) -> Result<()> {
        if let Some(status) = self.child.try_wait().map_err(|e| e.to_string())? {
            #[cfg(feature = "private-d5")]
            if self.native.is_some() {
                let reason = match status.code() {
                    Some(8) => "control or preparation fault",
                    Some(20) => "invalid frame count",
                    Some(21) => "unsupported clock rate",
                    Some(22) => "invalid borrowed buffer",
                    Some(23) => "output publication failed",
                    Some(24) => "position discontinuity on the same clock",
                    Some(28) => "clock domain changed with a position discontinuity",
                    Some(25) => "missing required input",
                    Some(26) => "missing required output",
                    Some(27) => "renderer or plugin fault",
                    Some(29) => "non-finite output",
                    Some(30) => "extreme output · float power overflow",
                    _ => "worker lost",
                };
                return Err(format!("Native worker · {reason} · {status}"));
            }
            return Err(format!("Worker terminated · {status}"));
        }
        self.read()?;
        let heartbeat_missing = self.control.elapsed() > CONTROL;
        if heartbeat_missing {
            #[cfg(feature = "private-d5")]
            let loading = self.native.as_ref().is_some_and(|link| link.loading());
            #[cfg(not(feature = "private-d5"))]
            let loading = false;
            if !loading {
                #[cfg(feature = "private-d5")]
                if let Some(link) = &self.native {
                    return Err(link.watchdog("Control watchdog"));
                }
                return Err("Control watchdog".into());
            }
        }
        if self.binding.is_none() && self.started.elapsed() > LAUNCH {
            return Err("Incomplete binding".into());
        }
        if !matches!(view.phase, Phase::Live) {
            if self.binding.is_some() && matches!(view.phase, Phase::Incomplete(_)) {
                return Err("Incomplete topology".into());
            }
            return Ok(());
        }
        if self.checked != Some(view.revision) {
            self.verify(view, d)?;
        }
        if !self.running {
            self.progress = Instant::now();
        // The callback counter travels in that same heartbeat. A fresh
        // heartbeat with stalled audio still fails during plugin loading.
        } else if !heartbeat_missing && self.progress.elapsed() > CALLBACK {
            return Err(CALLBACK_FAULT.into());
        }
        Ok(())
    }
    // Check synchronized changes, not the same graph on every heartbeat.
    fn verify(&mut self, view: &View, d: &Definition) -> Result<()> {
        let g = view.graph.as_deref().ok_or("Missing graph")?;
        let hits = named(g, &self.name);
        if hits.len() > 1 {
            return Err("Rack name collision".into());
        }
        let Some(node) = self.node else { return Ok(()) };
        if hits.is_empty() && self.binding.is_none() {
            return Ok(());
        }
        let (binding, running) = inspect(g, &hits, node, &self.launch, d)?;
        #[cfg(feature = "private-d5")]
        if running
            && !self.running
            && let Some(link) = &mut self.native
        {
            link.resume();
        }
        self.running = running;
        if self.binding.as_ref().is_some_and(|b| b != &binding) {
            return Err("Binding incarnation changed".into());
        }
        self.binding = Some(binding);
        self.checked = Some(view.revision);
        Ok(())
    }
}

impl Manager {
    pub(super) fn muted_edit(&mut self, msg: &Message) -> Result<String> {
        if matches!(msg.op.as_str(), "rack-create" | "rack-edit" | "rack-remove") {
            return self.configure(msg);
        }
        let id = msg
            .argument
            .as_ref()
            .map(|v| serde_json::from_value::<Id>(json!(v)).map_err(|e| e.to_string()))
            .transpose()?;
        let sup = self.muted.as_ref().unwrap();
        let pid = sup.pid;
        if self.verified != pid || self.view.generation != self.connected {
            return Err("Fixture generation changed".into());
        }
        sup.verified_socket(&self.remote)?;
        let graph = self.view.graph.as_deref().ok_or("No graph")?;
        let session = &self.editor.base;
        let mut requested = vec![];
        let mut isolated = vec![];
        let automatic = sup.production() && id.is_none();
        for d in session
            .racks
            .iter()
            .flatten()
            .filter(|d| id.is_none_or(|id| d.plan.id == id))
        {
            let key = d.plan.id;
            if msg.op == "rack-stop" {
                let w = sup.workers.get(&key).ok_or("Worker not running")?;
                if !msg.release
                    && w.binding.as_ref().is_none_or(|b| {
                        graph
                            .wires
                            .iter()
                            .any(|l| l.from.0 == b.node || l.to.0 == b.node)
                    })
                {
                    return Err("External links will disappear · review and pass --release".into());
                }
                let sup = self.muted.as_mut().unwrap();
                sup.set_hold(&self.editor, key, true)?;
                #[cfg(feature = "private-d5")]
                if sup.diagnostic
                    && let Some(w) = sup.workers.get_mut(&key)
                {
                    // Explicit clean stop lets the main loop retire instances.
                    // Watchdog and authority failures still force immediate reap.
                    let _ = w.channel.shutdown(std::net::Shutdown::Write);
                    let start = Instant::now();
                    while start.elapsed() < Duration::from_millis(100)
                        && matches!(w.child.try_wait(), Ok(None))
                    {
                        std::thread::sleep(Duration::from_millis(1));
                    }
                }
                sup.workers.remove(&key);
                return Ok("Stopped and reaped".into());
            }
            if d.plan.portless() {
                if id.is_some() {
                    return Err("Add a port before starting this rack".into());
                }
                continue;
            }
            if sup.workers.contains_key(&key) {
                if id.is_some() {
                    return Err("Stop before restarting".into());
                }
                continue;
            }
            if (sup.held.contains(&key) || sup.failures.contains_key(&key)) && id.is_none() {
                continue;
            }
            if !named(graph, &name(&session.uuid, key)).is_empty() {
                if automatic {
                    isolated.push((
                        key,
                        "Occupied rack identity · check existing node before restarting rack"
                            .into(),
                    ));
                    continue;
                }
                return Err("Occupied rack identity".into());
            }
            requested.push(d)
        }
        if id.is_some() && requested.is_empty() {
            return Err("Unknown rack".into());
        }
        if sup.routing {
            // The shared planner evaluates combined live paths per route.
            // Unrelated safe intent remains eligible during a conflict.
            self.preflight(session)?;
        } else {
            self.check_model(session)?;
        }
        if sup.routing && !self.active && msg.op != "activate" {
            return Err("Activate before explicit restart".into());
        }
        let mut children = vec![];
        for d in requested {
            let generation = sup.next + children.len() as u64 + 1;
            match Worker::spawn(self, d, generation, pid) {
                Ok(w) => {
                    // Only an explicit single-rack retry can clear a saved
                    // offline failure. No offline helper is launched here.
                    #[cfg(feature = "production")]
                    if sup.production()
                        && msg.op == "rack-restart"
                        && id == Some(d.plan.id)
                        && let Some(c) = session
                            .chains
                            .iter()
                            .flatten()
                            .find(|c| c.rack == d.plan.id)
                    {
                        self.studio.as_mut().unwrap().retry_live(c, &d.plan)?;
                    }
                    children.push((d.plan.id, w))
                }
                Err(e) if automatic => isolated.push((d.plan.id, e)),
                Err(e) => return Err(e),
            }
        }
        if sup.routing && !self.active {
            if !self.editor.interrupted()? {
                self.editor.running(true)?;
            }
            self.active = true;
        }
        let sup = self.muted.as_mut().unwrap();
        for (key, reason) in isolated {
            sup.failures.insert(key, reason);
        }
        let count = children.len();
        for (key, w) in children {
            sup.next = w.generation;
            sup.set_hold(&self.editor, key, false)?;
            sup.failures.remove(&key);
            sup.workers.insert(key, w);
        }
        Ok(format!(
            "Started {count} supervised children · inspect binding status"
        ))
    }
}

fn inspect(
    g: &Graph,
    hits: &[usize],
    node: u32,
    launch: &String,
    d: &Definition,
) -> Result<(Binding, bool)> {
    let c = &g.cards[*hits.first().ok_or("Rack disappeared")?];
    let Facts::Node {
        class,
        stream,
        state,
        ..
    } = &c.node.record.facts
    else {
        unreachable!()
    };
    if node != c.node.key.id
        || class.as_deref() != Some("Filter")
        || stream.as_ref() != Some(launch)
    {
        return Err("Worker identity mismatch".into());
    }
    let running = match state.as_deref() {
        Some("running") => true,
        Some("idle" | "suspended") => false,
        _ => return Err("Invalid worker node state".into()),
    };
    let mut binding = Binding {
        node: c.node.key,
        serial: c.node.record.serial.ok_or("Missing node serial")?,
        ports: vec![],
    };
    for (dir, items, ports) in [
        (
            Direction::Input,
            &c.inputs,
            d.plan.external(false).collect::<Vec<_>>(),
        ),
        (
            Direction::Output,
            &c.outputs,
            d.plan.external(true).collect::<Vec<_>>(),
        ),
    ] {
        if items.len() != ports.len() {
            return Err("Incomplete rack boundary".into());
        }
        for (number, p) in ports.into_iter().enumerate() {
            let pin = items
                .iter()
                .find(|x| {
                    matches!(&x.record.facts,
                        Facts::Port{local_id:Some(i),..} if *i==number as u32
                    )
                })
                .ok_or("Missing port index")?;
            let Facts::Port {
                node: Some(n),
                direction,
                media: Some(media),
                format: Some(f),
                channel,
                name: Some(key),
                ..
            } = &pin.record.facts
            else {
                return Err("Incomplete rack port".into());
            };
            if *n != node
                || *direction != dir
                || if d.plan.is_midi(p) {
                    *media != Media::Midi || f != "8 bit raw midi"
                } else {
                    *media != Media::Audio || f != "32 bit float mono audio"
                }
                || channel != &p.channel
                || key != &p.machine_name()
            {
                return Err("Port declaration mismatch".into());
            }
            binding.ports.push((
                p.id,
                pin.key,
                pin.record.serial.ok_or("Missing port serial")?,
            ));
        }
    }

    Ok((binding, running))
}

// Capture only already verified launches. Recheck every declared port and
// incarnation against the dispatcher snapshot before each factory call.
#[derive(Default)]
pub(super) struct Proofs(HashMap<Id, (String, Binding)>);
impl Proofs {
    pub fn index<'a>(&self, s: &Session, g: &'a Graph) -> session::resolve::Index<'a> {
        let mut index = session::resolve::Index::new(g);
        for d in s.racks.iter().flatten() {
            let id = d.plan.id;
            if let Some((launch, expected)) = self.0.get(&id) {
                let hits = named(g, &name(&s.uuid, id));
                if let [i] = hits.as_slice()
                    && let Ok((actual, _)) = inspect(g, &hits, expected.node.id, launch, d)
                    && &actual == expected
                {
                    index.bind(id, &g.cards[*i]);
                }
            }
        }
        index
    }
}
impl Manager {
    pub(super) fn fixture_routing(&self) -> bool {
        self.muted.as_ref().is_some_and(|s| s.routing)
    }
    pub(super) fn proofs(&self) -> Proofs {
        self.proofs_inner(false)
    }
    #[cfg(feature = "private-d5")]
    fn proofs_for_check(&self) -> Proofs {
        self.proofs_inner(true)
    }
    fn proofs_inner(&self, _include_starting: bool) -> Proofs {
        let mut proofs = Proofs::default();
        if let Some(s) = &self.muted
            && s.routing
        {
            for (&id, w) in &s.workers {
                #[cfg(feature = "private-d5")]
                if !_include_starting && w.native.as_ref().is_some_and(|l| !l.ready()) {
                    continue;
                }
                if let Some(b) = &w.binding {
                    proofs.0.insert(id, (w.launch.clone(), b.clone()));
                }
            }
        }
        proofs
    }
    pub(super) fn planned(&self, s: &Session, g: &Graph) -> Vec<Row> {
        if self.fixture_routing() {
            plan::indexed(s, g, &self.owned, &self.proofs().index(s, g), true)
        } else {
            plan::rows(s, g, &self.owned)
        }
    }
}

impl Manager {
    fn configure(&mut self, msg: &Message) -> Result<String> {
        let sup = self.muted.as_ref().unwrap();
        if !sup.routing || self.verified != sup.pid || self.view.generation != self.connected {
            return Err("Require verified private edit manager".into());
        }
        sup.verified_socket(&self.remote)?;
        let arg = msg.argument.as_deref().ok_or("Missing definition")?;
        let undo = msg.op == "rack-edit" && arg.starts_with("undo:");
        let (id, d) = if undo {
            (
                serde_json::from_value(json!(&arg[5..])).map_err(|_| "Expected undo rack UUID")?,
                None,
            )
        } else if msg.op == "rack-remove" {
            (
                serde_json::from_value(json!(arg)).map_err(|_| "Expected rack UUID")?,
                None,
            )
        } else {
            let d: Definition = serde_json::from_str(arg).map_err(|e| e.to_string())?;
            (d.plan.id, Some(d))
        };
        let base = &self.editor.base;
        if sup.workers.get(&id).is_some_and(|w| w.adjustment.is_some()) {
            return Err("Cancel or save the temporary target first".into());
        }
        #[cfg(feature = "production")]
        if sup.production() && (sup.recovery.pending(id) || sup.patch_owner(id).is_some()) {
            return Err("Resolve pending native patch recovery before editing ports".into());
        }
        #[cfg(feature = "production")]
        if sup
            .live_gate
            .as_ref()
            .is_some_and(|g| g.replacing.contains_key(&id))
        {
            return Err("Wait for this rack to finish restarting".into());
        }
        let (draft, disruptive) = if undo {
            #[cfg(feature = "production")]
            {
                sup.port_inverse(id)?.apply(base)?
            }
            #[cfg(not(feature = "production"))]
            {
                return Err("Requires live studio".into());
            }
        } else {
            session::racks::configure(base, id, d, msg.op == "rack-create")?
        };
        #[cfg(feature = "production")]
        let inverse = if sup.production() && msg.op == "rack-edit" && draft != *base {
            session::racks::ports::Inverse::capture(base, id)
        } else {
            None
        };
        #[cfg(feature = "production")]
        if sup.production()
            && let Some(c) = draft.chains.iter().flatten().find(|c| c.rack == id)
            && let Some(r) = draft.racks.iter().flatten().find(|d| d.plan.id == id)
        {
            self.studio
                .as_ref()
                .ok_or("Missing studio")?
                .validate_native(c, &r.plan)?;
        }
        let g = self.view.graph.as_deref().ok_or("No snapshot")?;
        let named_now = !named(g, &name(&base.uuid, id)).is_empty();
        let replacing = disruptive
            && sup.production()
            && msg.op == "rack-edit"
            && msg.release
            && sup.workers.get(&id).is_some_and(|w| w.binding.is_some());
        if replacing && let Some(binding) = sup.workers.get(&id).and_then(|w| w.binding.as_ref()) {
            let old = base
                .racks
                .iter()
                .flatten()
                .find(|d| d.plan.id == id)
                .ok_or("Rack removed")?;
            let next = draft
                .racks
                .iter()
                .flatten()
                .find(|d| d.plan.id == id)
                .ok_or("Rack removed")?;
            session::racks::check_removed_links(&old.plan, &next.plan, &binding.ports, g)?;
        }
        if !replacing && disruptive && (sup.workers.contains_key(&id) || named_now) {
            return Err("Stop the rack and verify the old ports have disappeared first".into());
        }
        if !disruptive
            && (sup.workers.contains_key(&id) || named_now)
            && self
                .proofs()
                .index(base, g)
                .unique(&session::Selector::Rack { id })
                .is_err()
        {
            return Err("Wait for a verified binding".into());
        }
        self.preflight(&draft)?;
        if msg.op == "rack-edit" {
            let risks = session::resolve::rack_feedback(&draft, g, &self.proofs().index(base, g));
            if !risks.is_empty() {
                return Err(risks.join(" / "));
            }
        }
        if let Err(e) = self.editor.stage(&draft) {
            self.active = false;
            self.fault = Some(e.clone());
            return Err(e);
        }
        #[cfg(feature = "production")]
        if let Some(inverse) = inverse {
            let gate = self.muted.as_mut().unwrap().live_gate.as_mut().unwrap();
            if replacing
                && draft
                    .racks
                    .iter()
                    .flatten()
                    .any(|d| d.plan.id == id && !d.plan.portless())
            {
                gate.replacing.insert(id, inverse);
            } else {
                gate.undo = Some((id, inverse));
            }
        }
        if replacing {
            self.muted.as_mut().unwrap().workers.remove(&id);
            self.dirty = true;
        }
        if msg.op == "rack-remove" {
            let sup = self.muted.as_mut().unwrap();
            sup.held.remove(&id);
            sup.failures.remove(&id);
            if let Err(e) = sup.save_holds(&self.editor) {
                self.active = false;
                self.fault = Some(e.clone());
                return Err(e);
            }
        }
        Ok("Rack configuration saved".into())
    }
}

impl Manager {
    // Only the explicit D5 path can dispatch a plan. A verified worker
    // can own a temporary target, so retirement also drops its lease.
    pub(super) fn muted_parameter(&mut self, msg: &Message, reply: &Reply) -> Result<String> {
        let sup = self.muted.as_ref().unwrap();
        if !sup.routing || self.verified != sup.pid || self.view.generation != self.connected {
            return Err("Require verified private edit manager".into());
        }
        sup.verified_socket(&self.remote)?;
        let arg = msg.argument.as_deref().ok_or("Missing parameter")?;
        if msg.op == "rack-cancel" {
            let id: Id = serde_json::from_value(json!(arg)).map_err(|_| "Expected rack UUID")?;
            let w = self
                .muted
                .as_mut()
                .unwrap()
                .workers
                .get_mut(&id)
                .ok_or("Worker unavailable")?;
            w.adjustment.take().ok_or("No temporary target")?;
            return Ok("Temporary target cancelled".into());
        }
        let change = Change::parse(arg)?;
        let id = change.address.rack;
        let temporary = msg.op == "rack-adjust";
        let base = &self.editor.base;
        let index = base
            .racks
            .iter()
            .flatten()
            .position(|d| d.plan.id == id)
            .ok_or("Unknown rack")?;
        let held = sup.workers.get(&id).and_then(|w| w.adjustment.as_ref());
        if temporary {
            let mut plan = base.racks.as_ref().unwrap()[index].plan.clone();
            change.apply(&mut plan, true, held)?;
            self.validate_paths(base, id, PathEdit::Temporary)?;
            if change.continuation.is_none()
                && sup
                    .workers
                    .values()
                    .filter(|w| w.adjustment.is_some())
                    .count()
                    >= MAX_LEASES
            {
                return Err("Temporary target limit reached".into());
            }
            let w = self.muted.as_mut().unwrap().workers.get_mut(&id).unwrap();
            w.superseded += change.values.len() as u64 - 1;
            let mut lease = Lease::new(&change, reply);
            lease.ticket = msg.expect.clone().unwrap();
            w.adjustment = Some(lease);
            return Ok("Temporary target held for up to 30 seconds".into());
        }
        let mut draft = base.clone();
        change.apply(&mut draft.racks.as_mut().unwrap()[index].plan, false, held)?;
        self.validate_paths(&draft, id, PathEdit::Mixer)?;
        let changed = self.publish_plan(&draft)?;
        if let Some(w) = self.muted.as_mut().unwrap().workers.get_mut(&id) {
            w.adjustment = None;
        }
        Ok(if changed {
            if self.muted.as_ref().is_some_and(|s| s.diagnostic) {
                "Target saved · check native acknowledgement"
            } else {
                "Target saved · audio application unavailable"
            }
        } else {
            "Unchanged · temporary target cleared"
        }
        .into())
    }

    pub(super) fn validate_paths(&self, draft: &Session, id: Id, edit: PathEdit) -> Result<()> {
        let sup = self.muted.as_ref().unwrap();
        let base = &self.editor.base;
        let g = self.view.graph.as_deref().ok_or("Missing graph")?;
        let index = self.proofs().index(base, g);
        let running = sup.workers.get(&id);
        if let Some(w) = running {
            index
                .unique(&session::Selector::Rack { id })
                .map_err(|_| "Wait for a verified binding")?;
            // Change::apply checks the ticket and addresses before a trim refresh.
            if !matches!(edit, PathEdit::Temporary | PathEdit::Mixer) && w.adjustment.is_some() {
                return Err("Temporary target already held".into());
            }
        } else {
            if !named(g, &name(&base.uuid, id)).is_empty() {
                return Err("Wait for the previous rack node to disappear".into());
            }
            if !edit.allowed_stopped(
                sup.production(),
                sup.held.contains(&id),
                sup.failures.contains_key(&id),
                base.racks != draft.racks,
            ) {
                return Err("Restart the rack before making this change".into());
            }
        }
        if matches!(edit, PathEdit::Temporary) {
            // set_target validates existing scalar slots only. Neither the
            // compiled topology nor the committed canvas changes for a lease.
            self.check_canvas(base)?;
        } else {
            self.preflight(draft)?;
        }
        let risks = session::resolve::rack_feedback(draft, g, &index);
        if !risks.is_empty() {
            return Err(risks.join(" / "));
        }

        Ok(())
    }
    pub(super) fn verify_fixture(&self) -> Result<()> {
        let sup = self.muted.as_ref().ok_or("Require private fixture")?;
        if !sup.routing
            || !self.live()
            || self.verified != sup.pid
            || self.view.generation != self.connected
            || self.fault.is_some()
        {
            return Err("Require verified private edit manager".into());
        }
        sup.verified_socket(&self.remote).map(drop)
    }
    pub(super) fn map_draft(&self, edit: &session::racks::MapEdit) -> Result<Session> {
        self.verify_fixture()?;
        let mut draft = self.editor.base.clone();
        let d = draft
            .racks
            .iter_mut()
            .flatten()
            .find(|d| d.plan.id == edit.rack)
            .ok_or("Unknown rack")?;
        d.plan = edit.propose(&d.plan)?;
        self.validate_paths(&draft, edit.rack, PathEdit::Structure)?;
        Ok(draft)
    }
    pub(super) fn map_edit(&mut self, msg: &Message) -> Result<String> {
        let edit = serde_json::from_str(msg.argument.as_deref().ok_or("Missing map")?)
            .map_err(|e| e.to_string())?;
        let Some((token, review)) = &self.muted.as_ref().unwrap().map_review else {
            return Err("Review map first".into());
        };
        if Some(token) != msg.expect.as_ref() || review != &edit {
            return Err("Map changed · review again".into());
        }
        let draft = self.map_draft(&edit)?;
        self.publish_plan(&draft)?;
        Ok(if self.muted.as_ref().is_some_and(|s| s.diagnostic) {
            "Output map saved · check native acknowledgement"
        } else {
            "Output map saved · audio application unavailable"
        }
        .into())
    }
}

#[cfg(feature = "service-qa")]
impl Supervisor {
    pub(super) fn offline_source(&self, id: Id) -> Option<(u64, Option<&Lease>)> {
        let w = self.workers.get(&id)?;
        w.binding.as_ref()?;
        Some((w.generation, w.adjustment.as_ref()))
    }
}

#[cfg(all(test, feature = "studio"))]
#[test]
fn held_rack_accepts_saved_processor_edits_only() {
    for failed in [false, true] {
        assert!(PathEdit::SavedProcessor.allowed_stopped(true, true, failed, false));
        assert!(!PathEdit::SavedProcessor.allowed_stopped(true, true, failed, true));
        assert!(!PathEdit::SavedProcessor.allowed_stopped(false, true, failed, false));
        for edit in [PathEdit::Structure, PathEdit::Temporary, PathEdit::Mixer] {
            assert!(!edit.allowed_stopped(true, true, failed, false));
        }
    }
    assert!(!PathEdit::SavedProcessor.allowed_stopped(true, false, true, false));
    assert!(!PathEdit::Temporary.allowed_stopped(true, false, false, false));
    assert!(PathEdit::Structure.allowed_stopped(true, false, false, false));
}

#[cfg(feature = "production")]
impl Supervisor {
    pub(super) fn check_external(&self, g: &Graph, owned: &HashSet<Token>) -> Result<()> {
        for b in self.workers.values().filter_map(|w| w.binding.as_ref()) {
            if let Some(w) = g
                .wires
                .iter()
                .find(|w| (w.from.0 == b.node || w.to.0 == b.node) && !owned.contains(&w.link.key))
            {
                return Err(format!(
                    "External link #{} uses a rack that would close. Save or disconnect that link before switching.",
                    w.link.key.id
                ));
            }
        }
        Ok(())
    }
    pub(super) fn prepared(&self) -> Result<bool> {
        if let Some(e) = self.failures.values().next() {
            return Err(e.clone());
        }
        Ok(self.workers.values().all(|w| {
            w.binding.is_some()
                && w.native
                    .as_ref()
                    .is_some_and(|n| n.sent > 0 && n.feedback["received"] == n.sent)
        }))
    }
}

#[cfg(feature = "production")]
impl Supervisor {
    pub(super) fn port_inverse(&self, id: Id) -> Result<&session::racks::ports::Inverse> {
        self.live_gate
            .as_ref()
            .and_then(|g| g.undo.as_ref())
            .filter(|(k, _)| *k == id)
            .map(|(_, inverse)| inverse)
            .ok_or_else(|| "No matching port edit".into())
    }
}
