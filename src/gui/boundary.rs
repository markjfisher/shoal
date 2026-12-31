//! Private rack boundary editor. Local drafts never reach the renderer.
use super::{
    canvas::{DIM, MINT, PANEL, TEXT},
    managed::State,
    patchbay::Patchbay,
};
use crate::{
    graph::Graph,
    session::{
        self, Result,
        racks::{self, Definition},
    },
};
use eframe::egui::*;
use shoal::dsp::{Id as Key, Inlet, MAX_PORTS, Outlet, Port, Rack};

mod universal;
#[cfg(feature = "studio")]
pub(in crate::gui) use universal::rows;
fn fresh() -> Result<Key> {
    serde_json::from_value(serde_json::Value::String(session::uuid()?)).map_err(|e| e.to_string())
}
fn port(output: bool, n: usize, stereo: bool) -> Result<Port> {
    let side = if output { "Output" } else { "Input" };
    let label = if stereo {
        if n == 0 {
            "Left".into()
        } else {
            "Right".into()
        }
    } else {
        format!("{side} {}", n + 1)
    };
    Ok(Port {
        id: fresh()?,
        label,
        channel: stereo.then(|| if n == 0 { "FL".into() } else { "FR".into() }),
    })
}

#[derive(Default)]
struct Form {
    original: std::collections::HashSet<Key>,
    // Draft output -> matching return and the last name supplied by the form.
    matching: std::collections::HashMap<Key, (Key, String)>,
    wiring: universal::Wiring,
    orphans: std::collections::HashSet<Key>,
    midi: Option<shoal::dsp::Midi>,
    thru: Option<Port>,
    preset: Preset,
    advanced: bool,
    focused: bool,
    // Preset switches keep the exact draft, including manually edited rows.
    drafts: [Option<Rack>; 5],
    shrink: Option<(bool, usize)>,
}
#[derive(Default, Clone, Copy, PartialEq)]
enum Preset {
    Mono,
    #[default]
    Stereo,
    Custom,
    Instrument,
    Processor,
}

fn midi_bus(instrument: bool, through: bool) -> Result<shoal::dsp::Midi> {
    let event = |label: &str| -> Result<Port> {
        Ok(Port {
            id: fresh()?,
            label: label.into(),
            channel: None,
        })
    };
    Ok(shoal::dsp::Midi {
        input: event("MIDI In")?,
        output: through.then(|| event("MIDI Thru")).transpose()?,
        instrument,
        audio_inputs: false,
        listen: 0,
        send: 0,
        transpose: 0,
    })
}
fn midi_settings(ui: &mut Ui, m: &mut shoal::dsp::Midi) {
    ui.horizontal_wrapped(|ui| {
        for (label, zero, value) in [
            ("Receive", "All channels", &mut m.listen),
            ("Send", "Unchanged", &mut m.send),
        ] {
            ui.label(label);
            ComboBox::from_id_salt(label)
                .selected_text(if *value == 0 {
                    zero.into()
                } else {
                    format!("Channel {value}")
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(value, 0, zero);
                    for ch in 1..=16 {
                        ui.selectable_value(value, ch, format!("Channel {ch}"));
                    }
                });
        }
        ui.label("Transpose");
        ui.add(
            DragValue::new(&mut m.transpose)
                .range(-48..=48)
                .suffix(" st"),
        );
    });
    ui.colored_label(
        DIM,
        if m.output.is_some() {
            "MIDI In feeds MIDI-capable plugins and the filtered MIDI Thru output."
        } else {
            "MIDI In feeds every MIDI-capable plugin in this rack."
        },
    );
}

fn blank(id: Key, preset: Preset) -> Result<Rack> {
    let stereo = !matches!(preset, Preset::Mono | Preset::Custom);
    let mut r = Rack {
        master: Default::default(),
        returns: None,
        midi: matches!(preset, Preset::Instrument | Preset::Processor)
            .then(|| midi_bus(true, preset == Preset::Processor))
            .transpose()?,
        id,
        inputs: vec![],
        outputs: vec![],
        stages: vec![],
    };
    for i in 0..if preset == Preset::Mono { 1 } else { 2 } {
        let mut input = port(false, i, stereo)?;
        let mut output = port(true, i, stereo)?;
        if preset == Preset::Mono {
            input.label = "Input".into();
            output.label = "Output".into()
        }
        r.inputs.push(Inlet {
            port: input,
            gain_db: 0.,
        });
        r.outputs.push(Outlet::muted(output));
    }
    Ok(r)
}

