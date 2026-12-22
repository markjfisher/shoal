//! The rack fader edits the actual output strips. No additional DSP stage.
use super::*;
use crate::gui::{canvas::GOLD, managed::State, racks::Worker};
use shoal::dsp::{Address, Id as RackId, Key as Parameter, Outlet, Rack, Value};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq)]
struct Strip {
    node: Token,
    address: Address,
    peer: Option<Address>,
    db: f32,
    muted: bool,
    bypass: bool,
    unequal: bool,
    revision: u64,
}
impl Strip {
    fn command(self, value: Value, continuation: Option<&str>) -> String {
        let target = |a: Address| Address {
            key: if matches!(value, Value::Switch(_)) {
                Parameter::Mute
            } else {
                Parameter::Trim
            },
            ..a
        };
        serde_json::json!({"address":target(self.address),"peer":self.peer.map(target),"values":[value],"continuation":continuation}).to_string()
    }
}

fn outputs(r: &Rack) -> Option<(&Outlet, Option<&Outlet>)> {
    match r.outputs.as_slice() {
        [one] => Some((one, None)),
        [a, b] => match (a.port.channel.as_deref(), b.port.channel.as_deref()) {
            (Some("FL"), Some("FR")) => Some((a, Some(b))),
            (Some("FR"), Some("FL")) => Some((b, Some(a))),
            _ => None,
        },
        _ => None,
    }
}

struct Fader {
    strip: Strip,
    db: f32,
    released: bool,
    // At most one request in flight. Wait for both its reply and the
    // matching watch snapshot before extending the preview.
    flight: Option<(u64, String)>,
    preview: Option<(String, f32)>,
    seen: bool,
}

#[derive(Default)]
pub(super) struct Volume {
    links: HashMap<RackId, bool>,
    drag: Option<Fader>,
    finishing: bool,
    ignore_until_release: bool,
    pub(super) cards: Vec<(Token, Rect)>,
}

impl Volume {
    fn linked(&self, rack: RackId, a: &Outlet, b: &Outlet) -> bool {
        self.links
            .get(&rack)
            .copied()
            .unwrap_or(a.trim_db == b.trim_db && a.mute == b.mute)
    }
    fn current(&self, s: Strip) -> f32 {
        self.drag
            .as_ref()
            .filter(|d| d.strip == s)
            .map_or(s.db, |d| d.db)
    }
    fn set(&mut self, s: Strip, db: f32, released: bool) {
        let d = self.drag.get_or_insert(Fader {
            strip: s,
            db: s.db,
            released: false,
            flight: None,
            preview: None,
            seen: true,
        });
        if d.strip == s && !d.released {
            d.db = db.clamp(-90., 24.);
            d.released = released;
            d.seen = true;
        }
    }
    fn strips(&self, state: &State, w: &Worker, r: &Rack) -> Option<(Strip, Option<Strip>)> {
        let node = w.binding.as_ref()?.node;
        if !state.data["live_studio"].is_object() || w.state != "bound" || w.restart_required {
            return None;
        }
        let (a, b) = outputs(r)?;
        let make = |o: &Outlet| Strip {
            node,
            address: Address {
                rack: w.id,
                processor: o.port.id,
                key: Parameter::Trim,
            },
            peer: None,
            db: o.trim_db,
            muted: o.mute,
            bypass: o.bypass,
            unequal: false,
            revision: state.doc.revision,
        };
        let mut left = make(a);
        if let Some(b) = b {
            let right = make(b);
            if !self.linked(r.id, a, b) {
                return Some((left, Some(right)));
            }
            left.peer = Some(right.address);
            left.unequal = left.db != right.db;
            left.muted &= right.muted;
            left.bypass |= right.bypass;
        }
        Some((left, None))
    }
}

impl Navigation {
    fn writable(&self, s: Strip, w: &Worker) -> bool {
        if self.volume.ignore_until_release {
            return false;
        }
        if let Some(d) = &self.volume.drag {
            return self.patch.enabled && d.strip == s && !d.released;
        }
        self.patch.available()
            && w.transient.is_none()
            && self.patch.managed.as_ref().is_some_and(|a| {
                a.hold.is_none()
                    && a.action.is_none()
                    && a.state.as_ref().is_some_and(|st| st.active())
            })
    }

