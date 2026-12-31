//! Inert declarations. A rack selector can never resolve as an external node.
use super::*;
use shoal::dsp::{Id, Port, Rack};
use std::collections::BTreeMap;

const WORKERS: usize = 32;
const PORTS: usize = 512;
const PLAN_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub name: String,
    pub plan: Rack,
}

// Absent on v1, a required array (never null) on v2.
pub fn collection<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Vec<Definition>>, D::Error> {
    Vec::deserialize(d).map(Some)
}

pub(crate) fn ports(r: &Rack) -> impl Iterator<Item = (bool, &Port)> {
    r.external(false)
        .map(|p| (false, p))
        .chain(r.external(true).map(|p| (true, p)))
}

/// Only a unique left/right pair on the same rack boundary can be linked.
pub fn stereo_peer(r: &Rack, address: shoal::dsp::Address) -> Option<shoal::dsp::Address> {
    use shoal::dsp::{Address, Key};
    if r.id != address.rack {
        return None;
    }
    let output = match address.key {
        Key::Gain => false,
        Key::Trim | Key::Mute => true,
        _ => return None,
    };
    let unique = |channel: &str| {
        let mut ids = r
            .returns()
            .iter()
            .map(|i| (false, &i.port))
            .chain(r.outputs.iter().map(|o| (true, &o.port)))
            .filter(|(out, p)| *out == output && p.channel.as_deref() == Some(channel))
            .map(|(_, p)| p.id);
        let id = ids.next()?;
        ids.next().is_none().then_some(id)
    };
    let (l, r) = (unique("FL")?, unique("FR")?);
    let processor = if address.processor == l {
        r
    } else if address.processor == r {
        l
    } else {
        return None;
    };
    Some(Address {
        processor,
        ..address
    })
}

#[derive(Default)]
struct Budget {
    ports: usize,
    bytes: usize,
    return_bytes: usize,
}
impl Budget {
    fn charge(&mut self, ports: usize, bytes: usize) -> Result<()> {
        self.ports = self.ports.checked_add(ports).ok_or("Port count overflow")?;
        self.bytes = self.bytes.checked_add(bytes).ok_or("Plan size overflow")?;
        if self.ports > PORTS {
            return Err(format!("Session exceeds {PORTS} rack ports"));
        }
        if self.bytes > PLAN_BYTES {
            return Err(format!("Compiled rack plans exceed {PLAN_BYTES} bytes"));
        }
        Ok(())
    }
}

pub fn validate(s: &Session) -> Result<()> {
    let defs = s.racks.as_deref().unwrap_or_default();
    if defs.len() > WORKERS {
        return Err(format!("Session exceeds {WORKERS} racks"));
    }
    let mut budget = Budget::default();
    let mut plans = HashMap::new();
    for d in defs {
        text(&d.name)?;
        let r = &d.plan;
        if plans.insert(r.id, r).is_some() {
            return Err(format!("Duplicate rack {}", r.id));
        }
        if r.returns.is_some()
            && (s.schema < 8
                || !s
                    .chains
                    .iter()
                    .flatten()
                    .any(|c| c.rack == r.id && c.network.is_some()))
        {
            return Err("Independent mixer returns require a schema 8 modular graph".into());
        }
        let bytes = r
            .plan_bytes()
            .map_err(|e| format!("Rack {} · {e:?}", r.id))?;
        budget.return_bytes +=
            r.returns.iter().flatten().count() * shoal::dsp::MAX_FRAMES * size_of::<f32>();
        if budget.return_bytes > PORTS * shoal::dsp::MAX_FRAMES * size_of::<f32>() {
            return Err("Session exceeds rack return buffer budget".into());
        }
        budget.charge(ports(r).count(), bytes)?;
    }
    let mut pins = HashMap::new();
    for n in &s.nodes {
        if let Selector::Rack { id } = n.selector {
            let r = plans
                .remove(&id)
                .ok_or_else(|| format!("Unknown rack {id}"))?;
            if n.key != id.to_string() {
                return Err(format!("Rack key must match {id}"));
            }
            let map = ports(r)
                .map(|(out, p)| {
                    (
                        p.machine_name(),
                        (out, &p.channel, if r.is_midi(p) { "midi" } else { "audio" }),
                    )
                })
                .collect::<HashMap<_, _>>();
            pins.insert(&n.key, map);
        }
    }
    if !plans.is_empty() {
        return Err("Rack missing its node declaration".into());
    }
    for r in &s.routes {
        for (out, e) in [(true, &r.output), (false, &r.input)] {
            if let Some(map) = pins.get(&e.node)
                && map.get(&e.port) != Some(&(out, &e.channel, e.media.as_str()))
            {
                return Err(format!(
                    "{} · unknown rack port, wrong direction or channel/protocol {}",
                    r.key, e.port
                ));
            }
        }
    }
    Ok(())
}

