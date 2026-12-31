//! Session-local placement for declarations without observed node tokens.
use super::*;
use crate::gui::canvas::{GOLD, channel_color};
use crate::{
    graph::{CARD_WIDTH, height},
    session::{Selector, Session},
};
use shoal::dsp::Id;
use std::collections::HashMap;
#[derive(Default)]
pub(in crate::gui) struct Definitions {
    slots: HashMap<Id, Slot>,
    drag: Option<(Id, Pos2, Pos2)>,
    moved: std::cell::Cell<Option<Id>>,
}
struct Slot {
    at: Pos2,
    size: Vec2,
    bound: Option<Token>,
}
impl Definitions {
    pub(in crate::gui) fn capture(&self, doc: &mut Session) -> Result<(), String> {
        if let Some(id) = self.moved.take()
            && let Some(slot) = self.slots.get(&id)
        {
            let selector = Selector::Rack { id };
            let position = Some(slot.at.into());
            if let Some(n) = doc.nodes.iter_mut().find(|n| n.selector == selector) {
                n.position = position
            } else {
                return Err("Rack disappeared before layout capture".into());
            }
        }
        Ok(())
    }
}
// Work in graph coordinates so zoom changes the visible bounds, not the
// clearance between cards. Keep the header accessible even on a tiny canvas.
fn place(view: Rect, center: Pos2, size: Vec2, occupied: &[Rect]) -> Pos2 {
    let room = (view.size() - size).max(Vec2::ZERO);
    let bounds = Rect::from_min_size(view.min, room);
    let preferred = bounds.clamp(center - size * 0.5);
    let clear = |at| {
        !occupied
            .iter()
            .any(|other| Rect::from_min_size(at, size).expand(16.).intersects(*other))
    };
    if clear(preferred) {
        return preferred;
    }
    // Bounded search around the click. If the view is full, overlap here
    // and raise the new card rather than pushing it outside the viewport.
    let mut best = preferred;
    let mut distance = f32::INFINITY;
    for y in -10..=10 {
        for x in -6..=6 {
            let at = bounds.clamp(preferred + vec2(size.x * x as f32 / 3., size.y * y as f32 / 3.));
            let d = at.distance_sq(preferred);
            if d < distance && clear(at) {
                best = at;
                distance = d;
            }
        }
    }
    best
}

impl Navigation {
    fn place_created(
        &mut self,
        g: &Graph,
        anchor: Option<Pos2>,
        rack: Option<Id>,
        node: Option<Token>,
        size: Vec2,
    ) {
        let camera = self.ws.camera;
        let view = Rect::from_min_max(
            camera.world([0., 0.]).into(),
            camera.world(self.size).into(),
        );
        let center = anchor
            .map(|p| Pos2::from(camera.world((p - self.origin).into())))
            .unwrap_or(view.center());
        let cards = g.cards.iter().filter_map(|c| {
            let k = c.node.key;
            if Some(k) == node {
                return None;
            }
            Some(Rect::from_min_size(
                (*self.ws.positions.get(&k)?).into(),
                vec2(CARD_WIDTH, height(c)),
            ))
        });
        let stopped = self
            .defs
            .slots
            .iter()
            .filter(|(id, s)| Some(**id) != rack && s.bound.is_none())
            .map(|(_, s)| Rect::from_min_size(s.at, s.size));
        let occupied = cards
            .chain(stopped)
            .filter(|r| r.expand(16.).intersects(view))
            .collect::<Vec<_>>();
        let at = place(view, center, size, &occupied);
        if let Some(id) = rack {
            self.defs.slots.get_mut(&id).unwrap().at = at;
            self.defs.moved.set(Some(id));
        }
        if let Some(k) = node {
            self.ws.positions.insert(k, at.into());
            self.ws.raise(k);
        }
        self.ws.edit += 1;
    }

