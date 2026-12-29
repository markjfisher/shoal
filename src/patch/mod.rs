//! Pure routing decisions over a confirmed snapshot. Nothing in this module
//! infers ownership from names, endpoint equality or object properties.
pub mod destination;
pub mod native;
#[cfg(feature = "service")]
pub mod volume;
mod worker;
use crate::{
    graph::{Card, Graph, Item, Wire},
    model::{Facts, Media, Token},
};
use std::collections::HashSet;
pub use worker::{Client, Server, Status, Worker, channel};

pub type End = (Token, Token);
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Pair(pub End, pub End);
impl Pair {
    pub fn matches(self, w: &Wire) -> bool {
        self == Self(w.from, w.to)
    }
}
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Leg {
    pub pair: Pair,
    pub existing: Option<Token>,
    pub contributors: Vec<Token>,
    pub label: String,
}
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Plan {
    pub legs: Vec<Leg>,
    pub remove: bool,
    pub stereo: bool,
}
#[derive(Clone)]
pub struct Request {
    pub id: u64,
    pub generation: u64,
    pub revision: u64,
    pub plan: Plan,
}
pub fn endpoint(g: &Graph, e: End, out: bool) -> Result<(&Card, &Item), String> {
    let c = g
        .cards
        .iter()
        .find(|c| c.node.key == e.0)
        .ok_or("Node disappeared or was replaced")?;
    let ports = if out { &c.outputs } else { &c.inputs };
    let p = ports
        .iter()
        .find(|p| p.key == e.1)
        .ok_or("Wrong direction or changed port. Connect one output and one input.")?;
    Ok((c, p))
}
pub fn describe(g: &Graph, e: End, out: bool) -> String {
    let Ok((c, p)) = endpoint(g, e, out) else {
        return "Missing endpoint".into();
    };
    let Facts::Port { name, channel, .. } = &p.record.facts else {
        unreachable!()
    };
    format!(
        "{} #{} / {} [{}] #{}",
        crate::workspace::friendly(g, c),
        e.0.id,
        name.as_deref().unwrap_or("?"),
        match p.record.facts.route_media() {
            Some("midi") => "MIDI",
            Some("ump") => "UMP",
            _ => channel.as_deref().unwrap_or("?"),
        },
        e.1.id
    )
}
fn channel_name(p: &Item) -> Option<&str> {
    if let Facts::Port { channel, .. } = &p.record.facts {
        channel.as_deref()
    } else {
        None
    }
}
fn stereo_end(g: &Graph, e: End, out: bool, ch: &str) -> Result<End, String> {
    let (c, p) = endpoint(g, e, out)?;
    if p.record.facts.route_media() != Some("audio")
        || !matches!(channel_name(p), Some("FL" | "FR"))
    {
        return Err("Stereo requires FL and FR. Patch AUX or mono individually".into());
    }
    let mut ports = if out { &c.outputs } else { &c.inputs }
        .iter()
        .filter(|p| channel_name(p) == Some(ch));
    let first = ports
        .next()
        .ok_or_else(|| format!("Missing {ch} on node #{}", e.0.id))?;
    if ports.next().is_some() {
        return Err(format!(
            "Ambiguous {ch} on node #{}. Patch individually",
            e.0.id
        ));
    }
    Ok((e.0, first.key))
}
fn stereo_pair(g: &Graph, left: Pair, right: Pair) -> Result<(), String> {
    for (ch, p) in [("FL", left), ("FR", right)] {
        if stereo_end(g, left.0, true, ch)? != p.0 || stereo_end(g, left.1, false, ch)? != p.1 {
            return Err("Stereo membership changed".into());
        }
    }
    Ok(())
}
pub fn feedback(g: &Graph, pairs: &[Pair]) -> bool {
    // Treat a node as forwarding within each signal family, including monitors.
    pairs.iter().any(|p| feedback_for(g, pairs, p))
}
pub(crate) fn midi_output(g: &Graph, from: End) -> bool {
    endpoint(g, from, true).is_ok_and(|(_, p)| {
        matches!(
            p.record.facts,
            Facts::Port {
                media: Some(Media::Midi),
                ..
            }
        )
    })
}
pub fn feedback_for(g: &Graph, pairs: &[Pair], Pair(from, (dst, _)): &Pair) -> bool {
    let midi = midi_output(g, *from);
    let mut stack = vec![*dst];
    let mut seen = HashSet::new();
    while let Some(n) = stack.pop() {
        if n == from.0 {
            return true;
        }
        if seen.insert(n) {
            stack.extend(
                g.wires
                    .iter()
                    .filter(|w| w.from.0 == n && midi_output(g, w.from) == midi)
                    .map(|w| w.to.0),
            );
            stack.extend(
                pairs
                    .iter()
                    .filter(|p| p.0.0 == n && midi_output(g, p.0) == midi)
                    .map(|p| p.1.0),
            );
        }
    }
    false
}
pub fn plan(
    g: &Graph,
    pair: Pair,
    stereo: bool,
    remove: Option<Token>,
    owned: &HashSet<Token>,
) -> Result<Plan, String> {
    let pairs = if stereo {
        let mut pairs = vec![];
        for ch in ["FL", "FR"] {
            pairs.push(Pair(
                stereo_end(g, pair.0, true, ch)?,
                stereo_end(g, pair.1, false, ch)?,
            ));
        }
        if !pairs.contains(&pair) {
            return Err("Start stereo from matching left or right channels".into());
        }
        pairs
    } else {
        vec![pair]
    };
    if remove.is_none() && feedback(g, &pairs) {
        return Err(
            "Potential feedback through this node or its monitors. Choose another destination"
                .into(),
        );
    }
    let mut legs = vec![];
    for p in pairs {
        let mut protocol = None;
        for (e, out) in [(p.0, true), (p.1, false)] {
            let (c, port) = endpoint(g, e, out)?;
            let media = port
                .record
                .facts
                .route_media()
                .ok_or("Choose identified audio or MIDI ports")?;
            if protocol.replace(media).is_some_and(|prev| prev != media) {
                return Err("Match audio to audio, MIDI to MIDI or UMP to UMP".into());
            }
            if stereo && media != "audio" {
                return Err("Stereo requires audio ports".into());
            }
            // Link creation uses the factory. Ports expose RX, not a mutable port method.
            if c.node.record.permissions & 0o700 != 0o700
                || port.record.permissions & 0o500 != 0o500
            {
                return Err(format!("Insufficient permissions for port #{}", e.1.id));
            }
        }
        let mut matches = g.wires.iter().filter(|w| p.matches(w));
        let existing = if let Some(key) = remove {
            let w = if pair == p {
                matches.find(|w| w.link.key == key)
            } else {
                let first = matches.next();
                if matches.next().is_some() {
                    return Err("Ambiguous stereo companion. Remove individually".into());
                }
                first
            }
            .ok_or("Missing link. Inspect the current topology")?;
            if !owned.contains(&w.link.key) {
                return Err(
                    "External link. Only links owned by this patching authority can be removed"
                        .into(),
                );
            }
            Some(w.link.key)
        } else {
            matches.next().map(|w| w.link.key)
        };
        let contributors = g
            .wires
            .iter()
            .filter(|w| w.to == p.1 && !p.matches(w))
            .map(|w| w.link.key)
            .collect();
        legs.push(Leg {
            pair: p,
            existing,
            contributors,
            label: format!("{} to {}", describe(g, p.0, true), describe(g, p.1, false)),
        });
    }
    Ok(Plan {
        legs,
        remove: remove.is_some(),
        stereo,
    })
}
/// Capture the exact reviewed links. Never derive companions from channel labels.
pub fn disconnect(g: &Graph, keys: &[Token], owned: &HashSet<Token>) -> Result<Plan, String> {
    if keys.is_empty() {
        return Err("Select connections first".into());
    }
    let mut seen = HashSet::new();
    let mut legs = Vec::new();
    for &key in keys {
        if !seen.insert(key) {
            return Err("Repeated link".into());
        }
        let w = g
            .wires
            .iter()
            .find(|w| w.link.key == key)
            .ok_or("Selected link disappeared")?;
        let one = plan(g, Pair(w.from, w.to), false, Some(key), owned)
            .map_err(|e| format!("Link #{} · {e}", key.id))?;
        legs.extend(one.legs);
    }
    Ok(Plan {
        legs,
        remove: true,
        stereo: false,
    })
}
impl Plan {
    pub fn validate(&self, g: &Graph, owned: &HashSet<Token>) -> Result<(), String> {
        if self.remove && !self.stereo {
            let keys = self
                .legs
                .iter()
                .filter_map(|l| l.existing)
                .collect::<Vec<_>>();
            return if disconnect(g, &keys, owned)? == *self {
                Ok(())
            } else {
                Err("Selected connections changed".into())
            };
        }
        let first = self.legs.first().ok_or("Empty plan")?;
        let now = plan(
            g,
            first.pair,
            self.stereo,
            if self.remove { first.existing } else { None },
            owned,
        )?;
        if self != &now {
            return Err("Topology changed. Review the current connections".into());
        }
        Ok(())
    }
}

