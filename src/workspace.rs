//! Session-local view state. Positions are world coordinates, camera offsets are
//! logical screen points relative to the canvas. No PipeWire or toolkit calls.
use crate::graph::{CARD_WIDTH, Card, FIRST_PIN, Graph, ROW_STEP, height};
use crate::model::{Facts, Token};
use std::collections::{HashMap, HashSet, VecDeque};

pub mod geometry;
mod selection;
pub use selection::*;
pub type Point = [f32; 2];
type Positions = HashMap<Token, Point>;
// Keep six logical points between neighbouring channel centres. At
// overview scales below that, double-clicking still brings a card into focus.
pub const MIN_PIN_SCALE: f32 = 6. / ROW_STEP;
pub fn pin_reach(scale: f32) -> f32 {
    (13. * scale).max(10.)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub node: Token,
    pub port: Option<Token>,
}
impl Target {
    pub fn node(node: Token) -> Self {
        Self { node, port: None }
    }
    pub fn matches(self, end: (Token, Token)) -> bool {
        end.0 == self.node && self.port.is_none_or(|port| port == end.1)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub scale: f32,
    pub offset: Point,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            scale: 1.,
            offset: [0.; 2],
        }
    }
}
impl Camera {
    pub fn screen(self, world: Point) -> Point {
        [0, 1].map(|i| self.offset[i] + world[i] * self.scale)
    }
    pub fn world(self, at: Point) -> Point {
        [0, 1].map(|i| (at[i] - self.offset[i]) / self.scale)
    }
    pub fn zoom(&mut self, at: Point, scale: f32) {
        let anchor = self.world(at);
        self.scale = scale.clamp(0.04, 4.);
        self.offset = [0, 1].map(|i| at[i] - anchor[i] * self.scale);
    }
}

struct Move {
    before: Positions,
    after: Positions,
}

enum Gesture {
    Move { origin: Point, before: Positions },
    Pan { origin: Point, offset: Point },
}

#[derive(Default)]
pub struct Workspace {
    pub camera: Camera,
    pub positions: Positions,
    pub selected: Selection,
    pub port: Option<Target>,
    pub stale_history: bool,
    pub edit: u64,
    raised: Vec<Token>,
    pub foreground: Vec<Token>,
    pub headings: Vec<(f32, String)>,
    gesture: Option<Gesture>,
    undo: VecDeque<Move>,
    redo: Vec<Move>,
}

impl Workspace {
    pub fn reset(&mut self, graph: &Graph, size: Point) {
        let layout = graph.layout(size[0], size[1]);
        self.cancel();
        let old = std::mem::take(&mut self.positions);
        self.camera = Camera {
            scale: layout.scale,
            offset: [0.; 2],
        };

        for p in layout.cards {
            self.positions
                .insert(p.card.node.key, self.camera.world([p.x, p.y]));
        }
        if !old.is_empty() {
            self.remember(old);
        }
        self.headings = layout
            .headings
            .into_iter()
            .map(|(x, title)| (x / layout.scale, title))
            .collect();
    }

    pub fn sync(&mut self, graph: &Graph, size: Point) {
        if self.positions.is_empty() {
            self.reset(graph, size);
            return;
        }
        let live: HashSet<_> = graph.cards.iter().map(|c| c.node.key).collect();
        if matches!(&self.gesture,Some(Gesture::Move{before,..}) if before.keys().any(|k|!live.contains(k)))
        {
            self.cancel();
        }
        self.raised.retain(|k| live.contains(k));
        self.foreground.retain(|k| live.contains(k));
        self.selected.retain(|m| match m {
            Member::Node(k) => live.contains(&k),
            Member::Link(k) => graph.wires.iter().any(|w| w.link.key == k),
        });
        self.port = self.port.filter(|t| {
            graph.cards.iter().any(|c| {
                c.node.key == t.node
                    && c.inputs
                        .iter()
                        .chain(&c.outputs)
                        .any(|p| Some(p.key) == t.port)
            })
        });
        let original = self.positions.len();
        self.positions.retain(|k, _| live.contains(k));
        if original != self.positions.len() || self.positions.len() != live.len() {
            self.headings.clear();
        }
        // Try the initial layout's suggested location, then the first clear
        // space below it. Never move an existing card to accommodate an arrival.
        if self.positions.len() < live.len() {
            let heights: HashMap<_, _> = graph
                .cards
                .iter()
                .map(|c| (c.node.key, height(c)))
                .collect();
            let layout = graph.layout(size[0], size[1]);
            for p in layout.cards {
                let key = p.card.node.key;
                if self.positions.contains_key(&key) {
                    continue;
                }
                let mut at = [p.x / layout.scale, p.y / layout.scale];
                while let Some(y) = self
                    .positions
                    .iter()
                    .filter_map(|(k, other)| {
                        ((other[0] - at[0]).abs() < CARD_WIDTH + 16.
                            && other[1] < at[1] + heights[&key] + 16.
                            && at[1] < other[1] + heights[k] + 16.)
                            .then_some(other[1] + heights[k] + 16.)
                    })
                    .max_by(f32::total_cmp)
                {
                    at[1] = y;
                }
                self.positions.insert(key, at);
            }
        }
    }

