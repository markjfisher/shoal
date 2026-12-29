use super::*;
impl Editor {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn inspector(
        &mut self,
        ui: &mut Ui,
        panel: &mut Panel,
        view: &mut View,
        p: &mut Patchbay,
        state: &State,
        r: &Rack,
        c: &Chain,
        g: &Network,
        edit: bool,
        ready: bool,
        action: &mut Option<Action>,
        unity: &mut bool,
    ) {
        let scope = g.id;
        let selected = view.single().and_then(|id| g.node(id));
        let mut inspect = selected.and_then(|n| instance(c, n.id));

        if self.group {
            ui.heading("Group as rack");
            p.clicked(
                ui.add(TextEdit::singleline(&mut self.name).hint_text("Rack name")),
                "group_name",
            );
            ui.checkbox(&mut self.merge, "Include complete return sums");
            let mut preview = g.clone();
            if let Ok(k) = preview.group(&view.chosen, self.name.clone(), self.merge, &mut fresh) {
                let child = preview.scope(k).unwrap();
                ui.label(format!(
                    "{} inputs   /   {} outputs",
                    child.inputs.len(),
                    child.outputs.len()
                ));
                for e in &child.cables {
                    ui.label(format!(
                        "{} × {}   to   {}",
                        title(child, e.from, true),
                        e.weight,
                        title(child, e.to, false)
                    ));
                }
            }
            if click(
                ui,
                p,
                edit && !self.name.trim().is_empty(),
                "Group",
                "group_apply",
            ) {
                *action = Some(Action::Group);
                self.group = false;
            }
            if ui.button("Cancel").clicked() {
                self.group = false
            }
            return;
        }
        if self.boundary.is_some() {
            self.ports(ui, p, g, edit, action);
            return;
        }
        if self.delete {
            ui.label("Remove selected processors and incident cables? No automatic reconnection.");
            for e in &g.cables {
                if view.chosen.contains(&e.from.0) || view.chosen.contains(&e.to.0) {
                    ui.label(format!(
                        "{} to {} × {}",
                        title(g, e.from, true),
                        title(g, e.to, false),
                        e.weight
                    ));
                }
            }
            if let Some(k) = view.single()
                && spliceable(g, k)
                && pins(g, c, k, true).len() == 1
                && pins(g, c, k, false).len() == 1
                && click(ui, p, edit, "Remove and reconnect the two ends", "splice")
            {
                *action = Some(Action::Splice(k));
                self.delete = false
            }
            if click(ui, p, edit, "Remove selection", "graph_remove") {
                *action = Some(Action::Remove);
                self.delete = false
            }
            if ui.button("Cancel").clicked() {
                self.delete = false
            }
            return;
        }
        if let Some(i) = view.wire
            && let Some(e) = g.cables.get(i)
        {
            ui.heading("Connection");
            ui.label(format!(
                "{}  to  {}",
                title(g, e.from, true),
                title(g, e.to, false)
            ));
            ui.horizontal(|ui| weight(ui, i, e.weight, edit, action, p));
            if click(ui, p, edit, "Disconnect", "cut") {
                *action = Some(Action::Cut(i))
            }
        }
        if let Some(n) = selected {
            ui.heading(&n.name);
            ui.horizontal_wrapped(|ui| {
                if click(ui, p, edit, "Rename…", "rename") {
                    self.rename = n.name.clone();
                }
                if click(ui, p, edit, "Duplicate", "duplicate") {
                    *action = Some(Action::Duplicate(n.id))
                }
                if click(ui, p, edit, "Remove…", "graph_delete") {
                    self.delete = true
                }
            });
            if !self.rename.is_empty() {
                p.clicked(ui.text_edit_singleline(&mut self.rename), "rename_field");
                if click(ui, p, edit, "Apply name", "rename_apply") {
                    *action = Some(Action::Rename(n.id, std::mem::take(&mut self.rename)))
                }
            }
            simple(ui, n, edit, action, p);
            if let Kind::Rack(child) = &n.kind {
                if click(ui, p, true, "Open rack", "child_open") {
                    *action = Some(Action::Open(n.id))
                }
                if ui
                    .add_enabled(edit, Button::new("Configure ports…"))
                    .clicked()
                {
                    self.boundary = Some(*child.clone())
                }
                if click(
                    ui,
                    p,
                    true,
                    if view.open.contains(&n.id) {
                        "Collapse"
                    } else {
                        "Expand"
                    },
                    "child_expand",
                ) {
                    view.toggle(n.id)
                }
                if click(ui, p, edit, "Ungroup", "ungroup") {
                    *action = Some(Action::Ungroup(n.id))
                }
                if click(ui, p, edit, "Save to library", "library_save") {
                    self.save(c, n)
                }
                if view.open.contains(&n.id) {
                    for sub in &child.nodes {
                        if ui
                            .selectable_label(view.inline == Some(sub.id), &sub.name)
                            .clicked()
                        {
                            view.inline = Some(sub.id)
                        }
                        if view.inline == Some(sub.id) {
                            inspect = instance(c, sub.id)
                        }
                        simple(ui, sub, edit, action, p);
                        if let Some(t) = instance(c, sub.id) {
                            panel.inline(ui, p, state, edit, t, 0, true);
                        }
                    }
                }
            }
            ui.separator();
        }
        if let Some(t) = inspect.take() {
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 5.;
                panel.controls(
                    ui,
                    p,
                    state,
                    r.id,
                    t,
                    ready,
                    selected.map(|n| n.name.as_str()),
                );
            });
        }
        ui.separator();
        ui.collapsing("Patch by name", |ui| {
            select_pin(ui, c, g, true, &mut self.source);
            select_pin(ui, c, g, false, &mut self.sink);
            if let (Some(a), Some(b)) = (self.source, self.sink) {
                if click(ui, p, edit, "Connect", "connect") {
                    *action = Some(Action::Connect(vec![(a, b)]))
                }
                if let Some(i) = view.wire
                    && let Some(e) = g.cables.get(i)
                {
                    ui.label(format!(
                        "Replace {} to {} with {} to {} at × {}",
                        title(g, e.from, true),
                        title(g, e.to, false),
                        title(g, a, true),
                        title(g, b, false),
                        e.weight
                    ));
                    if click(ui, p, edit, "Replace selected cable", "rewire") {
                        *action = Some(Action::Replace(i, a, b))
                    }
                }
            }
        });
        if scope == r.id {
            ui.strong("Rack outputs");
            if shoal::plugins::can_map(r)
                && click(ui, p, edit, "Connect returns to outputs", "map_returns")
            {
                *unity = true
            }
            for (i, o) in r.outputs.iter().enumerate() {
                let peak = (panel.shown["source"] == "private-native")
                    .then(|| panel.shown["meters"]["outputs"][i]["peak"].as_f64())
                    .flatten();
                let button = output_row(
                    ui,
                    &o.port.label,
                    o.mute,
                    edit,
                    !o.bypass && o.sends.is_empty(),
                    peak,
                );
                if p.clicked(button, &format!("graph_mute{i}")) {
                    let arg = json!({"address":{"rack":r.id,"processor":o.port.id,"key":"mute"},"values":[!o.mute]});
                    p.managed.as_mut().unwrap().action =
                        Some(("rack-commit", arg.to_string(), false))
                }
            }
        }
        self.library(ui, p, edit, action);
    }
}

