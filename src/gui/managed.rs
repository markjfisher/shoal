//! Service attachment. Only one coalesced full snapshot and one local request
//! may wait for the canvas. Losing the subscription never starts a PW client.
use super::{
    canvas::{DIM, MINT, PANEL, TEXT},
    navigation::Navigation,
    *,
};
use crate::{
    patch::{Plan, Status},
    service::{canvas as protocol, ipc},
    session::{Result, Session, resolve::Index},
    workspace::Target,
};
use egui::*;
use serde_json::Value;
use std::{
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

#[derive(Clone)]
pub struct Authority {
    pub remote: PathBuf,
    pub name: String,
}
impl Authority {
    pub(super) fn message(
        &self,
        op: &str,
        argument: Option<String>,
        expect: Option<String>,
        release: bool,
    ) -> ipc::Message {
        ipc::Message {
            remote: self.remote.clone(),
            session: self.name.clone(),
            edit: false,
            version: 1,
            op: op.into(),
            argument,
            expect,
            release,
        }
    }
    pub(super) fn call(msg: ipc::Message) -> Result<Value> {
        let mut reply = Value::Null;
        let code = ipc::exchange(msg, |v| {
            reply = v;
            Ok(())
        })?;
        if code != 0 {
            return Err(if code == 3 {
                "Session changed · review current routes".into()
            } else {
                reply["message"]
                    .as_str()
                    .unwrap_or("Service refused command")
                    .into()
            });
        }
        Ok(reply)
    }
    pub fn preview_map(
        &self,
        ctx: &Context,
        map: &crate::session::racks::MapEdit,
        token: String,
    ) -> mpsc::Receiver<Result<()>> {
        let msg = self.message(
            "rack-map-preview",
            Some(serde_json::to_string(map).unwrap()),
            None,
            false,
        );
        let (tx, rx) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = ipc::exchange(msg, |v| {
                if v["expect"] != token || v["code"].as_u64().unwrap_or(4) > 1 {
                    return Err(v["message"].as_str().unwrap_or("Review expired").into());
                }
                Ok(())
            })
            .map(|_| ());
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        rx
    }
    pub fn save(&self, draft: &Session, token: String, rack_edit: bool) -> Result<u64> {
        #[cfg(feature = "studio")]
        let data = if draft.chains.is_some() {
            crate::service::transfer::encode_layout(draft)?
        } else {
            serde_json::to_string(draft).map_err(|e| e.to_string())?
        };
        #[cfg(not(feature = "studio"))]
        let data = serde_json::to_string(draft).map_err(|e| e.to_string())?;
        let mut msg = self.message("layout", Some(data), Some(token), false);
        msg.edit = rack_edit;
        Self::call(msg)?["revision"]
            .as_u64()
            .ok_or("Layout save unconfirmed".into())
    }
}

struct Update {
    view: View,
    state: Arc<State>,
}
pub struct State {
    pub doc: Arc<Session>,
    pub volumes: std::collections::HashMap<crate::model::Token, crate::patch::volume::Level>,
    pub data: Value,
    pub racks: Option<super::racks::Racks>,
}
impl State {
    pub fn saved_index(&self, key: crate::model::Token) -> Option<usize> {
        let k = serde_json::json!(key);
        self.data["routes"].as_array()?.iter().position(|row| {
            row["links"]
                .as_array()
                .is_some_and(|ls| ls.iter().any(|l| l["token"] == k))
        })
    }
    pub fn token(&self) -> String {
        self.data["expect"].as_str().unwrap().into()
    }
    pub fn active(&self) -> bool {
        self.data["service"] == "active" && self.data["fault"].is_null()
    }
    fn decode(mut v: Value) -> Result<Update> {
        Self::read(&mut v, None)
    }
    fn read(v: &mut Value, hydrated: Option<Arc<Session>>) -> Result<Update> {
        if !v["expect"].is_string() || v["code"].as_u64().unwrap_or(4) > 1 {
            return Err(v["message"]
                .as_str()
                .or(v["fault"].as_str())
                .unwrap_or("Service not ready · reconnect")
                .into());
        }
        let phase: Phase = serde_json::from_value(v["phase"].take()).map_err(|e| e.to_string())?;
        if !matches!(phase, Phase::Live) {
            return Err("Incomplete service snapshot · reconnect".into());
        }
        let doc = match hydrated {
            Some(s) => s,
            None => {
                let doc: Session = serde_json::from_value(v["document"].take()).map_err(|e| {
                    format!("Invalid session · check service and GUI versions · {e}")
                })?;
                doc.validate()?;
                Arc::new(doc)
            }
        };
        let mut graph = protocol::decode(v["projection"].take())?;
        super::navigation::device_labels(&mut graph, &v["virtual_devices"]);
        let racks = super::racks::Racks::decode(v, &doc, &graph)?;
        let view = View {
            generation: v["generation"].as_u64().ok_or("Missing generation")?,
            revision: v["sequence"].as_u64().ok_or("Missing sequence")?,
            phase,
            graph: Some(Arc::new(graph.for_canvas())),
        };
        let volumes = v["volumes"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .filter_map(|row| {
                serde_json::from_value::<crate::patch::volume::Level>(row.take()).ok()
            })
            .map(|level| (level.token, level))
            .collect();
        Ok(Update {
            view,
            state: Arc::new(State {
                doc,
                volumes,
                data: v.take(),
                racks,
            }),
        })
    }
}
enum FrameUpdate {
    Snapshot(Update),
    Incomplete(String),
}
type Slot = Arc<Mutex<Option<Result<FrameUpdate>>>>;
struct Completion {
    hold: Option<(String, std::os::unix::net::UnixStream)>,
    line: String,
    failed: bool,
    unknown: bool,
}
pub struct Attachment {
    #[cfg(feature = "studio")]
    pub pins: super::pins::Store,
    pub hold: Option<(String, std::os::unix::net::UnixStream)>,
    pub authority: Authority,
    slot: Slot,
    pub state: Option<Arc<State>>,
    pub open: bool,
    show_healthy: bool,
    request: Option<mpsc::Receiver<Result<Completion>>>,
    op: u64,
    pub action: Option<(&'static str, String, bool)>,
    pub confirm: Option<(String, u64)>,
}
impl Attachment {
    pub fn new(authority: Authority, ctx: Context) -> Self {
        let msg = authority.message("canvas", None, None, false);
        let slot: Slot = Arc::default();
        let weak = Arc::downgrade(&slot);
        #[cfg(feature = "studio")]
        let mut source = authority.clone();
        thread::spawn(move || {
            let mut instance = None;
            #[cfg(feature = "studio")]
            let mut cache = crate::service::transfer::Subscription::default();
            let result = ipc::exchange(msg, |v| {
                if let Some(id) = v["instance"].as_str()
                    && instance.get_or_insert_with(|| id.to_owned()) != id
                {
                    return Err("Manager identity changed · reconnect".into());
                }
                #[cfg(feature = "studio")]
                if v["document"]["chains"].is_array()
                    || (v.get("session_view").is_some() && v["canvas_version"] != 2)
                {
                    return Err("Incompatible canvas · update both GUI and service".into());
                }
                let update = match ipc::incomplete_rack_view(&v) {
                    Some(reason) => FrameUpdate::Incomplete(reason.into()),
                    #[cfg(feature = "studio")]
                    None if v.get("session_view").is_some() => {
                        let mut v = v;
                        source.name = v["session"]
                            .as_str()
                            .ok_or("Missing canvas session")?
                            .into();
                        let Some(doc) = cache.resolve(
                            v["session_view"].take(),
                            v["instance"].as_str().ok_or("Missing service identity")?,
                            |query| {
                                let msg =
                                    source.message("canvas-details", Some(query), None, false);
                                let mut reply = Value::Null;
                                ipc::exchange(msg, |v| {
                                    reply = v;
                                    Ok(())
                                })?;
                                Ok(reply)
                            },
                        )?
                        else {
                            return Ok(());
                        }; // A newer revision is already on the subscription.
                        FrameUpdate::Snapshot(State::read(&mut v, Some(doc))?)
                    }
                    None => FrameUpdate::Snapshot(State::decode(v)?),
                };
                let slot = weak.upgrade().ok_or("Window closed")?;
                *slot.lock().unwrap() = Some(Ok(update));
                ctx.request_repaint();
                Ok(())
            });
            if let Some(slot) = weak.upgrade() {
                *slot.lock().unwrap() =
                    Some(Err(result.err().unwrap_or("Manager disconnected".into())));
                ctx.request_repaint()
            }
        });
        Self::attached(authority, slot)
    }
    fn attached(authority: Authority, slot: Slot) -> Self {
        Self {
            authority,
            #[cfg(feature = "studio")]
            pins: Default::default(),
            hold: None,
            slot,
            state: None,
            open: false,
            show_healthy: false,
            request: None,
            op: 0,
            action: None,
            confirm: None,
        }
    }
    #[cfg(all(test, feature = "studio"))]
    pub fn isolated(path: PathBuf) -> Self {
        let mut a = Self::attached(
            Authority {
                remote: PathBuf::new(),
                name: String::new(),
            },
            Arc::default(),
        );
        a.pins.path = Some(path);
        a
    }
    fn submit(
        &mut self,
        ctx: &Context,
        op: &str,
        arg: Option<String>,
        release: bool,
        id: u64,
    ) -> Result<()> {
        if self.request.is_some() {
            return Err("Operation pending".into());
        }
        let state = self.state.as_ref().ok_or("Disconnected")?;
        let token = state.token();
        let mut msg = self
            .authority
            .message(op, arg, Some(token.clone()), release);
        msg.edit =
            state.racks.is_some() || matches!(op, "disconnect" | "unlink-external" | "patch-once");
        let review = (msg.edit && (op.starts_with("rack-") || op == "activate")).then(|| {
            if op == "rack-map" {
                self.authority
                    .message("rack-map-preview", msg.argument.clone(), None, false)
            } else {
                self.authority.message("rack-preview", None, None, false)
            }
        });
        let result = self.authority.message("result", Some(token), None, false);
        let (tx, rx) = mpsc::sync_channel(1);
        self.request = Some(rx);
        self.op = id;
        let ctx = ctx.clone();
        thread::spawn(move || {
            let run = || {
                if let Some(preview) = review {
                    let mut matches = false;
                    let mut reason = None;
                    let code = ipc::exchange(preview, |r| {
                        reason = r["message"].as_str().map(str::to_owned);
                        matches = r["expect"].as_str() == msg.expect.as_deref();
                        Ok(())
                    })?;
                    if code > 1 || !matches {
                        return Err(reason.unwrap_or_else(|| {
                            "Session changed · review the operation again".into()
                        }));
                    }
                }
                if matches!(
                    msg.op.as_str(),
                    "rack-adjust"
                        | "rack-commit"
                        | "rack-cancel"
                        | "rack-map"
                        | "rack-plugin"
                        | "rack-plugin-adjust"
                ) {
                    // Parameter transactions complete synchronously on the manager.
                    // Retain only an accepted adjustment socket, never block paint.
                    let (v, socket) = match ipc::parameter(&msg) {
                        Ok(reply) => reply,
                        Err(e) => {
                            return Ok(Completion {
                                hold: None,
                                failed: true,
                                unknown: true,
                                line: format!(
                                    "Unknown outcome · reconnect and verify saved targets · {e}"
                                ),
                            });
                        }
                    };
                    let ticket = msg.expect.unwrap();
                    let accepted = v["code"] == 0 && v["id"] == ticket;
                    let unknown = v["code"] == 4 || (v["code"] == 0 && !accepted);
                    let line = if unknown {
                        format!(
                            "Publication uncertain · reopen to verify · {}",
                            v["message"]
                        )
                    } else if v["code"] == 3 {
                        "Session changed · review current targets".to_string()
                    } else if !accepted {
                        v["message"].as_str().unwrap_or("Parameter refused").into()
                    } else {
                        match msg.op.as_str() {
                            "rack-map" => "Output map saved · check applied state",
                            "rack-plugin" => v["message"]
                                .as_str()
                                .unwrap_or("Saved")
                                .split(" · result")
                                .next()
                                .unwrap(),
                            "rack-adjust" | "rack-plugin-adjust" => "Temporary target accepted",
                            "rack-cancel" => "Temporary target cancelled",
                            _ => "Target saved · check applied state",
                        }
                        .into()
                    };
                    return Ok(Completion {
                        hold: (accepted
                            && matches!(msg.op.as_str(), "rack-adjust" | "rack-plugin-adjust"))
                        .then_some((ticket, socket)),
                        line,
                        failed: !accepted,
                        unknown,
                    });
                }
                let level = msg.op == "node-volume";
                Authority::call(msg)?;
                let deadline = std::time::Instant::now() + Duration::from_secs(5);
                loop {
                    let r = Authority::call(result.clone())?;
                    let line = r["result"].as_str().ok_or("Missing result")?.to_owned();
                    match r["outcome"].as_str() {
                        Some("complete" | "failed") => {
                            return Ok(Completion {
                                hold: None,
                                line,
                                failed: r["outcome"] == "failed",
                                unknown: false,
                            });
                        }
                        Some("pending") if std::time::Instant::now() < deadline => {
                            thread::sleep(Duration::from_millis(25))
                        }
                        _ => {
                            return Ok(Completion {
                                hold: None,
                                line: if level {
                                    line
                                } else {
                                    format!("Unknown outcome · inspect Routes · {line}")
                                },
                                failed: true,
                                // A live level write has no routing transaction
                                // to reconcile. Keep its error local to the edit.
                                unknown: !level,
                            });
                        }
                    }
                }
            };
            let _ = tx.send(run());
            ctx.request_repaint();
        });
        Ok(())
    }
    pub fn dispatch(
        &mut self,
        ctx: &Context,
        plan: Option<&Plan>,
        id: u64,
        enabled: bool,
        temporary: bool,
    ) -> Result<()> {
        if self
            .state
            .as_ref()
            .is_some_and(|s| s.racks.is_some() && (!enabled || s.data["fixture_routing"] != true))
        {
            self.action = None;
            return Err("Require explicit rack editing".into());
        }
        if let Some(plan) = plan {
            let state = self.state.as_ref().ok_or("Disconnected")?;
            let once = if plan.remove {
                let saved = plan
                    .legs
                    .iter()
                    .filter(|l| l.existing.is_some_and(|k| state.saved_index(k).is_some()))
                    .count();
                if saved != 0 && saved != plan.legs.len() {
                    return Err("Select saved or temporary links separately".into());
                }
                saved == 0
            } else {
                temporary
            };
            self.submit(
                ctx,
                if once { "patch-once" } else { "patch" },
                Some(serde_json::to_string(plan).map_err(|e| e.to_string())?),
                plan.remove,
                id,
            )
        } else if let Some((op, key, release)) = self.action.take() {
            self.submit(ctx, op, (!key.is_empty()).then_some(key), release, id)
        } else {
            Ok(())
        }
    }
    pub fn status(&mut self) -> Status {
        let mut status = Status::default();
        if let Some(s) = &self.state {
            for link in s.data["links"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|l| l["owned"] == true)
            {
                if let Ok(k) = serde_json::from_value(link["token"].clone()) {
                    status.owned.insert(k);
                }
            }
            let p = &s.data["pending"];
            status.pending = !p.is_null();
            status.unknown = p["unknown"] == true;
            status.lines = serde_json::from_value(p["diagnostics"].clone()).unwrap_or_default();
        }
        if let Some(rx) = &self.request {
            status.id = self.op;
            match rx.try_recv() {
                Ok(r) => {
                    let outcome = r.unwrap_or_else(|e| Completion {
                        hold: None,
                        line: e,
                        failed: true,
                        unknown: false,
                    });
                    if outcome.hold.is_some() {
                        self.hold = outcome.hold;
                    }
                    status.failed = outcome.failed;
                    status.unknown |= outcome.unknown;
                    status.lines = vec![outcome.line];
                    status.pending = false;
                    self.request = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    status.pending = true;
                }
                Err(_) => {
                    status.unknown = true;
                    self.request = None;
                }
            }
        }
        #[cfg(feature = "studio")]
        if let Some(state) = &self.state {
            self.pins.observe(
                &state.doc,
                status.id != 0 && !status.pending,
                status.failed || status.unknown,
            );
        }
        status
    }
}

impl App {
    pub fn receive(&mut self, ctx: &Context) {
        let Some(a) = &mut self.nav.patch.managed else {
            return;
        };
        let update = a.slot.lock().unwrap().take();
        match update {
            Some(Ok(FrameUpdate::Incomplete(reason))) => {
                self.view.phase = Phase::Incomplete(reason);
                self.nav.patch.enabled = false;
                a.open = false;
                a.confirm = None;
            }
            Some(Ok(FrameUpdate::Snapshot(u))) => {
                let name = u.state.data["session"]
                    .as_str()
                    .unwrap_or(&a.authority.name)
                    .to_owned();
                let switched = self.library.handover(&name, &u.state.doc);
                a.authority.name = name;
                if switched {
                    let attachment = self.nav.patch.managed.take();
                    self.nav.stop_meters();
                    self.nav.reset_navigation();
                    self.nav.patch.managed = attachment;
                }
                let a = self.nav.patch.managed.as_mut().unwrap();
                // A level-only update must not dismiss open routing confirmations.
                if !switched
                    && matches!(self.view.phase, Phase::Live)
                    && a.state
                        .as_ref()
                        .is_some_and(|old| old.data["expect"] == u.state.data["expect"])
                {
                    a.state = Some(u.state);
                    return;
                }
                if self.view.generation != u.view.generation || a.state.is_none() {
                    self.nav.patch.enabled = false;
                    self.nav.patch.stereo = false;
                    a.open = u.state.racks.is_none() && !u.state.active();
                    self.nav.rack_list = u.state.racks.is_some();
                    self.nav.rack_detail = None;
                    self.library.reconnect();
                }
                a.confirm = None;
                self.library
                    .observe(&a.authority, &u.state, &mut self.nav.ws);
                // A stop can withdraw the binding before PipeWire removes the
                // card. Keep inspecting the definition, never the retiring token.
                if let Some(id) = self.nav.rack_detail
                    && let Some(target) = self.nav.ws.focus()
                    && let Some(racks) = &u.state.racks
                    && racks.worker(target.node).is_none()
                    && a.state
                        .as_ref()
                        .and_then(|s| s.racks.as_ref())
                        .and_then(|old| old.worker(target.node))
                        .is_some_and(|w| w.id == id)
                {
                    self.nav.inspector = false;
                }
                if u.state.data["fault"].is_string() {
                    self.nav.patch.enabled = false;
                    if a.state
                        .as_ref()
                        .is_none_or(|old| old.data["fault"] != u.state.data["fault"])
                    {
                        a.open = true;
                    }
                }
                self.view = u.view;
                a.state = Some(u.state);
            }
            Some(Err(e)) => {
                a.state = None;
                a.open = false;
                self.view.phase =
                    Phase::Disconnected(format!("Routing service disconnected · {e}"));
                self.nav.patch.enabled = false;
                self.library.offline();
                if a.request.is_some() {
                    self.nav
                        .patch
                        .warn(ctx, "Connection lost · verify outcome in Routes".into());
                }
            }
            None => (),
        }
    }
}

impl Navigation {
    pub fn routes_button(&mut self, ui: &mut Ui) {
        let Some(a) = &self.patch.managed else { return };
        let Some(s) = &a.state else { return };
        let routes = s.data["routes"].as_array().into_iter().flatten();
        let waiting = routes.clone().filter(|r| r["state"] == "waiting").count();
        let count = routes
            .filter(|r| !matches!(r["state"].as_str(), Some("satisfied" | "waiting" | "ready")))
            .count();
        let title = if s.data["fault"].is_string() {
            "Routes · fault".to_string()
        } else if !s.active() {
            "Routes · preview".to_string()
        } else if count > 0 {
            format!("Routes · {count} to review")
        } else if waiting > 0 {
            format!("Routes · {waiting} waiting")
        } else {
            "Routes · active".to_string()
        };
        let r = ui.selectable_label(
            a.open,
            RichText::new(title).color(if count > 0 {
                Color32::LIGHT_YELLOW
            } else {
                MINT
            }),
        );
        if self.patch.clicked(r, "routes") && !self.patch.busy() {
            let a = self.patch.managed.as_mut().unwrap();
            a.open = !a.open;
            a.show_healthy = false;
            a.confirm = None;
        }
    }
    pub fn routes(&mut self, ctx: &Context, v: &View) {
        let Some(a) = &self.patch.managed else { return };
        if !a.open || self.patch.busy() || !matches!(v.phase, Phase::Live) {
            return;
        }
        let (Some(s), Some(g)) = (a.state.clone(), v.graph.as_deref()) else {
            return;
        };
        let name = a.authority.name.clone();
        let mut show = true;
        let mut show_healthy = a.show_healthy;
        let mut close = ctx.input(|i| i.key_pressed(Key::Escape));
        let mut jump = None;
        let ready = !self.patch.status.pending && self.idle();
        let mut confirm = a.confirm.clone();
        let patch = &mut self.patch;
        let index = Index::new(g.routing());
        let nodes: std::collections::HashMap<_, _> = s
            .doc
            .nodes
            .iter()
            .map(|n| (n.key.as_str(), &n.selector))
            .collect();
        let mut action = None;
        let owner = s.data["live_studio"].is_object();
        let groups = route_groups(&s);
        let healthy = groups.iter().filter(|(rank, _)| *rank == 2).count();
        let collapse = owner || s.doc.routes.len() > 6;
        let display = |end: &crate::session::Endpoint| {
            let selector = nodes[end.node.as_str()];
            if let crate::session::Selector::Rack { id } = selector
                && let Some(d) = s.doc.racks.iter().flatten().find(|d| d.plan.id == *id)
            {
                return d.name.clone();
            }
            if let Ok(c) = index.unique(selector) {
                return crate::workspace::friendly(g, c);
            }
            if let crate::session::Selector::Application { id, stream, .. } = selector {
                return id
                    .strip_prefix("process:")
                    .and_then(|tail| tail.split_once(':'))
                    .and_then(|(n, rest)| rest.get(n.parse::<usize>().ok()?..)?.strip_prefix(':'))
                    .unwrap_or(stream)
                    .to_owned();
            }
            node_name(selector).to_owned()
        };
        let window = Window::new("Saved routing")
            .default_height(810.)
            .open(&mut show)
            .frame(Frame::new().fill(PANEL).inner_margin(20.).corner_radius(10))
            .default_pos(pos2(284., 82.))
            .default_width(510.)
            .resizable(false);
        let body = |ui: &mut Ui| {
            ui.set_width((ctx.content_rect().width() - 64.).clamp(300., 510.));
            ui.spacing_mut().item_spacing = vec2(9., 8.);
            ui.spacing_mut().button_padding = vec2(10., 5.);
            ui.visuals_mut().override_text_color = Some(TEXT);
            ui.horizontal(|ui| {
                ui.heading(&name);
                ui.colored_label(
                    MINT,
                    if s.active() {
                        "Service active"
                    } else {
                        "Preview · inactive"
                    },
                );
            });
            if owner {
                ui.horizontal_wrapped(|ui| {
                    if !patch.enabled
                        && patch.clicked(
                            ui.add_enabled(ready, Button::new("Enable editing")),
                            "routes_enable",
                        )
                    {
                        patch.enabled = true;
                    }
                    ui.label(if patch.enabled {
                        "Editing routes · changes save immediately"
                    } else {
                        "View only · enable editing to resume"
                    });
                });
            } else {
                ui.colored_label(DIM, &patch.socket);
            }
            if let Some(reason) = s.data["fault"].as_str() {
                ui.colored_label(Color32::LIGHT_RED, reason);
                ui.label("Service connected · edits frozen. Inspect the affected routes. Stop the service and review the session before explicit restart.");
            }
            ui.label("Pause keeps live links. Resume restores missing matches. Forget removes saved intent. External links stay connected.");
            ui.push_id(v.revision,|ui|{
                if s.racks.is_some(){
                    ui.colored_label(MINT,if s.diagnostic(){s.native_label()}else if patch.enabled {"Safety mute · routing changes save immediately"}else{"View only · use Racks to enable editing"});
                }else if !s.active() {
                    ui.label("Review the routes below. Activation restores enabled routes, including future arrivals.");
                    let activate=ui.add_enabled(ready,Button::new("Activate reviewed routes"));
                    if patch.clicked(activate,"activate"){action=Some(("activate",String::new(),false))}
                } else if !patch.enabled {
                    ui.label("View only. Dragging in edit mode saves routes immediately. Disconnecting removes their saved intent.");
                    let enable=ui.add_enabled(ready,Button::new("Enable managed edits"));
                    if patch.clicked(enable,"enable"){patch.enabled=true;close=true;}
                } else {
                    ui.colored_label(MINT,"Editing saved routes   ·   changes save immediately");
                }
            });
            if let Some(last) = s.data["latest"].as_str() {
                let label = Label::new(RichText::new(last).color(DIM)).truncate();
                ui.add(label).on_hover_text(last);
            }
            ui.separator();
            if collapse && healthy > 0 {
                ui.toggle_value(
                    &mut show_healthy,
                    format!("Show healthy connections ({healthy})"),
                );
            }
            let height = (ctx.content_rect().height() - 400.).max(120.);
            let scroll = ScrollArea::vertical()
                .id_salt((
                    "routes",
                    show_healthy,
                    groups.first().map(|(rank, ids)| (*rank, ids[0])),
                ))
                .min_scrolled_height(height.min(450.))
                .max_height(height);
            let rows = |ui: &mut Ui| {
                if s.doc.routes.is_empty() {
                    ui.label(if s.racks.is_some() {
                        "No saved routes."
                    } else {
                        "No saved routes. Enable managed edits and drag between matching audio or MIDI ports."
                    });
                }
                let mut section = None;
                for (rank, ids) in &groups {
                    if *rank == 2 && collapse && !show_healthy {
                        continue;
                    }
                    if section != Some(*rank) {
                        section = Some(*rank);
                        ui.colored_label(
                            DIM,
                            match rank {
                                0 => "REVIEW",
                                1 => "WAITING OR READY",
                                _ => "CONNECTED",
                            },
                        );
                    }
                    let first = &s.doc.routes[ids[0]];
                    ui.label(
                        RichText::new(format!(
                            "{}  to  {}",
                            display(&first.output),
                            display(&first.input)
                        ))
                        .strong()
                        .size(17.),
                    );
                    if first.output.media == "audio"
                        && let Some(selector) = [
                            nodes[first.output.node.as_str()],
                            nodes[first.input.node.as_str()],
                        ]
                        .into_iter()
                        .find(|n| matches!(n, crate::session::Selector::Application { .. }))
                    {
                        let streams = index.streams(selector);
                        let eligible = |c: &crate::graph::Card| {
                            crate::session::resolve::eligible_playback(first, g, c, &index)
                        };
                        let count = streams.iter().filter(|c| eligible(c)).count();
                        ui.push_id(&first.key, |ui| {
                            ui.collapsing(
                                format!(
                                    "Matching streams ({count}) · explicit targets skipped ({})",
                                    streams.len() - count
                                ),
                                |ui| {
                                    for c in streams {
                                        let id = c.node.key;
                                        let mut peers = std::collections::BTreeSet::new();
                                        for w in &g.wires {
                                            let other = if w.from.0 == id {
                                                w.to.0
                                            } else if w.to.0 == id {
                                                w.from.0
                                            } else {
                                                continue;
                                            };
                                            if let Some(peer) =
                                                g.cards.iter().find(|v| v.node.key == other)
                                            {
                                                let kind =
                                                    if patch.status.owned.contains(&w.link.key) {
                                                        "managed"
                                                    } else {
                                                        "external"
                                                    };
                                                peers.insert(format!(
                                                    "{} ({kind})",
                                                    crate::workspace::friendly(g, peer)
                                                ));
                                            }
                                        }
                                        let mode = crate::session::resolve::playback_target(c)
                                            .map(|t| {
                                                format!(
                                                    "{} · targets {t}",
                                                    if eligible(c) { "matched" } else { "skipped" }
                                                )
                                            })
                                            .unwrap_or_else(|| "matched".into());
                                        ui.label(format!(
                                            "#{} · {mode} · {}",
                                            id.id,
                                            peers.into_iter().collect::<Vec<_>>().join(", ")
                                        ));
                                    }
                                },
                            )
                        });
                    }
                    for &i in ids {
                        let r = &s.doc.routes[i];
                        let row = &s.data["routes"][i];
                        match r.output.media.as_str() {
                            "midi" => {
                                ui.label("MIDI");
                            }
                            "ump" => {
                                ui.label("MIDI · UMP");
                            }
                            _ => (),
                        }
                        let pending = &s.data["pending"];
                        if pending["keys"]
                            .as_array()
                            .is_some_and(|keys| keys.iter().any(|key| key == &r.key))
                        {
                            if pending["unknown"] == true {
                                ui.colored_label(
                                    Color32::LIGHT_YELLOW,
                                    "Awaiting confirmation · outcome unknown",
                                );
                            } else {
                                ui.colored_label(MINT, "Pending · awaiting confirmation");
                            }
                        } else {
                            route_status(ui, row);
                        }
                        ui.horizontal_wrapped(|ui| {
                            for (out, end) in [(true, &r.output), (false, &r.input)] {
                                if !out {
                                    ui.label("to");
                                }
                                let selector = nodes[end.node.as_str()];
                                let (title, dest) = s.rack_endpoint(end).unwrap_or_else(|| {
                                    (
                                        format!("{} / {}", display(end), end.port),
                                        index
                                            .endpoint(&nodes, end, out)
                                            .ok()
                                            .map(|e| g.canvas_end(e))
                                            .map(|(node, port)| Target {
                                                node,
                                                port: Some(port),
                                            }),
                                    )
                                });
                                let b = ui.add_enabled(dest.is_some(), Button::new(title));
                                if b.on_hover_text(format!("{selector:?}")).clicked()
                                    && let Some(target) = dest
                                {
                                    jump = Some(target);
                                    close = true;
                                }
                            }
                        });
                        if let Some(why) = row["observed_reason"].as_str() {
                            ui.colored_label(
                                DIM,
                                if why == "Would create" {
                                    "Resume to restore the missing link"
                                } else {
                                    why
                                },
                            );
                        }
                        if let Some(crate::session::Selector::Virtual { name, .. }) =
                            &r.include_target
                        {
                            if r.replace {
                                ui.label(format!("Replace {name} for matching playback"));
                            } else {
                                ui.label(format!("Default playback + streams targeting {name}"));
                            }
                        }
                        if let Some(line) = row["last"].as_str() {
                            ui.push_id(&r.key, |ui| {
                                ui.collapsing("Last operation", |ui| {
                                    ui.label(line);
                                });
                            });
                        }
                        if patch.enabled {
                            let owned = row["links"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .any(|l| l["owner"] == "service");
                            let key = (r.key.clone(), v.revision);
                            let controls = |ui: &mut Ui| {
                                if confirm.as_ref() == Some(&key) {
                                    let label = if owned && row["streams"].is_array() {
                                        "Forget rule and disconnect all owned matches"
                                    } else if owned {
                                        "Forget and disconnect"
                                    } else {
                                        "Forget intent only"
                                    };
                                    let button = ui.add_enabled(ready, Button::new(label));
                                    if patch.clicked(button, &format!("forget{i}")) {
                                        action = Some(("forget", r.key.clone(), owned));
                                        confirm = None;
                                    }
                                    if ui.button("Cancel").clicked() {
                                        confirm = None
                                    }
                                } else {
                                    let paused = r.paused.is_some();
                                    let op = if paused { "resume" } else { "pause" };
                                    let ok = !paused
                                        || matches!(
                                            row["observed"].as_str(),
                                            Some("ready" | "waiting" | "satisfied")
                                        );
                                    let label = if paused { "Resume" } else { "Pause" };
                                    let button = ui
                                    .add_enabled(ready && ok, Button::new(label))
                                    .on_hover_text(
                                        "Pause keeps existing links. Resume enables restoration.",
                                    );
                                    if patch.clicked(button, &format!("{op}{i}")) {
                                        action = Some((op, r.key.clone(), false))
                                    }
                                    if r.include_target.is_some()
                                        && !r.replace
                                        && !paused
                                        && ui
                                            .add_enabled(
                                                ready,
                                                Button::new(
                                                    "Default only · release extra owned links",
                                                ),
                                            )
                                            .clicked()
                                    {
                                        action = Some(("narrow", r.key.clone(), false));
                                    }
                                    let forget = ui.add_enabled(ready, Button::new("Forget…"));
                                    if patch.clicked(forget, &format!("review{i}")) {
                                        confirm = Some(key.clone());
                                    }
                                }
                            };
                            ui.push_id(&key, |ui| ui.horizontal_wrapped(controls));
                        }
                    }
                    ui.separator();
                }
            };
            scroll.show(ui, rows);
        };
        window.show(ctx, body);
        let a = patch.managed.as_mut().unwrap();
        a.open = show && !close;
        a.show_healthy = show_healthy;
        a.confirm = if a.open { confirm } else { None };
        a.action = action.or(a.action.take());
        if let Some(t) = jump {
            self.focus(g, t)
        }
    }
}

// Group by durable endpoints, preserving channel actions and document indices.
fn route_groups(s: &State) -> Vec<(u8, Vec<usize>)> {
    let mut groups = std::collections::BTreeMap::new();
    for (i, r) in s.doc.routes.iter().enumerate() {
        let rank = match s.data["routes"][i]["state"].as_str() {
            Some("waiting" | "ready") => 1,
            Some("satisfied") => 2,
            _ => 0,
        };
        let (priority, rows) = groups
            .entry((&r.output.node, &r.input.node, &r.output.media))
            .or_insert((rank, Vec::new()));
        *priority = rank.min(*priority);
        rows.push(i);
    }
    let mut groups: Vec<_> = groups.into_values().collect();
    groups.sort_by_key(|(rank, ids)| (*rank, ids[0]));
    groups
}

fn node_name(selector: &crate::session::Selector) -> &str {
    use crate::session::Selector;
    match selector {
        Selector::Rack { .. } => "Rack",
        Selector::Virtual { name, .. } => name,
        Selector::Hardware { role, .. } => role,
        Selector::Application { stream, .. } => stream,
    }
}

fn route_status(ui: &mut Ui, row: &Value) {
    let reason = row["reason"].as_str().unwrap_or_default();
    let status = match row["state"].as_str() {
        Some("satisfied") => "Live match",
        Some("waiting") => "Waiting",
        Some("ready") => "Ready",
        Some("paused") if reason.starts_with("Diverged") => "Diverged",
        Some("paused") => "Paused",
        _ => "Blocked",
    };
    ui.horizontal_wrapped(|ui| {
        let color = if status == "Live match" {
            MINT
        } else {
            Color32::LIGHT_YELLOW
        };
        ui.colored_label(color, RichText::new(status).strong());
        let why = if reason.starts_with("Unconfirmed creation") {
            "Could not confirm the link. Check the destinations, then resume to restore missing connections."
        } else if reason.starts_with("Diverged") {
            "A link changed outside Shoal. Resume only if you want it restored."
        } else if status == "Waiting" && reason.contains("Waiting ·") {
            "Waiting for the saved endpoint to return"
        } else { reason };
        ui.label(why).on_hover_text(reason);
        if let Some(links) = row["links"].as_array() {
            let owned = links.iter().filter(|l| l["owner"] == "service").count();
            if owned != 0 { ui.colored_label(DIM,format!("Shoal × {owned}")); }
            if links.len() > owned { ui.colored_label(DIM,format!("External × {}", links.len()-owned)); }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn attachment_requires_a_complete_live_projection() {
        let mut snapshot = serde_json::json!({
            "generation":4,"sequence":12,"expect":"opaque","code":0,
            "phase":Phase::Synchronizing,"document":Session::new().unwrap(),
            "projection":protocol::projection(&crate::graph::Graph::default())
        });
        assert!(State::decode(snapshot.clone()).is_err());
        snapshot["phase"] = serde_json::json!(Phase::Live);
        let update = State::decode(snapshot.clone()).unwrap();
        assert_eq!((update.view.generation, update.view.revision), (4, 12));
        snapshot["projection"][1] = serde_json::json!([["unmatched"]]);
        assert!(State::decode(snapshot).is_err());
    }
}