impl Form {
    fn presets(&mut self, ui: &mut Ui, p: &mut Patchbay, r: &mut Rack) -> Result<()> {
        ui.horizontal_wrapped(|ui| -> Result<()> {
            ui.label("Ports");
            for (preset, label, key) in [
                (Preset::Mono, "Mono", "mono"),
                (Preset::Stereo, "Stereo", "stereo_rack"),
                (Preset::Custom, "Custom", "custom"),
                (Preset::Instrument, "Instrument", "instrument"),
                (Preset::Processor, "MIDI processor", "midi_processor"),
            ] {
                if p.clicked(
                    ui.add(
                        Button::new(label)
                            .selected(self.preset == preset)
                            .min_size(vec2(82., 34.)),
                    ),
                    key,
                ) && preset != self.preset
                {
                    let next = match self.drafts[preset as usize].take() {
                        Some(d) => d,
                        None if r.returns.is_some() => {
                            let template = universal::template(r.id, preset)?;
                            self.matching.extend(universal::pairs(&template));
                            template
                        }
                        None => blank(r.id, preset)?,
                    };
                    self.drafts[self.preset as usize] = Some(std::mem::replace(r, next));
                    self.preset = preset;
                    self.shrink = None;
                }
            }
            Ok(())
        })
        .inner?;
        if self.preset == Preset::Custom && r.returns.is_none() {
            ui.horizontal_wrapped(|ui| -> Result<()> {
                for out in [false, true] {
                    let len = if out { r.outputs.len() } else { r.inputs.len() };
                    let mut n = len;
                    ui.label(if out { "Outputs" } else { "Inputs" });
                    if action(ui, p, if out { "less_out" } else { "less_in" }, "−", n > 1) {
                        n -= 1;
                    }
                    p.clicked(
                        ui.add(
                            DragValue::new(&mut n)
                                .range(1..=MAX_PORTS)
                                .update_while_editing(false),
                        ),
                        if out { "out_count" } else { "in_count" },
                    );
                    if action(
                        ui,
                        p,
                        if out { "more_out" } else { "more_in" },
                        "+",
                        n < MAX_PORTS,
                    ) {
                        n += 1;
                    }
                    if n != len {
                        self.shrink = (n < len).then_some((out, n));
                        for i in len..n {
                            let port = port(out, i, false)?;
                            if out {
                                r.outputs.push(Outlet::muted(port))
                            } else {
                                r.inputs.push(Inlet { port, gain_db: 0. })
                            }
                        }
                    }
                }
                Ok(())
            })
            .inner?;
            if let Some((out, n)) = self.shrink {
                let names = racks::ports(r)
                    .filter(|(o, _)| *o == out)
                    .skip(n)
                    .map(|(_, p)| p.label.as_str())
                    .collect::<Vec<_>>();
                ui.colored_label(
                    Color32::LIGHT_YELLOW,
                    format!(
                        "Remove {} {}?  {}",
                        names.len(),
                        if out { "outputs" } else { "inputs" },
                        names.join(", ")
                    ),
                );
                ui.horizontal(|ui| {
                    if action(ui, p, "keep_rows", "Keep ports", true) {
                        self.shrink = None;
                    }
                    if action(ui, p, "drop_rows", "Remove listed ports", true) {
                        if out {
                            r.outputs.truncate(n)
                        } else {
                            r.inputs.truncate(n)
                        }
                        self.shrink = None;
                    }
                });
            }
        }
        Ok(())
    }
}

fn summary(ui: &mut Ui, r: &Rack) {
    for out in [false, true] {
        ui.horizontal_wrapped(|ui| {
            let count = r.external(out).count();
            ui.add_sized(
                [98., 24.],
                Label::new(format!(
                    "{}  {count}",
                    if out { "Outputs" } else { "Inputs" }
                )),
            );
            for (_, port) in racks::ports(r).filter(|(o, _)| *o == out).take(4) {
                let dot = ui.allocate_space(vec2(10., 18.)).1;
                ui.painter().circle_filled(
                    dot.center(),
                    4.,
                    super::canvas::channel_color(port.channel.as_deref()),
                );
                ui.add(Label::new(&port.label).truncate())
                    .on_hover_text(&port.label);
            }
            if count > 4 {
                ui.label(format!("+{} more", count - 4));
            }
        });
    }
}

pub struct Dialog {
    pub(super) anchor: Option<Pos2>,
    undo: bool,
    validated: Option<(Definition, Option<String>)>,
    stopping_for_removal: bool,
    form: Form,
    token: String,
    op: &'static str,
    key: Option<Key>,
    draft: Option<Definition>,
    error: Option<String>,
    replacements: std::collections::HashMap<Key, Key>,
}
impl Dialog {
    pub fn new(s: &State, op: &'static str, d: Option<&Definition>) -> Result<Self> {
        let universal = s.data["live_studio"].is_object();
        let draft = match op {
            "rack-create" => Some(Definition {
                name: String::new(),
                plan: if universal {
                    universal::template(fresh()?, Preset::Stereo)?
                } else {
                    blank(fresh()?, Preset::Stereo)?
                },
            }),
            "rack-edit" if universal => d.map(racks::ports::expanded),
            "rack-edit" => d.cloned(),
            _ => None,
        };
        Ok(Self {
            anchor: None,
            undo: false,
            validated: None,
            stopping_for_removal: false,
            form: Form {
                wiring: d
                    .filter(|_| universal)
                    .map(|old| universal::Wiring::new(&s.doc, old))
                    .unwrap_or_default(),
                original: d
                    .into_iter()
                    .flat_map(|d| d.plan.outputs.iter().map(|o| o.port.id))
                    .collect(),
                matching: draft
                    .iter()
                    .filter(|_| op == "rack-create")
                    .flat_map(|d| universal::pairs(&d.plan))
                    .collect(),
                advanced: universal,
                ..Default::default()
            },
            token: s.token(),
            op,
            key: d.or(draft.as_ref()).map(|d| d.plan.id),
            draft,
            error: None,
            replacements: Default::default(),
        })
    }
}

