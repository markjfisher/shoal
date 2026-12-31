//! Device definitions belong to the service, independently of the open session.
use super::*;
mod import;
use crate::gui::{
    files::Browser,
    managed::{Authority, State},
    patchbay::Patchbay,
};
use import::{available, preview};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::mpsc,
};

fn can_deactivate(d: &Value, data: &Value) -> bool {
    d["enabled"] == true || data["owned"][d["uuid"].as_str().unwrap()].is_u64()
}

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
#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Tab {
    #[default]
    Audio,
    Hardware,
    History,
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
    Choose,
    Import(Value),
}
#[derive(Default)]
pub(super) struct Panel {
    tab: Tab,
    anchor: Option<Pos2>,
    created: Option<(String, Option<Pos2>, std::time::Instant)>,
    pub(super) locate: Option<Target>,
    selected: BTreeSet<String>,
    form: Form,
    browser: Option<Browser>,
    path: String,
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
    // Poll independently of the Devices window. It may already have
    // closed when PipeWire publishes the card and its ownership proof.
    pub(super) fn arrival(&mut self, g: &Graph, s: &State) -> Option<(Token, Option<Pos2>)> {
        let data = &s.data["virtual_devices"];
        let devices = data["devices"].as_array()?;
        if let Some(rx) = &self.result {
            match rx.try_recv() {
                Ok(Ok(mut reply)) => {
                    if let Some(id) = reply["created"].as_str() {
                        self.created =
                            Some((id.to_owned(), self.anchor.take(), std::time::Instant::now()));
                    }
                    let v = reply["value"].take();
                    self.form = if v.is_object() {
                        self.selected = available(&v, devices);
                        Form::Import(v)
                    } else {
                        if matches!(self.form, Form::Import(_)) {
                            self.tab = Tab::History;
                        }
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

        let (id, anchor, start) = self.created.as_ref()?;
        if start.elapsed().as_secs() >= 30 {
            self.created = None;
            return None;
        }
        let d = devices.iter().find(|d| d["uuid"] == *id)?;
        let c = g.cards.iter().find(|c| owned(&c.node.record, d, data))?;
        let result = (c.node.key, *anchor);
        self.created = None;
        Some(result)
    }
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
        let mut send = None;
        if let Some(mut browser) = self.browser.take() {
            match browser.poll(ui.ctx()) {
                Ok(None) => self.browser = Some(browser),
                Ok(Some(path)) if path.is_empty() => (),
                Ok(Some(path)) => {
                    self.path = path;
                    if patch.enabled && data["busy"] != true {
                        send = Some(json!({"action":"inspect","source":self.path}));
                    }
                }
                Err(e) => self.notice = Some(Err(e)),
            }
        }

        ui.add_enabled_ui(matches!(self.form, Form::List), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(
                    &mut self.tab,
                    Tab::Audio,
                    format!("Virtual audio · {}", devices.len()),
                );
                ui.selectable_value(
                    &mut self.tab,
                    Tab::Hardware,
                    format!("Hardware · {}", g.devices.len()),
                );
                ui.selectable_value(&mut self.tab, Tab::History, "Import history");
            });
        });
        ui.separator();
        if self.tab == Tab::Hardware {
            return false;
        }
        let enabled = patch.enabled
            && send.is_none()
            && self.result.is_none()
            && self.browser.is_none()
            && data["busy"] != true;
        if let Some(result) = &self.notice {
            match result {
                Ok(t) => ui.colored_label(MINT, t),
                Err(t) => ui.colored_label(crate::gui::canvas::GOLD, t),
            };
        }
        if !patch.enabled {
            ui.small("Enable editing to manage virtual devices.");
        }
        if data["removing"]
            .as_object()
            .is_some_and(|items| !items.is_empty())
        {
            ui.horizontal_wrapped(|ui| {
                ui.spinner();
                ui.colored_label(MINT, "Removing…");
                ui.label("Waiting for playback to settle. You can close this window.");
            });
        } else if data["busy"] == true || self.result.is_some() {
            ui.spinner();
        }

        let issues = std::iter::once(&data["error"])
            .chain(data["issues"].as_array().into_iter().flatten())
            .filter_map(Value::as_str)
            .collect::<Vec<_>>();
        if !issues.is_empty() {
            ScrollArea::vertical()
                .id_salt("issues")
                .max_height(70.)
                .show(ui, |ui| {
                    for t in issues {
                        ui.colored_label(crate::gui::canvas::GOLD, t);
                    }
                });
        }
        match &self.form {
            Form::List => self.list(ui, g, s, devices, enabled, &mut send),
            Form::Import(v) => {
                let mut choose = false;
                ui.add_enabled_ui(enabled, |ui| {
                    choose = preview(ui, g, devices, v, &mut self.selected, &mut send);
                });
                if choose {
                    self.form = Form::Choose;
                    self.browse(ui.ctx());
                }
            }
            _ => {
                ScrollArea::vertical()
                    .max_height((ui.available_height() - 40.).max(100.))
                    .id_salt(std::mem::discriminant(&self.form))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.add_enabled_ui(enabled, |ui| self.edit_form(ui, g, s, &mut send));
                    });
            }
        }
        if !matches!(self.form, Form::List)
            && self.result.is_none()
            && self.browser.is_none()
            && send.is_none()
            && ui.button("Cancel").clicked()
        {
            self.dismiss();
        }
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
                let _ = tx.send(Authority::call(msg));
                ctx.request_repaint();
            });
        }
        true
    }

    fn edit_form(&mut self, ui: &mut Ui, g: &Graph, s: &State, send: &mut Option<Value>) {
        let data = &s.data["virtual_devices"];
        let devices = data["devices"].as_array().unwrap();
        match &self.form {
            Form::Create | Form::Rename(_) => {
                let new = matches!(self.form, Form::Create);
                ui.heading(if new {
                    "New virtual device"
                } else {
                    "Rename device"
                });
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
                if ui
                    .add_enabled(
                        !self.label.trim().is_empty() && (!new || !self.name.is_empty()),
                        Button::new(if new { "Create device" } else { "Save name" }),
                    )
                    .clicked()
                {
                    *send = Some(match &self.form {
                        Form::Rename(uuid) => {
                            json!({"action":"rename","uuid":uuid,"label":self.label.trim()})
                        }
                        _ => {
                            json!({"action":"create","name":self.name,"label":self.label.trim(),"class":if self.mic{"Audio/Source/Virtual"}else{"Audio/Sink"}})
                        }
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
                if let Some(source) = action["source"].as_str() {
                    ui.label(source);
                }
                ui.label(if activating {
                        "Create these devices now and restore them on future starts."
                    } else {
                        "Live connections to managed devices will close. Saved routes remain in place and may wait for a device. External devices stay untouched."
                    });
                for d in devices.iter().filter(|d| {
                    if removing {
                        d["uuid"] == action["uuid"]
                    } else if d["source"] != action["source"] {
                        false
                    } else if activating {
                        d["enabled"] == false
                    } else {
                        can_deactivate(d, data)
                    }
                }) {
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
                    *send = Some(action.clone());
                }
            }
            Form::Choose => {
                ui.heading("Import virtual devices");
                ui.label("PipeWire configuration file (.conf)");
                ui.add(
                    TextEdit::singleline(&mut self.path)
                        .desired_width(f32::INFINITY)
                        .hint_text("Absolute path"),
                );
                ui.horizontal(|ui| {
                    if ui.button("Browse…").clicked() {
                        self.browse(ui.ctx());
                    }
                    if ui
                        .add_enabled(!self.path.is_empty(), Button::new("Preview"))
                        .clicked()
                    {
                        self.notice = None;
                        *send = Some(json!({"action":"inspect","source":self.path}));
                    }
                });
            }

            _ => unreachable!(),
        }
    }
    pub(super) fn dismiss(&mut self) {
        self.browser = None;
        self.form = Form::List;
        self.notice = None;
    }
    fn create(&mut self) {
        self.anchor = None;
        self.tab = Tab::Audio;
        self.label.clear();
        self.name.clear();
        self.custom = false;
        self.mic = false;
        self.notice = None;
        self.form = Form::Create;
    }
    fn rename(&mut self, id: &str, label: &str) {
        self.tab = Tab::Audio;
        self.notice = None;
        self.label = label.into();
        self.form = Form::Rename(id.into());
    }
    pub(super) fn showing_list(&self) -> bool {
        matches!(self.form, Form::List) && self.result.is_none() && self.browser.is_none()
    }
    fn idle(&self, s: &State) -> bool {
        self.showing_list() && s.data["virtual_devices"]["busy"] != true
    }
    pub(super) fn new_from_menu(&mut self, ui: &mut Ui, s: &State, edit: bool, at: Pos2) -> bool {
        if ui
            .add_enabled(edit && self.idle(s), Button::new("New virtual device…"))
            .on_disabled_hover_text("Requires Managed Edit and no pending device operation")
            .clicked()
        {
            self.create();
            self.anchor = Some(at);
            return true;
        }
        false
    }
    pub(super) fn card_menu(
        &mut self,
        ui: &mut Ui,
        s: &State,
        c: &Card,
        direct: bool,
        edit: bool,
    ) -> bool {
        let data = &s.data["virtual_devices"];
        let Some(d) = data["devices"]
            .as_array()
            .and_then(|ds| ds.iter().find(|d| owned(&c.node.record, d, data)))
        else {
            return false;
        };
        let id = d["uuid"].as_str().unwrap();
        let label = d["label"].as_str().unwrap();
        let ready = edit && self.idle(s) && !data["removing"][id].is_u64();
        if ui
            .add_enabled(ready, Button::new("Rename device…"))
            .on_disabled_hover_text("Requires Managed Edit and no pending device operation")
            .clicked()
        {
            self.rename(id, label);
            return true;
        }
        if direct
            && ui
                .add_enabled(ready, Button::new(format!("Remove “{label}”…")))
                .on_disabled_hover_text("Requires Managed Edit and no pending device operation")
                .clicked()
        {
            self.tab = Tab::Audio;
            self.review(s, json!({"action":"remove","uuid":id}));
            return true;
        }
        false
    }
    fn list(
        &mut self,
        ui: &mut Ui,
        g: &Graph,
        s: &State,
        devices: &[Value],
        enabled: bool,
        send: &mut Option<Value>,
    ) {
        let data = &s.data["virtual_devices"];
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(enabled, |ui| {
                if self.tab == Tab::Audio && ui.button("+ New device").clicked() {
                    self.create();
                }

                if ui.button("Import from file…").clicked() {
                    self.form = Form::Choose;
                    self.browse(ui.ctx());
                }
                if ui.button("Refresh").clicked() {
                    *send = Some(json!({"action":"refresh"}));
                }
            });
            let count = devices.iter().filter(|d| d["enabled"] == false).count();
            if self.tab == Tab::Audio
                && count > 0
                && ui
                    .link(format!("{count} inactive · Review imports"))
                    .clicked()
            {
                self.tab = Tab::History;
            }
        });
        if self.tab == Tab::History {
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .id_salt("imports")
                .show(ui, |ui| {
                    let mut groups = BTreeMap::new();
                    for d in devices {
                        if let Some(source) = d["source"].as_str() {
                            groups.entry(source).or_insert_with(Vec::new).push(d);
                        }
                    }
                    if groups.is_empty() {
                        ui.label("No imported devices.");
                    }
                    for (source, group) in groups {
                        ui.push_id(source, |ui| {
                            ui.separator();
                            ui.strong(
                                std::path::Path::new(source)
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy(),
                            );
                            ui.add(Label::new(source).wrap());
                            let staged = group.iter().filter(|d| d["enabled"] == false).count();
                            ui.horizontal_wrapped(|ui| {
                                ui.colored_label(
                                    DIM,
                                    format!(
                                        "{} enabled   ·   {staged} inactive",
                                        group.len() - staged
                                    ),
                                );
                                ui.add_enabled_ui(enabled, |ui| {
                                    if staged > 0 && ui.button("Activate staged devices…").clicked()
                                    {
                                        self.review(
                                            s,
                                            json!({"action":"activate","source":source}),
                                        );
                                    }
                                    if group.iter().any(|d| can_deactivate(d, data)) {
                                        ui.menu_button("More", |ui| {
                                            if ui.button("Deactivate imported devices…").clicked()
                                            {
                                                self.review(
                                                    s,
                                                    json!({"action":"deactivate","source":source}),
                                                );
                                                ui.close();
                                            }
                                        });
                                    }
                                });
                            });
                            ui.collapsing("Devices in this file", |ui| {
                                for d in group {
                                    ui.label(format!(
                                        "{}   ·   {}",
                                        d["label"].as_str().unwrap(),
                                        if d["enabled"] == true {
                                            "Enabled"
                                        } else {
                                            "Inactive"
                                        }
                                    ));
                                }
                            });
                        });
                    }
                });
            return;
        }
        let widths = column_widths(
            ui.available_width(),
            [150., 86., 110., 105., 185.],
            [0.34, 0.16, 0.18, 0.16, 0.16],
        );
        ScrollArea::both()
            .id_salt("audio_devices")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if devices.is_empty() {
                    ui.label("No Shoal devices yet. Create a device or import a configuration.");
                } else {
                    grid("audio").show(ui, |ui| {
                        headings(
                            ui,
                            &["Device", "Type", "Monitor volume", "Status", "Actions"],
                            widths,
                        );
                        for d in devices {
                            if let Some(action) = self.row(ui, g, s, d, widths[0], enabled) {
                                *send = Some(action);
                            }
                            ui.end_row();
                        }
                    });
                }
                let external = g
                    .cards
                    .iter()
                    .filter(|c| {
                        let Facts::Node {
                            device: None,
                            class: Some(k),
                            ..
                        } = &c.node.record.facts
                        else {
                            return false;
                        };
                        matches!(
                            k.as_str(),
                            "Audio/Sink" | "Audio/Source/Virtual" | "Audio/Sink/Virtual"
                        ) && !devices.iter().any(|d| owned(&c.node.record, d, data))
                    })
                    .collect::<Vec<_>>();
                if !external.is_empty() {
                    ui.collapsing(
                        format!("External audio devices · {}", external.len()),
                        |ui| {
                            for c in external {
                                if ui.link(friendly(g, c)).clicked() {
                                    self.locate = Some(Target::node(c.node.key));
                                }
                            }
                        },
                    );
                }
            });
    }
    fn row(
        &mut self,
        ui: &mut Ui,
        g: &Graph,
        s: &State,
        d: &Value,
        width: f32,
        enabled: bool,
    ) -> Option<Value> {
        let mut send = None;
        let data = &s.data["virtual_devices"];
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
        let name = device_name(ui, width, label, c.is_some());
        if let Some(c) = c
            && name.clicked()
        {
            self.locate = Some(Target::node(c.node.key));
        }
        name.on_hover_text(format!(
            "{}  ·  {}\n{id}",
            d["name"].as_str().unwrap(),
            if c.is_some() {
                "Locate on graph"
            } else {
                state
            }
        ));
        ui.label(kind(d));
        if d["enabled"] == false
            && d["imported"] == true
            && d["class"] == "Audio/Sink"
            && c.is_none()
            && !removing
        {
            let mut linked = d["channel_volumes"] == true;
            if ui
                .add_enabled(enabled, Checkbox::new(&mut linked, "Linked"))
                .on_hover_text("Follow playback volume when activated")
                .changed()
            {
                send = Some(json!({"action":"monitor_channels","uuid":id,"linked":linked}));
            }
        } else {
            ui.label(monitor(d)).on_hover_text(
                "Monitor settings can be changed on inactive imports before activation.",
            );
        }
        ui.colored_label(if state == "Live" { MINT } else { DIM }, state);
        ui.push_id(id, |ui| {
            ui.horizontal(|ui| {
                if !enabled || removing {
                    ui.disable();
                }
                if ui.button("Rename…").clicked() {
                    self.rename(id, label);
                }
                if ui
                    .button(if c.is_some() {
                        "Remove…"
                    } else {
                        "Forget…"
                    })
                    .clicked()
                {
                    self.review(s, json!({"action":"remove","uuid":id}));
                }
                if c.is_none() && d["enabled"] == true && ui.button("Retry").clicked() {
                    send = Some(json!({"action":"retry","uuid":id}));
                }
            });
        });
        send
    }
    fn browse(&mut self, ctx: &Context) {
        self.notice = None;
        match Browser::pipewire(&self.path) {
            Ok(child) => {
                self.browser = Some(child);
                ctx.request_repaint();
            }
            Err(e) => self.notice = Some(Err(e)),
        }
    }
    fn review(&mut self, s: &State, action: Value) {
        self.notice = None;
        self.form = Form::Review {
            action,
            ticket: s.token(),
        };
    }
}

