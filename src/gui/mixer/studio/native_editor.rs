//! Floating editors belong to the application, independent of navigation. Edits use revision-checked studio transactions.
use super::*;
use shoal::plugins::{Descriptor, RN, patch_timing};
use std::{
    collections::BTreeMap,
    io::ErrorKind,
    os::{fd::OwnedFd, unix::net::UnixDatagram},
    process::{Child, Stdio},
};

#[derive(Default)]
pub(in crate::gui) struct Windows {
    open: std::collections::VecDeque<(KeyId, Editor)>,
    errors: BTreeMap<(KeyId, KeyId), String>,
    levels: Option<Levels>,
    closing: bool,
}

struct Editor {
    operation: u64,
    handoff: Option<Instant>,
    closing: bool,
    generation: Option<u64>,
    scale: f32,
    child: Child,
    worker: Option<u32>,
    capturing: Option<Instant>,
    live_program: Option<u64>,
    snapshot: Option<shoal::plugins::Snapshot>,
    saving: Option<(shoal::plugins::Snapshot, Instant)>,
    buffer: Vec<u8>,
    socket: UnixDatagram,
    id: KeyId,
    plugin: Descriptor,
    service: Value,
    seen: BTreeMap<usize, f32>,
    queued: BTreeMap<usize, f32>,
    waiting: Option<(usize, f32, Instant)>,
    last_change: Instant,
    heartbeat: Instant,
    ready: bool,
    exited: bool,
    rejected: Option<usize>,
    unsaved: Option<String>,
    refusal: Option<String>,
}