fn action(ui: &mut Ui, p: &mut Patchbay, key: &str, label: &str, enabled: bool) -> bool {
    p.clicked(ui.add_enabled(enabled, Button::new(label)), key)
}
fn edit(
    ui: &mut Ui,
    p: &mut Patchbay,
    key: &str,
    value: &mut String,
    width: f32,
    hint: &str,
) -> Response {
    let r = ui.add(
        TextEdit::singleline(value)
            .desired_width(width)
            .hint_text(hint)
            .id_salt(key),
    );
    p.clicked(r.clone(), key);
    r
}
fn pins<T>(
    ui: &mut Ui,
    p: &mut Patchbay,
    rows: &mut Vec<T>,
    out: bool,
    locked: bool,
    get: fn(&mut T) -> &mut Port,
    new: fn(Port) -> T,
) -> Result<()> {
    let side = if out { "out" } else { "in" };
    ui.horizontal(|ui| {
        ui.colored_label(
            MINT,
            format!(
                "{}   {}",
                if out { "Outputs" } else { "Inputs" },
                rows.len()
            ),
        );
        ui.add_space((318. - (ui.cursor().left() - ui.min_rect().left())).max(0.));
        ui.colored_label(DIM, "Channel");
    });
    let len = rows.len();
    let mut remove = None;
    let mut up = None;
    for (i, row) in rows.iter_mut().enumerate() {
        let port = get(row);
        ui.push_id(port.id, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().interact_size.y = 28.;
                ui.add_sized([22., 28.], Label::new((i + 1).to_string()));
                edit(
                    ui,
                    p,
                    &format!("{side}_label{i}"),
                    &mut port.label,
                    275.,
                    "Display label",
                );
                let mut channel = port.channel.clone().unwrap_or_default();
                ui.add_enabled_ui(!locked, |ui| {
                    edit(
                        ui,
                        p,
                        &format!("{side}_channel{i}"),
                        &mut channel,
                        90.,
                        "None",
                    );
                });
                port.channel = (!channel.is_empty()).then_some(channel);
                if !locked {
                    if action(ui, p, &format!("{side}_up{i}"), "Up", i > 0) {
                        up = Some(i)
                    }
                    if action(ui, p, &format!("{side}_remove{i}"), "Remove", len > 1) {
                        remove = Some(i)
                    }
                }
            })
        });
    }
    if let Some(i) = up {
        rows.swap(i - 1, i);
    }
    if let Some(i) = remove {
        rows.remove(i);
    }
    if !locked
        && action(
            ui,
            p,
            &format!("add_{side}"),
            if out { "+ Output" } else { "+ Input" },
            len < MAX_PORTS,
        )
    {
        rows.push(new(port(out, len, false)?))
    }
    Ok(())
}
pub(super) fn port_modal(id: Id) -> Modal {
    Modal::new(id).frame(Frame::new().fill(PANEL).inner_margin(22.).corner_radius(10))
}

pub(super) fn port_layout(ui: &mut Ui) {
    ui.set_width((ui.ctx().content_rect().width() - 68.).clamp(320., 582.));
    ui.spacing_mut().item_spacing = vec2(9., 9.);
    ui.spacing_mut().button_padding = vec2(10., 5.);
    ui.visuals_mut().override_text_color = Some(TEXT);
}

pub(super) fn rack_name(ui: &mut Ui, p: &mut Patchbay, value: &mut String, focus: bool) {
    ui.horizontal(|ui| {
        ui.label("Rack name");
        let width = ui.available_width().min(385.);
        let name = edit(ui, p, "rack_name", value, width, "e.g. Headphone mix");
        if focus {
            name.request_focus();
        }
    });
}

fn fields(
    ui: &mut Ui,
    p: &mut Patchbay,
    d: &mut Definition,
    form: &mut Form,
    create: bool,
    locked: bool,
) -> Result<()> {
    rack_name(ui, p, &mut d.name, create && !form.focused);
    form.focused |= create;
    let r = &mut d.plan;
    if create {
        form.presets(ui, p, r)?;
    }
    ui.separator();
    if r.returns.is_some() {
        return universal::fields(ui, p, r, form);
    }
    summary(ui, r);
    if r.midi.as_ref().is_none_or(|m| !m.instrument) {
        let mut enabled = r.midi.is_some();
        if ui
            .add_enabled(!locked, Checkbox::new(&mut enabled, "MIDI input"))
            .changed()
        {
            r.midi = enabled.then(|| midi_bus(false, false)).transpose()?;
        }
    }
    if let Some(m) = &mut r.midi {
        ui.add_enabled_ui(!locked, |ui| midi_settings(ui, m));
        if m.instrument {
            if m.output.is_none() {
                p.clicked(
                    ui.add_enabled(
                        !locked,
                        Checkbox::new(&mut m.audio_inputs, "Stereo audio inputs"),
                    ),
                    "instrument_audio_inputs",
                );
                ui.colored_label(DIM, if locked {
                    "Stop this rack to change its audio inputs."
                } else {
                    "Adds Left and Right alongside MIDI In. In Graph, connect Inputs to the plugin’s sidechain or other audio pins."
                });
            }
            return Ok(());
        }
    }
    if p.clicked(
        ui.selectable_label(
            form.advanced,
            if form.advanced {
                "Hide port labels and channels"
            } else {
                "Edit port labels and channels"
            },
        ),
        "advanced",
    ) {
        form.advanced = !form.advanced;
    }
    if !form.advanced || form.shrink.is_some() {
        return Ok(());
    }
    let before = (create && form.preset != Preset::Custom).then(|| r.clone());
    ui.colored_label(DIM,if locked {"Stop this rack to change port count, order or channels. Names can change while running."}
        else{"Use FL and FR for stereo, another channel such as AUX0, or leave blank. Labels are for display only."});
    pins(
        ui,
        p,
        &mut r.inputs,
        false,
        locked,
        |i| &mut i.port,
        |port| Inlet { port, gain_db: 0. },
    )?;
    ui.separator();
    pins(
        ui,
        p,
        &mut r.outputs,
        true,
        locked,
        |o| &mut o.port,
        Outlet::muted,
    )?;
    if let Some(before) = before
        && *r != before
    {
        // Preserve any custom draft when refining a preset in Advanced.
        if form.drafts[Preset::Custom as usize].is_none() {
            form.drafts[form.preset as usize] = Some(before);
            form.preset = Preset::Custom;
        }
    }
    Ok(())
}