const GAP: f32 = 12.;

fn column_widths(width: f32, min: [f32; 5], share: [f32; 5]) -> [f32; 5] {
    let extra = (width - 4. * GAP - min.iter().sum::<f32>()).max(0.);
    std::array::from_fn(|i| (min[i] + extra * share[i]).floor())
}
fn grid(id: &str) -> Grid {
    Grid::new(id)
        .striped(true)
        .min_col_width(0.)
        .spacing([GAP, 6.])
        .min_row_height(26.)
}
fn headings(ui: &mut Ui, labels: &[&str; 5], widths: [f32; 5]) {
    for (label, width) in labels.iter().zip(widths) {
        ui.allocate_ui_with_layout(
            vec2(width, 24.),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_width(width);
                ui.colored_label(DIM, *label);
            },
        );
    }
    ui.end_row();
}

// add_sized centres the child even when the label itself is left-aligned.
fn device_name(ui: &mut Ui, width: f32, label: &str, locate: bool) -> Response {
    ui.allocate_ui_with_layout(
        vec2(width, 24.),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.add(Label::new(label).truncate().sense(if locate {
                Sense::click()
            } else {
                Sense::hover()
            }))
        },
    )
    .inner
}
fn kind(d: &Value) -> &'static str {
    if d["class"] == "Audio/Sink" {
        "Playback"
    } else {
        "Microphone"
    }
}
fn monitor(d: &Value) -> &'static str {
    if d["class"] != "Audio/Sink" {
        return "—";
    }
    match d["channel_volumes"].as_bool() {
        Some(true) => "Linked",
        Some(false) => "Separate",
        None => "Default",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_tables_align_and_share_resized_width() {
        let row = json!({"uuid":"a","name":"test_bus","class":"Audio/Sink","label":"Test Bus","enabled":false,"imported":true});
        let state = State {
            doc: crate::session::Session::new().unwrap().into(),
            volumes: Default::default(),
            racks: None,
            data: json!({"virtual_devices":{"devices":[row]}}),
        };
        let graph = Graph::default();
        let devices = state.data["virtual_devices"]["devices"].as_array().unwrap();
        let v = json!({"source":"/tmp/test.conf","devices":devices,"digest":"abc"});
        for importing in [false, true] {
            let ctx = Context::default();
            let mut panel = Panel::default();
            for width in [760., 1100., 760.] {
                let mut positions = BTreeMap::new();
                for _ in 0..4 {
                    let mut out = ctx.run_ui(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 500.))),
                            ..Default::default()
                        },
                        |ui| {
                            if importing {
                                preview(ui, &graph, &[], &v, &mut BTreeSet::new(), &mut None);
                            } else {
                                panel.list(ui, &graph, &state, devices, true, &mut None);
                            }
                        },
                    );
                    out.textures_delta.clear();
                    positions.clear();
                    for shape in out.shapes {
                        if let eframe::egui::epaint::Shape::Text(t) = shape.shape {
                            positions.insert(t.galley.text().to_string(), t.pos.x);
                        }
                    }
                }
                assert!(
                    (positions["Device"] - positions["Test Bus"]).abs() < 2.,
                    "{positions:?}"
                );
                assert!(positions["Type"] < width * 0.45, "{positions:?}");
                let last = if importing { "Status" } else { "Actions" };
                assert!(
                    positions[last] > width * 0.68 && positions[last] < width * 0.9,
                    "{positions:?}"
                );
                if !importing {
                    assert!(positions["Forget…"] < width - 50., "{positions:?}");
                }
            }
        }
    }
}
