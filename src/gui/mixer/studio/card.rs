use super::*;
use shoal::plugins::RN;

pub(super) fn units(t: &Instance, i: usize) -> (&str, f32, &str) {
    let d = &t.plugin;
    let b = &d.ports[i];
    if d.label == RN {
        match d.key(i).strip_prefix(RN) {
            Some(":vad_threshold") => return ("Threshold", 100., "%"),
            Some(":vad_grace_period") => return ("Grace", 10., "ms"),
            Some(":vad_retroactive_grace_period") => return ("Retroactive", 10., "ms"),
            _ => (),
        }
    }
    if d.label == "noise_suppressor_mono" {
        match i {
            2 => return ("Threshold", 1., "%"),
            3 => return ("Grace", 1., "ms"),
            4 => return ("Retroactive", 1., "ms"),
            _ => (),
        }
    }
    let unit = if d.label == "amp_mono" {
        "×"
    } else {
        d.metadata
            .as_ref()
            .map_or("", |l| l.pins[i].unit.rsplit('#').next().unwrap_or(""))
    };
    (&b.name, 1., unit)
}
pub(super) fn display(x: f32, scale: f32) -> f32 {
    if scale == 100. {
        (x * scale).round()
    } else {
        x * scale
    }
}

type Conversion = std::sync::mpsc::Receiver<Result<f32, String>>;

pub(in crate::gui::mixer) struct Draft {
    id: KeyId,
    key: String,
    revision: u64,
    service: Value,
    program: Value,
    generation: Value,
    edit: Value,
    sent_value: Option<f32>,
    original: f32,
    text: String,
    units: String,
    value: f32,
    dragging: bool,
    finish: bool,
    pub(super) submitted: bool,
    converting: Option<Conversion>,
    ticket: Option<String>,
    sent: Instant,
    start: Instant,
}

impl Draft {
    pub(super) fn target(&self) -> Option<f32> {
        (self.dragging || self.finish).then_some(self.value)
    }
    pub(super) fn matches(&self, id: KeyId, key: &str) -> bool {
        self.id == id && self.key == key
    }
}
// Precision entry is infrequent. Run the vendor parser in a bounded helper,
// never on the GUI thread or in the audio callback.
fn parse(
    ctx: Context,
    state: &State,
    t: &Instance,
    i: usize,
    text: String,
) -> Result<Conversion, String> {
    use std::os::{fd::OwnedFd, unix::net::UnixDatagram};
    use std::process::Stdio;
    let path = catalog::path(state, t)?;
    let mut instance = t.clone();
    instance.presets.clear();
    let timeout = if instance.plugin.slow_lifecycle(&path) {
        8
    } else {
        2
    };
    let data = serde_json::to_vec(&(instance, i, text)).map_err(|e| e.to_string())?;
    if data.len() > shoal::plugins::EDITOR_BYTES {
        return Err("Plugin state too large for precision entry".into());
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let run = || -> std::io::Result<f32> {
            let (local, remote) = UnixDatagram::pair()?;
            local.set_read_timeout(Some(Duration::from_secs(timeout)))?;
            if data.len() > 200000 {
                rustix::net::sockopt::set_socket_send_buffer_size(&local, data.len() + 4096)?;
            }
            local.send(&data)?;
            let mut child = shoal::plugins::helper_command()?
                .arg("parse-value")
                .arg(path)
                .env_remove("SHOAL_D5_CHILD")
                .env_remove("SHOAL_SESSION_FILE")
                .stdin(Stdio::from(OwnedFd::from(remote)))
                .stdout(Stdio::null())
                .spawn()?;
            let mut bytes = [0; 5];
            let n = local.recv(&mut bytes);
            let _ = child.kill();
            let _ = child.wait();
            if n? != 4 {
                return Err(std::io::ErrorKind::InvalidData.into());
            }
            Ok(f32::from_le_bytes(bytes[..4].try_into().unwrap()))
        };
        let _ =
            tx.send(run().map_err(|_| {
                "Cannot convert this value. Check the range or use the slider.".into()
            }));
        ctx.request_repaint();
    });
    Ok(rx)
}

