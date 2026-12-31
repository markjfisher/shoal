//! Editor for the wet lanes in front of the built-in mixer.
use super::*;
mod card;
mod catalog;
mod live;
pub(in crate::gui) mod modular;
#[cfg(feature = "lv2")]
mod native_editor;
#[cfg(feature = "lv2")]
pub(in crate::gui) use native_editor::Windows;
mod parameters;
mod values;
use crate::{gui::managed::Attachment, service::ipc};
use serde_json::{Value, json};
use shoal::plugins::{Catalog, Edit, Instance};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

type Levels = Arc<Mutex<Option<(Instant, Value)>>>;
#[derive(Default)]
pub(crate) struct Panel {
    pub mixer: bool,
    live: live::Live,
    parameters: parameters::Parameters,

    pub(super) modular: modular::Editor,
    pub(super) draft: Option<card::Draft>,
    expanded: std::collections::HashSet<KeyId>,
    preset_name: String,
    preview: Option<(KeyId, bool, String)>,
    pub(super) browse: bool,
    search: String,
    folder: String,
    candidate: Option<Instance>,
    catalog: catalog::Browser,
    unity: bool,
    selected: Option<KeyId>,
    field: Option<(KeyId, String)>,
    pub(in crate::gui) slot: Levels,
    pub shown: Value,
    remove: Option<KeyId>,
    message: String,
    operation_error: Option<String>,
    release_preview: bool,
    // Only cache text for the exact saved value, never a meter or confirmation.
    formatted: std::collections::HashMap<(KeyId, usize), (f32, String)>,
}
fn send(p: &mut Patchbay, edit: Edit) {
    let op = if matches!(
        edit,
        Edit::Set {
            temporary: true,
            ..
        }
    ) {
        "rack-plugin-adjust"
    } else {
        "rack-plugin"
    };
    let a = p.managed.as_mut().unwrap();
    let body = match &a.state {
        Some(s) if s.data["canvas_version"] == 2 => {
            crate::service::transfer::encode_edit(&edit, &s.doc)
        }
        _ => serde_json::to_string(&edit).unwrap(),
    };
    a.action = Some((op, body, false));
}
fn lane(r: &Rack, id: Option<KeyId>) -> &str {
    r.inputs
        .iter()
        .find(|i| Some(i.port.id) == id)
        .map_or("Silence", |i| &i.port.label)
}
fn cell(ui: &mut Ui, width: f32, text: &str, color: Color32) {
    let size = vec2(width.max(1.), 22.);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_width(size.x);
        ui.add(Label::new(RichText::new(text).color(color)).truncate())
            .on_hover_text(text);
    });
}

fn detail(ui: &mut Ui, label: &str, value: &str, copy: bool) {
    ui.horizontal(|ui| {
        let key = (ui.available_width() * 0.38).min(108.);
        cell(ui, key, label, DIM);
        let reserve = if copy {
            54. + ui.spacing().item_spacing.x
        } else {
            0.
        };
        cell(ui, ui.available_width() - reserve, value, TEXT);
        if copy
            && ui
                .add_sized([54., 22.], Button::new("Copy").small())
                .on_hover_text(format!("Copy {label}"))
                .clicked()
        {
            ui.ctx().copy_text(value.to_owned());
        }
    });
}

