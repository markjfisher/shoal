//! System graph faders use rack master gain or the live desktop node volume.
use super::*;
use crate::gui::{canvas::GOLD, managed::State, racks::Worker};
use crate::{
    gui::patchbay::Patchbay,
    patch::volume::{Action, Edit, Level},
};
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
    if !r.has_audio_outputs() {
        return None;
    }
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
    native_drag: Option<(Level, f32)>,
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
    fn master(state: &State, w: &Worker, r: &Rack) -> Option<Strip> {
        let node = w.binding.as_ref()?.node;
        if !state.data["live_studio"].is_object() || w.state != "bound" || w.restart_required {
            return None;
        }
        Self::master_strip(node, state.doc.revision, r)
    }
    fn master_strip(node: Token, revision: u64, r: &Rack) -> Option<Strip> {
        r.has_audio_outputs().then_some(Strip {
            node,
            address: Address {
                rack: r.id,
                processor: r.id,
                key: Parameter::Trim,
            },
            peer: None,
            db: r.master.gain_db,
            muted: r.master.mute,
            bypass: false,
            unequal: false,
            revision,
        })
    }
    fn trims(&self, master: Strip, r: &Rack) -> Option<(Strip, Option<Strip>)> {
        let (a, b) = outputs(r)?;
        let make = |o: &Outlet| Strip {
            node: master.node,
            address: Address {
                rack: r.id,
                processor: o.port.id,
                key: Parameter::Trim,
            },
            peer: None,
            db: o.trim_db,
            muted: o.mute,
            bypass: o.bypass,
            unequal: false,
            revision: master.revision,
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
        let Some(master) = Volume::master(state, w, r) else {
            return;
        };
        ui.separator();
        ui.strong("Rack master");
        self.rack_slider(ui, w, master, None);
        if r.outputs.iter().all(|o| o.mute) {
            ui.colored_label(
                GOLD,
                "All outputs muted · unmute individual outputs in Mixer.",
            );
        }
        if !self.patch.enabled {
            ui.small("Enable editing to adjust volume.");
        } else if self.volume.drag.is_none() && w.transient.is_some() {
            ui.small("Temporary mixer adjustment active.");
        } else {
            ui.small("All audio outputs · saves on release");
        }
        ui.separator();
        if outputs(r).is_none() {
            return;
        }

        ui.horizontal(|ui| {
            ui.strong("Output trim");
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
        let (first, other) = self.volume.trims(master, r).unwrap();
        if first.peer.is_some()
            && let Some((a, Some(b))) = outputs(r)
            && (a.trim_db != b.trim_db || a.mute != b.mute)
        {
            ui.small("Different levels or mute states. The next adjustment sets both channels.");
        }
        for (i, s) in std::iter::once(first).chain(other).enumerate() {
            self.rack_slider(ui, w, s, other.map(|_| if i == 0 { "FL" } else { "FR" }));
        }
        if first.bypass || other.is_some_and(|s| s.bypass) {
            ui.small("Bypassed outputs skip trim. Check bypass in Mixer.");
        }
        ui.separator();
    }
    fn rack_slider(&mut self, ui: &mut Ui, w: &Worker, s: Strip, channel: Option<&str>) {
        let enabled = self.writable(s, w);
        let mut db = self.volume.current(s);
        ui.push_id(s.address, |ui| {
            ui.horizontal(|ui| {
                if let Some(channel) = channel {
                    ui.label(channel);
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
                    .on_hover_text("Reset to unity")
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

    // An idle or cancelled gesture drops its preview socket, restoring the
    // saved plan even if the inspector or the entire window disappears.
    pub(in crate::gui) fn flush_volume(&mut self, ctx: &Context) {
        if !ctx.input(|i| i.pointer.primary_down()) {
            self.volume.native_drag = None;
        }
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

// A single readout must never flatten a balance or guess a channel map.
fn native_control(ctx: &Context, l: &Level) -> bool {
    l.adjustable
        && (l.values.len() == 1 || (Patchbay::linked_level(ctx, l) && l.values[0] == l.values[1]))
}

fn native_db(l: &Level) -> f32 {
    20. * l.values[0].log10()
}

// Like the Inspector, submit one guarded native edit on release. Retaining
// the starting level lets the service reject intervening desktop changes.
fn native_adjustment(
    response: &Response,
    level: &Level,
    drag: &mut Option<(Level, f32)>,
) -> (f32, Option<Edit>) {
    let saved = native_db(level);
    if response
        .ctx
        .input(|i| !i.focused || i.key_pressed(Key::Escape))
    {
        *drag = None;
        return (saved, None);
    }
    let (before, percent) = if response.double_clicked() {
        (level.clone(), 100.)
    } else if response.drag_stopped() {
        let Some((before, percent)) = drag.take().filter(|(l, _)| l.token == level.token) else {
            return (saved, None);
        };
        (before, percent)
    } else {
        if response.drag_started() {
            *drag = Some((level.clone(), level.values[0].cbrt() * 100.));
        }
        if let Some(delta) = response.total_drag_delta()
            && let Some((before, percent)) = drag
            && before.token == level.token
        {
            let db = native_db(before).max(-90.) + delta.x * 0.1;
            *percent = if delta.x == 0. {
                before.values[0].cbrt() * 100.
            } else if db <= -90. {
                0.
            } else {
                (100. * 10_f32.powf(db / 60.)).min(150.)
            };
            return (60. * (*percent / 100.).log10(), None);
        }
        return (saved, None);
    };
    if percent == before.values[0].cbrt() * 100. || percent > 150. {
        return (saved, None);
    }
    let linked = before.stereo();
    (
        saved,
        Some(Edit {
            before,
            action: Action::Volume {
                index: 0,
                linked,
                percent,
            },
        }),
    )
}

#[derive(Clone, Copy)]
enum CardOutput<'a> {
    Rack(Strip),
    Desktop(&'a Level),
}

fn card_rect(origin: Pos2, scale: f32) -> Option<Rect> {
    // Keep a usable hit target at overview zoom, then scale with the header.
    if scale < 0.5 {
        return None;
    }
    let size = vec2((110. * scale).max(82.), (28. * scale).max(18.));
    Some(Rect::from_center_size(
        origin + vec2(350. * scale - size.x * 0.5, 23. * scale),
        size,
    ))
}

impl Navigation {
    pub(in crate::gui) fn clear_levels(&mut self) {
        self.volume.cards.clear();
    }
    pub(in crate::gui) fn prepare_levels(&mut self, ctx: &Context, graph: &Graph, clip: Rect) {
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
            if let Some(w) = racks.worker(c.node.key) {
                let Some(r) = state.doc.racks.iter().flatten().find(|d| d.plan.id == w.id) else {
                    continue;
                };
                let Some(_) = Volume::master(state, w, &r.plan) else {
                    continue;
                };
            } else if !state
                .volumes
                .get(&c.node.key)
                .is_some_and(|l| native_control(ctx, l))
            {
                continue;
            }
            let mut rect = card_rect(origin(c), scale).unwrap();
            if self.meter_rect(c.node.key).is_some() {
                rect = rect.translate(vec2(-26. * scale, 0.));
            }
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
            let rack = state.racks.as_ref().and_then(|rs| rs.worker(node));
            let mut strips_muted = false;
            let (output, enabled, muted) = if let Some(w) = rack {
                let Some(def) = state.doc.racks.iter().flatten().find(|d| d.plan.id == w.id) else {
                    continue;
                };
                let Some(s) = Volume::master(&state, w, &def.plan) else {
                    continue;
                };
                strips_muted = def.plan.outputs.iter().all(|o| o.mute);
                (
                    CardOutput::Rack(s),
                    self.writable(s, w) && self.idle(),
                    Some(s.muted),
                )
            } else {
                let Some(l) = state.volumes.get(&node) else {
                    continue;
                };
                (
                    CardOutput::Desktop(l),
                    self.patch.available()
                        && self.idle()
                        && state.active()
                        && self.volume.drag.is_none(),
                    l.mute,
                )
            };
            let mute = rect.with_min_x(rect.right() - rect.height() * 1.3);
            let level = if muted.is_some() {
                rect.with_max_x(mute.left() - rect.height() * 0.12)
            } else {
                rect
            };
            let id = ui.scope_id().with(("rack-volume", node));
            let response = ui.interact(
                level,
                id,
                if enabled {
                    Sense::click_and_drag()
                } else {
                    Sense::hover()
                },
            );
            let db = match output {
                CardOutput::Rack(s) => {
                    if enabled
                        && let Some((db, commit)) =
                            card_adjustment(&response, s.db, self.volume.current(s))
                    {
                        self.volume.set(s, db, commit);
                    }
                    self.volume.current(s)
                }
                CardOutput::Desktop(l) => {
                    if enabled {
                        let (db, edit) =
                            native_adjustment(&response, l, &mut self.volume.native_drag);
                        if let Some(edit) = edit {
                            self.patch.submit_level(edit);
                        }
                        db
                    } else {
                        native_db(l)
                    }
                }
            };
            if enabled {
                response.on_hover_cursor(CursorIcon::ResizeHorizontal).on_hover_text(
                    match output {
                        CardOutput::Desktop(_) => "Drag horizontally to change desktop volume on release. Double-click to reset to 100% (0.0 dB).",
                        CardOutput::Rack(_) => "Drag horizontally to adjust rack master gain for all audio outputs. Double-click to reset to 0.0 dB.",
                    });
            }
            let font = FontId::proportional((rect.height() * 0.5).max(10.));
            let p = ui.painter();
            p.rect_filled(level, rect.height() / 7., super::super::canvas::BG);
            p.text(
                level.center(),
                Align2::CENTER_CENTER,
                if db.is_finite() {
                    format!("{db:+.1} dB")
                } else {
                    "Silence".into()
                },
                font.clone(),
                if db > 0. { GOLD } else { MINT },
            );
            let Some(muted) = muted else { continue };
            let can_mute = enabled
                && self.volume.drag.is_none()
                && !matches!(output, CardOutput::Desktop(l) if !l.mutable);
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
                match output {
                    CardOutput::Rack(s) => self.mute(s),
                    CardOutput::Desktop(l) => self.patch.submit_level(Edit {
                        before: l.clone(),
                        action: Action::Mute(!muted),
                    }),
                }
            }
            let ink = if muted {
                Color32::LIGHT_RED
            } else if strips_muted {
                GOLD
            } else {
                TEXT
            };
            button.on_hover_text(if strips_muted {
                "Rack master · all individual outputs are muted in Mixer"
            } else if rack.is_some() {
                if muted {
                    "Unmute rack master · keep individual output mutes"
                } else {
                    "Mute rack master · all audio outputs"
                }
            } else if muted {
                "Unmute"
            } else {
                "Mute"
            });
            p.rect_filled(
                mute,
                rect.height() / 7.,
                if muted {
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
fn card_master_is_independent_of_channel_count_and_linkage() {
    use shoal::dsp::{Id as Key, Port};
    let node = crate::model::Inventory::new(1).announce(42);
    let mut r = Rack {
        id: Key(1),
        master: Default::default(),
        midi: None,
        inputs: vec![],
        returns: Some(vec![]),
        stages: vec![],
        outputs: vec![],
    };
    assert!(Volume::master_strip(node, 2, &r).is_none());
    r.master.gain_db = -7.;
    for (i, channel) in ["FL", "FR", "FL", "FR"].into_iter().enumerate() {
        let mut o = Outlet::muted(Port {
            id: Key(i as u128 + 2),
            label: channel.into(),
            channel: Some(channel.into()),
        });
        o.trim_db = i as f32;
        o.mute = i % 2 == 0;
        o.bypass = true;
        r.outputs.push(o);
        let s = Volume::master_strip(node, 2, &r).unwrap();
        assert_eq!(s.db, -7.);
        assert!(!s.muted && !s.bypass && s.peer.is_none());
        assert_eq!(s.address.processor, r.id);
        let cmd: serde_json::Value =
            serde_json::from_str(&s.command(Value::Switch(true), None)).unwrap();
        assert_eq!(cmd["address"]["key"], "mute");
        assert_eq!(cmd["address"]["processor"], cmd["address"]["rack"]);
    }
}

#[test]
fn card_drag_tracks_total_motion_and_keeps_the_preview_on_release() {
    let ctx = Context::default();
    let mut db = -8.;
    let mut released = 0;
    let mut frame = |x, pressed: Option<bool>| {
        let pos = pos2(card_rect(Pos2::ZERO, 1.).unwrap().left() + x - 176., 24.);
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

#[test]
fn desktop_card_respects_balance_and_commits_only_on_release_or_reset() {
    let token = crate::model::Inventory::new(1).announce(42);
    let mut level: Level = serde_json::from_value(serde_json::json!({
        "token":token,"values":[0.018962,0.018962],"channels":[3,4],"scalar":false,
        "mute":true,"adjustable":true,"mutable":true
    }))
    .unwrap();
    let ctx = Context::default();
    assert!((native_db(&level) + 34.44).abs() < 0.01);
    assert!(native_control(&ctx, &level));
    level.values[1] = 1.;
    assert!(!native_control(&ctx, &level));
    level.values[1] = level.values[0];
    let key = Id::unique(("volume-link", token));
    ctx.data_mut(|d| d.insert_temp(key, false));
    assert!(!native_control(&ctx, &level));
    ctx.data_mut(|d| d.insert_temp(key, true));
    let mut drag = None;
    let mut frame = |x, pressed: Option<bool>, current: &Level| {
        let pos = pos2(card_rect(Pos2::ZERO, 1.).unwrap().left() + x - 176., 24.);
        let mut events = vec![Event::PointerMoved(pos)];
        if let Some(pressed) = pressed {
            events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        let mut result = None;
        let mut out = ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                let response = ui.interact(
                    card_rect(Pos2::ZERO, 1.).unwrap(),
                    ui.scope_id().with(token),
                    Sense::click_and_drag(),
                );
                result = native_adjustment(&response, current, &mut drag).1;
            },
        );
        out.textures_delta.clear();
        result
    };
    assert!(frame(190., None, &level).is_none());
    assert!(frame(190., Some(true), &level).is_none());
    assert!(frame(230., None, &level).is_none());
    let mut external = level.clone();
    external.values.fill(0.125);
    let edit = frame(230., Some(false), &external).unwrap();
    assert_eq!(edit.before, level);
    let Action::Volume {
        index: 0,
        linked: true,
        percent,
    } = edit.action
    else {
        panic!()
    };
    assert!((60. * (percent / 100.).log10() + 30.44).abs() < 0.01);
    assert!(frame(230., Some(true), &external).is_none());
    assert!(frame(230., Some(false), &external).is_none());
    assert!(frame(230., Some(true), &external).is_none());
    let reset = frame(230., Some(false), &external).unwrap();
    assert_eq!(reset.before, external);
    assert!(matches!(
        reset.action,
        Action::Volume {
            linked: true,
            percent: 100.,
            ..
        }
    ));
}

#[test]
fn card_controls_scale_with_header_and_leave_room_for_meter() {
    let base = card_rect(Pos2::ZERO, 1.).unwrap();
    for scale in [0.5, 1., 2., 4.] {
        let rect = card_rect(Pos2::ZERO, scale).unwrap();
        assert!(rect.right() < crate::graph::CARD_WIDTH * scale);
        assert!(rect.left() - 26. * scale > 24. * scale);
        if scale >= 1. {
            assert_eq!(rect.size(), base.size() * scale);
        }
    }
    assert!(card_rect(Pos2::ZERO, 0.49).is_none());
}