// Resolve only the mapping here. Once both matching audio channels exist,
// a failed safety check must never silently downgrade the gesture to mono.
pub fn gesture(g: &Graph, p: Pair, auto: bool) -> Result<Option<Plan>, String> {
    if g.wires.iter().any(|w| p.matches(w)) {
        return Ok(None);
    }
    let single = plan(g, p, false, None, &HashSet::new())?;
    if auto {
        for (anchor, other) in [("FL", "FR"), ("FR", "FL")] {
            if stereo_end(g, p.0, true, anchor) == Ok(p.0)
                && stereo_end(g, p.1, false, anchor) == Ok(p.1)
                && let Ok(from) = stereo_end(g, p.0, true, other)
                && let Ok(to) = stereo_end(g, p.1, false, other)
                && [(from, true), (to, false)].iter().all(|&(e, out)| {
                    endpoint(g, e, out).is_ok_and(|(_, item)| {
                        matches!(
                            item.record.facts,
                            Facts::Port {
                                media: Some(Media::Audio),
                                ..
                            }
                        )
                    })
                })
            {
                return plan(g, p, true, None, &HashSet::new()).map(Some);
            }
        }
    }
    Ok(Some(single))
}

/// One-shot consent names a concrete wire, never a pair to resolve later.
/// The service and the registry thread independently rebuild this evidence.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct External {
    pub token: Token,
    pub serial: u64,
    pub leg: Leg,
}
impl External {
    pub fn review(g: &Graph, key: Token, owned: &HashSet<Token>) -> Result<Self, String> {
        let w = g
            .wires
            .iter()
            .find(|w| w.link.key == key)
            .ok_or("External link disappeared")?;
        if owned.contains(&key) || w.link.record.permissions & 0o100 == 0 {
            return Err("Expected an external link with execute permission".into());
        }
        let pair = Pair(w.from, w.to);
        let leg = Leg {
            pair,
            existing: Some(key),
            contributors: g
                .wires
                .iter()
                .filter(|o| o.to == w.to && o.link.key != key)
                .map(|o| o.link.key)
                .collect(),
            label: format!(
                "{} to {}",
                describe(g, w.from, true),
                describe(g, w.to, false)
            ),
        };
        Ok(Self {
            token: key,
            serial: w
                .link
                .record
                .serial
                .ok_or("External link lacks object.serial")?,
            leg,
        })
    }
    pub fn plan(&self) -> Plan {
        Plan {
            legs: vec![self.leg.clone()],
            remove: true,
            stereo: false,
        }
    }
}

/// Evidence for one selected wire. None of these fields grants permission
/// to remove a different stream with the same endpoint names.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Removal {
    pub leg: Leg,
    pub external_serial: Option<u64>,
    pub route: Option<String>,
}
impl Removal {
    pub fn snapshot(
        g: &Graph,
        key: Token,
        owned: &HashSet<Token>,
        route: Option<String>,
    ) -> Result<Self, String> {
        let (leg, external_serial) = if owned.contains(&key) {
            (disconnect(g, &[key], owned)?.legs.remove(0), None)
        } else {
            let review = External::review(g, key, owned)?;
            (review.leg, Some(review.serial))
        };
        Ok(Self {
            leg,
            external_serial,
            route,
        })
    }
}