impl Panel {
    // Coalesce intermediate movement. The response and the watch frame can
    // arrive in either order. Only replace a preview we still own.
    pub(in crate::gui::mixer) fn flush_gesture(
        &mut self,
        ui: &Ui,
        p: &mut Patchbay,
        s: &State,
        rack: KeyId,
        current: bool,
    ) {
        let syncing = self.live.row["valid"] == false;
        #[cfg(feature = "lv2")]
        let syncing = syncing || self.draft.as_ref().is_some_and(|d| p.native.syncing(d.id));
        // Escape may race the first preview acknowledgement. Dropping its
        // socket releases the lease even if the reply arrived a frame later.
        if self.release_preview && !p.status.pending {
            self.release_preview = false;
            if let Some(a) = &mut p.managed {
                a.hold = None;
            }
        }
        let Some(d) = &mut self.draft else {
            return;
        };
        let tmp = &s.data["studio"]["temporary"][rack.to_string()];
        let live = &self.live.row;
        if syncing
            || d.program != live["program"]
            || d.generation != live["generation"]
            || !current
            || !p.enabled
            || d.service != s.data["instance"]
            || d.program.is_null() && d.revision != s.doc.revision
            || !d.submitted && ui.input(|i| i.key_pressed(Key::Escape))
            || p.status.failed
            || p.status.unknown
            || !d.submitted && d.dragging && d.start.elapsed() > Duration::from_secs(29)
        {
            if !d.submitted && d.dragging {
                ui.ctx().stop_dragging();
            }
            self.release_preview = d.ticket.is_some() && p.status.pending;
            self.draft = None;
            if let Some(a) = &mut p.managed {
                a.hold = None
            }
            return;
        }
        if !d.program.is_null() && live["edit"] != d.edit {
            // Only rebase our own acknowledged, still-held gesture.
            let accepted = d.sent_value.is_some_and(|v| {
                live["edit"].as_u64() == d.edit.as_u64().map(|n| n + 1)
                    && s.doc
                        .chains
                        .iter()
                        .flatten()
                        .flat_map(|c| &c.processors)
                        .find(|t| t.id == d.id)
                        .is_some_and(|t| self.live.raw(t, &d.key) == v)
            });
            if !accepted || d.submitted {
                if !accepted {
                    ui.ctx().stop_dragging();
                }
                self.draft = None;
                return;
            }
            d.original = d.sent_value.take().unwrap();
            d.edit = live["edit"].clone();
        }
        // Keep the submitted target on screen across both the command and
        // the gap before the next session snapshot. Never send it twice.
        if d.submitted {
            if d.sent.elapsed() >= Duration::from_secs(16) {
                self.draft = None;
                self.message = "Save unconfirmed. Check the saved parameter value.".into();
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
            return;
        }
        if let Some(rx) = &d.converting {
            match rx.try_recv() {
                Ok(Ok(v)) => {
                    d.value = v;
                    d.finish = true;
                    d.converting = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                _ => {
                    self.message =
                        "Cannot convert this value. Check the range or use the slider.".into();
                    self.draft = None;
                    return;
                }
            }
        }
        if d.dragging && !ui.input(|i| i.pointer.primary_down()) {
            d.finish = true;
        }
        if !d.dragging && !d.finish {
            return;
        }
        ui.ctx().request_repaint_after(Duration::from_millis(33));
        if p.status.pending || p.managed.as_ref().is_none_or(|a| a.action.is_some()) {
            return;
        }
        if !d.program.is_null() {
            if d.sent_value.is_some() {
                if d.sent.elapsed() > Duration::from_secs(3) {
                    self.message = "Live edit unconfirmed. Check the current value.".into();
                    self.draft = None;
                }
                return;
            }
            if live["busy"] == true || !d.finish && d.sent.elapsed() < Duration::from_millis(65) {
                return;
            }
            if d.value == d.original {
                if d.finish {
                    self.draft = None;
                }
                return;
            }
            self.live
                .send(p, rack, json!({"key":d.key,"value":d.value}));
            d.sent_value = Some(d.value);
            d.submitted = d.finish;
            d.sent = Instant::now();
            return;
        }
        if let Some(ticket) = &d.ticket {
            if tmp["ticket"] != *ticket {
                if s.token() == *ticket && d.sent.elapsed() < Duration::from_secs(3) {
                    return;
                }
                self.draft = None;
                self.message = "Preview ended. Check the saved value.".into();
                return;
            }
        } else if !tmp.is_null() {
            self.draft = None;
            return;
        }
        if d.finish && d.value == d.original {
            if d.ticket.is_some() {
                send(p, Edit::Cancel { rack });
            }
            self.draft = None;
            return;
        }
        if !d.finish {
            if d.sent.elapsed() < Duration::from_millis(65)
                || tmp["value"].as_f64().is_some_and(|v| v as f32 == d.value)
            {
                return;
            }
            d.ticket = Some(s.token());
            d.sent = Instant::now();
        }
        send(
            p,
            Edit::Set {
                rack,
                id: d.id,
                key: d.key.clone(),
                value: d.value,
                temporary: !d.finish,
            },
        );
        if d.finish {
            self.release_preview = d.ticket.is_some();
            d.submitted = true;
            d.sent = Instant::now();
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn parameter(
        &mut self,
        ui: &mut Ui,
        p: &mut Patchbay,
        state: &State,
        t: &Instance,
        i: usize,
        n: Option<usize>,
        shown: &str,
    ) {
        let d = &t.plugin;
        let b = &d.ports[i];
        let id = t.id;
        let key = d.key(i);
        let saved = self.live.raw(t, &key);
        let (name, scale, unit) = units(t, i);
        let name = self.parameters.name(t, i, name);
        let choices = d
            .metadata
            .as_ref()
            .map_or(&[][..], |l| l.pins[i].choices.as_slice());
        let active = self.draft.as_ref().filter(|a| a.id == id && a.key == key);
        let raw = active.map_or(saved, |a| a.value);
        let mut x = display(raw, scale);
        let units = active
            .filter(|a| !a.dragging && !a.finish)
            .map_or(shown, |a| a.units.as_str());
        let modern = d.modern() && !units.ends_with("norm.");
        let mut text = active
            .filter(|a| !a.dragging && !a.finish)
            .map(|a| a.text.clone())
            .unwrap_or_else(|| if modern { shown.into() } else { x.to_string() });
        let mut drag = false;
        let mut finish = false;
        let mut typing = false;
        let mut enter = false;
        let mut blur = false;
        let busy = self.live.row["valid"] == false
            || self.draft.as_ref().is_some_and(|a| {
                a.converting.is_some() || a.finish || (a.dragging && active.is_none())
            });
        #[cfg(feature = "lv2")]
        let busy = busy || p.native.syncing(id);
        let cancel = ui.input(|i| i.key_pressed(Key::Escape));
        ui.push_id(("plugin-control", id, i, n), |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if b.toggle {
                        let mut on = x >= 0.5;
                        if ui.checkbox(&mut on, name).changed() {
                            x = u8::from(on) as f32;
                            finish = true;
                        }
                    } else if !choices.is_empty() {
                        ui.label(name);
                        ComboBox::from_id_salt("choice")
                            .selected_text(
                                choices.iter().find(|(v, _)| *v == saved).unwrap().1.clone(),
                            )
                            .show_ui(ui, |ui| {
                                for (v, label) in choices {
                                    if ui.selectable_label(*v == saved, label).clicked() {
                                        x = *v;
                                        finish = true;
                                    }
                                }
                            });
                    } else {
                        if n.is_some() {
                            ui.add_sized([130., 24.], Label::new(name).halign(Align::Min));
                        }
                        if let (Some(lo), Some(hi)) = (b.min, b.max)
                            && hi > lo
                        {
                            ui.spacing_mut().slider_width =
                                (ui.available_width() - 156.).clamp(80., 340.);
                            let mut slider = Slider::new(&mut x, lo * scale..=hi * scale)
                                .smart_aim(false)
                                .show_value(false)
                                .logarithmic(b.logarithmic);
                            if b.integer || scale == 100. {
                                slider = slider.integer()
                            }
                            if scale == 10. {
                                slider = slider.step_by(10.)
                            }
                            let bar = ui.add(slider);
                            if let Some(n) = n {
                                p.clicked(bar.clone(), &format!("slider{n}_{i}"));
                            } else {
                                p.clicked(bar.clone(), "plugin_slider");
                            }
                            drag = bar.dragged()
                                && (bar.changed() || active.is_some_and(|a| a.dragging));
                            finish = bar.drag_stopped() && active.is_some_and(|a| a.dragging)
                                || bar.changed() && !bar.dragged();
                        }
                        let field = ui.add(
                            TextEdit::singleline(&mut text)
                                .desired_width(100.)
                                .text_color(MINT),
                        );
                        typing = field.changed();
                        blur = field.lost_focus();
                        enter = (typing || active.is_some())
                            && field.lost_focus()
                            && ui.input(|i| i.key_pressed(Key::Enter));
                        let tag =
                            n.map_or_else(|| "plugin_value".into(), |n| format!("inline{n}_{i}"));
                        p.clicked(field.on_hover_text("Enter to save · Esc to cancel"), &tag);
                        if !modern && !matches!(unit, "" | "normalised") {
                            ui.label(unit);
                        }
                    }
                });
            })
        });
        if blur
            && !(enter || drag || finish)
            && active.is_some_and(|a| !a.dragging && a.converting.is_none() && !a.finish)
        {
            self.draft = None;
            return;
        }
        if busy || cancel || !(drag || finish || typing || enter) {
            return;
        }
        self.message.clear();
        let mut converting = None;
        if enter {
            if modern {
                let input = values::input(&text, units);
                match parse(ui.ctx().clone(), state, t, i, input) {
                    Ok(rx) => converting = Some(rx),
                    Err(e) => {
                        self.message = e;
                        return;
                    }
                }
            } else {
                x = values::input(&text, units).parse().unwrap_or(f32::NAN);
                finish = true;
            }
        }
        if (drag || finish) && !d.valid(i, x / scale) {
            self.message = format!("Check {name} range and precision");
            return;
        }
        let last = active.map(|a| (a.ticket.clone(), a.sent, a.start));
        let (ticket, sent, start) = last.unwrap_or_else(|| {
            (
                None,
                Instant::now() - Duration::from_secs(1),
                Instant::now(),
            )
        });
        self.parameters.focus(id, i);
        self.draft = Some(Draft {
            id,
            key,
            revision: state.doc.revision,
            service: state.data["instance"].clone(),
            program: self.live.row["program"].clone(),
            generation: self.live.row["generation"].clone(),
            edit: self.live.row["edit"].clone(),
            sent_value: active.and_then(|a| a.sent_value),
            original: saved,
            text,
            units: units.into(),
            value: x / scale,
            dragging: drag,
            finish,
            submitted: false,
            converting,
            ticket,
            sent,
            start,
        });
        ui.ctx().request_repaint();
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn inline(
        &mut self,
        ui: &mut Ui,
        p: &mut Patchbay,
        state: &State,
        enabled: bool,
        t: &Instance,
        n: usize,
        expanded: bool,
    ) {
        let d = &t.plugin;
        let custom = self.parameters.order(ui, p, state, t, true);
        let pinned = custom.is_some();
        let mut order = custom.unwrap_or_else(|| (0..d.ports.len()).collect());
        if !pinned && d.label == RN {
            order.sort_by_key(|&i| match units(t, i).0 {
                "Threshold" => 0,
                "Grace" => 1,
                "Retroactive" => 2,
                "Enabled" => 3,
                _ => 4,
            });
        }
        for i in order {
            let b = &d.ports[i];
            if !d.editable(i) {
                if (expanded || pinned) && !b.audio && !b.input {
                    self.feedback_row(ui, t, i, p.status.pending);
                    if !expanded {
                        break;
                    }
                }
                continue;
            }
            let shown = self.display_value(t, i);
            ui.add_enabled_ui(enabled || self.draft.is_some(), |ui| {
                self.parameter(ui, p, state, t, i, Some(n), &shown)
            });
            if !expanded {
                break;
            }
        }
    }

