//! Per-branch sample alignment. Only Plan::inherit and sample processing run on audio.
use crate::{
    dsp::{Id, Rack},
    network::{Network, Pin},
    plugins::{Instance, RN, Result},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_DELAY: u32 = 192_000;
const BUDGET: usize = 1_048_576; // f64 samples across one prepared rack
const FADE: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Join {
    Cable(Pin),
    Main(Id),
    Mixer(Id),
}
impl Join {
    pub fn id(self) -> Id {
        match self {
            Self::Cable(p) => p.0,
            Self::Main(k) | Self::Mixer(k) => k,
        }
    }
    pub fn remap(&mut self, f: &impl Fn(Id) -> Id) {
        match self {
            Self::Cable(p) => p.0 = f(p.0),
            Self::Main(k) | Self::Mixer(k) => *k = f(*k),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    Frames(Id, u32),
    Port(Id, usize),
    Off(Join),
    Delay(Join, Pin, u32),
}
impl Rule {
    pub fn target(self) -> Id {
        match self {
            Self::Frames(k, _) | Self::Port(k, _) => k,
            Self::Off(j) | Self::Delay(j, ..) => j.id(),
        }
    }
    pub fn remap(&mut self, f: impl Fn(Id) -> Id) {
        match self {
            Self::Frames(k, _) | Self::Port(k, _) => *k = f(*k),
            Self::Off(j) => j.remap(&f),
            Self::Delay(j, p, _) => {
                j.remap(&f);
                p.0 = f(p.0)
            }
        }
    }
    pub fn conflicts(self, other: Self) -> bool {
        match (self, other) {
            (Self::Frames(k, _) | Self::Port(k, _), Self::Frames(l, _) | Self::Port(l, _)) => {
                k == l
            }
            (Self::Delay(j, p, _), Self::Delay(k, q, _)) => j == k && p == q,
            (Self::Off(j), Self::Off(k) | Self::Delay(k, ..))
            | (Self::Delay(j, ..), Self::Off(k)) => j == k,
            _ => false,
        }
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Age {
    #[default]
    Empty,
    Known(u32),
    Unknown,
    Mixed,
}
impl Age {
    pub fn plus(self, x: u32) -> Self {
        match self {
            Self::Known(v) => v.checked_add(x).map_or(Self::Unknown, Self::Known),
            other => other,
        }
    }
    pub fn frames(self) -> Option<u32> {
        if let Self::Known(x) = self {
            Some(x)
        } else {
            None
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub frames: Option<u32>,
    pub source: String,
    pub effective: Option<u32>,
    pub overridden: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Branch {
    pub from: Pin,
    pub arrival: Age,
    pub delay: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Merge {
    pub join: Join,
    pub branches: Vec<Branch>,
    pub total: Age,
    pub mode: String,
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Summary {
    pub reports: BTreeMap<Id, Report>,
    pub merges: Vec<Merge>,
    pub outputs: Vec<Age>,
}
#[derive(Default)]
struct Ring {
    samples: Vec<f64>,
    pos: usize,
}
impl Ring {
    fn sample(&mut self, x: f64) -> f64 {
        if self.samples.is_empty() {
            return x;
        }
        let y = self.samples[self.pos];
        self.samples[self.pos] = x;
        self.pos += 1;
        if self.pos == self.samples.len() {
            self.pos = 0
        }
        y
    }
}
#[derive(Default)]
struct Line {
    copied: bool,
    ring: Ring,
    old: Ring,
    left: usize,
}
impl Line {
    fn sample(&mut self, x: f64) -> f64 {
        let y = self.ring.sample(x);
        if self.left == 0 {
            return y;
        }
        let prev = self.old.sample(x);
        self.left -= 1;
        y + (prev - y) * (self.left.min(FADE) as f64 / FADE as f64)
    }
}
#[derive(Default)]
pub struct Plan {
    pub summary: Summary,
    rules: Vec<Rule>,
    keys: BTreeMap<(Join, Pin), usize>,
    lines: Vec<Line>,
    used: usize,
    preview: bool,
    pub(crate) graph: Vec<Vec<usize>>,
    pub(crate) taps: Vec<usize>,
    pub(crate) dry: Vec<usize>,
    legacy: Vec<Vec<(usize, usize, bool)>>,
    saved: Vec<Vec<f32>>,
}
pub const NONE: usize = usize::MAX;
pub const UNREPORTED: u32 = u32::MAX;
pub const INVALID: u32 = u32::MAX - 1;
pub fn sample_count(x: f64) -> u32 {
    if x.is_finite() && (0.0..=MAX_DELAY as f64).contains(&x) && x.fract() == 0. {
        x as u32
    } else {
        INVALID
    }
}
pub fn control(p: &Instance, rule: Option<Rule>) -> Option<usize> {
    if p.plugin.modern() {
        return None;
    }
    let eligible = |i: usize| {
        p.plugin.ports.get(i).is_some_and(|b| !b.input && !b.audio)
            && p.plugin
                .metadata
                .as_ref()
                .is_none_or(|m| m.pins[i].kind == "control")
    };
    if let Some(Rule::Port(_, i)) = rule {
        return eligible(i).then_some(i);
    }
    if let Some(m) = &p.plugin.metadata {
        return m
            .pins
            .iter()
            .enumerate()
            .position(|(i, b)| eligible(i) && b.designation.ends_with("#latency"));
    }
    let mut it = p.plugin.ports.iter().enumerate().filter(|(i, b)| {
        eligible(*i)
            && matches!(
                b.name.trim().to_ascii_lowercase().as_str(),
                "latency" | "_latency" | "latency (samples)" | "latency (frames)"
            )
    });
    let i = it.next()?.0;
    it.next().is_none().then_some(i)
}
pub fn rule(g: Option<&Network>, id: Id) -> Option<Rule> {
    let g = g?;
    g.timing
        .iter()
        .copied()
        .find(|r| matches!(*r,Rule::Frames(k,_)|Rule::Port(k,_) if k==id))
        .or_else(|| {
            g.nodes.iter().find_map(|n| {
                if let crate::network::Kind::Rack(sub) = &n.kind {
                    rule(Some(sub), id)
                } else {
                    None
                }
            })
        })
}
pub fn report(p: &Instance, choice: Option<Rule>, raw: u32) -> Report {
    let frames = (raw <= MAX_DELAY).then_some(raw);
    let suspect = frames == Some(0)
        && (p.plugin.label == RN
            || p.plugin.name.to_lowercase().contains("rnnoise")
            || p.plugin.label.contains("noise-suppression-for-voice"));
    let source = if suspect {
        "Unreliable zero · RNNoise"
    } else if raw == UNREPORTED {
        "Unreported"
    } else if frames.is_none() {
        "Invalid report"
    } else if matches!(choice, Some(Rule::Port(..))) {
        "Mapped control"
    } else if p.plugin.metadata.is_none() {
        "Inferred control"
    } else {
        "Reported"
    };
    let effective = if let Some(Rule::Frames(_, v)) = choice {
        Some(v)
    } else {
        frames.filter(|_| !suspect)
    };
    Report {
        frames,
        source: source.into(),
        overridden: matches!(choice, Some(Rule::Frames(..))),
        effective,
    }
}
impl Plan {
    pub fn build(r: &Rack, g: Option<&Network>, ps: &[Instance], values: &[u32]) -> Result<Self> {
        Self::compile(r, g, ps, values, false)
    }
    pub fn preview(r: &Rack, g: &Network, ps: &[Instance]) -> Result<Summary> {
        Ok(Self::compile(r, Some(g), ps, &[], true)?.summary)
    }
    fn compile(
        r: &Rack,
        g: Option<&Network>,
        ps: &[Instance],
        values: &[u32],
        preview: bool,
    ) -> Result<Self> {
        let mut t = Self {
            preview,
            ..Self::default()
        };
        fn collect(g: &Network, v: &mut Vec<Rule>) {
            v.extend(&g.timing);
            for n in &g.nodes {
                if let crate::network::Kind::Rack(child) = &n.kind {
                    collect(child, v)
                }
            }
        }
        if let Some(g) = g {
            collect(g, &mut t.rules)
        }
        for (i, p) in ps.iter().enumerate() {
            t.summary.reports.insert(
                p.id,
                report(
                    p,
                    rule(g, p.id),
                    values.get(i).copied().unwrap_or(UNREPORTED),
                ),
            );
        }
        let mut wet = vec![Age::Known(0); r.inputs.len()];
        if let Some(g) = g {
            wet = g.compile(r, ps)?.timing(g, &mut t, ps, &wet);
        } else {
            for p in ps {
                let lane = |id| r.inputs.iter().position(|x| x.port.id == id);
                let ins: Vec<_> = p
                    .inputs
                    .iter()
                    .map(|x| x.and_then(lane).map_or(Age::Empty, |i| wet[i]))
                    .collect();
                let (age, lines) = t.plugin(p, &ins);
                let mut ins = vec![];
                for (&x, l) in p.inputs.iter().zip(lines) {
                    if let Some(k) = x
                        && let Some(i) = lane(k)
                        && !ins.iter().any(|&(j, _, _)| i == j)
                        && l != NONE
                    {
                        ins.push((i, l, !p.outputs.contains(&k)))
                    }
                }
                t.saved.resize_with(t.saved.len().max(ins.len()), || {
                    vec![0.; crate::dsp::MAX_FRAMES]
                });
                t.legacy.push(ins);
                for &o in &p.outputs {
                    wet[lane(o).ok_or("Missing return")?] = age
                }
            }
        }
        crate::dsp::mixer_timing(r, &wet, &mut t)?;
        Ok(t)
    }
    pub(crate) fn plugin(&mut self, p: &Instance, inputs: &[Age]) -> (Age, Vec<usize>) {
        let mut main = vec![];
        for (i, (k, _)) in p
            .plugin
            .ports
            .iter()
            .enumerate()
            .filter(|(_, b)| b.audio && b.input)
            .enumerate()
        {
            if p.plugin
                .metadata
                .as_ref()
                .is_some_and(|m| m.pins[k].group == "sidechain")
            {
                continue;
            }
            main.push((Pin(p.id, i), inputs[i]));
        }
        let (age, lines) = self.join(Join::Main(p.id), &main);
        let age = if p.plugin.midi() && age == Age::Empty {
            Age::Known(0)
        } else {
            age
        };
        let mut by_pin = vec![NONE; inputs.len()];
        for ((pin, _), l) in main.iter().zip(lines) {
            by_pin[pin.1] = l
        }
        let age = match (age, self.summary.reports[&p.id].effective) {
            (Age::Empty, _) => Age::Empty,
            (Age::Mixed, _) => Age::Mixed,
            (_, Some(n)) => age.plus(n),
            _ => Age::Unknown,
        };
        (age, by_pin)
    }
    pub(crate) fn join(&mut self, j: Join, xs: &[(Pin, Age)]) -> (Age, Vec<usize>) {
        self.join_in(None, j, xs)
    }
    pub(crate) fn join_in(
        &mut self,
        scope: Option<&Network>,
        j: Join,
        xs: &[(Pin, Age)],
    ) -> (Age, Vec<usize>) {
        // Parent and child can address opposite sides of the same node at
        // index zero. A cable override is local to its owning graph.
        let rules = scope.map_or(&self.rules, |g| &g.timing);
        let off = rules.contains(&Rule::Off(j));
        let manual = rules.iter().any(
            |r| matches!(r,Rule::Delay(k,p,_) if *k==j && xs.iter().any(|(source,_)|source==p)),
        );
        let uncertain = xs
            .iter()
            .any(|(_, a)| matches!(a, Age::Mixed | Age::Unknown));
        let target = xs.iter().filter_map(|(_, a)| a.frames()).max().unwrap_or(0);
        let mut branches: Vec<_> = xs
            .iter()
            .map(|&(pin, a)| {
                let delay = if off || a == Age::Empty {
                    0
                } else if manual {
                    rules
                        .iter()
                        .find_map(|r| match r {
                            Rule::Delay(k, p, v) if *k == j && *p == pin => Some(*v),
                            _ => None,
                        })
                        .unwrap_or(0)
                } else if uncertain {
                    0
                } else {
                    target - a.frames().unwrap_or(target)
                };
                Branch {
                    from: pin,
                    arrival: a,
                    delay,
                }
            })
            .collect();
        let limit = branches.iter().any(|b| b.delay > MAX_DELAY)
            || branches.iter().map(|b| b.delay as usize).sum::<usize>() > BUDGET - self.used;
        let mut lines = vec![];
        let mut total = Age::Empty;
        for b in &mut branches {
            if limit {
                b.delay = 0
            }
            let a = b.arrival.plus(b.delay);
            total = match (total, a) {
                (Age::Empty, x) | (x, Age::Empty) => x,
                (Age::Mixed, _) | (_, Age::Mixed) => Age::Mixed,
                (Age::Unknown, _) | (_, Age::Unknown) => Age::Unknown,
                (x, y) if x == y => x,
                _ => Age::Mixed,
            };
            let i = self.lines.len();
            // Delay history follows boundary identities through a swap.
            // Processor pins retain their verified descriptor index.
            let key = if let (Some(g), Join::Cable(to)) = (scope, j) {
                let stable = |pin: Pin, source: bool| {
                    let ports = if pin.0 == g.id {
                        if source { &g.inputs } else { &g.outputs }
                    } else if let Some(crate::network::Kind::Rack(child)) =
                        g.node(pin.0).map(|n| &n.kind)
                    {
                        if source {
                            &child.outputs
                        } else {
                            &child.inputs
                        }
                    } else {
                        return pin;
                    };
                    Pin(ports[pin.1].id, 0)
                };
                (Join::Cable(stable(to, false)), stable(b.from, true))
            } else {
                (j, b.from)
            };
            self.keys.insert(key, i);
            let n = b.delay as usize;
            self.used += n;
            self.lines.push(Line {
                ring: Ring {
                    samples: if self.preview { vec![] } else { vec![0.; n] },
                    pos: 0,
                },
                ..Default::default()
            });
            lines.push(i)
        }
        if xs.len() > 1 || manual || off {
            let mode = if limit {
                "Over budget"
            } else if off {
                "Off"
            } else if manual {
                "Manual"
            } else if uncertain {
                "Unaligned"
            } else {
                "Auto"
            };
            self.summary.merges.push(Merge {
                join: j,
                branches,
                total,
                mode: mode.into(),
            });
        }
        (total, lines)
    }
    // Move ownership only. History that is still audible stays in the outgoing
    // tap until the replacement has filled and the two reads have crossfaded.
    pub fn inherit(&mut self, old: &mut Self) {
        for (key, &i) in &self.keys {
            let Some(&k) = old.keys.get(key) else {
                continue;
            };
            let (a, b) = (&mut self.lines[i], &mut old.lines[k]);
            if a.ring.samples.len() == b.ring.samples.len() {
                std::mem::swap(a, b)
            } else {
                std::mem::swap(
                    &mut a.old,
                    if b.left > FADE {
                        &mut b.old
                    } else {
                        &mut b.ring
                    },
                );
                a.left = a.ring.samples.len() + FADE;
            }
        }
    }
    pub fn settling(&self) -> bool {
        self.lines.iter().any(|l| l.left != 0)
    }
    #[inline]
    pub(crate) fn sample(&mut self, i: usize, x: f64) -> f64 {
        if i == NONE {
            return x;
        }
        let line = &mut self.lines[i];
        line.sample(x)
    }
    pub fn legacy_inputs(&mut self, i: usize, lanes: &mut [Vec<f32>], n: usize) {
        for (slot, &(lane, index, restore)) in self.legacy[i].iter().enumerate() {
            let line = &mut self.lines[index];
            line.copied = line.left > 0 || !line.ring.samples.is_empty();
            if line.copied {
                if restore {
                    self.saved[slot][..n].copy_from_slice(&lanes[lane][..n]);
                }
                for x in &mut lanes[lane][..n] {
                    *x = line.sample(*x as f64) as f32
                }
            }
        }
    }
}
impl Plan {
    pub fn restore_inputs(&mut self, i: usize, lanes: &mut [Vec<f32>], n: usize) {
        for (slot, &(lane, index, restore)) in self.legacy[i].iter().enumerate() {
            if restore && self.lines[index].copied {
                lanes[lane][..n].copy_from_slice(&self.saved[slot][..n])
            }
        }
    }
    pub(crate) fn plane(&mut self, i: usize, plane: &mut [f32]) {
        if i == NONE {
            return;
        }
        let line = &mut self.lines[i];
        if line.left == 0 && line.ring.samples.is_empty() {
            return;
        }
        for x in plane {
            *x = line.sample(*x as f64) as f32
        }
    }
}

#[cfg(test)]
mod tests;
