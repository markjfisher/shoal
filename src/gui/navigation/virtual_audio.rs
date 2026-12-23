//! Device definitions belong to the service, independently of the open session.
use super::*;
use crate::gui::{
    managed::{Authority, State},
    patchbay::Patchbay,
};
use serde_json::{Value, json};
use std::{collections::BTreeSet, sync::mpsc};

fn owned(record: &crate::model::Record, d: &Value, status: &Value) -> bool {
    let serial = status["owned"][d["uuid"].as_str().unwrap_or_default()].as_u64();
    serial.is_some()
        && record.serial == serial
        && matches!(&record.facts, Facts::Node{name:Some(n),class:Some(c),..} if d["name"]==*n && d["class"]==*c)
}
pub(in crate::gui) fn device_labels(graph: &mut Graph, status: &Value) {
    for d in status["devices"].as_array().into_iter().flatten() {
        for c in &mut graph.cards {
            let r = &mut c.node.record;
            if owned(r, d, status)
                && let Facts::Node { description, .. } = &mut r.facts
            {
                *description = d["label"].as_str().map(str::to_owned);
            }
        }
    }
}
#[derive(Default)]
enum Form {
    #[default]
    List,
    Create,
    Rename(String),
    Review {
        action: Value,
        ticket: String,
    },
    Import(Value),
}
#[derive(Default)]
pub(super) struct Panel {
    hardware: bool,
    form: Form,
    label: String,
    name: String,
    custom: bool,
    mic: bool,
    result: Option<mpsc::Receiver<Result<Value, String>>>,
    notice: Option<Result<String, String>>,
}
fn slug(label: &str) -> String {
    label
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("_")
        .to_ascii_lowercase()
}
fn impact(ui: &mut Ui, g: &Graph, s: &State, d: &Value) {
    let name = d["name"].as_str().unwrap();
    ui.strong(d["label"].as_str().unwrap());
    let default = if d["class"] == "Audio/Sink" {
        &g.policy.default_sink
    } else {
        &g.policy.default_source
    };
    match default.as_deref() {
        Some(n) if n == name => {
            ui.colored_label(
                crate::gui::canvas::GOLD,
                "System default · the desktop may switch devices",
            );
        }
        Some(_) => {
            ui.label("Not the system default");
        }
        None => {
            ui.label("Default status unavailable");
        }
    }
    let mut peers = BTreeSet::new();
    for c in g
        .cards
        .iter()
        .filter(|c| owned(&c.node.record, d, &s.data["virtual_devices"]))
    {
        for wire in &g.wires {
            let peer = if wire.from.0 == c.node.key {
                wire.to.0
            } else if wire.to.0 == c.node.key {
                wire.from.0
            } else {
                continue;
            };
            if let Some(p) = g.cards.iter().find(|p| p.node.key == peer) {
                peers.insert(friendly(g, p));
            }
        }
    }
    if peers.is_empty() {
        ui.label("No connected clients");
    }
    for peer in peers {
        ui.label(format!("Connected · {peer}"));
    }
    let keys = s
        .doc
        .nodes
        .iter()
        .filter(|n| matches!(&n.selector,crate::session::Selector::Virtual{name:n,..} if n==name))
        .map(|n| n.key.as_str())
        .collect::<Vec<_>>();
    let routes = s
        .doc
        .routes
        .iter()
        .filter(|r| keys.contains(&r.output.node.as_str()) || keys.contains(&r.input.node.as_str()))
        .count();
    ui.label(format!("{routes} saved routes in this session"));
}

