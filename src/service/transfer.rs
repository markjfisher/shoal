//! Session-scoped canvas references. The wire view is never a Session.
//! Resolve immutable pieces on the subscription thread before publishing a
//! complete validated document to editing, history and reusable rack code.
use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use shoal::{
    dsp::Id,
    network::Network,
    plugins::{Chain, Controls, Descriptor, Edit, Instance, Property, Snapshot, State},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ViewDocument {
    version: u8,
    layout: Session,
    chains: Vec<RackView>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RackView {
    rack: Id,
    network: Option<Network>,
    processors: Vec<Processor>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Processor {
    id: Id,
    inputs: Vec<Option<Id>>,
    outputs: Vec<Id>,
    controls: Controls,
    descriptor: String,
    state: Option<String>,
    state_bytes: usize,
    presets: BTreeMap<String, PresetView>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PresetView {
    controls: String,
    state: Option<String>,
}

fn layout(s: &Session) -> Session {
    Session {
        schema: s.schema,
        uuid: s.uuid.clone(),
        revision: s.revision,
        racks: s.racks.clone(),
        chains: None,
        nodes: s.nodes.clone(),
        routes: s.routes.clone(),
        bookmarks: s.bookmarks.clone(),
        placements: s.placements.clone(),
    }
}

fn key<T: Serialize>(v: &T) -> String {
    fingerprint(v).0
}

fn fingerprint<T: Serialize>(v: &T) -> (String, usize) {
    let bytes = serde_json::to_vec(v).unwrap();
    (format!("{:x}", Sha256::digest(&bytes)), bytes.len())
}

fn project(c: &Chain) -> RackView {
    RackView {
        rack: c.rack,
        network: c.network.clone(),
        processors: c
            .processors
            .iter()
            .map(|p| Processor {
                id: p.id,
                inputs: p.inputs.clone(),
                outputs: p.outputs.clone(),
                controls: p.controls.clone(),
                descriptor: key(&p.plugin),
                state: (!p.state.is_empty()).then(|| key(&p.state)),
                state_bytes: p
                    .state
                    .values()
                    .filter(|v| v.kind.starts_with("bytes-v1:"))
                    .filter_map(|v| v.value.as_str())
                    .map(|s| s.len() / 2)
                    .sum(),
                presets: p
                    .presets
                    .iter()
                    .map(|(n, s)| {
                        (
                            n.clone(),
                            PresetView {
                                controls: key(&s.controls),
                                state: (!s.state.is_empty()).then(|| key(&s.state)),
                            },
                        )
                    })
                    .collect(),
            })
            .collect(),
    }
}

pub fn view(s: &Session) -> Value {
    json!(ViewDocument {
        version: 2,
        layout: layout(s),
        chains: s.chains.iter().flatten().map(project).collect()
    })
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Part<D = Box<Descriptor>, S = State, P = Controls> {
    Descriptor(D),
    State(S),
    Controls(P),
    Shared(Property),
}
impl Part {
    // Charge the compact payload itself. Enum wrappers are wire metadata
    // absent from the persisted document. Repeated uses are charged below.
    fn fingerprint(&self) -> (String, usize) {
        match self {
            Self::Descriptor(v) => fingerprint(v),
            Self::State(v) => fingerprint(v),
            Self::Controls(v) => fingerprint(v),
            Self::Shared(_) => unreachable!(),
        }
    }

    fn expanded(self) -> Self {
        match self {
            Self::Shared(prop) => Self::State(BTreeMap::from([
                ("component".into(), prop.clone()),
                ("controller".into(), prop),
            ])),
            other => other,
        }
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    instance: String,
    uuid: String,
    revision: u64,
    keys: BTreeSet<String>,
}

// Read from the verified session, never the current discovery catalogue.
// A rescan or a missing plugin cannot substitute another build.
pub fn details(
    s: &Session,
    projection: &Value,
    instance: &str,
    msg: &ipc::Message,
) -> Result<Value> {
    let q: Query =
        serde_json::from_str(msg.argument.as_deref().unwrap_or("")).map_err(|e| e.to_string())?;
    if msg.edit || instance != q.instance {
        return Err("Canvas service changed · reconnect".into());
    }
    if s.uuid != q.uuid || s.revision != q.revision {
        return Ok(error(3, "Session changed"));
    }
    let mut wanted = q.keys;
    let mut page = vec![];
    let mut bytes = 128;
    let mut add = |id: &Value, part: Part<&Descriptor, &State, &Controls>| -> Result<bool> {
        if let Some(id) = id.as_str()
            && wanted.remove(id)
        {
            let part = match part {
                Part::State(s)
                    if s.len() == 2
                        && s.contains_key("component")
                        && s.get("controller") == s.get("component") =>
                {
                    Part::Shared(s["component"].clone())
                }
                other => other,
            };
            let part = json!(part);
            let n = serde_json::to_vec(&part).unwrap().len() + 1;
            if bytes + n >= ipc::FRAME {
                if page.is_empty() {
                    return Err("Plugin detail exceeds IPC frame budget".into());
                }
                return Ok(true);
            }
            bytes += n;
            page.push(part);
        }
        Ok(wanted.is_empty())
    };
    // Use the manager's exact committed projection. Rehashing every
    // preceding bank on every page would make cold attachment quadratic.
    'all: for (i, c) in s.chains.iter().flatten().enumerate() {
        for (j, p) in c.processors.iter().enumerate() {
            let refs = &projection["chains"][i]["processors"][j];
            if add(&refs["descriptor"], Part::Descriptor(&p.plugin))?
                || add(&refs["state"], Part::State(&p.state))?
            {
                break 'all;
            }
            for (name, preset) in &p.presets {
                let r = &refs["presets"][name];
                if add(&r["controls"], Part::Controls(&preset.controls))?
                    || add(&r["state"], Part::State(&preset.state))?
                {
                    break 'all;
                }
            }
        }
    }
    if page.is_empty() {
        return Err("Unknown canvas reference".into());
    }
    Ok(json!({"code":0,"version":1,"parts":page}))
}

fn state<'a>(
    id: Option<String>,
    get: &mut impl FnMut(&String) -> Result<&'a Part>,
) -> Result<State> {
    let Some(id) = id else {
        return Ok(State::default());
    };
    match get(&id)? {
        Part::State(s) => Ok(s.clone()),
        _ => Err("Invalid state reference".into()),
    }
}

// Reuse only the exact validated view within a single service connection.
// Meter frames must not revalidate or clone tens of MiB of preset banks.
#[cfg(feature = "gui")]
#[derive(Default)]
pub struct Subscription {
    parts: Cache,
    current: Option<(Value, Arc<Session>)>,
}
#[cfg(feature = "gui")]
impl Subscription {
    pub fn resolve(
        &mut self,
        view: Value,
        instance: &str,
        fetch: impl FnMut(String) -> Result<Value>,
    ) -> Result<Option<Arc<Session>>> {
        if let Some((previous, doc)) = &self.current
            && previous == &view
        {
            return Ok(Some(doc.clone()));
        }
        let Some(doc) = self.parts.resolve(view.clone(), instance, fetch)? else {
            return Ok(None);
        };
        doc.validate()?;
        let doc = Arc::new(doc);
        self.current = Some((view, doc.clone()));
        Ok(Some(doc))
    }
}

#[derive(Default)]
pub struct Cache(BTreeMap<String, (Part, usize)>);
impl Cache {
    pub fn resolve(
        &mut self,
        view: Value,
        instance: &str,
        mut fetch: impl FnMut(String) -> Result<Value>,
    ) -> Result<Option<Session>> {
        let view: ViewDocument =
            serde_json::from_value(view).map_err(|e| format!("Unsupported canvas view · {e}"))?;
        let mut doc = view.layout;
        if view.version != 2 || doc.chains.is_some() {
            return Err("Incompatible canvas version · update GUI and service".into());
        }
        let mut wanted = BTreeSet::new();
        for p in view.chains.iter().flat_map(|c| &c.processors) {
            wanted.insert(p.descriptor.clone());
            wanted.extend(p.state.iter().cloned());
            for preset in p.presets.values() {
                wanted.insert(preset.controls.clone());
                wanted.extend(preset.state.iter().cloned());
            }
        }
        self.0.retain(|k, _| wanted.remove(k));
        // Save preset normally names the current state and controls. Reuse
        // those exact values even on a cold connection.
        for p in view
            .chains
            .iter()
            .flat_map(|c| &c.processors)
            .filter(|p| !p.presets.is_empty())
        {
            let (digest, len) = fingerprint(&p.controls);
            if wanted.remove(&digest) {
                let part = Part::Controls(p.controls.clone());
                self.0.insert(digest, (part, len));
            }
        }
        let mut bytes = self.0.values().map(|(_, len)| len).sum::<usize>();
        if bytes > session::BYTES {
            return Err("Canvas detail budget exceeded".into());
        }
        while !wanted.is_empty() {
            let query = Query {
                instance: instance.into(),
                uuid: doc.uuid.clone(),
                revision: doc.revision,
                keys: wanted,
            };
            let mut page = fetch(serde_json::to_string(&query).unwrap())?;
            wanted = query.keys;
            if page["code"] == 3 {
                return Ok(None);
            }
            if page["code"] != 0 {
                return Err(page["message"]
                    .as_str()
                    .unwrap_or("Missing canvas details")
                    .into());
            }
            let parts: Vec<Part> =
                serde_json::from_value(page["parts"].take()).map_err(|e| e.to_string())?;
            if parts.is_empty() {
                return Err("Empty canvas details".into());
            }
            for part in parts {
                let part = part.expanded();
                let (digest, len) = part.fingerprint();
                bytes += len;
                if bytes > session::BYTES || !wanted.remove(&digest) {
                    return Err("Invalid canvas detail or size".into());
                }
                self.0.insert(digest, (part, len));
            }
        }
        // Also charge repeated references before cloning their contents.
        let mut remaining = session::BYTES;
        let mut get = |k: &String| -> Result<&Part> {
            let (part, n) = self.0.get(k).ok_or("Missing canvas detail")?;
            remaining = remaining
                .checked_sub(*n)
                .ok_or("Canvas detail budget exceeded")?;
            Ok(part)
        };
        let mut chains = vec![];
        for c in view.chains {
            let mut processors = vec![];
            for p in c.processors {
                let Part::Descriptor(d) = get(&p.descriptor)? else {
                    return Err("Invalid descriptor reference".into());
                };
                let mut presets = BTreeMap::new();
                for (n, preset) in p.presets {
                    let Part::Controls(v) = get(&preset.controls)? else {
                        return Err("Invalid preset reference".into());
                    };
                    presets.insert(
                        n,
                        Snapshot {
                            controls: v.clone(),
                            state: state(preset.state, &mut get)?,
                        },
                    );
                }
                let state = state(p.state, &mut get)?;
                processors.push(Instance {
                    id: p.id,
                    plugin: *d.clone(),
                    inputs: p.inputs,
                    outputs: p.outputs,
                    controls: p.controls,
                    state,
                    presets,
                });
            }
            chains.push(Chain {
                rack: c.rack,
                network: c.network,
                processors,
            });
        }
        doc.chains = Some(chains);
        Ok(Some(doc))
    }
}

// A reference can retain an unchanged member of this rack only. New and
// restored (undo) processors still carry their complete portable contents.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct GraphEdit {
    modular_refs: Id,
    uuid: String,
    revision: u64,
    network: Network,
    processors: Vec<Member>,
    unity: bool,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Member {
    Keep(Id),
    Insert(Box<Instance>),
}

pub fn encode_edit(edit: &Edit, base: &Session) -> String {
    if let Edit::Modular { chain, unity } = edit
        && let Some(network) = &chain.network
        && let Some(old) = base.chains.iter().flatten().find(|c| c.rack == chain.rack)
    {
        let processors = chain
            .processors
            .iter()
            .map(|p| {
                if old.processors.contains(p) {
                    Member::Keep(p.id)
                } else {
                    Member::Insert(Box::new(p.clone()))
                }
            })
            .collect();
        return serde_json::to_string(&GraphEdit {
            modular_refs: chain.rack,
            uuid: base.uuid.clone(),
            revision: base.revision,
            network: network.clone(),
            processors,
            unity: *unity,
        })
        .unwrap();
    }
    serde_json::to_string(edit).unwrap()
}
pub fn decode_edit(arg: &str, base: &Session) -> Result<Edit> {
    let g: GraphEdit = match serde_json::from_str::<Edit>(arg) {
        Ok(edit) => return Ok(edit),
        Err(original) => serde_json::from_str(arg).map_err(|_| original.to_string())?,
    };
    if g.uuid != base.uuid || g.revision != base.revision {
        return Err("Graph revision changed".into());
    }
    let rack = g.modular_refs;
    let old = base
        .chains
        .iter()
        .flatten()
        .find(|c| c.rack == rack)
        .ok_or("Unknown rack")?;
    let mut ids = HashSet::new();
    let mut processors = vec![];
    for m in g.processors {
        let p = match m {
            Member::Keep(id) => old
                .processors
                .iter()
                .find(|p| p.id == id)
                .ok_or("Unknown retained processor")?
                .clone(),
            Member::Insert(p) => *p,
        };
        if !ids.insert(p.id) {
            return Err("Duplicate processor identity".into());
        }
        processors.push(p);
    }
    Ok(Edit::Modular {
        chain: Box::new(Chain {
            rack,
            network: Some(g.network),
            processors,
        }),
        unity: g.unity,
    })
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LayoutEdit {
    layout_v2: Session,
}
pub fn encode_layout(doc: &Session) -> Result<String> {
    serde_json::to_string(&LayoutEdit {
        layout_v2: layout(doc),
    })
    .map_err(|e| e.to_string())
}
pub fn decode_layout(arg: &str, base: &Session) -> Result<Session> {
    let Ok(LayoutEdit {
        layout_v2: mut draft,
    }) = serde_json::from_str(arg)
    else {
        return Session::decode(arg.as_bytes());
    };
    if draft.chains.is_some() || draft.uuid != base.uuid || draft.revision != base.revision {
        return Err("Invalid layout reference".into());
    }
    draft.chains.clone_from(&base.chains);
    draft.validate()?;
    Ok(draft)
}

#[cfg(test)]
mod tests;
