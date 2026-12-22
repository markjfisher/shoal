//! WirePlumber owns the primary preference. Only a reviewed gesture may write
//! metadata. In particular a later desktop move must never trigger a replay.
use super::*;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::mpsc, time::Instant};

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stream {
    pub scope: Option<String>,
    pub object: Option<String>,
    pub legacy: Option<String>,
    pub blocked: bool,
}
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Target {
    object: Option<String>,
    node: Option<String>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Policy {
    pub metadata: Option<u32>,
    pub default_sink: Option<String>,
    pub streams: BTreeMap<u32, Stream>,
    pub targets: BTreeMap<u32, Target>,
}
impl Policy {
    pub fn property(&mut self, id: u32, key: Option<&str>, value: Option<&str>) -> bool {
        if id == 0 && matches!(key, None | Some("default.audio.sink")) {
            let name = value
                .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                .and_then(|v| v["name"].as_str().map(String::from));
            return std::mem::replace(&mut self.default_sink, name.clone()) != name;
        }
        let mut t = self.targets.get(&id).cloned().unwrap_or_default();
        match key {
            Some("target.object") => t.object = value.map(String::from),
            Some("target.node") => t.node = value.map(String::from),
            None => t = Target::default(),
            _ => return false,
        }
        if t == Target::default() {
            self.targets.remove(&id).is_some()
        } else if self.targets.get(&id) == Some(&t) {
            false
        } else {
            self.targets.insert(id, t);
            true
        }
    }
}

// Cross the observer boundary only after validating the exact graph revision.
pub struct Write {
    pub generation: u64,
    pub revision: u64,
    pub subjects: Vec<u32>,
    pub value: String,
    pub until: Instant,
    pub sent: mpsc::Sender<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Move {
    pub source: Token,
    pub sink: Token,
    pub reset: bool,
    pub scope: String,
    pub value: String,
    pub members: Vec<Member>,
    pub release: Vec<Token>,
    metadata: u32,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Member {
    pub stream: Token,
    pub previous: Token,
    pub plan: Plan,
    pub keep: Vec<Token>,
    primary_links: Vec<Token>,
    declaration: Stream,
    target: Target,
}

fn sink_name(c: &Card) -> Option<&str> {
    match &c.node.record.facts {
        Facts::Node {
            name: Some(n),
            class: Some(k),
            ..
        } if matches!(k.as_str(), "Audio/Sink" | "Audio/Sink/Virtual") && !n.is_empty() => Some(n),
        _ => None,
    }
}
fn unique(g: &Graph, mut test: impl FnMut(&Card) -> bool) -> Result<Token, String> {
    let mut it = g.cards.iter().filter(|c| sink_name(c).is_some() && test(c));
    let c = it.next().ok_or("Playback sink unavailable")?;
    if it.next().is_some() {
        return Err("Ambiguous playback sink".into());
    }
    Ok(c.node.key)
}
fn by_name(g: &Graph, name: &str) -> Result<Token, String> {
    unique(g, |c| sink_name(c) == Some(name))
}
fn primary(g: &Graph, d: &Stream, t: &Target) -> Result<Token, String> {
    let value = t
        .object
        .as_ref()
        .map(|s| (s, false))
        .or_else(|| t.node.as_ref().map(|s| (s, true)))
        .or_else(|| d.object.as_ref().map(|s| (s, false)))
        .or_else(|| d.legacy.as_ref().map(|s| (s, true)));
    if let Some((s, legacy)) = value
        && s != "-1"
    {
        return if let Ok(n) = s.parse::<u64>() {
            unique(g, |c| {
                if legacy {
                    c.node.key.id as u64 == n
                } else {
                    c.node.record.serial == Some(n)
                }
            })
        } else {
            by_name(g, s)
        };
    }
    by_name(
        g,
        g.policy
            .default_sink
            .as_deref()
            .ok_or("No desktop default sink")?,
    )
}

fn mapping(g: &Graph, src: &Card, dst: &Card) -> Result<Plan, String> {
    let stereo = match (src.outputs.len(), dst.inputs.len()) {
        (2, 2) => true,
        (1, 1)
            if channel_name(&src.outputs[0]) == Some("MONO")
                && channel_name(&dst.inputs[0]) == Some("MONO") =>
        {
            false
        }
        _ => {
            return Err(
                "Replace requires matching stereo or mono. Use Add for individual ports".into(),
            );
        }
    };
    let mut p = Pair(
        (src.node.key, src.outputs[0].key),
        (dst.node.key, dst.inputs[0].key),
    );
    if stereo {
        p = Pair(
            stereo_end(g, p.0, true, "FL")?,
            stereo_end(g, p.1, false, "FL")?,
        );
    }
    plan(g, p, stereo, None, &HashSet::new())
}

/// An observed policy choice owns primary link creation. Waiting here keeps
/// a coincident saved send from racing the policy on a newly restored stream.
pub fn selected(g: &Graph, stream: Token) -> Option<Token> {
    let d = g.policy.streams.get(&stream.id)?;
    let t = g.policy.targets.get(&stream.id)?;
    primary(g, d, t).ok()
}

/// When a policy override has moved the original peer, keep the already
/// approved declaration identifiable without confusing IDs and serials.
pub fn overridden_declaration(g: &Graph, stream: Token) -> Option<Token> {
    let d = g.policy.streams.get(&stream.id)?;
    g.policy.targets.get(&stream.id)?;
    primary(g, d, &Target::default()).ok()
}

#[cfg(feature = "gui")]
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Origin {
    Default,
    Application,
    Desktop,
}

#[cfg(feature = "gui")]
pub fn current(g: &Graph, stream: Token) -> Option<(Token, Origin)> {
    let d = g.policy.streams.get(&stream.id)?;
    let t = g
        .policy
        .targets
        .get(&stream.id)
        .cloned()
        .unwrap_or_default();
    let origin = match t.object.as_deref().or(t.node.as_deref()) {
        Some("-1") => Origin::Default,
        Some(_) => Origin::Desktop,
        None if d
            .object
            .as_deref()
            .or(d.legacy.as_deref())
            .is_some_and(|s| s != "-1") =>
        {
            Origin::Application
        }
        None => Origin::Default,
    };
    Some((primary(g, d, &t).ok()?, origin))
}

impl Move {
    pub fn review(
        g: &Graph,
        source: Token,
        to: Option<Token>,
        owned: &HashSet<Token>,
    ) -> Result<Self, String> {
        let policy = &g.policy;
        let metadata = policy
            .metadata
            .ok_or("Writable desktop policy metadata unavailable")?;
        let scope = policy
            .streams
            .get(&source.id)
            .and_then(|s| s.scope.clone())
            .ok_or("Select an application playback stream with a known desktop identity")?;
        if scope.chars().any(char::is_control) || scope.ends_with(':') {
            return Err("Cannot display a reliable desktop identity".into());
        }
        let reset = to.is_none();
        let sink = match to {
            Some(t) => t,
            None => by_name(
                g,
                policy
                    .default_sink
                    .as_deref()
                    .ok_or("No desktop default sink")?,
            )?,
        };
        let dst = g
            .cards
            .iter()
            .find(|c| c.node.key == sink)
            .ok_or("Sink retired")?;
        let name = sink_name(dst).ok_or("Choose a playback sink or use Add")?;
        by_name(g, name)?;
        let value = if reset {
            "-1".into()
        } else {
            dst.node.record.serial.ok_or("No sink serial")?.to_string()
        };
        let mut members = vec![];
        let mut release = vec![];
        for c in &g.cards {
            let stream = c.node.key;
            let Some(d) = policy.streams.get(&stream.id) else {
                continue;
            };
            if d.scope.as_ref() != Some(&scope) {
                continue;
            }
            let t = policy.targets.get(&stream.id).cloned().unwrap_or_default();
            // Only the deliberately selected stream can override a target.
            if stream != source
                && (reset
                    || d.object.is_some()
                    || d.legacy.is_some()
                    || t != Target::default()
                    || d.blocked)
            {
                continue;
            }
            if !matches!(&c.node.record.facts,Facts::Node{class:Some(k),..} if k=="Stream/Output/Audio")
            {
                return Err("Playback stream changed".into());
            }
            if d.blocked || c.node.record.permissions & 0o010 == 0 {
                return Err("Stream disallows remembered moves or metadata access".into());
            }
            if reset
                && t.object
                    .as_ref()
                    .or(t.node.as_ref())
                    .is_none_or(|s| s == "-1")
            {
                return Err("No current desktop preference on this stream".into());
            }
            let previous = primary(g, d, &t)?;
            let plan = mapping(g, c, dst)?;
            let mut keep = vec![];
            let mut old = HashSet::new();
            let mut primary_links = vec![];
            for w in g.wires.iter().filter(|w| w.from.0 == stream) {
                if w.to.0 == previous && !owned.contains(&w.link.key) {
                    primary_links.push(w.link.key);
                    if !old.insert(w.from) {
                        return Err("Ambiguous primary wires".into());
                    }
                } else if w.to.0 == sink {
                    if !owned.contains(&w.link.key)
                        || !plan.legs.iter().any(|l| l.existing == Some(w.link.key))
                    {
                        return Err("Existing send cannot be handed off safely".into());
                    }
                    release.push(w.link.key);
                } else {
                    keep.push(w.link.key)
                }
            }
            if old.len() != c.outputs.len() {
                return Err("Waiting for all current primary channels".into());
            }
            members.push(Member {
                stream,
                previous,
                plan,
                keep,
                primary_links,
                declaration: d.clone(),
                target: t,
            });
        }
        if !members.iter().any(|m| m.stream == source) {
            return Err("Stream retired".into());
        }
        Ok(Self {
            metadata,
            source,
            sink,
            reset,
            scope,
            value,
            members,
            release,
        })
    }
    pub fn after_release(&mut self) {
        for m in &mut self.members {
            for l in &mut m.plan.legs {
                if l.existing.is_some_and(|k| self.release.contains(&k)) {
                    l.existing = None
                }
                l.contributors.retain(|k| !self.release.contains(k));
            }
        }
        self.release.clear();
    }
    pub fn confirmed(&self, g: &Graph) -> bool {
        if g.policy.metadata != Some(self.metadata)
            || (self.reset
                && by_name(g, g.policy.default_sink.as_deref().unwrap_or("")).ok()
                    != Some(self.sink))
        {
            return false;
        }
        self.members
            .iter()
            .all(|m| m.confirmed(g, self.sink, &self.value))
    }
}

impl Member {
    fn confirmed(&self, g: &Graph, sink: Token, value: &str) -> bool {
        let wires = || g.wires.iter().filter(|w| w.from.0 == self.stream);
        let current = g
            .policy
            .targets
            .get(&self.stream.id)
            .and_then(|t| t.object.as_deref());
        if current != Some(value)
            || wires().filter(|w| w.to.0 == sink).count() != self.plan.legs.len()
        {
            return false;
        }
        if self.previous != sink
            && wires().any(|w| w.to.0 == self.previous && !self.keep.contains(&w.link.key))
        {
            return false;
        }
        if !self.keep.iter().all(|k| wires().any(|w| w.link.key == *k)) {
            return false;
        }
        self.plan.legs.iter().all(|l| {
            wires().any(|w| {
                let Facts::Link {
                    state: Some(s),
                    error: None,
                    ..
                } = &w.link.record.facts
                else {
                    return false;
                };
                l.pair.matches(w) && (s == "active" || s == "paused")
            })
        })
    }
}