impl Session {
    pub fn has_racks(&self) -> bool {
        self.racks.as_ref().is_some_and(|r| !r.is_empty())
    }

    pub fn upgraded(&self) -> Result<Self> {
        let mut next = self.clone();
        next.schema = next.schema.max(2);
        next.racks.get_or_insert_default();
        next.encode()?;
        Ok(next)
    }
}

// Conservative node reachability includes every wet and dry path, even
// when a strip is currently muted. Paused routes remain outside the plan.
pub fn feedback(s: &Session, observed: &[(String, String)]) -> Vec<String> {
    feedback_racks(s, observed)
        .into_iter()
        .map(|(_, key)| format!("Blocked · combined feedback risk through rack {key}"))
        .collect()
}

pub fn feedback_racks<'a>(s: &'a Session, observed: &[(String, String)]) -> Vec<(Id, &'a str)> {
    let mut edges = HashMap::<&str, Vec<&str>>::new();
    for r in s
        .routes
        .iter()
        .filter(|r| r.paused.is_none() && r.output.media == "audio")
    {
        edges.entry(&r.output.node).or_default().push(&r.input.node);
    }
    for (a, b) in observed {
        edges.entry(a).or_default().push(b);
    }
    let mut blocked = vec![];
    for n in &s.nodes {
        let Selector::Rack { id } = n.selector else {
            continue;
        };
        let mut seen = HashSet::new();
        let mut stack = vec![n.key.as_str()];
        while let Some(at) = stack.pop() {
            if !seen.insert(at) {
                continue;
            }
            if let Some(next) = edges.get(at) {
                if next.contains(&n.key.as_str()) {
                    blocked.push((id, n.key.as_str()));
                    break;
                }
                stack.extend(next)
            }
        }
    }
    blocked
}

fn sends(sends: &[shoal::dsp::Send]) -> String {
    if sends.is_empty() {
        return "silence".into();
    }
    sends
        .iter()
        .map(|s| format!("{} × {}", s.source, s.coefficient))
        .collect::<Vec<_>>()
        .join(" + ")
}

pub fn describe(s: &Session) -> Vec<String> {
    let mut lines = vec![format!(
        "Session {} revision {} · planned only · 0 workers started",
        s.uuid, s.revision
    )];
    for d in s.racks.iter().flatten() {
        let r = &d.plan;
        let bytes = match r.plan_bytes() {
            Ok(bytes) => bytes,
            Err(e) => {
                lines.push(format!("Invalid plan {} · {e:?}", r.id));
                continue;
            }
        };
        lines.push(format!(
            "Rack {} · {} · {}×{} audio · {bytes} plan bytes",
            r.id,
            d.name,
            r.inputs.len(),
            r.outputs.len()
        ));
        for (out, p) in ports(r) {
            lines.push(format!(
                "  {} {} · {} · {}",
                if out { "output" } else { "input" },
                p.machine_name(),
                p.label,
                p.channel.as_deref().unwrap_or("no channel label")
            ))
        }
        if let Some(chain) = s.chains.iter().flatten().find(|c| c.rack == r.id) {
            for (n, i) in chain.processors.iter().enumerate() {
                lines.push(format!(
                    "  Wet {} · LADSPA {} {} · instance {} · {} to {} · saved {}",
                    n + 1,
                    i.plugin.uid,
                    i.plugin.label,
                    i.id,
                    serde_json::json!(i.inputs),
                    serde_json::json!(i.outputs),
                    serde_json::json!(i.controls)
                ));
            }
        }
        for input in r.returns() {
            lines.push(format!(
                "  {} · return gain {} dB",
                input.port.id, input.gain_db
            ));
        }
        for stage in &r.stages {
            match &stage.stage {
                shoal::dsp::Stage::Gain { source, db } => {
                    lines.push(format!("  {} · {source} gain {db} dB", stage.id))
                }
                shoal::dsp::Stage::Mix(mix) => {
                    lines.push(format!("  {} · mix {}", stage.id, sends(mix)))
                }
            }
        }
        for o in &r.outputs {
            lines.push(format!(
                "  {} · wet {} trim {} dB · mute {} bypass {} dry {}",
                o.port.id,
                sends(&o.sends),
                o.trim_db,
                o.mute,
                o.bypass,
                o.dry_input.map_or("silence".into(), |id| id.to_string())
            ))
        }
    }
    lines
}

