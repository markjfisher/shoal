use super::*;
use shoal::dsp::Send;

pub(super) fn template(id: Key, preset: Preset) -> Result<Rack> {
    let mut plan = blank(id, preset)?;
    plan.connect_returns();
    if preset == Preset::Custom {
        plan.inputs.clear();
        plan.outputs.clear();
    }
    Ok(racks::ports::expanded(&Definition {
        name: String::new(),
        plan,
    })
    .plan)
}

fn channel_help(channel: &str) -> &'static str {
    match channel {
        "FL" => "Front left · left channel of a stereo pair",
        "FR" => "Front right · right channel of a stereo pair",
        "FC" => "Front centre",
        "LFE" => "Low frequency effects",
        "RL" => "Rear left",
        "RR" => "Rear right",
        "SL" => "Side left",
        "SR" => "Side right",
        "MONO" => "Single mono channel",
        c if c.starts_with("AUX") => "Auxiliary channel · numbered from AUX0",
        _ => {
            "Channel assignment · FL is front left, FR front right, AUX0 the first auxiliary channel. Leave blank for no assignment."
        }
    }
}

/// Preserve complete strips while the common editor moves their port rows.
pub(in crate::gui) fn rows<T>(
    ui: &mut Ui,
    p: &mut Patchbay,
    title: &str,
    list: &mut Vec<T>,
    get: fn(&mut T) -> &mut Port,
    new: fn(Port) -> T,
) -> Result<Option<T>> {
    let len = list.len();
    let mut count = 0;
    let mut remove = None;
    let mut swap = None;
    ui.push_id(title, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(MINT, format!("{title}  {len}"));
            for (n, label) in [(1, "+ Mono"), (2, "+ Stereo")] {
                if p.clicked(
                    ui.add_enabled(len + n <= MAX_PORTS, Button::new(label)),
                    &format!("add_{title}_{n}"),
                ) {
                    count = n
                }
            }
        });
        for (i, t) in list.iter_mut().enumerate() {
            let v = get(t);
            ui.push_id(v.id, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    ui.spacing_mut().button_padding.x = 5.;
                    let w = (ui.available_width() - 292.).max(75.);
                    ui.label((i + 1).to_string())
                        .on_hover_text(v.id.to_string());
                    ui.add(
                        TextEdit::singleline(&mut v.label)
                            .desired_width(w)
                            .hint_text("Label"),
                    );
                    let mut ch = v.channel.clone().unwrap_or_default();
                    let help = channel_help(&ch);
                    if ui
                        .add(
                            TextEdit::singleline(&mut ch)
                                .desired_width(82.)
                                .hint_text("Channel"),
                        )
                        .on_hover_text(help)
                        .changed()
                    {
                        v.channel = (!ch.is_empty()).then_some(ch)
                    }
                    if ui.add_enabled(i > 0, Button::new("Up")).clicked() {
                        swap = Some((i, i - 1))
                    }
                    if ui.add_enabled(i + 1 < len, Button::new("Down")).clicked() {
                        swap = Some((i, i + 1))
                    }
                    if p.clicked(ui.button("Remove"), &format!("remove_{title}_{i}")) {
                        remove = Some(i)
                    }
                })
            });
        }
    });
    if let Some((a, b)) = swap {
        list.swap(a, b)
    }
    for i in 0..count {
        let mut p = port(
            title == "Audio outputs",
            if count == 2 { i } else { len },
            count == 2,
        )?;
        if count == 1 && title == "Returns" {
            p.label = format!("Return {}", len + 1)
        }
        list.push(new(p));
    }
    Ok(remove.map(|i| list.remove(i)))
}

fn inlet(port: Port) -> Inlet {
    Inlet { port, gain_db: 0. }
}

// Called only for newly created templates, never for a saved mix.
pub(super) fn pairs(r: &Rack) -> impl Iterator<Item = (Key, (Key, String))> + '_ {
    r.outputs.iter().filter_map(|o| {
        let source = o.sends.first()?.source;
        Some((
            o.port.id,
            (
                source,
                r.returns()
                    .iter()
                    .find(|v| v.port.id == source)?
                    .port
                    .label
                    .clone(),
            ),
        ))
    })
}

fn sync_names(form: &mut Form, out: &Outlet, wet: &mut [Inlet]) {
    let id = out.port.id;
    let Some((source, last)) = form.matching.get_mut(&id) else {
        return;
    };
    if let Some(ret) = wet.iter_mut().find(|x| x.port.id == *source)
        && ret.port.label == *last
        && out.sends.first().is_some_and(|s| s.source == *source)
    {
        if *last != out.port.label {
            last.clone_from(&out.port.label);
            ret.port.label.clone_from(last);
        }
    } else {
        form.matching.remove(&id);
    }
}

