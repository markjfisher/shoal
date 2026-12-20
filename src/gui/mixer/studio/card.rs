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
        d.lv2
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

pub(in crate::gui::mixer) struct Draft {
    id: KeyId,
    key: String,
    token: String,
    text: String,
    started: Instant,
}
impl Panel {
    // Only the most recent drag position is painted. A completed gesture is
    // one authoritative command. Try in the inspector leases a renderer target.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn inline(
        &mut self,
        ui: &mut Ui,
        p: &mut Patchbay,
        state: &State,
        rack: KeyId,
        t: &Instance,
        n: usize,
        expanded: bool,
    ) {
        let d = &t.plugin;
        let id = t.id;
        let token = state.token();
        let cancel = ui.input(|i| i.key_pressed(Key::Escape));
        if cancel {
            self.message.clear()
        }
        if self
            .draft
            .as_ref()
            .is_some_and(|a| a.token != token || a.started.elapsed().as_secs() > 30 || cancel)
        {
            self.draft = None
        }
        let mut order = (0..d.ports.len()).collect::<Vec<_>>();
        if d.label == RN {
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
            let key = d.key(i);
            if !d.editable(i) {
                if expanded
                    && !b.audio
                    && !b.input
                    && let Some(x) = self.shown["readings"][id.to_string()][&key].as_f64()
                {
                    ui.colored_label(
                        DIM,
                        format!(
                            "{}   {x:.2} {}",
                            b.name,
                            if b.name == "Latency" { "frames" } else { "" }
                        ),
                    );
                }
                continue;
            }
            let saved = t.controls[&key];
            let (name, scale, unit) = units(t, i);
            let active = self.draft.as_ref().filter(|a| a.id == id && a.key == key);
            let mut text =
                active.map_or_else(|| display(saved, scale).to_string(), |a| a.text.clone());
            let mut changed = false;
            let mut commit = false;
            let choices = d
                .lv2
                .as_ref()
                .map_or(&[][..], |l| l.pins[i].choices.as_slice());
            ui.push_id((id, i), |ui| {
                ui.horizontal_wrapped(|ui| {
                    let mut x = text.parse::<f32>().unwrap_or(saved * scale);
                    if b.toggle {
                        let mut on = x != 0.;
                        if ui.checkbox(&mut on, name).changed() {
                            text = u8::from(on).to_string();
                            commit = true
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
                                        text = v.to_string();
                                        commit = true
                                    }
                                }
                            });
                    } else {
                        ui.add_sized([130., 24.], Label::new(name).halign(Align::Min));
                        if let (Some(lo), Some(hi)) = (b.min, b.max)
                            && hi > lo
                        {
                            ui.spacing_mut().slider_width =
                                (ui.available_width() * 0.42).clamp(95., 340.);
                            let mut slider = Slider::new(&mut x, lo * scale..=hi * scale)
                                .show_value(false)
                                .logarithmic(b.logarithmic);
                            if b.integer || scale == 100. {
                                slider = slider.integer()
                            }
                            if scale == 10. {
                                slider = slider.step_by(10.)
                            }
                            let bar = ui.add(slider);
                            p.clicked(bar.clone(), &format!("slider{n}_{i}"));
                            if bar.changed() && !cancel {
                                text = x.to_string();
                                changed = true;
                                commit = !bar.dragged();
                            }
                            commit |= bar.drag_stopped() && active.is_some();
                        }
                        let field = ui.add(
                            TextEdit::singleline(&mut text)
                                .desired_width(82.)
                                .text_color(MINT),
                        );
                        changed |= field.changed();
                        commit |= field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        p.clicked(field, &format!("inline{n}_{i}"));
                        ui.label(unit);
                    }
                    if active.is_some() {
                        ui.colored_label(
                            GOLD,
                            format!("Saved {}  ·  Esc cancels", display(saved, scale)),
                        );
                    }
                })
            });
            if changed {
                self.draft = Some(Draft {
                    id,
                    key: key.clone(),
                    text: text.clone(),
                    token: token.clone(),
                    started: Instant::now(),
                });
            }
            if commit && !cancel {
                if let Ok(x) = text.parse::<f32>()
                    && d.valid(i, x / scale)
                {
                    self.draft = None;
                    self.message.clear();
                    if x / scale != saved {
                        self.selected = Some(id);
                        send(
                            p,
                            Edit::Set {
                                rack,
                                id,
                                key,
                                value: x / scale,
                                temporary: false,
                            },
                        );
                    }
                } else {
                    self.message = match scale as i32 {
                        100 => "Enter a whole percentage from 0 to 100".into(),
                        10 => format!(
                            "Enter a multiple of 10 ms up to {} ms",
                            b.max.unwrap_or_default() * scale
                        ),
                        _ => format!("Check {name} range and precision"),
                    }
                }
            }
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
            (true, t.plugin.lv2.as_ref().map(|l| &l.factory)),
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
                    for i in 0..t.plugin.ports.len() {
                        let k = t.plugin.key(i);
                        if let Some(x) = snap.controls.get(&k) {
                            let (title, scale, unit) = units(t, i);
                            ui.label(format!(
                                "{title}   {}  to  {} {unit}",
                                display(t.controls[&k], scale),
                                display(*x, scale)
                            ));
                        }
                    }
                    ui.colored_label(DIM, format!("{} state properties", snap.state.len()));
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
