//! Private rack boundary editor. Local drafts never reach the renderer.
use super::{
    canvas::{DIM, MINT, PANEL, TEXT},
    managed::State,
    patchbay::Patchbay,
};
use crate::{
    graph::Graph,
    session::{
        self, Result,
        racks::{self, Definition},
    },
};
use eframe::egui::*;
use shoal::dsp::{Id as Key, Inlet, MAX_PORTS, Outlet, Port, Rack};

fn fresh() -> Result<Key> {
    serde_json::from_value(serde_json::Value::String(session::uuid()?)).map_err(|e| e.to_string())
}
fn port(output: bool, n: usize, stereo: bool) -> Result<Port> {
    let side = if output { "Out" } else { "In" };
    let label = if stereo {
        format!("{side} {}", if n == 0 { "left" } else { "right" })
    } else {
        format!("{side} {}", n + 1)
    };
    Ok(Port {
        id: fresh()?,
        label,
        channel: stereo.then(|| if n == 0 { "FL".into() } else { "FR".into() }),
    })
}

pub struct Dialog {
    token: String,
    op: &'static str,
    key: Option<Key>,
    draft: Option<Definition>,
    error: Option<String>,
    replacements: std::collections::HashMap<Key, Key>,
}
impl Dialog {
    pub fn new(s: &State, op: &'static str, d: Option<&Definition>) -> Result<Self> {
        let draft = match op {
            "rack-create" => Some(Definition {
                name: String::new(),
                plan: Rack {
                    id: fresh()?,
                    inputs: vec![Inlet {
                        port: port(false, 0, false)?,
                        gain_db: 0.,
                    }],
                    outputs: vec![Outlet::muted(port(true, 0, false)?)],
                    stages: vec![],
                },
            }),
            "rack-edit" => d.cloned(),
            _ => None,
        };
        Ok(Self {
            token: s.token(),
            op,
            key: d.or(draft.as_ref()).map(|d| d.plan.id),
            draft,
            error: None,
            replacements: Default::default(),
        })
    }
}

fn action(ui: &mut Ui, p: &mut Patchbay, key: &str, label: &str, enabled: bool) -> bool {
    p.clicked(ui.add_enabled(enabled, Button::new(label)), key)
}
fn edit(ui: &mut Ui, p: &mut Patchbay, key: &str, value: &mut String, width: f32, hint: &str) {
    let r = ui.add(
        TextEdit::singleline(value)
            .desired_width(width)
            .hint_text(hint)
            .id_salt(key),
    );
    p.clicked(r, key);
}
fn pins<T>(
    ui: &mut Ui,
    p: &mut Patchbay,
    rows: &mut Vec<T>,
    out: bool,
    locked: bool,
    get: fn(&mut T) -> &mut Port,
    new: fn(Port) -> T,
) -> Result<()> {
    let side = if out { "out" } else { "in" };
    ui.horizontal(|ui| {
        ui.colored_label(
            MINT,
            format!(
                "{}   {}",
                if out { "Outputs" } else { "Inputs" },
                rows.len()
            ),
        );
        ui.add_space(244.);
        ui.colored_label(DIM, "Channel");
    });
    let len = rows.len();
    let mut remove = None;
    let mut up = None;
    for (i, row) in rows.iter_mut().enumerate() {
        let port = get(row);
        ui.push_id(port.id, |ui| {
            ui.horizontal(|ui| {
                ui.add_sized([22., 20.], Label::new((i + 1).to_string()));
                edit(
                    ui,
                    p,
                    &format!("{side}_label{i}"),
                    &mut port.label,
                    275.,
                    "Display label",
                );
                let mut channel = port.channel.clone().unwrap_or_default();
                ui.add_enabled_ui(!locked, |ui| {
                    edit(
                        ui,
                        p,
                        &format!("{side}_channel{i}"),
                        &mut channel,
                        90.,
                        "None",
                    );
                });
                port.channel = (!channel.is_empty()).then_some(channel);
                if !locked {
                    if action(ui, p, &format!("{side}_up{i}"), "Up", i > 0) {
                        up = Some(i)
                    }
                    if action(ui, p, &format!("{side}_remove{i}"), "Remove", len > 1) {
                        remove = Some(i)
                    }
                }
            })
        });
    }
    if let Some(i) = up {
        rows.swap(i - 1, i);
    }
    if let Some(i) = remove {
        rows.remove(i);
    }
    if !locked
        && action(
            ui,
            p,
            &format!("add_{side}"),
            if out { "+ Output" } else { "+ Input" },
            len < MAX_PORTS,
        )
    {
        rows.push(new(port(out, len, false)?))
    }
    Ok(())
}
fn fields(
    ui: &mut Ui,
    p: &mut Patchbay,
    d: &mut Definition,
    create: bool,
    locked: bool,
) -> Result<()> {
    ui.horizontal(|ui| {
        ui.label("Rack name");
        edit(ui, p, "rack_name", &mut d.name, 385., "e.g. Headphone mix");
    });
    let r = &mut d.plan;
    if create {
        ui.horizontal(|ui| -> Result<()> {
            ui.label("Start with");
            for (key, title, n) in [("mono", "Mono", 1), ("stereo_rack", "Stereo", 2)] {
                if action(ui, p, key, title, true) {
                    let mut ins = vec![];
                    let mut outs = vec![];
                    for i in 0..n {
                        ins.push(Inlet {
                            port: port(false, i, n == 2)?,
                            gain_db: 0.,
                        });
                        outs.push(Outlet::muted(port(true, i, n == 2)?));
                    }
                    r.inputs = ins;
                    r.outputs = outs;
                }
            }
            ui.colored_label(DIM, "Presets replace the port list.");
            Ok(())
        })
        .inner?;
    }
    ui.separator();
    ui.colored_label(DIM,if locked {"Stop this rack to change port count, order or channels. Names can change while running."}
        else{"Use FL and FR for stereo, another channel such as AUX0, or leave blank. Labels are for display only."});
    pins(
        ui,
        p,
        &mut r.inputs,
        false,
        locked,
        |i| &mut i.port,
        |port| Inlet { port, gain_db: 0. },
    )?;
    ui.separator();
    pins(
        ui,
        p,
        &mut r.outputs,
        true,
        locked,
        |o| &mut o.port,
        Outlet::muted,
    )?;
    Ok(())
}