impl Drop for Editor {
    fn drop(&mut self) {
        let _ = self.socket.send(b"close");
        // Keep plugin cleanup off the GUI thread, including wedged UIs.
        if !self.exited {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

// Keep the action in one Inspector row through opening, saves and closure.
fn editor_action(
    ui: &mut Ui,
    show: Option<bool>,
    enabled: bool,
    status: &str,
    color: Color32,
) -> (Option<Response>, Response) {
    ui.horizontal(|ui| {
        let show = show.map(|ready| {
            ui.add_enabled(ready, Button::new("Show"))
                .on_hover_text("Raise native editor")
        });
        let label = if show.is_some() && ui.available_width() < 160. {
            "Close"
        } else if show.is_some() {
            "Close native editor"
        } else {
            "Open native editor…"
        };
        let button = ui.add_enabled(enabled, Button::new(label).truncate());
        if !status.is_empty() {
            ui.add(Label::new(RichText::new(status).color(color)).truncate())
                .on_hover_text(status);
        }
        (show, button)
    })
    .inner
}

impl Windows {
    pub(in crate::gui) fn before_close(&mut self, ctx: &Context) {
        if self.is_open() && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.closing = true;
            for (_, editor) in &mut self.open {
                editor.close();
            }
        }
    }
    pub(in crate::gui) fn is_open(&self) -> bool {
        !self.open.is_empty()
    }
    pub(super) fn in_rack(&self, rack: KeyId) -> bool {
        self.open.iter().any(|(r, _)| *r == rack)
    }
    pub(in crate::gui) fn graph_busy(&self, rack: KeyId) -> bool {
        self.open.iter().any(|(r, e)| {
            *r == rack && (e.syncing() || e.waiting.is_some() || !e.queued.is_empty())
        })
    }
    pub(super) fn syncing(&self, id: KeyId) -> bool {
        self.open.iter().any(|(_, e)| e.id == id && e.syncing())
    }
    pub(super) fn pending(&self, id: KeyId, index: usize) -> bool {
        self.open.iter().any(|(_, e)| {
            e.id == id
                && (e.queued.contains_key(&index) || e.waiting.is_some_and(|(i, _, _)| i == index))
        })
    }
    pub(super) fn button(
        &mut self,
        ui: &mut Ui,
        p: &mut Patchbay,
        state: &State,
        t: &Instance,
        (rack, levels): (KeyId, &Levels),
        ready: bool,
    ) {
        let key = (rack, t.id);
        self.errors.retain(|(r, id), _| {
            state
                .doc
                .chains
                .iter()
                .flatten()
                .any(|c| c.rack == *r && c.processors.iter().any(|t| t.id == *id))
        });
        if let Some(error) = self.errors.get(&key)
            && ui
                .horizontal_wrapped(|ui| {
                    ui.colored_label(GOLD, error);
                    ui.small_button("Dismiss").clicked()
                })
                .inner
        {
            self.errors.remove(&key);
        }
        if let Some((_, e)) = self.open.iter_mut().find(|(r, e)| (*r, e.id) == key) {
            if let Some(reason) = &e.unsaved {
                ui.colored_label(GOLD, reason);
            }
            if let Some(i) = e.rejected {
                ui.colored_label(
                    GOLD,
                    format!(
                        "{} · outside the supported range. Kept the last valid value.",
                        e.plugin.ports[i].name
                    ),
                );
            }
            let saving = e.exited
                || e.snapshot.is_some()
                || e.saving.is_some()
                || e.waiting.is_some()
                || !e.queued.is_empty();
            let (text, color) = if e.handoff.is_some() {
                ("Reopening…", GOLD)
            } else if e.unsaved.is_some() {
                ("Unsaved", GOLD)
            } else if e.syncing() {
                ("Syncing patch…", GOLD)
            } else if saving {
                ("Saving…", GOLD)
            } else if e.ready {
                ("", DIM)
            } else {
                ("Opening…", DIM)
            };
            let help = if e.syncing() {
                "Parameter editing paused until patch synchronisation completes."
            } else if e.plugin.label == RN {
                "Editor statistics use a private copy. See Shoal meters for live audio."
            } else if e.worker.is_some() {
                "Live rack instance. Changes save after each adjustment."
            } else {
                "Changes save after each adjustment."
            };
            let (show, close) =
                editor_action(ui, Some(e.ready && !e.exited), !e.exited, text, color);
            if let Some(show) = show
                && p.clicked(show, "show_native")
            {
                let _ = e.socket.send(b"raise");
            }
            if p.clicked(close.on_hover_text(help), "close_native") {
                e.close();
            }
            return;
        }
        if p.clicked(
            editor_action(ui, None, ready && !self.closing, "", DIM)
                .1
                .on_hover_text("Changes save after each adjustment."),
            "open_native",
        ) {
            match Editor::open(state, t, ui.ctx().pixels_per_point()) {
                Ok(editor) => {
                    self.open.push_back((rack, editor));
                    self.levels.get_or_insert_with(|| levels.clone());
                    self.errors.remove(&key);
                }
                Err(e) => {
                    self.errors.insert(key, e);
                }
            }
            ui.ctx().request_repaint();
        }
    }
}

impl Windows {
    pub(in crate::gui) fn poll(
        &mut self,
        ctx: &Context,
        p: &mut Patchbay,
        current: bool,
        available: bool,
    ) {
        let Some(state) = p
            .managed
            .as_ref()
            .and_then(|a| a.state.clone())
            .filter(|_| current && p.enabled)
        else {
            if self.closing {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            *self = Self::default();
            return;
        };
        ctx.request_repaint_after(Duration::from_millis(33));
        // All sockets keep draining while a request is in flight. Rotate
        // the writer behind its peers so long gestures cannot starve them.
        // A successful reply can precede its canvas revision. Do not
        // submit another editor against that stale token.
        let available = available
            && !self
                .open
                .iter()
                .any(|(_, e)| e.waiting.is_some() || e.saving.is_some());
        let mut writer = None;
        for _ in 0..self.open.len() {
            let (rack, mut e) = self.open.pop_front().unwrap();
            let key = (rack, e.id);
            if !state
                .doc
                .chains
                .iter()
                .flatten()
                .any(|c| c.rack == rack && c.processors.iter().any(|t| t.id == e.id))
            {
                self.errors.remove(&key);
                continue;
            }
            let shown = if !e.plugin.modern()
                && let Some(slot) = &self.levels
            {
                Panel::levels(slot, &state, rack)
            } else {
                Value::Null
            };
            let old = e.operation;
            let result = e.poll(&state, p, rack, available, &shown);
            if let Some(reason) = result
                .as_ref()
                .err()
                .cloned()
                .or_else(|| e.refusal.take())
                .or_else(|| {
                    matches!(result, Ok(false))
                        .then(|| e.unsaved.take())
                        .flatten()
                })
            {
                p.warn(ctx, format!("{} · {reason}", e.plugin.name));
                self.errors.insert(key, reason);
            }
            if matches!(result, Ok(true)) {
                if old != e.operation {
                    writer = Some((rack, e));
                } else {
                    self.open.push_back((rack, e));
                }
            }
        }
        if let Some(window) = writer {
            self.open.push_back(window);
        }
        if self.open.is_empty() {
            self.levels = None;
            if std::mem::take(&mut self.closing) {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }
}

impl Editor {
    fn close(&mut self) {
        self.closing = true;
        let _ = self.socket.send(b"close");
    }
    fn syncing(&self) -> bool {
        self.handoff.is_some()
            || self.live_program.is_some()
            || self.capturing.is_some()
            || self.snapshot.is_some()
            || self.saving.is_some()
            || self.unsaved.is_some()
    }

    fn open(s: &State, t: &Instance, scale: f32) -> Result<Self, String> {
        let path = catalog::path(s, t)?;
        let (socket, remote) = UnixDatagram::pair().map_err(|e| e.to_string())?;
        socket.set_nonblocking(true).map_err(|e| e.to_string())?;
        let worker = worker(s, t);
        let initial = if t.plugin.modern() {
            let copy = t.processing_copy();
            serde_json::to_vec(&(copy, worker))
        } else {
            serde_json::to_vec(&t.controls)
        }
        .map_err(|e| e.to_string())?;
        if initial.len() > shoal::plugins::EDITOR_BYTES {
            return Err("Editor snapshot too large. Generic controls remain available".into());
        }
        if initial.len() > 200000 {
            rustix::net::sockopt::set_socket_send_buffer_size(&socket, initial.len() + 4096)
                .map_err(|e| e.to_string())?;
        }
        socket.send(&initial).map_err(|e| e.to_string())?;
        let child = shoal::plugins::helper_command()
            .map_err(|e| e.to_string())?
            .arg("editor")
            .arg(path)
            .arg(&t.plugin.sha256)
            .arg(&t.plugin.label)
            .arg(scale.to_string())
            .env_remove("SHOAL_D5_CHILD")
            .env_remove("SHOAL_SESSION_FILE")
            .stdin(Stdio::from(OwnedFd::from(remote)))
            .stdout(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut e = Self::connected(s, t, child, socket, worker);
        e.scale = scale;
        Ok(e)
    }
    fn connected(
        s: &State,
        t: &Instance,
        child: Child,
        socket: UnixDatagram,
        worker: Option<u32>,
    ) -> Self {
        let seen = (0..t.plugin.ports.len())
            .filter_map(|i| Some((i, *t.controls.get(&t.plugin.key(i))?)))
            .collect();
        Self {
            operation: 0,
            generation: owner(s, t).and_then(|w| w.generation),
            scale: 1.,
            handoff: None,
            closing: false,
            child,
            worker,
            capturing: None,
            live_program: None,
            snapshot: None,
            saving: None,
            buffer: vec![
                0;
                if t.plugin.modern() {
                    shoal::plugins::EDITOR_BYTES
                } else {
                    1024
                }
            ],
            socket,
            id: t.id,
            plugin: t.plugin.clone(),
            service: s.data["instance"].clone(),
            seen,
            queued: BTreeMap::new(),
            waiting: None,
            last_change: Instant::now(),
            heartbeat: Instant::now(),
            ready: false,
            exited: false,
            rejected: None,
            unsaved: None,
            refusal: None,
        }
    }
    fn poll(
        &mut self,
        s: &State,
        p: &mut Patchbay,
        rack: KeyId,
        available: bool,
        shown: &Value,
    ) -> Result<bool, String> {
        if !p.enabled || self.service != s.data["instance"] {
            return Err("Editing context changed".into());
        }
        let t = s
            .doc
            .chains
            .iter()
            .flatten()
            .find(|c| c.rack == rack)
            .and_then(|c| {
                c.processors
                    .iter()
                    .find(|t| t.id == self.id && t.plugin == self.plugin)
            })
            .ok_or("Processor changed")?;
        if self.worker != worker(s, t) || self.generation != owner(s, t).and_then(|w| w.generation)
        {
            return Err("Rack worker changed. Reopen editor".into());
        }
        if !self.exited {
            let exit = self.child.try_wait().map_err(|e| e.to_string())?;
            let buf = &mut self.buffer;
            for _ in 0..256 {
                let n = match self.socket.recv(buf) {
                    Ok(n) => n,
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(e) => return Err(e.to_string()),
                };
                let msg = &buf[..n];
                if msg == b"handoff" && self.worker.is_some() && t.plugin.format == "VST3" {
                    self.handoff = Some(Instant::now());
                    continue;
                }
                if msg == b"ready" {
                    self.ready = true;
                    self.heartbeat = Instant::now();
                    continue;
                }
                if t.plugin.format == "VST3"
                    && self.worker.is_some()
                    && let Some(n) = msg.strip_prefix(b"live:")
                {
                    self.live_program = Some(
                        std::str::from_utf8(n)
                            .ok()
                            .and_then(|s| s.parse().ok())
                            .ok_or("Invalid live revision")?,
                    );
                    self.capturing = None;
                    self.waiting = None;
                    self.queued.clear();
                    self.snapshot = None;
                    self.saving = None;
                    self.unsaved = None;
                    continue;
                }
                if let Some(text) = msg.strip_prefix(b"!") {
                    return Err(String::from_utf8_lossy(text).into_owned());
                }
                if t.plugin.modern()
                    && (msg == b"syncing" || msg.starts_with(b"@") || msg.starts_with(b"#"))
                {
                    // The complete program supersedes older scalar gestures.
                    // An in-flight save still finishes before the next one.
                    self.waiting = None;
                    self.queued.clear();
                    self.snapshot = None;
                    if msg == b"syncing" {
                        self.capturing = Some(Instant::now());
                        continue;
                    }
                    if let Some(at) = self.capturing.take() {
                        patch_timing(
                            if msg.starts_with(b"#") {
                                "capture-failed"
                            } else {
                                "capture-received"
                            },
                            at,
                        );
                    }
                }
                if t.plugin.modern()
                    && let Some(reason) = msg.strip_prefix(b"#")
                {
                    self.unsaved = Some(String::from_utf8_lossy(reason).into_owned());
                    continue;
                }
                if t.plugin.modern() && (msg == b"closed" || msg.starts_with(b"@")) {
                    if let Some(bytes) = msg.strip_prefix(b"@") {
                        let received = Instant::now();
                        let mut snapshot: shoal::plugins::Snapshot =
                            serde_json::from_slice(bytes).map_err(|_| "Invalid plugin state")?;
                        shoal::plugins::seal_streams(&mut snapshot.state);
                        if let Err(reason) =
                            t.plugin.check_snapshot(&snapshot.controls, &snapshot.state)
                        {
                            patch_timing("validation-rejected", received);
                            self.unsaved = Some(format!("Patch not saved · {reason}"));
                            continue;
                        }
                        patch_timing("validated", received);
                        self.unsaved = None;
                        if p.status.pending
                            || self.saving.is_some()
                            || snapshot.state != t.state
                            || snapshot.controls != t.controls
                        {
                            self.snapshot = Some(snapshot);
                            self.last_change = Instant::now();
                        } else {
                            self.snapshot = None;
                        }
                    }
                    continue;
                }
                // A scalar from an unsaved program must not overwrite the
                // previous saved program. Resume on the next full snapshot.
                if self.capturing.is_some() || self.unsaved.is_some() {
                    continue;
                }
                let (i, x) = control(&self.plugin, msg)?;
                if !self.ready {
                    return Err("Unexpected control during editor startup".into());
                }
                let Some(x) = x else {
                    // Some editors overshoot their declared range during a drag.
                    self.rejected = Some(i);
                    let last = self
                        .queued
                        .get(&i)
                        .copied()
                        .or_else(|| self.waiting.filter(|(j, _, _)| *j == i).map(|(_, v, _)| v))
                        .unwrap_or(t.controls[&t.plugin.key(i)]);
                    if exit.is_none() {
                        self.socket
                            .send(json!([i, last]).to_string().as_bytes())
                            .map_err(|e| e.to_string())?;
                    }
                    continue;
                };
                self.rejected = None;
                self.queued.insert(i, x);
                self.last_change = Instant::now();
            }
            if let Some(status) = exit {
                self.exited = true;
                if !status.success() || !self.ready {
                    return Err(format!("Window exited ({status})"));
                }
            } else if self.heartbeat.elapsed() > Duration::from_secs(5) {
                return Err("Window stopped responding".into());
            }
        }
        let live = &s.data["patches"][rack.to_string()];
        // A live release must detach before the final gesture check. Only
        // reattach to a surviving instance once its new graph is visible.
        if let Some(at) = self.handoff {
            if self.closing {
                return Ok(!self.exited);
            }
            if at.elapsed() > Duration::from_secs(20) {
                return Err("Graph edit unconfirmed. Reopen editor".into());
            }
            if self.exited
                && live.is_null()
                && !p.status.pending
                && s.data["studio"]["waiting_graph"] != rack.to_string()
                && s.data["studio"]["preparing_rack"] != rack.to_string()
            {
                *self = Self::open(s, t, self.scale)?;
            }
            return Ok(true);
        }
        if live["id"] == self.id.to_string() || self.live_program.is_some() {
            if live["program"].as_u64() >= self.live_program {
                self.live_program = None;
            }
            return Ok(!self.exited);
        }
        // Keep draining the socket while a program save is pending. Do not
        // replay the previous program's controls into the open editor.
        if let Some((saved, at)) = &self.saving {
            if saved.state == t.state && saved.controls == t.controls {
                patch_timing("confirmation-observed", *at);
                for (i, value) in &mut self.seen {
                    *value = t.controls[&t.plugin.key(*i)];
                }
                self.saving = None;
            } else if (p.status.id == self.operation && p.status.failed)
                || p.status.unknown
                || at.elapsed() > Duration::from_secs(16)
            {
                self.saving = None;
                if self.snapshot.is_none() {
                    self.queued.clear();
                    self.unsaved = Some("Patch save unconfirmed. Check saved settings.".into());
                }
            } else {
                return Ok(true);
            }
        }
        if self.capturing.is_some() {
            if self.exited {
                return Err("Editor closed before patch capture completed".into());
            }
            return Ok(true);
        }
        if let Some((i, x, at)) = self.waiting {
            if p.status.id == self.operation && p.status.failed && !p.status.unknown {
                // A definite refusal has no pending publication. Re-send the
                // saved snapshot for every local change, without replaying it.
                self.waiting = None;
                self.seen.remove(&i);
                for j in self.queued.keys() {
                    self.seen.remove(j);
                }
                self.queued.clear();
                self.snapshot = None;
                let reason = p
                    .status
                    .lines
                    .first()
                    .map(String::as_str)
                    .unwrap_or("Edit refused");
                self.refusal = Some(format!("Changes not saved · {reason}"));
            } else if t.controls[&t.plugin.key(i)] == x {
                self.seen.insert(i, x);
                self.waiting = None;
            } else if p.status.unknown || at.elapsed() > Duration::from_secs(5) {
                return Err("Change unconfirmed. Check saved controls before reopening".into());
            }
        }
        let preview = &s.data["studio"]["temporary"][rack.to_string()];
        if self.ready && !self.exited && self.snapshot.is_none() && self.unsaved.is_none() {
            let readings = &shown["readings"][self.id.to_string()];
            for (i, port) in self.plugin.ports.iter().enumerate() {
                if (self.plugin.modern() && !port.input)
                    || port.audio
                    || self.plugin.metadata.as_ref().unwrap().pins[i].kind == "sequence"
                {
                    continue;
                }
                let key = self.plugin.key(i);
                let value = if port.input
                    && preview["id"] == self.id.to_string()
                    && preview["key"] == key
                {
                    preview["value"].as_f64().map(|v| v as f32)
                } else if port.input {
                    t.controls.get(&key).copied()
                } else {
                    readings[&key].as_f64().map(|x| x as f32)
                };
                if let Some(x) = value
                    && x.is_finite()
                    && self.seen.get(&i) != Some(&x)
                {
                    if self.queued.contains_key(&i) || self.waiting.is_some_and(|(j, _, _)| j == i)
                    {
                        return Err("Parameter changed elsewhere".into());
                    }
                    self.socket
                        .send(json!([i, x]).to_string().as_bytes())
                        .map_err(|e| e.to_string())?;
                    self.seen.insert(i, x);
                }
            }
        }
        if available
            && preview.is_null()
            && self.waiting.is_none()
            && !p.status.pending
            && !p.busy()
            && p.managed.as_ref().is_some_and(|a| a.action.is_none())
            && (self.exited || self.last_change.elapsed() >= Duration::from_millis(120))
        {
            if let Some(shoal::plugins::Snapshot {
                state,
                mut controls,
            }) = self.snapshot.take()
            {
                for (&i, &x) in &self.queued {
                    controls.insert(t.plugin.key(i), x);
                }
                self.queued.clear();
                if state == t.state && controls == t.controls {
                    return Ok(!self.exited);
                }
                patch_timing("debounce-and-wait", self.last_change);
                self.saving = Some((
                    shoal::plugins::Snapshot {
                        state: state.clone(),
                        controls: controls.clone(),
                    },
                    Instant::now(),
                ));
                self.operation = p.sequence + 1;
                send(
                    p,
                    Edit::PluginState {
                        rack,
                        id: t.id,
                        state,
                        controls,
                    },
                );
                return Ok(true);
            }
            while let Some((i, value)) = self.queued.pop_first() {
                let key = self.plugin.key(i);
                if t.controls[&key] == value {
                    continue;
                }
                self.operation = p.sequence + 1;
                send(
                    p,
                    Edit::Set {
                        rack,
                        id: self.id,
                        key,
                        value,
                        temporary: false,
                    },
                );
                self.waiting = Some((i, value, Instant::now()));
                break;
            }
        }
        Ok(!self.exited
            || self.snapshot.is_some()
            || self.waiting.is_some()
            || !self.queued.is_empty())
    }
}

fn worker(s: &State, t: &Instance) -> Option<u32> {
    if !t.plugin.modern() {
        return None;
    }
    owner(s, t)?.pid
}
fn owner<'a>(s: &'a State, t: &Instance) -> Option<&'a crate::gui::racks::Worker> {
    let rack = s
        .doc
        .chains
        .as_ref()?
        .iter()
        .find(|c| c.processors.iter().any(|a| a.id == t.id))?
        .rack;
    s.racks.as_ref()?.workers.iter().find(|w| w.id == rack)
}

fn control(plugin: &Descriptor, data: &[u8]) -> Result<(usize, Option<f32>), String> {
    let (i, x): (usize, f32) = serde_json::from_slice(data).map_err(|_| "Malformed control")?;
    if i >= plugin.ports.len() || !plugin.editable(i) || !x.is_finite() {
        return Err("Invalid or read-only control".into());
    }
    Ok((i, plugin.valid(i, x).then_some(x)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_editor_action_keeps_inspector_layout_stable() {
        let ctx = Context::default();
        for width in [196., 374.] {
            let mut position = None;
            for (open, status) in [
                (false, ""),
                (true, "Opening…"),
                (true, ""),
                (true, "Syncing patch…"),
                (true, "Saving…"),
                (false, ""),
            ] {
                let mut output = ctx.run_ui(RawInput::default(), |ui| {
                    ui.set_width(width);
                    ui.style_mut().override_font_id = Some(FontId::proportional(16.));
                    ui.spacing_mut().button_padding = vec2(10., 7.);
                    let (show, action) =
                        editor_action(ui, open.then_some(true), true, status, GOLD);
                    let first = if let Some(show) = show {
                        assert_eq!(show.rect.y_range(), action.rect.y_range());
                        show.rect.min
                    } else {
                        action.rect.min
                    };
                    let next = ui.label("Identity & state");
                    let layout = (first, next.rect.min);
                    assert_eq!(*position.get_or_insert(layout), layout);
                    assert!(ui.min_rect().width() <= width + 1.);
                });
                output.textures_delta.clear();
            }
        }
    }

    fn fixture() -> State {
        let plugin: Descriptor = serde_json::from_value(json!({
            "format":"VST3","name":"Synth","label":"test","maker":"Shoal",
            "uid":0,"sha256":"", "ports":[{"name":"Gain","audio":false,"input":true,
            "integer":false,"toggle":false,"logarithmic":false,"min":0.0,"max":1.0,"default":0.5}],
            "lv2":{"factory":{},"stateful":true,"pins":[{"key":"gain","kind":"control",
            "designation":"","group":"","unit":"normalised","choices":[]}]}
        }))
        .unwrap();
        let mut doc = crate::session::Session::new().unwrap();
        let rack = KeyId(1);
        doc.chains = Some(vec![shoal::plugins::Chain {
            rack,
            network: None,
            processors: vec![Instance {
                id: KeyId(2),
                controls: Instance::defaults(&plugin),
                plugin,
                inputs: vec![],
                outputs: vec![],
                presets: Default::default(),
                state: Default::default(),
            }],
        }]);
        State {
            doc: doc.into(),
            volumes: Default::default(),
            data: Value::Null,
            racks: None,
        }
    }
    fn connected(s: &State, t: &Instance) -> (Editor, UnixDatagram) {
        let (socket, remote) = UnixDatagram::pair().unwrap();
        socket.set_nonblocking(true).unwrap();
        let child = std::process::Command::new("cat")
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        (Editor::connected(s, t, child, socket, None), remote)
    }

    #[test]
    fn retired_worker_cannot_reopen_or_forward_a_late_gesture() {
        let s = fixture();
        let t = &s.doc.chains.as_ref().unwrap()[0].processors[0];
        let (mut e, remote) = connected(&s, t);
        e.generation = Some(1);
        e.handoff = Some(Instant::now());
        remote.send(b"[0,0.25]").unwrap();
        let mut p = Patchbay::default();
        p.enabled = true;
        assert_eq!(
            e.poll(&s, &mut p, KeyId(1), true, &Value::Null)
                .unwrap_err(),
            "Rack worker changed. Reopen editor"
        );
        assert!(e.queued.is_empty());
    }

    #[test]
    fn editors_drain_across_racks_and_only_the_submitting_editor_handles_refusal() {
        let mut s = fixture();
        let chains = Arc::make_mut(&mut s.doc).chains.as_mut().unwrap();
        let mut other = chains[0].clone();
        other.rack = KeyId(3);
        other.processors[0].id = KeyId(4);
        chains.push(other);
        let ctx = Context::default();
        let mut windows = Windows::default();
        let mut peers = vec![];
        for c in s.doc.chains.as_ref().unwrap() {
            let (e, remote) = connected(&s, &c.processors[0]);
            remote.send(b"ready").unwrap();
            remote.send(b"[0,0.25]").unwrap();
            windows.open.push_back((c.rack, e));
            peers.push(remote);
        }
        let mut p = Patchbay::default();
        p.enabled = true;
        let mut a = Attachment::isolated(Default::default());
        a.state = Some(Arc::new(s));
        p.managed = Some(a);
        windows.poll(&ctx, &mut p, true, true);
        assert!(windows.pending(KeyId(2), 0) && windows.pending(KeyId(4), 0));
        assert!(windows.open.iter().all(|(_, e)| e.ready));
        for (_, e) in &mut windows.open {
            e.last_change = Instant::now() - Duration::from_secs(1);
        }
        windows.poll(&ctx, &mut p, true, true);
        let take = |p: &mut Patchbay| {
            let (_, body, _) = p.managed.as_mut().unwrap().action.take().unwrap();
            let Edit::Set { rack, id, .. } = serde_json::from_str(&body).unwrap() else {
                panic!()
            };
            (rack, id)
        };
        assert_eq!(take(&mut p), (KeyId(1), KeyId(2)));
        p.sequence = 1;
        p.status.id = 1;
        p.status.failed = true;
        windows.poll(&ctx, &mut p, true, true);
        assert_eq!(windows.errors.len(), 1);
        assert!(windows.errors.contains_key(&(KeyId(1), KeyId(2))));
        p.status = Default::default();
        windows.poll(&ctx, &mut p, true, true);
        assert_eq!(take(&mut p), (KeyId(3), KeyId(4)));
        let s = Arc::get_mut(p.managed.as_mut().unwrap().state.as_mut().unwrap()).unwrap();
        let chains = Arc::make_mut(&mut s.doc).chains.as_mut().unwrap();
        chains.remove(0);
        chains[0].processors[0].controls.insert("gain".into(), 0.25);
        windows.poll(&ctx, &mut p, true, true);
        assert_eq!(windows.open.len(), 1);
        assert!(windows.in_rack(KeyId(3)) && !windows.pending(KeyId(4), 0));
        let s = Arc::get_mut(p.managed.as_mut().unwrap().state.as_mut().unwrap()).unwrap();
        Arc::make_mut(&mut s.doc).chains.as_mut().unwrap()[0]
            .processors
            .clear();
        windows.poll(&ctx, &mut p, true, true);
        assert!(!windows.is_open());
    }

    #[test]
    fn patch_supersedes_scalar_and_waits_for_confirmation() {
        let mut s = fixture();
        let rack = KeyId(1);
        let t = &s.doc.chains.as_ref().unwrap()[0].processors[0];
        let (mut e, remote) = connected(&s, t);
        let mut p = Patchbay::default();
        p.enabled = true;
        e.waiting = Some((0, 0.1, Instant::now()));
        remote.send(b"ready").unwrap();
        remote.send(b"[0,0.2]").unwrap();
        remote.send(b"syncing").unwrap();
        e.poll(&s, &mut p, rack, true, &Value::Null).unwrap();
        assert!(e.syncing() && e.queued.is_empty() && e.waiting.is_none());
        // A failed native stream must end capture, block stale scalar edits
        // and leave the editor ready for a subsequent valid program.
        remote
            .send("#Patch not saved · stream overflow".as_bytes())
            .unwrap();
        remote.send(b"[0,0.4]").unwrap();
        e.poll(&s, &mut p, rack, true, &Value::Null).unwrap();
        assert!(e.capturing.is_none() && e.syncing() && e.queued.is_empty());
        assert!(e.unsaved.as_ref().unwrap().contains("overflow"));
        remote.send(b"syncing").unwrap();
        remote
            .send(br#"@{"state":{},"controls":{"gain":1.25}}"#)
            .unwrap();
        e.poll(&s, &mut p, rack, true, &Value::Null).unwrap();
        assert!(e.snapshot.is_none());
        assert!(
            e.unsaved
                .as_ref()
                .unwrap()
                .contains("outside declared range")
        );
        for value in [0.6, 0.8] {
            remote
                .send(format!("@{}", json!({"state":{},"controls":{"gain":value}})).as_bytes())
                .unwrap();
        }
        e.poll(&s, &mut p, rack, true, &Value::Null).unwrap();
        let snap = e.snapshot.take().unwrap();
        assert_eq!(snap.controls["gain"], 0.8);
        e.saving = Some((snap, Instant::now()));
        e.poll(&s, &mut p, rack, true, &Value::Null).unwrap();
        assert!(e.syncing());
        Arc::make_mut(&mut s.doc).chains.as_mut().unwrap()[0].processors[0]
            .controls
            .insert("gain".into(), 0.8);
        e.poll(&s, &mut p, rack, true, &Value::Null).unwrap();
        assert!(!e.syncing());
        assert_eq!(e.seen[&0], 0.8);
        remote.send(b"#capture failed").unwrap();
        e.poll(&s, &mut p, rack, true, &Value::Null).unwrap();
        assert!(e.syncing() && e.unsaved.is_some());
    }

    #[test]
    fn only_valid_input_parameters_can_cross_the_editor_socket() {
        let mut plugin: Descriptor = serde_json::from_value(json!({
            "format":"LV2","name":"Gain","label":"urn:test","maker":"Shoal",
            "uid":0,"sha256":"", "ports":[{"name":"Gain","audio":false,"input":true,
            "integer":false,"toggle":false,"logarithmic":false,"min":0.0,"max":1.0,"default":0.5}],
            "lv2":{"factory":{},"stateful":false,"pins":[{"key":"gain","kind":"control",
            "designation":"","group":"","unit":"","choices":[]}]}
        }))
        .unwrap();
        assert_eq!(control(&plugin, b"[0,0.75]").unwrap(), (0, Some(0.75)));
        assert_eq!(control(&plugin, b"[0,1.5]").unwrap(), (0, None));
        for invalid in ["[1,0.5]", "[0,null]", "[0,1e100]", "[0,0.2,0.3]"] {
            assert!(control(&plugin, invalid.as_bytes()).is_err());
        }
        plugin.ports[0].input = false;
        assert!(control(&plugin, b"[0,0.75]").is_err());
    }
}
