//! Uncommitted layout state, including positions for absent devices.
use super::{resolve::Index, *};
use crate::{
    graph::Graph,
    model::{Facts, Token},
    workspace::{Camera, Workspace},
};

impl CameraView {
    pub fn capture(camera: Camera, size: Point) -> Self {
        Self {
            center: camera.world(size.map(|d| d / 2.)),
            zoom: camera.scale,
        }
    }
    pub fn restore(self, size: Point) -> Camera {
        let scale = self.zoom.clamp(0.04, 4.);
        Camera {
            scale,
            offset: [0, 1].map(|i| size[i] / 2. - self.center[i] * scale),
        }
    }
}

// Deliberately outside Selector and Node. No route can reference a placement.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hint {
    name: Option<String>,
    class: Option<String>,
    device: Option<String>,
    description: Option<String>,
}

impl Hint {
    pub(super) fn validate(&self) -> Result<()> {
        if self.name.is_none() && self.description.is_none() {
            return Err("Missing layout hint".into());
        }
        for value in [&self.name, &self.class, &self.device, &self.description]
            .into_iter()
            .flatten()
        {
            text(value)?;
        }
        Ok(())
    }

    fn from_node(facts: &Facts, devices: &HashMap<u32, &String>) -> Option<Self> {
        let Facts::Node {
            name,
            description,
            class,
            device,
            ..
        } = facts
        else {
            return None;
        };
        // Application titles may contain private or transient media names.
        // Workers must always use a verified rack binding.
        if class
            .as_deref()
            .is_some_and(|c| c.starts_with("Stream/") || c == "Filter" || c == "Audio/Filter")
            || name.as_deref().is_some_and(|n| n.starts_with("shoal-"))
        {
            return None;
        }
        let hint = Self {
            name: name.clone(),
            class: class.clone(),
            device: device.and_then(|id| devices.get(&id).map(|s| (*s).clone())),
            // Prefer a stable node name over a display label that can change.
            description: if name.is_none() {
                description.clone()
            } else {
                None
            },
        };
        hint.validate().ok()?;
        Some(hint)
    }
}