fn changes(ui: &mut Ui, before: &Definition, after: &Definition) {
    if before.name != after.name {
        ui.label(format!("Rename {} to {}", before.name, after.name));
    }
    for (old, new, removed) in [(before, after, true), (after, before, false)] {
        for (i, (out, p)) in racks::ports(&old.plan).enumerate() {
            let dir = if out { "Output" } else { "Input" };
            let pos = if out {
                i - old.plan.inputs.len() + 1
            } else {
                i + 1
            };
            let channel = p.channel.as_deref().unwrap_or("no channel");
            let found = racks::ports(&new.plan)
                .enumerate()
                .find(|(_, (_, q))| q.id == p.id);
            if let Some((j, (_, q))) = found {
                let next = if out {
                    j - new.plan.inputs.len() + 1
                } else {
                    j + 1
                };
                if removed && (q.label != p.label || pos != next) {
                    ui.label(format!(
                        "{dir} {pos} · {}  to  {next} · {}",
                        p.label, q.label
                    ))
                    .on_hover_text(p.machine_name());
                }
            } else {
                let verb = if removed { "Remove" } else { "Add" };
                ui.label(format!("{verb} {dir} {pos} · {} · {channel}", p.label))
                    .on_hover_text(p.machine_name());
            }
        }
    }
}

fn dependencies(ui: &mut Ui, s: &State, id: Option<Key>, stop: bool) {
    for (i, r) in s.doc.routes.iter().enumerate() {
        if id.is_some_and(|k| r.input.node != k.to_string() && r.output.node != k.to_string()) {
            continue;
        }
        let name = |e: &session::Endpoint| {
            s.rack_endpoint(e)
                .map(|x| x.0)
                .unwrap_or_else(|| format!("{} / {}", e.node, e.port))
        };
        let row = &s.data["routes"][i];
        ui.label(format!(
            "{}  to  {}   ·   {}",
            name(&r.output),
            name(&r.input),
            row["state"].as_str().unwrap_or("Unknown")
        ))
        .on_hover_text(&r.key);
        ui.colored_label(DIM, row["reason"].as_str().unwrap_or(""));
    }
    if stop {
        ui.colored_label(Color32::LIGHT_YELLOW,"Stopping removes every live connection below, including external links. Saved routes remain. Only eligible routes can return.");
    }
}

