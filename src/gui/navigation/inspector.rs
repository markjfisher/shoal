//! Common system node and rack Inspector presentation. All filters are local.
use super::*;
use std::collections::BTreeMap;

fn stripe(ui: &mut Ui, index: usize, body: impl FnOnce(&mut Ui)) {
    let fill = if index.is_multiple_of(2) {
        Color32::from_rgb(31, 43, 56)
    } else {
        Color32::from_rgb(26, 37, 49)
    };
    Frame::new()
        .inner_margin(Margin::symmetric(8, 5))
        .fill(fill)
        .corner_radius(3)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            body(ui)
        });
}

pub(in crate::gui) fn table(
    ui: &mut Ui,
    rows: impl IntoIterator<Item = (String, String)>,
    identifiers: bool,
) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.;
        for (i, (key, value)) in rows.into_iter().enumerate() {
            stripe(ui, i, |ui| {
                ui.horizontal_top(|ui| {
                    let width = (ui.available_width() * 0.31).min(112.);
                    ui.allocate_ui_with_layout(
                        vec2(width, 0.),
                        Layout::top_down(Align::Max),
                        |ui| {
                            ui.set_min_width(width);
                            ui.add(Label::new(RichText::new(key).color(DIM)).wrap());
                        },
                    );
                    if identifiers {
                        let space = (ui.available_width() - 62.).max(32.);
                        ui.allocate_ui_with_layout(
                            vec2(space, 0.),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(space);
                                ui.add(
                                    Label::new(RichText::new(&value).monospace().size(12.))
                                        .truncate()
                                        .selectable(true),
                                )
                                .on_hover_text(&value);
                            },
                        );
                        if ui
                            .small_button("Copy")
                            .on_hover_text("Copy full identifier")
                            .clicked()
                        {
                            ui.ctx().copy_text(value);
                        }
                    } else {
                        ui.vertical(|ui| crate::gui::copyable(ui, value));
                    }
                });
            });
        }
    });
}

pub(in crate::gui) fn help(
    ui: &mut Ui,
    title: &str,
    hidden: bool,
    rows: &[(&str, &str)],
) -> Response {
    // Keep the help outside the Inspector scroll area. Short windows
    // can scroll the hints independently or collapse them altogether.
    let area = ui.available_rect_before_wrap();
    let height = if hidden {
        38.
    } else {
        (area.height() * 0.32).clamp(80., 206.)
    };
    let rect = area.with_min_y(area.bottom() - height);
    ui.set_max_height((area.height() - height - 8.).max(0.));
    let mut footer = ui.new_child(
        UiBuilder::new()
            .id_salt(title)
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
    );
    footer.set_clip_rect(ui.clip_rect().intersect(rect));
    footer.spacing_mut().item_spacing = vec2(6., 5.);
    footer.spacing_mut().button_padding = vec2(6., 3.);
    footer.style_mut().override_font_id = Some(FontId::proportional(14.));
    footer.separator();
    let button = footer
        .horizontal(|ui| {
            ui.strong(title);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.small_button(if hidden { "Show" } else { "Hide" })
            })
            .inner
        })
        .inner;
    if hidden {
        return button;
    }
    ScrollArea::vertical()
        .id_salt("hints")
        .show(&mut footer, |ui| {
            for &(key, action) in rows {
                ui.horizontal_top(|ui| {
                    let width = ui.available_width().min(240.) * 0.4;
                    ui.allocate_ui_with_layout(
                        vec2(width, 0.),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(width);
                            ui.label(key);
                        },
                    );
                    ui.add(Label::new(RichText::new(action).color(DIM)).wrap());
                });
            }
        });
    button
}

pub(super) fn details(ui: &mut Ui, item: &Item) {
    let id = item.key.id;
    let serial = item
        .record
        .serial
        .map_or_else(|| "unknown".into(), |s| s.to_string());
    let mut rows = Vec::new();
    let mut field = |key: &str, value: &Option<String>| {
        rows.push((
            key.to_owned(),
            value.clone().unwrap_or_else(|| "Unknown".into()),
        ))
    };
    let title = match &item.record.facts {
        Facts::Node {
            name,
            description,
            class,
            ..
        }
        | Facts::Device {
            name,
            description,
            class,
            ..
        } => {
            field("Raw name", name);
            field("Description", description);
            field("Media class", class);
            if let Facts::Node { state, .. } = &item.record.facts {
                field("State", state);
                "Node".into()
            } else {
                "Device".into()
            }
        }
        Facts::Port {
            name,
            local_id,
            direction,
            format,
            channel,
            ..
        } => {
            field("Local ID", &local_id.map(|id| id.to_string()));
            field("Port name", name);
            field("Channel", channel);
            field("Format", format);
            format!("{direction:?}")
        }
        _ => return,
    };
    ui.horizontal(|ui| {
        ui.add(Label::new(RichText::new(format!("{title} #{id}")).color(MINT)).selectable(true));
        ui.add(Label::new(RichText::new(format!("Serial {serial}")).color(DIM)).selectable(true));
    });
    table(ui, rows, false);
}