fn unique_hints(g: &Graph) -> HashMap<Token, Hint> {
    let devices = g
        .devices
        .iter()
        .filter_map(|d| match &d.record.facts {
            Facts::Device {
                name: Some(name), ..
            } => Some((d.key.id, name)),
            _ => None,
        })
        .collect();
    // Count across the whole graph, including cards with stronger selectors.
    let mut unique = HashMap::new();
    for c in &g.cards {
        if let Some(hint) = Hint::from_node(&c.node.record.facts, &devices) {
            unique
                .entry(hint)
                .and_modify(|one| *one = None)
                .or_insert(Some(c.node.key));
        }
    }
    unique
        .into_iter()
        .filter_map(|(hint, key)| Some((key?, hint)))
        .collect()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    pub hint: Hint,
    pub position: Point,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum PositionKey {
    Verified(Selector),
    Peripheral(Hint),
}

fn positions(session: &Session) -> HashMap<PositionKey, Point> {
    session
        .nodes
        .iter()
        .filter_map(|n| Some((PositionKey::Verified(n.selector.clone()), n.position?)))
        .chain(
            session
                .placements
                .iter()
                .map(|p| (PositionKey::Peripheral(p.hint.clone()), p.position)),
        )
        .collect()
}

pub struct Layout {
    pub draft: Session,
    bound: HashMap<Token, PositionKey>,
    known: Option<HashSet<Token>>,
    automatic: HashMap<PositionKey, Point>,
    // Temporary positions are never persisted. Keep an origin for undo.
    temporary: HashMap<Token, (Point, String)>,
    pub blocked: Vec<String>,
}
impl Layout {
    pub fn new(session: Session) -> Self {
        Self {
            draft: session,
            bound: HashMap::new(),
            known: None,
            automatic: HashMap::new(),
            temporary: HashMap::new(),
            blocked: vec![],
        }
    }
    pub fn bookmark(&mut self, name: &str, view: CameraView, replace: bool) -> Result<()> {
        let name = name.trim();
        text(name)?;
        view.validate()?;
        if let Some(b) = self.draft.bookmarks.iter_mut().find(|b| b.name == name) {
            if !replace {
                return Err("Name already exists · use Replace explicitly".into());
            }
            b.view = view;
        } else {
            if self.draft.bookmarks.len() >= ITEMS {
                return Err("Too many bookmarks".into());
            }
            self.draft.bookmarks.push(Bookmark {
                name: name.into(),
                view,
            });
        }
        Ok(())
    }
    pub fn rename(&mut self, i: usize, name: &str) -> Result<()> {
        let name = name.trim();
        text(name)?;
        if self.draft.bookmarks.iter().any(|b| b.name == name) {
            return Err("Bookmark name already exists".into());
        }
        self.draft.bookmarks[i].name = name.into();
        Ok(())
    }
    /// Restore each new incarnation once, before placing unmatched newcomers.
    #[cfg(test)]
    pub fn reconcile(&mut self, g: &Graph, ws: &mut Workspace, size: Point) {
        self.reconcile_indexed(g, ws, size, Index::new(g))
    }

    pub fn reconcile_indexed(
        &mut self,
        g: &Graph,
        ws: &mut Workspace,
        size: Point,
        index: Index<'_>,
    ) {
        // Navigation may already have placed arrivals. Place them again only
        // after the saved positions have reserved their world-space bounds.
        if let Some(known) = &self.known {
            ws.positions.retain(|k, _| known.contains(k));
        }
        self.known = Some(g.cards.iter().map(|c| c.node.key).collect());
        let racks: HashMap<_, _> = index
            .eligible()
            .filter(|(s, _)| matches!(s, Selector::Rack { .. }))
            .map(|(s, k)| (k, s.clone()))
            .collect();
        let saved = positions(&self.draft);
        let mut hints = unique_hints(g);
        let mut bound = HashMap::new();
        let mut temporary = Vec::new();
        for c in &g.cards {
            let k = c.node.key;
            let candidate = racks
                .get(&k)
                .cloned()
                .map_or_else(|| resolve::candidate(g, c), Ok)
                .and_then(|s| index.unique(&s).map(|_| s));
            // Preserve earlier positions as layout-only hints. A bridge can
            // gain or lose its ports without changing layout identity.
            let peripheral = hints.remove(&k).map(PositionKey::Peripheral);
            let s = match (candidate, peripheral) {
                (
                    Ok(Selector::Hardware {
                        device: crate::model::HardwareId::Pci { .. },
                        ..
                    }),
                    Some(key),
                ) if saved.contains_key(&key) => key,
                (Ok(Selector::Virtual { ref class, .. }), Some(key))
                    if matches!(class.as_str(), "Midi/Bridge" | "Midi/Filter") =>
                {
                    key
                }
                (Ok(selector), _) => PositionKey::Verified(selector),
                (Err(_), Some(key)) => key,
                (Err(e), None) => {
                    temporary.push((
                        k,
                        format!(
                            "{} #{} · {}",
                            crate::workspace::friendly(g, c),
                            k.id,
                            e.split(" · turn Remember off").next().unwrap_or(&e)
                        ),
                    ));
                    continue;
                }
            };
            if (self.bound.get(&k) != Some(&s) || !ws.positions.contains_key(&k))
                && let Some(&at) = saved.get(&s)
            {
                ws.positions.insert(k, at);
                ws.headings.clear();
            }
            bound.insert(k, s);
        }
        let previous = std::mem::replace(&mut self.bound, bound);
        if ws.positions.is_empty() {
            self.temporary.clear();
        }
        ws.sync(g, size);
        self.temporary = temporary
            .into_iter()
            .map(|(k, why)| {
                let origin = self.temporary.get(&k).map_or(ws.positions[&k], |v| v.0);
                (k, (origin, why))
            })
            .collect();
        self.track_temporary(ws);
        // An arrival without a saved position is not a user edit. Remember
        // its original placement so undo can return to that same clean state.
        let mut automatic = std::mem::take(&mut self.automatic);
        for (k, s) in &self.bound {
            // A graph refresh during a drag must not move the undo baseline.
            if (previous.get(k) == Some(s) || saved.contains_key(s))
                && let Some(origin) = automatic.remove(s)
            {
                self.automatic.insert(s.clone(), origin);
            } else if !saved.contains_key(s) {
                self.automatic.insert(s.clone(), ws.positions[k]);
            }
        }
        self.automatic
            .extend(automatic.into_iter().filter(|(s, _)| saved.contains_key(s)));
    }
    fn track_temporary(&mut self, ws: &Workspace) {
        self.blocked = self
            .temporary
            .iter()
            .filter(|(k, (p, _))| ws.positions.get(k).is_some_and(|now| now != p))
            .map(|(_, (_, reason))| reason.clone())
            .collect();
        self.blocked.sort();
    }
    pub fn changed(&self, base: &Session) -> bool {
        if self.draft.bookmarks != base.bookmarks {
            return true;
        }
        // The common clean case should not allocate on every painted frame.
        if self.draft.nodes == base.nodes && self.draft.placements == base.placements {
            return false;
        }
        let mut current = positions(&self.draft);
        for (selector, pos) in positions(base) {
            if current.remove(&selector) != Some(pos) {
                return true;
            }
        }
        current
            .iter()
            .any(|(s, p)| self.automatic.get(s) != Some(p))
    }
    // Preserve live-only positions (including weak identities) and camera.
    // Reapply saved positions on the next sync, without replacing Workspace.
    pub fn discard(&mut self, base: &Session, ws: &mut Workspace) {
        ws.cancel();
        ws.clear_history();
        for (k, s) in &self.bound {
            if let Some(p) = self.automatic.get(s) {
                ws.positions.insert(*k, *p);
            }
        }
        *self = Self::new(base.clone());
    }

    pub fn capture_initial(&mut self, ws: &Workspace) -> Result<()> {
        self.capture(ws)?;
        self.automatic.clear();
        Ok(())
    }
    /// Called only after a completed edit or explicit layout save.
    pub fn capture(&mut self, ws: &Workspace) -> Result<()> {
        self.track_temporary(ws);
        let mut table: HashMap<_, _> = self
            .draft
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.selector.clone(), i))
            .collect();
        let hints: HashMap<_, _> = self
            .draft
            .placements
            .iter()
            .enumerate()
            .map(|(i, p)| (p.hint.clone(), i))
            .collect();
        let mut keys: Vec<_> = self.bound.iter().collect();
        keys.sort_by_key(|(k, _)| k.id);
        for (k, s) in keys {
            let Some(&p) = ws.positions.get(k) else {
                continue;
            };
            let s = match s {
                PositionKey::Verified(s) => s,
                PositionKey::Peripheral(hint) => {
                    if let Some(&i) = hints.get(hint) {
                        self.draft.placements[i].position = p;
                    } else {
                        self.draft.placements.push(Placement {
                            hint: hint.clone(),
                            position: p,
                        });
                    }
                    continue;
                }
            };
            if let Some(&i) = table.get(s) {
                self.draft.nodes[i].position = Some(p);
            } else {
                table.insert(s.clone(), self.draft.nodes.len());
                self.draft.nodes.push(Node {
                    key: uuid()?,
                    selector: s.clone(),
                    position: Some(p),
                });
            }
        }
        Ok(())
    }
    pub fn remap(&mut self, key: &str, target: Option<Selector>) -> Result<()> {
        let i = self
            .draft
            .nodes
            .iter()
            .position(|n| n.key == key)
            .ok_or("Unknown layout key")?;
        if let Some(s) = target {
            let p = self.draft.nodes[i].position.ok_or("No position")?;
            if self.draft.nodes[i].selector == s {
                return Err("Select a different identity".into());
            }
            if let Some(dest) = self.draft.nodes.iter_mut().find(|n| n.selector == s) {
                dest.position = Some(p);
            } else {
                self.draft.nodes.push(Node {
                    key: uuid()?,
                    selector: s,
                    position: Some(p),
                });
            }
        }
        if matches!(self.draft.nodes[i].selector, Selector::Rack { .. })
            || self
                .draft
                .routes
                .iter()
                .any(|r| r.output.node == key || r.input.node == key)
        {
            self.draft.nodes[i].position = None;
        } else {
            self.draft.nodes.remove(i);
        }
        Ok(())
    }
}