    pub(super) fn presets(&mut self, ui: &mut Ui, p: &mut Patchbay, t: &Instance, rack: KeyId) {
        let id = t.id;
        ui.separator();
        ui.strong("Presets");
        ui.horizontal_wrapped(|ui| {
            p.clicked(
                ui.add(
                    TextEdit::singleline(&mut self.preset_name)
                        .hint_text("New preset")
                        .desired_width(140.),
                ),
                "preset_name",
            );
            let name = self.preset_name.trim().to_owned();
            if p.clicked(
                ui.add_enabled(
                    !name.is_empty() && !t.presets.contains_key(&name),
                    Button::new("Save preset"),
                ),
                "preset_save",
            ) {
                send(p, Edit::SavePreset { rack, id, name });
                self.preset_name.clear()
            }
        });
        for (factory, items) in [
            (false, Some(&t.presets)),
            (true, t.plugin.metadata.as_ref().map(|l| &l.factory)),
        ] {
            for (name, snap) in items.into_iter().flatten() {
                let preview = (id, factory, name.clone());
                let selected = self.preview.as_ref() == Some(&preview);
                let origin = if factory { "Factory" } else { "User" };
                if p.clicked(
                    ui.selectable_label(selected, format!("{origin}   /   {name}")),
                    &format!("preset_{name}"),
                ) {
                    self.preview = (!selected).then_some(preview);
                }
                if selected {
                    ui.push_id((id, factory, name), |ui| preset_table(ui, t, snap));
                    if p.clicked(ui.button("Apply preset"), "preset_apply") {
                        send(
                            p,
                            Edit::ApplyPreset {
                                rack,
                                id,
                                name: name.clone(),
                                factory,
                            },
                        );
                        self.preview = None
                    }
                }
            }
        }
    }
}