pub fn preview(s: &Session) -> Vec<String> {
    let mut lines = describe(s);
    for r in &s.routes {
        lines.push(format!(
            "{} · {} / {} → {} / {} · {}",
            r.key,
            r.output.node,
            r.output.port,
            r.input.node,
            r.input.port,
            r.paused
                .as_deref()
                .map_or("availability unknown offline".into(), |why| format!(
                    "Paused · {why}"
                ))
        ))
    }
    lines
}

#[cfg(feature = "service")]
pub(crate) fn propose(s: &mut Session, index: Option<usize>, d: Definition) {
    let id = d.plan.id;
    let defs = s.racks.as_mut().expect("model only accepts schema 2");
    if let Some(i) = index {
        defs[i] = d
    } else {
        s.nodes.push(Node {
            key: id.to_string(),
            selector: Selector::Rack { id },
            position: None,
        });
        defs.push(d);
    }
}

fn boundary(r: &Rack) -> Vec<(Id, bool, &Option<String>)> {
    ports(r).map(|(out, p)| (p.id, out, &p.channel)).collect()
}

pub fn check_removed_links(
    old: &Rack,
    next: &Rack,
    binding: &[(Id, crate::model::Token, u64)],
    graph: &crate::graph::Graph,
) -> Result<()> {
    for (_, p) in ports(old) {
        if !ports(next).any(|(_, q)| q.id == p.id)
            && let Some((_, token, _)) = binding.iter().find(|(id, ..)| *id == p.id)
            && graph
                .wires
                .iter()
                .any(|l| l.from.1 == *token || l.to.1 == *token)
        {
            return Err(format!(
                "Disconnect {} before removing or replacing this port",
                p.label
            ));
        }
    }
    Ok(())
}

pub fn disruptive(a: &Rack, b: &Rack) -> bool {
    let midi = |r: &Rack| r.midi.as_ref().map(|m| (m.listen, m.send, m.transpose));
    boundary(a) != boundary(b)
        || a.inputs.len() != b.inputs.len()
        || a.outputs.len() != b.outputs.len()
        || midi(a) != midi(b)
        || ports(a)
            .zip(ports(b))
            .any(|((_, p), (_, q))| a.is_midi(p) != b.is_midi(q))
}

pub fn diff(old: &Session, new: &Session) -> Result<Vec<String>> {
    if old.schema < 2
        || (new.schema != old.schema && !(old.schema >= 3 && new.schema == 8))
        || old.uuid != new.uuid
        || old.revision != new.revision
    {
        return Err("Expected two rack documents with the same identity and revision".into());
    }
    let mut lines = preview(new);
    let mut next = new
        .racks
        .iter()
        .flatten()
        .map(|d| (d.plan.id, d))
        .collect::<BTreeMap<_, _>>();
    for d in old.racks.iter().flatten() {
        let id = d.plan.id;
        let key = id.to_string();
        let replacement = next.remove(&id);
        if let Some(after) = replacement {
            if !disruptive(&d.plan, &after.plan) {
                if d != after {
                    lines.push(format!("Edit {id} · stable boundary"))
                }
                continue;
            }
            for (out, p) in ports(&d.plan) {
                if let Some((dir, q)) = ports(&after.plan).find(|(_, q)| p.id == q.id)
                    && (dir != out
                        || q.channel != p.channel
                        || d.plan.is_midi(p) != after.plan.is_midi(q))
                {
                    return Err(format!(
                        "Changed meaning of port {} · allocate a fresh UUID",
                        p.id
                    ));
                }
            }
        }
        let action = if replacement.is_none() {
            "Remove"
        } else {
            "Reshape"
        };
        lines.push(format!("{action} {id} · blocked pending verified stop and live link review · external connections may be lost"));
        for (_, p) in ports(&d.plan) {
            if replacement.is_none_or(|r| !ports(&r.plan).any(|(_, q)| q.id == p.id)) {
                lines.push(format!("Removed port {} · {}", p.machine_name(), p.label))
            }
        }
        for r in &old.routes {
            if r.output.node == key || r.input.node == key {
                lines.push(format!("Affected route {} · review explicitly", r.key));
                if replacement.is_none() {
                    return Err(format!(
                        "Remove route reference {} before rack removal",
                        r.key
                    ));
                }
            }
        }
    }
    for (id, d) in next {
        let key = id.to_string();
        if d.plan.outputs.iter().any(|o| !o.mute)
            || new
                .routes
                .iter()
                .any(|r| r.output.node == key || r.input.node == key)
        {
            return Err(format!("New rack {id} must be muted and unrouted"));
        }
        lines.push(format!("Add {id} · muted and unrouted"))
    }
    Ok(lines)
}

