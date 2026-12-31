use super::*;
use PointerButton::{Middle, Primary};
use eframe::egui::epaint::CubicBezierShape;
pub(super) enum Gesture {
    Wire(Pin, bool),
    Move(Pos2, Positions),
    Box(Pos2, HashSet<KeyId>),
    Pan,
}
struct Card {
    id: KeyId,
    name: String,
    tag: String,
    rect: Rect,
    points: Vec<(Pin, bool, String, Color32)>,
    inside: Option<Mini>,
}
pub(super) fn levels(g: &Network) -> HashMap<KeyId, usize> {
    let mut depth = HashMap::from([(g.id, 0)]);
    let mut left: HashMap<_, _> = g.nodes.iter().map(|n| (n.id, 0usize)).collect();
    let mut edges: HashMap<_, Vec<_>> = HashMap::new();
    for e in &g.cables {
        if e.to.0 != g.id && e.from.0 != g.id {
            *left.get_mut(&e.to.0).unwrap() += 1;
            edges.entry(e.from.0).or_default().push(e.to.0)
        }
    }
    let mut ready = vec![];
    for n in &g.nodes {
        depth.insert(n.id, 1);
        if left[&n.id] == 0 {
            ready.push(n.id)
        }
    }
    while let Some(id) = ready.pop() {
        for dest in edges.get(&id).into_iter().flatten() {
            depth.insert(*dest, depth[dest].max(depth[&id] + 1));
            let count = left.get_mut(dest).unwrap();
            *count -= 1;
            if *count == 0 {
                ready.push(*dest)
            }
        }
    }
    depth
}
struct Mini {
    boxes: BTreeMap<KeyId, Rect>,
    size: Vec2,
}
impl Mini {
    fn new(g: &Network) -> Self {
        let levels = levels(g);
        let mut boxes = BTreeMap::new();
        let mut rows = HashMap::new();
        let mut size = vec2(220., 60.);
        for n in &g.nodes {
            let d = levels[&n.id];
            let y = rows.entry(d).or_insert(0.);
            let at = pos2(33. + (d - 1) as f32 * 182., *y);
            let rect = Rect::from_min_size(at, vec2(119., 42.));
            size = size.max(rect.max.to_vec2() + vec2(33., 18.));
            *y += 62.;
            boxes.insert(n.id, rect);
        }
        Self { boxes, size }
    }
    fn draw(
        &self,
        p: &Painter,
        rect: Rect,
        s: f32,
        g: &Network,
        v: &mut View,
        click: Option<Pos2>,
    ) {
        let origin = rect.left_bottom() - vec2(0., self.size.y * s);
        let transform = |at: Pos2| origin + at.to_vec2() * s;
        let pin = |k: Pin, src: bool| {
            if k.0 == g.id {
                let len = if src { g.inputs.len() } else { g.outputs.len() };
                return transform(pos2(
                    if src { 10. } else { self.size.x - 10. },
                    (k.1 + 1) as f32 * (self.size.y - 12.) / (len + 1) as f32,
                ));
            }
            let b = self.boxes[&k.0];
            transform(if src {
                b.right_center()
            } else {
                b.left_center()
            })
        };
        for e in &g.cables {
            let a = pin(e.from, true);
            let b = pin(e.to, false);
            let h = vec2((b.x - a.x) * 0.5, 0.);
            p.add(CubicBezierShape::from_points_stroke(
                [a, a + h, b - h, b],
                false,
                Color32::TRANSPARENT,
                Stroke::new(1.7, MINT),
            ));
            if e.weight != 1. {
                p.text(
                    a.lerp(b, 0.5),
                    Align2::CENTER_BOTTOM,
                    format!("×{}", e.weight),
                    FontId::proportional(12. * s),
                    GOLD,
                );
            }
        }
        for n in &g.nodes {
            let b = self.boxes[&n.id];
            let area = Rect::from_min_size(transform(b.min), b.size() * s);
            if click.is_some_and(|p| area.contains(p)) {
                v.inline = Some(n.id)
            }
            p.rect(
                area,
                5,
                BG,
                Stroke::new(1., if v.inline == Some(n.id) { MINT } else { DIM }),
                StrokeKind::Inside,
            );
            text(
                p,
                area.center(),
                Align2::CENTER_CENTER,
                &n.name,
                s * 14.,
                TEXT,
                area.width() - 6.,
            );
        }
    }
}
fn layout(g: &Network, c: &Chain, v: &mut View) -> Vec<Card> {
    let depth = levels(g);
    let mut columns = HashMap::new();
    let mut cards = vec![];
    for i in 0..=g.nodes.len() + 1 {
        let n = i.checked_sub(1).and_then(|j| g.nodes.get(j));
        let id = n.map_or(g.id, |n| n.id);
        let mut inside = None;
        let (name, tag) = match n {
            None => (
                (if i == 0 {
                    "Inputs"
                } else if g.id != c.rack {
                    "Outputs"
                } else {
                    "Mixer returns"
                })
                .into(),
                "BOUNDARY".into(),
            ),
            Some(n) => (
                n.name.clone(),
                match &n.kind {
                    Kind::Gain(x) => format!("GAIN    × {x}"),
                    Kind::Mix => "MIX   /   Σ".into(),
                    Kind::Plugin => {
                        let d = &instance(c, id).unwrap().plugin;
                        if d.midi() {
                            format!("{} · MIDI", d.format)
                        } else {
                            d.format.clone()
                        }
                    }
                    Kind::Rack(b) => {
                        if v.open.contains(&id) {
                            inside = Some(Mini::new(b))
                        }
                        format!("RACK   /   {} inside", b.nodes.len())
                    }
                },
            ),
        };
        let mut points = vec![];
        let mut rows = 1;
        for src in [false, true] {
            if n.is_none() && src != (i == 0) {
                continue;
            }
            let list = pins(g, c, id, src);
            rows = rows.max(list.len());
            for (j, (label, ch)) in list.into_iter().enumerate() {
                points.push((Pin(id, j), src, label, channel_color(ch.as_deref())))
            }
        }
        let size = vec2(
            inside.as_ref().map_or(204., |m| m.size.x),
            72. + rows as f32 * 28. + inside.as_ref().map_or(0., |m| m.size.y),
        );
        let col = if i == g.nodes.len() + 1 {
            depth.values().max().unwrap() + 1
        } else {
            depth[&id]
        };
        let y = columns.entry(col).or_insert(0.);
        let mut xy = [col as f32 * 295., *y];
        // Disclosure must not leak into the saved or draggable coordinates.
        *y += 72. + rows as f32 * 28. + 56.;
        if n.is_some() {
            if let Some(&pos) = g
                .positions
                .get(&id)
                .or_else(|| v.positions.get(&id).filter(|_| v.positioned))
            {
                xy = if v.positioned {
                    v.positions.get(&id).copied().unwrap_or(pos)
                } else {
                    pos
                };
            }
            if !v.positions.contains_key(&id) && !g.positions.contains_key(&id) && v.positioned {
                while cards.iter().any(|b: &Card| {
                    b.rect
                        .expand(10.)
                        .intersects(Rect::from_min_size(xy.into(), size))
                }) {
                    xy[1] += size.y + 32.;
                }
            }
            v.positions.insert(id, xy);
        } else if i != 0 {
            for b in &cards {
                let b: &Card = b;
                xy[0] = xy[0].max(b.rect.left() + 204. + 84.);
            }
        }
        cards.push(Card {
            id,
            name,
            tag,
            rect: Rect::from_min_size(xy.into(), size),
            points,
            inside,
        });
    }
    // Apply temporary clearance in world space, before both picking and
    // painting. Closing the child returns every sibling to its exact slot.
    let mut expanded: Vec<_> = cards
        .iter()
        .enumerate()
        .filter_map(|(i, b)| b.inside.as_ref().map(|m| (i, m.size)))
        .collect();
    expanded.sort_by(|a, b| cards[a.0].rect.top().total_cmp(&cards[b.0].rect.top()));
    for (i, extra) in expanded {
        let rect = cards[i].rect;
        for (j, b) in cards.iter_mut().enumerate() {
            if i == j {
                continue;
            }
            if b.rect.left() >= rect.left() + 204. {
                b.rect = b.rect.translate(vec2(extra.x - 204., 0.))
            } else if b.rect.top() >= rect.bottom() - extra.y && b.rect.right() > rect.left() {
                b.rect = b.rect.translate(vec2(0., extra.y))
            }
        }
    }
    cards
}
fn pair(g: &Network, c: &Chain, k: Pin, src: bool) -> Option<(String, Pin)> {
    let labels = pins(g, c, k.0, src);
    let ch = labels[k.1].1.clone()?;
    let other = match ch.as_str() {
        "FL" => "FR",
        "FR" => "FL",
        _ => return None,
    };
    let find = |s: &str| {
        let mut it = labels
            .iter()
            .enumerate()
            .filter(|(_, (_, x))| x.as_deref() == Some(s));
        let n = it.next()?.0;
        it.next().is_none().then_some(Pin(k.0, n))
    };
    find(&ch)?;
    Some((ch, find(other)?))
}
fn path(a: Pos2, b: Pos2) -> Vec<Pos2> {
    let h = vec2(((b.x - a.x).abs() * 0.45).max(36.), 0.);
    CubicBezierShape::from_points_stroke(
        [a, a + h, b - h, b],
        false,
        Color32::TRANSPARENT,
        Stroke::NONE,
    )
    .flatten(Some(0.4))
}
fn text(p: &Painter, at: Pos2, align: Align2, s: &str, size: f32, color: Color32, max: f32) {
    let mut value = s.to_string();
    if s.chars().count() as f32 * size * 0.53 > max {
        value = s.chars().take((max / size * 1.75) as usize).collect();
        value.push('…')
    }
    p.text(at, align, value, FontId::proportional(size), color);
}
impl Editor {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn canvas(
        &mut self,
        ui: &mut Ui,
        p: &mut Patchbay,
        r: Option<&Rack>,
        g: &Network,
        c: &Chain,
        v: &mut View,
        edit: bool,
        action: &mut Option<Action>,
        timing: Option<&shoal::latency::Summary>,
    ) {
        let preview_only = r.is_none();
        let edit = edit && !preview_only;
        let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let paint = ui.painter_at(area);
        paint.rect_filled(area, 8, BG);
        let mut cards = layout(g, c, v);
        // Keep legacy cables visible even when the external pair is hidden.
        if g.inputs.is_empty()
            || r.is_some_and(|r| r.id == g.id && !r.has_audio_inputs())
                && !g.cables.iter().any(|e| e.from.0 == g.id)
        {
            cards.remove(0);
        }
        let bounds = cards.iter().fold(Rect::NOTHING, |a, b| a.union(b.rect));
        let fit = |v: &mut View| {
            v.camera.scale = ((area.width() - 70.) / bounds.width())
                .min((area.height() - 70.) / bounds.height())
                .clamp(0.04, 1.25);
            v.camera.offset =
                (area.size() * 0.5 - bounds.center().to_vec2() * v.camera.scale).into()
        };
        if v.camera.scale == 0. || !v.manual {
            fit(v)
        }
        let line = ui.ctx().options(|o| o.input_options.line_scroll_speed);
        let (pointer, mods, scroll, esc, del, focus) = ui.input(|i| {
            let horizontal = i
                .events
                .iter()
                .map(|event| match event {
                    Event::MouseWheel { unit, delta, .. } => {
                        crate::gui::canvas::wheel_pan(*unit, delta.x, line, area.width())
                    }
                    _ => 0.,
                })
                .sum();
            (
                i.pointer.clone(),
                i.events
                    .iter()
                    .find_map(|e| {
                        if let Event::PointerButton { modifiers, .. } = e {
                            Some(*modifiers)
                        } else {
                            None
                        }
                    })
                    .unwrap_or(i.modifiers),
                vec2(horizontal, i.smooth_scroll_delta.y),
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::Delete),
                i.key_pressed(Key::F),
            )
        });
        let mouse = pointer.interact_pos().unwrap_or(Pos2::ZERO);
        let covered = ui
            .ctx()
            .layer_id_at(mouse)
            .is_some_and(|layer| layer != ui.layer_id());
        let over = !covered && area.contains(mouse) && ui.rect_contains_pointer(area);
        if over && scroll != Vec2::ZERO {
            if scroll.y != 0. {
                v.camera.zoom(
                    (mouse - area.min).into(),
                    v.camera.scale * (scroll.y * 0.003).exp(),
                );
            }
            v.camera.offset[0] += scroll.x;
            v.manual = true;
        }
        if !covered && (!preview_only || over) && ui.memory(|m| m.focused().is_none()) {
            if focus {
                v.manual = false;
                fit(v)
            }
            if del && edit {
                if let Some(i) = v.wire {
                    *action = Some(Action::Cut(i))
                } else if !v.chosen.is_empty() {
                    self.delete = true
                }
            }
        }
        if esc {
            if let Some(Gesture::Move(_, before)) = self.gesture.take() {
                v.positions = before
            }
            self.group = false;
            self.delete = false;
            self.boundary = None;
            self.rename.clear();
        }
        if over && pointer.button_pressed(Middle) {
            self.gesture = Some(Gesture::Pan)
        }
        let s = v.camera.scale;
        let mut points = HashMap::new();
        let mut hit = None;
        let mut target = None;
        for (i, b) in cards.iter_mut().enumerate() {
            b.rect = Rect::from_min_size(
                area.min + Vec2::from(v.camera.screen(b.rect.min.into())),
                b.rect.size() * s,
            );
            if over && b.rect.contains(mouse) {
                hit = Some(b.id);
                target = None
            }
            let qa = |p: &mut Patchbay, ui: &mut Ui, at: Pos2, key: String| {
                if preview_only {
                    return;
                }
                p.clicked(
                    ui.interact(
                        Rect::from_center_size(at, Vec2::splat(3.)),
                        ui.scope_id().with(&key),
                        Sense::hover(),
                    ),
                    &key,
                );
            };
            qa(
                p,
                ui,
                b.rect.center_top() + vec2(0., 34. * s),
                format!("node{i}"),
            );
            for (k, src, _, color) in &b.points {
                let pt = pos2(
                    if *src { b.rect.right() } else { b.rect.left() },
                    b.rect.top() + (72. + 28. * k.1 as f32) * s,
                );
                if over && mouse.distance(pt) < (13. * s).clamp(6., 16.) {
                    target = Some((*k, *src))
                }
                points.insert((*k, *src), (pt, *color));
                qa(
                    p,
                    ui,
                    pt,
                    format!("{}{i}_{}", if *src { "src" } else { "dst" }, k.1),
                );
            }
        }
        let mut lines = vec![];
        let mut near = 7.;
        let mut wire = None;
        for (i, e) in g.cables.iter().enumerate() {
            let (a, color) = points[&(e.from, true)];
            let b = points[&(e.to, false)].0;
            let line = path(a, b);
            let center = line[line.len() / 2];
            if !preview_only {
                p.clicked(
                    ui.interact(
                        Rect::from_center_size(center, Vec2::splat(3.)),
                        ui.scope_id().with(("wire", i)),
                        Sense::hover(),
                    ),
                    &format!("wire{i}"),
                );
            }
            if over && hit.is_none() {
                for seg in line.windows(2) {
                    let d = seg[1] - seg[0];
                    let t = ((mouse - seg[0]).dot(d) / d.length_sq().max(1e-6)).clamp(0., 1.);
                    let dist = mouse.distance(seg[0] + t * d);
                    if dist < near {
                        near = dist;
                        wire = Some(i)
                    }
                }
            }
            lines.push((line, color))
        }
        if !preview_only && over && (pointer.primary_pressed() || pointer.secondary_pressed()) {
            self.rename.clear();
            if let Some((k, src)) = target {
                if edit && pointer.primary_pressed() {
                    self.gesture = Some(Gesture::Wire(k, src))
                }
            } else if let Some(k) = hit {
                v.wire = None;
                if k != g.id {
                    if mods.shift || mods.command {
                        if !v.chosen.remove(&k) {
                            v.chosen.insert(k);
                        }
                    } else if !v.chosen.contains(&k) {
                        v.select(k)
                    }
                    if pointer.primary_pressed() {
                        self.gesture = Some(Gesture::Move(mouse, v.positions.clone()))
                    }
                }
            } else {
                if !mods.shift && !mods.command {
                    v.chosen.clear()
                }
                v.wire = wire;
                if wire.is_none() && pointer.primary_pressed() {
                    self.gesture = Some(Gesture::Box(mouse, v.chosen.clone()))
                }
            }
        }
        if over
            && pointer.button_double_clicked(Primary)
            && let Some(id) = hit
            && matches!(g.node(id).map(|n| &n.kind), Some(Kind::Rack(_)))
        {
            *action = Some(Action::Open(id))
        }
        let mut preview = vec![];
        let mut reason = None;
        match &self.gesture {
            Some(Gesture::Pan) => {
                v.manual = true;
                v.camera.offset = (Vec2::from(v.camera.offset) + pointer.delta()).into();
                if !pointer.middle_down() {
                    self.gesture = None
                }
            }
            Some(Gesture::Box(start, initial)) => {
                let boxrect = Rect::from_two_pos(*start, mouse);
                paint.rect(
                    boxrect,
                    2,
                    MINT.gamma_multiply(0.1),
                    Stroke::new(1., MINT),
                    StrokeKind::Inside,
                );
                v.chosen = initial.clone();
                for b in &cards {
                    if b.id != g.id && b.rect.intersects(boxrect) {
                        v.chosen.insert(b.id);
                    }
                }
            }
            Some(Gesture::Move(start, before)) => {
                let delta = (mouse - *start) / s;
                if delta.length() > 2. {
                    v.manual = true;
                    v.positioned = true;
                    for id in &v.chosen {
                        if let Some(x) = before.get(id) {
                            v.positions.insert(*id, (Vec2::from(*x) + delta).into());
                        }
                    }
                    if pointer.primary_released() {
                        v.record(before.clone())
                    }
                }
            }
            Some(Gesture::Wire(k, src)) if edit => {
                let a = points[&(*k, *src)].0;
                if let Some((other, direction)) = target {
                    if direction == *src {
                        reason = Some("Connect an output to an input".to_string())
                    } else {
                        let (from, to) = if *src { (*k, other) } else { (other, *k) };
                        let mut edges = vec![(from, to)];
                        if self.stereo
                            && let Some((l, x)) = pair(g, c, from, true)
                            && let Some((r, y)) = pair(g, c, to, false)
                            && l == r
                        {
                            edges.push((x, y))
                        }
                        let mut draft = c.network.clone().unwrap();
                        let d = draft.scope_mut(g.id).unwrap();
                        let count = d.nodes.len();
                        let check = edges
                            .iter()
                            .try_for_each(|&(a, b)| d.connect(a, b, &mut fresh));
                        let mix = d.nodes.len() > count;
                        if let Err(e) = check
                            .and_then(|_| draft.compile(r.expect("editable rack"), &c.processors))
                        {
                            reason = Some(e)
                        } else {
                            if mix {
                                paint.text(
                                    mouse + vec2(14., -28.),
                                    Align2::LEFT_CENTER,
                                    "+ unity Mix",
                                    FontId::proportional(15.),
                                    MINT,
                                );
                            }
                            for &(x, y) in &edges {
                                preview.push((points[&(x, true)].0, points[&(y, false)].0))
                            }
                            if pointer.primary_released() {
                                *action = Some(Action::Connect(edges))
                            }
                        }
                    }
                }
                if preview.is_empty() {
                    preview.push((a, mouse))
                }
            }
            _ => (),
        }
        if !pointer.primary_down() && !matches!(self.gesture, Some(Gesture::Pan)) {
            self.gesture = None
        }
        for active in [false, true] {
            for (i, (line, color)) in lines.iter().enumerate() {
                let e = &g.cables[i];
                let bright = wire == Some(i)
                    || v.wire == Some(i)
                    || [e.from.0, e.to.0]
                        .iter()
                        .any(|k| *k != g.id && (hit == Some(*k) || v.chosen.contains(k)))
                    || target == Some((e.from, true))
                    || target == Some((e.to, false));
                if bright != active {
                    continue;
                }
                paint.add(Shape::line(line.clone(), Stroke::new(8., BG)));
                paint.add(Shape::line(
                    line.clone(),
                    Stroke::new(
                        if bright { 4. } else { 2.5 },
                        if bright { MINT } else { *color },
                    ),
                ));
                if let Some(b) = sends::branch(timing, e)
                    && b.delay > 0
                {
                    let at = line[line.len() / 3];
                    paint.rect_filled(Rect::from_center_size(at, vec2(78., 19.)), 4, BG);
                    paint.text(
                        at,
                        Align2::CENTER_CENTER,
                        format!("+{} fr", b.delay),
                        FontId::proportional(12.),
                        MINT,
                    );
                }
                if e.weight != 1. {
                    let at = line[line.len() / 2];
                    paint.rect_filled(Rect::from_center_size(at, vec2(54., 21.)), 4, BG);
                    paint.text(
                        at,
                        Align2::CENTER_CENTER,
                        format!("×{}", e.weight),
                        FontId::proportional(13.),
                        GOLD,
                    );
                }
            }
        }
        if response.secondary_clicked() {
            self.menu_target = hit.filter(|k| g.scope(*k).is_some());
        }
        for b in cards {
            let selected = v.chosen.contains(&b.id);
            let strong = selected
                || hit == Some(b.id)
                || (!self.query.is_empty()
                    && b.name.to_lowercase().contains(&self.query.to_lowercase()));
            let accent = if strong {
                MINT
            } else if b.id == g.id {
                GOLD
            } else {
                DIM
            };
            paint.rect(
                b.rect,
                9,
                PANEL,
                Stroke::new(if strong { 2. } else { 1. }, accent),
                StrokeKind::Inside,
            );
            let origin = b.rect.min;
            let label = |y: f32, s1: &str, h: f32, col: Color32| {
                text(
                    &paint,
                    origin + vec2(13., y) * s,
                    Align2::LEFT_CENTER,
                    s1,
                    h * s,
                    col,
                    b.rect.width() - 22. * s,
                )
            };
            label(17., &b.tag, 12., accent);
            label(40., &b.name, 16., TEXT);
            if let Some(m) = b.inside
                && let Some(child) = g.scope(b.id)
            {
                m.draw(
                    &paint,
                    b.rect,
                    s,
                    child,
                    v,
                    (over && pointer.primary_clicked() && hit == Some(b.id)).then_some(mouse),
                )
            }
            for (k, src, name, col) in b.points {
                let at = points[&(k, src)].0;
                let connected = g
                    .cables
                    .iter()
                    .any(|e| if src { e.from == k } else { e.to == k });
                let hot = target == Some((k, src))
                    || [wire, v.wire].into_iter().flatten().any(|i| {
                        if src {
                            g.cables[i].from == k
                        } else {
                            g.cables[i].to == k
                        }
                    });
                let color = if hot && reason.is_some() {
                    Color32::LIGHT_RED
                } else {
                    col
                };
                let dx = if src { -13. } else { 13. };
                let side = if src {
                    Align2::RIGHT_CENTER
                } else {
                    Align2::LEFT_CENTER
                };
                text(
                    &paint,
                    at + vec2(dx * s, 0.),
                    side,
                    &name,
                    13. * s,
                    if connected { TEXT } else { DIM },
                    b.rect.width() * 0.42,
                );
                paint.circle(
                    at,
                    6. * s,
                    if connected { color } else { BG },
                    Stroke::new(2., color),
                );
                if hot || selected {
                    paint.circle_stroke(at, 10. * s, Stroke::new(1.5, color));
                }
            }
        }
        let col = if reason.is_some() {
            Color32::LIGHT_RED
        } else {
            MINT
        };
        for (a, b) in preview {
            paint.extend(Shape::dashed_line(
                &path(a, b),
                Stroke::new(3., col),
                9.,
                6.,
            ))
        }
        if let Some(msg) = reason {
            paint.text(
                mouse - vec2(12., 20.),
                Align2::RIGHT_CENTER,
                msg,
                FontId::proportional(15.),
                col,
            );
        }
        if preview_only {
            return;
        }
        response.context_menu(|ui| {
            if ui.button("Rack library…").clicked() {
                p.open_rack_library(None);
                ui.close();
            }
            if let Some(n) = self.menu_target.and_then(|k| g.node(k))
                && matches!(n.kind, Kind::Rack(_))
                && ui.button("Save to rack library…").clicked()
            {
                p.open_rack_library(Some(snapshot(c, n)));
                ui.close();
            }
            if let Some(id) = self.menu_target
                && ui.button("Manage ports…").clicked()
            {
                self.manage = Some(id);
                ui.close()
            }
            if ui.button("Fit").clicked() {
                fit(v);
                ui.close()
            }
            if edit && ui.button("Add gain").clicked() {
                *action = Some(Action::Add(Kind::Gain(1.)));
                ui.close()
            }
            if edit && !v.chosen.is_empty() && ui.button("Group as rack").clicked() {
                self.group = true;
                self.merge = true;
                self.name.clear();
                ui.close()
            }
            if edit && !v.chosen.is_empty() && ui.button("Remove…").clicked() {
                self.delete = true;
                ui.close()
            }
        });
    }
}
