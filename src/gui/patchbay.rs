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

mod destination;
mod volume;

const REMEMBER: &str =
    "Enable Remember to replace the primary destination, or use Add for a temporary connection.";
fn preview_error(reason: String, live: bool) -> String {
    if live && reason == crate::session::resolve::MISSING_HARDWARE_ID {
        "Cannot identify device reliably. Turn off Remember to connect once.".into()
    } else {
        reason
    }
}

const LIFE: &str = "Temporary · removed when Shoal disconnects";
#[derive(Clone, Copy)]
pub struct CableDrag {
    pub start: End,
    pub revision: u64,
    pub origin: Pos2,
    pub from_input: bool,
}

impl CableDrag {
    // Keep the pointer anchor fixed, but always plan and draw output first.
    pub fn pair(self, target: End) -> Pair {
        if self.from_input {
            Pair(target, self.start)
        } else {
            Pair(self.start, target)
        }
    }
}

#[derive(Default)]
pub struct Patchbay {
    #[cfg(feature = "studio")]
    pub(super) rack_library: Option<Box<super::mixer::studio::modular::library::Browser>>,
    #[cfg(feature = "studio")]
    pub(super) library_drawn: bool,
    #[cfg(feature = "lv2")]
    pub(super) native: super::mixer::Windows,
    pub created: Option<(shoal::dsp::Id, Option<Pos2>)>,
    pub boundary: Option<super::boundary::Dialog>,
    pub managed: Option<super::managed::Attachment>,
    pub enabled: bool,
    pub temporary: bool,
    pub replace: bool,
    destination: Option<(u64, patch::destination::Move)>,
    external_review: Option<(u64, Vec<patch::Removal>)>,
    pub status: Status,
    #[cfg(feature = "gui-qa")]
    pub completed: Status,
    pub drag: Option<CableDrag>,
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
    history_only: bool,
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
        self.boundary.is_some()
            || self.enable_prompt
            || self.close
            || self.details
            || self.review.is_some()
            || self.external_review.is_some()
            || self.destination.is_some()
    }
    pub fn begin(&mut self, v: &View, client: Option<&Client>, ctx: &Context, veto: bool) {
        #[cfg(feature = "gui-qa")]
        {
            self.buttons.clear();
            self.disabled.clear();
        }
        #[cfg(feature = "studio")]
        {
            self.library_drawn = false;
            if self.rack_library.is_some()
                && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
            {
                self.rack_library = None;
            }
        }
        self.invalid = None;
        self.preview = None;
        self.status = if let Some(a) = &mut self.managed {
            a.status()
        } else {
            client.unwrap().status()
        };
        if self.status.unknown {
            self.notice = None;
            self.enabled = false;
        }
        if !self.status.pending {
            self.pending.clear();
            if self.status.id != 0 {
                self.notice = None;
                // Successful changes are visible on the canvas. Retain problems locally.
                self.history_only = !self.status.failed && !self.status.unknown;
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
                if let Some(c) = client {
                    c.acknowledge(false);
                }
            }
        }
        if self
            .notice
            .as_ref()
            .is_some_and(|(_, until)| ctx.input(|i| i.time) >= *until)
        {
            self.notice = None;
        }
        #[cfg(feature = "studio")]
        if let Some(message) = self.managed.as_mut().and_then(|a| a.pins.notice.take()) {
            self.warn(ctx, message);
        }
        self.revision = v.revision;
        if !self.enabled || !matches!(v.phase, Phase::Live) || self.temporary {
            self.replace = false;
            self.destination = None;
        }
        if self
            .destination
            .as_ref()
            .is_some_and(|(rev, _)| *rev != v.revision)
        {
            self.destination = None;
            self.warn(
                ctx,
                "Playback graph changed · review destination again".into(),
            );
        }
        if !matches!(v.phase, Phase::Live) {
            self.boundary = None;
            self.drag = None;
            self.review = None;
            self.external_review = None;
            self.enable_prompt = false;

            self.hovered = None;
            if matches!(v.phase, Phase::Disconnected(_)) {
                self.enabled = false;
                self.status.owned.clear();
            }
        }
        if self
            .external_review
            .as_ref()
            .is_some_and(|(rev, _)| *rev != v.revision)
        {
            self.external_review = None;
            self.warn(ctx, "Graph changed · review external link again".into());
        }
        if self
            .review
            .as_ref()
            .is_some_and(|(rev, _)| *rev != v.revision)
        {
            self.review = None;
            self.warn(ctx, "Graph changed · review selection again".into());
        }
        if self.managed.is_none()
            && !veto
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
        let text = if self.managed.is_some() {
            if self.enabled {
                "Managed · edit".into()
            } else {
                "Managed · view".into()
            }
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
            .on_hover_text(if self.rack_state().is_some() {
                "Toggle editing in this window"
            } else if self.managed.is_some() {
                "Managed routing · toggle saved edits"
            } else {
                "Toggle temporary patching for this connection"
            });
        #[cfg(feature = "lv2")]
        let r = if self.native.is_open() {
            r.on_hover_text("Close native editors before switching to view mode.")
        } else {
            r
        };
        if self.clicked(r, "mode") && live && !self.busy() && !self.status.pending {
            if self.enabled {
                #[cfg(feature = "lv2")]
                if self.native.is_open() {
                    self.warn(
                        ui.ctx(),
                        "Close native editors before switching to view mode.".into(),
                    );
                    return;
                }
                self.enabled = false;
                self.drag = None
            } else {
                if self
                    .rack_state()
                    .is_some_and(|s| s.data["fixture_routing"] == true)
                {
                    self.enabled = true;
                } else if let Some(a) = &mut self.managed {
                    a.open = true;
                } else {
                    self.enable_prompt = true
                }
            }
        }
    }
    pub fn stereo_control(&mut self, ui: &mut Ui) {
        let r = ui.checkbox(&mut self.stereo, "Stereo").on_hover_text(
            "Pair matching FL and FR when both are unique. Other drops stay single.",
        );
        self.clicked(r, "stereo");
        if self
            .rack_state()
            .is_some_and(|s| s.data["live_studio"].is_object())
        {
            let mut remember = !self.temporary;
            let button=ui.checkbox(&mut remember,"Remember").on_hover_text(
                "Restore exact MIDI ports and matching audio streams, including future default playback. Explicit playback targets require a separate choice. Turn off to connect once."
            );
            self.clicked(button, "remember");
            self.temporary = !remember;
            self.replace &= remember;
            ui.selectable_value(&mut self.replace, false, "Add")
                .on_hover_text("Add an audio or MIDI connection and keep existing sends");
            ui.add_enabled_ui(remember, |ui| {
                ui.selectable_value(&mut self.replace, true, "Replace")
                    .on_hover_text("Make this the primary audio destination and keep other sends");
            })
            .response
            .on_disabled_hover_text(REMEMBER);
            if !remember {
                ui.small("Replace needs Remember").on_hover_text(REMEMBER);
            }
        }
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
        if self.rack_state().is_some_and(|s| !s.active()) {
            return Err("Activate the session in Racks first".into());
        }
        if self.replace {
            if patch::midi_output(g, pair.0) {
                return Err(
                    "Choose Add for MIDI. Replace changes audio playback destinations.".into(),
                );
            }
            if self.temporary {
                return Err(REMEMBER.into());
            }
            let r = self.move_review(g, pair.0.0, Some(pair.1.0))?;
            let m = r
                .members
                .into_iter()
                .find(|m| m.stream == r.source)
                .unwrap();
            if !m.plan.legs.iter().any(|l| l.pair == pair) {
                return Err("Use matching channels for Replace".into());
            }
            return Ok(Some(m.plan));
        }
        let pair = Pair(g.routing_end(pair.0), g.routing_end(pair.1));
        let g = g.routing();
        let plan = patch::gesture(g, pair, self.stereo)?;
        if let (Some(a), Some(p)) = (&self.managed, &plan) {
            let state = a.state.as_ref().ok_or("Disconnected")?;
            if state.data["live_studio"].is_object() && self.temporary {
                return Ok(plan);
            }
            crate::service::canvas::preview(&state.doc, g, p, false, &self.rack_index(g))
                .map_err(|reason| preview_error(reason, state.data["live_studio"].is_object()))?;
        }
        Ok(plan)
    }
    pub fn warn(&mut self, ctx: &Context, msg: String) {
        self.notice = Some((msg, ctx.input(|i| i.time) + 3.));
        ctx.request_repaint_after(std::time::Duration::from_secs(3));
    }
    pub fn removals(&self, g: &Graph, keys: &[Token]) -> Result<Vec<patch::Removal>, String> {
        if keys.is_empty() {
            return Err("Select connections first".into());
        }
        let state = self.managed.as_ref().and_then(|a| a.state.as_ref());
        keys.iter()
            .map(|&k| {
                if !self.status.owned.contains(&k) && !state.is_some_and(|s| s.active()) {
                    return Err("External disconnect requires active managed editing".into());
                }
                let route =
                    state.and_then(|s| s.saved_index(k).map(|i| s.doc.routes[i].key.clone()));
                patch::Removal::snapshot(g.routing(), k, &self.status.owned, route)
            })
            .collect()
    }
    pub fn disconnect(&mut self, ctx: &Context, items: Vec<patch::Removal>) {
        if !self.available() {
            return;
        }
        if self.managed.is_none() {
            let plan = Plan {
                legs: items.into_iter().map(|i| i.leg).collect(),
                remove: true,
                stereo: false,
            };
            if plan.legs.len() == 1 {
                self.queue(plan)
            } else {
                self.review = Some((self.revision, plan))
            }
        } else if items.iter().any(|i| i.external_serial.is_some())
            && crate::session::store::Interface::load()
                .map_or(true, |p| p.confirm_external_disconnect)
        {
            self.external_review = Some((self.revision, items));
        } else {
            self.submit_removals(items);
        }
        ctx.request_repaint();
    }
    fn submit_removals(&mut self, items: Vec<patch::Removal>) {
        if let Some(a) = &mut self.managed {
            a.action = Some(("disconnect", serde_json::to_string(&items).unwrap(), true));
        }
    }
    pub fn review_destination(
        &mut self,
        ctx: &Context,
        g: &Graph,
        source: Token,
        to: Option<Token>,
    ) {
        self.replace = false;
        if self.temporary {
            self.warn(ctx, REMEMBER.into());
            return;
        }
        match self.move_review(g, source, to) {
            Err(e) => self.warn(ctx, e),
            Ok(r) => self.destination = Some((self.revision, r)),
        }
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
    pub fn feedback(&mut self, ui: &mut Ui, bottom: Rect, left: f32, g: &Graph) {
        if self.managed.is_some()
            && let Some(plan) = &self.preview
        {
            let n = plan.legs.iter().filter(|l| l.existing.is_none()).count();
            let title = if self.replace {
                "Make primary · keep other sends"
            } else if self.temporary {
                "Connect once"
            } else if n == 1 {
                "Save route"
            } else {
                "Save both routes"
            };
            let Pair(from, to) = plan.legs[0].pair;
            let g = g.routing();
            let summary = format!(
                "{title}   ·   {}   to   {}",
                identity(g, from, true),
                identity(g, to, false)
            );
            let area = bottom.with_min_x(left);
            ui.put(
                area,
                Label::new(RichText::new(summary).color(MINT)).truncate(),
            );
            return;
        }
        let label = if let Some((_, reason)) = &self.invalid {
            reason.clone()
        } else if let Some((msg, _)) = &self.notice {
            msg.clone()
        } else if self.status.unknown {
            "Outcome unknown · details".into()
        } else if self.status.pending {
            "Pending · details".into()
        } else if self.history_only && !self.diagnostics.is_empty() {
            "Previous operation errors · history".into()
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
        let width = (bottom.right() - left - 12.).clamp(0., 520.);
        let center = pos2(bottom.center().x.max(left + width / 2.), bottom.center().y);
        let rect = Rect::from_center_size(center, vec2(width, 30.));
        let ink = if self.invalid.is_none()
            && self.notice.is_none()
            && self.status.pending
            && !self.status.unknown
            && !self.status.failed
        {
            MINT
        } else if self.history_only
            && self.invalid.is_none()
            && self.notice.is_none()
            && !self.status.unknown
        {
            crate::gui::canvas::DIM
        } else {
            Color32::LIGHT_RED
        };
        if self.notice.is_some() || self.invalid.is_some() {
            ui.put(rect, Label::new(RichText::new(label).color(ink)).truncate());
        } else if self.clicked(
            ui.put(
                rect,
                Button::new(RichText::new(label).color(ink)).truncate(),
            ),
            "details",
        ) {
            self.details = true;
        }
    }
    pub fn has_feedback(&self) -> bool {
        (self.managed.is_some() && self.preview.is_some())
            || self.invalid.is_some()
            || self.notice.is_some()
            || self.status.pending
            || !self.diagnostics.is_empty()
    }
    pub fn finish_frame(&mut self, ctx: &Context, v: &View, client: Option<&Client>) {
        if !self.temporary
            && self.managed.is_some()
            && let Some(plan) = &self.outgoing
            && !plan.remove
            && let Some(g) = v.graph.as_deref()
            && plan.legs.iter().any(|l| {
                patch::endpoint(g, l.pair.0, true)
                    .is_ok_and(|(c, _)| crate::session::resolve::playback_target(c).is_some())
            })
        {
            self.review = self.outgoing.take().map(|p| (v.revision, p));
        }
        if self.busy() && self.boundary.is_none() {
            Modal::new(Id::unique("patch"))
                .frame(Frame::new().fill(PANEL).inner_margin(20.))
                .show(ctx, |ui| {
                    ui.set_max_height((ctx.content_rect().height() - 80.).max(180.));
                    ScrollArea::vertical()
                        .max_height((ctx.content_rect().height() - 80.).max(180.))
                        .show(ui, |ui| self.content(ui, v));
                });
        }
        // Drain every editor on every page. Give explicit user actions first
        // use of this frame's one revision-checked service submission.
        #[cfg(feature = "lv2")]
        if self.native.is_open() {
            let mut windows = std::mem::take(&mut self.native);
            windows.poll(
                ctx,
                self,
                matches!(v.phase, Phase::Live),
                self.outgoing.is_none(),
            );
            self.native = windows;
        }
        if let Some(a) = &mut self.managed {
            let plan = self.outgoing.take();
            if plan.is_some() || a.action.is_some() {
                self.sequence += 1;
                if let Err(e) = a.dispatch(
                    ctx,
                    plan.as_ref(),
                    self.sequence,
                    self.enabled,
                    self.temporary,
                ) {
                    self.pending.clear();
                    self.warn(ctx, e)
                } else {
                    self.status.pending = true
                }
                ctx.request_repaint();
            }
            return;
        }
        let client = client.unwrap();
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
            ui.label("Drag between matching audio or MIDI ports, starting at either end. Release to connect immediately. Select a wire to see disconnection options.");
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
        } else if let Some((_, r)) = self.destination.clone()
            && let Some(g) = v.graph.as_deref()
        {
            self.destination_dialog(ui, g, &r, escape);
        } else if let Some((rev, items)) = self.external_review.clone() {
            ui.heading(match items.len() {
                1 => "Disconnect this link?".to_owned(),
                n => format!("Disconnect {n} selected links?"),
            });
            for item in &items {
                ui.label(format!(
                    "{} · {}",
                    self.ownership(item.leg.existing.unwrap()),
                    item.leg.label
                ));
            }
            ui.label("Other applications may reconnect external links.");
            if items.iter().any(|i| i.route.is_some()) {
                ui.label("Matching saved rules will be forgotten for future streams. Unselected wires stay connected.");
            }
            if escape || self.clicked(ui.button("Cancel"), "cancel") {
                self.external_review = None;
            } else if self.clicked(ui.button("Disconnect selected links"), "external_confirm") {
                self.external_review = None;
                let keys = items
                    .iter()
                    .map(|i| i.leg.existing.unwrap())
                    .collect::<Vec<_>>();
                if self.available()
                    && rev == v.revision
                    && matches!(v.phase, Phase::Live)
                    && v.graph
                        .as_ref()
                        .is_some_and(|g| self.removals(g, &keys).as_ref() == Ok(&items))
                {
                    self.submit_removals(items);
                } else {
                    self.warn(ui.ctx(), "Selection changed · nothing submitted".into());
                }
            }
        } else if let Some((rev, plan)) = self.review.clone() {
            if !plan.remove {
                let target = v.graph.as_deref().and_then(|g| {
                    let source = patch::endpoint(g, plan.legs.first()?.pair.0, true).ok()?.0;
                    crate::session::resolve::declared(g, source).ok().flatten()
                });
                let Some(sel @ crate::session::Selector::Virtual { .. }) = target else {
                    self.review = None;
                    return;
                };
                ui.heading("Remember playback destination?");
                for leg in &plan.legs {
                    ui.label(&leg.label);
                }
                ui.label("Keep the existing destination. Also connect matching default streams and streams targeting this sink. Saves schema 6.");
                if escape || ui.button("Cancel").clicked() || rev != v.revision {
                    self.pending.clear();
                    self.review = None;
                    return;
                }
                let once = self.clicked(ui.button("Connect once"), "scope_once");
                let name = match &sel {
                    crate::session::Selector::Virtual { name, .. } => name,
                    _ => unreachable!(),
                };
                if once
                    || self.clicked(
                        ui.button(format!("Also connect when targeting {name}")),
                        "scope_save",
                    )
                {
                    self.review = None;
                    if self.enabled
                        && !self.status.pending
                        && rev == v.revision
                        && matches!(v.phase, Phase::Live)
                        && let Some(a) = &mut self.managed
                    {
                        a.action = Some(if once {
                            ("patch-once", serde_json::to_string(&plan).unwrap(), false)
                        } else {
                            ("patch", serde_json::to_string(&(plan, sel)).unwrap(), false)
                        });
                    }
                }
                return;
            }
            ui.heading(
                if self.managed.is_some()
                    && plan
                        .legs
                        .iter()
                        .any(|l| l.existing.is_some_and(|k| self.saved_index(k).is_some()))
                {
                    format!("Delete {} saved routes and disconnect?", plan.legs.len())
                } else {
                    format!("Disconnect {} temporary links?", plan.legs.len())
                },
            );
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
    pub fn saved_index(&self, key: Token) -> Option<usize> {
        self.managed.as_ref()?.state.as_ref()?.saved_index(key)
    }
    pub fn ownership(&self, key: Token) -> &'static str {
        match (
            self.status.owned.contains(&key),
            self.saved_index(key).is_some(),
        ) {
            (true, true) => "Shoal · saved route",
            (true, false) => "Shoal · temporary",
            (false, true) => "External · saved match",
            (false, false) if self.managed.is_some() => "External · no saved route",
            _ => "External",
        }
    }
    pub fn wire_details(&mut self, ui: &mut Ui, g: &Graph, key: Token, single: bool) {
        let g = g.routing();
        let Some(w) = g.wires.iter().find(|w| w.link.key == key) else {
            return;
        };
        let Facts::Link { state, error, .. } = &w.link.record.facts else {
            return;
        };
        ui.heading(format!("Link #{}", key.id));
        let primary = single
            && !patch::midi_output(g, w.from)
            && self.destination_controls(ui, g, w.from.0, Some(w.to.0));
        if !primary {
            ui.colored_label(MINT, self.ownership(key));
        }
        if let Some(i) = self.saved_index(key)
            && let Some(s) = self.managed.as_ref().and_then(|a| a.state.as_ref())
        {
            if let Some(route) = s.doc.routes.get(i) {
                super::copyable(ui, &route.key);
            }
            if !self.status.owned.contains(&key) {
                ui.label("Delete disconnects this wire and forgets the saved rule. Forget alone leaves external wires connected.");
            }
        }
        ui.label(format!(
            "{}   ·   Serial {}",
            state.as_deref().unwrap_or("Unknown"),
            w.link.record.serial.map_or("?".into(), |s| s.to_string())
        ));
        if let Some(msg) = error {
            ui.label(msg);
        }
        if self.rack_state().is_some() {
            for (label, end, out) in [("Output", w.from, true), ("Input", w.to, false)] {
                let title = match (self.rack_name(end.0), self.rack_name(end.1)) {
                    (Some(rack), Some(port)) => format!("{rack} / {port}   #{}", end.1.id),
                    _ => patch::describe(g, end, out),
                };
                super::copyable(ui, format!("{label}   {title}"));
            }
            if !self.enabled {
                return;
            }
        } else {
            ui.label(format!("Output   {}", patch::describe(g, w.from, true)));
            ui.label(format!("Input   {}", patch::describe(g, w.to, false)));
        }
        if self.status.owned.contains(&key) {
            ui.colored_label(
                MINT,
                if self.managed.is_some() && self.saved_index(key).is_none() {
                    "Temporary · lasts until disconnected or the service stops"
                } else if self.managed.is_some() {
                    "Managed · disconnect deletes the saved route"
                } else {
                    LIFE
                },
            );
            if !single {
                ui.label("Select wires only and press Delete to disconnect the selection.");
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
                        Ok(plan) if self.managed.is_some() => {
                            let keys = plan
                                .legs
                                .iter()
                                .filter_map(|l| l.existing)
                                .collect::<Vec<_>>();
                            match self.removals(g, &keys) {
                                Ok(items) => self.disconnect(ui.ctx(), items),
                                Err(e) => self.warn(ui.ctx(), e),
                            }
                        }
                        Ok(plan) => self.queue(plan),
                        Err(reason) => self.warn(ui.ctx(), reason),
                    }
                }
            }
        } else {
            if single
                && self.enabled
                && self
                    .managed
                    .as_ref()
                    .and_then(|a| a.state.as_ref())
                    .is_some_and(|s| s.active())
            {
                match self.removals(g, &[key]) {
                    Ok(items) => {
                        let button = ui.add_enabled(
                            self.available(),
                            Button::new(if primary && self.saved_index(key).is_none() {
                                "Disconnect this wire for now"
                            } else {
                                "Disconnect external link"
                            }),
                        );
                        if self.clicked(button, "external_remove") {
                            self.disconnect(ui.ctx(), items);
                        }
                    }
                    Err(e) => {
                        ui.label(e);
                    }
                }
            }
            if primary {
                ui.small("Disconnecting a wire leaves the desktop destination unchanged. It may reconnect on the next launch.");
                return;
            }
            if let Some(a) = &self.managed
                && let Some(s) = &a.state
            {
                if self.saved_index(key).is_some() {
                    return;
                }
                ui.label("If another application removes a remembered link, Shoal pauses restoration while both endpoints remain.");
                if let Ok(plan) =
                    patch::plan(g, Pair(w.from, w.to), false, None, &self.status.owned)
                {
                    match crate::service::canvas::preview(
                        &s.doc,
                        g,
                        &plan,
                        true,
                        &self.rack_index(g),
                    ) {
                        Ok(_) if single => {
                            ui.label(format!(
                                "Save {} to {}",
                                identity(g, w.from, true),
                                identity(g, w.to, false)
                            ));
                            let r =
                                ui.add_enabled(self.available(), Button::new("Manage this route"));
                            if self.clicked(r, "manage") {
                                self.managed.as_mut().unwrap().action =
                                    Some(("manage", serde_json::to_string(&plan).unwrap(), false));
                            }
                        }
                        Err(e) => {
                            ui.label(e);
                        }
                        _ => (),
                    }
                }
            }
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
        let cover = self.ws.hit(g, (pos - self.origin).into());
        if cover.is_some_and(|t| self.ws.foreground.contains(&t.node)) {
            return vec![];
        }
        for w in &g.wires {
            let front = self.front_wire(w);
            if let Some(t) = cover
                && (!front || t.port.is_some() && (t.matches(w.from) || t.matches(w.to)))
            {
                continue;
            }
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
            if distance
                <= if cover.is_some() {
                    (2.4 * self.ws.camera.scale).max(1.)
                } else {
                    6.
                }
            {
                hits.push((distance, w.link.key, front))
            }
        }
        if hits.iter().any(|h| h.2) {
            hits.retain(|h| h.2);
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        let best = hits.first().map_or(0., |h| h.0);
        hits.into_iter()
            .take_while(|h| h.0 <= best + 1.)
            .map(|h| h.1)
            .collect()
    }
}

fn identity(g: &Graph, end: End, out: bool) -> String {
    use crate::session::{Selector, resolve::candidate};
    if let Ok((_, p)) = patch::endpoint(g, end, out)
        && let Facts::Port {
            media: Some(crate::model::Media::Midi),
            name: Some(name),
            ..
        } = &p.record.facts
    {
        return name.clone();
    }
    match patch::endpoint(g, end, out).and_then(|(c, _)| candidate(g, c)) {
        Ok(Selector::Rack { id }) => format!("Rack {id}"),
        Ok(Selector::Virtual { name, class }) => format!("{name} ({class})"),
        Ok(Selector::Hardware {
            device,
            profile,
            role,
            ..
        }) => format!("{} / {profile} / {role}", device.key().1),
        Ok(Selector::Application { id, stream, .. }) => format!("{id} / {stream}"),
        Err(reason) => reason,
    }
}
