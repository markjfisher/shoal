//! Only descriptions and exact matches leave this module. No worker or IPC handle.
use super::*;
use crate::{
    graph::{Card, Graph},
    model::{Facts, Token},
    patch::{self, End, Pair},
};

pub const MISSING_HARDWARE_ID: &str = "Missing device serial or complete PCI identity";

pub fn playback_target(c: &Card) -> Option<&str> {
    match &c.node.record.facts {
        Facts::Node {
            class: Some(class),
            target,
            ..
        } if class == "Stream/Output/Audio" => target.as_deref(),
        _ => None,
    }
}

#[cfg(feature = "service")]
pub fn eligible_playback(r: &Route, g: &Graph, c: &Card, index: &Index) -> bool {
    if playback_target(c).is_none() {
        return true;
    }
    let Some(target) = &r.include_target else {
        return false;
    };
    let Ok(peer) = index.unique(target) else {
        return false;
    };
    if r.replace {
        return patch::destination::fixed_target(g, c.node.key) == Some(peer.node.key);
    }
    declared(g, c).is_ok_and(|s| s.as_ref() == Some(target))
}

/// A numeric declaration may denote a node ID or a serial. Require
/// independent evidence of the actual destination before widening a rule.
#[cfg(feature = "service")]
pub fn declared(g: &Graph, c: &Card) -> Result<Option<Selector>> {
    let Some(raw) = playback_target(c) else {
        return Ok(None);
    };
    let overridden = patch::destination::overridden_declaration(g, c.node.key);
    let mut matches = g.cards.iter().filter(|peer| {
        if let Some(target) = overridden {
            return peer.node.key == target;
        }
        let named = matches!(&peer.node.record.facts,Facts::Node{name:Some(n),..} if n==raw);
        let numeric = raw
            .parse::<u64>()
            .is_ok_and(|v| v == peer.node.key.id as u64 || Some(v) == peer.node.record.serial);
        (named || numeric)
            && g.wires
                .iter()
                .any(|w| w.from.0 == c.node.key && w.to.0 == peer.node.key)
    });
    let peer = matches
        .next()
        .ok_or("Unverified playback destination · turn Remember off to patch once")?;
    let selector = candidate(g, peer)?;
    if matches.next().is_some()
        || !matches!(&selector,Selector::Virtual{class,..} if matches!(class.as_str(),"Audio/Sink"|"Audio/Sink/Virtual"))
    {
        return Err(
            "Ambiguous or unsupported playback target · turn Remember off to patch once".into(),
        );
    }
    Ok(Some(selector))
}

pub fn candidate(g: &Graph, c: &Card) -> Result<Selector> {
    let Facts::Node {
        name,
        class,
        device,
        application,
        stream,
        profile,
        ..
    } = &c.node.record.facts
    else {
        unreachable!()
    };
    // Classless clients such as pw-mididump can be identified as MIDI
    // filters only while every observed port provides MIDI evidence.
    let class = match class {
        Some(class) => class.clone(),
        None if !c.inputs.is_empty() || !c.outputs.is_empty() => {
            if !c
                .inputs
                .iter()
                .chain(&c.outputs)
                .all(|p| matches!(p.record.facts.route_media(), Some("midi" | "ump")))
            {
                return Err("Missing media.class".into());
            }
            "Midi/Filter".into()
        }
        None => return Err("Missing media.class".into()),
    };
    let selector = if let Some(d) = device {
        let device = g
            .devices
            .iter()
            .find_map(|item| match &item.record.facts {
                Facts::Device { hardware, .. } if item.key.id == *d => hardware.clone(),
                _ => None,
            })
            .ok_or(MISSING_HARDWARE_ID)?;
        Selector::Hardware {
            device,
            profile: profile.clone().ok_or("Missing device.profile.name")?,
            role: name.clone().ok_or("Missing node.name")?,
            class,
        }
    } else if class == "Midi/Bridge" {
        // A bridge multiplexes physical ports from several devices.
        Selector::Virtual {
            name: name.clone().ok_or("Missing MIDI bridge name")?,
            class,
        }
    } else if class.starts_with("Stream/") {
        Selector::Application {
            id: application
                .clone()
                .ok_or("No stable application identity · turn Remember off to patch once")?,
            stream: stream.clone().ok_or("Missing media.name")?,
            class,
        }
    } else {
        if profile.is_some()
            || c.inputs.iter().chain(&c.outputs).any(|p| {
                matches!(
                    p.record.facts,
                    Facts::Port {
                        physical: Some(true),
                        ..
                    }
                )
            })
        {
            return Err("Physical node without device evidence".into());
        }
        Selector::Virtual {
            name: name.clone().ok_or("Missing node.name")?,
            class,
        }
    };
    selector.validate()?;
    Ok(selector)
}

