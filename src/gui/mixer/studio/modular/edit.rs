use super::*;
pub(super) enum Action {
    Timing(shoal::latency::Rule, bool),
    Add(Kind),
    Group,
    Swap(KeyId, KeyId),
    Remove,
    Open(KeyId),
    Ungroup(KeyId),
    Duplicate(KeyId),
    Rename(KeyId, String),
    Cut(usize),
    Replace(usize, Pin, Pin),
    Splice(KeyId),
    Connect(Vec<(Pin, Pin)>),
    Weight(usize, f32),
    Gain(KeyId, f32),
    Paste(Box<Template>),
    Boundary(Box<Network>),
}
pub(super) fn serial_next(g: &Network, c: &Chain, k: KeyId) -> Option<KeyId> {
    let mono = |k| pins(g, c, k, true).len() == 1 && pins(g, c, k, false).len() == 1;
    if !mono(k) || !spliceable(g, k) {
        return None;
    }
    let e = g.cables.iter().find(|e| e.from.0 == k)?;
    (g.node(e.to.0).is_some() && mono(e.to.0) && spliceable(g, e.to.0)).then_some(e.to.0)
}
pub(super) fn spliceable(g: &Network, k: KeyId) -> bool {
    let mut a = g.cables.iter().filter(|e| e.to.0 == k);
    let mut b = g.cables.iter().filter(|e| e.from.0 == k);
    a.next().is_some_and(|e| e.to.1 == 0 && e.weight == 1.)
        && a.next().is_none()
        && b.next().is_some_and(|e| e.from.1 == 0)
        && b.next().is_none()
}
pub(super) fn snapshot(c: &Chain, n: &Node) -> Template {
    let mut keys = vec![n.id];
    if let Kind::Rack(g) = &n.kind {
        g.plugin_ids(&mut keys)
    }
    Template {
        version: 1,
        root: n.clone(),
        processors: c
            .processors
            .iter()
            .filter(|p| keys.contains(&p.id))
            .cloned()
            .collect(),
    }
}
fn adjust(g: &mut Network, key: KeyId, x: f32) {
    for n in &mut g.nodes {
        match &mut n.kind {
            Kind::Gain(y) if n.id == key => *y = x,
            Kind::Rack(sub) => adjust(sub, key, x),
            _ => (),
        }
    }
}
impl Editor {
    pub(super) fn apply(
        &mut self,
        op: Action,
        c: &mut Chain,
        scope: KeyId,
        v: &mut View,
    ) -> Result<Vec<(KeyId, KeyId)>> {
        let duplicate = matches!(op, Action::Duplicate(_));
        let mut copies = Vec::new();
        let op = if let Action::Duplicate(k) = op {
            Action::Paste(Box::new(snapshot(
                c,
                c.network
                    .as_ref()
                    .unwrap()
                    .scope(scope)
                    .unwrap()
                    .node(k)
                    .unwrap(),
            )))
        } else {
            op
        };
        let root = c.network.as_mut().unwrap();
        let g = root.scope_mut(scope).unwrap();
        match op {
            Action::Timing(rule, reset) => {
                g.timing.retain(|r| !rule.conflicts(*r));
                if !reset {
                    g.timing.push(rule)
                }
            }
            Action::Add(kind) => {
                let id = fresh()?;
                let name = format!(
                    "{} {}",
                    if matches!(kind, Kind::Mix) {
                        "Mix"
                    } else {
                        "Gain"
                    },
                    g.nodes.len() + 1
                );
                g.insert(Node { id, name, kind }, v.wire)?;
                v.select(id)
            }
            Action::Gain(k, x) => adjust(g, k, x),
            Action::Paste(t) => {
                let copy = t.copy(&mut fresh)?;
                let id = copy.root.id;
                if v.wire.is_some()
                    && matches!(&copy.root.kind,Kind::Rack(b) if b.inputs.len()!=1||b.outputs.len()!=1)
                {
                    return Err(
                        "Clear cable selection and patch multichannel pins explicitly".into(),
                    );
                }
                g.insert(copy.root, v.wire)?;
                if duplicate {
                    copies.extend(
                        t.processors
                            .iter()
                            .zip(&copy.processors)
                            .map(|(a, b)| (a.id, b.id)),
                    );
                }
                c.processors.extend(copy.processors);
                v.select(id)
            }
            Action::Group => {
                let k = g.group(&v.chosen, self.name.trim().into(), self.merge, &mut fresh)?;
                v.select(k)
            }
            Action::Connect(edges) => {
                for (a, b) in edges {
                    g.connect(a, b, &mut fresh)?
                }
            }
            Action::Open(k) => {
                self.path.push(k);
                self.source = None;
                self.sink = None;
                self.rename.clear()
            }
            Action::Replace(i, a, b) => {
                g.cables[i].from = a;
                g.cables[i].to = b;
            }
            Action::Cut(i) => {
                g.cables.remove(i);
                v.wire = None
            }
            Action::Weight(i, x) => g.cables[i].weight = x,
            Action::Remove => g.remove(&v.chosen),
            Action::Rename(k, name) => {
                g.nodes.iter_mut().find(|n| n.id == k).unwrap().name = name.trim().into()
            }
            Action::Ungroup(k) => g.ungroup(k, &mut fresh)?,
            Action::Boundary(b) => {
                if g.node(b.id).is_none() {
                    v.select(b.id);
                    g.insert(
                        Node {
                            id: b.id,
                            name: "New rack".into(),
                            kind: Kind::Rack(b),
                        },
                        None,
                    )?;
                } else {
                    g.boundary(b.id, b.inputs, b.outputs)?
                }
            }
            Action::Splice(k) => {
                let pin = g.cables.iter().find(|e| e.to.0 == k).unwrap().from;
                g.cables.iter_mut().find(|e| e.from.0 == k).unwrap().from = pin;
                g.remove(&HashSet::from([k]))
            }
            Action::Swap(a, b) => {
                for e in &mut g.cables {
                    for k in [&mut e.from, &mut e.to] {
                        if k.0 == a {
                            k.0 = b
                        } else if k.0 == b {
                            k.0 = a
                        }
                    }
                }
            }
            Action::Duplicate(_) => unreachable!(),
        }
        let mut ids = vec![];
        root.plugin_ids(&mut ids);
        c.processors.retain(|p| ids.contains(&p.id));
        Ok(copies)
    }
}
