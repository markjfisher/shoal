//! GUI subscriptions live only while their selected output is on screen.
mod tap;
use super::*;
use crate::{
    gui::{
        canvas::{BG, GOLD},
        managed::Attachment,
    },
    model::Media,
    service::ipc,
    session::{Selector, store::Interface},
};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tap::{Source, Tap};

pub(super) type Reports = Arc<Mutex<Option<(Instant, Value)>>>;
pub(super) fn watch(attachment: &Attachment) -> Reports {
    let data = Arc::new(Mutex::new(None));
    let slot = Arc::downgrade(&data);
    let msg = attachment
        .authority
        .message("studio-watch", None, None, false);
    std::thread::spawn(move || {
        let _ = ipc::exchange(msg, |v| {
            *slot.upgrade().ok_or("Closed")?.lock().unwrap() = Some((Instant::now(), v));
            Ok(())
        });
    });
    data
}

fn audio(c: &Card) -> impl Iterator<Item = &Item> {
    c.outputs.iter().filter(|p| {
        matches!(
            p.record.facts,
            Facts::Port {
                media: Some(Media::Audio),
                ..
            }
        )
    })
}
fn source(c: &Card) -> Option<Source> {
    let mut ports = audio(c).collect::<Vec<_>>();
    if ports.is_empty() || ports.len() > 64 {
        return None;
    }
    if ports.len() == 2
        && matches!(&ports[0].record.facts,Facts::Port{channel:Some(s),..} if s=="FR")
    {
        ports.reverse();
    }
    Some(Source {
        node: (c.node.key.id, c.node.record.serial?),
        ports: ports
            .iter()
            .map(|p| Some((p.key.id, p.record.serial?)))
            .collect::<Option<_>>()?,
    })
}

#[derive(Default)]
pub(super) struct Meters {
    temporary: HashSet<Token>,
    selected: HashSet<Token>,
    paused: bool,
    hold_peaks: bool,
    resolved: Option<(u64, u64)>,
    pub(super) watch: Option<Reports>,
    taps: HashMap<Token, Tap>,
    displays: HashMap<Token, Display>,
    change: Option<(String, Selector, bool)>,
}

impl Meters {
    pub(super) fn threads(&self) -> impl Iterator<Item = u32> + '_ {
        self.taps
            .values()
            .filter(|tap| Arc::weak_count(&tap.frame) > 0)
            .filter_map(|tap| tap.tid.get().copied())
    }
    pub(super) fn active_racks(&self) -> usize {
        self.displays
            .iter()
            .filter(|(k, d)| d.running && !d.unavailable && !self.taps.contains_key(k))
            .count()
    }
}

#[derive(Default)]
struct Display {
    rect: Option<Rect>,
    levels: Vec<f32>,
    held: Vec<(f32, f64)>,
    running: bool,
    stereo: bool,
    unavailable: bool,
}
impl Display {
    fn update(&mut self, levels: Vec<f32>, now: f64, hold: bool) {
        // A suspended node or gap in worker reports isn't a new channel layout.
        if !levels.is_empty() || !hold {
            if self.held.len() != levels.len() {
                self.held = vec![(0., 0.); levels.len()];
            }
            for (held, &value) in self.held.iter_mut().zip(&levels) {
                if value >= held.0 || (!hold && now >= held.1) {
                    *held = (value, now + 0.65);
                }
            }
        }
        self.levels = levels;
    }

