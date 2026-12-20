//! Editor for the wet lanes in front of the built-in mixer.
use super::*;
use crate::{gui::managed::Attachment, service::ipc};
use serde_json::{Value, json};
use shoal::plugins::{Catalog, Edit, Instance, can_map};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct Panel {
    pub mixer: bool,
    browse: bool,
    search: String,
    folder: String,
    candidate: Option<Instance>,
    unity: bool,
    selected: Option<KeyId>,
    field: Option<(KeyId, String, String, String)>,
    slot: Arc<Mutex<Option<(Instant, Value)>>>,
    pub shown: Value,
    remove: Option<KeyId>,
    message: String,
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
    p.managed.as_mut().unwrap().action = Some((op, serde_json::to_string(&edit).unwrap(), false));
}
fn lane(r: &Rack, id: Option<KeyId>) -> &str {
    r.inputs
        .iter()
        .find(|i| Some(i.port.id) == id)
        .map_or("Silence", |i| &i.port.label)
}
impl Panel {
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
        let runner = &s["runners"][&k];
        let temp = &s["temporary"][&k];
        let ready = current && p.enabled && !p.status.pending;
        self.shown = self
            .slot
            .lock()
            .unwrap()
            .as_ref()
            .filter(|(at, v)| {
                current
                    && at.elapsed() < Duration::from_millis(500)
                    && v["instance"] == state.data["instance"]
                    && v["racks"][&k]["stamp"] == state.data["sequence"]
                    && v["racks"][&k]["report"]["generation"] == runner["generation"]
                    && !runner.is_null()
            })
            .map(|(_, v)| v["racks"][&k]["report"].clone())
            .unwrap_or_default();
        main.ctx().request_repaint_after(Duration::from_millis(250));
        let list = state
            .doc
            .chains
            .iter()
            .flatten()
            .find(|c| c.rack == rack)
            .map_or(&[][..], |c| &c.processors[..]);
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
        if p.status.failed || p.status.unknown {
            main.colored_label(GOLD, p.status.lines.first().cloned().unwrap_or_default());
        }
        if !self.message.is_empty() {
            main.colored_label(GOLD, &self.message);
        }
        if let Some(e) = s["faults"][&k].as_str() {
            main.horizontal_wrapped(|ui| {
                ui.colored_label(Color32::LIGHT_RED, format!("Output unavailable   /   {e}"));
                if p.clicked(
                    ui.add_enabled(ready && s["scanning"] == false, Button::new("Recover")),
                    "plugin_recover",
                ) {
                    send(p, Edit::Recover { rack })
                }
            });
        }
        if !temp.is_null() {
            let name = list
                .iter()
                .find(|t| temp["id"] == t.id.to_string())
                .and_then(|t| {
                    let i = temp["key"]
                        .as_str()?
                        .strip_prefix('p')?
                        .parse::<usize>()
                        .ok()?;
                    Some(t.plugin.ports.get(i)?.name.as_str())
                })
                .unwrap_or("Adjustment");
            main.horizontal_wrapped(|ui| {
                ui.colored_label(
                    GOLD,
                    format!(
                        "Temporary   /   {}   ·   {}   /   expires after 30 s or on close",
                        name, temp["value"]
                    ),
                );
                if p.clicked(
                    ui.add_enabled(ready, Button::new("Cancel adjustment")),
                    "plugin_cancel",
                ) {
                    send(p, Edit::Cancel { rack });
                    self.field = None
                }
            });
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
                if !p.enabled {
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
                        if t.controls.len()==1{
                            let value=t.controls.values().next().unwrap();
                            ui.colored_label(MINT,format!("{}   {value}",t.plugin.ports.iter().find(|b|b.editable()).unwrap().name));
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
                    let from=t.inputs.iter().map(|id|lane(r,*id)).collect::<Vec<_>>().join(", ");
                    let to=t.outputs.iter().map(|id|lane(r,Some(*id))).collect::<Vec<_>>().join(", ");
                    ui.colored_label(DIM,format!("Reads   {from}     /     Writes   {to}"));
                });
            }
            ui.separator();
            ui.horizontal_wrapped(|ui|{
                ui.heading("Mixer output");
                if let Some(frames)=self.shown["frames"].as_u64(){
                    ui.colored_label(MINT,format!("Offline   /   {:.1} s",frames as f64/48000.));
                }else{
                    ui.colored_label(DIM,"No current synthetic levels");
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
                    let b=ui.add_enabled(ready,Button::new(if o.mute{"Unmute offline"}else{"Mute offline"}));
                    if p.clicked(b,&format!("offline_mute{n}")){
                        let arg=json!({"address":{"rack":rack,"processor":o.port.id,"key":"mute"},"values":[!o.mute]});
                        p.managed.as_mut().unwrap().action=Some(("rack-commit",arg.to_string(),false))
                    }
                });
            }
            ui.colored_label(DIM,"Synthetic tones only   /   The native safety mute stays on.");
        });
        ScrollArea::vertical().id_salt("controls").show(side, |ui| {
            if let Some(t) = target {
                self.controls(ui, p, state, rack, t, ready)
            } else {
                ui.heading("Inspector");
                ui.label("Choose a processor to edit its saved controls.");
            }
        });
    }
    fn controls(
        &mut self,
        ui: &mut Ui,
        p: &mut Patchbay,
        state: &State,
        rack: KeyId,
        t: &Instance,
        ready: bool,
    ) {
        let id = t.id;
        ui.heading(&t.plugin.name);
        ui.colored_label(DIM, &t.plugin.maker);
        ui.collapsing("LADSPA identity", |ui| {
            ui.label(format!("{}   /   {}\n{id}", t.plugin.uid, t.plugin.label));
            for (i, pin) in t.plugin.ports.iter().enumerate() {
                ui.label(format!("p{i}   {}", pin.name));
            }
            ui.label(RichText::new(&t.plugin.sha256).small());
        });
        if !t
            .plugin
            .ports
            .iter()
            .any(|port| !port.input && port.name.to_lowercase().contains("latency"))
        {
            ui.colored_label(DIM, "Latency unreported");
        }
        ui.separator();
        let tmp = &state.data["studio"]["temporary"][rack.to_string()];
        let running = !state.data["studio"]["runners"][rack.to_string()].is_null();
        for (i, b) in t.plugin.ports.iter().enumerate().filter(|(_, b)| !b.audio) {
            let key = format!("p{i}");
            if !b.input {
                let x = self.shown["readings"][id.to_string()][&key]
                    .as_f64()
                    .map_or("—".into(), |x| format!("{x:.2}"));
                ui.colored_label(MINT, format!("{}   {x}", b.name));
                continue;
            }
            if !b.editable() {
                continue;
            }
            let value = t.controls[&key];
            let editing = self
                .field
                .as_ref()
                .is_some_and(|(a, k, _, token)| *a == id && k == &key && *token == state.token());
            if p.clicked(
                ui.selectable_label(editing, format!("{}    {}", b.name, value)),
                &format!("control{i}"),
            ) {
                self.field = Some((id, key.clone(), value.to_string(), state.token()));
            }
            if editing && let Some((_, _, text, _)) = &mut self.field {
                let mut x = text.parse().unwrap_or(value);
                if b.toggle {
                    let mut on = x != 0.;
                    if ui.checkbox(&mut on, "Enabled").changed() {
                        *text = (on as u8).to_string()
                    }
                } else {
                    if let (Some(lo), Some(hi)) = (b.min, b.max) {
                        let mut slider = Slider::new(&mut x, lo..=hi)
                            .logarithmic(b.logarithmic)
                            .show_value(false);
                        if b.integer {
                            slider = slider.integer()
                        }
                        if ui.add(slider).changed() {
                            *text = x.to_string()
                        }
                    }
                    p.clicked(ui.text_edit_singleline(text), "plugin_value");
                }
                let good = text.parse::<f32>().ok().filter(|v| b.valid(*v));
                if good.is_none() {
                    ui.colored_label(GOLD, "Check bounds and value type");
                }
                ui.horizontal_wrapped(|ui| {
                    for (name, label, temp) in [
                        ("plugin_try", "Try", true),
                        ("plugin_save", "Save target", false),
                    ] {
                        if p.clicked(
                            ui.add_enabled(
                                ready
                                    && good.is_some()
                                    && if temp {
                                        running && tmp.is_null()
                                    } else {
                                        tmp.is_null()
                                            || tmp["id"] == id.to_string() && tmp["key"] == key
                                    },
                                Button::new(label),
                            ),
                            name,
                        ) {
                            send(
                                p,
                                Edit::Set {
                                    rack,
                                    id,
                                    key: key.clone(),
                                    value: good.unwrap(),
                                    temporary: temp,
                                },
                            );
                        }
                    }
                });
            }
        }
        if tmp["id"] == id.to_string()
            && p.clicked(
                ui.add_enabled(ready, Button::new("Save temporary target")),
                "save_temporary",
            )
        {
            send(
                p,
                Edit::Set {
                    rack,
                    id,
                    key: tmp["key"].as_str().unwrap().into(),
                    value: tmp["value"].as_f64().unwrap() as f32,
                    temporary: false,
                },
            );
        }
        ui.colored_label(DIM, "Select a control to edit its saved value.");
    }
    #[allow(clippy::too_many_arguments)]
    fn browser(
        &mut self,
        ui: &mut Ui,
        side: &mut Ui,
        p: &mut Patchbay,
        r: &Rack,
        c: &Catalog,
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
                        .hint_text("~/audio/plugins/ladspa")
                        .desired_width(300.),
                ),
                "plugin_folder",
            );
            if p.clicked(
                ui.add_enabled(
                    ready && !self.folder.is_empty(),
                    Button::new("Add trusted folder"),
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
        ui.collapsing(
            format!("Folders & scan notes   /   {}", c.diagnostics.len()),
            |ui| {
                ScrollArea::vertical().max_height(135.).show(ui, |ui| {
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
                    for e in &c.diagnostics {
                        ui.colored_label(GOLD, e);
                    }
                });
            },
        );
        if !ready {
            ui.colored_label(GOLD, "Waiting for discovery or edit access");
        }
        let query = self.search.to_lowercase();
        ScrollArea::vertical().id_salt("catalog").show(ui, |ui| {
            for (path, d) in &c.entries {
                let alias = if d.label.starts_with("noise_suppressor_") {
                    "RNNoise"
                } else {
                    ""
                };
                if !format!("{} {} {} {}", d.name, d.label, d.maker, alias)
                    .to_lowercase()
                    .contains(&query)
                {
                    continue;
                }
                let selected = self.candidate.as_ref().is_some_and(|t| t.plugin == *d);
                let msg = format!(
                    "{}  {}    /    {} to {}    ·    {}\n{}    ·    {}",
                    alias,
                    d.name,
                    d.audio(true).count(),
                    d.audio(false).count(),
                    d.label,
                    d.maker,
                    path.display()
                );
                let b = ui
                    .add_enabled(
                        ready && c.resolve(d).is_ok(),
                        Button::new(msg)
                            .selected(selected)
                            .min_size(vec2(ui.available_width(), 58.)),
                    )
                    .on_hover_text(format!("ID {} · {}", d.uid, d.sha256));
                if p.clicked(b, &format!("pick_{}", d.label)) {
                    let Ok(id) = crate::session::uuid()
                        .and_then(|s| serde_json::from_value(json!(s)).map_err(|e| e.to_string()))
                    else {
                        self.message = "Cannot allocate processor identity".into();
                        return;
                    };
                    let n = d.audio(true).count();
                    let m = d.audio(false).count();
                    let matching = n == m
                        && n == r.inputs.len()
                        && (n == 1
                            || n == 2
                                && r.inputs[0].port.channel.as_deref() == Some("FL")
                                && r.inputs[1].port.channel.as_deref() == Some("FR")
                                && [true, false].into_iter().all(|input| {
                                    let mut ports = d.audio(input);
                                    let left = &ports.next().unwrap().name;
                                    let right = &ports.next().unwrap().name;
                                    (left.ends_with("(Left)") || left.ends_with("(L)"))
                                        && (right.ends_with("(Right)") || right.ends_with("(R)"))
                                }));
                    let lane = |i: usize| {
                        if matching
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
            }
        });
        ScrollArea::vertical().id_salt("insert").show(side, |ui| {
            let Some(t) = &mut self.candidate else {
                ui.heading("Choose a processor");
                ui.label("Select a result to review its audio ports and insertion point.");
                return;
            };
            ui.heading(&t.plugin.name);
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
            if empty && can_map(r) {
                ui.separator();
                p.clicked(
                    ui.checkbox(&mut self.unity, "Map 1:1 to mixer outputs"),
                    "plugin_map",
                );
                for (i, o) in r.inputs.iter().zip(&r.outputs) {
                    ui.label(format!("{} to {}   × 1", i.port.label, o.port.label));
                }
            } else {
                self.unity = false
            }
            ui.colored_label(DIM, "Existing mute and dry paths stay unchanged.");
            let valid = t.validate(r).and_then(|_| c.resolve(&t.plugin));
            if let Err(e) = &valid {
                ui.colored_label(GOLD, e);
            }
            if p.clicked(
                ui.add_enabled(ready && valid.is_ok(), Button::new("Insert & save")),
                "plugin_insert",
            ) {
                self.selected = Some(t.id);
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