impl Patchbay {
    pub fn open_boundary(
        &mut self,
        s: &State,
        op: &'static str,
        d: Option<&Definition>,
        ctx: &Context,
    ) {
        match Dialog::new(s, op, d) {
            Ok(dialog) => {
                self.boundary = Some(dialog);
                self.drag = None;
                ctx.request_repaint();
            }
            Err(e) => self.warn(ctx, e),
        }
    }
    pub fn boundary_dialog(&mut self, ctx: &Context, g: &Graph) {
        let Some(mut dialog) = self.boundary.take() else {
            return;
        };
        let Some(s) = self.managed.as_ref().and_then(|a| a.state.clone()) else {
            return;
        };
        if !self.enabled || s.racks.is_none() {
            return;
        }
        let mut close = false;
        let modal = Modal::new(Id::unique(("rack-boundary", dialog.op, dialog.key)))
            .frame(Frame::new().fill(PANEL).inner_margin(22.).corner_radius(10));
        modal.show(ctx, |ui| {
            close = self.boundary_body(ui, g, &s, &mut dialog);
        });
        if !close {
            self.boundary = Some(dialog)
        }
    }
    fn boundary_body(&mut self, ui: &mut Ui, g: &Graph, s: &State, dialog: &mut Dialog) -> bool {
        let mut close = false;
        let ctx = ui.ctx().clone();

        ui.set_width((ctx.content_rect().width() - 68.).clamp(320., 582.));
        ui.spacing_mut().item_spacing = vec2(9., 9.);
        ui.spacing_mut().button_padding = vec2(10., 5.);
        ui.visuals_mut().override_text_color = Some(TEXT);
        let stale = s.token() != dialog.token;
        let mut ready = !stale && !self.status.pending;
        let title = match dialog.op {
            "activate" => "Activate session",
            "rack-create" => "Create rack",
            "rack-edit" => "Save configuration",
            "rack-stop" => "Stop rack",
            "rack-restart" => "Start rack",
            _ => "Remove rack",
        };
        ui.horizontal(|ui| {
            ui.heading(if dialog.draft.is_some() {
                "External ports"
            } else {
                title
            });
            ui.colored_label(Color32::from_rgb(255, 190, 108), "Safety mute");
        });
        let mut proposed = None;
        let height = (ctx.content_rect().height() - 230.).max(130.);
        let scroll = if dialog.draft.is_some() {
            ScrollArea::vertical()
                .max_height(height.min(if dialog.op == "rack-create" {
                    500.
                } else {
                    600.
                }))
                .auto_shrink([false, false])
        } else {
            ScrollArea::vertical().max_height(height)
        };
        let stop = dialog.op == "rack-stop";
        let create = dialog.op == "rack-create";
        let remove = dialog.op == "rack-remove";
        scroll.show(ui, |ui| {
            proposed = self.review_boundary(ui, g, s, dialog);
        });
        if dialog.op == "rack-edit"
            && proposed
                .as_ref()
                .is_some_and(|p| s.doc.racks.iter().flatten().any(|d| p == d))
        {
            ready = false;
        }
        let invalid = if !stale
            && (remove || proposed.is_some())
            && let Some(key) = dialog.key
        {
            racks::configure(&s.doc, key, proposed.clone(), create).err()
        } else {
            None
        };
        if let Some(e) = dialog.error.as_ref().or(invalid.as_ref()) {
            ready = false;
            ui.add(Label::new(RichText::new(e).color(Color32::LIGHT_RED)).truncate())
                .on_hover_text(e);
        } else if stale {
            ui.colored_label(
                Color32::LIGHT_YELLOW,
                "Session or graph changed. Cancel and review again.",
            );
        } else if dialog.draft.is_some() {
            ui.colored_label(
                DIM,
                "Changing a channel replaces that port. Resolve affected routes first.",
            );
        }
        ui.separator();
        ui.horizontal(|ui| {
            if action(ui, self, "cancel_boundary", "Cancel", true)
                || ui.input(|i| i.key_pressed(eframe::egui::Key::Escape))
            {
                close = true;
            }
            if action(ui, self, "apply_boundary", title, ready) && !close {
                let arg = if let Some(d) = &proposed {
                    serde_json::to_string(d).expect("validated definition")
                } else {
                    dialog.key.map(|k| k.to_string()).unwrap_or_default()
                };
                self.managed.as_mut().unwrap().action = Some((dialog.op, arg, stop));
                close = true;
            }
        });
        close
    }
    fn review_boundary(
        &mut self,
        ui: &mut Ui,
        g: &Graph,
        s: &State,
        dialog: &mut Dialog,
    ) -> Option<Definition> {
        let racks = s.racks.as_ref().unwrap();
        let mut proposed = None;
        let i = racks.workers.iter().position(|w| Some(w.id) == dialog.key);
        let old = i.map(|i| &s.doc.racks.as_ref().unwrap()[i]);
        let worker = i.map(|i| &racks.workers[i]);
        let stop = dialog.op == "rack-stop";
        let create = dialog.op == "rack-create";
        let remove = dialog.op == "rack-remove";
        if let Some(d) = &mut dialog.draft {
            let locked = worker.is_some_and(|w| w.pid.is_some());
            if let Err(e) = fields(ui, self, d, create, locked) {
                dialog.error = Some(e);
            }
            ui.separator();
            let mut next = d.clone();
            if let Some(old) = old {
                if let Err(e) = renew_channels(old, &mut next, &mut dialog.replacements) {
                    dialog.error = Some(e);
                }
                changes(ui, old, &next);
            } else {
                ui.label("Creates a stopped rack with muted, unmapped outputs. No connections are added.");
            }
            proposed = Some(next);
        } else if let Some(d) = old {
            ui.heading(&d.name);
            if remove {
                ui.label("Delete this definition, its processing plan and its saved position. This cannot be undone.");
                for (out, p) in racks::ports(&d.plan) {
                    let side = if out { "Output" } else { "Input" };
                    let channel = p.channel.as_deref().unwrap_or("no channel");
                    ui.label(format!("{side} · {} · {channel}", p.label))
                        .on_hover_text(p.machine_name());
                }
            } else if !stop {
                ui.label("Start a fresh muted worker and restore eligible saved routes. Pauses remain in force.");
            }
        } else if dialog.op == "activate" {
            ui.label(
                "Start eligible muted racks and restore enabled routes now and on future arrivals.",
            );
            for (w, d) in racks.workers.iter().zip(s.doc.racks.iter().flatten()) {
                let next = if w.restart_required {
                    "Held for explicit restart"
                } else {
                    "Start muted"
                };
                ui.label(format!("{}   ·   {next}", d.name));
            }
        }
        if !create {
            dependencies(ui, s, dialog.key, stop);
        }
        if stop && let Some(b) = worker.and_then(|w| w.binding.as_ref()) {
            self.incident(ui, g, b.node);
        }

        proposed
    }
    fn incident(&self, ui: &mut Ui, g: &Graph, node: crate::model::Token) {
        for l in &g.wires {
            if l.from.0 != node && l.to.0 != node {
                continue;
            }
            let who = if self.status.owned.contains(&l.link.key) {
                "Managed"
            } else {
                "External"
            };
            let end = |pair: crate::patch::End, out| {
                if let (Some(n), Some(p)) = (self.rack_name(pair.0), self.rack_name(pair.1)) {
                    format!("{n} / {p}")
                } else {
                    crate::patch::describe(g, pair, out)
                }
            };
            ui.label(format!(
                "{who} #{} · {}  to  {}",
                l.link.key.id,
                end(l.from, true),
                end(l.to, false)
            ));
        }
    }
}

// Preserve the text widget identity while typing. Only the proposed document
// gets the replacement key, and reverting a channel restores the original.
fn renew_channels(
    before: &Definition,
    after: &mut Definition,
    ids: &mut std::collections::HashMap<Key, Key>,
) -> Result<()> {
    for pin in after
        .plan
        .inputs
        .iter_mut()
        .map(|i| &mut i.port)
        .chain(after.plan.outputs.iter_mut().map(|o| &mut o.port))
    {
        if racks::ports(&before.plan).any(|(_, p)| p.id == pin.id && p.channel != pin.channel) {
            if let std::collections::hash_map::Entry::Vacant(entry) = ids.entry(pin.id) {
                entry.insert(fresh()?);
            }
            pin.id = ids[&pin.id];
        }
    }
    Ok(())
}