fn changes(ui: &mut Ui, before: &Definition, after: &Definition) {
    if before.name != after.name {
        ui.label(format!("Rename {} to {}", before.name, after.name));
    }
    for (old, new, removed) in [(before, after, true), (after, before, false)] {
        for (i, (out, p)) in racks::ports(&old.plan).enumerate() {
            let dir = if out { "Output" } else { "Input" };
            let pos = if out {
                i - old.plan.external(false).count() + 1
            } else {
                i + 1
            };
            let channel = p.channel.as_deref().unwrap_or("no channel");
            let found = racks::ports(&new.plan)
                .enumerate()
                .find(|(_, (_, q))| q.id == p.id);
            if let Some((j, (_, q))) = found {
                let next = if out {
                    j - new.plan.external(false).count() + 1
                } else {
                    j + 1
                };
                if removed && (q.label != p.label || pos != next) {
                    ui.label(format!(
                        "{dir} {pos} · {}  to  {next} · {}",
                        p.label, q.label
                    ))
                    .on_hover_text(p.machine_name());
                }
            } else {
                let verb = if removed { "Remove" } else { "Add" };
                ui.label(format!("{verb} {dir} {pos} · {} · {channel}", p.label))
                    .on_hover_text(p.machine_name());
            }
        }
    }
}

fn dependencies(ui: &mut Ui, s: &State, id: Option<Key>, stop: bool) {
    for (i, r) in s.doc.routes.iter().enumerate() {
        if id.is_some_and(|k| r.input.node != k.to_string() && r.output.node != k.to_string()) {
            continue;
        }
        let name = |e: &session::Endpoint| {
            s.rack_endpoint(e)
                .map(|x| x.0)
                .unwrap_or_else(|| format!("{} / {}", e.node, e.port))
        };
        let row = &s.data["routes"][i];
        ui.label(format!(
            "{}  to  {}   ·   {}",
            name(&r.output),
            name(&r.input),
            row["state"].as_str().unwrap_or("Unknown")
        ))
        .on_hover_text(&r.key);
        ui.colored_label(DIM, row["reason"].as_str().unwrap_or(""));
    }
    if stop {
        ui.colored_label(Color32::LIGHT_YELLOW,"Stopping removes every live connection below, including external links. Saved routes remain. Only eligible routes can return.");
    }
}