fn port_table(ui: &mut Ui, t: &Instance, plan: Option<&Rack>) {
    let width = ui.available_width();
    let show_id = width >= 280.;
    let available = width - 34. - ui.spacing().item_spacing.x * if show_id { 3. } else { 2. };
    let id_width = if show_id {
        (available * 0.27).min(164.)
    } else {
        0.
    };
    let bus_width = ((available - id_width) * 0.43).min(128.);
    let name_width = available - id_width - bus_width;
    let row = |ui: &mut Ui, dir: &str, name: &str, bus: &str, id: &str, color| {
        ui.horizontal(|ui| {
            cell(ui, 34., dir, DIM);
            cell(ui, name_width, name, color);
            cell(ui, bus_width, bus, color);
            if show_id {
                cell(ui, id_width, id, DIM);
            }
        })
        .response
    };
    row(ui, "Dir", "Port", "Role", "ID", DIM);
    ui.separator();
    let mut inputs = t.inputs.iter();
    let mut outputs = t.outputs.iter();
    for (i, pin) in t.plugin.ports.iter().enumerate() {
        let meta = t.plugin.metadata.as_ref().map(|m| &m.pins[i]);
        if !pin.audio && !meta.is_some_and(|m| m.kind == "sequence") {
            continue;
        }
        let id = t.plugin.key(i);
        let role = meta
            .map(|m| m.group.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(if pin.audio { "Audio" } else { "Events" });
        let dir = if pin.input { "In" } else { "Out" };
        row(ui, dir, &pin.name, role, &id, TEXT).on_hover_ui(|ui| {
            ui.label(format!("{} · {id}", pin.name));
            if let Some(m) = meta {
                for text in [&m.kind, &m.group, &m.unit, &m.designation] {
                    if !text.is_empty() {
                        ui.small(text);
                    }
                }
            }
        });
        if pin.audio
            && let Some(plan) = plan
        {
            if pin.input
                && let Some(src) = inputs.next()
            {
                detail(ui, "Reads", lane(plan, *src), false);
            }
            if !pin.input
                && let Some(dst) = outputs.next()
            {
                detail(ui, "Writes", lane(plan, Some(*dst)), false);
            }
        }
    }
}

fn latency(t: &Instance, i: usize) -> bool {
    let b = &t.plugin.ports[i];
    !b.input
        && !b.audio
        && (b.name.to_ascii_lowercase().contains("latency")
            || t.plugin
                .metadata
                .as_ref()
                .is_some_and(|l| l.pins[i].designation.ends_with("#latency")))
}
fn stopped(state: &State, rack: KeyId) -> bool {
    state.data["live_studio"].is_object()
        && state.racks.as_ref().is_some_and(|rs| {
            rs.workers
                .iter()
                .any(|w| w.id == rack && w.binding.is_none())
        })
}
impl Panel {
    // A drag spans many transient preview requests. Keep unrelated controls
    // stable until the final acknowledgement, with status on the edited row.
    pub(super) fn adjusting_parameter(&self) -> bool {
        self.draft.as_ref().and_then(card::Draft::target).is_some()
    }

    fn control_status(
        &self,
        _p: &Patchbay,
        t: &Instance,
        _index: usize,
        key: &str,
        stopped: bool,
    ) -> (Option<&'static str>, Option<f32>) {
        let id = t.id;
        let owner = id.to_string();
        let raw = self.live.raw(t, key);
        let report = &self.shown["display"][&owner][key];
        let actual = self.shown["readings"][&owner][key]
            .as_f64()
            .or_else(|| report[0].as_f64())
            .map(|v| v as f32);
        let mismatch = actual.filter(|v| !stopped && values::different(raw, *v));
        let status = if let Some(d) = self.draft.as_ref().filter(|a| a.matches(id, key)) {
            Some(if d.submitted { "Saving…" } else { "Editing" })
        } else {
            mismatch.map(|_| "Differs")
        };
        #[cfg(feature = "lv2")]
        let status = if _p.native.pending(id, _index) {
            Some("Saving…")
        } else {
            status
        };
        (status, mismatch)
    }

    pub(super) fn mode_blocker(&self) -> Option<&'static str> {
        self.draft
            .is_some()
            .then_some("Finish the processor adjustment before switching to view mode.")
    }

    // Keep one line per declared control output across telemetry gaps. Never
    // reuse the last number after an edit or a change of generation.
    fn feedback_row(&self, ui: &mut Ui, t: &Instance, i: usize, pending: bool) {
        if t.plugin
            .metadata
            .as_ref()
            .is_some_and(|l| l.pins[i].kind == "sequence")
        {
            return;
        }
        let (text, color) = self.reading_value(t, i, pending);
        let original = if latency(t, i) {
            "Reported latency"
        } else {
            &t.plugin.ports[i].name
        };
        let name = self.parameters.name(t, i, original);
        values::reading(ui, name, &text, color).on_hover_text(format!("{original}   {text}"));
    }
    fn reading_value(&self, t: &Instance, i: usize, pending: bool) -> (String, Color32) {
        let (name, suffix) = if latency(t, i) {
            ("Reported latency", " frames")
        } else {
            (t.plugin.ports[i].name.as_str(), "")
        };
        let key = t.plugin.key(i);
        let id = t.id.to_string();
        let raw = self.shown["readings"][&id][&key].as_f64();
        let display = &self.shown["display"][&id][&key];
        let text = display[1].as_str().unwrap_or("").trim();
        if name.eq_ignore_ascii_case("Sample Rate") && t.plugin.modern() {
            (format!("{} Hz", shoal::plugins::RATE), MINT)
        } else if !text.is_empty() && !pending {
            (values::pretty(name, text), MINT)
        } else if let Some(x) = raw
            && !pending
        {
            (format!("{x:.2}{suffix}"), MINT)
        } else {
            ("—".into(), DIM)
        }
    }
    pub fn new(ctx: &Context, a: &Attachment) -> Self {
        let panel = Self::default();
        let slot = Arc::downgrade(&panel.slot);
        let request = a.authority.message("studio-watch", None, None, false);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = ipc::exchange(request, |v| {
                *slot.upgrade().ok_or("Closed")?.lock().unwrap() = Some((Instant::now(), v));
                ctx.request_repaint();
                Ok(())
            });
            if let Some(slot) = slot.upgrade() {
                *slot.lock().unwrap() = None;
                ctx.request_repaint()
            }
        });
        panel
    }
    pub(super) fn refresh_levels(&mut self, main: &mut Ui, state: &State, r: &Rack, current: bool) {
        let rack = r.id;
        self.live.refresh(state, rack);
        self.shown = if current {
            Self::levels(&self.slot, state, rack)
        } else {
            Value::Null
        };
        main.ctx().request_repaint_after(Duration::from_millis(250));
    }
    fn levels(slot: &Levels, state: &State, rack: KeyId) -> Value {
        let k = rack.to_string();
        let s = &state.data["studio"];

        let native = state
            .diagnostic()
            .then(|| {
                state
                    .racks
                    .as_ref()?
                    .workers
                    .iter()
                    .find(|w| w.id == rack && w.binding.is_some())?
                    .generation
            })
            .flatten();
        let runner = &s["runners"][&k];
        slot.lock()
            .unwrap()
            .as_ref()
            .filter(|(at, v)| {
                at.elapsed() < Duration::from_millis(500)
                    && v["instance"] == state.data["instance"]
                    && v["racks"][&k]["stamp"] == state.data["sequence"]
                    && {
                        let report = &v["racks"][&k]["report"];
                        if let Some(generation) = native {
                            report["generation"] == generation
                                && report["source"] == "private-native"
                        } else {
                            !runner.is_null()
                                && report["generation"] == runner["generation"]
                                && report["offline"] == true
                        }
                    }
            })
            .map(|(_, v)| v["racks"][&k]["report"].clone())
            .unwrap_or_default()
    }
    pub(super) fn native_levels(&self, ui: &mut Ui, r: &Rack, label: &str) {
        let v = &self.shown;
        if v["source"] != "private-native" || !v["meters"].is_object() {
            ui.colored_label(GOLD, format!("{label}   ·   No current levels"));
            return;
        }
        let peak = |x: f64| {
            if x > 0. {
                format!("{:.1} dBFS", 20. * x.log10())
            } else {
                "Silence".into()
            }
        };
        let highest = v["meters"]["outputs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| m["peak"].as_f64())
            .fold(0., f64::max);
        ui.colored_label(
            MINT,
            format!(
                "{label}   ·   Peak {}{}",
                peak(highest),
                if v["ramping"] == true {
                    "   ·   Ramping"
                } else {
                    ""
                }
            ),
        )
        .on_hover_ui(|ui| {
            ui.label(format!(
                "48 kHz   ·   Applied {} at local frame {}",
                v["applied"], v["applied_at"]
            ));
            for (side, labels) in [
                (
                    "inputs",
                    r.inputs.iter().map(|p| &p.port.label).collect::<Vec<_>>(),
                ),
                ("outputs", r.outputs.iter().map(|p| &p.port.label).collect()),
            ] {
                ui.strong(side);
                for (i, label) in labels.iter().enumerate() {
                    let m = &v["meters"][side][i];
                    if let (Some(x), Some(y)) = (m["peak"].as_f64(), m["rms"].as_f64()) {
                        ui.label(format!(
                            "{label}   ·   Peak {}   ·   RMS {}",
                            peak(x),
                            peak(y)
                        ));
                    }
                }
            }
        });
    }
    pub fn show(
        &mut self,
        main: &mut Ui,
        side: &mut Ui,
        p: &mut Patchbay,
        state: &State,
        r: &Rack,
        current: bool,
    ) {
        let rack = r.id;
        let k = rack.to_string();
        let s = &state.data["studio"];
        let temp = &s["temporary"][&k];
        let output_edit = current && p.enabled && !p.status.pending;
        let ready = output_edit && p.managed.as_ref().is_some_and(|a| a.action.is_none());
        let list = state
            .doc
            .chains
            .iter()
            .flatten()
            .find(|c| c.rack == rack)
            .map_or(&[][..], |c| &c.processors[..]);
        let chain = state.doc.chains.iter().flatten().find(|c| c.rack == rack);
        if let Some(c) = chain {
            self.modular.track_parameter(p, c);
            if c.network.is_none() {
                main.horizontal(|ui| {
                    self.modular
                        .history_buttons(ui, p, c, ready && temp.is_null())
                });
            }
        }
        self.formatted
            .retain(|(id, _), _| list.iter().any(|t| t.id == *id));
        if !self.modular.initialized {
            self.modular.initialized = true;
            self.modular.graph =
                chain.is_some_and(|c| c.network.is_some()) || state.doc.schema >= 5;
        }
        let target = list
            .iter()
            .find(|t| Some(t.id) == self.selected)
            .or_else(|| list.first());
        if self.selected.is_none()
            || !p.status.pending
                && p.managed.as_ref().is_some_and(|a| a.action.is_none())
                && self.candidate.is_none()
        {
            self.selected = target.map(|t| t.id);
        }
        if self
            .candidate
            .as_ref()
            .is_some_and(|t| list.iter().any(|i| t.id == i.id))
        {
            self.candidate = None;
        }
        // Managed completions are delivered for one frame only.
        if p.status.failed || p.status.unknown {
            self.operation_error =
                Some(p.status.lines.first().cloned().unwrap_or_else(|| {
                    "Change unconfirmed. Check the rack before retrying.".into()
                }));
        } else if p.status.id != 0 || p.status.pending {
            self.operation_error = None;
        }
        if let Some(error) = &self.operation_error
            && main
                .horizontal_wrapped(|ui| {
                    ui.colored_label(GOLD, error);
                    ui.small_button("Dismiss").clicked()
                })
                .inner
        {
            self.operation_error = None;
        }
        if !self.message.is_empty() {
            main.colored_label(GOLD, &self.message);
        }
        if state.offline_failure(rack).is_none()
            && let Some(e) = s["faults"][&k].as_str()
        {
            main.horizontal(|ui| {
                ui.colored_label(Color32::LIGHT_RED, format!("Output unavailable   /   {e}"));
                if p.clicked(
                    ui.add_enabled(ready && s["scanning"] == false, Button::new("Recover")),
                    "plugin_recover",
                ) {
                    send(p, Edit::Recover { rack })
                }
            });
        }
        if !self.browse && self.modular.graph {
            let unmapped: Vec<_> = r
                .outputs
                .iter()
                .filter(|o| !o.bypass && o.sends.is_empty())
                .map(|o| o.port.label.as_str())
                .collect();
            if !unmapped.is_empty() {
                main.horizontal_wrapped(|ui| {
                    let label = match unmapped.as_slice() {
                        [one] => format!("No mixer sends · {one}"),
                        [a, b] => format!("No mixer sends · {a}, {b}"),
                        _ => format!("{} outputs have no mixer sends", unmapped.len()),
                    };
                    ui.colored_label(GOLD, label)
                        .on_hover_text(unmapped.join(", "));
                    if ui
                        .add_enabled(temp.is_null(), Button::new("Open Mixer"))
                        .clicked()
                    {
                        self.modular.leave_canvas();
                        self.mixer = true;
                    }
                });
            }
        }
        if !self.browse && (self.modular.graph || chain.is_some_and(|c| c.network.is_some())) {
            let mut editor = std::mem::take(&mut self.modular);
            editor.show(self, main, side, p, state, r, chain, ready, temp.is_null());
            self.modular = editor;
            return;
        }
        main.horizontal_wrapped(|ui| {
            ui.heading(if self.browse {
                "Add processor"
            } else {
                "Processing chain"
            });
            if p.clicked(
                ui.add_enabled(
                    ready && temp.is_null(),
                    Button::new(if self.browse {
                        "‹  Back to chain"
                    } else {
                        "+  Add processor"
                    }),
                ),
                "plugin_add",
            ) {
                self.browse = !self.browse;
                self.candidate = None;
                self.search.clear();
                self.message.clear();
                self.remove = None;
            }
            ui.colored_label(
                DIM,
                if p.status.pending {
                    "Pending confirmation…"
                } else if !p.enabled {
                    "Read only"
                } else {
                    "Edits save independently of layout"
                },
            );
        });
        if self.browse {
            let Ok(c) = serde_json::from_value::<Catalog>(s["catalog"].clone()) else {
                return;
            };
            self.browser(
                main,
                side,
                p,
                r,
                &c,
                state,
                ready && s["scanning"] == false && temp.is_null(),
                list.is_empty(),
            );
            return;
        }
        ScrollArea::vertical().id_salt("chain").show(main, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(DIM, "INPUT");
                for i in &r.inputs {
                    ui.colored_label(channel_color(i.port.channel.as_deref()), &i.port.label);
                }
            });
            if list.is_empty() {
                ui.label("Add a gain, suppressor or compressor to process the input before mixing.");
            }
            for (n,t) in list.iter().enumerate() {
                let active=Some(t.id)==self.selected;
                let enabled=ready&&temp.is_null();
                Frame::new().fill(PANEL).stroke(Stroke::new(1.,if active{MINT}else{BG}))
                    .corner_radius(8).inner_margin(13).show(ui,|ui|{
                    ui.set_min_width(ui.available_width());
                    ui.horizontal_wrapped(|ui|{
                        ui.colored_label(DIM,format!("{:02}",n+1));
                        let button=ui.selectable_label(active,RichText::new(&t.plugin.name).size(18.).strong());
                        if p.clicked(button,&format!("instance{n}")){
                            self.selected=Some(t.id);
                            self.remove=None;
                            self.field=None;
                        }
                        ui.colored_label(DIM,&t.plugin.format);
                        let open=self.expanded.contains(&t.id);
                        if p.clicked(ui.button(if open{"Collapse"}else{"Expand"}),&format!("expand{n}")){
                            if open{self.expanded.remove(&t.id);}else{self.expanded.insert(t.id);self.selected=Some(t.id);}
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                            if self.remove==Some(t.id){
                                if p.clicked(ui.add_enabled(enabled,Button::new("Remove now")),"plugin_remove"){
                                    send(p,Edit::Remove{rack,id:t.id});
                                    self.remove=None;
                                    self.selected=list.iter().find(|x|x.id!=t.id).map(|x|x.id);
                                }
                                if ui.button("Keep").clicked(){self.remove=None}
                            }else{
                                if p.clicked(ui.add_enabled(enabled,Button::new("Remove…")),&format!("remove{n}")){
                                    self.remove=Some(t.id)
                                }
                                for (name,to) in [("Down",n+1),("Up",n.wrapping_sub(1))]{
                                    let b=ui.add_enabled(enabled&&to<list.len(),Button::new(name));
                                    if p.clicked(b,&format!("{name}{n}")){
                                        send(p,Edit::Move{rack,id:t.id,to})
                                    }
                                }
                            }
                        });
                    });
                    let open=self.expanded.contains(&t.id);
                    self.inline(ui,p,state,enabled,t,n,open);
                    if !open{return}
                    let from=t.inputs.iter().map(|id|lane(r,*id)).collect::<Vec<_>>().join(", ");
                    let to=t.outputs.iter().map(|id|lane(r,Some(*id))).collect::<Vec<_>>().join(", ");
                    ui.colored_label(DIM,format!("Reads   {from}     /     Writes   {to}"));
                });
            }
            ui.separator();
            ui.horizontal_wrapped(|ui|{
                ui.heading("Mixer output");
                if let Some(frames)=self.shown["frames"].as_u64(){
                    ui.colored_label(MINT,format!("{:.1} s",frames as f64/48000.));
                }else{
                    ui.colored_label(DIM,if state.diagnostic(){"Awaiting current levels"}else{"No current synthetic levels"});
                }
            });
            for (n,o) in r.outputs.iter().enumerate(){
                ui.horizontal_wrapped(|ui|{
                    ui.colored_label(channel_color(o.port.channel.as_deref()),&o.port.label);
                    if o.bypass{
                        ui.colored_label(GOLD,"Dry bypass");
                    }else if o.sends.is_empty(){
                        ui.colored_label(GOLD,"No sends · map in Mixer");
                    }else{
                        for send in &o.sends{
                            let name=r.stages.iter().position(|s|s.id==send.source)
                                .map(|i|format!("Stage {}",i+1))
                                .unwrap_or_else(||lane(r,Some(send.source)).to_owned());
                            ui.label(format!("{} × {}",name,send.coefficient));
                        }
                    }
                    if let Some(peak)=self.shown["meters"]["outputs"][n]["peak"].as_f64(){
                        let db=20.*peak.log10();
                        ui.add(ProgressBar::new(((db+60.)/60.).clamp(0.,1.) as f32)
                            .desired_width(140.).fill(if peak>1.{GOLD}else{MINT}));
                        ui.label(if peak==0.{"Silence".into()}else{format!("{db:.1} dBFS peak")});
                    }
                    let b=ui.add_enabled(output_edit,Button::new(if o.mute{"Unmute"}else{"Mute"}));
                    if p.clicked(b,&format!("offline_mute{n}")){
                        let arg=json!({"address":{"rack":rack,"processor":o.port.id,"key":"mute"},"values":[!o.mute]});
                        p.managed.as_mut().unwrap().action=Some(("rack-commit",arg.to_string(),false))
                    }
                });
            }

        });
        ScrollArea::vertical().id_salt("controls").show(side, |ui| {
            if let Some(t) = target {
                self.controls(ui, p, state, rack, t, ready, None)
            } else {
                ui.heading("Inspector");
                ui.label("Choose a processor to edit its saved controls.");
            }
        });
    }
    #[allow(clippy::too_many_arguments)]
    fn controls(
        &mut self,
        ui: &mut Ui,
        p: &mut Patchbay,
        state: &State,
        rack: KeyId,
        t: &Instance,
        ready: bool,
        title: Option<&str>,
    ) {
        let id = t.id;
        if title != Some(t.plugin.name.as_str()) {
            ui.heading(&t.plugin.name);
        }
        ui.colored_label(DIM, format!("{}   ·   {}", t.plugin.format, t.plugin.maker));
        #[cfg(feature = "lv2")]
        if t.plugin
            .metadata
            .as_ref()
            .is_some_and(|m| m.editor != Some(false))
        {
            let mut windows = std::mem::take(&mut p.native);
            windows.button(
                ui,
                p,
                state,
                t,
                (rack, &self.slot),
                (ready || (p.enabled && p.status.pending))
                    && state.data["studio"]["temporary"][rack.to_string()].is_null(),
            );
            p.native = windows;
        }
        #[cfg(feature = "lv2")]
        let ready = ready && !p.native.syncing(t.id);
        self.live.status(ui, p, rack, ready);
        ui.collapsing(format!("{} identity & state", t.plugin.format), |ui| {
            let plugin = &t.plugin;
            ui.spacing_mut().item_spacing = vec2(6., 3.);
            ui.spacing_mut().button_padding = vec2(5., 2.);
            detail(ui, "Name", &plugin.name, false);
            detail(ui, "Format", &plugin.format, false);
            detail(ui, "Maker", &plugin.maker, false);
            detail(ui, "Plugin ID", &plugin.label, true);
            detail(ui, "Instance ID", &id.to_string(), true);
            if plugin.metadata.is_none() {
                detail(ui, "UID", &plugin.uid.to_string(), true);
            }
            detail(ui, "SHA-256", &plugin.sha256, true);
            match catalog::path(state, t) {
                Ok(path) => detail(ui, "Path", &path.display().to_string(), true),
                Err(reason) => {
                    ui.colored_label(GOLD, reason);
                }
            }
            let (edit, read) = self.parameters.counts(p, state, t);
            ui.separator();
            detail(
                ui,
                "Audio",
                &format!(
                    "{} in · {} out",
                    plugin.audio(true).count(),
                    plugin.audio(false).count()
                ),
                false,
            );
            if plugin.modern() {
                detail(
                    ui,
                    "MIDI",
                    if plugin.midi() { "Input" } else { "None" },
                    false,
                );
            }
            detail(
                ui,
                "Parameters",
                &format!("{edit} editable · {read} read only"),
                false,
            );
            if t.state.is_empty() {
                detail(ui, "State", "No saved properties", false);
            }
            for (key, prop) in &t.state {
                let value = if prop.kind.starts_with("bytes-v1")
                    && let Some(hex) = prop.value.as_str()
                {
                    format!("{} bytes", hex.len() / 2)
                } else {
                    prop.kind.clone()
                };
                let label = match key.as_str() {
                    "component" => "Component",
                    "controller" => "Controller",
                    "clap" => "CLAP state",
                    other => other,
                };
                detail(ui, label, &value, false);
            }
            ui.collapsing("Port details", |ui| {
                let plan = state
                    .doc
                    .racks
                    .iter()
                    .flatten()
                    .find(|d| d.plan.id == rack)
                    .map(|d| &d.plan);
                port_table(ui, t, plan);
            });
        });
        let tmp = &state.data["studio"]["temporary"][rack.to_string()];
        let stopped = stopped(state, rack);
        ui.separator();

        let order = self
            .parameters
            .order(ui, p, state, t, false)
            .unwrap_or_else(|| {
                (0..t.plugin.ports.len())
                    .filter(|&i| t.plugin.editable(i))
                    .collect()
            });
        if !order.is_empty() {
            values::row(ui, "Parameter", "Value", None, None);
        }
        for i in order {
            self.inspector_row(ui, p, t, i, stopped);
            if t.plugin.editable(i)
                && self
                    .field
                    .as_ref()
                    .is_some_and(|(a, k)| *a == id && *k == t.plugin.key(i))
            {
                let shown = self.display_value(t, i);
                ui.add_enabled_ui(ready || self.draft.is_some(), |ui| {
                    self.parameter(ui, p, state, t, i, None, &shown)
                });
            }
        }
        ui.separator();
        ui.collapsing(
            if stopped {
                "Offline diagnostics"
            } else {
                "Processor readings"
            },
            |ui| {
                if stopped {
                    ui.small("Offline test signal only. No live audio.");
                }
                if let Ok(report) = serde_json::from_value::<shoal::latency::Report>(
                    self.shown["timing"]["reports"][t.id.to_string()].clone(),
                ) {
                    let label = |n: u32| {
                        format!(
                            "{n} frames · {:.2} ms",
                            n as f64 * 1000. / shoal::plugins::RATE as f64
                        )
                    };
                    ui.colored_label(
                        if report.effective.is_some() {
                            MINT
                        } else {
                            GOLD
                        },
                        format!(
                            "Latency · {} {}",
                            report.source,
                            report.frames.map(label).unwrap_or_default()
                        ),
                    );
                    if report.overridden || report.frames != report.effective {
                        ui.small(format!(
                            "{} · {}",
                            if report.overridden {
                                "Manual override"
                            } else {
                                "Used for alignment"
                            },
                            report
                                .effective
                                .map(label)
                                .unwrap_or_else(|| "Unknown".into())
                        ));
                    }
                    ui.small("Adjust in Sends · Latency");
                } else if let Some(n) =
                    self.shown["readings"][t.id.to_string()]["latency_frames"].as_u64()
                {
                    ui.colored_label(MINT, format!("Reported latency · {n} frames"));
                } else if let Some(n) = t.plugin.metadata.as_ref().and_then(|m| m.latency) {
                    ui.colored_label(MINT, format!("Initial latency · {n} frames"));
                } else if !(0..t.plugin.ports.len()).any(|i| latency(t, i)) {
                    ui.colored_label(DIM, "Latency unreported");
                }
                ui.separator();
                let compact = self.parameters.readings(ui, t);
                for (i, _) in t
                    .plugin
                    .ports
                    .iter()
                    .enumerate()
                    .filter(|(i, b)| !b.audio && !b.input && (!compact || latency(t, *i)))
                {
                    self.feedback_row(ui, t, i, p.status.pending);
                }
            },
        );
        if state.doc.schema >= 4 {
            ui.add_enabled_ui(ready && tmp.is_null(), |ui| self.presets(ui, p, t, rack));
        } else if state.data["studio"]["lv2"] == true {
            upgrade(ui, p, state, ready && tmp.is_null());
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn browser(
        &mut self,
        ui: &mut Ui,
        side: &mut Ui,
        p: &mut Patchbay,
        r: &Rack,
        c: &Catalog,
        state: &State,
        ready: bool,
        empty: bool,
    ) {
        let rack = r.id;
        ui.horizontal_wrapped(|ui| {
            p.clicked(
                ui.add(
                    TextEdit::singleline(&mut self.search)
                        .hint_text("Search name, maker or label")
                        .desired_width(300.),
                ),
                "plugin_search",
            );
            for (name, label, retry) in [
                ("rescan", "Rescan", false),
                ("retry", "Retry quarantined", true),
            ] {
                if p.clicked(ui.add_enabled(ready, Button::new(label)), name) {
                    send(
                        p,
                        Edit::Scan {
                            folder: None,
                            retry,
                        },
                    );
                    self.candidate = None
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            p.clicked(
                ui.add(
                    TextEdit::singleline(&mut self.folder)
                        .hint_text("Plugin folder")
                        .desired_width(300.),
                ),
                "plugin_folder",
            );
            if state.data["studio"]["lv2"] == true {
                for (format, clap) in [("VST3", false), ("CLAP", true)] {
                    if ui
                        .add_enabled(
                            ready && !self.folder.is_empty(),
                            Button::new(format!("Trust {format} folder")),
                        )
                        .clicked()
                    {
                        send(
                            p,
                            Edit::EffectFolder {
                                folder: self.folder.clone().into(),
                                forget: false,
                                clap,
                            },
                        );
                        self.folder.clear();
                        self.candidate = None;
                    }
                }
            }
            if state.data["studio"]["lv2"] == true
                && p.clicked(
                    ui.add_enabled(
                        ready && !self.folder.is_empty(),
                        Button::new("Trust LV2 folder"),
                    ),
                    "add_lv2",
                )
            {
                send(
                    p,
                    Edit::Lv2Folder {
                        folder: self.folder.clone().into(),
                        forget: false,
                    },
                );
                self.folder.clear();
                self.candidate = None;
            }
            if p.clicked(
                ui.add_enabled(
                    ready && !self.folder.is_empty(),
                    Button::new("Trust LADSPA folder"),
                ),
                "add_folder",
            ) {
                send(
                    p,
                    Edit::Scan {
                        folder: Some(self.folder.clone().into()),
                        retry: false,
                    },
                );
                self.folder.clear();
                self.candidate = None;
            }
        });
        ui.colored_label(
            DIM,
            "Trusted folders apply to all sessions on this profile. Plugins run with your user permissions.",
        );
        let meta = &state.data["studio"]["catalog"];
        let limits = &meta["limits"];
        let used = meta["used"].as_u64().unwrap_or_default();
        let budget = limits["bytes"].as_u64().unwrap_or_default().max(1);
        if let Some(reasons) = meta["exhausted"].as_array().filter(|v| !v.is_empty()) {
            let why = reasons
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            ui.colored_label(GOLD,format!("Discovery capacity reached ({why}) · {} libraries skipped. Remove unused search folders and rescan.", meta["skipped"]));
        }
        if state.data["studio"]["scanning"] == true {
            ui.colored_label(GOLD, "Scanning · previous results remain available");
        }
        ui.collapsing(
            format!("Folders & scan notes   /   {}", meta["notes"]),
            |ui| {
                ui.label(format!("Libraries {} / {}   ·   Plugins {} / {}",meta["libraries"],limits["libraries"],meta["count"],limits["entries"]));
                ui.add(ProgressBar::new(used as f32/budget as f32).text(format!("Metadata {:.2} / {} MiB · {:.1}%",used as f64/1048576.,budget/1048576,100.*used as f64/budget as f64)));
                if meta["notes"].as_u64().unwrap_or_default()>c.diagnostics.len() as u64{ui.label("Showing the first 32 scan notes");}
                ScrollArea::vertical().max_height(135.).show(ui, |ui| {
                    for example in meta["examples"].as_array().into_iter().flatten() {
                        ui.colored_label(GOLD, format!("Skipped · {}",example.as_str().unwrap_or_default()));
                    }
                    ui.label("System folders · ~/.ladspa · LADSPA_PATH");
                    for (n,path) in c.folders.iter().enumerate() {
                        ui.horizontal_wrapped(|ui|{
                            ui.label(path.display().to_string());
                            let button=ui.add_enabled(ready,Button::new("Forget folder")).on_hover_text("Remove from custom search paths and rescan. Affected racks may lose output.");
                            if p.clicked(button,&format!("forget_folder{n}")){
                                self.candidate=None;
                                send(p,Edit::ForgetFolder{folder:path.clone()});
                            }
                        });
                    }
                    if state.data["studio"]["lv2"]==true{
                        for (name,clap,dirs) in [("VST3",false,&c.vst3_folders),("CLAP",true,&c.clap_folders)]{
                            ui.label(format!("System folders · ~/.{} · {name}_PATH",name.to_lowercase()));
                            for dir in dirs{ui.horizontal_wrapped(|ui|{
                                ui.label(dir.display().to_string());
                                if ui.add_enabled(ready,Button::new(format!("Forget {name} folder"))).clicked(){
                                    self.candidate=None;send(p,Edit::EffectFolder{folder:dir.clone(),forget:true,clap});
                                }
                            });}
                        }
                        ui.label("System bundles · ~/.lv2 · LV2_PATH");
                        for (n,path) in c.lv2_folders.iter().enumerate(){
                            ui.horizontal_wrapped(|ui|{
                                ui.label(path.display().to_string());
                                if p.clicked(ui.add_enabled(ready,Button::new("Forget LV2 folder")),&format!("forget_lv2{n}")){
                                    self.candidate=None;send(p,Edit::Lv2Folder{folder:path.clone(),forget:true});
                                }
                            });
                        }
                    }
                    for e in &c.diagnostics {
                        ui.colored_label(GOLD, e);
                    }
                });
            },
        );
        if !ready {
            ui.colored_label(GOLD, "Waiting for discovery or edit access");
        }
        let loaded = self.catalog.refresh(ui, p, meta, &mut self.candidate);
        let rows = self.catalog.rows.clone();
        let query = self.search.to_lowercase();
        let visible: Vec<_> = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.search.contains(&query))
            .collect();
        if visible.is_empty() && !self.catalog.busy() && state.data["studio"]["scanning"] == false {
            ui.label("No matching plugins · check search terms, folders and scan notes");
        }
        ScrollArea::vertical()
            .id_salt("catalog")
            .show_rows(ui, 58., visible.len(), |ui, range| {
                for &(n, row) in &visible[range] {
                    let d = &row.info;
                    let b = ui
                        .add_enabled(
                            !d.ambiguous && !self.catalog.busy(),
                            Button::new(row.text.as_str())
                                .truncate()
                                .selected(self.catalog.selected == Some(n))
                                .min_size(vec2(ui.available_width(), 58.)),
                        )
                        .on_hover_text(format!("ID {} · {}", d.uid, d.sha256));
                    if p.clicked(b, &format!("pick_{}", d.label)) {
                        self.candidate = None;
                        self.catalog.request(ui, p, Some(n));
                    }
                }
            });
        if let Some(d) = loaded.as_ref() {
            let Ok(id) = crate::session::uuid()
                .and_then(|s| serde_json::from_value(json!(s)).map_err(|e| e.to_string()))
            else {
                self.message = "Cannot allocate processor identity".into();
                return;
            };
            let n = d.audio(true).count();
            let m = d.audio(false).count();
            let main = d.metadata.as_ref().filter(|_| d.modern()).map(|m| {
                m.pins
                    .iter()
                    .take(n)
                    .take_while(|p| p.group == "main")
                    .count()
            });
            let matching = main.unwrap_or(n) == m
                && m == r.inputs.len()
                && (m == 1
                    || m == 2
                        && r.inputs[0].port.channel.as_deref() == Some("FL")
                        && r.inputs[1].port.channel.as_deref() == Some("FR")
                        && [true, false].into_iter().all(|input| {
                            let mut ports = d.audio(input);
                            let left = &ports.next().unwrap().name;
                            let right = &ports.next().unwrap().name;
                            (left.ends_with("(Left)")
                                || left.ends_with("(L)")
                                || left.ends_with(" L"))
                                && (right.ends_with("(Right)")
                                    || right.ends_with("(R)")
                                    || right.ends_with(" R"))
                        }));
            let lane = |i: usize| {
                if matching && i < m
                    || i == 0
                        && r.inputs.len() == 1
                        && m == 1
                        && n == 2
                        && d.audio(true)
                            .nth(1)
                            .is_some_and(|p| p.name.to_lowercase().contains("sidechain"))
                {
                    Some(r.inputs[i].port.id)
                } else {
                    None
                }
            };
            self.candidate = Some(Instance {
                state: Default::default(),
                presets: Default::default(),
                id,
                plugin: d.clone(),
                controls: Instance::defaults(d),
                inputs: (0..n).map(lane).collect(),
                outputs: (0..m).map(|i| lane(i).unwrap_or(KeyId(0))).collect(),
            });
            self.unity = false;
        }
        ScrollArea::vertical().id_salt("insert").show(side, |ui| {
            let Some(t) = &mut self.candidate else {
                if self.catalog.busy() {
                    ui.spinner();
                    return;
                }
                ui.heading("Choose a processor");
                ui.label("Select a result to review its audio ports and insertion point.");
                return;
            };
            ui.heading(&t.plugin.name);
            if let Some(c) = state
                .doc
                .chains
                .iter()
                .flatten()
                .find(|c| c.rack == r.id && c.network.is_some())
            {
                if self.modular.plugin(ui, p, c, t, ready, r) {
                    self.selected = Some(t.id);
                    self.browse = false;
                    self.candidate = None;
                    self.field = None;
                }
                return;
            }
            if t.plugin.metadata.is_some() && state.doc.schema == 3 {
                upgrade(ui, p, state, ready);
                return;
            }
            ui.colored_label(DIM, "Append before the mixer");
            for input in [true, false] {
                ui.colored_label(MINT, if input { "Read lanes" } else { "Replace lanes" });
                for (i, b) in t.plugin.audio(input).enumerate() {
                    let mut key = if input {
                        t.inputs[i]
                    } else {
                        Some(t.outputs[i])
                    };
                    ui.label(&b.name);
                    ComboBox::from_id_salt((input, i))
                        .selected_text(if key == Some(KeyId(0)) {
                            "Choose…"
                        } else {
                            lane(r, key)
                        })
                        .show_ui(ui, |ui| {
                            if input {
                                ui.selectable_value(&mut key, None, "Silence");
                            }
                            for v in &r.inputs {
                                ui.selectable_value(&mut key, Some(v.port.id), &v.port.label);
                            }
                        });
                    if input {
                        t.inputs[i] = key
                    } else {
                        t.outputs[i] = key.unwrap()
                    }
                }
            }
            if empty && let Some(sources) = r.default_returns() {
                ui.separator();
                p.clicked(
                    ui.checkbox(&mut self.unity, "Connect returns to mixer outputs"),
                    "plugin_map",
                );
                for (source, o) in sources.into_iter().zip(&r.outputs) {
                    ui.label(format!(
                        "{} to {}   × 1",
                        lane(r, Some(source)),
                        o.port.label
                    ));
                }
            } else {
                self.unity = false
            }
            ui.colored_label(DIM, "Existing mute and dry paths stay unchanged.");
            // Browser selection requires an unambiguous row in this generation.
            // The service resolves the exact descriptor again before insertion.
            let valid = t.validate(r);
            if let Err(e) = &valid {
                ui.colored_label(GOLD, e);
            }
            if p.clicked(
                ui.add_enabled(ready && valid.is_ok(), Button::new("Insert & save")),
                "plugin_insert",
            ) {
                self.selected = Some(t.id);
                if t.controls.len() > 1 {
                    self.expanded.insert(t.id);
                }
                send(
                    p,
                    Edit::Insert {
                        rack,
                        instance: Box::new(t.clone()),
                        unity: self.unity,
                    },
                );
                self.browse = false;
                self.field = None;
            }
        });
    }
}
fn upgrade(ui: &mut Ui, p: &mut Patchbay, state: &State, ready: bool) {
    ui.separator();
    ui.strong("Enable LV2 & presets");
    ui.label("Upgrade this session from schema 3 to 4. All racks, IDs and routes stay unchanged. Older builds cannot open the new version.");
    ui.label("The previous revision becomes the rolling backup. Keep a separate export for older builds.");
    if p.clicked(
        ui.add_enabled(ready, Button::new("Upgrade session")),
        "upgrade",
    ) {
        send(
            p,
            Edit::Upgrade {
                uuid: state.doc.uuid.clone(),
                revision: state.doc.revision,
            },
        )
    }
}