impl Panel {
    pub(super) fn show(&mut self, ui: &mut Ui, g: &Graph, patch: &Patchbay) -> bool {
        let Some(a) = &patch.managed else {
            return false;
        };
        let Some(s) = a.state.as_deref() else {
            return false;
        };
        let data = &s.data["virtual_devices"];
        let Some(devices) = data["devices"].as_array() else {
            return false;
        };
        ui.horizontal(|ui| {
            if ui
                .selectable_label(!self.hardware, "Virtual audio")
                .clicked()
            {
                self.hardware = false;
            }
            if ui
                .selectable_label(self.hardware, format!("Hardware · {}", g.devices.len()))
                .clicked()
            {
                self.hardware = true;
            }
        });
        ui.separator();
        if self.hardware {
            return false;
        }
        if let Some(rx) = &self.result {
            match rx.try_recv() {
                Ok(Ok(v)) => {
                    self.form = if v.is_object() {
                        Form::Import(v)
                    } else {
                        self.notice = v
                            .as_str()
                            .filter(|t| !t.is_empty())
                            .map(|t| Ok(t.to_owned()));
                        Form::List
                    };
                    self.result = None;
                }
                Err(mpsc::TryRecvError::Empty) => (),
                err => {
                    self.notice = Some(Err(match err {
                        Ok(Err(e)) => e,
                        _ => "No reply · check devices".into(),
                    }));
                    self.result = None;
                }
            }
        }
        let mut send = None;
        let enabled = patch.enabled && self.result.is_none() && data["busy"] != true;
        ScrollArea::vertical().id_salt("virtual_audio").show(ui, |ui| {
            if let Some(result) = &self.notice {
                match result {
                    Ok(t) => ui.colored_label(MINT, t),
                    Err(t) => ui.colored_label(crate::gui::canvas::GOLD, t),
                };
            }
            if !patch.enabled {
                ui.small("Enable editing to manage virtual devices.");
            }
            if data["removing"].as_object().is_some_and(|items| !items.is_empty()) {
                ui.horizontal_wrapped(|ui| {
                    ui.spinner();
                    ui.colored_label(MINT, "Removing…");
                    ui.label("Waiting for playback to settle. You can close this panel.");
                });
            } else if data["busy"] == true || self.result.is_some() {
                ui.spinner();
            }
            for issue in std::iter::once(&data["error"]).chain(data["issues"].as_array().into_iter().flatten()) {
                if let Some(t) = issue.as_str() {
                    ui.colored_label(crate::gui::canvas::GOLD, t);
                }
            }
            ui.add_enabled_ui(enabled, |ui| match &self.form {
                Form::List => {
                    if ui.button("+ New virtual device").clicked() {
                        self.label.clear();
                        self.name.clear();
                        self.custom = false;
                        self.mic = false;
                        self.notice = None;
                        self.form = Form::Create;
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("Import from PipeWire…").clicked() {
                            send = Some(json!({"action":"inspect"}));
                        }
                        if ui.small_button("Refresh").clicked() {
                            send = Some(json!({"action":"refresh"}));
                        }
                    });
                    let imported = |d: &&Value| d["imported"] == true;
                    if devices.iter().filter(imported).any(|d| d["enabled"] == false) {
                        ui.label("Staged devices stay inactive. Back up and disable the drop-in, then restart PipeWire before activation. Check playback and microphone defaults afterwards.");
                        if ui.button("Activate staged devices…").clicked() {
                            self.review(s, json!({"action":"activate"}));
                        }
                    }
                    if devices.iter().filter(imported).any(|d| d["enabled"] == true) && ui.button("Deactivate imported devices…").clicked() {
                        self.review(s, json!({"action":"deactivate"}));
                    }
                    for d in devices {
                        let id = d["uuid"].as_str().unwrap();
                        let label = d["label"].as_str().unwrap();
                        let c = g.cards.iter().find(|c| owned(&c.node.record, d, data));
                        let removing = data["removing"][id].is_u64();
                        let state = match c {
                            _ if removing => "Removing…",
                            Some(c) if c.inputs.len() == 2 && c.outputs.len() == 2 => "Live",
                            Some(_) => "Waiting for ports",
                            _ if d["enabled"] == false => "Inactive",
                            _ => "Unavailable",
                        };
                        ui.separator();
                        ui.push_id(id, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.strong(label);
                                ui.colored_label(if state == "Live" { MINT } else { DIM }, state);
                            });
                            ui.small(format!("{}  ·  {}", if d["class"] == "Audio/Sink" { "Playback" } else { "Microphone" }, d["name"].as_str().unwrap()));
                            if removing {
                                return;
                            }
                            if d["enabled"]==false && d["imported"]==true && d["class"]=="Audio/Sink" && c.is_none(){
                                let mut linked=d["channel_volumes"]==true;
                                if ui.checkbox(&mut linked,"Monitor follows playback volume").on_hover_text("Use the playback volume for the monitor outputs when activated. This leaves the external device unchanged.").changed(){
                                    send=Some(json!({"action":"monitor_channels","uuid":id,"linked":linked}));
                                }
                            }
                            ui.horizontal_wrapped(|ui| {
                                if ui.small_button("Rename").clicked() {
                                    self.label = label.into();
                                    self.form = Form::Rename(id.into());
                                }
                                if c.is_none() && d["enabled"] == true && ui.small_button("Retry").clicked() {
                                    send = Some(json!({"action":"retry","uuid":id}));
                                }
                                if ui.small_button(if c.is_some() { "Remove…" } else { "Forget…" }).clicked() {
                                    self.review(s, json!({"action":"remove","uuid":id}));
                                }
                            });
                        });
                    }
                    ui.separator();
                    ui.strong("External audio devices");
                    for c in &g.cards {
                        if matches!(&c.node.record.facts,Facts::Node{device:None,class:Some(k),..} if matches!(k.as_str(),"Audio/Sink"|"Audio/Source/Virtual"|"Audio/Sink/Virtual")) && !devices.iter().any(|d| owned(&c.node.record, d, data)) {
                            ui.label(friendly(g, c));
                        }
                    }
                }
                Form::Create | Form::Rename(_) => {
                    let new = matches!(self.form, Form::Create);
                    ui.heading(if new { "New virtual device" } else { "Rename device" });
                    if new {
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut self.mic, false, "Playback output");
                            ui.selectable_value(&mut self.mic, true, "Microphone");
                        });
                    }
                    ui.label("Display name");
                    if ui.text_edit_singleline(&mut self.label).changed() && !self.custom {
                        self.name = slug(&self.label);
                    }
                    if new {
                        ui.label("PipeWire name");
                        if ui.text_edit_singleline(&mut self.name).changed() {
                            self.custom = true;
                        }
                        ui.small("Stereo · FL and FR. The PipeWire name stays fixed so saved routes can find this device.");
                    } else {
                        ui.small("Shoal updates the label now. Other applications see it when PipeWire next creates this device.");
                    }
                    if ui.add_enabled(!self.label.trim().is_empty() && (!new || !self.name.is_empty()), Button::new(if new { "Create device" } else { "Save name" })).clicked() {
                        send = Some(match &self.form {
                            Form::Rename(uuid) => json!({"action":"rename","uuid":uuid,"label":self.label.trim()}),
                            _ => json!({"action":"create","name":self.name,"label":self.label.trim(),"class":if self.mic{"Audio/Source/Virtual"}else{"Audio/Sink"}}),
                        });
                    }
                }
                Form::Review { action, ticket } => {
                    let activating = action["action"] == "activate";
                    let removing = action["action"] == "remove";
                    let button = if activating {
                        "Activate staged devices"
                    } else if removing {
                        "Remove device"
                    } else {
                        "Deactivate imported devices"
                    };
                    ui.heading(format!("{button}?"));
                    ui.label(if activating {
                        "Create these devices now and restore them on future starts."
                    } else {
                        "Live connections to managed devices will close. Saved routes remain in place and may wait for a device. External devices stay untouched."
                    });
                    for d in devices.iter().filter(|d| if removing { d["uuid"] == action["uuid"] } else { d["imported"] == true && d["enabled"] != activating }) {
                        ui.separator();
                        if activating {
                            ui.label(d["label"].as_str().unwrap());
                        } else {
                            impact(ui, g, s, d);
                        }
                    }
                    if ticket != &s.token() {
                        ui.label("Graph changed · cancel and review again.");
                    } else if ui.button(button).clicked() {
                        send = Some(action.clone());
                    }
                }
                Form::Import(v) => {
                    ui.heading("Import virtual devices");
                    ui.label("99-custom-sinks.conf · preview only");
                    for d in v["devices"].as_array().unwrap() {
                        ui.separator();
                        ui.strong(d["label"].as_str().unwrap());
                        ui.small(format!("{} · {} · FL / FR", d["name"].as_str().unwrap(), d["class"].as_str().unwrap()));
                        if let Some(linked)=d["channel_volumes"].as_bool(){
                            ui.small(if linked{"Monitor follows playback volume"}else{"Separate monitor volume"});
                        }
                        let matching=g.cards.iter().filter(|c| matches!(&c.node.record.facts,Facts::Node{name:Some(n),..} if d["name"]==*n)).collect::<Vec<_>>();
                        if matching.len()>1 || matching.iter().any(|c| !matches!(&c.node.record.facts,Facts::Node{class:Some(k),device:None,..} if d["class"]==*k)){
                            ui.colored_label(crate::gui::canvas::GOLD,"Name conflict · resolve before activation");
                        }else if !matching.is_empty(){
                            ui.small("External device currently present");
                        }
                    }
                    ui.label("Stage these definitions without changing your external devices or configuration file.");
                    if ui.button("Stage inactive devices").clicked() {
                        send = Some(json!({"action":"stage","digest":v["digest"]}));
                    }
                }
            });
            if !matches!(self.form, Form::List) && ui.button("Cancel").clicked() {
                self.form = Form::List;
                self.notice = None;
            }
        });
        if let Some(arg) = send {
            let mut msg = a.authority.message(
                "virtual-device",
                Some(arg.to_string()),
                Some(s.token()),
                false,
            );
            msg.edit = arg["action"] != "inspect";
            let (tx, rx) = mpsc::channel();
            self.result = Some(rx);
            self.notice = None;
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let _ = tx.send(Authority::call(msg).map(|mut v| v["value"].take()));
                ctx.request_repaint();
            });
        }
        true
    }
    fn review(&mut self, s: &State, action: Value) {
        self.notice = None;
        self.form = Form::Review {
            action,
            ticket: s.token(),
        };
    }
}
