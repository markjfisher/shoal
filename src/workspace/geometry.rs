//! Screen-space marquee tests. Split the query around opaque bodies before
//! intersecting it with the flattened stroke, including rounded segment ends.
use super::{Member, Point};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds(pub Point, pub Point);
impl Bounds {
    fn intersection(self, other: Self) -> Option<Self> {
        let min = [0, 1].map(|i| self.0[i].max(other.0[i]));
        let max = [0, 1].map(|i| self.1[i].min(other.1[i]));
        (min[0] < max[0] && min[1] < max[1]).then_some(Self(min, max))
    }
    fn subtract(mut self, cover: Self, out: &mut Vec<Self>) {
        let Some(overlap) = self.intersection(cover) else {
            out.push(self);
            return;
        };
        for i in 0..2 {
            if self.0[i] < overlap.0[i] {
                let mut part = self;
                part.1[i] = overlap.0[i];
                out.push(part);
                self.0[i] = overlap.0[i];
            }
            if self.1[i] > overlap.1[i] {
                let mut part = self;
                part.0[i] = overlap.1[i];
                out.push(part);
                self.1[i] = overlap.1[i];
            }
        }
    }
    fn stroke(self, a: Point, b: Point, r: f32) -> bool {
        let delta = [0, 1].map(|i| b[i] - a[i]);
        let (mut lo, mut hi) = (0f32, 1f32);
        for i in 0..2 {
            if a[i].min(b[i]) > self.1[i] + r || a[i].max(b[i]) < self.0[i] - r {
                return false;
            }
            if delta[i] != 0. {
                let u = (self.0[i] - a[i]) / delta[i];
                let v = (self.1[i] - a[i]) / delta[i];
                lo = lo.max(u.min(v));
                hi = hi.min(u.max(v));
            }
        }
        if lo <= hi && delta[0] != 0. && delta[1] != 0. {
            return true;
        }
        let dist = |a: Point, b: Point| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2);
        let len = dist(a, b).max(f32::MIN_POSITIVE);
        for p in [a, b] {
            if dist(p, [0, 1].map(|i| p[i].clamp(self.0[i], self.1[i]))) <= r * r {
                return true;
            }
        }
        for x in [self.0[0], self.1[0]] {
            for y in [self.0[1], self.1[1]] {
                let t = (((x - a[0]) * delta[0] + (y - a[1]) * delta[1]) / len).clamp(0., 1.);
                if dist([x, y], [0, 1].map(|i| a[i] + t * delta[i])) <= r * r {
                    return true;
                }
            }
        }
        false
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct SceneGeometry {
    pub nodes: Vec<(Member, Bounds)>,
    pub wires: Vec<(Member, Vec<Point>)>,
    // Both lists are back to front. Raised cables pass over background
    // cards, but are covered by the moved cards themselves.
    pub front_nodes: usize,
    pub front_wires: usize,
    pub radius: f32,
}

impl SceneGeometry {
    pub fn hits(&self, query: Bounds) -> Vec<Member> {
        let mut open = vec![query];
        let mut hits = Vec::new();
        let (back, front) = self.nodes.split_at(self.nodes.len() - self.front_nodes);
        let (lower, upper) = self.wires.split_at(self.wires.len() - self.front_wires);
        for (cards, wires) in [(front, upper), (back, lower)] {
            for &(key, body) in cards.iter().rev() {
                if open.iter().any(|b| b.intersection(body).is_some()) {
                    hits.push(key);
                    let mut next = vec![];
                    for part in open {
                        part.subtract(body, &mut next);
                    }
                    open = next;
                }
            }
            for (key, path) in wires.iter().rev() {
                if path
                    .windows(2)
                    .any(|p| open.iter().any(|b| b.stroke(p[0], p[1], self.radius)))
                {
                    hits.push(*key);
                }
            }
        }
        hits.reverse();
        hits
    }
}
