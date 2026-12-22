use super::*;
use crate::{
    patch::destination::{Move, Origin, current},
    workspace::friendly,
};

fn name(g: &Graph, id: Token) -> String {
    g.cards
        .iter()
        .find(|c| c.node.key == id)
        .map(|c| friendly(g, c))
        .unwrap_or_else(|| format!("#{}", id.id))
}

fn destination_row(ui: &mut Ui, action: &str, destination: &str) {
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(vec2(124., 0.), Layout::right_to_left(Align::Min), |ui| {
            ui.label(format!("{action}:"));
        });
        ui.add(Label::new(destination).wrap());
    });
}

fn scope_text(key: &str) -> String {
    let (kind, value) = key
        .strip_prefix("Output/Audio:")
        .and_then(|k| k.split_once(':'))
        .unwrap_or(("", key));
    let kind = match kind {
        "media.role" if value == "Notification" => {
            return "This affects notification sounds from all applications.".into();
        }
        "application.id" => "application ID",
        "application.name" => "application name",
        "media.name" => "media name",
        "node.name" => "audio node name",
        _ => "desktop identity",
    };
    format!(
        "This choice is shared by applications with the same {kind} ({value}), even outside Shoal."
    )
}

fn alternatives(
    primary: Token,
    wire: Option<Token>,
    connected: impl Iterator<Item = Token>,
) -> impl Iterator<Item = Token> {
    let selected_send = wire.filter(|w| *w != primary);
    let mut seen = std::collections::HashSet::new();
    connected.filter(move |sink| {
        *sink != primary && selected_send.is_none_or(|id| id == *sink) && seen.insert(*sink)
    })
}

impl Patchbay {
    pub(super) fn move_review(
        &self,
        g: &Graph,
        source: Token,
        to: Option<Token>,
    ) -> Result<Move, String> {
        let doc = &self
            .managed
            .as_ref()
            .and_then(|a| a.state.as_ref())
            .ok_or("Disconnected")?
            .doc;
        let saved = crate::service::canvas::promoted(doc, g, source);
        let original = current(g, source).map(|(t, _)| t);
        if to.is_some() && to == saved.or(original) {
            return Err("Already the primary destination".into());
        }
        let reset = saved.is_some() && to == original;
        let r = Move::review(g, source, if reset { None } else { to }, &self.status.owned)?;
        if r.direct {
            let mut n = 0;
            crate::service::canvas::replacement(doc, g, &r, || {
                n += 1;
                Ok(format!("preview-move-{n}"))
            })?;
        }
        Ok(r)
    }
    /// A wire to a send offers promotion. On the primary wire or the
    /// application itself, offer each connected destination once.
    pub(in crate::gui) fn destination_controls(
        &mut self,
        ui: &mut Ui,
        g: &Graph,
        source: Token,
        wire: Option<Token>,
    ) -> bool {
        let Some((primary, origin)) = current(g, source) else {
            return false;
        };
        let Some(state) = self.managed.as_ref().and_then(|a| a.state.as_ref()) else {
            return false;
        };
        let promoted = crate::service::canvas::promoted(&state.doc, g, source);
        let original = primary;
        let primary = promoted.unwrap_or(primary);
        let on_primary = wire == Some(primary);
        let show_primary = on_primary || wire.is_none();
        let label = name(g, primary);
        if show_primary {
            ui.colored_label(MINT, format!("Primary destination · {label}"));
            if promoted.is_some() {
                if g.wires
                    .iter()
                    .any(|w| w.from.0 == source && w.to.0 == original)
                {
                    ui.label(format!("{} is also connected", name(g, original)));
                } else {
                    ui.label("Remembered for this application");
                }
            } else {
                ui.label(match origin {
                    Origin::Default => "Using the system default",
                    Origin::Application => "Selected by the application",
                    Origin::Desktop => "Managed by WirePlumber",
                });
            }
        } else {
            ui.label(format!(
                "Additional connection · {}",
                name(g, wire.unwrap())
            ));
            ui.small(format!("Primary destination · {label}"));
        }
        if !self.enabled {
            return on_primary;
        }
        if self.temporary {
            ui.small("Enable Remember to change the primary destination.");
            return on_primary;
        }
        if !self.available() {
            return on_primary;
        }
        if promoted.is_some() {
            self.destination_button(
                ui,
                format!("Restore {} as primary", name(g, original)),
                self.move_review(g, source, None),
            );
            return on_primary;
        }
        let connected = g
            .wires
            .iter()
            .filter(|w| w.from.0 == source)
            .map(|w| w.to.0);
        for sink in alternatives(primary, wire, connected) {
            let review = self.move_review(g, source, Some(sink));
            if show_primary && review.is_err() {
                continue;
            }
            let action = if show_primary {
                format!("Make {} primary", name(g, sink))
            } else {
                "Make primary destination".into()
            };
            self.destination_button(ui, action, review);
        }
        if show_primary && origin == Origin::Desktop {
            self.destination_button(
                ui,
                "Use system default".into(),
                self.move_review(g, source, None),
            );
        }
        on_primary
    }