    pub(super) fn fit_all(&mut self, g: &Graph) {
        self.ws.fit(g, self.size);
        let mut rect = Rect::NOTHING;
        for slot in self.defs.slots.values().filter(|s| s.bound.is_none()) {
            rect.extend_with(slot.at);
            rect.extend_with(slot.at + slot.size)
        }
        if !rect.is_positive() {
            return;
        }
        for b in &g.cards {
            let Some(&pos) = self.ws.positions.get(&b.node.key) else {
                continue;
            };
            let at = Pos2::from(pos);
            rect.extend_with(at);
            rect.extend_with(at + vec2(CARD_WIDTH, height(b)))
        }
        let size = Vec2::from(self.size);
        let scale = (size.x / rect.width()).min(size.y / rect.height()).min(2.2);
        self.ws.camera.scale = scale;
        self.ws.camera.offset = (size * 0.5 - rect.center().to_vec2() * scale).into();
    }
    pub(in crate::gui) fn declarations(&mut self, g: &Graph) {
        let Some(state) = self.patch.rack_state() else {
            return;
        };
        let device = self.devices.audio.arrival(g, state);
        let mut bottom = 0f32;
        for card in &g.cards {
            if let Some(&pos) = self.ws.positions.get(&card.node.key) {
                bottom = bottom.max(pos[1] + height(card))
            }
        }
        let slots = &mut self.defs.slots;
        let n = slots.len();
        let defs = state.doc.racks.as_deref().unwrap();
        slots.retain(|id, _| defs.iter().any(|d| d.plan.id == *id));
        let mut changed = false;
        for (i, (w, d)) in state
            .racks
            .as_ref()
            .unwrap()
            .workers
            .iter()
            .zip(defs)
            .enumerate()
        {
            let bound = w
                .binding
                .as_ref()
                .map(|b| b.node)
                .filter(|k| self.ws.positions.contains_key(k));
            let size = vec2(
                CARD_WIDTH,
                78. + 24.
                    * d.plan
                        .external(false)
                        .count()
                        .max(d.plan.external(true).count()) as f32,
            );
            let slot = slots.entry(w.id).or_insert_with(|| {
                let saved = state
                    .doc
                    .nodes
                    .iter()
                    .find(|n| n.selector == Selector::Rack { id: w.id })
                    .and_then(|n| n.position);
                Slot {
                    at: saved.map_or(
                        pos2(i as f32 * (CARD_WIDTH + 40.), bottom + 42.),
                        Into::into,
                    ),
                    bound,
                    size,
                }
            });
            slot.size = size;
            if let Some(k) = bound {
                if slot.bound != bound {
                    self.ws.positions.insert(k, slot.at.into());
                    // Keep logical rack focus. A replacement token is never selected implicitly.
                } else {
                    slot.at = self.ws.positions[&k].into()
                }
            }
            changed |= slot.bound != bound;
            slot.bound = bound;
        }
        if changed {
            self.defs.drag = None
        }
        let refit = slots.len() != n && !self.manual_camera;
        if let Some((id, anchor)) = self.patch.created
            && let Some(slot) = slots.get(&id)
        {
            let (node, size) = (slot.bound, slot.size);
            self.patch.created = None;
            if anchor.is_none() {
                self.rack_list = false;
                self.rack_detail = Some(id);
            }
            self.place_created(g, anchor, Some(id), node, size);
        } else if refit {
            self.fit_all(g);
        }
        if let Some((key, anchor)) = device {
            // Reserve space for stereo playback and monitor ports even
            // when the node arrives one graph update ahead of its ports.
            self.place_created(
                g,
                anchor,
                None,
                Some(key),
                vec2(CARD_WIDTH, 60. + 2. * crate::graph::ROW_STEP),
            );
            if anchor.is_some() && self.devices.audio.showing_list() {
                self.devices.close();
            }
        }
    }
    pub(in crate::gui) fn definition_input(&mut self, ui: &Ui, clip: Rect) -> bool {
        if self.menu.is_some() || self.patch.busy() {
            self.defs.drag = None;
            return true;
        }
        let mouse = ui.input(|i| i.pointer.clone());
        let Some(pos) = mouse.interact_pos() else {
            self.defs.drag = None;
            return false;
        };
        let s = self.ws.camera.scale;
        if let Some((id, start, at)) = self.defs.drag {
            if let Some(slot) = self.defs.slots.get_mut(&id) {
                slot.at = at + (pos - start) / s;
                if !mouse.primary_down() {
                    self.defs.drag = None;
                    if slot.at != at {
                        self.ws.edit += 1;
                        self.defs.moved.set(Some(id));
                    }
                    if mouse.button_double_clicked(PointerButton::Primary) {
                        self.enter_rack(ui.ctx(), id)
                    }
                }
            } else {
                self.defs.drag = None
            }
            return true;
        }
        if !clip.contains(pos)
            || mouse.middle_down()
            || ui.input(|i| i.smooth_scroll_delta != Vec2::ZERO)
        {
            return false;
        }
        let world = Pos2::from(self.ws.camera.world((pos - self.origin).into()));
        let Some((&id, slot)) = self.defs.slots.iter().find(|(_, b)| {
            b.bound.is_none() && Rect::from_min_size(b.at, b.size).expand(9.).contains(world)
        }) else {
            return false;
        };
        let at = slot.at;
        self.cancel_press();
        self.hover = None;
        self.patch.hovered = None;
        if mouse.button_clicked(PointerButton::Secondary) {
            self.declaration_menu(pos, id);
        } else if mouse.primary_pressed() {
            self.clear();
            self.search = false;
            self.rack_detail = Some(id);
            self.defs.drag = Some((id, pos, at));
        }
        true
    }
    pub(in crate::gui) fn paint_definitions(&mut self, ui: &mut Ui, clip: Rect, live: bool) {
        let Some(state) = self.patch.managed.as_ref().and_then(|a| a.state.clone()) else {
            return;
        };
        let Some(racks) = &state.racks else { return };
        let s = self.ws.camera.scale;
        let p = ui.painter_at(clip);
        for (i, (w, d)) in racks
            .workers
            .iter()
            .zip(state.doc.racks.iter().flatten())
            .enumerate()
        {
            let Some(slot) = self.defs.slots.get(&w.id).filter(|b| b.bound.is_none()) else {
                continue;
            };
            let rect = Rect::from_min_size(
                self.origin + Vec2::from(self.ws.camera.screen(slot.at.into())),
                slot.size * s,
            );
            let color = if Some(w.id) == self.rack_detail {
                MINT
            } else {
                DIM
            };
            p.rect_filled(rect, 7, PANEL);
            p.extend(Shape::dashed_line(
                &[
                    rect.left_top(),
                    rect.right_top(),
                    rect.right_bottom(),
                    rect.left_bottom(),
                    rect.left_top(),
                ],
                Stroke::new(1.6, color),
                7.,
                4.,
            ));
            let paint = p.with_clip_rect(rect.shrink(3.));
            paint.text(
                rect.min + vec2(14., 19.) * s,
                Align2::LEFT_CENTER,
                &d.name,
                FontId::proportional(17. * s),
                TEXT,
            );
            let status = if !live {
                "Disconnected"
            } else if state.doc.schema >= 3 && !state.diagnostic() {
                "Offline only"
            } else if w.fault.is_some() {
                "Failed · inspect"
            } else if w.state == "starting" {
                "Starting"
            } else {
                "Stopped"
            };
            paint.text(
                rect.min + vec2(14., 43.) * s,
                Align2::LEFT_CENTER,
                format!("RACK   /   {status}   ·   Declared ports"),
                FontId::proportional(13. * s),
                GOLD,
            );
            for src in [false, true] {
                for (j, (_, pin)) in crate::session::racks::ports(&d.plan)
                    .filter(|(out, _)| *out == src)
                    .enumerate()
                {
                    let at = pos2(
                        if src { rect.right() } else { rect.left() },
                        rect.top() + s * (70. + j as f32 * 24.),
                    );
                    if d.plan.is_midi(pin) {
                        p.rect_stroke(
                            Rect::from_center_size(at, Vec2::splat(10. * s)),
                            1,
                            Stroke::new(1.8, GOLD),
                            StrokeKind::Middle,
                        );
                    } else {
                        p.circle_stroke(
                            at,
                            5. * s,
                            Stroke::new(1.8, channel_color(pin.channel.as_deref())),
                        );
                    }
                    let align = if src {
                        Align2::RIGHT_CENTER
                    } else {
                        Align2::LEFT_CENTER
                    };
                    let half = if src {
                        rect.with_min_x(rect.center().x)
                    } else {
                        rect.with_max_x(rect.center().x)
                    };
                    paint.with_clip_rect(half).text(
                        at + vec2(if src { -12. } else { 12. }, 0.) * s,
                        align,
                        &pin.label,
                        FontId::proportional(14. * s),
                        DIM,
                    );
                }
            }
            #[cfg(feature = "gui-qa")]
            self.patch
                .buttons
                .insert(format!("definition{i}"), rect.center().into());
            let _ = i;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_card_tracks_pointer_or_center_across_pan_and_zoom() {
        let mut nav = Navigation {
            origin: pos2(34., 130.),
            size: [1400., 800.],
            ..Default::default()
        };
        let g = Graph::default();
        let id = Id(3);
        let size = vec2(CARD_WIDTH, 126.);
        nav.defs.slots.insert(
            id,
            Slot {
                at: Pos2::ZERO,
                size,
                bound: None,
            },
        );
        for zoom in [0.12, 1., 2.2] {
            nav.ws.camera.scale = zoom;
            nav.ws.camera.offset = [-2120., 1160.];
            for anchor in [Some(pos2(530., 400.)), None] {
                nav.place_created(&g, anchor, Some(id), None, size);
                let center = nav.defs.slots[&id].at + size * 0.5;
                let screen = nav.origin + Vec2::from(nav.ws.camera.screen(center.into()));
                assert!(screen.distance(anchor.unwrap_or(nav.origin + vec2(700., 400.))) < 0.01);
                assert_eq!(nav.defs.moved.get(), Some(id));
            }
        }
    }
    #[test]
    fn placement_prefers_clear_space_and_keeps_the_header_visible() {
        let view = Rect::from_min_size(pos2(4000., -2000.), vec2(900., 620.));
        let size = vec2(CARD_WIDTH, 108.);
        let busy = Rect::from_center_size(view.center(), size);
        let next = Rect::from_min_size(place(view, view.center(), size, &[busy]), size);
        assert!(view.contains_rect(next));
        assert!(!next.intersects(busy));
        assert_eq!(place(view, view.max, size, &[view]), view.max - size);
        assert_eq!(place(view, view.min, view.size() * 2., &[]), view.min);
    }
}
