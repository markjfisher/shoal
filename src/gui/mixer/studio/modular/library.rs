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
        ui.heading(format!(
            "{} / Manage ports",
            g.node(b.id).map_or("Rack", |n| n.name.as_str())
        ));
        ui.label("Parent rack only · inherits MIDI. Disconnect pins before removing them.");
        for (title, list) in [
            ("Audio inputs", &mut b.inputs),
            ("Audio outputs", &mut b.outputs),
        ] {
            if let Err(e) = ui
                .add_enabled_ui(edit, |ui| {
                    crate::gui::boundary::rows(ui, title, list, |p| p, |p| p)
                })
                .inner
            {
                ui.colored_label(GOLD, e);
                return;
            }
        }
        if !edit {
            ui.label("Enable Managed Edit and finish pending changes to edit ports.");
        }
        let mut ready = edit;
        if let Some(child) = g.scope(b.id) {
            ui.strong("Internal connections");
            for e in &child.cables {
                if e.to.0 == b.id || e.from.0 == b.id {
                    ui.label(format!(
                        "{} to {}",
                        title(child, e.from, true),
                        title(child, e.to, false)
                    ));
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
            for scope in [g, child] {
                use shoal::latency::{Join, Rule};
                for t in &scope.timing {
                    if let Rule::Off(Join::Cable(to)) | Rule::Delay(Join::Cable(to), ..) = t
                        && to.0 == b.id
                    {
                        ui.label(format!("Timing at {}", title(scope, *to, false)));
                    }
                    if let Rule::Delay(Join::Cable(_), from, n) = t
                        && from.0 == b.id
                    {
                        ui.label(format!(
                            "Delay from {} · {n} frames",
                            title(scope, *from, true)
                        ));
                    }
                }
            }
            // Review removals by identity on both sides. The authoritative
            // graph edit validates timing rules and remaps both scopes.
            for (input, old, new) in [
                (true, &child.inputs, &b.inputs),
                (false, &child.outputs, &b.outputs),
            ] {
                for (i, port) in old.iter().enumerate() {
                    let pin = Pin(b.id, i);
                    if !new.iter().any(|p| p.id == port.id)
                        && (child
                            .cables
                            .iter()
                            .any(|e| if input { e.from == pin } else { e.to == pin })
                            || g.cables
                                .iter()
                                .any(|e| if input { e.to == pin } else { e.from == pin }))
                    {
                        ui.colored_label(
                            GOLD,
                            format!("Disconnect {} before removing it", port.label),
                        );
                        ready = false;
                    }
                }
            }
        }
        if click(ui, p, ready, "Apply ports", "apply_ports") {
            *a = Some(Action::Boundary(Box::new(self.boundary.take().unwrap())))
        }
        if click(ui, p, true, "Cancel", "cancel_ports") {
            self.boundary = None
        }
    }
}