    fn paint(&mut self, ui: &mut Ui, k: Token, rect: Rect) {
        let response = ui.interact(rect, ui.scope_id().with(("peak", k)), Sense::click());
        if response.double_clicked() {
            self.held.clear();
        }
        let db = |v: f32| {
            if v > 0. {
                format!("{:+.1}", 20. * v.log10())
            } else {
                "-inf".to_string()
            }
        };
        let mut tip = if self.levels.is_empty() {
            if self.unavailable {
                "Output level unavailable. Toggle the meter to retry."
            } else if self.running {
                "Waiting for output levels"
            } else {
                "Output idle"
            }
            .to_string()
        } else {
            "Output peaks · dBFS".to_string()
        };
        let lanes = self.levels.len().max(self.held.len());
        for i in 0..lanes {
            let lane = match lanes {
                1 => "Mono".into(),
                2 => ["L", "R"][i].into(),
                _ => format!("Channel {}", i + 1),
            };
            tip.push_str(&format!(
                "\n{lane}   {}   hold {}",
                self.levels.get(i).map_or_else(|| "—".into(), |v| db(*v)),
                self.held.get(i).map_or_else(|| "—".into(), |v| db(v.0))
            ));
        }
        response.on_hover_text(format!("{tip}\nDouble-click to clear peak hold"));
        let p = ui.painter();
        p.rect_filled(rect, rect.width() * 0.14, BG);
        let r = rect.shrink(rect.width() * 0.09);
        let count = if self.stereo { 2 } else { 1 };
        for col in 0..count {
            let peak = if count == 2 {
                self.levels.get(col).copied().unwrap_or_default()
            } else {
                self.levels.iter().copied().fold(0., f32::max)
            };
            let hold = if count == 2 {
                self.held.get(col).map_or(0., |h| h.0)
            } else {
                self.held.iter().map(|h| h.0).fold(0., f32::max)
            };
            let width = r.width() / count as f32;
            let height = r.height() / 8.;
            let held = segments(hold);
            let lit = segments(peak);
            for i in 0..8 {
                let ink = if i < lit || i + 1 == held {
                    match i {
                        0..=3 => MINT,
                        4 | 5 => GOLD,
                        6 => Color32::from_rgb(255, 140, 60),
                        _ => Color32::from_rgb(255, 73, 80),
                    }
                } else {
                    Color32::from_rgb(43, 57, 70)
                };
                let center = pos2(
                    r.left() + (col as f32 + 0.5) * width,
                    r.bottom() - (i as f32 + 0.5) * height,
                );
                p.rect_filled(
                    Rect::from_center_size(center, vec2(width * 0.83, height * 0.73)),
                    0.,
                    ink,
                );
            }
        }
    }
}

fn segments(peak: f32) -> usize {
    let level = 20. * peak.log10();
    [-48., -36., -24., -18., -12., -9., -6.]
        .iter()
        .filter(|&&db| level >= db)
        .count()
        + usize::from(peak > 1.)
}

impl Navigation {
    pub(in crate::gui) fn meter_settings(
        &mut self,
        ctx: &Context,
        g: &Graph,
        prefs: &mut Interface,
        version: (u64, u64),
    ) {
        let m = &mut self.meters;
        if let Some((id, s, on)) = m.change.take() {
            let result = Interface::load().and_then(|mut next| {
                next.meters
                    .retain(|(uuid, selector)| uuid != &id || selector != &s);
                if on {
                    next.meters.push((id, s));
                }
                next.save()?;
                *prefs = next;
                Ok(())
            });
            if let Err(e) = result {
                self.patch.warn(ctx, e);
            }
        }
        if m.hold_peaks != prefs.hold_peaks {
            m.hold_peaks = prefs.hold_peaks;
            for d in m.displays.values_mut() {
                d.held.clear();
            }
        }
        // Camera motion and peak updates do not change hardware identity.
        if m.resolved == Some(version) && m.paused == prefs.pause_meters {
            return;
        }
        m.resolved = Some(version);
        m.paused = prefs.pause_meters;
        m.selected.clear();
        m.temporary
            .retain(|k| g.cards.iter().any(|c| c.node.key == *k));
        m.selected.extend(&m.temporary);
        if !prefs.meters.is_empty()
            && !m.paused
            && let Some(state) = self.patch.rack_state()
        {
            let index = self.patch.rack_index(g);
            for (uuid, s) in &prefs.meters {
                if uuid == &state.doc.uuid
                    && let Ok(c) = index.unique(s)
                {
                    m.selected.insert(c.node.key);
                }
            }
        }
    }

