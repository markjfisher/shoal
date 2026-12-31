use super::*;
use crate::graph::{CARD_WIDTH, height};

pub(super) struct Press {
    start: Pos2,
    button: PointerButton,
    mods: Modifiers,
    target: Option<Target>,
    wires: Vec<Token>,
    before: Selection,
    port: Option<Target>,
    scene: Option<SceneGeometry>,
    clip: Rect,
    moved: bool,
    pan: bool,
}

fn multi(m: Modifiers) -> bool {
    m.shift || m.ctrl || m.command
}

impl Navigation {
    pub fn wire(&self) -> Option<Token> {
        match self.ws.selected.primary() {
            Some(Member::Link(k)) if self.ws.port.is_none() => Some(k),
            _ => None,
        }
    }
    pub(super) fn pick(&mut self, m: Member, toggle: bool) {
        self.ws.port = None;
        self.ws.selected.combine(
            [m],
            if toggle {
                Combine::Toggle
            } else {
                Combine::Replace
            },
        );
        if !toggle {
            self.inspector = true;
            self.search = false;
        }
        if self.ws.selected.is_empty() {
            self.inspector = false;
        }
    }
    pub(in crate::gui) fn front_wire(&self, w: &crate::graph::Wire) -> bool {
        // A marquee previews a new selection without changing its own hit surface.
        let (selection, port) = self
            .press
            .as_ref()
            .filter(|p| p.scene.is_some())
            .map_or((&self.ws.selected, self.ws.port), |p| (&p.before, p.port));
        selection.contains(Member::Link(w.link.key))
            || [w.from, w.to].iter().any(|end| {
                self.ws.foreground.contains(&end.0)
                    && selection.contains(Member::Node(end.0))
                    && port.is_none_or(|p| p.matches(*end))
            })
    }
    pub(in crate::gui) fn target_at(&self, g: &Graph, pos: Pos2) -> Option<Target> {
        let t = self.ws.hit(g, (pos - self.origin).into())?;
        if (self.patch.enabled && t.port.is_some())
            || self.ws.foreground.contains(&t.node)
            || self.ws.selected.is_empty()
            || self.ws.foreground.is_empty() && self.ws.selected.links().next().is_none()
            || self.wires_at(g, pos).is_empty()
        {
            Some(t)
        } else {
            None
        }
    }
    pub(super) fn geometry(&self, g: &Graph) -> SceneGeometry {
        let s = self.ws.camera.scale;
        let nodes = self
            .ws
            .ordered(g)
            .into_iter()
            .map(|c| {
                let min =
                    self.origin + Vec2::from(self.ws.camera.screen(self.ws.positions[&c.node.key]));
                (
                    Member::Node(c.node.key),
                    Bounds(min.into(), (min + vec2(CARD_WIDTH, height(c)) * s).into()),
                )
            })
            .collect();
        let mut sorted: Vec<_> = g.wires.iter().collect();
        sorted.sort_by_key(|w| {
            self.ws.selected.contains(Member::Link(w.link.key))
                || self.ws.port.map_or_else(
                    || {
                        self.ws
                            .selected
                            .nodes()
                            .any(|n| n == w.from.0 || n == w.to.0)
                    },
                    |t| t.matches(w.from) || t.matches(w.to),
                )
        });
        sorted.sort_by_key(|w| self.front_wire(w));
        let front_wires = sorted.iter().filter(|w| self.front_wire(w)).count();
        let wires = sorted
            .into_iter()
            .map(|w| {
                let a = self.pin(g, w.from, true).unwrap();
                let b = self.pin(g, w.to, false).unwrap();
                let path = epaint::CubicBezierShape::from_points_stroke(
                    super::super::patchbay::curve(a, b, s),
                    false,
                    Color32::TRANSPARENT,
                    Stroke::NONE,
                );
                (
                    Member::Link(w.link.key),
                    path.flatten(Some(0.35))
                        .into_iter()
                        .map(Into::into)
                        .collect(),
                )
            })
            .collect();
        SceneGeometry {
            nodes,
            wires,
            front_nodes: self.ws.foreground.len(),
            front_wires,
            radius: s.max(0.4),
        }
    }
    pub fn frozen_order(&self) -> Option<Vec<Token>> {
        let scene = self.press.as_ref()?.scene.as_ref()?;
        Some(
            scene
                .wires
                .iter()
                .filter_map(|(m, _)| {
                    if let Member::Link(k) = m {
                        Some(*k)
                    } else {
                        None
                    }
                })
                .collect(),
        )
    }
    pub(in crate::gui) fn cancel_press(&mut self) {
        self.patch.drag = None;
        self.marquee = None;
        self.ws.cancel();
        if let Some(p) = self.press.take() {
            self.ws.selected = p.before;
            self.ws.port = p.port;
        }
    }
    pub(super) fn cancel_stale(&mut self, g: &Graph) {
        let Some(p) = &mut self.press else { return };
        let live = |m| match m {
            Member::Node(k) => g.cards.iter().any(|c| c.node.key == k),
            Member::Link(k) => g.wires.iter().any(|w| w.link.key == k),
        };
        p.before.retain(live);
        p.port = p.port.filter(|t| {
            g.cards.iter().any(|c| {
                c.node.key == t.node
                    && c.inputs
                        .iter()
                        .chain(&c.outputs)
                        .any(|port| Some(port.key) == t.port)
            })
        });
        let changed = p.target.is_some_and(|t| !live(Member::Node(t.node)))
            || p.wires.iter().any(|k| !live(Member::Link(*k)))
            || self.ws.dragging()
                && !p.pan
                && self.ws.selected.nodes().any(|k| !live(Member::Node(k)));
        if changed {
            self.cancel_press();
        }
    }
    pub(super) fn check_geometry(&mut self, g: &Graph) {
        if let Some(snapshot) = self.press.as_ref().and_then(|p| p.scene.as_ref()) {
            let now = self.geometry(g);
            // New objects placed outside existing bodies are ineligible until the next drag.
            if snapshot.nodes.iter().any(|n| !now.nodes.contains(n))
                || snapshot.wires.iter().any(|w| !now.wires.contains(w))
            {
                self.cancel_press();
            }
        }
    }
    fn start(
        &mut self,
        g: &Graph,
        clip: Rect,
        pos: Pos2,
        button: PointerButton,
        mods: Modifiers,
        space: bool,
    ) {
        let at = (pos - self.origin).into();
        let target = self.target_at(g, pos);
        let pan = button == PointerButton::Middle || (space && button == PointerButton::Primary);
        let wires = if !pan && target.is_none() {
            self.wires_at(g, pos)
        } else {
            vec![]
        };
        let scene =
            (!pan && button == PointerButton::Primary && target.is_none() && wires.is_empty())
                .then(|| self.geometry(g));
        if !pan {
            self.patch.notice = None;
        }
        self.press = Some(Press {
            start: pos,
            button,
            mods,
            target,
            wires,
            before: self.ws.selected.clone(),
            port: self.ws.port,
            scene,
            clip,
            moved: false,
            pan,
        });
        if pan {
            self.manual_camera = true;
            self.ws.pan_start(at);
        } else if button == PointerButton::Primary
            && self.patch.enabled
            && let Some(
                t @ Target {
                    node,
                    port: Some(k),
                },
            ) = target
        {
            self.ws.select(t, false);
            self.patch.drag = Some(crate::gui::patchbay::CableDrag {
                start: (node, k),
                revision: self.patch.revision,
                origin: pos,
                from_input: crate::patch::endpoint(g, (node, k), false).is_ok(),
            });
        }
    }
    fn motion(&mut self, pos: Pos2) {
        let Some(p) = self.press.as_mut() else { return };
        if !p.pan && !p.moved && p.start.distance(pos) > 5. {
            p.moved = true;
            if p.button == PointerButton::Primary
                && let Some(Target { node, port }) = p.target
                && (port.is_none() || !self.patch.enabled)
            {
                self.ws.port = None;
                let m = Member::Node(node);
                if !self.ws.selected.contains(m) {
                    self.ws.selected.combine(
                        [m],
                        if multi(p.mods) {
                            Combine::Add
                        } else {
                            Combine::Replace
                        },
                    );
                }
                self.ws.raise(node);
                self.ws.move_start((p.start - self.origin).into());
            }
        }
        self.ws.motion((pos - self.origin).into());
        if p.moved
            && let Some(scene) = &p.scene
        {
            let r = Rect::from_two_pos(p.start, pos).intersect(p.clip);
            self.marquee = Some(r);
            let mode = match (p.mods.shift, p.mods.ctrl || p.mods.command) {
                (false, false) => Combine::Replace,
                (true, false) => Combine::Add,
                (false, true) => Combine::Toggle,
                (true, true) => Combine::Subtract,
            };
            self.ws.selected = p.before.clone();
            self.ws.port = None;
            self.ws
                .selected
                .combine(scene.hits(Bounds(r.min.into(), r.max.into())), mode);
        }
    }
    fn release(&mut self, ui: &Ui, g: &Graph, pos: Pos2) {
        self.motion(pos);
        let previous = self.last_click.take();
        let p = self.press.take().unwrap();
        self.ws.release();
        if self.marquee.take().is_some() {
            if self.ws.selected.is_empty() {
                self.inspector = false;
            }
            return;
        }
        let hit = self.target_at(g, pos);
        if let Some(drag) = self.patch.drag.take()
            && p.moved
        {
            if p.clip.contains(pos)
                && let Some(Target {
                    node,
                    port: Some(port),
                }) = hit
            {
                let pair = drag.pair((node, port));
                match self.patch.candidate(g, pair, drag.revision) {
                    Ok(Some(_)) if self.patch.replace => {
                        self.patch
                            .review_destination(ui.ctx(), g, pair.0.0, Some(pair.1.0))
                    }
                    Ok(Some(plan)) => self.patch.queue(plan),
                    Ok(None) => {}
                    Err(reason) => self.patch.warn(ui.ctx(), reason),
                }
            }
            self.patch.replace = false;
            return;
        }
        if p.pan
            || p.moved
            || !p.clip.contains(pos)
            || p.target != hit
            || (hit.is_none() && p.wires != self.wires_at(g, pos))
        {
            return;
        }
        let toggle = multi(p.mods);
        if p.button == PointerButton::Secondary || p.wires.len() > 1 {
            self.open_menu(
                g,
                pos,
                hit,
                p.wires,
                p.button == PointerButton::Secondary,
                toggle,
            );
        } else if let Some(t) = hit {
            if t.port.is_none()
                && p.mods.is_none()
                && p.button == PointerButton::Primary
                && let Some(id) = self.rack_key(t.node)
            {
                if previous == Some(t.node)
                    && ui.input(|i| {
                        i.pointer.button_double_clicked(p.button)
                            || i.pointer.button_triple_clicked(p.button)
                    })
                {
                    self.enter_rack(ui.ctx(), id);
                    return;
                }
                self.last_click = Some(t.node);
            }
            self.ws.select(t, toggle && t.port.is_none());
            if !toggle || t.port.is_some() {
                let opening = !self.inspector && !self.search;
                self.inspector = true;
                self.search = false;
                // At the right edge the inspector itself would cover the
                // second click. Use egui's click interval only in that case.
                if opening && pos.x > self.area(p.clip).right() && self.last_click == Some(t.node) {
                    let delay = ui.ctx().options(|o| o.input_options.max_double_click_delay);
                    self.inspector = false;
                    self.deferred_inspector = Some((t, ui.input(|i| i.time) + delay));
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_secs_f64(delay));
                } else if (opening && pos.x > self.area(p.clip).right())
                    || ui.input(|i| i.pointer.button_double_clicked(p.button))
                {
                    self.pending_center = Some(t);
                }
            } else if self.ws.selected.is_empty() {
                self.inspector = false;
            }
        } else if let Some(&k) = p.wires.first() {
            self.pick(Member::Link(k), toggle);
        } else if !toggle {
            self.clear();
        }
        ui.ctx().request_repaint();
    }
    pub(super) fn events(&mut self, ui: &Ui, clip: Rect, g: &Graph) {
        if self.press.as_ref().is_some_and(|p| p.clip != clip) {
            self.cancel_press();
        }
        for event in ui.input(|i| i.events.clone()) {
            if self.mixer.is_some() || self.menu.is_some() || self.patch.busy() {
                break;
            }
            match event {
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    repeat: false,
                    ..
                } => {
                    if self.press.is_some() {
                        self.cancel_press();
                    } else if self.devices.open {
                        self.devices.close();
                    } else if self.search {
                        self.search = false;
                    } else {
                        self.clear();
                    }
                }
                Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    repeat: false,
                    ..
                } if !self.search
                    && self.press.is_none()
                    && !ui.ctx().egui_wants_keyboard_input() =>
                {
                    match key {
                        Key::Delete if self.canvas_focus && modifiers.is_none() => {
                            self.remove_selected(ui.ctx(), g)
                        }
                        Key::Z if modifiers.command && modifiers.shift => self.ws.redo(),
                        Key::Z | Key::Y if modifiers.command => {
                            if key == Key::Z {
                                self.ws.undo()
                            } else {
                                self.ws.redo()
                            }
                        }
                        Key::F if !modifiers.command => {
                            self.manual_camera = false;
                            self.fit_all(g)
                        }
                        Key::Home => {
                            self.manual_camera = false;
                            self.ws.reset(g, self.size)
                        }
                        Key::Num1 => {
                            self.manual_camera = true;
                            self.ws.zoom_center(1., self.size)
                        }
                        Key::Enter if self.wire().is_some() => self.frame_selection(g),
                        Key::Enter if let Some(t) = self.ws.focus() => {
                            let set = self.ws.selected.clone();
                            self.focus(g, t);
                            self.ws.selected = set;
                        }
                        _ => {}
                    }
                }
                Event::PointerButton {
                    pos,
                    button,
                    pressed: true,
                    modifiers,
                } if self.press.is_none() => {
                    if button == PointerButton::Primary
                        && (self.over_meter(pos)
                            || self.patch.enabled
                                && self.volume.cards.iter().any(|(_, r)| r.contains(pos)))
                    {
                        self.canvas_focus = false;
                        continue;
                    }
                    self.canvas_focus = clip.contains(pos);
                    if self.canvas_focus
                        && matches!(
                            button,
                            PointerButton::Middle
                                | PointerButton::Primary
                                | PointerButton::Secondary
                        )
                    {
                        self.start(
                            g,
                            clip,
                            pos,
                            button,
                            modifiers,
                            ui.input(|i| i.key_down(Key::Space)),
                        );
                    }
                }
                Event::PointerMoved(pos) => self.motion(pos),
                Event::PointerButton {
                    pos,
                    button,
                    pressed: false,
                    ..
                } if self.press.as_ref().is_some_and(|p| p.button == button) => {
                    self.release(ui, g, pos)
                }
                Event::WindowFocused(false) => {
                    self.canvas_focus = false;
                    self.cancel_press();
                }
                Event::MouseWheel { unit, delta, .. } => {
                    let units = match unit {
                        MouseWheelUnit::Point => delta.y / 220.,
                        MouseWheelUnit::Line => delta.y * 0.15,
                        MouseWheelUnit::Page => delta.y,
                    };
                    let line = ui.ctx().options(|o| o.input_options.line_scroll_speed);
                    let pan_x = crate::gui::canvas::wheel_pan(unit, delta.x, line, clip.width());
                    self.scroll_camera(ui, clip, pan_x, units.exp());
                }
                Event::Zoom(factor) => self.scroll_camera(ui, clip, 0., factor),
                _ => {}
            }
        }
    }
}