    fn mute(&mut self, s: Strip) {
        self.patch.managed.as_mut().unwrap().action = Some((
            "rack-commit",
            s.command(Value::Switch(!s.muted), None),
            false,
        ));
    }

    pub(super) fn level_inspector(&mut self, ui: &mut Ui, state: &State, w: &Worker, r: &Rack) {
        if self.volume.strips(state, w, r).is_none() {
            return;
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.strong("Output volume");
            if let Some((a, Some(b))) = outputs(r) {
                let mut linked = self.volume.linked(r.id, a, b);
                if ui
                    .add_enabled(
                        self.volume.drag.is_none(),
                        Checkbox::new(&mut linked, "Link FL and FR"),
                    )
                    .changed()
                {
                    self.volume.links.insert(r.id, linked);
                }
            }
        });
        let (first, other) = self.volume.strips(state, w, r).unwrap();
        if first.peer.is_some()
            && let Some((a, Some(b))) = outputs(r)
            && (a.trim_db != b.trim_db || a.mute != b.mute)
        {
            ui.small("Different levels or mute states. The next adjustment sets both channels.");
        }
        for (i, s) in std::iter::once(first).chain(other).enumerate() {
            let enabled = self.writable(s, w);
            let mut db = self.volume.current(s);
            ui.push_id(s.address, |ui| {
                ui.horizontal(|ui| {
                    if other.is_some() {
                        ui.label(if i == 0 { "FL" } else { "FR" });
                    }
                    ui.spacing_mut().slider_width = (ui.available_width() - 178.).max(50.);
                    let slider = ui.add_enabled(
                        enabled && !s.bypass,
                        Slider::new(&mut db, -90.0..=24.0)
                            .step_by(0.1)
                            .clamping(SliderClamping::Edits)
                            .show_value(false),
                    );
                    if slider.changed() || slider.drag_stopped() {
                        self.volume.set(s, db, !slider.dragged());
                    } else if slider.dragged()
                        && let Some(d) = &mut self.volume.drag
                    {
                        d.seen = true;
                    }
                    ui.colored_label(if db > 0. { GOLD } else { TEXT }, format!("{db:+.1} dB"));
                    let idle = enabled && self.volume.drag.is_none();
                    if ui
                        .add_enabled(idle && !s.bypass, Button::new("0 dB"))
                        .on_hover_text("Reset output trim to unity")
                        .clicked()
                    {
                        self.volume.set(s, 0., true)
                    }
                    if ui
                        .add_enabled(
                            idle,
                            Button::new(if s.muted { "Unmute" } else { "Mute" }).selected(s.muted),
                        )
                        .clicked()
                    {
                        self.mute(s)
                    }
                });
            });
        }
        if first.bypass || other.is_some_and(|s| s.bypass) {
            ui.small("Bypassed outputs skip trim. Check bypass in Mixer.");
        } else if !self.patch.enabled {
            ui.small("Enable editing to adjust volume.");
        } else if self.volume.drag.is_none() && w.transient.is_some() {
            ui.small("Temporary mixer adjustment active.");
        } else {
            ui.small("Output trim · saves on release");
        }
        ui.separator();
    }

    // An idle or cancelled gesture drops its preview socket, restoring the
    // saved plan even if the inspector or the entire window disappears.
    pub(in crate::gui) fn flush_volume(&mut self, ctx: &Context) {
        self.volume.ignore_until_release &= ctx.input(|i| i.pointer.primary_down());
        if self.volume.finishing && !self.patch.status.pending {
            if let Some(a) = &mut self.patch.managed {
                a.hold = None;
            }
            self.volume.finishing = false;
        }
        let Some(mut d) = self.volume.drag.take() else {
            return;
        };
        let Some(a) = &mut self.patch.managed else {
            return;
        };
        if !d.released && ctx.input(|i| !i.focused || i.key_pressed(Key::Escape)) {
            self.volume.ignore_until_release = true;
            self.volume.finishing = d.flight.is_some();
            a.hold = None;
            self.patch.warn(ctx, "Volume adjustment cancelled".into());
            return;
        }
        let Some(state) = &a.state else {
            self.volume.finishing = d.flight.is_some();
            a.hold = None;
            return;
        };
        if let Some((op, ticket)) = &d.flight {
            if self.patch.status.pending {
                self.volume.drag = Some(d);
                return;
            }
            if self.patch.status.id != *op
                || self.patch.status.failed
                || self.patch.status.unknown
                || !a.hold.as_ref().is_some_and(|h| h.0 == *ticket)
            {
                self.volume.ignore_until_release = ctx.input(|i| i.pointer.primary_down());
                a.hold = None;
                return;
            }
            d.flight = None;
        }
        let w = state.racks.as_ref().and_then(|r| r.worker(d.strip.node));
        let cancelled = !self.patch.enabled
            || !state.active()
            || self.mixer.is_some()
            || w.is_none_or(|w| w.id != d.strip.address.rack)
            || state.doc.revision != d.strip.revision
            || a.action.is_some()
            || (!d.released && !d.seen);
        if cancelled {
            self.volume.ignore_until_release = ctx.input(|i| i.pointer.primary_down());
            a.hold = None;
            self.patch.warn(ctx, "Volume adjustment cancelled".into());
            return;
        }
        d.seen = false;
        let held = a.hold.as_ref().map(|h| h.0.as_str());
        let transient = w.unwrap().transient.as_ref();
        if held == Some(state.token().as_str()) {
            // The reply arrived before the new snapshot.
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
            self.volume.drag = Some(d);
            return;
        }
        if transient.map(|t| t.ticket.as_str()) != held
            || held != d.preview.as_ref().map(|v| v.0.as_str())
        {
            self.volume.ignore_until_release = ctx.input(|i| i.pointer.primary_down());
            a.hold = None;
            self.patch
                .warn(ctx, "Output changed · review current levels".into());
            return;
        }
        if d.released && d.preview.is_none() && !d.strip.unequal && d.db == d.strip.db {
            return;
        }
        if !d.released
            && (d.preview.as_ref().map_or(d.strip.db, |v| v.1) == d.db || self.patch.status.pending)
        {
            self.volume.drag = Some(d);
            return;
        }
        let command = d.strip.command(Value::Number(d.db), held);
        if d.released {
            self.volume.finishing = held.is_some();
            a.action = Some(("rack-commit", command, false));
        } else {
            let ticket = state.token();
            d.flight = Some((self.patch.sequence + 1, ticket.clone()));
            d.preview = Some((ticket, d.db));
            a.action = Some(("rack-adjust", command, false));
            self.volume.drag = Some(d);
        }
    }
}