#[derive(Clone, Default)]
struct Filter {
    query: String,
    output: Option<bool>,
}

struct Row {
    link: Token,
    local: String,
    peer: String,
    other: Target,
    owner: &'static str,
    state: String,
    error: Option<String>,
}
type Groups = BTreeMap<(bool, String, u32), Vec<Row>>;

impl Navigation {
    fn groups(&self, g: &Graph, target: Target) -> Groups {
        let mut groups = Groups::new();
        let Some(card) = g.cards.iter().find(|c| c.node.key == target.node) else {
            return groups;
        };
        let label = |c: &Card, k| {
            self.patch
                .rack_name(k)
                .unwrap_or_else(|| port_name(c, k))
                .to_owned()
        };
        for wire in &g.wires {
            let (out, local, other) = if target.matches(wire.from) {
                (true, wire.from, wire.to)
            } else if target.matches(wire.to) {
                (false, wire.to, wire.from)
            } else {
                continue;
            };
            let Some(peer) = g.cards.iter().find(|c| c.node.key == other.0) else {
                continue;
            };
            let Facts::Link { state, error, .. } = &wire.link.record.facts else {
                continue;
            };
            let name = self
                .patch
                .rack_name(other.0)
                .map(str::to_owned)
                .unwrap_or_else(|| friendly(g, peer));
            groups
                .entry((out, name, other.0.id))
                .or_default()
                .push(Row {
                    link: wire.link.key,
                    local: label(card, local.1),
                    peer: label(peer, other.1),
                    other: Target {
                        node: other.0,
                        port: Some(other.1),
                    },
                    state: state.clone().unwrap_or_else(|| "Unknown".into()),
                    error: error.clone(),
                    owner: self.patch.ownership(wire.link.key),
                });
        }
        for rows in groups.values_mut() {
            rows.sort_by(|a, b| {
                (&a.local, &a.peer, a.link.id).cmp(&(&b.local, &b.peer, b.link.id))
            });
        }
        groups
    }