#[cfg(feature = "service")]
pub mod ports;

// D2 may re-order surviving ports and change display text, but cannot use a
// definition edit to send control changes or rewrite a processing stage.
#[cfg(feature = "service")]
pub(crate) fn configure(
    base: &Session,
    id: Id,
    replacement: Option<Definition>,
    create: bool,
) -> Result<(Session, bool)> {
    if let Some(d) = &replacement
        && d.plan.master
            != base
                .racks
                .iter()
                .flatten()
                .find(|r| r.plan.id == id)
                .map(|r| r.plan.master)
                .unwrap_or_default()
    {
        return Err("Rack master changed · refresh before editing ports".into());
    }
    if let Some(d) = &replacement
        && (d.plan.returns.is_some()
            || base
                .racks
                .iter()
                .flatten()
                .any(|r| r.plan.id == id && r.plan.returns.is_some()))
    {
        return ports::configure(base, id, d.clone(), create);
    }
    let mut draft = base.clone();
    let defs = draft.racks.as_mut().ok_or("Upgrade first")?;
    let at = defs.iter().position(|d| d.plan.id == id);
    if create == at.is_some() {
        return Err(if create {
            "Rack already exists"
        } else {
            "Unknown rack"
        }
        .into());
    }
    let mut disruptive = true;
    if let Some(d) = replacement {
        if d.plan.id != id {
            return Err("Rack identity changed".into());
        }
        let old = at.map(|i| &defs[i].plan);
        if let Some(old) = old {
            disruptive = boundary(old) != boundary(&d.plan) || old.midi != d.plan.midi;
        }
        if d.plan.stages.as_slice() != old.map_or(&[][..], |r| r.stages.as_slice()) {
            return Err("Processing stages are outside port configuration".into());
        }
        for i in &d.plan.inputs {
            let gain = old
                .and_then(|r| r.inputs.iter().find(|x| x.port.id == i.port.id))
                .map_or(0., |x| x.gain_db);
            if gain != i.gain_db {
                return Err("Return gain cannot be changed here".into());
            }
        }
        for o in &d.plan.outputs {
            let mut allowed = old
                .and_then(|r| r.outputs.iter().find(|x| x.port.id == o.port.id))
                .cloned()
                .unwrap_or_else(|| shoal::dsp::Outlet::muted(o.port.clone()));
            allowed.port.label.clone_from(&o.port.label);
            if allowed != *o {
                return Err("Keep processing unchanged and new outputs muted and unmapped".into());
            }
        }
        if let Some(g) = draft
            .chains
            .iter_mut()
            .flatten()
            .find(|c| c.rack == id)
            .and_then(|c| c.network.as_mut())
        {
            if old.is_some_and(Rack::has_audio_inputs)
                && !d.plan.has_audio_inputs()
                && g.cables.iter().any(|e| e.from.0 == id)
            {
                return Err("Disconnect the rack’s Inputs cables in Graph before hiding stereo audio inputs".into());
            }
            let next: Vec<_> = d.plan.inputs.iter().map(|b| b.port.clone()).collect();
            g.reshape(next.clone(), next)?;
        }
        // Apply once, after checking the blank boundary. Never infer intent
        // from an empty send list on edits, reloads or recovery.
        let mut d = d;
        if create {
            d.plan.connect_returns();
            if draft.schema >= 5
                && d.plan
                    .midi
                    .as_ref()
                    .is_some_and(|m| m.instrument && m.output.is_none())
            {
                let mut graph = shoal::network::Network::migrate(&d.plan, &mut [])?;
                graph.cables.clear();
                draft
                    .chains
                    .get_or_insert_default()
                    .push(shoal::plugins::Chain {
                        rack: id,
                        network: Some(graph),
                        processors: vec![],
                    });
            }
        }
        propose(&mut draft, at, d);
    } else {
        defs.remove(at.ok_or("Unknown rack")?);
        if let Some(c) = &mut draft.chains {
            c.retain(|x| x.rack != id);
        }
        draft.nodes.retain(|n| n.selector != Selector::Rack { id });
    }
    diff(base, &draft)?;
    draft.validate()?;
    Ok((draft, disruptive))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn studio() -> Session {
        Session::decode(include_bytes!("../../tests/m3/sessions/studio.json")).unwrap()
    }

    #[cfg(feature = "service")]
    #[test]
    fn new_rack_maps_once_and_preserves_deliberate_silence() {
        use shoal::dsp::{Inlet, Outlet, Send};
        let mut base = studio();
        base.nodes.clear();
        base.routes.clear();
        base.racks = Some(vec![]);
        let id = Id(1000);
        let port = |i| Port {
            id: Id(i),
            label: i.to_string(),
            channel: None,
        };
        let d = Definition {
            name: "Split".into(),
            plan: Rack {
                master: Default::default(),
                returns: None,
                midi: None,
                id,
                inputs: vec![Inlet {
                    port: port(1),
                    gain_db: 0.,
                }],
                stages: vec![],
                outputs: vec![Outlet::muted(port(2)), Outlet::muted(port(3))],
            },
        };
        let (mut saved, _) = configure(&base, id, Some(d), true).unwrap();
        let d = &mut saved.racks.as_mut().unwrap()[0];
        for o in &mut d.plan.outputs {
            assert!(o.mute);
            assert_eq!(
                o.sends,
                [Send {
                    source: Id(1),
                    coefficient: 1.
                }]
            );
            o.sends.clear();
        }
        let mut edit = d.clone();
        edit.name = "Silent".into();
        let (renamed, _) = configure(&saved, id, Some(edit.clone()), false).unwrap();
        assert_eq!(renamed.racks.unwrap()[0], edit);
    }

    #[test]
    fn aggregate_resources() {
        let mut b = Budget::default();
        b.charge(PORTS, PLAN_BYTES).unwrap();
        assert!(b.charge(0, 1).is_err());
        assert!(Budget::default().charge(PORTS + 1, 0).is_err());
        let mut s = studio();
        let mut d = s.racks.take().unwrap().remove(0);
        s.nodes.clear();
        s.routes.clear();
        s.racks = Some(vec![]);
        for i in 1..=WORKERS + 1 {
            let id = Id(i as u128);
            d.plan.id = id;
            s.racks.as_mut().unwrap().push(d.clone());
            s.nodes.push(Node {
                key: id.to_string(),
                selector: Selector::Rack { id },
                position: None,
            });
            assert_eq!(s.validate().is_ok(), i <= WORKERS)
        }
        s.racks.as_mut().unwrap().pop();
        s.nodes.pop();
        for d in s.racks.as_mut().unwrap() {
            let mut inlet = d.plan.inputs[0].clone();
            for n in 1..15 {
                inlet.port.id = Id(200 + n);
                d.plan.inputs.push(inlet.clone());
            }
        }
        s.validate().unwrap(); // 32 × (15 + 1)
        let mut extra = d.plan.inputs[0].clone();
        extra.port.id = Id(300);
        s.racks.as_mut().unwrap()[0].plan.inputs.push(extra);
        assert!(s.validate().unwrap_err().contains("512"));
    }

    #[test]
    fn dense_plans_are_charged_before_publication() {
        use shoal::dsp::{Processor, Send, Stage};
        let mut s = studio();
        let mut d = s.racks.take().unwrap().remove(0);
        s.nodes.clear();
        s.routes.clear();
        s.racks = Some(vec![]);
        let mut sources = vec![d.plan.inputs[0].port.id];
        d.plan.outputs[0].sends.clear();
        for n in 0..128 {
            let id = Id(1000 + n);
            let stage = Stage::Mix(
                sources
                    .iter()
                    .rev()
                    .take(8)
                    .map(|&source| Send {
                        source,
                        coefficient: 1.,
                    })
                    .collect(),
            );
            d.plan.stages.push(Processor { id, stage });
            sources.push(id);
        }
        let bytes = d.plan.plan_bytes().unwrap();
        assert!(bytes * WORKERS > PLAN_BYTES);
        for i in 1..=PLAN_BYTES / bytes + 1 {
            let id = Id(i as u128);
            d.plan.id = id;
            s.racks.as_mut().unwrap().push(d.clone());
            s.nodes.push(Node {
                key: id.to_string(),
                selector: Selector::Rack { id },
                position: None,
            });
            if i * bytes <= PLAN_BYTES {
                s.validate().unwrap()
            } else {
                assert!(s.validate().unwrap_err().contains("Compiled rack plans"))
            }
        }
    }

    #[test]
    fn stopped_boundary_and_route_guards() {
        let s = studio();
        let mut draft = s.clone();
        let r = &mut draft.racks.as_mut().unwrap()[2].plan;
        r.inputs[0].port.label = "Renamed".into();
        assert!(!s.layout_only(&draft));
        assert!(
            diff(&s, &draft)
                .unwrap()
                .join(" ")
                .contains("stable boundary")
        );
        draft.racks.as_mut().unwrap()[2].plan.inputs.swap(0, 1);
        let lines = diff(&s, &draft).unwrap().join(" ");
        assert!(lines.contains("Reshape") && lines.contains("Affected route mix"));
        draft.racks.as_mut().unwrap()[2].plan.inputs[0].port.channel = None;
        draft.validate().unwrap();
        assert!(diff(&s, &draft).is_err());
        draft.racks.as_mut().unwrap().pop();
        draft.nodes.pop();
        draft.routes.truncate(4);
        draft.validate().unwrap();
        assert!(diff(&s, &draft).is_err());
        assert!(diff(&draft, &s).is_err());
        let mut disconnected = s.clone();
        disconnected.routes.truncate(4);
        assert!(diff(&draft, &disconnected).is_ok());
        disconnected.racks.as_mut().unwrap()[2].plan.outputs[0].mute = false;
        assert!(diff(&draft, &disconnected).is_err());
    }

    #[test]
    fn possible_dry_path_and_external_return() {
        let mut s = studio();
        let observed = [
            ("record".into(), "other".into()),
            ("other".into(), "app".into()),
        ];
        assert!(feedback(&s, &[]).is_empty());
        assert_eq!(feedback(&s, &observed).len(), 1);
        s.routes.last_mut().unwrap().paused = Some("review".into());
        assert!(feedback(&s, &observed).is_empty());
        let rack = &s.nodes.last().unwrap().selector;
        let graph = crate::graph::Graph::default();
        assert!(
            resolve::Index::new(&graph)
                .unique(rack)
                .err()
                .unwrap()
                .contains("verified worker")
        );
    }
}