    pub fn zoom_center(&mut self, scale: f32, size: Point) {
        self.camera.zoom(size.map(|n| n * 0.5), scale);
    }
    pub fn fit(&mut self, graph: &Graph, size: Point) {
        self.cancel();
        let mut min = [f32::INFINITY; 2];
        let mut max = [f32::NEG_INFINITY; 2];
        for card in &graph.cards {
            let at = self.positions[&card.node.key];
            for i in 0..2 {
                min[i] = min[i].min(at[i]);
                max[i] = max[i].max(at[i] + [CARD_WIDTH, height(card)][i]);
            }
        }
        if graph.cards.is_empty() {
            return;
        }
        let scale = (size[0] / (max[0] - min[0]))
            .min(size[1] / (max[1] - min[1]))
            .min(2.2);
        self.camera = Camera {
            scale,
            offset: [0, 1].map(|i| (size[i] - (min[i] + max[i]) * scale) * 0.5),
        };
    }

    pub fn center(&mut self, card: &Card, target: Target, size: Point) {
        self.cancel();
        self.select(target, false);
        let at = self.positions[&target.node];
        let mut y = height(card) * 0.5;
        for ports in [&card.inputs, &card.outputs] {
            if let Some(i) = ports.iter().position(|p| Some(p.key) == target.port) {
                y = FIRST_PIN + ROW_STEP * i as f32;
            }
        }
        let scale = self
            .camera
            .scale
            .max(1.25)
            .min(size[0] / (CARD_WIDTH + 28.));
        self.camera = Camera {
            scale,
            offset: [
                size[0] * 0.5 - (at[0] + CARD_WIDTH * 0.5) * scale,
                size[1] * 0.5 - (at[1] + y) * scale,
            ],
        };
    }

    pub fn focus(&self) -> Option<Target> {
        self.port.or_else(|| match self.selected.primary() {
            Some(Member::Node(k)) => Some(Target::node(k)),
            _ => None,
        })
    }
    pub fn select(&mut self, t: Target, extend: bool) {
        self.port = t.port.map(|_| t);
        self.selected.combine(
            [Member::Node(t.node)],
            if extend {
                Combine::Toggle
            } else {
                Combine::Replace
            },
        );
    }

    pub fn hit(&self, graph: &Graph, screen: Point) -> Option<Target> {
        let [x, y] = self.camera.world(screen);
        let reach = pin_reach(self.camera.scale) / self.camera.scale;
        for card in self.ordered(graph).into_iter().rev() {
            let node = card.node.key;
            let [left, top] = self.positions[&node];
            let (dx, dy) = (x - left, y - top);
            if self.camera.scale >= MIN_PIN_SCALE {
                let row = ((dy - FIRST_PIN) / ROW_STEP).round();
                if dy >= FIRST_PIN - ROW_STEP / 2. {
                    for (pin, sign, ports) in
                        [(0., 1., &card.inputs), (CARD_WIDTH, -1., &card.outputs)]
                    {
                        if (-reach..CARD_WIDTH / 2. - 3.).contains(&((dx - pin) * sign))
                            && let Some(item) = ports.get(row as usize)
                        {
                            return Some(Target {
                                node,
                                port: Some(item.key),
                            });
                        }
                    }
                }
            }
            if (0. ..=CARD_WIDTH).contains(&dx) && (0. ..=height(card)).contains(&dy) {
                return Some(Target::node(node));
            }
        }
        None
    }

