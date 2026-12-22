use super::*;
use crate::{
    gui::copyable,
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
            (
                format!("Make {sink} the primary destination?"),
                "Make primary",
            )
        };
        ui.heading(title);
        if r.direct && r.reset {
            ui.label(format!("Use {sink} again and keep the added output connected. Future streams will play through both."));
        } else if r.reset {
            ui.label(format!(
                "{app} will follow the system default, currently {sink}. This clears the remembered destination."
            ));
        } else {
            ui.label(format!(
                "Remember {sink} as the usual output for {app}. Leave the system default unchanged."
            ));
        }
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
                    let channels = if m.plan.stereo {
                        "both stereo channels"
                    } else {
                        "the mono channel"
                    };
                    let effect = if m.plan.legs.iter().all(|l| l.existing.is_some()) {
                        format!("Keep {channels} connected to {sink}")
                    } else {
                        format!("Connect {channels} to {sink}")
                    };
                    ui.colored_label(MINT, effect);
                    if m.previous != r.sink {
                        ui.label(format!("Disconnect from {}", name(g, m.previous)));
                    }
                }
                if r.members.iter().any(|m| !m.keep.is_empty()) {
                    ui.label("Keep all other sends connected.");
                }
            });
        if !r.release.is_empty() {
            ui.label(format!(
                "WirePlumber will manage the connection to {sink}. Shoal will stop adding a separate copy."
            ));
        }
        if r.direct {
            if !r.reset {
                let old = name(g, r.members[0].previous);
                ui.label(format!("When {app} opens on {old}, connect to {sink} first, then disconnect {old}. Other chosen outputs stay connected."));
            }
        } else {
            ui.label(scope_text(&r.scope));
            ui.small("This changes playback now. If an application chooses its own output on launch, that choice takes priority.");
        }
        ui.collapsing("Advanced details", |ui| {
            if !r.direct { copyable(ui, &r.scope); }
            if !r.release.is_empty() {
                ui.label(format!(
                    "Shoal will release {} wires and remove their saved Add rules after confirming the move.",
                    r.release.len()
                ));
            }
            for m in &r.members {
                for leg in &m.plan.legs {
                    copyable(ui, &leg.label);
                }
            }
        });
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