pub struct Index<'a> {
    map: HashMap<Selector, Vec<&'a Card>>,
    pub weak: Vec<(Token, String)>,
    devices: HashMap<(&'static str, &'a str), Vec<u32>>,
}
impl<'a> Index<'a> {
    pub fn new(g: &'a Graph) -> Self {
        let mut index = Self {
            map: HashMap::new(),
            weak: vec![],
            devices: HashMap::new(),
        };
        for d in &g.devices {
            if let Facts::Device {
                hardware: Some(id), ..
            } = &d.record.facts
            {
                index.devices.entry(id.key()).or_default().push(d.key.id);
            }
        }
        for c in &g.cards {
            match candidate(g, c) {
                Ok(s) => index.map.entry(s).or_default().push(c),
                Err(e) => index.weak.push((c.node.key, e)),
            }
        }
        index
    }
    #[cfg(feature = "service")]
    pub(crate) fn bind(&mut self, id: shoal::dsp::Id, card: &'a Card) {
        self.map.insert(Selector::Rack { id }, vec![card]);
    }
    pub fn unique(&self, s: &Selector) -> Result<&'a Card> {
        if matches!(s, Selector::Rack { .. }) && !self.map.contains_key(s) {
            return Err("Blocked · planned rack has no verified worker".into());
        }
        if let Selector::Hardware { device, .. } = s
            && let Some(ids) = self.devices.get(&device.key())
            && ids.len() > 1
        {
            return Err(format!(
                "Ambiguous · {} matches devices {ids:?}",
                device.key().0
            ));
        }
        match self.map.get(s).map(Vec::as_slice).unwrap_or_default() {
            [one] => Ok(*one),
            [] => {
                let mut fields = vec![];
                for (other, cards) in &self.map {
                    let mismatch = match (s, other) {
                        (
                            Selector::Hardware {
                                device: a,
                                profile: p,
                                ..
                            },
                            Selector::Hardware {
                                device: b,
                                profile: q,
                                ..
                            },
                        ) if a == b => {
                            if p != q {
                                "profile"
                            } else {
                                "role or class"
                            }
                        }
                        (
                            Selector::Application { id: a, .. },
                            Selector::Application { id: b, .. },
                        ) if a == b => "stream or class",
                        (Selector::Virtual { name: a, .. }, Selector::Virtual { name: b, .. })
                            if a == b =>
                        {
                            "media class"
                        }
                        _ => continue,
                    };
                    for c in cards {
                        fields.push(format!("{} mismatch at #{}", mismatch, c.node.key.id));
                    }
                }
                fields.sort();
                if fields.is_empty() {
                    Err("Waiting · no matching node".into())
                } else {
                    Err(format!("Blocked · {}", fields.join(", ")))
                }
            }
            many => Err(format!(
                "Ambiguous · nodes {:?}",
                many.iter().map(|c| c.node.key.id).collect::<Vec<_>>()
            )),
        }
    }
    pub fn eligible(&self) -> impl Iterator<Item = (&Selector, Token)> {
        self.map
            .iter()
            .filter(|(s, _)| self.unique(s).is_ok())
            .map(|(s, v)| (s, v[0].node.key))
    }
    pub fn endpoint(
        &self,
        nodes: &HashMap<&str, &Selector>,
        e: &Endpoint,
        out: bool,
    ) -> Result<End> {
        let c = self
            .unique(nodes[e.node.as_str()])
            .map_err(|why| format!("{} · {why}", e.node))?;
        if out && e.media == "audio" && playback_target(c).is_some() {
            return Err("Waiting · playback has an explicit destination".into());
        }
        Self::port(c, e, out)
    }

    #[cfg(feature = "service")]
    pub(crate) fn streams(&self, selector: &Selector) -> &[&'a Card] {
        match selector {
            Selector::Application { .. } => self.map.get(selector).map_or(&[], Vec::as_slice),
            _ => &[],
        }
    }

    pub(crate) fn port(c: &Card, e: &Endpoint, out: bool) -> Result<End> {
        let ports = if out { &c.outputs } else { &c.inputs };
        let mut matches = vec![];
        let mut reasons = vec![];
        for p in ports {
            if let Facts::Port { name, channel, .. } = &p.record.facts
                && name.as_ref() == Some(&e.port)
            {
                if p.record.facts.route_media() != Some(e.media.as_str()) {
                    reasons.push(format!("media #{}", p.key.id))
                } else if e.media == "audio" && channel != &e.channel {
                    reasons.push(format!("channel #{}", p.key.id))
                } else {
                    matches.push(p.key)
                }
            }
        }
        match matches.as_slice() {
            [k] => Ok((c.node.key, *k)),
            [] if reasons.is_empty() => Err(format!(
                "Waiting · {} {} port {}",
                e.node,
                if out { "output" } else { "input" },
                e.port
            )),
            [] => Err(format!(
                "Blocked · {} {} mismatch {}",
                e.node,
                e.port,
                reasons.join(", ")
            )),
            _ => Err(format!(
                "Ambiguous · port {} {:?}",
                e.port,
                matches.iter().map(|k| k.id).collect::<Vec<_>>()
            )),
        }
    }
}