#[cfg(feature = "service")]
mod mapping {
    use super::*;
    // Ordinary routing excludes level edits. A reviewed matrix transaction can
    // replace levels and topology together, but cannot change any dry source.
    #[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
    #[serde(deny_unknown_fields)]
    pub struct OutputMap {
        pub output: Id,
        pub sends: Vec<shoal::dsp::Send>,
        #[serde(deserialize_with = "serde::Deserialize::deserialize")]
        pub dry_input: Option<Id>,
    }

    #[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
    #[serde(deny_unknown_fields)]
    pub struct MapEdit {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub matrix: bool,
        pub rack: Id,
        pub outputs: Vec<OutputMap>,
    }

    impl From<&shoal::dsp::Outlet> for OutputMap {
        fn from(o: &shoal::dsp::Outlet) -> Self {
            Self {
                output: o.port.id,
                sends: o.sends.clone(),
                dry_input: o.dry_input,
            }
        }
    }
    impl MapEdit {
        pub fn propose(&self, base: &Rack) -> Result<Rack> {
            if self.rack != base.id
                || self.outputs.is_empty()
                || self.outputs.len() > base.outputs.len()
            {
                return Err("Expected changed outputs from one rack".into());
            }
            let mut plan = base.clone();
            let mut seen = HashSet::new();
            for change in &self.outputs {
                let o = plan
                    .outputs
                    .iter_mut()
                    .find(|o| o.port.id == change.output)
                    .ok_or("Unknown output")?;
                if !seen.insert(change.output) || *change == OutputMap::from(&*o) {
                    return Err("Repeated or unchanged output".into());
                }
                if self.matrix && change.dry_input != o.dry_input {
                    return Err("A matrix edit cannot change bypass sources".into());
                }
                for send in &change.sends {
                    if !self.matrix
                        && o.sends
                            .iter()
                            .any(|s| s.source == send.source && s.coefficient != send.coefficient)
                    {
                        return Err("Use the parameter inspector to change existing levels".into());
                    }
                }
                o.sends.clone_from(&change.sends);
                o.dry_input = change.dry_input;
            }
            plan.plan_bytes()
                .map_err(|e| format!("Invalid output map · {e:?}"))?;
            Ok(plan)
        }
    }
}
#[cfg(feature = "service")]
pub use mapping::*;