pub(super) fn fields(ui: &mut Ui, p: &mut Patchbay, r: &mut Rack, form: &mut Form) -> Result<()> {
    ui.colored_label(
        DIM,
        "System Graph  /  Label and channel · new inputs start disconnected",
    );
    rows(ui, p, "Audio inputs", &mut r.inputs, |x| &mut x.port, inlet)?;
    ui.separator();
    let old: Vec<_> = r.outputs.iter().map(|o| o.port.id).collect();
    let wet = r.returns.as_mut().unwrap();
    if let Some(o) = rows(
        ui,
        p,
        "Audio outputs",
        &mut r.outputs,
        |x| &mut x.port,
        Outlet::muted,
    )? {
        form.matching.remove(&o.port.id);
        for s in o.sends {
            form.orphans.insert(s.source);
        }
    }
    for out in &mut r.outputs {
        if !old.contains(&out.port.id) && wet.len() < MAX_PORTS {
            let mut p = out.port.clone();
            p.id = fresh()?;
            out.sends.push(Send {
                source: p.id,
                coefficient: 1.,
            });
            form.matching.insert(out.port.id, (p.id, p.label.clone()));
            wet.push(inlet(p));
        }
        if form.original.contains(&out.port.id) {
            continue;
        }
        sync_names(form, out, wet);
        let mut key = out.sends.first().map(|s| s.source);
        let prev = key;
        ui.horizontal_wrapped(|ui| {
            ui.strong(&out.port.label);
            ui.label(if key.is_some() {
                "Starts muted · 0 dB from return"
            } else {
                "Starts muted · no send"
            });
            let name = |i: usize| format!("{} · {}", i + 1, wet[i].port.label);
            ComboBox::from_id_salt(out.port.id)
                .selected_text(wet.iter().position(|x| Some(x.port.id) == key).map_or_else(
                    || {
                        if key.is_some() {
                            "Missing return".to_string()
                        } else {
                            "Unmapped".to_string()
                        }
                    },
                    name,
                ))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut key, None, "Unmapped");
                    for (i, x) in wet.iter().enumerate() {
                        ui.selectable_value(&mut key, Some(x.port.id), name(i));
                    }
                });
        });
        if prev != key {
            form.matching.remove(&out.port.id);
            if let Some(k) = prev {
                form.orphans.insert(k);
            }
            out.sends = key
                .into_iter()
                .map(|source| Send {
                    source,
                    coefficient: 1.,
                })
                .collect();
        }
    }
    wet.retain(|x| {
        let id = x.port.id;
        if !form.orphans.contains(&id)
            || form.wiring.protected.contains(&id)
            || r.outputs
                .iter()
                .any(|o| o.sends.iter().any(|s| s.source == id))
        {
            return true;
        }
        !ui.push_id(id, |ui| {
            ui.button(format!("Also remove return {}", x.port.label))
                .clicked()
        })
        .inner
    });
    ui.collapsing(format!("Mixer returns  {}", wet.len()), |ui| {
        ui.label("Processed audio feeds these returns before the output mix. Disconnect sends and graph cables before removing a return.");
        rows(ui,p,"Returns",wet,|x|&mut x.port,inlet)
    }).body_returned.transpose()?;
    ui.separator();
    let mut enabled = r.midi.is_some();
    if ui.checkbox(&mut enabled, "MIDI input").changed() {
        if enabled {
            r.midi = Some(match form.midi.take() {
                Some(m) => m,
                None => midi_bus(false, false)?,
            })
        } else {
            form.midi = r.midi.take()
        }
    }
    if let Some(m) = &mut r.midi {
        let mut thru = m.output.is_some();
        if ui
            .checkbox(&mut thru, "MIDI Thru · filtered output")
            .changed()
        {
            if thru {
                m.output = Some(match form.thru.take() {
                    Some(p) => p,
                    None => Port {
                        id: fresh()?,
                        label: "MIDI Thru".into(),
                        channel: None,
                    },
                })
            } else {
                form.thru = m.output.take()
            }
        }
        midi_settings(ui, m)
    }
    if r.portless() {
        ui.colored_label(
            Color32::LIGHT_YELLOW,
            "No endpoints · this rack will stay stopped until a port is added.",
        );
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct Wiring {
    protected: std::collections::HashSet<Key>,
    connections: Vec<(Key, String)>,
    initial: Vec<(usize, Port)>,
}
impl Wiring {
    pub fn new(s: &session::Session, d: &Definition) -> Self {
        use shoal::{
            dsp::Stage,
            latency::{Join, Rule},
            network::Pin,
        };
        let r = racks::ports::expanded(d).plan;
        let mut w = Self {
            initial: Self::ports(&r).map(|(i, p)| (i, p.clone())).collect(),
            ..Default::default()
        };
        let mut record = |id, text: String| {
            w.protected.insert(id);
            w.connections.push((id, text));
        };
        if let Some(g) = s
            .chains
            .iter()
            .flatten()
            .find(|c| c.rack == r.id)
            .and_then(|c| c.network.as_ref())
        {
            let name = |p: Pin, from: bool| {
                if p.0 == g.id {
                    return (if from { &g.inputs } else { &g.outputs })[p.1]
                        .label
                        .clone();
                }
                format!(
                    "{} · pin {}",
                    g.node(p.0).map_or("Processor", |n| &n.name),
                    p.1 + 1
                )
            };
            for c in &g.cables {
                let text = || format!("{} to {}", name(c.from, true), name(c.to, false));
                if c.to.0 == g.id
                    && let Some(x) = r.returns().get(c.to.1)
                {
                    record(x.port.id, text())
                }
                if c.from.0 == g.id {
                    record(g.inputs[c.from.1].id, text())
                }
            }
            for t in &g.timing {
                match t {
                    Rule::Off(Join::Cable(p)) | Rule::Delay(Join::Cable(p), ..) if p.0 == g.id => {
                        if let Some(x) = r.returns().get(p.1) {
                            record(x.port.id, format!("Timing at {}", x.port.label))
                        }
                    }
                    Rule::Delay(Join::Cable(_), p, _) if p.0 == g.id => record(
                        g.inputs[p.1].id,
                        format!("Delay from {}", g.inputs[p.1].label),
                    ),
                    Rule::Delay(Join::Mixer(_), Pin(k, _), _) => {
                        let key = if d.plan.returns.is_none()
                            && d.plan.inputs.iter().any(|x| x.port.id == *k)
                        {
                            racks::ports::wet_key(*k)
                        } else {
                            *k
                        };
                        record(key, "Mixer delay".into());
                    }
                    _ => {}
                }
                record(t.target(), "Timing override".into());
            }
        } else {
            for x in r.returns() {
                record(
                    x.port.id,
                    format!("Existing processing to {}", x.port.label),
                )
            }
        }
        for (i, stage) in r.stages.iter().enumerate() {
            let mut source = |key| record(key, format!("Mixer stage {}", i + 1));
            match &stage.stage {
                Stage::Gain { source: k, .. } => source(*k),
                Stage::Mix(v) => {
                    for e in v {
                        source(e.source)
                    }
                }
            }
        }
        for o in &r.outputs {
            if let Some(k) = o.dry_input {
                w.connections
                    .push((k, format!("Dry bypass to {}", o.port.label)));
                w.connections.push((o.port.id, "Dry bypass".into()));
            }
            for e in &o.sends {
                let src = r
                    .returns()
                    .iter()
                    .find(|i| i.port.id == e.source)
                    .map_or("Stage", |i| &i.port.label);
                w.connections
                    .push((e.source, format!("Send to {}", o.port.label)));
                w.connections.push((o.port.id, format!("Send from {src}")));
            }
        }
        w
    }
    fn ports(r: &Rack) -> impl Iterator<Item = (usize, &Port)> {
        r.inputs
            .iter()
            .map(|i| &i.port)
            .enumerate()
            .chain(r.returns().iter().map(|i| &i.port).enumerate())
            .chain(r.outputs.iter().map(|o| &o.port).enumerate())
    }
    pub fn review(&self, ui: &mut Ui, r: &Rack) {
        let current: std::collections::HashMap<_, _> =
            Self::ports(r).map(|(i, p)| (p.id, (i, p))).collect();
        let changed: std::collections::HashMap<_, _> = self
            .initial
            .iter()
            .filter(|(i, p)| current.get(&p.id) != Some(&(*i, p)))
            .map(|(_, p)| (p.id, &p.label))
            .collect();
        let affected: Vec<_> = self
            .connections
            .iter()
            .filter(|(k, _)| changed.contains_key(k))
            .collect();
        if !affected.is_empty() {
            ui.collapsing(
                format!("Review wiring · {} references", affected.len()),
                |ui| {
                    for (k, text) in affected {
                        ui.label(format!("{} · {text}", changed[k]));
                    }
                },
            );
        }
    }
}

#[cfg(test)]
#[test]
fn matching_draft_tracks_by_identity_until_return_is_renamed() {
    let mut rack = template(fresh().unwrap(), Preset::Stereo).unwrap();
    let mut form = Form {
        matching: pairs(&rack).collect(),
        ..Default::default()
    };
    let out = &mut rack.outputs[0];
    let wet = rack.returns.as_mut().unwrap();
    wet.reverse();
    out.port.label = "Left 2".into();
    sync_names(&mut form, out, wet);
    assert_eq!(wet[1].port.label, "Left 2");
    assert_eq!(wet[0].port.label, "Right");
    wet[1].port.label = "Solo".into();
    sync_names(&mut form, out, wet);
    out.port.label = "Cue".into();
    sync_names(&mut form, out, wet);
    assert_eq!(wet[1].port.label, "Solo");
    assert_eq!(
        channel_help("FL").split_once(" · ").unwrap().0,
        "Front left"
    );
}
