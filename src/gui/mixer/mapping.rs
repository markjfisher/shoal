//! Local ordered output paths. The inspector owns submission and acknowledgement.
use super::*;
use crate::session::racks::{MapEdit, OutputMap};

pub(super) struct Draft {
    token: String,
    rows: Vec<OutputMap>,
    selected: usize,
    review: bool,
    pending: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    refusal: Option<String>,
    dry_checked: bool,
}
pub(super) enum Action {
    Keep,
    Cancel,
    Save(String),
}

impl Draft {
    pub fn new(r: &Rack, focus: Focus, token: String) -> Self {
        let selected = r
            .outputs
            .iter()
            .position(|o| matches!(focus,Focus::Cell(_,k)|Focus::Output(k) if k==o.port.id))
            .unwrap_or(0);
        Self {
            token,
            rows: r.outputs.iter().map(OutputMap::from).collect(),
            selected,
            review: false,
            pending: None,
            refusal: None,
            dry_checked: false,
        }
    }
    fn edit(&mut self, ui: &mut Ui, p: &mut Patchbay, r: &Rack, s: &Sources) {
        ui.label("Destination");
        ui.horizontal_wrapped(|ui| {
            for (i, _) in r.outputs.iter().enumerate() {
                if p.clicked(
                    ui.selectable_label(i == self.selected, destination(r, i)),
                    &format!("dest{i}"),
                ) {
                    self.selected = i
                }
            }
        });
        let row = &mut self.rows[self.selected];
        let original = &r.outputs[self.selected];
        ui.separator();
        ui.label("Output mix · select a source to add a send");
        ui.horizontal_wrapped(|ui| {
            for (i, src) in s.0.iter().enumerate() {
                if p.clicked(
                    ui.add_enabled(
                        !row.sends.iter().any(|x| x.source == src.id),
                        Button::new(RichText::new(&src.name).color(src.color)),
                    ),
                    &format!("add_send{i}"),
                ) {
                    row.sends.push(
                        original
                            .sends
                            .iter()
                            .find(|x| x.source == src.id)
                            .copied()
                            .unwrap_or(Send {
                                source: src.id,
                                coefficient: 1.,
                            }),
                    );
                }
            }
        });
        if row.sends.is_empty() {
            ui.colored_label(DIM, "Silence · unmapped");
        }
        let mut remove = None;
        let mut swap = None;
        let n = row.sends.len();
        for (i, x) in row.sends.iter_mut().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().interact_size.y = 28.;
                ui.add_sized([28., 28.], Label::new(format!("{}.", i + 1)));
                if p.clicked(ui.add_enabled(i > 0, Button::new("Up")), &format!("up{i}")) {
                    swap = Some((i, i - 1))
                }
                if p.clicked(
                    ui.add_enabled(i + 1 < n, Button::new("Down")),
                    &format!("down{i}"),
                ) {
                    swap = Some((i, i + 1))
                }
                if p.clicked(ui.button("Remove"), &format!("remove_send{i}")) {
                    remove = Some(i)
                }
                if original.sends.iter().any(|v| v.source == x.source) {
                    ui.label(format!("{:+}", x.coefficient));
                } else {
                    p.clicked(
                        ui.add(
                            DragValue::new(&mut x.coefficient)
                                .range(-1.0..=1.)
                                .speed(0.01)
                                .max_decimals(6),
                        ),
                        &format!("level{i}"),
                    );
                }
                ui.label(s.name(x.source));
            });
        }
        if let Some(i) = remove {
            row.sends.remove(i);
        }
        if let Some((a, b)) = swap {
            row.sends.swap(a, b);
        }
        ui.colored_label(
            DIM,
            "New sends range from -1 to +1 · adjust existing sends in the matrix",
        );
        ui.separator();
        ui.colored_label(
            GOLD,
            if original.bypass {
                "Bypass source · bypass is on"
            } else {
                "Bypass source · used only when bypass is on"
            },
        );
        ui.horizontal_wrapped(|ui| {
            if p.clicked(
                ui.selectable_label(row.dry_input.is_none(), "Silence"),
                "dry_none",
            ) {
                row.dry_input = None;
            }
            for (i, x) in r.inputs.iter().enumerate() {
                if p.clicked(
                    ui.selectable_label(row.dry_input == Some(x.port.id), &x.port.label),
                    &format!("dry{i}"),
                ) {
                    row.dry_input = Some(x.port.id);
                }
            }
        });
    }
    pub fn show(
        &mut self,
        ctx: &Context,
        p: &mut Patchbay,
        r: &Rack,
        s: &Sources,
        token: &str,
    ) -> Action {
        let modal = Modal::new(Id::unique("map"))
            .frame(Frame::new().fill(PANEL).inner_margin(22.).corner_radius(8))
            .show(ctx, |ui| self.content(ui, p, r, s, token));
        if modal.should_close() {
            Action::Cancel
        } else {
            modal.inner
        }
    }

    fn content(
        &mut self,
        ui: &mut Ui,
        p: &mut Patchbay,
        r: &Rack,
        s: &Sources,
        token: &str,
    ) -> Action {
        let mut action = Action::Keep;
        ui.set_width((ui.ctx().content_rect().width() - 80.).clamp(250., 670.));
        ui.heading(if self.review {
            "Review output routing"
        } else {
            "Advanced output routing"
        });
        ui.colored_label(
            GOLD,
            if p.diagnostic() {
                "Mute, bypass and trim stay unchanged"
            } else {
                "Safety mute enforced · mute, bypass and trim stay unchanged"
            },
        );
        if token != self.token {
            ui.colored_label(GOLD, "Session changed · cancel and review the latest plan");
            if p.clicked(ui.button("Cancel"), "cancel_map") {
                action = Action::Cancel
            }
            return action;
        }
        let mut diff = MapEdit {
            matrix: false,
            rack: r.id,
            outputs: vec![],
        };
        ScrollArea::vertical()
            .max_height(ui.ctx().content_rect().height() * 0.55)
            .show(ui, |ui| {
                if !self.review {
                    self.edit(ui, p, r, s);
                }
                for (i, (new, o)) in self.rows.iter().zip(&r.outputs).enumerate() {
                    if *new == OutputMap::from(o) {
                        continue;
                    }
                    diff.outputs.push(new.clone());
                    if self.review {
                        ui.separator();
                        ui.strong(destination(r, i));
                        let dry = |id: Option<KeyId>| dry_name(r, id);
                        ui.label(format!(
                            "Before   {}   /   Bypass source · {}",
                            s.sum(&o.sends),
                            dry(o.dry_input)
                        ));
                        ui.colored_label(
                            MINT,
                            format!(
                                "After      {}   /   Bypass source · {}",
                                s.sum(&new.sends),
                                dry(new.dry_input)
                            ),
                        );
                        ui.label(format!(
                            "Mute {}   /   Bypass {}   /   Trim {} dB",
                            o.mute, o.bypass, o.trim_db
                        ));
                        if o.bypass && o.dry_input != new.dry_input {
                            ui.colored_label(
                                GOLD,
                                "Bypass is on · this changes the audible source.",
                            );
                        }
                    }
                }
            });
        let bypass_changed = self
            .rows
            .iter()
            .zip(&r.outputs)
            .any(|(n, o)| n.dry_input != o.dry_input);
        let valid = !diff.outputs.is_empty()
            && match diff.propose(r) {
                Ok(_) => true,
                Err(e) => {
                    ui.colored_label(GOLD, e);
                    false
                }
            };
        if self.review {
            if let Some(rx) = &self.pending {
                use std::sync::mpsc::TryRecvError;
                match rx.try_recv() {
                    Ok(result) => {
                        self.refusal = result.err();
                        self.pending = None;
                    }
                    Err(TryRecvError::Empty) => {
                        ui.label("Checking paths…");
                        ui.ctx().request_repaint();
                    }
                    Err(TryRecvError::Disconnected) => {
                        self.refusal = Some("Preview unavailable".into());
                        self.pending = None;
                    }
                }
            }
            if let Some(reason) = &self.refusal {
                ui.colored_label(GOLD, reason);
            }
            if bypass_changed {
                ui.colored_label(
                    GOLD,
                    "Bypass skips processing and trim. Output mute still applies.",
                );
                p.clicked(
                    ui.checkbox(
                        &mut self.dry_checked,
                        "I reviewed the changed bypass sources",
                    ),
                    "map_checked",
                );
            }
        }
        ui.horizontal_wrapped(|ui| {
            if p.clicked(ui.button("Cancel"), "cancel_map") {
                action = Action::Cancel
            }
            if self.review {
                if p.clicked(
                    ui.add_enabled(self.pending.is_none(), Button::new("Back")),
                    "back_map",
                ) {
                    self.review = false;
                    self.dry_checked = false
                }
                if p.clicked(
                    ui.add_enabled(
                        valid
                            && (!bypass_changed || self.dry_checked)
                            && self.pending.is_none()
                            && self.refusal.is_none(),
                        Button::new("Save output routing"),
                    ),
                    "save_map",
                ) {
                    action = Action::Save(serde_json::to_string(&diff).unwrap())
                }
            } else if !bypass_changed {
                if p.clicked(
                    ui.add_enabled(valid, Button::new("Save output mix")),
                    "save_map",
                ) {
                    action = Action::Save(serde_json::to_string(&diff).unwrap());
                }
            } else if p.clicked(
                ui.add_enabled(valid, Button::new("Review changes…")),
                "review_map",
            ) {
                self.review = true;
                self.refusal = None;
                self.pending = Some(p.managed.as_ref().unwrap().authority.preview_map(
                    ui.ctx(),
                    &diff,
                    self.token.clone(),
                ));
            }
        });
        action
    }
}
