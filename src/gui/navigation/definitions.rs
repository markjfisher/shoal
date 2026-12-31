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
impl Navigation {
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
        if slots.len() != n && !self.manual_camera {
            self.fit_all(g)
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
