//! A scope owns its cables. Its ID is a source inside (declared inputs)
//! and a sink inside (declared outputs). Outside, directions are reversed.
//! Port indices refer only to the immutable ordered signature of a node.
use crate::{
    dsp::{Id, MAX_FRAMES, MAX_PORTS, Port, Rack},
    plugins::{Instance, MAX_INSTANCES, Result},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
pub const DEPTH: usize = 4;
pub const CHILDREN: usize = 64;
pub const VERTICES: usize = 256;
pub const CABLES: usize = 1024;
pub const PLANES: usize = 2048;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
pub struct Pin(pub Id, pub usize);
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cable {
    pub from: Pin,
    pub to: Pin,
    pub weight: f32,
}
impl Cable {
    pub fn unity(from: Pin, to: Pin) -> Self {
        Self {
            from,
            to,
            weight: 1.,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum Kind {
    Gain(f32),
    Mix,
    Plugin,
    Rack(Box<Network>),
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: Id,
    pub name: String,
    pub kind: Kind,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Network {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timing: Vec<crate::latency::Rule>,
    pub id: Id,
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
    pub nodes: Vec<Node>,
    pub cables: Vec<Cable>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub positions: BTreeMap<Id, [f32; 2]>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Template {
    pub version: u8,
    pub root: Node,
    pub processors: Vec<Instance>,
}
pub type Fresh<'a> = dyn FnMut() -> Result<Id> + 'a;

impl Network {
    pub fn migrate(r: &Rack, processors: &mut [Instance]) -> Result<Self> {
        let inputs: Vec<_> = r.inputs.iter().map(|i| i.port.clone()).collect();
        let mut lanes: HashMap<_, _> = inputs
            .iter()
            .enumerate()
            .map(|(n, i)| (i.id, Pin(r.id, n)))
            .collect();
        let mut g = Self {
            id: r.id,
            outputs: inputs.clone(),
            inputs,
            nodes: vec![],
            cables: vec![],
            timing: vec![],
            positions: BTreeMap::new(),
        };
        for p in processors {
            p.validate(r)?;
            g.nodes.push(Node {
                id: p.id,
                name: p.plugin.name.clone(),
                kind: Kind::Plugin,
            });
            for (n, k) in p.inputs.drain(..).enumerate() {
                if let Some(k) = k {
                    g.cables.push(Cable::unity(lanes[&k], Pin(p.id, n)))
                }
            }
            for (n, k) in p.outputs.drain(..).enumerate() {
                lanes.insert(k, Pin(p.id, n));
            }
        }
        for (i, b) in g.inputs.iter().enumerate() {
            g.cables.push(Cable::unity(lanes[&b.id], Pin(g.id, i)));
        }
        Ok(g)
    }
    pub fn scope(&self, key: Id) -> Option<&Self> {
        if self.id == key {
            return Some(self);
        }
        self.nodes.iter().find_map(|n| {
            if let Kind::Rack(g) = &n.kind {
                g.scope(key)
            } else {
                None
            }
        })
    }
    pub fn scope_mut(&mut self, key: Id) -> Option<&mut Self> {
        if self.id == key {
            return Some(self);
        }
        self.nodes.iter_mut().find_map(|n| {
            if let Kind::Rack(g) = &mut n.kind {
                g.scope_mut(key)
            } else {
                None
            }
        })
    }
    pub fn node(&self, key: Id) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == key)
    }
    pub fn plugin_ids(&self, out: &mut Vec<Id>) {
        for n in &self.nodes {
            match &n.kind {
                Kind::Plugin => out.push(n.id),
                Kind::Rack(g) => g.plugin_ids(out),
                _ => (),
            }
        }
    }
    pub fn connect(&mut self, from: Pin, to: Pin, fresh: &mut Fresh) -> Result<()> {
        if self.cables.iter().any(|e| e.from == from && e.to == to) {
            return Ok(());
        }
        if let Some(parent) = self
            .cables
            .iter()
            .find(|e| e.to == to && e.weight == 1.)
            .map(|e| e.from)
            && self
                .node(parent.0)
                .is_some_and(|n| matches!(n.kind, Kind::Mix))
            && self.cables.iter().filter(|e| e.from == parent).count() == 1
            && self
                .node(to.0)
                .is_some_and(|n| !matches!(n.kind, Kind::Mix))
        {
            if !self.cables.iter().any(|e| e.from == from && e.to == parent) {
                self.cables.push(Cable::unity(from, parent))
            }
            return Ok(());
        }
        if self
            .node(to.0)
            .is_some_and(|n| !matches!(n.kind, Kind::Mix))
            && let Some(prev) = self.cables.iter_mut().find(|e| e.to == to)
        {
            let id = fresh()?;
            self.nodes.push(Node {
                id,
                name: "Mix".into(),
                kind: Kind::Mix,
            });
            prev.to = Pin(id, 0);
            self.cables.push(Cable::unity(from, Pin(id, 0)));
            self.cables.push(Cable::unity(Pin(id, 0), to));
        } else {
            self.cables.push(Cable::unity(from, to))
        }
        Ok(())
    }
    pub fn remove(&mut self, ids: &HashSet<Id>) {
        self.nodes.retain(|n| !ids.contains(&n.id));
        self.cables
            .retain(|e| !ids.contains(&e.from.0) && !ids.contains(&e.to.0));
        self.timing.retain(|r| {
            !ids.contains(&r.target())
                && !matches!(r,crate::latency::Rule::Delay(_,from,_) if ids.contains(&from.0))
        });
        self.positions.retain(|id, _| !ids.contains(id));
    }
    pub fn insert(&mut self, node: Node, on: Option<usize>) -> Result<()> {
        if let Some(i) = on {
            let e = self.cables.get_mut(i).ok_or("Stale cable")?;
            let input = e.from;
            e.from = Pin(node.id, 0);
            use crate::latency::{Join, Rule};
            for rule in &mut self.timing {
                if let Rule::Delay(Join::Cable(to), from, _) = rule
                    && *to == e.to
                    && *from == input
                {
                    *from = e.from;
                }
            }
            self.cables.push(Cable::unity(input, Pin(node.id, 0)));
        }
        self.nodes.push(node);
        Ok(())
    }
    pub fn group(
        &mut self,
        ids: &HashSet<Id>,
        name: String,
        merge: bool,
        fresh: &mut Fresh,
    ) -> Result<Id> {
        if ids.is_empty() || ids.iter().any(|id| self.node(*id).is_none()) {
            return Err("Select processors".into());
        }
        let key = fresh()?;
        let mut child = Self {
            id: key,
            nodes: vec![],
            inputs: vec![],
            outputs: vec![],
            cables: vec![],
            timing: vec![],
            positions: BTreeMap::new(),
        };
        let mut outside = vec![];
        let mut incoming = HashMap::new();
        let mut outgoing = HashMap::new();
        let mut sums = HashMap::new();
        // Only lift complete sums. Keeping a partial sum in the parent preserves
        // both floating-point association and the order of unrelated contributors.
        for e in &self.cables {
            if merge
                && e.to.0 == self.id
                && ids.contains(&e.from.0)
                && self
                    .cables
                    .iter()
                    .filter(|a| a.to == e.to)
                    .all(|a| ids.contains(&a.from.0))
            {
                sums.insert(e.to, true);
            }
        }
        for mut e in self.cables.drain(..) {
            match (ids.contains(&e.from.0), ids.contains(&e.to.0)) {
                (true, true) => child.cables.push(e),
                (false, false) => outside.push(e),
                (false, true) => {
                    let n = if let Some(n) = incoming.get(&e.from) {
                        *n
                    } else {
                        let n = child.inputs.len();
                        child.inputs.push(Port {
                            id: fresh()?,
                            label: format!("In {}", n + 1),
                            channel: None,
                        });
                        incoming.insert(e.from, n);
                        outside.push(Cable::unity(e.from, Pin(key, n)));
                        n
                    };
                    e.from = Pin(key, n);
                    child.cables.push(e)
                }
                (true, false) => {
                    let sum = sums.contains_key(&e.to);
                    let k = (sum, if sum { e.to } else { e.from });
                    let n = if let Some(n) = outgoing.get(&k) {
                        *n
                    } else {
                        let n = child.outputs.len();
                        child.outputs.push(Port {
                            id: fresh()?,
                            label: format!("Out {}", n + 1),
                            channel: None,
                        });
                        outgoing.insert(k, n);
                        if sum {
                            outside.push(Cable::unity(Pin(key, n), e.to))
                        } else {
                            child.cables.push(Cable::unity(e.from, Pin(key, n)))
                        }
                        n
                    };
                    if sum {
                        e.to = Pin(key, n);
                        child.cables.push(e)
                    } else {
                        e.from = Pin(key, n);
                        outside.push(e)
                    }
                }
            }
        }
        self.cables = outside;
        let (inside, remaining) = std::mem::take(&mut self.nodes)
            .into_iter()
            .partition(|n| ids.contains(&n.id));
        child.nodes = inside;
        let mut moved = HashMap::new();
        for i in 0..child.outputs.len() {
            let sink = Pin(key, i);
            if child.cables.iter().filter(|e| e.to == sink).count() > 1 {
                let id = fresh()?;
                for (&(sum, to), &index) in &outgoing {
                    if sum && index == i {
                        moved.insert(to, Pin(id, 0));
                    }
                }
                child.nodes.push(Node {
                    id,
                    name: "Mix".into(),
                    kind: Kind::Mix,
                });
                for e in &mut child.cables {
                    if e.to == sink {
                        e.to = Pin(id, 0)
                    }
                }
                child.cables.push(Cable::unity(Pin(id, 0), sink));
            }
        }
        self.nodes = remaining;
        use crate::latency::{Join, Rule};
        self.timing.retain_mut(|r| {
            let mut inside = ids.contains(&r.target());
            if let Rule::Off(Join::Cable(to)) | Rule::Delay(Join::Cable(to), ..) = r
                && let Some(&mix) = moved.get(to)
            {
                *to = mix;
                inside = true;
            }
            if let Rule::Delay(Join::Cable(_), pin, _) = r {
                let index = if inside {
                    incoming.get(pin)
                } else {
                    outgoing.get(&(false, *pin))
                };
                if let Some(&i) = index {
                    *pin = Pin(key, i)
                }
            }
            if inside {
                child.timing.push(*r);
                false
            } else {
                true
            }
        });
        for id in ids {
            if let Some(pos) = self.positions.remove(id) {
                child.positions.insert(*id, pos);
            }
        }
        self.nodes.push(Node {
            id: key,
            name,
            kind: Kind::Rack(Box::new(child)),
        });
        Ok(key)
    }
    /// Rewrite both sides by UUID. A reordered pin must not steal
    /// cables from the port previously occupying its slot.
    /// Translate every use of the old signature before changing either side.
    /// The caller operates on a private candidate, never a published graph.
    fn translate(
        &mut self,
        key: Id,
        sources: &[Option<usize>],
        sinks: &[Option<usize>],
    ) -> Result<()> {
        use crate::latency::{Join, Rule};
        let patch = |pin: &mut Pin, map: &[Option<usize>], kind: &str| -> Result<()> {
            if pin.0 == key {
                pin.1 = map.get(pin.1).copied().flatten().ok_or_else(|| {
                    format!(
                        "Disconnect {kind} at pin {} in rack {} before removal",
                        pin.1 + 1,
                        self.id
                    )
                })?;
            }
            Ok(())
        };
        for e in &mut self.cables {
            patch(&mut e.from, sources, "source cable")?;
            patch(&mut e.to, sinks, "destination cable")?;
        }
        for rule in &mut self.timing {
            if let Rule::Off(Join::Cable(to)) | Rule::Delay(Join::Cable(to), ..) = rule {
                patch(to, sinks, "timing override")?;
            }
            if let Rule::Delay(Join::Cable(_), from, _) = rule {
                patch(from, sources, "delay override")?;
            }
        }
        Ok(())
    }
    fn indices(old: &[Port], new: &[Port]) -> Vec<Option<usize>> {
        old.iter()
            .map(|p| new.iter().position(|q| q.id == p.id))
            .collect()
    }
    pub fn reshape(&mut self, inputs: Vec<Port>, outputs: Vec<Port>) -> Result<()> {
        let left = Self::indices(&self.inputs, &inputs);
        let right = Self::indices(&self.outputs, &outputs);
        let mut next = self.clone();
        next.translate(self.id, &left, &right)?;
        next.inputs = inputs;
        next.outputs = outputs;
        *self = next;
        Ok(())
    }
    pub fn boundary(&mut self, key: Id, inputs: Vec<Port>, outputs: Vec<Port>) -> Result<()> {
        let Some(Node {
            kind: Kind::Rack(prev),
            ..
        }) = self.node(key)
        else {
            return Err("Unknown child".into());
        };
        let left = Self::indices(&prev.inputs, &inputs);
        let right = Self::indices(&prev.outputs, &outputs);
        let mut next = self.clone();
        next.translate(key, &right, &left)?;
        next.scope_mut(key).unwrap().reshape(inputs, outputs)?;
        *self = next;
        Ok(())
    }
    fn remap_sources(&mut self, key: Id, map: impl Fn(usize) -> Option<Pin>) {
        use crate::latency::{Join, Rule};
        self.timing.retain_mut(|r| {
            if let Rule::Delay(Join::Cable(_), pin, _) = r
                && pin.0 == key
            {
                let Some(next) = map(pin.1) else { return false };
                *pin = next;
            }
            true
        })
    }
    pub fn ungroup(&mut self, key: Id, fresh: &mut Fresh) -> Result<()> {
        let Some(Node {
            kind: Kind::Rack(mut g),
            ..
        }) = self.node(key).cloned()
        else {
            return Err("Choose a child rack".into());
        };
        // Materialize sums at both sides so that a disconnected inlet remains
        // silence and a weighted boundary never changes evaluation order.
        let mut bridges = vec![];
        let mut ids = vec![];
        for ports in [&g.inputs, &g.outputs] {
            let mut side = vec![];
            for port in ports {
                let id = fresh()?;
                side.push(id);
                bridges.push(Node {
                    id,
                    name: port.label.clone(),
                    kind: Kind::Mix,
                })
            }
            ids.push(side);
        }
        for e in &mut self.cables {
            if e.from.0 == key {
                e.from = Pin(ids[1][e.from.1], 0)
            }
            if e.to.0 == key {
                e.to = Pin(ids[0][e.to.1], 0)
            }
        }
        self.remap_sources(key, |i| ids[1].get(i).map(|&k| Pin(k, 0)));
        g.remap_sources(key, |i| ids[0].get(i).map(|&k| Pin(k, 0)));
        for mut e in g.cables {
            if e.from.0 == key {
                e.from = Pin(ids[0][e.from.1], 0)
            }
            if e.to.0 == key {
                e.to = Pin(ids[1][e.to.1], 0)
            }
            self.cables.push(e)
        }
        self.remove(&HashSet::from([key]));
        self.nodes.extend(g.nodes);
        self.nodes.extend(bridges);
        self.positions.extend(g.positions);
        self.timing.extend(g.timing);
        Ok(())
    }
}
impl Template {
    pub fn validate(&self) -> Result<()> {
        if self.version != 1
            || self.processors.len() > MAX_INSTANCES
            || !valid_name(&self.root.name)
        {
            return Err("Invalid rack snapshot".into());
        }
        let mut keys = HashSet::new();
        for p in &self.processors {
            if !keys.insert(p.id) || !p.inputs.is_empty() || !p.outputs.is_empty() {
                return Err("Malformed instance in snapshot".into());
            }
            p.validate_controls()?;
        }
        let Kind::Rack(child) = &self.root.kind else {
            return Err("Expected rack snapshot".into());
        };
        if child.id != self.root.id || child.inputs.len() > MAX_PORTS {
            return Err("Invalid boundary".into());
        }
        let mut c = Compiler {
            planes: 1,
            vertices: 1,
            children: 1,
            ..Default::default()
        };
        c.ids.insert(child.id);
        c.scope(child, &self.processors, &vec![0; child.inputs.len()], 1)?;
        if c.plugins != self.processors.len() || c.planes + c.width > PLANES {
            return Err("Inconsistent or oversized snapshot".into());
        }
        Ok(())
    }

    pub fn copy(&self, fresh: &mut Fresh) -> Result<Self> {
        fn remap(node: &mut Node, keys: &mut HashMap<Id, Id>, fresh: &mut Fresh) -> Result<()> {
            let old = node.id;
            node.id = fresh()?;
            keys.insert(old, node.id);
            if let Kind::Rack(g) = &mut node.kind {
                g.id = node.id;
                for p in g.inputs.iter_mut().chain(&mut g.outputs) {
                    p.id = fresh()?
                }
                for child in &mut g.nodes {
                    remap(child, keys, fresh)?
                }
                for e in &mut g.cables {
                    for pin in [&mut e.from, &mut e.to] {
                        pin.0 = *keys.get(&pin.0).ok_or("Dangling snapshot pin")?
                    }
                }
                for r in &mut g.timing {
                    r.remap(|id| keys.get(&id).copied().unwrap_or(id))
                }
                g.positions = std::mem::take(&mut g.positions)
                    .into_iter()
                    .map(|(id, p)| Ok((*keys.get(&id).ok_or("Stale position")?, p)))
                    .collect::<Result<_>>()?;
            }
            Ok(())
        }
        if self.version != 1 {
            return Err("Unsupported snapshot".into());
        }
        let mut copy = self.clone();
        let mut keys = HashMap::new();
        remap(&mut copy.root, &mut keys, fresh)?;
        for p in &mut copy.processors {
            p.id = *keys.get(&p.id).ok_or("Missing snapshot instance")?
        }
        Ok(copy)
    }
}
enum Step {
    Sum {
        scope: Id,
        to: Pin,
        sources: Vec<Pin>,
        terms: Vec<(usize, f32)>,
        gain: f32,
        dst: usize,
    },
    Plugin {
        index: usize,
        inputs: Vec<usize>,
        start: usize,
        count: usize,
    },
}
#[derive(Default)]
struct Compiler {
    ids: HashSet<Id>,
    children: usize,
    vertices: usize,
    edges: usize,
    steps: Vec<Step>,
    planes: usize,
    width: usize,
    plugins: usize,
}
fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 256 && !name.chars().any(char::is_control)
}
impl Compiler {
    fn scope(
        &mut self,
        g: &Network,
        units: &[Instance],
        inputs: &[usize],
        depth: usize,
    ) -> Result<Vec<usize>> {
        self.vertices += g.nodes.len();
        self.edges += g.cables.len();
        for (value, limit, name) in [
            (depth, DEPTH, "Depth"),
            (self.vertices, VERTICES, "Nodes"),
            (self.edges, CABLES, "Cables"),
            (self.children, CHILDREN, "Children"),
        ] {
            if value > limit {
                return Err(format!("{name} limit {limit} exceeded ({value})"));
            }
        }
        use crate::latency::{MAX_DELAY, Rule};
        if g.timing.len() > CABLES
            || g.timing
                .iter()
                .any(|r| matches!(r,Rule::Delay(_,_,n)|Rule::Frames(_,n) if *n>MAX_DELAY))
        {
            return Err("Timing override exceeds limit".into());
        }
        if g.inputs.len() > MAX_PORTS || g.outputs.len() > MAX_PORTS {
            return Err("Limit 64 pins per side".into());
        }
        if depth != 0 {
            for p in g.inputs.iter().chain(&g.outputs) {
                if !self.ids.insert(p.id)
                    || !valid_name(&p.label)
                    || p.channel.as_ref().is_some_and(|s| !valid_name(s))
                {
                    return Err("Invalid child port".into());
                }
            }
        }
        let mut signatures = HashMap::new();
        for node in &g.nodes {
            if !self.ids.insert(node.id) || !valid_name(&node.name) {
                return Err("Invalid or duplicate processor identity".into());
            }
            let shape = match &node.kind {
                Kind::Gain(x) if x.is_finite() && x.abs() <= 16. => (1, 1, false),
                Kind::Gain(_) => return Err("Gain outside ±16".into()),
                Kind::Mix => (1, 1, true),
                Kind::Rack(child) => {
                    if child.id != node.id {
                        return Err("Mismatched child ID".into());
                    }
                    self.children += 1;
                    (child.inputs.len(), child.outputs.len(), false)
                }
                Kind::Plugin => {
                    let p = units
                        .iter()
                        .find(|p| p.id == node.id)
                        .ok_or("Missing processor")?;
                    self.plugins += 1;
                    (
                        p.plugin.audio(true).count(),
                        p.plugin.audio(false).count(),
                        false,
                    )
                }
            };
            signatures.insert(node.id, shape);
        }
        if g.positions.iter().any(|(id, xy)| {
            !signatures.contains_key(id) || xy.iter().any(|x| !x.is_finite() || x.abs() > 1e6)
        }) {
            return Err("Invalid node position".into());
        }
        let mut seen = HashSet::new();
        let mut feeds = HashMap::<Pin, Vec<&Cable>>::new();
        signatures.insert(g.id, (g.outputs.len(), g.inputs.len(), true));
        for e in &g.cables {
            let &(n, _, mix) = signatures.get(&e.to.0).ok_or("Unknown destination")?;
            let src = signatures.get(&e.from.0).ok_or("Unknown source")?.1;
            if e.from.1 >= src
                || e.to.1 >= n
                || !seen.insert((e.from, e.to))
                || !e.weight.is_finite()
                || e.weight.abs() > 16.
            {
                return Err("Invalid or duplicate cable".into());
            }
            let list = feeds.entry(e.to).or_default();
            if !mix && !list.is_empty() {
                return Err("Use a Mix for multiple sources".into());
            }
            list.push(e);
        }
        let mut slots: HashMap<_, _> = inputs
            .iter()
            .enumerate()
            .map(|(i, s)| (Pin(g.id, i), *s))
            .collect();
        let mut todo: Vec<_> = g.nodes.iter().collect();
        while !todo.is_empty() {
            let pos = todo
                .iter()
                .position(|node| {
                    g.cables
                        .iter()
                        .filter(|e| e.to.0 == node.id)
                        .all(|e| slots.contains_key(&e.from))
                })
                .ok_or("Feedback cycle · choose a downstream input")?;
            let node = todo.remove(pos);
            let (ni, no, _) = signatures[&node.id];
            let mut values = Vec::with_capacity(ni);
            for n in 0..ni {
                let gain = if let Kind::Gain(x) = node.kind { x } else { 1. };
                values.push(self.sum(g.id, feeds.get(&Pin(node.id, n)), &slots, gain));
            }
            let outputs = match &node.kind {
                Kind::Rack(child) => self.scope(child, units, &values, depth + 1)?,
                Kind::Plugin => {
                    let start = self.planes;
                    self.planes += no;
                    self.width = self.width.max(ni.max(no));
                    self.steps.push(Step::Plugin {
                        index: units.iter().position(|p| p.id == node.id).unwrap(),
                        inputs: values,
                        start,
                        count: no,
                    });
                    (start..start + no).collect()
                }
                _ => values,
            };
            for (n, s) in outputs.into_iter().enumerate() {
                slots.insert(Pin(node.id, n), s);
            }
        }
        Ok((0..g.outputs.len())
            .map(|i| self.sum(g.id, feeds.get(&Pin(g.id, i)), &slots, 1.))
            .collect())
    }
    fn sum(
        &mut self,
        scope: Id,
        edges: Option<&Vec<&Cable>>,
        slots: &HashMap<Pin, usize>,
        gain: f32,
    ) -> usize {
        let Some(edges) = edges else { return 0 };
        if edges.len() == 1 && edges[0].weight == 1. && gain == 1. {
            return slots[&edges[0].from];
        }
        let dst = self.planes;
        self.planes += 1;
        let terms = edges.iter().map(|e| (slots[&e.from], e.weight)).collect();
        self.steps.push(Step::Sum {
            scope,
            to: edges[0].to,
            sources: edges.iter().map(|e| e.from).collect(),
            terms,
            gain,
            dst,
        });
        dst
    }
}
pub struct Schedule {
    inputs: usize,
    steps: Vec<Step>,
    returns: Vec<usize>,
    planes: usize,
    width: usize,
}
impl Network {
    pub fn compile(&self, r: &Rack, units: &[Instance]) -> Result<Schedule> {
        if self.id != r.id
            || !self.inputs.iter().eq(r.inputs.iter().map(|i| &i.port))
            || !self.outputs.iter().eq(r.returns().iter().map(|i| &i.port))
            || units.len() > MAX_INSTANCES
        {
            return Err("Wet boundary changed or plugin limit exceeded".into());
        }
        let mut compiler = Compiler {
            planes: 1 + self.inputs.len(),
            ..Default::default()
        };
        compiler.ids.insert(self.id);
        compiler.ids.extend(
            r.inputs
                .iter()
                .map(|b| b.port.id)
                .chain(r.outputs.iter().map(|o| o.port.id))
                .chain(r.returns.iter().flatten().map(|i| i.port.id))
                .chain(r.midi_ports().map(|p| p.id))
                .chain(r.stages.iter().map(|s| s.id)),
        );
        let mut ids = HashSet::new();
        for p in units {
            if !ids.insert(p.id) || !p.inputs.is_empty() || !p.outputs.is_empty() {
                return Err("Graph owns all lane assignments".into());
            }
            p.validate_controls()?;
        }
        let returns =
            compiler.scope(self, units, &(1..=self.inputs.len()).collect::<Vec<_>>(), 0)?;
        if compiler.plugins != units.len() || compiler.planes + compiler.width > PLANES {
            return Err("Unused plugin or scratch limit exceeded".into());
        }
        Ok(Schedule {
            inputs: self.inputs.len(),
            steps: compiler.steps,
            returns,
            planes: compiler.planes,
            width: compiler.width,
        })
    }
}
pub struct Program {
    code: Schedule,
    planes: Vec<Vec<f32>>,
    local: Vec<Vec<f32>>,
}
impl Schedule {
    pub(crate) fn timing(
        &self,
        root: &Network,
        t: &mut crate::latency::Plan,
        ps: &[Instance],
        wet: &[crate::latency::Age],
    ) -> Vec<crate::latency::Age> {
        use crate::latency::{Age, Join};
        let mut ages = vec![Age::Empty; self.planes];
        ages[1..1 + wet.len()].copy_from_slice(wet);
        for step in &self.steps {
            let lines = match step {
                Step::Sum {
                    scope,
                    to,
                    sources,
                    terms,
                    dst,
                    ..
                } => {
                    let inputs: Vec<_> = terms
                        .iter()
                        .zip(sources)
                        .map(|(&(s, _), &p)| (p, ages[s]))
                        .collect();
                    let (age, lines) = t.join_in(root.scope(*scope), Join::Cable(*to), &inputs);
                    ages[*dst] = age;
                    lines
                }
                Step::Plugin {
                    index,
                    inputs,
                    start,
                    count,
                } => {
                    let (age, lines) = t.plugin(
                        &ps[*index],
                        &inputs.iter().map(|&i| ages[i]).collect::<Vec<_>>(),
                    );
                    ages[*start..*start + *count].fill(age);
                    lines
                }
            };
            t.graph.push(lines);
        }
        self.returns.iter().map(|&s| ages[s]).collect()
    }
    pub fn allocate(self) -> Program {
        Program {
            planes: vec![vec![0.; MAX_FRAMES]; self.planes],
            local: vec![vec![0.; MAX_FRAMES]; self.width],
            code: self,
        }
    }
}
impl Program {
    pub fn bytes(&self) -> usize {
        (self.planes.len() + self.local.len()) * MAX_FRAMES * size_of::<f32>()
    }
    pub fn process(
        &mut self,
        lanes: &mut [Vec<f32>],
        n: usize,
        call: impl FnMut(usize, &mut [Vec<f32>]) -> std::result::Result<u64, &'static str>,
    ) -> std::result::Result<u64, &'static str> {
        self.process_timed(lanes, n, None, call)
    }
    pub fn process_timed(
        &mut self,
        lanes: &mut [Vec<f32>],
        n: usize,
        timing: Option<&mut crate::latency::Plan>,
        mut call: impl FnMut(usize, &mut [Vec<f32>]) -> std::result::Result<u64, &'static str>,
    ) -> std::result::Result<u64, &'static str> {
        self.load(lanes, 0, n)?;
        self.run(lanes, n, timing, &mut call)
    }
    fn load(
        &mut self,
        inputs: &[Vec<f32>],
        pos: usize,
        n: usize,
    ) -> std::result::Result<(), &'static str> {
        if inputs.len() != self.code.inputs
            || n == 0
            || n > MAX_FRAMES
            || inputs.iter().any(|p| p.len() < pos.saturating_add(n))
        {
            return Err("Incorrect input shape");
        }
        for (plane, src) in self.planes[1..].iter_mut().zip(inputs) {
            for (dst, x) in plane[..n].iter_mut().zip(&src[pos..pos + n]) {
                *dst = if x.is_finite() { *x } else { 0. };
            }
        }
        Ok(())
    }
    pub fn process_into(
        &mut self,
        inputs: &[Vec<f32>],
        pos: usize,
        returns: &mut [Vec<f32>],
        n: usize,
        timing: Option<&mut crate::latency::Plan>,
        call: impl FnMut(usize, &mut [Vec<f32>]) -> std::result::Result<u64, &'static str>,
    ) -> std::result::Result<u64, &'static str> {
        self.load(inputs, pos, n)?;
        self.run(returns, n, timing, call)
    }
    fn run(
        &mut self,
        lanes: &mut [Vec<f32>],
        n: usize,
        mut timing: Option<&mut crate::latency::Plan>,
        mut call: impl FnMut(usize, &mut [Vec<f32>]) -> std::result::Result<u64, &'static str>,
    ) -> std::result::Result<u64, &'static str> {
        if lanes.len() != self.code.returns.len()
            || n == 0
            || n > MAX_FRAMES
            || lanes.iter().any(|l| l.len() < n)
        {
            return Err("Incorrect block shape");
        }
        let mut ns = 0;
        for (step_i, step) in self.code.steps.iter().enumerate() {
            match step {
                Step::Sum {
                    terms, gain, dst, ..
                } => {
                    for k in 0..n {
                        let mut sum = 0f64;
                        for (i, &(s, w)) in terms.iter().enumerate() {
                            let x = self.planes[s][k] as f64;
                            let x = if let Some(t) = timing.as_deref_mut() {
                                t.sample(t.graph[step_i][i], x)
                            } else {
                                x
                            };
                            sum += x * w as f64;
                        }
                        let x = (sum * *gain as f64) as f32;
                        if !x.is_finite() {
                            return Err("Nonfinite graph sum");
                        }
                        self.planes[*dst][k] = x;
                    }
                }
                Step::Plugin {
                    index,
                    inputs,
                    start,
                    count,
                } => {
                    for (i, &s) in inputs.iter().enumerate() {
                        self.local[i][..n].copy_from_slice(&self.planes[s][..n]);
                        if let Some(t) = timing.as_deref_mut() {
                            let l = t.graph[step_i][i];
                            t.plane(l, &mut self.local[i][..n])
                        }
                    }
                    ns += call(*index, &mut self.local)?;
                    for i in 0..*count {
                        self.planes[start + i][..n].copy_from_slice(&self.local[i][..n]);
                    }
                }
            }
        }
        for (out, &s) in lanes.iter_mut().zip(&self.code.returns) {
            out[..n].copy_from_slice(&self.planes[s][..n]);
        }
        Ok(ns)
    }
}
