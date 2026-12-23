//! Read-only import preview and selection. The service validates the file again on stage.
use super::*;

pub(super) fn available(v: &Value, devices: &[Value]) -> BTreeSet<String> {
    v["devices"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| !devices.iter().any(|old| old["name"] == d["name"]))
        .map(|d| d["name"].as_str().unwrap().to_owned())
        .collect()
}
pub(super) fn preview(
    ui: &mut Ui,
    g: &Graph,
    devices: &[Value],
    v: &Value,
    selected: &mut BTreeSet<String>,
    send: &mut Option<Value>,
) -> bool {
    let rows = v["devices"].as_array().unwrap();
    let choices = available(v, devices);
    selected.retain(|n| choices.contains(n));
    let mut choose = false;
    ui.heading("Choose devices to import");
    ui.add(
        Label::new(v["source"].as_str().unwrap())
            .truncate()
            .selectable(true),
    );
    ui.horizontal_wrapped(|ui| {
        if ui.button("Select all").clicked() {
            *selected = choices.clone();
        }
        if ui.button("Select none").clicked() {
            selected.clear();
        }
        choose = ui.button("Choose another file…").clicked();
    });
    let widths = column_widths(
        ui.available_width(),
        [20., 150., 86., 110., 115.],
        [0., 0.36, 0.20, 0.22, 0.22],
    );
    ScrollArea::both()
        .id_salt(("preview", v["digest"].as_str()))
        .max_height((ui.available_height() - 150.).max(80.))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            grid("preview_rows").show(ui, |ui| {
                headings(
                    ui,
                    &["", "Device", "Type", "Monitor volume", "Status"],
                    widths,
                );
                for d in rows {
                    let name = d["name"].as_str().unwrap();
                    let allowed = choices.contains(name);
                    let mut check = selected.contains(name);
                    if ui
                        .add_enabled(allowed, Checkbox::without_text(&mut check))
                        .changed()
                    {
                        if check {
                            selected.insert(name.to_owned());
                        } else {
                            selected.remove(name);
                        }
                    }
                    device_name(ui, widths[1], d["label"].as_str().unwrap(), false)
                        .on_hover_text(name);
                    ui.label(kind(d));
                    ui.label(monitor(d));
                    let status = import_status(g, d, allowed);
                    ui.colored_label(status.0, status.1);
                    ui.end_row();
                }
            });
        });
    ui.separator();
    let n = selected.len();
    let skipped = choices.len() - n;
    let prior = devices
        .iter()
        .filter(|d| d["source"] == v["source"] && d["enabled"] == false)
        .count();
    if prior > 0 && n > 0 {
        ui.label(format!(
            "Activation will also include {prior} inactive devices already staged from this file."
        ));
    }
    if choices.is_empty() {
        ui.label("All device names are already in your library.");
    } else if v["drop_in"] == true {
        if let Some(loaded) = v["configured_path"].as_str()
            && v["source"] != loaded
        {
            ui.label(format!("PipeWire loads this file through {loaded}"));
        }
        if skipped > 0 {
            let warning = format!(
                "Keep {skipped} unselected devices in a separate PipeWire file before disabling this one."
            );
            let names = choices
                .difference(selected)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n");
            ui.colored_label(crate::gui::canvas::GOLD, warning)
                .on_hover_text(names);
        } else {
            ui.label("Before activation, back up and disable this drop-in, restart PipeWire and check your defaults.");
        }
    }
    if !choices.is_empty() {
        ui.label("Staging saves inactive copies. Your file and live devices stay unchanged.");
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(format!("{n} of {} selected", rows.len()));
        let label = if n == 1 {
            "Stage 1 device".to_owned()
        } else {
            format!("Stage {n} devices")
        };
        if ui.add_enabled(n > 0, Button::new(label)).clicked() {
            let request = json!({
                "action":"stage",
                "source":v["source"],
                "digest":v["digest"],
                "names":selected
            });
            *send = Some(request);
        }
    });
    choose
}

fn import_status(g: &Graph, d: &Value, allowed: bool) -> (Color32, &'static str) {
    if !allowed {
        return (DIM, "Already in Shoal");
    }
    let mut matching = g
        .cards
        .iter()
        .filter(|c| matches!(&c.node.record.facts,Facts::Node{name:Some(n),..} if d["name"]==*n));
    let Some(c) = matching.next() else {
        return (MINT, "Available");
    };
    if matching.next().is_some()
        || !matches!(&c.node.record.facts,Facts::Node{class:Some(k),device:None,..} if d["class"]==*k)
    {
        (crate::gui::canvas::GOLD, "Name conflict")
    } else {
        (TEXT, "External")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn device_import_selection_skips_existing_names_and_clamps_to_preview() {
        let rows=(0..11).map(|n|json!({"name":format!("bus_{n}"),"class":"Audio/Sink","label":format!("Bus {n}")})).collect::<Vec<_>>();
        let managed = [rows[2].clone()];
        let v = json!({"source":"/tmp/drop in.conf","drop_in":true,"devices":rows,"digest":"abc"});
        let mut selected = available(&v, &managed);
        assert_eq!(selected.len(), 10);
        selected.remove("bus_5");
        selected.insert("bus_2".into());
        selected.insert("unknown".into());
        let ctx = Context::default();
        let mut send = None;
        for _ in 0..3 {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(760., 490.))),
                    ..Default::default()
                },
                |ui| {
                    preview(
                        ui,
                        &Graph::default(),
                        &managed,
                        &v,
                        &mut selected,
                        &mut send,
                    );
                    assert!(ui.min_rect().height() <= 490.);
                },
            );
            output.textures_delta.clear();
        }
        assert_eq!(selected.len(), 9);
        assert!(!selected.contains("bus_5") && !selected.contains("bus_2"));
        assert!(send.is_none());
    }
}