    pub fn pan_start(&mut self, origin: Point) {
        self.gesture = Some(Gesture::Pan {
            origin,
            offset: self.camera.offset,
        });
    }
    pub fn move_start(&mut self, origin: Point) {
        let before = self
            .selected
            .nodes()
            .map(|k| (k, self.positions[&k]))
            .collect();
        self.gesture = Some(Gesture::Move { origin, before });
    }
    pub fn dragging(&self) -> bool {
        self.gesture.is_some()
    }
    pub fn motion(&mut self, at: Point) {
        match &self.gesture {
            Some(Gesture::Pan { origin, offset }) => {
                self.camera.offset = [0, 1].map(|i| offset[i] + at[i] - origin[i])
            }
            Some(Gesture::Move { origin, before }) => {
                for (k, pos) in before {
                    self.positions.insert(
                        *k,
                        [0, 1].map(|i| pos[i] + (at[i] - origin[i]) / self.camera.scale),
                    );
                }
            }
            None => {}
        }
    }
    fn apply(&mut self, positions: &Positions) {
        for (k, pos) in positions {
            if let Some(old) = self.positions.get_mut(k) {
                *old = *pos;
            }
        }
    }
    pub fn cancel(&mut self) {
        match self.gesture.take() {
            Some(Gesture::Pan { offset, .. }) => self.camera.offset = offset,
            Some(Gesture::Move { before, .. }) => self.apply(&before),
            None => {}
        }
    }
    pub fn release(&mut self) {
        if let Some(Gesture::Move { before, .. }) = self.gesture.take() {
            self.remember(before);
        }
    }
    fn remember(&mut self, mut before: Positions) {
        before.retain(|k, v| self.positions.get(k).is_some_and(|p| p != v));
        let after = before.keys().map(|k| (*k, self.positions[k])).collect();
        if before == after {
            return;
        }
        self.headings.clear();
        self.redo.clear();
        if self.undo.len() == 100 {
            self.undo.pop_front();
        }
        self.edit += 1;
        self.undo.push_back(Move { before, after });
    }
    pub fn clear_history(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo(&mut self) {
        self.cancel();
        if let Some(m) = self.undo.pop_back() {
            self.headings.clear();
            if m.before.keys().any(|k| !self.positions.contains_key(k)) {
                self.stale_history = true;
                return;
            }
            self.apply(&m.before);
            self.edit += 1;
            self.redo.push(m);
        }
    }
    pub fn redo(&mut self) {
        self.cancel();
        if let Some(m) = self.redo.pop() {
            self.headings.clear();
            if m.after.keys().any(|k| !self.positions.contains_key(k)) {
                self.stale_history = true;
                return;
            }
            self.apply(&m.after);
            self.edit += 1;
            self.undo.push_back(m);
        }
    }
}

// Prefer a meaningful description unless the server gave multiple nodes
// the same label. The raw name remains available for inspection and search.
pub fn friendly(graph: &Graph, card: &Card) -> String {
    let Facts::Node {
        name,
        description,
        class,
        device,
        ..
    } = &card.node.record.facts
    else {
        unreachable!()
    };
    let desc = description.as_deref().filter(|s| !s.trim().is_empty());
    if let Some(title) = desc {
        let duplicate = graph.cards.iter().any(|other| {
            other.node.key != card.node.key
                && matches!(&other.node.record.facts,
                Facts::Node { description, .. } if description.as_deref() == desc)
        });
        if !duplicate {
            return title.to_owned();
        }
    }
    if let Some(id) = device
        && let Some(d) = graph.devices.iter().find(|d| d.key.id == *id)
        && let Facts::Device {
            description: Some(label),
            ..
        } = &d.record.facts
    {
        let suffix = match class.as_deref() {
            Some("Audio/Source") => "Capture",
            Some("Audio/Sink") => "Playback",
            _ => name.as_deref().unwrap_or("Audio"),
        };
        return format!("{label} · {suffix}");
    }
    let raw = name.as_deref().or(desc).unwrap_or("Unnamed");
    let mut text = raw.replace('_', " ");
    if let Some(first) = text.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Direction, Inventory, Record};
    const SIZE: Point = [1852., 856.];

    fn add(inv: &mut Inventory, id: u32, facts: Facts) -> Token {
        let key = inv.announce(id);
        inv.update(key, |_| Record {
            id,
            serial: None,
            permissions: 0,
            facts,
        });
        key
    }
    fn node(inv: &mut Inventory, id: u32) -> Token {
        add(
            inv,
            id,
            Facts::Node {
                name: Some(format!("sink_{id}")),
                description: Some("Same".into()),
                class: None,
                device: None,
                profile: None,
                application: None,
                client: None,
                target: None,
                stream: None,
                state: Some("running".into()),
                error: None,
            },
        )
    }
    fn snapshot(inv: &Inventory) -> Graph {
        Graph::project(inv, inv.snapshot().unwrap())
    }

