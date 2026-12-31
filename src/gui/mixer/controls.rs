//! Local proposals only. The attached manager owns leases and durable targets.
use super::*;
use crate::gui::racks::Worker;
use shoal::dsp::{Address, Key as Parameter, Metadata, Unit, Value};

pub(super) fn routing_button(ui: &mut Ui, p: &mut Patchbay, enabled: bool) -> bool {
    p.clicked(
        ui.add_enabled(enabled, Button::new("Advanced output routing…")),
        "edit_map",
    )
}

struct Entry {
    address: Address,
    label: String,
    saved: Value,
}

fn entries(r: &Rack, s: &Sources, focus: Focus) -> Vec<Entry> {
    let mut items = Vec::new();
    let mut add = |processor, key, label, saved| {
        items.push(Entry {
            address: Address {
                rack: r.id,
                processor,
                key,
            },
            label,
            saved,
        })
    };
    match focus {
        Focus::Source(id) => {
            if let Some(i) = r.returns().iter().find(|i| i.port.id == id) {
                add(
                    id,
                    Parameter::Gain,
                    "Return gain".into(),
                    Value::Number(i.gain_db),
                )
            } else if let Some(p) = r.stages.iter().find(|p| p.id == id) {
                match &p.stage {
                    Stage::Gain { db, .. } => {
                        add(id, Parameter::Gain, "Gain".into(), Value::Number(*db))
                    }
                    Stage::Mix(sends) => {
                        for send in sends {
                            add(
                                id,
                                Parameter::Send(send.source),
                                format!("From {}", s.name(send.source)),
                                Value::Number(send.coefficient),
                            )
                        }
                    }
                }
            }
        }
        Focus::Cell(..) => {}
        Focus::Output(id) => {
            let o = r.outputs.iter().find(|o| o.port.id == id).unwrap();
            add(id, Parameter::Trim, "Trim".into(), Value::Number(o.trim_db));
            add(id, Parameter::Mute, "Mute".into(), Value::Switch(o.mute));
            add(
                id,
                Parameter::Bypass,
                "Bypass".into(),
                Value::Switch(o.bypass),
            );
        }
    }
    items
}
fn raw(v: Value) -> String {
    match v {
        Value::Number(n) => n.to_string(),
        Value::Switch(b) => if b { "On" } else { "Off" }.into(),
    }
}
fn display(v: Value, m: Metadata) -> String {
    match m.unit {
        Unit::Decibels => format!("{} dB", raw(v)),
        _ => raw(v),
    }
}
fn value(text: &str, m: Metadata) -> Option<Value> {
    let v = match m.unit {
        Unit::Boolean => Value::Switch(match text {
            "On" => true,
            "Off" => false,
            _ => return None,
        }),
        _ => Value::Number(text.trim().parse().ok()?),
    };
    m.validate(v).ok().map(|_| v)
}

struct Draft {
    token: String,
    text: String,
    reviewed: bool,
}
#[derive(Default)]
pub(super) struct Editor {
    selected: Option<Address>,
    linked: std::collections::HashSet<(shoal::dsp::Id, Parameter)>,
    draft: Option<Draft>,
    pending: Option<u64>,
    feedback: Option<(Color32, String)>,
    leave: bool,
    lease: Option<String>,
    map: Option<mapping::Draft>,
}
impl Editor {
    pub fn busy(&self) -> bool {
        self.map.is_some() || self.draft.is_some() || self.pending.is_some() || self.lease.is_some()
    }