/// Clone a committed modular definition. Re-key both sides of the wet
/// boundary together with the enclosing stages. Never copy live bindings.
#[cfg(feature = "studio")]
pub fn duplicate(doc: &mut Session, source: Id) -> Result<Id> {
    use shoal::dsp::Stage;
    use shoal::network::{Kind, Node as Component, Template};
    let mut d = doc
        .racks
        .iter()
        .flatten()
        .find(|d| d.plan.id == source)
        .ok_or("Unknown rack")?
        .clone();
    let chain = doc
        .chains
        .iter()
        .flatten()
        .find(|c| c.rack == source)
        .ok_or("Enable Graph first")?;
    let g = chain.network.clone().ok_or("Enable Graph first")?;
    let mut fresh =
        || serde_json::from_value(serde_json::Value::String(uuid()?)).map_err(|e| e.to_string());
    let t = Template {
        version: 1,
        root: Component {
            id: source,
            name: d.name.clone(),
            kind: Kind::Rack(Box::new(g)),
        },
        processors: chain.processors.clone(),
    }
    .copy(&mut fresh)?;
    let Kind::Rack(mut g) = t.root.kind else {
        unreachable!()
    };
    let r = &mut d.plan;
    r.id = g.id;
    if let Some(m) = &mut r.midi {
        m.input.id = fresh()?;
        if let Some(p) = &mut m.output {
            p.id = fresh()?;
        }
    }
    let mut remap = HashMap::new();
    for (a, b) in r.inputs.iter_mut().zip(&g.inputs) {
        remap.insert(a.port.id, b.id);
        a.port.id = b.id;
    }
    if let Some(wet) = &mut r.returns {
        for (a, b) in wet.iter_mut().zip(&g.outputs) {
            remap.insert(a.port.id, b.id);
            a.port.id = b.id;
        }
    } else {
        g.outputs.clone_from(&g.inputs);
    }
    for stage in &mut r.stages {
        let id = fresh()?;
        remap.insert(stage.id, id);
        stage.id = id
    }
    for stage in &mut r.stages {
        match &mut stage.stage {
            Stage::Gain { source, .. } => *source = remap[source],
            Stage::Mix(list) => {
                for send in list {
                    send.source = remap[&send.source]
                }
            }
        }
    }
    for out in &mut r.outputs {
        let original = out.port.id;
        out.port.id = fresh()?;
        remap.insert(original, out.port.id);
        out.mute = true;
        out.dry_input = out.dry_input.map(|k| remap[&k]);
        for send in &mut out.sends {
            send.source = remap[&send.source]
        }
    }
    for choice in &mut g.timing {
        choice.remap(|k| remap.get(&k).copied().unwrap_or(k))
    }
    let id = r.id;
    d.name.push_str(" copy");
    propose(doc, None, d);
    doc.chains.as_mut().unwrap().push(shoal::plugins::Chain {
        rack: id,
        network: Some(*g),
        processors: t.processors,
    });
    doc.validate()?;
    Ok(id)
}
