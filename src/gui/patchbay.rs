//! The draft cable and transaction dialogue never insert wires into Graph.
use super::{
    canvas::{MINT, PANEL, TEXT},
    navigation::Navigation,
};
use crate::{
    feed::{Phase, View},
    graph::{CARD_WIDTH, FIRST_PIN, Graph, ROW_STEP},
    model::{Facts, Token},
    patch::{self, Client, End, Pair, Request, Status},
};
use eframe::egui::*;

const LIFE: &str = "Temporary · removed when Shoal disconnects";
#[derive(Default)]
pub struct Patchbay {
    pub enabled: bool,
    pub status: Status,
    pub drag: Option<(End, u64, Pos2)>,
    pub wire: Option<Token>,
    pub hovered: Option<Token>,
    pub revision: u64,
    pub socket: String,
    pub draft: Option<(Pair, Option<Token>, u64)>,
    pub error: Option<String>,
    pub hits: Vec<Token>,
    stereo: bool,
    fan_in: bool,
    sequence: u64,
    enable_prompt: bool,
    close: bool,
    closing: bool,
    minimized: bool,
    #[cfg(feature = "gui-qa")]
    pub buttons: std::collections::BTreeMap<String, [f32; 2]>,
}
impl Patchbay {
    pub fn busy(&self) -> bool {
        self.enable_prompt
            || self.close
            || self.draft.is_some()
            || !self.hits.is_empty()
            || self.error.is_some()
            || (self.status.id != 0 && !self.minimized)
    }
    pub fn begin(&mut self, v: &View, client: &Client, ctx: &Context) {
        #[cfg(feature = "gui-qa")]
        self.buttons.clear();
        self.status = client.status();
        if !self.status.unknown || !matches!(v.phase, Phase::Live) {
            self.minimized = false
        }
        if self.status.unknown {
            self.enabled = false;
        }
        self.revision = v.revision;
        if !matches!(v.phase, Phase::Live) {
            self.drag = None;
            self.draft = None;
            self.hits.clear();
            self.enable_prompt = false;
            self.wire = None;
            self.hovered = None;
            if matches!(v.phase, Phase::Disconnected(_)) {
                self.enabled = false;
                self.status.owned.clear();
            }
        }
        if let Some(k) = self.wire
            && !v
                .graph
                .as_ref()
                .is_some_and(|g| g.wires.iter().any(|w| w.link.key == k))
        {
            self.wire = None
        }
        if !self.closing
            && ctx.input(|i| i.viewport().close_requested())
            && (!self.status.owned.is_empty() || self.status.pending)
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.close = true
        }
    }
    fn clicked(&mut self, response: Response, _name: &str) -> bool {
        #[cfg(feature = "gui-qa")]
        self.buttons
            .insert(_name.into(), response.rect.center().into());
        response.clicked()
    }
    pub fn toggle(&mut self, ui: &mut Ui, rect: Rect, live: bool) {
        let text = if self.minimized {
            "Unknown · review".into()
        } else if self.enabled {
            format!("Temporary · {}", self.status.owned.len())
        } else if self.status.owned.is_empty() {
            "Read only".into()
        } else {
            format!("Read only · {}", self.status.owned.len())
        };
        let r = ui
            .put(
                rect,
                Button::new(RichText::new(text).color(if self.enabled { MINT } else { TEXT })),
            )
            .on_hover_text("Toggle temporary patching for this connection");
        if self.clicked(r, "mode") && live && !self.busy() {
            if self.minimized {
                self.minimized = false;
            } else if self.enabled {
                self.enabled = false;
                self.drag = None
            } else {
                self.enable_prompt = true
            }
        }
    }
    pub fn preview(&mut self, p: Pair, key: Option<Token>, rev: u64) {
        self.draft = Some((p, key, rev));
        self.stereo = false;
        self.fan_in = false;
    }
    pub fn dialog(&mut self, ctx: &Context, v: &View, client: &Client) {
        if !self.busy() {
            return;
        }
        Modal::new(Id::unique("patch"))
            .frame(Frame::new().fill(PANEL).inner_margin(20.))
            .show(ctx, |ui| {
                ui.set_max_height((ctx.content_rect().height() - 80.).max(180.));
                ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 80.).max(180.))
                    .show(ui, |ui| self.content(ui, v, client));
            });
    }
    fn content(&mut self, ui: &mut Ui, v: &View, client: &Client) {
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        ui.set_width(530.);
        ui.visuals_mut().override_text_color = Some(TEXT);
        ui.spacing_mut().item_spacing = vec2(10., 12.);
        ui.spacing_mut().button_padding = vec2(12., 7.);
        if self.close {
            ui.heading("Close Shoal?");
            ui.label(format!(
                "{} temporary links will be removed. Pending creations will also be released.",
                self.status.owned.len()
            ));
            if self.clicked(ui.button("Close and release"), "close") {
                self.closing = true;
                ui.ctx().send_viewport_cmd(ViewportCommand::Close)
            }
            if escape || ui.button("Stay").clicked() {
                self.close = false
            }
        } else if self.enable_prompt {
            ui.heading("Enable temporary patching?");
            ui.label(format!("PipeWire socket   {}", self.socket));
            ui.label("Drag an audio output to an input. Review each change before sending it to this PipeWire server.");
            ui.colored_label(MINT, LIFE);
            ui.label("Returning to read-only keeps existing temporary links until disconnect.");
            if self.clicked(ui.button("Enable for this connection"), "enable") {
                self.enabled = true;
                self.enable_prompt = false
            }
            if escape || ui.button("Cancel").clicked() {
                self.enable_prompt = false
            }
        } else if self.status.id != 0 {
            let lost = matches!(v.phase, Phase::Disconnected(_));
            ui.heading(format!(
                "Operation {} · {}",
                self.status.id,
                if lost {
                    "Connection lost"
                } else if self.status.pending {
                    "Pending · busy"
                } else {
                    "Result"
                }
            ));
            if lost && !self.status.unknown {
                ui.label("Last confirmed result before disconnect. Ownership has expired.");
            }
            if lost && self.status.unknown {
                ui.label("Retry reconnects read-only without replay.");
            }
            for line in &self.status.lines {
                ui.label(line);
            }
            if self.status.unknown && !lost && ui.button("Inspect read-only").clicked() {
                self.minimized = true;
            }
            if !self.status.pending || lost {
                if self.clicked(ui.button("Done"), "done") || escape {
                    client.acknowledge(lost)
                }
            } else {
                ui.label("Waiting for PipeWire. Another request cannot be submitted.");
            }
        } else if let Some(msg) = &self.error {
            ui.heading("Cannot patch");
            ui.label(msg);
            if escape || self.clicked(ui.button("Dismiss"), "cancel") {
                self.error = None
            }
        } else if let Some(g) = v.graph.as_deref() {
            if !self.hits.is_empty() {
                ui.heading("Choose a connection");
                for k in self.hits.clone() {
                    if let Some(w) = g.wires.iter().find(|w| w.link.key == k)
                        && ui
                            .button(format!(
                                "#{}   {} to {}",
                                k.id,
                                patch::describe(g, w.from, true),
                                patch::describe(g, w.to, false)
                            ))
                            .clicked()
                    {
                        self.wire = Some(k);
                        self.hits.clear();
                    }
                }
            } else if let Some((p, key, rev)) = self.draft {
                let remove = key.is_some();
                ui.heading(if remove {
                    "Disconnect temporary link"
                } else {
                    "Connect audio"
                });
                ui.colored_label(MINT, LIFE);
                let checkbox = ui.checkbox(&mut self.stereo, "Stereo pair · FL + FR");
                if self.clicked(checkbox, "stereo") {
                    self.fan_in = false;
                }
                if self.stereo {
                    ui.label("Two sequential changes. Partial failure is possible.");
                }
                if rev != v.revision {
                    ui.label("Topology changed. Cancel and review again.");
                } else {
                    match patch::plan(g, p, self.stereo, key, &self.status.owned) {
                        Err(msg) => {
                            ui.colored_label(Color32::LIGHT_RED, msg);
                        }
                        Ok(plan) => {
                            for leg in &plan.legs {
                                ui.separator();
                                ui.label(&leg.label);
                                if let Some(id) = leg.existing {
                                    ui.label(format!(
                                        "{} #{}",
                                        if remove {
                                            "Remove"
                                        } else {
                                            "Already present · keep"
                                        },
                                        id.id
                                    ));
                                }
                                for k in &leg.contributors {
                                    let w = g.wires.iter().find(|w| w.link.key == *k).unwrap();
                                    ui.label(format!(
                                        "Also connected · #{} from {}",
                                        k.id,
                                        patch::describe(g, w.from, true)
                                    ));
                                }
                            }
                            if plan.fan_in() {
                                let checkbox = ui.checkbox(
                                    &mut self.fan_in,
                                    "Keep existing contributors and add this input",
                                );
                                self.clicked(checkbox, "fanin");
                            }
                            let ready = self.enabled
                                && (!plan.fan_in() || self.fan_in)
                                && (remove || plan.legs.iter().any(|l| l.existing.is_none()));
                            let r = ui.add_enabled(
                                ready,
                                Button::new(if remove { "Disconnect" } else { "Connect" }),
                            );
                            if self.clicked(r, "apply") {
                                self.sequence += 1;
                                let request = Request {
                                    id: self.sequence,
                                    generation: v.generation,
                                    revision: rev,
                                    plan,
                                    fan_in: self.fan_in,
                                };
                                self.error = client.submit(request).err();
                                self.draft = None;
                            }
                        }
                    }
                }
            }
            if self.clicked(ui.button("Cancel"), "cancel") || escape {
                self.draft = None;
                self.hits.clear()
            }
        }
    }
    pub fn wire_details(&mut self, ui: &mut Ui, g: &Graph, key: Token) {
        let Some(w) = g.wires.iter().find(|w| w.link.key == key) else {
            return;
        };
        let Facts::Link { state, error, .. } = &w.link.record.facts else {
            return;
        };
        ui.heading(format!("Link #{}", key.id));
        ui.label(format!(
            "{}   ·   Serial {}",
            state.as_deref().unwrap_or("Unknown"),
            w.link.record.serial.map_or("?".into(), |s| s.to_string())
        ));
        if let Some(msg) = error {
            ui.label(msg);
        }
        ui.label(format!("Output   {}", patch::describe(g, w.from, true)));
        ui.label(format!("Input   {}", patch::describe(g, w.to, false)));
        if self.status.owned.contains(&key) {
            ui.colored_label(MINT, LIFE);
            let r = ui.add_enabled(self.enabled, Button::new("Review disconnection"));
            if self.clicked(r, "remove") {
                self.preview(Pair(w.from, w.to), Some(key), self.revision)
            }
        } else {
            ui.label("External · cannot be disconnected here");
        }
    }
}

