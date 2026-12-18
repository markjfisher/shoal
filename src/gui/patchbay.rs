//! The gesture, pending cables and retained diagnostics are separate from Graph.
use super::{
    canvas::{MINT, PANEL, TEXT},
    navigation::Navigation,
};
use crate::{
    feed::{Phase, View},
    graph::{CARD_WIDTH, FIRST_PIN, Graph, ROW_STEP},
    model::{Facts, Token},
    patch::{self, Client, End, Pair, Plan, Request, Status},
};
use eframe::egui::*;

const LIFE: &str = "Temporary · removed when Shoal disconnects";
#[derive(Default)]
pub struct Patchbay {
    pub enabled: bool,
    pub status: Status,
    #[cfg(feature = "gui-qa")]
    pub completed: Status,
    pub drag: Option<(End, u64, Pos2)>,
    pub review: Option<(u64, Plan)>,
    pub hovered: Option<Token>,
    pub revision: u64,
    pub socket: String,
    pub stereo: bool,
    pub preview: Option<Plan>,
    pub invalid: Option<(End, String)>,
    pub pending: Vec<Pair>,
    pub notice: Option<(String, f64)>,

    pub sequence: u64,
    outgoing: Option<Plan>,
    diagnostics: std::collections::VecDeque<Status>,
    details: bool,
    enable_prompt: bool,
    close: bool,
    closing: bool,
    #[cfg(feature = "gui-qa")]
    pub disabled: Vec<String>,
    #[cfg(feature = "gui-qa")]
    pub buttons: std::collections::BTreeMap<String, [f32; 2]>,
}
impl Patchbay {
    pub fn busy(&self) -> bool {
        self.enable_prompt || self.close || self.details || self.review.is_some()
    }
    pub fn begin(&mut self, v: &View, client: &Client, ctx: &Context, veto: bool) {
        #[cfg(feature = "gui-qa")]
        {
            self.buttons.clear();
            self.disabled.clear();
        }
        self.invalid = None;
        self.preview = None;
        self.status = client.status();
        if self.status.unknown {
            self.notice = None;
            self.enabled = false;
        }
        if !self.status.pending {
            self.pending.clear();
            if self.status.id != 0 {
                self.notice = None;
                // Successful changes are visible on the canvas. Retain problems locally.
                if self.status.failed || self.status.unknown {
                    if self.diagnostics.len() == 8 {
                        self.diagnostics.pop_back();
                    }
                    self.diagnostics.push_front(self.status.clone());
                } else if self.diagnostics.is_empty() {
                    self.details = false;
                }
                #[cfg(feature = "gui-qa")]
                {
                    self.completed = self.status.clone();
                }
                client.acknowledge(false);
            }
        }
        if self
            .notice
            .as_ref()
            .is_some_and(|(_, until)| ctx.input(|i| i.time) >= *until)
        {
            self.notice = None;
        }
        self.revision = v.revision;
        if !matches!(v.phase, Phase::Live) {
            self.drag = None;
            self.review = None;
            self.enable_prompt = false;

            self.hovered = None;
            if matches!(v.phase, Phase::Disconnected(_)) {
                self.enabled = false;
                self.status.owned.clear();
            }
        }
        if self
            .review
            .as_ref()
            .is_some_and(|(rev, _)| *rev != v.revision)
        {
            self.review = None;
            self.warn(ctx, "Graph changed · review selection again".into());
        }
        if !veto
            && !self.closing
            && ctx.input(|i| i.viewport().close_requested())
            && (!self.status.owned.is_empty() || self.status.pending)
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.close = true
        }
    }
    pub fn clicked(&mut self, response: Response, _name: &str) -> bool {
        #[cfg(feature = "gui-qa")]
        self.buttons
            .insert(_name.into(), response.rect.center().into());
        #[cfg(feature = "gui-qa")]
        if !response.enabled() {
            self.disabled.push(_name.into());
        }
        response.clicked()
    }
    pub fn toggle(&mut self, ui: &mut Ui, rect: Rect, live: bool) {
        let text = if self.enabled {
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
        if self.clicked(r, "mode") && live && !self.busy() && !self.status.pending {
            if self.enabled {
                self.enabled = false;
                self.drag = None
            } else {
                self.enable_prompt = true
            }
        }
    }
    pub fn stereo_control(&mut self, ui: &mut Ui) {
        let r = ui.checkbox(&mut self.stereo, "Stereo").on_hover_text(
            "Pair matching FL and FR when both are unique. Other drops stay single.",
        );
        self.clicked(r, "stereo");
    }
    pub fn candidate(&self, g: &Graph, pair: Pair, rev: u64) -> Result<Option<Plan>, String> {
        if rev != self.revision {
            return Err("Graph changed during drag. Try again.".into());
        }
        if !self.enabled {
            return Err("Enable patching first".into());
        }
        if self.status.pending || self.outgoing.is_some() {
            return Err("Another patch is pending".into());
        }
        patch::gesture(g, pair, self.stereo)
    }
    pub fn warn(&mut self, ctx: &Context, msg: String) {
        self.notice = Some((msg, ctx.input(|i| i.time) + 3.));
        ctx.request_repaint_after(std::time::Duration::from_secs(3));
    }
    pub fn queue(&mut self, plan: Plan) {
        self.notice = None;
        self.pending = plan
            .legs
            .iter()
            .filter(|l| l.existing.is_none())
            .map(|l| l.pair)
            .collect();
        self.outgoing = Some(plan);
    }
    pub fn feedback(&mut self, ui: &mut Ui, bottom: Rect) {
        let label = if let Some((_, reason)) = &self.invalid {
            reason.clone()
        } else if let Some((msg, _)) = &self.notice {
            msg.clone()
        } else if self.status.unknown {
            "Outcome unknown · details".into()
        } else if self.status.pending {
            "Pending · details".into()
        } else if let Some(s) = self.diagnostics.front() {
            let outcome = if s.unknown {
                "unknown outcome"
            } else {
                "patch failed"
            };
            format!("Operation {} · {outcome} · details", s.id)
        } else {
            return;
        };
        let width = (bottom.width() - 470.).clamp(180., 520.);
        let center = pos2(
            bottom.center().x.max(bottom.left() + 450. + width / 2.),
            bottom.center().y,
        );
        let rect = Rect::from_center_size(center, vec2(width, 30.));
        let ink = if self.invalid.is_none()
            && self.notice.is_none()
            && self.status.pending
            && !self.status.unknown
            && !self.status.failed
        {
            MINT
        } else {
            Color32::LIGHT_RED
        };
        if self.notice.is_some() || self.invalid.is_some() {
            ui.put(rect, Label::new(RichText::new(label).color(ink)).truncate());
        } else if self.clicked(
            ui.put(rect, Button::new(RichText::new(label).color(ink))),
            "details",
        ) {
            self.details = true;
        }
    }
    pub fn has_feedback(&self) -> bool {
        self.invalid.is_some()
            || self.notice.is_some()
            || self.status.pending
            || !self.diagnostics.is_empty()
    }
    pub fn finish_frame(&mut self, ctx: &Context, v: &View, client: &Client) {
        if self.busy() {
            Modal::new(Id::unique("patch"))
                .frame(Frame::new().fill(PANEL).inner_margin(20.))
                .show(ctx, |ui| {
                    ui.set_max_height((ctx.content_rect().height() - 80.).max(180.));
                    ScrollArea::vertical()
                        .max_height((ctx.content_rect().height() - 80.).max(180.))
                        .show(ui, |ui| self.content(ui, v));
                });
        }
        if let Some(plan) = self.outgoing.take() {
            self.sequence += 1;
            let request = Request {
                id: self.sequence,
                generation: v.generation,
                revision: self.revision,
                plan,
            };
            if let Err(error) = client.submit(request) {
                self.pending.clear();
                self.warn(ctx, error);
            } else {
                self.status = client.status();
            }
            ctx.request_repaint();
        }
    }
    fn content(&mut self, ui: &mut Ui, v: &View) {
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
            ui.label("Drag an audio output to an input. Release to connect immediately. Select a wire to see disconnection options.");
            ui.colored_label(MINT, LIFE);
            ui.label("Returning to read-only keeps existing temporary links until disconnect.");
            if self.clicked(ui.button("Enable for this connection"), "enable") {
                self.enabled = true;
                self.enable_prompt = false
            }
            if escape || ui.button("Cancel").clicked() {
                self.enable_prompt = false
            }
        } else if self.details {
            ui.heading("Routing diagnostics");
            for s in std::iter::once(&self.status)
                .filter(|s| s.pending)
                .chain(&self.diagnostics)
            {
                ui.separator();
                ui.colored_label(MINT, format!("Operation {}", s.id));
                for line in &s.lines {
                    ui.label(line);
                }
            }
            if self.clicked(ui.button("Close"), "done") || escape {
                self.details = false
            }
            if !self.diagnostics.is_empty() && ui.button("Clear history").clicked() {
                self.diagnostics.clear();
                self.details = false;
            }
        } else if let Some((rev, plan)) = self.review.clone() {
            ui.heading(format!("Disconnect {} temporary links?", plan.legs.len()));
            for l in &plan.legs {
                ui.label(format!("#{}   {}", l.existing.unwrap().id, l.label));
            }
            ui.label("Links are removed one at a time. A failure stops the remaining removals.");
            if escape || self.clicked(ui.button("Cancel"), "cancel") {
                self.review = None;
            } else if self.clicked(ui.button("Disconnect selected links"), "confirm") {
                self.review = None;
                if self.enabled
                    && !self.status.pending
                    && rev == v.revision
                    && matches!(v.phase, Phase::Live)
                    && v.graph
                        .as_ref()
                        .is_some_and(|g| plan.validate(g, &self.status.owned).is_ok())
                {
                    self.queue(plan);
                } else {
                    self.warn(ui.ctx(), "Selection changed · nothing submitted".into());
                }
                ui.ctx().request_repaint();
            }
        }
    }
    pub fn available(&self) -> bool {
        self.enabled && !self.status.pending && self.outgoing.is_none() && !self.busy()
    }
    pub fn wire_details(&mut self, ui: &mut Ui, g: &Graph, key: Token, single: bool) {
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
            if !single {
                ui.label(
                    "Multiple items selected. Use the selection menu or select this link alone.",
                );
                return;
            }
            let pair = Pair(w.from, w.to);
            for stereo in [false, true] {
                if stereo && !self.stereo {
                    continue;
                }
                let plan = patch::plan(g, pair, stereo, Some(key), &self.status.owned);
                if stereo && plan.is_err() {
                    continue;
                }
                let r = ui.add_enabled(
                    self.available(),
                    Button::new(if stereo {
                        "Disconnect FL + FR"
                    } else {
                        "Disconnect this link"
                    }),
                );
                if self.clicked(r, if stereo { "remove_pair" } else { "remove" }) {
                    match plan {
                        Ok(plan) => self.queue(plan),
                        Err(reason) => self.warn(ui.ctx(), reason),
                    }
                }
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