    pub(super) fn meter_toggle(&mut self, ui: &mut Ui, g: &Graph, k: Token) -> bool {
        let Some(state) = self
            .patch
            .rack_state()
            .filter(|s| s.data["live_studio"].is_object())
        else {
            return false;
        };
        let Some(card) = g.cards.iter().find(|c| c.node.key == k) else {
            return false;
        };
        let rack = state.racks.as_ref().and_then(|r| r.worker(k));
        if rack.is_some_and(|w| {
            state
                .doc
                .racks
                .iter()
                .flatten()
                .any(|d| d.plan.id == w.id && !d.plan.external(true).any(|p| !d.plan.is_midi(p)))
        }) {
            return false;
        }
        if rack.is_none() && source(card).is_none() {
            return false;
        }
        if self.meters.paused {
            ui.small("Meters paused in Settings");
            return false;
        }
        let mut on = self.meters.selected.contains(&k);
        let response = ui.checkbox(&mut on, "Show level meter");
        if !response.changed() {
            return false;
        }
        self.meters.resolved = None;
        if !self.meters.temporary.remove(&k) {
            let index = self.patch.rack_index(g);
            let selector = rack
                .map(|w| Selector::Rack { id: w.id })
                .or_else(|| crate::session::resolve::candidate(g, card).ok())
                .filter(|s| index.unique(s).is_ok_and(|c| c.node.key == k));
            if let Some(s) = selector {
                self.meters.change = Some((state.doc.uuid.clone(), s, on));
            } else if on {
                self.meters.temporary.insert(k);
                self.patch.warn(
                    ui.ctx(),
                    "Meter enabled for this node only · no unique saved identity".into(),
                );
            }
        }
        ui.ctx().request_repaint();
        true
    }

    pub(in crate::gui) fn stop_meters(&mut self) {
        self.meters.taps.clear();
        self.meters.displays.retain(|k, d| {
            d.rect = None;
            d.running = false;
            d.levels.clear();
            self.meters.selected.contains(k) && !self.meters.paused
        });
        self.meters.watch = None;
    }
    pub(in crate::gui) fn prepare_meters(&mut self, ctx: &Context, g: &Graph, clip: Rect) {
        let scale = self.ws.camera.scale;
        if self.meters.paused
            || self.meters.selected.is_empty()
            || scale < 0.5
            || ctx.input(|i| i.viewport().minimized == Some(true))
        {
            self.stop_meters();
            return;
        }
        let (Some(state), Some(a)) = (self.patch.rack_state(), &self.patch.managed) else {
            self.stop_meters();
            return;
        };
        let m = &mut self.meters;
        for d in m.displays.values_mut() {
            d.rect = None;
            d.running = false;
        }
        let now = ctx.input(|i| i.time);
        let cards = self.ws.ordered(g);
        let origin = |c: &Card| {
            self.origin + Vec2::from(self.ws.camera.screen(self.ws.positions[&c.node.key]))
        };
        let mut need_watch = false;
        let mut active = false;
        for (i, c) in cards.iter().enumerate() {
            let k = c.node.key;
            if !m.selected.contains(&k)
                || state.data["virtual_devices"]["removing"]
                    .as_object()
                    .is_some_and(|items| {
                        items
                            .values()
                            .any(|v| v.as_u64().is_some() && v.as_u64() == c.node.record.serial)
                    })
            {
                continue;
            }
            let rect =
                Rect::from_min_size(origin(c) + vec2(330., 5.) * scale, vec2(20., 36.) * scale);
            if !clip.contains_rect(rect)
                || cards[i + 1..].iter().any(|o| {
                    Rect::from_min_size(
                        origin(o),
                        vec2(crate::graph::CARD_WIDTH, crate::graph::height(o)) * scale,
                    )
                    .intersects(rect)
                })
            {
                continue;
            }
            let d = m.displays.entry(k).or_default();
            d.rect = Some(rect);
            d.stereo = audio(c).count() == 2;
            d.unavailable = false;
            if !matches!(&c.node.record.facts,Facts::Node{state:Some(s),..} if s=="running") {
                d.update(vec![], now, m.hold_peaks);
                continue;
            }
            d.running = true;
            let levels = if let Some(w) = state.racks.as_ref().and_then(|r| r.worker(k)) {
                need_watch = true;
                let slot = m.watch.get_or_insert_with(|| watch(a));
                active |= Arc::weak_count(slot) > 0;
                d.unavailable = Arc::weak_count(slot) == 0;
                slot.lock().unwrap().as_ref().and_then(|(at, v)| {
                    let row = &v["racks"][w.id.to_string()];
                    let report = &row["report"];
                    if at.elapsed() > Duration::from_millis(450)
                        || v["instance"] != state.data["instance"]
                        || row["stamp"] != state.data["sequence"]
                        || report["source"] != "private-native"
                        || report["generation"].as_u64() != w.generation
                    {
                        return None;
                    }
                    report["meters"]["outputs"]
                        .as_array()?
                        .iter()
                        .map(|p| p["peak"].as_f64().map(|v| v as f32))
                        .collect()
                })
            } else if let Some(source) = source(c) {
                if m.taps.get(&k).is_none_or(|tap| tap.source != source) {
                    m.taps
                        .insert(k, Tap::new(a.authority.remote.clone(), source));
                }
                let tap = &m.taps[&k];
                if Arc::weak_count(&tap.frame) == 0 {
                    d.unavailable = true;
                    d.update(vec![], now, m.hold_peaks);
                    continue;
                }
                active = true;
                tap.frame
                    .lock()
                    .unwrap()
                    .as_ref()
                    .filter(|(at, _)| at.elapsed() < Duration::from_millis(450))
                    .map(|(_, v)| v.clone())
            } else {
                m.taps.remove(&k);
                None
            };
            if let Some(v) = &levels {
                d.stereo = v.len() == 2;
            }
            d.update(levels.unwrap_or_default(), now, m.hold_peaks);
        }
        m.displays.retain(|k, _| m.selected.contains(k));
        m.taps
            .retain(|k, _| m.displays.get(k).is_some_and(|d| d.running));
        if !need_watch {
            m.watch = None;
        }
        if active {
            ctx.request_repaint_after(Duration::from_millis(90));
        }
    }
    pub(in crate::gui) fn meter_rect(&self, k: Token) -> Option<Rect> {
        self.meters.displays.get(&k)?.rect
    }
    pub(super) fn over_meter(&self, p: Pos2) -> bool {
        self.meters
            .displays
            .values()
            .any(|d| d.rect.is_some_and(|r| r.contains(p)))
    }
    pub(in crate::gui) fn paint_meters(&mut self, ui: &mut Ui) {
        for (&k, d) in &mut self.meters.displays {
            if let Some(r) = d.rect {
                d.paint(ui, k, r);
            }
        }
    }
}