    pub(super) fn connections(&mut self, ui: &mut Ui, g: &Graph, target: Target) -> Option<Target> {
        let mut groups = self.groups(g, target);
        let total: usize = groups.values().map(Vec::len).sum();
        let mut jump = None;
        let id = ui
            .scope_id()
            .with(("connections", target.node, target.port));
        let mut filter = ui.data(|d| d.get_temp::<Filter>(id)).unwrap_or_default();
        let title = if target.port.is_some() {
            "Port connections"
        } else {
            "Connections"
        };
        ui.separator();
        CollapsingHeader::new(RichText::new(format!("{title}   {total}")).color(MINT))
            .default_open(true)
            .id_salt(id)
            .show_unindented(ui, |ui| {
                if target.port.is_some() && ui.small_button("Show all ports").clicked() {
                    jump = Some(Target::node(target.node));
                }
                if total == 0 {
                    ui.colored_label(DIM, "No live connections");
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    for (side, label) in [
                        (None, "All"),
                        (Some(false), "Inputs"),
                        (Some(true), "Outputs"),
                    ] {
                        ui.selectable_value(&mut filter.output, side, label);
                    }
                });
                ui.horizontal(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut filter.query)
                            .hint_text("Filter by node, port, link or owner")
                            .desired_width((ui.available_width() - 56.).max(80.)),
                    );
                    if ui.small_button("Clear").clicked() {
                        filter = Filter::default()
                    }
                });
                let visible = filter.apply(&mut groups);
                let filtered = filter.output.is_some() || !filter.query.trim().is_empty();
                if filtered {
                    let message = if visible == 0 {
                        "No matching connections".into()
                    } else {
                        format!("{visible} of {total} connections")
                    };
                    ui.colored_label(DIM, message);
                }
                ui.data_mut(|d| d.insert_temp(id, filter));
                for ((out, name, _), rows) in groups {
                    let dir = if out { "To" } else { "From" };
                    let peer = rows[0].other.node;
                    let issue = rows.iter().any(|r| r.error.is_some() || r.state == "error");
                    let unit = if rows.len() == 1 { "link" } else { "links" };
                    let heading = format!("{dir}  {name}   ·   {} {unit}", rows.len());
                    let text = if issue {
                        RichText::new(format!("{heading}  ·  Error")).color(Color32::LIGHT_RED)
                    } else {
                        RichText::new(heading).color(TEXT)
                    };
                    CollapsingHeader::new(text)
                        .id_salt((id, out, peer, filtered))
                        .default_open(filtered || total <= 6 || issue)
                        .show_unindented(ui, |ui| {
                            for (i, row) in rows.into_iter().enumerate() {
                                stripe(ui, i, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.colored_label(MINT, &row.local);
                                        ui.colored_label(DIM, if out { "to" } else { "from" });
                                        if ui
                                            .link(&row.peer)
                                            .on_hover_text(format!(
                                                "Go to {name} #{} / {} #{}",
                                                peer.id,
                                                row.peer,
                                                row.other.port.unwrap().id
                                            ))
                                            .clicked()
                                        {
                                            jump = Some(row.other);
                                        }
                                    });
                                    ui.horizontal_wrapped(|ui| {
                                        let inspect = ui
                                            .small_button(format!("Link #{}", row.link.id))
                                            .on_hover_text("Inspect connection");
                                        if self
                                            .patch
                                            .clicked(inspect, &format!("rack_link{}", row.link.id))
                                        {
                                            self.pick(Member::Link(row.link), false);
                                        }
                                        ui.small(row.owner);
                                        ui.colored_label(DIM, RichText::new(row.state).small());
                                    });
                                    if let Some(e) = row.error {
                                        ui.colored_label(Color32::LIGHT_RED, e);
                                    }
                                });
                            }
                        });
                }
            });
        jump
    }
}
impl Filter {
    fn apply(&self, groups: &mut Groups) -> usize {
        let needle = self.query.trim().to_lowercase();
        groups.retain(|(out, name, id), rows| {
            if self.output.is_some_and(|v| v != *out) {
                return false;
            }
            if !needle.is_empty() {
                rows.retain(|r| {
                    format!(
                        "{name} #{id} {} {} #{} {} {}",
                        r.local, r.peer, r.link.id, r.owner, r.state
                    )
                    .to_lowercase()
                    .contains(&needle)
                });
            }
            !rows.is_empty()
        });
        groups.values().map(Vec::len).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligned_fields_and_bounded_identifiers() {
        for width in [280., 366.] {
            let ctx = Context::default();
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width + 16., 600.))),
                    ..Default::default()
                },
                |ui| {
                    CentralPanel::default().show(ui, |ui| {
                        ui.set_width(width);
                        table(
                            ui,
                            [
                                ("Raw name".into(), "chrome_sink".into()),
                                ("Description".into(), "Chrome Audio".into()),
                                ("State".into(), "running".into()),
                            ],
                            false,
                        );
                        table(
                            ui,
                            [("Node name".into(), "shoal-".to_owned() + &"a".repeat(74))],
                            true,
                        );
                        assert!(ui.min_rect().width() <= width + 1., "{:?}", ui.min_rect());
                    });
                },
            );
            output.textures_delta.clear();
            let labels: std::collections::HashMap<_, _> = output
                .shapes
                .into_iter()
                .filter_map(|shape| {
                    if let Shape::Text(t) = shape.shape {
                        Some((
                            t.galley.text().to_owned(),
                            t.galley.rect.translate(t.pos.to_vec2()),
                        ))
                    } else {
                        None
                    }
                })
                .collect();
            for (key, value) in [
                ("Raw name", "chrome_sink"),
                ("Description", "Chrome Audio"),
                ("State", "running"),
            ] {
                assert!((labels[key].center().y - labels[value].center().y).abs() < 1.);
                assert!((labels[key].right() - labels["State"].right()).abs() < 1.);
                assert!((labels[value].left() - labels["running"].left()).abs() < 1.);
                assert!(labels[key].right() < labels[value].left());
            }
            assert!(labels["Copy"].right() < width + 8.);
        }
    }

    #[test]
    fn connection_filters_keep_matching_channels_and_direction() {
        let mut ids = crate::model::Inventory::new(1);
        let mut groups = Groups::new();
        for (out, name) in [
            (false, "Chrome Audio"),
            (false, "Games Audio"),
            (true, "Clarett"),
        ] {
            let node = ids.announce(groups.len() as u32 + 1);
            let rows = ["FL", "FR"].map(|ch| Row {
                local: format!("In {ch}"),
                peer: format!("monitor_{ch}"),
                link: ids.announce(node.id * 10 + u32::from(ch == "FR")),
                other: Target::node(node),
                owner: "Shoal · saved route",
                error: None,
                state: "active".into(),
            });
            groups.insert((out, name.to_owned(), node.id), rows.into());
        }
        let mut filter = Filter {
            query: "  aUDIo ".into(),
            output: None,
        };
        assert_eq!(filter.apply(&mut groups), 4);
        filter.query = "monitor_FR".into();
        assert_eq!(filter.apply(&mut groups), 2);
        filter.query = "#21".into();
        assert_eq!(filter.apply(&mut groups), 1);
        filter.output = Some(true);
        assert_eq!(filter.apply(&mut groups), 0);
    }
}