pub fn curve(a: Pos2, b: Pos2, s: f32) -> [Pos2; 4] {
    let dx = vec2(((b.x - a.x) * 0.48).max(48. * s), 0.);
    [a, a + dx, b - dx, b]
}
impl Navigation {
    pub fn pin(&self, g: &Graph, e: End, out: bool) -> Option<Pos2> {
        let (c, _) = patch::endpoint(g, e, out).ok()?;
        let row = if out { &c.outputs } else { &c.inputs }
            .iter()
            .position(|p| p.key == e.1)?;
        let [x, y] = self.ws.positions[&e.0];
        Some(
            self.origin
                + Vec2::from(self.ws.camera.screen([
                    x + if out { CARD_WIDTH } else { 0. },
                    y + FIRST_PIN + ROW_STEP * row as f32,
                ])),
        )
    }
    pub fn wires_at(&self, g: &Graph, pos: Pos2) -> Vec<Token> {
        let mut hits = vec![];
        for w in &g.wires {
            let (Some(a), Some(b)) = (self.pin(g, w.from, true), self.pin(g, w.to, false)) else {
                continue;
            };
            let line = epaint::CubicBezierShape::from_points_stroke(
                curve(a, b, self.ws.camera.scale),
                false,
                Color32::TRANSPARENT,
                Stroke::NONE,
            );
            if !line.logical_bounding_rect().expand(6.).contains(pos) {
                continue;
            }
            let distance = line
                .flatten(Some(0.35))
                .windows(2)
                .map(|p| {
                    let d = p[1] - p[0];
                    pos.distance(
                        p[0] + d * ((pos - p[0]).dot(d) / d.length_sq().max(0.0001)).clamp(0., 1.),
                    )
                })
                .fold(f32::INFINITY, f32::min);
            if distance <= 6. {
                hits.push((distance, w.link.key))
            }
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        let best = hits.first().map_or(0., |h| h.0);
        hits.into_iter()
            .take_while(|h| h.0 <= best + 1.)
            .map(|h| h.1)
            .collect()
    }
}