    #[test]
    fn replacement_does_not_inherit_selection_drag_or_history() {
        let mut inv = Inventory::new(1);
        let a = node(&mut inv, 1);
        let b = node(&mut inv, 2);
        let mut ws = Workspace::default();
        let graph = snapshot(&inv);
        assert_eq!(friendly(&graph, &graph.cards[0]), "Sink 1");
        ws.sync(&graph, SIZE);
        let first = ws.positions[&a];
        ws.select(Target::node(b), false);
        ws.move_start([0., 0.]);
        ws.motion([200., 80.]);
        ws.release();
        ws.move_start([0., 0.]);
        ws.motion([400., 100.]);
        inv.remove(2);
        let replacement = node(&mut inv, 2);
        ws.sync(&snapshot(&inv), SIZE);
        assert!(!ws.dragging() && ws.selected.is_empty() && ws.focus().is_none());
        let new = ws.positions[&replacement];
        assert!((first[0] - new[0]).abs() >= CARD_WIDTH || (first[1] - new[1]).abs() >= 60.);
        ws.undo();
        ws.redo();
        assert_eq!(ws.positions[&a], first);
        assert_eq!(ws.positions[&replacement], new);
    }

    #[test]
    fn adjacent_rows_have_separate_targets_until_overview_zoom() {
        let mut inv = Inventory::new(1);
        let n = node(&mut inv, 1);
        for id in 2..5 {
            add(
                &mut inv,
                id,
                Facts::Port {
                    node: Some(1),
                    local_id: Some(id - 2),
                    name: None,
                    direction: Direction::Input,
                    channel: None,
                    format: None,
                    media: None,
                    physical: None,
                    monitor: None,
                    alsa_card: None,
                },
            );
        }
        let graph = snapshot(&inv);
        let mut ws = Workspace::default();
        ws.sync(&graph, SIZE);
        ws.camera = Camera::default();
        let [x, y] = ws.positions[&n];
        for i in 0..3 {
            for dx in -10..=10 {
                for dy in -10..=10 {
                    let hit = ws.hit(
                        &graph,
                        [
                            x + dx as f32,
                            y + FIRST_PIN + i as f32 * ROW_STEP + dy as f32,
                        ],
                    );
                    assert_eq!(hit.unwrap().port.unwrap().id, 2 + i);
                }
            }
        }
        for scale in [0.83, 0.5, 0.33, 0.25] {
            ws.camera.scale = scale;
            for i in 0..3 {
                let [px, py] = ws.camera.screen([x, y + FIRST_PIN + i as f32 * ROW_STEP]);
                for dy in [-2., 0., 2.] {
                    for dx in [-9., 0., 20.] {
                        assert_eq!(
                            ws.hit(&graph, [px + dx, py + dy]).unwrap().port.unwrap().id,
                            2 + i
                        );
                    }
                }
            }
            assert_eq!(
                ws.hit(&graph, ws.camera.screen([x + 12., y + 25.])),
                Some(Target::node(n))
            );
        }
        ws.camera.scale = 0.24;
        assert_eq!(
            ws.hit(&graph, ws.camera.screen([x + 1., y + FIRST_PIN])),
            Some(Target::node(n))
        );
    }