impl Patchbay {
    pub fn open_boundary(
        &mut self,
        s: &State,
        op: &'static str,
        d: Option<&Definition>,
        ctx: &Context,
    ) {
        match Dialog::new(s, op, d) {
            Ok(dialog) => {
                self.boundary = Some(dialog);
                self.drag = None;
                ctx.request_repaint();
            }
            Err(e) => self.warn(ctx, e),
        }
    }
    pub fn boundary_dialog(&mut self, ctx: &Context, g: &Graph) {
        let Some(mut dialog) = self.boundary.take() else {
            return;
        };
        let Some(s) = self.managed.as_ref().and_then(|a| a.state.clone()) else {
            return;
        };
        if (!self.enabled && dialog.op != "rack-edit") || s.racks.is_none() {
            return;
        }
        // Stop and remove use distinct service tickets. Never queue deletion
        // from the stop response. Review the stopped definition afresh.
        if dialog.stopping_for_removal && !self.status.pending {
            if self.status.failed {
                dialog.error =
                    Some("Could not stop this rack. Check the operation details.".into());
            } else if let Some(key) = dialog.key {
                let stopped = s
                    .racks
                    .as_ref()
                    .unwrap()
                    .workers
                    .iter()
                    .any(|w| w.id == key && w.state == "stopped" && w.restart_required);
                let name = format!("shoal-{}-{}", s.doc.uuid, key);
                let published = g.cards.iter().any(|c| {
                    matches!(
                        &c.node.record.facts, crate::model::Facts::Node{name:Some(n),..} if n==&name
                    )
                });
                if stopped && !published {
                    dialog.stopping_for_removal = false;
                    dialog.token = s.token();
                }
            }
        }
        let mut close = false;
        let modal = port_modal(Id::unique((
            "rack-boundary",
            dialog.op,
            dialog.key,
            dialog.stopping_for_removal,
        )));
        modal.show(ctx, |ui| {
            close = self.boundary_body(ui, g, &s, &mut dialog);
        });
        if !close {
            self.boundary = Some(dialog)
        }
    }
    fn boundary_body(&mut self, ui: &mut Ui, g: &Graph, s: &State, dialog: &mut Dialog) -> bool {
        let mut close = false;
        let ctx = ui.ctx().clone();

        port_layout(ui);
        if dialog.stopping_for_removal {
            ui.heading("Stop before removing");
            ui.label(
                dialog
                    .error
                    .as_deref()
                    .unwrap_or("Waiting for the rack and its ports to stop…"),
            );
            ui.label(
                "Closing this review keeps the rack definition. It does not undo the stop request.",
            );
            return action(ui, self, "cancel_boundary", "Close", true)
                || ui.input(|i| i.key_pressed(eframe::egui::Key::Escape));
        }
        let stop_first = dialog.op == "rack-remove"
            && s.racks
                .as_ref()
                .unwrap()
                .workers
                .iter()
                .any(|w| Some(w.id) == dialog.key && w.binding.is_some());
        let stale = s.token() != dialog.token;
        let mut ready = self.enabled && !stale && !self.status.pending;
        if dialog.op == "rack-restart"
            && dialog.key.and_then(|k| s.offline_failure(k)).is_some()
            && s.data["studio"]["scanning"] == true
        {
            ready = false;
        }
        if dialog.op == "rack-edit" {
            dialog.error = None;
        }
        #[cfg(feature = "lv2")]
        if dialog.op == "rack-edit" && dialog.key.is_some_and(|k| self.native.graph_busy(k)) {
            ui.label("Waiting for native editor changes…");
            ready = false;
        }
        let title = match dialog.op {
            "activate" => "Activate session",
            "rack-create" => "Create rack",
            "rack-edit" => "Save configuration",
            "rack-stop" => "Stop rack",
            "rack-restart" if dialog.key.and_then(|k| s.offline_failure(k)).is_some() => {
                "Recover and restart"
            }
            "rack-restart" => "Start rack",
            _ if stop_first => "Stop and review removal",
            _ => "Remove rack",
        };
        ui.horizontal(|ui| {
            ui.heading(if dialog.op == "rack-create" {
                "New rack"
            } else if dialog.draft.is_some() {
                "Manage ports"
            } else {
                title
            });
            ui.colored_label(
                Color32::from_rgb(255, 190, 108),
                if s.diagnostic() {
                    s.native_label()
                } else {
                    "Safety mute"
                },
            );
        });
        let mut proposed = None;
        let height = (ctx.content_rect().height() - 230.).max(130.);
        let scroll = if dialog.draft.is_some() {
            ScrollArea::vertical()
                .max_height(height.min(if dialog.form.advanced {
                    710.
                } else if dialog.draft.as_ref().is_some_and(|d| d.plan.midi.is_some()) {
                    440.
                } else if dialog.form.shrink.is_some() {
                    416.
                } else if dialog.op == "rack-edit" {
                    440.
                } else {
                    292.
                }))
                .auto_shrink([false, false])
        } else {
            ScrollArea::vertical().max_height(height)
        };
        let stop = dialog.op == "rack-stop";
        let create = dialog.op == "rack-create";
        let remove = dialog.op == "rack-remove";
        scroll.show(ui, |ui| {
            if !self.enabled{ui.colored_label(Color32::LIGHT_YELLOW,"Enable Managed Edit to change ports.");}
            if dialog.op=="rack-edit" && self.enabled && dialog.key.is_some_and(|id|s.data["undo_ports"]==id.to_string()){
                ui.checkbox(&mut dialog.undo,"Undo last port edit instead");
            }
            if dialog.undo{
                ui.label("Restore the preceding port list, graph wiring and mixer settings. This can restart the rack, end held notes and disconnect external links.");
                dependencies(ui,s,dialog.key,false);
                if let Some(b)=s.racks.as_ref().unwrap().workers.iter().find(|w|Some(w.id)==dialog.key).and_then(|w|w.binding.as_ref()){self.incident(ui,g,b.node)}
            }else{
            proposed=ui.add_enabled_ui(self.enabled,|ui|self.review_boundary(ui,g,s,dialog)).inner;
            }
        });
        ready &= dialog.form.shrink.is_none();
        if dialog.op == "rack-edit"
            && proposed
                .as_ref()
                .is_some_and(|p| s.doc.racks.iter().flatten().any(|d| p == d))
        {
            ready = false;
        }
        let invalid = if !stale
            && (remove || proposed.is_some())
            && let Some(key) = dialog.key
        {
            if let Some(d) = proposed.as_ref() {
                if dialog.validated.as_ref().is_none_or(|(old, _)| old != d) {
                    dialog.validated = Some((
                        d.clone(),
                        if d.name.trim().is_empty() {
                            Some("Enter a rack name".into())
                        } else {
                            racks::configure(&s.doc, key, proposed.clone(), create).err()
                        },
                    ));
                }
                dialog.validated.as_ref().unwrap().1.clone()
            } else {
                racks::configure(&s.doc, key, None, false).err()
            }
        } else {
            None
        };
        if let Some(e) = dialog.error.as_ref().or(invalid.as_ref()) {
            ready = false;
            ui.add(Label::new(RichText::new(e).color(Color32::LIGHT_RED)).truncate())
                .on_hover_text(e);
        } else if stale {
            ui.colored_label(
                Color32::LIGHT_YELLOW,
                "Session or graph changed. Cancel and review again.",
            );
        } else if !create && dialog.draft.is_some() {
            ui.colored_label(
                DIM,
                "Changing a channel replaces that port. Resolve affected routes first.",
            );
        }
        ui.separator();
        ui.horizontal(|ui| {
            if action(ui, self, "cancel_boundary", "Cancel", true)
                || ui.input(|i| i.key_pressed(eframe::egui::Key::Escape))
            {
                close = true;
            }
            if action(ui, self, "apply_boundary", title, ready) && !close {
                let arg = if dialog.undo {
                    format!("undo:{}", dialog.key.unwrap())
                } else if let Some(d) = &proposed {
                    serde_json::to_string(d).expect("validated definition")
                } else {
                    dialog.key.map(|k| k.to_string()).unwrap_or_default()
                };
                if create {
                    self.created = dialog.key.map(|id| (id, dialog.anchor));
                }
                if stop_first {
                    self.managed.as_mut().unwrap().action = Some(("rack-stop", arg, true));
                    dialog.stopping_for_removal = true;
                    return;
                }
                self.managed.as_mut().unwrap().action = Some((
                    dialog.op,
                    arg,
                    stop || (dialog.op == "rack-edit" && s.data["live_studio"].is_object()),
                ));
                close = true;
            }
        });
        close
    }
    fn review_boundary(
        &mut self,
        ui: &mut Ui,
        g: &Graph,
        s: &State,
        dialog: &mut Dialog,
    ) -> Option<Definition> {
        let racks = s.racks.as_ref().unwrap();
        let mut proposed = None;
        let i = racks.workers.iter().position(|w| Some(w.id) == dialog.key);
        let old = i.map(|i| &s.doc.racks.as_ref().unwrap()[i]);
        let worker = i.map(|i| &racks.workers[i]);
        let remove = dialog.op == "rack-remove";
        let stop =
            dialog.op == "rack-stop" || (remove && worker.is_some_and(|w| w.binding.is_some()));
        let create = dialog.op == "rack-create";
        if let Some(d) = &mut dialog.draft {
            let locked =
                !s.data["live_studio"].is_object() && worker.is_some_and(|w| w.pid.is_some());
            if let Err(e) = fields(ui, self, d, &mut dialog.form, create, locked) {
                dialog.error = Some(e);
            }
            ui.separator();
            let mut next = d.clone();
            if let Some(old) = old {
                if let Err(e) = renew_channels(old, &mut next, &mut dialog.replacements) {
                    dialog.error = Some(e);
                }
                if next.plan.returns.is_some() {
                    dialog.form.wiring.review(ui, &next.plan);
                    if old.plan.returns.is_none() && next.plan == racks::ports::expanded(old).plan {
                        next.plan.clone_from(&old.plan);
                    }
                    if next
                        .plan
                        .outputs
                        .iter()
                        .any(|o| dialog.replacements.values().any(|k| *k == o.port.id))
                    {
                        ui.label("Changing a channel replaces the port. Replacement outputs start muted.");
                    }
                }
                changes(ui, old, &next);
            } else {
                if next.plan.returns.is_some() {
                    ui.label("New strips start muted. Review the mappings above.");
                } else if next.plan.midi.as_ref().is_some_and(|m| m.output.is_some()) {
                    ui.label("MIDI processing starts when connected.");
                } else if let Some(sources) = next.plan.default_returns() {
                    ui.label(if sources.len() == 2 && next.plan.inputs.len() == 1 {
                        "Mono feeds both outputs. Outputs start muted."
                    } else {
                        "Mixer returns feed matching outputs. Outputs start muted."
                    });
                } else {
                    ui.colored_label(Color32::LIGHT_YELLOW, "Outputs start muted and unmapped. Choose sends in Mixer → Edit output map.");
                }
            }
            if next.plan.returns.is_some() && s.doc.schema < 8 {
                ui.colored_label(Color32::LIGHT_YELLOW,"Saving upgrades this session to schema 8. Export a copy first for older versions. The previous save is retained.");
            }
            proposed = Some(next);
        } else if let Some(d) = old {
            ui.heading(&d.name);
            if remove && stop {
                ui.label("Stop this rack first. You’ll confirm deletion separately. Cancelling after the stop leaves the rack stopped.");
            } else if remove {
                ui.label("Delete this definition, its processing plan and its saved position. This cannot be undone.");
                for (out, p) in racks::ports(&d.plan) {
                    let side = if out { "Output" } else { "Input" };
                    let channel = p.channel.as_deref().unwrap_or("no channel");
                    ui.label(format!("{side} · {} · {channel}", p.label))
                        .on_hover_text(p.machine_name());
                }
            } else if !stop {
                if let Some(reason) = s.offline_failure(d.plan.id) {
                    ui.colored_label(
                        Color32::LIGHT_RED,
                        format!("Offline plugin failure · {reason}"),
                    );
                    ui.label("Check the saved plugins and retry once on the live worker. Audio may resume at saved levels. If loading fails, the rack stays on hold.");
                    if s.data["studio"]["scanning"] == true {
                        ui.label("Waiting for plugin discovery…");
                    }
                }
                ui.label(if s.diagnostic(){"Restart processing and restore eligible routes. Pauses remain in force."}else{"Start a fresh muted worker and restore eligible saved routes. Pauses remain in force."});
            }
        } else if dialog.op == "activate" {
            ui.label(
                "Start eligible muted racks and restore enabled routes now and on future arrivals.",
            );
            for (w, d) in racks.workers.iter().zip(s.doc.racks.iter().flatten()) {
                let next = if w.restart_required {
                    "Held for explicit restart"
                } else {
                    "Start muted"
                };
                ui.label(format!("{}   ·   {next}", d.name));
            }
        }
        if !create {
            dependencies(ui, s, dialog.key, stop);
        }
        let replace = s.data["live_studio"].is_object()
            && dialog.op == "rack-edit"
            && worker.is_some_and(|w| w.binding.is_some())
            && old
                .zip(proposed.as_ref())
                .is_some_and(|(a, b)| racks::disruptive(&a.plan, &b.plan));
        if replace
            && let (Some(old), Some(next), Some(b)) = (
                old,
                proposed.as_ref(),
                worker.and_then(|w| w.binding.as_ref()),
            )
            && let Err(reason) = racks::check_removed_links(&old.plan, &next.plan, &b.ports, g)
        {
            dialog.error = Some(reason);
        }
        if replace {
            ui.colored_label(Color32::LIGHT_YELLOW,"This change restarts this rack and ends held notes. External and temporary links will be lost. Enabled saved routes will be restored.");
        }
        if (stop || replace)
            && let Some(b) = worker.and_then(|w| w.binding.as_ref())
        {
            self.incident(ui, g, b.node);
        }

        proposed
    }
    fn incident(&self, ui: &mut Ui, g: &Graph, node: crate::model::Token) {
        for l in &g.wires {
            if l.from.0 != node && l.to.0 != node {
                continue;
            }
            let who = if self.status.owned.contains(&l.link.key) {
                "Managed"
            } else {
                "External"
            };
            let end = |pair: crate::patch::End, out| {
                if let (Some(n), Some(p)) = (self.rack_name(pair.0), self.rack_name(pair.1)) {
                    format!("{n} / {p}")
                } else {
                    crate::patch::describe(g, pair, out)
                }
            };
            ui.label(format!(
                "{who} #{} · {}  to  {}",
                l.link.key.id,
                end(l.from, true),
                end(l.to, false)
            ));
        }
    }
}