pub fn preview(session: &Session, g: &Graph, owned: &HashSet<Token>) -> Vec<String> {
    let g = g.routing();
    let index = Index::new(g);
    let nodes = session
        .nodes
        .iter()
        .map(|n| (n.key.as_str(), &n.selector))
        .collect();
    let mut lines = vec![];
    let mut matched = 0;
    let mut count = 0;
    for n in &session.nodes {
        if n.position.is_none() {
            continue;
        }
        count += 1;
        match index.unique(&n.selector) {
            Ok(_) => matched += 1,
            Err(e) => lines.push(format!("{} · {e} · {:?}", n.key, n.selector)),
        }
    }
    let external = g
        .wires
        .iter()
        .filter(|w| !owned.contains(&w.link.key))
        .count();
    lines.insert(
        0,
        format!(
            "Layout {matched}/{count} matched · {external} external links unchanged · 0 releases"
        ),
    );
    if session.has_racks() {
        lines.extend(racks::describe(session));
        lines.extend(rack_feedback(session, g, &index));
    }
    for (k, e) in &index.weak {
        lines.push(format!("Blocked · node #{} · {e}", k.id));
    }
    let mut proposed = vec![];
    let mut creates = vec![];
    for r in &session.routes {
        if let Some(Selector::Virtual { name, .. }) = &r.include_target {
            lines.push(format!(
                "{} · default playback plus streams targeting {name}",
                r.key
            ));
        }
        let mut describe = || -> Result<String> {
            if let Some(why) = &r.paused {
                return Ok(format!("Paused · {why}"));
            }
            let output = index.endpoint(&nodes, &r.output, true);
            let input = index.endpoint(&nodes, &r.input, false);
            if let (Err(a), Err(b)) = (&output, &input) {
                return Err(format!("{a} / {b}"));
            }
            let p = Pair(output?, input?);
            let existing = g.wires.iter().filter(|w| p.matches(w)).collect::<Vec<_>>();
            match existing.as_slice() {
                [] => {
                    patch::plan(g, p, false, None, owned).map_err(|e| format!("Blocked · {e}"))?;
                    proposed.push(p);
                    creates.push((lines.len(), r));
                    Ok("Would create".into())
                }
                [w] => {
                    let Facts::Link { state, .. } = &w.link.record.facts else {
                        unreachable!()
                    };
                    let state = state.as_deref().unwrap_or("unknown");
                    Ok(format!(
                        "{} · {} #{} · {state}",
                        if matches!(state, "paused" | "active") {
                            "Satisfied"
                        } else {
                            "Conflict"
                        },
                        if owned.contains(&w.link.key) {
                            "temporary"
                        } else {
                            "external"
                        },
                        w.link.key.id
                    ))
                }
                _ => Ok("Conflict · multiple observed matches".into()),
            }
        };

        lines.push(format!(
            "{} · {} · {} / {} to {} / {}",
            r.key,
            describe().unwrap_or_else(|e| e),
            r.output.node,
            r.output.port,
            r.input.node,
            r.input.port
        ));
    }
    if patch::feedback(g, &proposed) {
        for (i, r) in creates {
            lines[i] = format!(
                "{} · Blocked · combined feedback risk · {} / {} to {} / {}",
                r.key, r.output.node, r.output.port, r.input.node, r.input.port
            );
        }
    }
    lines
}

pub fn rack_feedback(session: &Session, g: &Graph, index: &Index<'_>) -> Vec<String> {
    racks::feedback(session, &rack_edges(session, g, index))
}
pub fn rack_edges(session: &Session, g: &Graph, index: &Index<'_>) -> Vec<(String, String)> {
    // Fold observed paths through unsaved intermediate nodes into
    // the proposed graph. Control characters are illegal in saved keys.
    let keys = session
        .nodes
        .iter()
        .filter_map(|n| Some((index.unique(&n.selector).ok()?.node.key, &n.key)))
        .collect::<HashMap<_, _>>();
    let key = |k: Token| {
        keys.get(&k)
            .map_or_else(|| format!("\0{}", k.id), |s| (*s).clone())
    };
    g.wires
        .iter()
        .filter(|w| !patch::midi_output(g, w.from))
        .map(|w| (key(w.from.0), key(w.to.0)))
        .collect()
}