#[test]
fn overload_and_hold_are_per_output_and_expire() {
    assert_eq!([0., 0.5, 1., 1.25].map(segments), [0, 6, 7, 8]);
    let mut d = Display::default();
    d.update(vec![1.25, 0.], 1., false);
    d.update(vec![0., 0.25], 1.1, false);
    assert_eq!(d.held[0].0, 1.25);
    assert_eq!(d.held[1].0, 0.25);
    d.update(vec![0., 0.], 1.7, false);
    assert_eq!(d.held[0].0, 0.);
    assert_eq!(d.held[1].0, 0.25);
    d.update(vec![], 1.8, false);
    assert!(d.held.is_empty());
}

#[test]
fn manual_hold_survives_silence_and_idle_until_cleared() {
    let mut d = Display::default();
    d.update(vec![1.25, 0.], 1., true);
    d.update(vec![0., 0.25], 2., true);
    d.update(vec![], 60., true);
    assert_eq!(d.held[0].0, 1.25);
    assert_eq!(d.held[1].0, 0.25);
    d.held.clear();
    d.update(vec![0.1, 0.], 61., true);
    assert_eq!(d.held[0].0, 0.1);
    d.update(vec![0.05], 62., true);
    assert_eq!(d.held[0].0, 0.05);
}

#[test]
fn pause_preserves_per_session_choices_and_other_preferences() {
    let mut prefs: Interface = serde_json::from_str(r#"{"show_video_nodes":true}"#).unwrap();
    assert!(!prefs.hold_peaks && !prefs.pause_meters && prefs.meters.is_empty());
    prefs.meters.push((
        "studio-id".into(),
        Selector::Virtual {
            name: "chrome_sink".into(),
            class: "Audio/Sink".into(),
        },
    ));
    prefs.pause_meters = true;
    prefs.hold_peaks = true;
    let loaded: Interface = serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
    assert_eq!(loaded.meters, prefs.meters);
    assert!(loaded.hold_peaks && loaded.show_video_nodes && loaded.pause_meters);
}
