//! Portable, inert session data. Live PipeWire tokens never cross this boundary.
pub mod layout;
pub mod racks;
pub mod resolve;
pub mod store;
use crate::workspace::Point;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub type Result<T> = std::result::Result<T, String>;
pub const BYTES: usize = 80 * 1024 * 1024;
const MODERN_BYTES: usize = 64 * 1024 * 1024;
const ITEMS: usize = 16384;
pub fn text(s: &str) -> Result<()> {
    if s.trim().is_empty() || s.len() > 4096 || s.chars().any(char::is_control) {
        return Err(
            "Expected nonblank text of at most 4096 bytes without control characters".into(),
        );
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum Selector {
    Rack {
        id: shoal::dsp::Id,
    },
    Virtual {
        name: String,
        class: String,
    },
    Hardware {
        device: crate::model::HardwareId,
        profile: String,
        role: String,
        class: String,
    },
    Application {
        id: String,
        stream: String,
        class: String,
    },
}
impl Selector {
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Rack { .. } => (),
            Self::Virtual { name, class } => {
                text(name)?;
                if !matches!(
                    class.as_str(),
                    "Audio/Sink"
                        | "Audio/Source"
                        | "Audio/Source/Virtual"
                        | "Audio/Sink/Virtual"
                        | "Midi/Bridge"
                        | "Midi/Source"
                        | "Midi/Sink"
                        | "Midi/Filter"
                ) {
                    return Err("Unsupported virtual media class".into());
                }
            }
            Self::Hardware {
                device,
                profile,
                role,
                class,
            } => {
                match device {
                    crate::model::HardwareId::Serial(serial) => text(serial)?,
                    crate::model::HardwareId::Pci { .. }
                        if !device.valid()
                            || !matches!(class.as_str(), "Audio/Sink" | "Audio/Source") =>
                    {
                        return Err("Invalid PCI audio identity".into());
                    }
                    _ => (),
                }
                text(profile)?;
                text(role)?;
                text(class)?;
            }
            Self::Application { id, stream, class } => {
                text(id)?;
                text(stream)?;
                text(class)?;
                if !class.starts_with("Stream/") {
                    return Err("Expected stream class".into());
                }
            }
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraView {
    pub center: Point,
    pub zoom: f32,
}
fn coordinates(p: Point) -> Result<()> {
    if p.iter().all(|x| x.is_finite() && x.abs() <= 10_000_000.) {
        Ok(())
    } else {
        Err("Invalid world coordinates".into())
    }
}
impl CameraView {
    pub fn validate(&self) -> Result<()> {
        coordinates(self.center)?;
        if !self.zoom.is_finite() || self.zoom <= 0. {
            return Err("Invalid camera zoom".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bookmark {
    pub name: String,
    pub view: CameraView,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub key: String,
    pub selector: Selector,
    pub position: Option<Point>,
}
/// Direction is structural (output/input). Media identifies the wire protocol.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Endpoint {
    pub node: String,
    pub port: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub channel: Option<String>,
    pub media: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Route {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_target: Option<Selector>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub replace: bool,
    pub key: String,
    pub output: Endpoint,
    pub input: Endpoint,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub paused: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub schema: u32,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "chains"
    )]
    pub chains: Option<Vec<shoal::plugins::Chain>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "racks::collection"
    )]
    pub racks: Option<Vec<racks::Definition>>,
    pub uuid: String,
    pub revision: u64,
    pub nodes: Vec<Node>,
    pub routes: Vec<Route>,
    pub bookmarks: Vec<Bookmark>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub placements: Vec<layout::Placement>,
}
fn chains<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Vec<shoal::plugins::Chain>>, D::Error> {
    Vec::deserialize(d).map(Some)
}
impl Session {
    pub fn new() -> Result<Self> {
        Ok(Self {
            schema: 1,
            racks: None,
            chains: None,
            uuid: uuid()?,
            revision: 0,
            nodes: vec![],
            routes: vec![],
            bookmarks: vec![],
            placements: vec![],
        })
    }
    pub fn validate(&self) -> Result<()> {
        if !matches!(
            (self.schema, &self.racks, &self.chains),
            (1, None, None) | (2, Some(_), None) | (3..=8, Some(_), Some(_))
        ) {
            return Err(format!(
                "Unsupported session schema or invalid racks field for version {}",
                self.schema
            ));
        }
        if self.schema == 3
            && self
                .chains
                .iter()
                .flatten()
                .flat_map(|c| &c.processors)
                .any(|p| {
                    p.plugin.metadata.is_some() || !p.presets.is_empty() || !p.state.is_empty()
                })
        {
            return Err("LV2 and presets require schema 4".into());
        }
        if self.uuid == "00000000-0000-0000-0000-000000000000"
            || self.uuid.len() != 36
            || !self.uuid.bytes().enumerate().all(|(i, b)| {
                if [8, 13, 18, 23].contains(&i) {
                    b == b'-'
                } else {
                    b.is_ascii_hexdigit() && !b.is_ascii_uppercase()
                }
            })
        {
            return Err("Invalid session UUID".into());
        }
        if [
            self.nodes.len(),
            self.routes.len(),
            self.bookmarks.len(),
            self.placements.len(),
        ]
        .into_iter()
        .any(|n| n > ITEMS)
        {
            return Err("Collection exceeds 16384 entries".into());
        }
        let mut nodes = HashSet::new();
        let mut selectors = HashSet::new();
        for n in &self.nodes {
            text(&n.key)?;
            n.selector.validate()?;
            if !nodes.insert(&n.key) || !selectors.insert(&n.selector) {
                return Err(format!("Duplicate node key or selector {}", n.key));
            }
            if let Some(p) = n.position {
                coordinates(p)?
            }
        }
        let mut replacements = HashMap::new();
        let mut pairs = HashSet::new();
        let mut keys = HashSet::new();
        for r in &self.routes {
            text(&r.key)?;
            if r.replace {
                let destination = self
                    .nodes
                    .iter()
                    .find(|n| n.key == r.input.node)
                    .map(|n| &n.selector);
                let sink = matches!(destination, Some(Selector::Virtual { class, .. }) if matches!(class.as_str(),"Audio/Sink"|"Audio/Sink/Virtual"));
                if self.schema < 7
                    || !sink
                    || r.include_target.is_none()
                    || destination == r.include_target.as_ref()
                {
                    return Err(
                        "Replacement requires schema 7 and two different playback sinks".into(),
                    );
                }
                let scope = (&r.output.node, &r.include_target);
                if replacements
                    .insert(scope, &r.input.node)
                    .is_some_and(|d| d != &r.input.node)
                {
                    return Err("Conflicting primary destinations for one application".into());
                }
            }
            if let Some(target) = &r.include_target {
                target.validate()?;
                let sink = matches!(target,Selector::Virtual{class,..} if matches!(class.as_str(),"Audio/Sink"|"Audio/Sink/Virtual"));
                let playback=self.nodes.iter().any(|n| {
                    n.key==r.output.node && matches!(&n.selector,Selector::Application{class,..} if class=="Stream/Output/Audio")
                });
                if self.schema < 6 || !sink || !playback {
                    return Err(
                        "Declared destination requires schema 6 and playback to a virtual sink"
                            .into(),
                    );
                }
            }
            if let Some(s) = &r.paused {
                text(s)?;
            }
            if !keys.insert(&r.key) || !pairs.insert((&r.output, &r.input)) {
                return Err(format!("Duplicate route or pair {}", r.key));
            }
            if r.output.media != r.input.media {
                return Err("Route endpoints must use the same protocol".into());
            }
            if r.output.media != "audio"
                && (!matches!(r.output.media.as_str(), "midi" | "ump")
                    || r.replace
                    || r.include_target.is_some()
                    || r.output.channel.is_some()
                    || r.input.channel.is_some())
            {
                return Err("Invalid MIDI route or unsupported protocol".into());
            }
            for end in [&r.output, &r.input] {
                if !nodes.contains(&end.node) {
                    return Err(format!("Unknown node in {}", r.key));
                }
                text(&end.port)?;
                if let Some(c) = &end.channel {
                    text(c)?
                }
            }
        }
        racks::validate(self)?;
        let mut racks_seen = HashSet::new();
        let mut processors = HashSet::new();
        // Keep the existing aggregate admission limit independent of canvas size.
        let mut effect_bytes = 0;
        for chain in self.chains.iter().flatten() {
            let plan = &self
                .racks
                .iter()
                .flatten()
                .find(|d| d.plan.id == chain.rack)
                .ok_or("Missing processor rack")?
                .plan;
            if !racks_seen.insert(chain.rack)
                || (chain.network.is_none() && chain.processors.is_empty())
                || chain.processors.len() > shoal::plugins::MAX_INSTANCES
            {
                return Err("Empty, duplicate or oversized chain".into());
            }
            if let Some(g) = &chain.network {
                if self.schema < 5 {
                    return Err("Modular graph requires schema 5".into());
                }
                g.compile(plan, &chain.processors)?;
            }
            for i in &chain.processors {
                if i.plugin.modern() {
                    effect_bytes += serde_json::to_vec(i).map_err(|e| e.to_string())?.len();
                    if effect_bytes > MODERN_BYTES {
                        return Err("VST3 and CLAP session data exceeds 64 MiB".into());
                    }
                }
                if !processors.insert(i.id)
                    || plan.id == i.id
                    || racks::ports(plan).any(|(_, p)| p.id == i.id)
                    || plan
                        .inputs
                        .iter()
                        .chain(plan.returns())
                        .any(|p| p.port.id == i.id)
                    || plan.stages.iter().any(|p| p.id == i.id)
                {
                    return Err("Duplicate processor identity".into());
                }
                if chain.network.is_none() {
                    i.validate(plan)?;
                }
            }
        }
        let mut hints = HashSet::new();
        for placement in &self.placements {
            placement.hint.validate()?;
            coordinates(placement.position)?;
            if !hints.insert(&placement.hint) {
                return Err("Duplicate layout hint".into());
            }
        }
        let mut names = HashSet::new();
        for b in &self.bookmarks {
            text(&b.name)?;
            b.view.validate()?;
            if b.name.trim() != b.name || !names.insert(&b.name) {
                return Err("Duplicate or untrimmed bookmark name".into());
            }
        }
        Ok(())
    }
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > BYTES {
            return Err("Session exceeds 80 MiB".into());
        }
        let s: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        s.validate()?;
        Ok(s)
    }
    pub fn encode(&self) -> Result<Vec<u8>> {
        self.validate()?;
        // Preserve readable small saves. Avoid pretty-print expansion for large banks.
        let compact = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        let bytes = if compact.len() <= 1024 * 1024 {
            serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?
        } else {
            compact
        };
        if bytes.len() > BYTES {
            return Err("Session exceeds 80 MiB".into());
        }
        Ok(bytes)
    }
    pub fn layouts(&self) -> HashMap<Selector, Point> {
        self.nodes
            .iter()
            .filter_map(|n| Some((n.selector.clone(), n.position?)))
            .collect()
    }
    pub fn layout_only(&self, other: &Self) -> bool {
        if self.uuid != other.uuid
            || self.routes != other.routes
            || self.schema != other.schema
            || self.racks != other.racks
            || self.chains != other.chains
        {
            return false;
        }
        let table = |s: &Self| {
            s.nodes
                .iter()
                .map(|n| (n.key.clone(), n.selector.clone()))
                .collect::<HashMap<_, _>>()
        };
        let (before, after) = (table(self), table(other));
        self.routes
            .iter()
            .flat_map(|r| [&r.output, &r.input])
            .all(|e| before.get(&e.node) == after.get(&e.node))
    }
}
pub fn uuid() -> Result<String> {
    std::fs::read_to_string("/proc/sys/kernel/random/uuid")
        .map(|s| s.trim().into())
        .map_err(|e| e.to_string())
}

pub fn dry_run(
    path: &std::path::Path,
    session: Session,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    use crate::{
        graph::Graph,
        model::{Inventory, Record},
        observe,
    };
    struct ReadOnly(Session, bool);
    impl observe::Observer for ReadOnly {
        fn finished(&self) -> bool {
            self.1
        }
        fn snapshot(
            &mut self,
            inv: &Inventory,
            records: Vec<&Record>,
        ) -> std::result::Result<(), Box<dyn std::error::Error>> {
            for line in resolve::preview(&self.0, &Graph::project(inv, records), &HashSet::new()) {
                println!("{line}")
            }
            self.1 = true;
            Ok(())
        }
    }
    observe::observe(path, &mut ReadOnly(session, false))
}

#[cfg(test)]
mod tests;

#[cfg(all(test, feature = "studio"))]
#[test]
fn large_vst3_bank_round_trips_with_state_and_checked_bounds() {
    use shoal::plugins::*;
    let mut doc = effect_session();
    let p = &mut doc.chains.as_mut().unwrap()[0].processors[0];
    let add = |d: &mut Descriptor, index| {
        d.ports.push(Port {
            name: format!("Control {index}"),
            input: true,
            audio: false,
            min: Some(0.),
            max: Some(1.),
            default: 0.25,
            integer: false,
            toggle: false,
            logarithmic: false,
        });
        d.metadata.as_mut().unwrap().pins.push(Pin {
            key: format!("param-{index}"),
            kind: "control".into(),
            unit: "normalised".into(),
            ..Default::default()
        });
    };
    for i in 0..VST3_PARAMETERS {
        add(&mut p.plugin, i);
    }
    p.controls = Instance::defaults(&p.plugin);
    p.presets.get_mut("Other").unwrap().controls = p.controls.clone();
    p.set("param-4095", 0.75).unwrap();
    let bytes = serde_json::to_vec(p).unwrap().len();
    assert!(bytes > 1024 * 1024 && bytes < EDITOR_BYTES);
    let mut invalid = p.plugin.clone();
    invalid.format = "CLAP".into();
    assert!(invalid.validate().is_err());
    invalid.format = "VST3".into();
    add(&mut invalid, VST3_PARAMETERS);
    assert!(invalid.validate().is_err());
    assert_eq!(Session::decode(&doc.encode().unwrap()).unwrap(), doc);
}

#[cfg(all(test, feature = "studio"))]
pub(crate) fn effect_session() -> Session {
    use serde_json::json;
    use shoal::plugins::*;
    let mut doc = Session::decode(include_bytes!("../../tests/m3/sessions/studio.json")).unwrap();
    let plan = &doc.racks.as_ref().unwrap()[0].plan;
    let lane = plan.inputs[0].port.id;
    let mut processors = vec![];
    for (i, (format, streams)) in [
        ("VST3", vec!["component", "controller"]),
        ("CLAP", vec!["clap"]),
    ]
    .into_iter()
    .enumerate()
    {
        let pins = ["in-0-0", "out-0-0"].map(|key| Pin {
            key: key.into(),
            kind: "audio".into(),
            ..Default::default()
        });
        let ports = [true, false].map(|input| Port {
            name: "Audio".into(),
            input,
            audio: true,
            min: None,
            max: None,
            default: 0.,
            toggle: false,
            integer: false,
            logarithmic: false,
        });
        let plugin = Descriptor {
            format: format.into(),
            label: "12345678123456781234567812345678".into(),
            name: "Example".into(),
            maker: "Test".into(),
            uid: 0,
            sha256: "0".repeat(64),
            ports: ports.into(),
            metadata: Some(Metadata {
                midi: false,
                pins: pins.into(),
                stateful: true,
                factory: Default::default(),
                latency: None,
                editor: Some(true),
            }),
        };
        let mut state: State = streams
            .into_iter()
            .enumerate()
            .map(|(j, key)| {
                (
                    key.into(),
                    Property {
                        kind: "bytes-v1".into(),
                        value: json!(format!("00ff{j:02x}")),
                    },
                )
            })
            .collect();
        // Size of the Surge XT program reached by stepping back a patch.
        if let Some(component) = state.get_mut("component") {
            component.value = json!("ab".repeat(157_483));
        }
        seal_streams(&mut state);
        let mut snapshot = Snapshot {
            state: state.clone(),
            controls: Default::default(),
        };
        let prop = snapshot.state.values_mut().next().unwrap();
        prop.value = json!("01ff");
        prop.kind = "bytes-v1".into();
        seal_streams(&mut snapshot.state);
        processors.push(Instance {
            plugin,
            inputs: vec![Some(lane)],
            outputs: vec![lane],
            id: shoal::dsp::Id(912 + i as u128),
            state,
            controls: Default::default(),
            presets: [("Other".into(), snapshot)].into(),
        });
    }
    doc.schema = 4;
    doc.chains = Some(vec![Chain {
        network: None,
        rack: plan.id,
        processors,
    }]);
    doc
}

#[cfg(all(test, feature = "studio"))]
#[test]
fn portable_effect_states_and_presets_are_self_contained() {
    use serde_json::json;
    let doc = effect_session();
    let portable = doc.encode().unwrap();
    let mut imported = Session::decode(&portable).unwrap();
    assert_eq!(imported, doc);
    imported.chains.as_mut().unwrap()[0].processors[1]
        .presets
        .get_mut("Other")
        .unwrap()
        .state
        .get_mut("clap")
        .unwrap()
        .value = json!("00ff");
    assert!(imported.encode().is_err());
}

#[cfg(all(test, feature = "studio"))]
#[test]
fn modern_budget_counts_all_presets_at_exact_limit() {
    use shoal::plugins::*;
    let mut s = effect_session();
    let ps = &mut s.chains.as_mut().unwrap()[0].processors;
    let mut p = ps.remove(0);
    for v in p.state.values_mut() {
        v.kind = "bytes-v1".into();
        v.value = serde_json::json!("ab".repeat(STREAM_BYTES));
    }
    seal_streams(&mut p.state);
    p.validate_controls().unwrap();
    let mut bad = p.state.clone();
    let prop = bad.get_mut("controller").unwrap();
    prop.kind = "bytes-v1".into();
    prop.value = serde_json::json!("ab".repeat(STREAM_BYTES + 1));
    seal_streams(&mut bad);
    assert!(
        p.plugin
            .check_snapshot(&p.controls, &bad)
            .unwrap_err()
            .contains("512 KiB")
    );
    let snap = Snapshot {
        controls: p.controls.clone(),
        state: p.state.clone(),
    };
    p.presets = (0..15).map(|n| (n.to_string(), snap.clone())).collect();
    *ps = vec![p.clone(), p];
    ps[1].id = shoal::dsp::Id(913);
    let charge = |ps: &[Instance]| {
        ps.iter()
            .map(|p| serde_json::to_vec(p).unwrap().len())
            .sum::<usize>()
    };
    let excess = charge(ps) - MODERN_BYTES;
    let prop = ps[1].state.get_mut("component").unwrap();
    prop.value = serde_json::json!("ab".repeat(STREAM_BYTES - excess.div_ceil(2)));
    prop.kind = "bytes-v1".into();
    seal_streams(&mut ps[1].state);
    if excess % 2 == 1 {
        ps[1].plugin.name.push('x');
    }
    assert_eq!(charge(ps), 64 * 1024 * 1024);
    s.validate().unwrap();
    s.chains.as_mut().unwrap()[0].processors[1]
        .plugin
        .name
        .push('x');
    assert!(s.validate().unwrap_err().contains("64 MiB"));
}