fn preset_table(ui: &mut Ui, t: &Instance, snapshot: &shoal::plugins::Snapshot) {
    ui.spacing_mut().item_spacing = vec2(6., 3.);
    let indices: Vec<_> = (0..t.plugin.ports.len())
        .filter(|&i| t.plugin.editable(i))
        .collect();
    // Keep both the header and rows clear of the floating scrollbars.
    const INSET: f32 = 7.;
    let width = ui.available_width() - 2. * (INSET + ui.spacing().item_spacing.x);
    let numeric = (width * 0.31).min(160.);
    let row = |ui: &mut Ui, title: &str, current: &str, preset: &str, changed: Option<bool>| {
        ui.horizontal(|ui| {
            let color = if changed.is_some() { TEXT } else { DIM };
            ui.add_space(INSET);
            let left = Layout::left_to_right(Align::Center);
            let right = Layout::right_to_left(Align::Center);
            let highlight = if changed == Some(true) { MINT } else { DIM };
            for (value, tint, size, layout) in [
                (title, color, width - 2. * numeric, left),
                (current, color, numeric, right),
                (preset, highlight, numeric, right),
            ] {
                ui.allocate_ui_with_layout(vec2(size, 22.), layout, |ui| {
                    ui.set_min_width(size);
                    ui.add(Label::new(RichText::new(value).color(tint)).truncate());
                });
            }
        });
    };
    if !indices.is_empty() {
        row(ui, "Parameter", "Current", "Preset", None);
        ui.separator();
        ScrollArea::vertical()
            .id_salt("preset-values")
            .max_height(300.)
            .show_rows(ui, 22., indices.len(), |ui, range| {
                for &i in &indices[range] {
                    let key = t.plugin.key(i);
                    let Some(&target) = snapshot.controls.get(&key) else {
                        continue;
                    };
                    let saved = t.controls[&key];
                    let (name, scale, unit) = units(t, i);
                    let format = |x: f32| {
                        if t.plugin.ports[i].toggle {
                            return if x >= 0.5 { "On".into() } else { "Off".into() };
                        }
                        let unit = match unit {
                            "db" => "dB",
                            "normalised" => "norm.",
                            other => other,
                        };
                        values::summary(display(x, scale), unit)
                    };
                    row(
                        ui,
                        name,
                        &format(saved),
                        &format(target),
                        Some(saved != target),
                    );
                }
            });
    }
    if !snapshot.state.is_empty() {
        ui.small(format!("{} state properties", snapshot.state.len()));
    }
}