    #[test]
    fn marquee_visible_segments_order_and_identity() {
        use Member::*;
        use geometry::{Bounds, SceneGeometry};
        let mut inv = Inventory::new(1);
        let [a, b, c, d, e] = [1, 2, 3, 4, 5].map(|id| inv.announce(id));
        for scale in [0.5, 1., 2.] {
            let pt = |x: f32, y: f32| [x * scale, y * scale];
            let rect = |x, y, u, v| Bounds(pt(x, y), pt(u, v));
            let path = vec![pt(0., 0.), pt(50., 50.), pt(100., 0.)];
            let scene = SceneGeometry {
                nodes: vec![
                    (Node(d), rect(40., 40., 60., 60.)),
                    (Node(e), rect(40., 40., 60., 60.)),
                ],
                wires: vec![
                    (Link(a), path.clone()),
                    (Link(b), path),
                    (Link(c), vec![pt(0., 50.), pt(50., 0.)]),
                ],
                radius: scale,
                ..Default::default()
            };
            assert!(scene.hits(rect(3., 34., 5., 36.)).is_empty());
            assert_eq!(scene.hits(rect(45., 45., 55., 55.)), [Node(e)]);
            assert_eq!(
                scene.hits(rect(24., 24., 26., 26.)),
                [Link(a), Link(b), Link(c)]
            );
            assert_eq!(scene.hits(rect(10., 10., 13., 13.)), [Link(a), Link(b)]);
            let mut layered = scene.clone();
            layered.front_wires = 2;
            assert_eq!(layered.hits(rect(45., 45., 55., 55.)), [Node(e), Link(b)]);
            layered.front_nodes = 1;
            assert_eq!(layered.hits(rect(45., 45., 55., 55.)), [Node(e)]);
            let all = scene.hits(rect(-1., -1., 101., 101.));
            let mut set = Selection::default();
            set.combine(all.clone(), Combine::Replace);
            assert_eq!(set.primary(), Some(Node(e)));
            set.combine([Node(e)], Combine::Toggle);
            assert_eq!(set.primary(), Some(Link(c)));
            set.combine([Node(d)], Combine::Add);
            set.combine([Link(a), Node(d)], Combine::Subtract);
            assert_eq!(set.links().collect::<Vec<_>>(), [b, c]);
            set.promote(Link(b));
            assert_eq!(set.primary(), Some(Link(b)));
        }
        inv.remove(1);
        assert_ne!(inv.announce(1), a);
    }

    #[test]
    fn alignment_distribution_mixed_history_and_stale_group() {
        let mut inv = Inventory::new(1);
        let keys = [1, 2, 3, 4, 5, 6].map(|id| node(&mut inv, id));
        for n in 1..6 {
            for row in 0..n {
                add(
                    &mut inv,
                    10 * n + row,
                    Facts::Port {
                        node: Some(n),
                        local_id: Some(row),
                        name: None,
                        direction: Direction::Input,
                        channel: None,
                        format: None,
                        media: None,
                        physical: None,
                        monitor: None,
                        alsa_card: None,
                    },
                );
            }
        }
        let g = snapshot(&inv);
        let mut w = Workspace::default();
        w.sync(&g, SIZE);
        for (i, k) in keys.iter().enumerate() {
            let x = [0., 0., 800., 1200., 2200., 2400.][i];
            w.positions.insert(*k, [x, x]);
        }
        w.selected.combine(
            keys[..5].iter().copied().map(Member::Node),
            Combine::Replace,
        );
        w.selected
            .combine([Member::Link(inv.announce(100))], Combine::Add);
        let original = w.positions.clone();
        for axis in 0..2 {
            let size = |i: usize| [CARD_WIDTH, height(&g.cards[i])][axis];
            for fraction in [0., 0.5, 1.] {
                w.arrange(&g, Arrange::Align(axis, fraction));
                let edge = |i: usize| w.positions[&keys[i]][axis] + fraction * size(i);
                for i in 0..5 {
                    assert_eq!(edge(i), edge(4));
                    assert_eq!(
                        w.positions[&keys[i]][1 - axis],
                        original[&keys[i]][1 - axis]
                    );
                }
                assert!(w.layout_edit(&g, Arrange::Distribute(axis)).is_err());
                assert_eq!(w.positions[&keys[5]], original[&keys[5]]);
                let aligned = w.positions.clone();
                w.undo();
                assert_eq!(w.positions, original);
                w.redo();
                assert_eq!(w.positions, aligned);
                w.undo();
            }
            w.arrange(&g, Arrange::Distribute(axis));
            let gap =
                |i: usize| w.positions[&keys[i + 1]][axis] - w.positions[&keys[i]][axis] - size(i);
            for i in 1..4 {
                assert!((gap(i) - gap(0)).abs() < 0.001);
            }
            for i in [0, 4, 5] {
                assert_eq!(w.positions[&keys[i]], original[&keys[i]]);
            }
            let distributed = w.positions.clone();
            w.undo();
            assert_eq!(w.positions, original);
            w.redo();
            assert_eq!(w.positions, distributed);
            w.undo();
        }
        for _ in 0..105 {
            w.move_start([0., 0.]);
            w.motion([12., 8.]);
            w.release();
        }
        assert_eq!(w.undo.len(), 100);
        assert!(!w.can_redo());
        let last = w.positions[&keys[0]];
        w.positions.remove(&keys[1]);
        w.undo();
        assert!(w.stale_history);
        assert_eq!(w.positions[&keys[0]], last);
    }
}