fn card_adjustment(response: &Response, saved: f32, current: f32) -> Option<(f32, bool)> {
    if response.double_clicked() {
        Some((0., true))
    } else if response.drag_stopped() {
        Some((current, true))
    } else {
        response
            .total_drag_delta()
            .map(|delta| (saved + delta.x * 0.1, false))
    }
}

fn card_rect(origin: Pos2, scale: f32) -> Option<Rect> {
    // Keep the title and the live status readable at normal overview zoom.
    if scale < 0.5 {
        return None;
    }
    let size = vec2(
        (126. * scale).clamp(86., 150.),
        (28. * scale).clamp(18., 32.),
    );
    Some(Rect::from_center_size(
        origin + vec2(204., 23.) * scale,
        size,
    ))
}

impl Navigation {
    pub(in crate::gui) fn clear_levels(&mut self) {
        self.volume.cards.clear();
    }
    pub(in crate::gui) fn prepare_levels(&mut self, graph: &Graph, clip: Rect) {
        self.volume.cards.clear();
        let Some(state) = self.patch.rack_state() else {
            return;
        };
        let racks = state.racks.as_ref().unwrap();
        let scale = self.ws.camera.scale;
        if scale < 0.5 || !state.data["live_studio"].is_object() {
            return;
        }
        let ordered = self.ws.ordered(graph);
        let origin = |c: &Card| {
            self.origin + Vec2::from(self.ws.camera.screen(self.ws.positions[&c.node.key]))
        };
        for (i, c) in ordered.iter().enumerate() {
            let Some(w) = racks.worker(c.node.key) else {
                continue;
            };
            let Some(r) = state.doc.racks.iter().flatten().find(|d| d.plan.id == w.id) else {
                continue;
            };
            let Some((_, None)) = self.volume.strips(state, w, &r.plan) else {
                continue;
            };
            let rect = card_rect(origin(c), scale).unwrap();
            if clip.contains_rect(rect)
                && !ordered[i + 1..].iter().any(|other| {
                    Rect::from_min_size(
                        origin(other),
                        vec2(crate::graph::CARD_WIDTH, crate::graph::height(other)) * scale,
                    )
                    .intersects(rect)
                })
            {
                self.volume.cards.push((c.node.key, rect))
            }
        }
    }
    pub(in crate::gui) fn level_rect(&self, node: Token) -> Option<Rect> {
        self.volume
            .cards
            .iter()
            .find(|(n, _)| *n == node)
            .map(|(_, rect)| *rect)
    }
    pub(in crate::gui) fn card_levels(&mut self, ui: &mut Ui) {
        if self.volume.cards.is_empty() {
            return;
        }
        let Some(state) = self.patch.managed.as_ref().and_then(|a| a.state.clone()) else {
            return;
        };
        for i in 0..self.volume.cards.len() {
            let (node, rect) = self.volume.cards[i];
            let Some(w) = state.racks.as_ref().and_then(|rs| rs.worker(node)) else {
                continue;
            };
            let Some(def) = state.doc.racks.iter().flatten().find(|d| d.plan.id == w.id) else {
                continue;
            };
            let Some((s, None)) = self.volume.strips(&state, w, &def.plan) else {
                continue;
            };
            let enabled = self.writable(s, w) && self.idle();
            let mute = rect.with_min_x(rect.right() - rect.height() * 1.3);
            let level = rect.with_max_x(mute.left() - 3.);
            let id = ui.scope_id().with(("rack-volume", node));
            let response = ui.interact(
                level,
                id,
                if enabled && !s.bypass {
                    Sense::click_and_drag()
                } else {
                    Sense::hover()
                },
            );
            if enabled && !s.bypass {
                if let Some((db, commit)) = card_adjustment(&response, s.db, self.volume.current(s))
                {
                    self.volume.set(s, db, commit);
                }
                response
                    .on_hover_cursor(CursorIcon::ResizeHorizontal)
                    .on_hover_text(
                        "Drag horizontally to adjust output trim. Double-click to reset to 0.0 dB.",
                    );
            }
            let can_mute = enabled && self.volume.drag.is_none();
            let button = ui.interact(
                mute,
                id.with("mute"),
                if can_mute {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            if can_mute && button.clicked() {
                self.mute(s);
            }
            let ink = if s.muted { Color32::LIGHT_RED } else { TEXT };
            button.on_hover_text(if s.muted {
                "Unmute outputs"
            } else {
                "Mute outputs"
            });
            let db = self.volume.current(s);
            let font = FontId::proportional((rect.height() * 0.54).clamp(10., 14.));
            let p = ui.painter();
            p.rect_filled(level, 4, super::super::canvas::BG);
            p.text(
                level.center(),
                Align2::CENTER_CENTER,
                format!("{db:+.1} dB"),
                font.clone(),
                if db > 0. { GOLD } else { MINT },
            );
            p.rect_filled(
                mute,
                4,
                if s.muted {
                    Color32::from_rgb(100, 42, 46)
                } else {
                    Color32::from_rgb(45, 61, 78)
                },
            );
            p.text(mute.center(), Align2::CENTER_CENTER, "M", font, ink);
        }
    }
}

#[test]
fn card_drag_tracks_total_motion_and_keeps_the_preview_on_release() {
    let ctx = Context::default();
    let mut db = -8.;
    let mut released = 0;
    let mut frame = |x, pressed: Option<bool>| {
        let pos = pos2(x, 24.);
        let mut events = vec![Event::PointerMoved(pos)];
        if let Some(pressed) = pressed {
            events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        let mut output = ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                let rect = card_rect(Pos2::ZERO, 1.).unwrap();
                let response =
                    ui.interact(rect, ui.scope_id().with("volume"), Sense::click_and_drag());
                if let Some((level, commit)) = card_adjustment(&response, -8., db) {
                    db = level;
                    released += usize::from(commit);
                }
            },
        );
        output.textures_delta.clear();
        (db, released)
    };
    frame(180., None);
    frame(180., Some(true));
    assert_eq!(frame(200., None), (-6., 0));
    assert_eq!(frame(220., None), (-4., 0));
    assert_eq!(frame(220., Some(false)), (-4., 1));
    assert_eq!(frame(230., None), (-4., 1));
    frame(230., Some(true));
    assert_eq!(frame(230., Some(false)), (-4., 1));
    frame(230., Some(true));
    assert_eq!(frame(230., Some(false)), (0., 2));
    assert_eq!(frame(230., None), (0., 2));
}