    pub fn refresh(&mut self, p: &mut Patchbay, w: &Worker, current: bool) {
        if !current || !p.enabled {
            if self.pending.is_some() {
                self.feedback = Some((
                    GOLD,
                    "Outcome unknown · reopen and verify saved values".into(),
                ))
            }
            self.draft = None;
            self.lease = None;
            self.map = None;
            self.leave = false;
            if let Some(a) = &mut p.managed {
                a.hold = None;
            }
        }
        let mut completed = false;
        if let Some(seq) = self.pending
            && !p.status.pending
        {
            completed = true;
            self.pending = None;
            let ok = p.status.id == seq && !p.status.failed && !p.status.unknown;
            let line = p
                .status
                .lines
                .first()
                .cloned()
                .unwrap_or("Outcome unknown · verify saved targets".into());
            self.feedback = Some((if ok { MINT } else { GOLD }, line));
            if ok {
                self.draft = None;
            }
        }
        if let Some(a) = &mut p.managed
            && let Some((ticket, _)) = &a.hold
        {
            // The reply and the watch snapshot can arrive in either order.
            if w.transient.as_ref().is_some_and(|v| v.ticket == *ticket)
                || a.state.as_ref().is_some_and(|s| s.token() == *ticket)
            {
                self.lease = Some(ticket.clone());
            } else {
                self.lease = None;
                if !completed && self.pending.is_none() {
                    self.feedback =
                        Some((DIM, "Temporary target ended · check saved value".into()));
                }
                a.hold = None;
            }
        }
    }
    pub fn leave(&mut self, ctx: &Context, p: &mut Patchbay, back: bool) -> bool {
        if self.pending.is_some() || self.map.is_some() {
            return false;
        }
        if !self.busy() {
            self.leave = false;
            return back;
        }
        self.leave |= back;
        if !self.leave {
            return false;
        }
        let mut discard = false;
        Modal::new(Id::unique("leave mixer"))
            .frame(Frame::new().fill(PANEL).inner_margin(20.).corner_radius(8))
            .show(ctx, |ui| {
                ui.heading("Leave this rack?");
                ui.label("The proposal and any temporary adjustment will be discarded.");
                ui.horizontal(|ui| {
                    if p.clicked(ui.button("Keep editing"), "keep_target") {
                        self.leave = false
                    }
                    discard = p.clicked(ui.button("Discard and leave"), "discard_target");
                });
            });
        discard
    }

