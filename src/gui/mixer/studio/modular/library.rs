use super::*;
use crate::session::store;
impl Editor {
    pub(super) fn save(&mut self, c: &Chain, n: &Node) {
        let t = snapshot(c, n);
        if self
            .library
            .as_ref()
            .is_some_and(|lib| lib.iter().any(|e| e.root.name == t.root.name))
        {
            self.replace = Some(t)
        } else {
            self.write(&t, None)
        }
    }
    fn write(&mut self, t: &Template, old: Option<&Template>) {
        match store::snapshot(t, old) {
            Ok(()) => {
                self.notice = format!("Saved {} to library", t.root.name);
                self.library = None;
            }
            Err(e) => self.error = e,
        }
    }
    pub(super) fn library(
        &mut self,
        ui: &mut Ui,
        p: &mut Patchbay,
        edit: bool,
        a: &mut Option<Action>,
    ) {
        ui.separator();
        ui.horizontal(|ui| {
            ui.strong("Rack library");
            if ui.small_button("Refresh").clicked() {
                self.library = None;
                self.replace = None
            }
        });
        let lib = self.library.get_or_insert_with(|| {
            let mut entries = vec![];
            if let Ok(dir) =
                store::library_dir().and_then(|d| std::fs::read_dir(d).map_err(|e| e.to_string()))
            {
                for f in dir.flatten().take(256) {
                    if !f.path().to_string_lossy().ends_with(".json") {
                        continue;
                    }
                    match store::read(&f.path()).and_then(|b| {
                        serde_json::from_slice::<Template>(&b).map_err(|e| e.to_string())
                    }) {
                        Ok(t) if t.validate().is_ok() => entries
                            .push((t, f.path().to_string_lossy().ends_with(".previous.json"))),
                        _ => {
                            self.error =
                                "Unreadable library snapshot. Check previous version.".into()
                        }
                    }
                }
            }
            entries.sort_by_key(|(t, b)| (*b, t.root.name.clone()));
            entries
                .into_iter()
                .map(|(mut t, b)| {
                    if b {
                        t.root.name.push_str(" (previous)")
                    }
                    t
                })
                .collect()
        });
        if let Some(t) = self.replace.clone() {
            ui.label(format!("Replace {} for future inserts?", t.root.name));
            if ui.button("Cancel").clicked() {
                self.replace = None
            }
            if edit && ui.button("Replace").clicked() {
                let old = lib.iter().find(|v| v.root.name == t.root.name).cloned();
                self.write(&t, old.as_ref());
                self.replace = None
            }
            return;
        }
        if lib.is_empty() {
            ui.label("Group processors and save a rack to reuse it here.");
        }
        for (i, t) in lib.iter().enumerate() {
            let Kind::Rack(g) = &t.root.kind else {
                continue;
            };
            ui.strong(&t.root.name);
            ui.label(format!(
                "{} in   /   {} out   ·   {} processors",
                g.inputs.len(),
                g.outputs.len(),
                g.nodes.len()
            ));
            ui.collapsing("Boundary", |ui| {
                for p in &g.inputs {
                    ui.label(format!("In   {}", p.label));
                }
                for p in &g.outputs {
                    ui.label(format!("Out   {}", p.label));
                }
            });
            for x in &t.processors {
                ui.label(&x.plugin.name);
            }
            if click(ui, p, edit, "Insert rack", &format!("library{i}")) {
                *a = Some(Action::Paste(Box::new(t.clone())))
            }
        }
    }
    pub(super) fn ports(
        &mut self,
        ui: &mut Ui,
        p: &mut Patchbay,
        g: &Network,
        edit: bool,
        a: &mut Option<Action>,
    ) {
        let b = self.boundary.as_mut().unwrap();
        ui.heading("Named boundaries");
        ui.label("Retained pins keep their IDs. Disconnect pins before removing them.");
        let preset = ui
            .horizontal(|ui| {
                if ui.button("Mono").clicked() {
                    Some(1)
                } else if ui.button("Stereo").clicked() {
                    Some(2)
                } else {
                    None
                }
            })
            .inner;
        for (src, list) in [(false, &mut b.inputs), (true, &mut b.outputs)] {
            let name = if src { "Out" } else { "In" };
            ui.strong(name);
            let mut n = preset.unwrap_or(list.len());
            ui.add(DragValue::new(&mut n).range(0..=64));
            list.truncate(n);
            while list.len() < n {
                let Ok(id) = fresh() else { return };
                list.push(shoal::dsp::Port {
                    id,
                    label: format!("{name} {}", list.len() + 1),
                    channel: None,
                });
            }
            let mut up = None;
            for (i, port) in list.iter_mut().enumerate() {
                if let Some(n) = preset {
                    port.channel = (n == 2).then(|| if i == 0 { "FL" } else { "FR" }.into())
                }
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(i > 0, Button::new("Up"))
                        .on_hover_text("Move this port up")
                        .clicked()
                    {
                        up = Some(i)
                    }
                    let channel = 100.;
                    let label =
                        (ui.available_width() - channel - ui.spacing().item_spacing.x - 20.)
                            .max(60.);
                    ui.add(TextEdit::singleline(&mut port.label).desired_width(label));
                    let mut s = port.channel.clone().unwrap_or_default();
                    if ui
                        .add(
                            TextEdit::singleline(&mut s)
                                .hint_text("Channel")
                                .desired_width(channel),
                        )
                        .changed()
                    {
                        port.channel = (!s.is_empty()).then_some(s)
                    }
                });
            }
            if let Some(i) = up {
                list.swap(i - 1, i)
            }
        }
        ui.strong("Parent connections");
        for e in &g.cables {
            if e.to.0 == b.id || e.from.0 == b.id {
                ui.label(format!(
                    "{} to {}",
                    title(g, e.from, true),
                    title(g, e.to, false)
                ));
            }
        }
        if click(ui, p, edit, "Apply ports", "apply_ports") {
            *a = Some(Action::Boundary(Box::new(self.boundary.take().unwrap())))
        }
        if click(ui, p, true, "Cancel", "cancel_ports") {
            self.boundary = None
        }
    }
}