// Preserve the text widget identity while typing. Only the proposed document
// gets the replacement key, and reverting a channel restores the original.
fn renew_channels(
    before: &Definition,
    after: &mut Definition,
    ids: &mut std::collections::HashMap<Key, Key>,
) -> Result<()> {
    for pin in after
        .plan
        .inputs
        .iter_mut()
        .map(|i| &mut i.port)
        .chain(after.plan.outputs.iter_mut().map(|o| &mut o.port))
    {
        if racks::ports(&before.plan).any(|(_, p)| p.id == pin.id && p.channel != pin.channel) {
            if let std::collections::hash_map::Entry::Vacant(entry) = ids.entry(pin.id) {
                entry.insert(fresh()?);
            }
            pin.id = ids[&pin.id];
        }
    }
    if after.plan.returns.is_some() {
        for o in &mut after.plan.outputs {
            if ids.values().any(|k| *k == o.port.id) {
                o.mute = true;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_template_accepts_the_same_instrument_and_thru_configuration() {
        let base = session::Session::decode(include_bytes!("../../tests/m4/empty.json")).unwrap();
        let id = fresh().unwrap();
        let mut target = universal::template(id, Preset::Instrument).unwrap();
        target.midi = Some(midi_bus(false, true).unwrap());
        for preset in [
            Preset::Mono,
            Preset::Stereo,
            Preset::Custom,
            Preset::Instrument,
            Preset::Processor,
        ] {
            let mut d = Definition {
                name: "Rack".into(),
                plan: universal::template(id, preset).unwrap(),
            };
            let (mut session, _) = racks::configure(&base, id, Some(d.clone()), true).unwrap();
            d.plan = target.clone();
            if matches!(preset, Preset::Mono | Preset::Stereo) {
                assert!(racks::configure(&session, id, Some(d.clone()), false).is_err());
                session.chains.as_mut().unwrap()[0]
                    .network
                    .as_mut()
                    .unwrap()
                    .cables
                    .clear();
            }
            let (result, _) = racks::configure(&session, id, Some(d), false).unwrap();
            assert_eq!(result.racks.unwrap()[0].plan, target);
        }
    }

    #[test]
    fn midi_and_audio_limits_are_independent_of_return_count() {
        let mut r = universal::template(fresh().unwrap(), Preset::Processor).unwrap();
        let inlet = |i| Inlet {
            port: port(false, i, false).unwrap(),
            gain_db: 0.,
        };
        r.inputs = (0..63).map(inlet).collect();
        r.outputs = (0..63)
            .map(|i| Outlet::muted(port(true, i, false).unwrap()))
            .collect();
        r.returns = Some((0..64).map(inlet).collect());
        let valid = |r: &Rack| shoal::dsp::prepare(r, 48000).is_ok();
        assert!(valid(&r));
        r.inputs.push(inlet(63));
        assert!(!valid(&r));
        r.inputs.pop();
        r.outputs
            .push(Outlet::muted(port(true, 63, false).unwrap()));
        assert!(!valid(&r));
        r.outputs.pop();
        r.returns.as_mut().unwrap().push(inlet(64));
        assert!(!valid(&r));
    }

    #[test]
    fn instrument_stereo_inputs_preserve_midi_returns_and_connected_pins() {
        use shoal::network::{Cable, Pin};
        let mut base =
            session::Session::decode(include_bytes!("../../tests/m4/empty.json")).unwrap();
        base.schema = 6;
        let id = fresh().unwrap();
        let definition = Definition {
            name: "Pads".into(),
            plan: blank(id, Preset::Instrument).unwrap(),
        };
        let (original, _) = racks::configure(&base, id, Some(definition), true).unwrap();
        let hidden = original.racks.as_ref().unwrap()[0].clone();
        assert!(
            serde_json::to_value(&hidden.plan.midi)
                .unwrap()
                .get("audio_inputs")
                .is_none()
        );
        let mut exposed = hidden.clone();
        exposed.plan.midi.as_mut().unwrap().audio_inputs = true;
        let (next, disruptive) =
            racks::configure(&original, id, Some(exposed.clone()), false).unwrap();
        assert!(disruptive);
        let mut restored = session::Session::decode(&next.encode().unwrap()).unwrap();
        assert_eq!(restored.chains, original.chains);
        assert_eq!(restored.racks.as_ref().unwrap()[0], exposed);
        let r = &exposed.plan;
        assert_eq!(
            r.external(false).collect::<Vec<_>>(),
            vec![
                &r.inputs[0].port,
                &r.inputs[1].port,
                &hidden.plan.midi.as_ref().unwrap().input
            ]
        );
        assert_eq!(r.outputs, hidden.plan.outputs);
        assert_eq!(
            racks::configure(&restored, id, Some(hidden.clone()), false)
                .unwrap()
                .0,
            original
        );
        let g = restored.chains.as_mut().unwrap()[0]
            .network
            .as_mut()
            .unwrap();
        g.cables.push(Cable::unity(Pin(id, 0), Pin(id, 0)));
        restored.validate().unwrap();
        assert!(
            racks::configure(&restored, id, Some(hidden), false)
                .unwrap_err()
                .contains("Disconnect")
        );
    }

    #[test]
    fn midi_templates_draw_and_round_trip_the_external_ports() {
        let ctx = Context::default();
        for preset in [Preset::Instrument, Preset::Processor, Preset::Stereo] {
            let id = fresh().unwrap();
            let mut d = Definition {
                name: "Keys".into(),
                plan: blank(id, preset).unwrap(),
            };
            if preset == Preset::Stereo {
                d.plan.midi = Some(midi_bus(false, false).unwrap());
            }
            let mut form = Form {
                preset,
                ..Default::default()
            };
            let mut patch = Patchbay::default();
            let mut frame = ctx.run_ui(RawInput::default(), |ui| {
                ui.set_width(582.);
                fields(ui, &mut patch, &mut d, &mut form, true, false).unwrap();
                assert!(ui.min_rect().width() <= 583.);
            });
            frame.textures_delta.clear();
            let mut base =
                session::Session::decode(include_bytes!("../../tests/m4/empty.json")).unwrap();
            base.schema = 6;
            let (next, _) = racks::configure(&base, id, Some(d), true).unwrap();
            let restored = session::Session::decode(&next.encode().unwrap()).unwrap();
            assert_eq!(next, restored);
            let rack = &restored.racks.as_ref().unwrap()[0].plan;
            assert_eq!(
                rack.external(false).count(),
                if preset == Preset::Stereo { 3 } else { 1 }
            );
            assert_eq!(
                rack.external(true).count(),
                if preset == Preset::Processor { 1 } else { 2 }
            );
            assert!(rack.outputs.iter().all(|o| o.mute && o.sends.len() == 1));
            if preset == Preset::Instrument {
                let graph = restored.chains.as_ref().unwrap()[0]
                    .network
                    .as_ref()
                    .unwrap();
                assert!(graph.cables.is_empty());
            }
            let mut invalid = rack.clone();
            if preset != Preset::Instrument {
                invalid.midi.as_mut().unwrap().audio_inputs = true;
                assert!(invalid.plan_bytes().is_err());
                invalid.midi.as_mut().unwrap().audio_inputs = false;
            }
            invalid.midi.as_mut().unwrap().listen = 17;
            assert!(invalid.plan_bytes().is_err());
        }
    }
}