    pub(super) fn send(&mut self, p: &mut Patchbay, op: &'static str, arg: String) {
        p.managed.as_mut().unwrap().action = Some((op, arg, false));
        self.pending = Some(p.sequence + 1);
        self.feedback = None;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        p: &mut Patchbay,
        state: &State,
        w: &Worker,
        focus: Focus,
        s: &Sources,
        levels: &mut sends::Editor,
    ) {
        let r = &state
            .doc
            .racks
            .iter()
            .flatten()
            .find(|d| d.plan.id == w.id)
            .unwrap()
            .plan;
        let list = entries(r, s, focus);
        let trimming = levels.trimming();
        if let Some(tmp) = &w.transient
            && !trimming
        {
            let addr = tmp.address;
            let target = if tmp.peer.is_some() {
                "FL + FR".to_owned()
            } else if let Some(i) = r.outputs.iter().position(|o| o.port.id == addr.processor) {
                destination(r, i)
            } else {
                s.name(addr.processor).to_owned()
            };
            let kind = match addr.key {
                Parameter::Gain => "gain".into(),
                Parameter::Trim => "trim".into(),
                Parameter::Send(src) => format!("send from {}", s.name(src)),
                _ => "switch".into(),
            };
            ui.colored_label(
                MINT,
                format!(
                    "Temporary   /   {target} · {kind}   {}",
                    display(tmp.target, Metadata::new(addr))
                ),
            );
            ui.colored_label(DIM, "Expires after 30 s or on client loss");
        }
        let editable = p.enabled
            && state.data["fixture_routing"] == true
            && !w.restart_required
            && matches!(w.state.as_str(), "bound" | "stopped");
        if let Some(map) = &mut self.map {
            match map.show(ui.ctx(), p, r, s, &state.token()) {
                mapping::Action::Save(arg) => {
                    self.map = None;
                    self.send(p, "rack-map", arg);
                }
                mapping::Action::Cancel => self.map = None,
                mapping::Action::Keep => {}
            }
            return;
        }
        if editable
            && routing_button(
                ui,
                p,
                w.transient.is_none()
                    && !self.busy()
                    && !p.status.pending
                    && !levels.busy()
                    && !levels.typing(),
            )
        {
            self.feedback = None;
            self.map = Some(mapping::Draft::new(r, focus, state.token()));
            return;
        }
        if !editable || list.is_empty() {
            if w.restart_required {
                ui.colored_label(GOLD, "Held · review restart before editing");
            } else if !p.enabled {
                ui.colored_label(DIM, "View only · enable Managed Edit");
            }
            if self.draft.is_some() && p.clicked(ui.button("Discard proposal"), "cancel_target") {
                self.draft = None;
            }
            return;
        }
        let locked = self.busy() || levels.busy();
        if list.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                for (i, e) in list.iter().enumerate() {
                    let button = Button::new(&e.label)
                        .selected(self.selected.map_or(i == 0, |a| a == e.address));
                    if p.clicked(ui.add_enabled(!locked, button), &format!("parameter{i}")) {
                        levels.clear_entry();
                        self.selected = Some(e.address);
                        self.feedback = None;
                    }
                }
            });
        }
        let entry = list
            .iter()
            .find(|e| Some(e.address) == self.selected)
            .unwrap_or(&list[0]);
        if self.selected.is_some_and(|a| a != entry.address) && self.draft.is_some() {
            ui.colored_label(GOLD, "Target changed · discard this proposal");
            if p.clicked(ui.button("Discard proposal"), "cancel_target") {
                self.draft = None;
            }
            return;
        }
        self.selected = Some(entry.address);
        let link_key = (r.id, entry.address.key);
        let other = crate::session::racks::stereo_peer(r, entry.address);
        if other.is_some() && (w.transient.is_none() || trimming) {
            let mut linked = self.linked.contains(&link_key);
            let link = ui.add_enabled(!locked, Checkbox::new(&mut linked, "Link FL and FR"));
            p.clicked(link.clone(), "link_pair");
            if link.changed() {
                levels.clear_entry();
                if linked {
                    self.linked.insert(link_key);
                } else {
                    self.linked.remove(&link_key);
                }
            }
            if linked {
                ui.small("Apply the same value to both channels.");
            }
        }
        if entry.address.key == Parameter::Trim
            && (w.transient.is_none() || trimming)
            && self.lease.is_none()
        {
            let peer = other
                .filter(|_| self.linked.contains(&link_key))
                .map(|a| a.processor);
            levels.trim(ui, p, r, entry.address.processor, peer);
            if levels.busy() || levels.typing() {
                self.feedback = None;
            }
            return;
        }
        let meta = Metadata::new(entry.address);
        ui.colored_label(
            TEXT,
            format!("Saved {}    {}", entry.label, display(entry.saved, meta)),
        );
        if self.pending.is_some() || p.status.pending {
            return;
        }
        if let Some(tmp) = &w.transient {
            if self.lease.as_ref() != Some(&tmp.ticket) {
                ui.colored_label(DIM, "Another client is adjusting this rack");
                if self.draft.is_some() && p.clicked(ui.button("Discard proposal"), "cancel_target")
                {
                    self.draft = None;
                }
                return;
            }
            self.buttons(
                ui,
                p,
                (tmp.address, tmp.peer),
                Some(tmp.target),
                false,
                true,
            );
            return;
        }
        if self.lease.is_some() {
            ui.colored_label(DIM, "Waiting for temporary target…");
            return;
        }
        if self
            .draft
            .as_ref()
            .is_some_and(|d| d.token != state.token())
        {
            ui.colored_label(GOLD, "Session changed · discard and review");
            if p.clicked(ui.button("Discard proposal"), "cancel_target") {
                self.draft = None;
            }
            return;
        }
        let mut text = self
            .draft
            .as_ref()
            .map(|d| d.text.clone())
            .unwrap_or_else(|| raw(entry.saved));
        let peer = other.filter(|_| self.linked.contains(&link_key));
        let old = text.clone();
        let mut reset = false;
        ui.push_id(entry.address, |ui| {
            if let Some((lo, hi)) = meta.range {
                let mut n = text
                    .parse::<f32>()
                    .ok()
                    .filter(|n| n.is_finite())
                    .unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.label("Proposed");
                    let field = ui.add(
                        TextEdit::singleline(&mut text)
                            .desired_width(92.)
                            .char_limit(24),
                    );
                    p.clicked(field, "value");
                    if meta.unit == Unit::Decibels {
                        ui.label("dB");
                    }
                });
                ui.spacing_mut().slider_width = (ui.available_width() - 10.).max(80.);
                let slider = ui.add(
                    Slider::new(&mut n, lo..=hi)
                        .clamping(SliderClamping::Edits)
                        .show_value(false)
                        .max_decimals(3),
                );
                if slider.changed() {
                    text = n.to_string();
                }
                p.clicked(slider, "slider");
                ui.colored_label(
                    DIM,
                    format!("{lo} to {hi}   ·   Default {}", display(meta.default, meta)),
                );
            } else {
                let mut on = text == "On";
                let check = ui.checkbox(&mut on, format!("Request {}", entry.label.to_lowercase()));
                if check.changed() {
                    text = raw(Value::Switch(on));
                }
                p.clicked(check, "switch");
            }
            if meta.unit == Unit::Decibels
                && let Some(Value::Number(db)) = value(&text, meta)
            {
                let color = if db > 0. { GOLD } else { DIM };
                ui.colored_label(
                    color,
                    format!("{:.1}% amplitude", 100. * 10f32.powf(db / 20.)),
                );
            }
            if p.clicked(ui.button("Reset to default"), "default") {
                reset = true;
                text = raw(meta.default);
            }
        });
        if old != text || reset {
            self.feedback = None;
            self.draft = (text != raw(entry.saved) || peer.is_some()).then(|| Draft {
                token: state.token(),
                text: text.clone(),
                reviewed: false,
            });
        }
        let Some(draft) = &mut self.draft else { return };
        let mut target = value(&draft.text, meta);
        if target.is_none() {
            ui.colored_label(Color32::LIGHT_RED, "Enter a finite value in range.");
        }
        if let (Parameter::Bypass, Some(Value::Switch(true))) = (entry.address.key, target)
            && entry.saved != Value::Switch(true)
        {
            let o = r
                .outputs
                .iter()
                .find(|o| o.port.id == entry.address.processor)
                .unwrap();
            let source = dry_name(r, o.dry_input);
            ui.colored_label(
                GOLD,
                format!("Bypass source · {source}. Skips processing and trim. Output mute and safety mute still win."),
            );
            p.clicked(
                ui.checkbox(&mut draft.reviewed, "I reviewed the bypass source"),
                "review_dry",
            );
            if !draft.reviewed {
                target = None;
            }
        }
        if meta.unit == Unit::Boolean && !state.diagnostic() {
            ui.colored_label(GOLD, "Safety mute remains enforced.");
        }
        self.buttons(
            ui,
            p,
            (entry.address, peer),
            target,
            meta.adjustable && w.binding.is_some(),
            false,
        );
    }

    pub fn status(&self, ui: &mut Ui) {
        if self.pending.is_some() {
            ui.colored_label(GOLD, "Pending · waiting for manager");
        } else if let Some((color, text)) = &self.feedback {
            ui.colored_label(*color, text);
        }
    }

    fn buttons(
        &mut self,
        ui: &mut Ui,
        p: &mut Patchbay,
        (address, peer): (Address, Option<Address>),
        target: Option<Value>,
        adjust: bool,
        held: bool,
    ) {
        let command =
            |v| serde_json::json!({"address":address,"values":[v],"peer":peer}).to_string();
        ui.horizontal_wrapped(|ui| {
            if p.clicked(ui.button("Cancel"), "cancel_target") {
                if held {
                    self.send(p, "rack-cancel", address.rack.to_string())
                } else {
                    self.draft = None;
                }
            }
            if adjust
                && p.clicked(
                    ui.add_enabled(target.is_some(), Button::new("Set temporary")),
                    "temporary",
                )
                && let Some(v) = target
            {
                self.send(p, "rack-adjust", command(v))
            }
            if p.clicked(
                ui.add_enabled(
                    target.is_some(),
                    Button::new(RichText::new("Save target").color(MINT)),
                ),
                "save_target",
            ) && let Some(v) = target
            {
                self.send(p, "rack-commit", command(v))
            }
        });
    }
}