fn output_row(
    ui: &mut Ui,
    name: &str,
    muted: bool,
    enabled: bool,
    unmapped: bool,
    peak: Option<f64>,
) -> Response {
    let width = ui.available_width();
    let gap = ui.spacing().item_spacing.x;
    let height =
        (ui.text_style_height(&TextStyle::Button) + 2. * ui.spacing().button_padding.y).max(34.);
    let label_size = vec2((width * 0.4).min(width - 86. - gap).max(1.), height);
    let status = |ui: &mut Ui| {
        if unmapped {
            ui.colored_label(GOLD, "Unmapped");
        }
        if let Some(x) = peak {
            ui.colored_label(MINT, format!("Peak {x:.4}"));
        }
    };
    let inline = width - label_size.x - 86. - gap * 2.
        >= if unmapped && peak.is_some() {
            204.
        } else {
            108.
        };
    let button = ui
        .horizontal(|ui| {
            ui.add_sized(label_size, Label::new(name).truncate().halign(Align::Min))
                .on_hover_text(name);
            let button = ui.add_enabled(
                enabled,
                Button::new(if muted { "Unmute" } else { "Mute" }).min_size(vec2(86., height)),
            );
            if inline {
                status(ui);
            }
            button
        })
        .inner;
    if !inline && (unmapped || peak.is_some()) {
        ui.horizontal_wrapped(status);
    }
    button
}

#[cfg(test)]
#[test]
fn output_labels_and_mute_buttons_share_centres() {
    for width in [196., 354., 640.] {
        let ctx = Context::default();
        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            ui.set_width(width);
            ui.style_mut().override_font_id = Some(FontId::proportional(16.));
            ui.spacing_mut().button_padding = vec2(10., 7.);
            let a = output_row(ui, "Output", true, true, false, None);
            let b = output_row(ui, "Left", false, true, true, Some(0.25));
            assert_eq!(a.rect.left(), b.rect.left());
            assert!(ui.min_rect().width() <= width + 1.);
        });
        out.textures_delta.clear();
        let centre = |name: &str| {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == name => {
                        Some(t.pos.y + t.galley.rect.center().y)
                    }
                    _ => None,
                })
                .unwrap()
        };
        for (label, button) in [("Output", "Unmute"), ("Left", "Mute")] {
            assert!(
                (centre(label) - centre(button)).abs() <= 1.,
                "{width} {label} {} {}",
                centre(label),
                centre(button)
            );
        }
    }
}