    fn destination_button(&mut self, ui: &mut Ui, label: String, review: Result<Move, String>) {
        let button = ui.add_enabled(review.is_ok(), Button::new(label).wrap());
        match review {
            Err(reason) => {
                button.on_disabled_hover_text(reason);
            }
            Ok(r) if button.clicked() => {
                self.replace = false;
                self.destination = Some((self.revision, r));
            }
            _ => {}
        }
    }

    pub(super) fn destination_dialog(&mut self, ui: &mut Ui, g: &Graph, r: &Move, escape: bool) {
        let sink = name(g, r.sink);
        let app = name(g, r.source);
        let (title, action) = if r.direct && r.reset {
            (format!("Restore {sink} for {app}?"), "Restore primary")
        } else if r.reset {
            (
                format!("Use the system default for {app}?"),
                "Use system default",
            )
        } else {
            (format!("Make {sink} primary for {app}?"), "Make primary")
        };
        ui.heading(title);
        Frame::new()
            .fill(Color32::from_white_alpha(10))
            .inner_margin(12.)
            .corner_radius(5.)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for m in &r.members {
                    if r.members.len() > 1 {
                        ui.strong(format!("{} #{}", name(g, m.stream), m.stream.id));
                    }
                    let action = if m.plan.legs.iter().all(|l| l.existing.is_some()) {
                        "Keep connected"
                    } else {
                        "Connect"
                    };
                    destination_row(ui, action, &sink);
                    if m.previous != r.sink {
                        destination_row(ui, "Disconnect", &name(g, m.previous));
                    }
                }
            });
        if r.direct && r.reset {
            ui.label(format!("Restore {sink} and keep the added output connected. Future matching streams will play through both."));
        } else if r.direct {
            ui.label(format!("Shoal will remember this choice when {app} opens on {}. Other connections will be preserved.", name(g,r.members[0].previous)));
        } else {
            if r.reset {
                ui.label(format!(
                    "This clears the remembered destination. {app} will follow the system default."
                ));
            } else {
                ui.label(format!("Remember this choice for {app}. If the application selects another output on launch, that choice takes priority."));
            }
            if r.members.iter().any(|m| !m.keep.is_empty()) {
                ui.label("Other connections will be preserved.");
            }
            ui.label(scope_text(&r.scope));
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() || escape {
                self.destination = None;
            } else if ui.add(Button::new(action).selected(true)).clicked()
                && let Some(a) = &mut self.managed
            {
                self.destination = None;
                a.action = Some(("destination", serde_json::to_string(r).unwrap(), true));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn destination_columns_align() {
        let ctx = Context::default();
        let mut output = ctx.run_ui(Default::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                destination_row(ui, "Keep connected", "Desktop Audio");
                destination_row(ui, "Disconnect", "Null Audio");
            });
        });
        output.textures_delta.clear();
        let mut labels = std::collections::HashMap::new();
        for shape in output.shapes {
            if let Shape::Text(text) = shape.shape {
                labels.insert(
                    text.galley.text().to_owned(),
                    text.galley.rect.translate(text.pos.to_vec2()),
                );
            }
        }
        let right = labels["Keep connected:"].right();
        let left = labels["Desktop Audio"].left();
        assert!((right - labels["Disconnect:"].right()).abs() <= 1.);
        assert_eq!(left, labels["Null Audio"].left());
        assert!(right < left);
    }

    #[test]
    fn primary_wire_offers_each_send_once_and_never_itself() {
        let mut ids = crate::model::Inventory::new(1);
        let [null, games, music] = [1, 2, 3].map(|id| ids.announce(id));
        let connected = [null, null, games, games, music, music];
        let choices = |wire| alternatives(null, wire, connected.into_iter()).collect::<Vec<_>>();
        assert_eq!(choices(None), [games, music]);
        assert_eq!(choices(Some(null)), [games, music]);
        assert_eq!(choices(Some(games)), [games]);
        assert_eq!(
            alternatives(games, Some(games), [games, games].into_iter()).count(),
            0
        );
    }

    #[test]
    fn scope_explains_shared_name_and_notifications() {
        let text = scope_text("Output/Audio:application.name:World of Warcraft");
        assert!(text.contains("application name (World of Warcraft)"));
        assert!(!text.contains("Output/Audio"));
        assert!(scope_text("Output/Audio:media.role:Notification").contains("all applications"));
    }
}
