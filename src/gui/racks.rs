//! Display-only projection of an attached session. A declaration never
//! supplies a graph object. Labels exist only for complete, current bindings.
use super::{managed::State, patchbay::Patchbay};
use crate::{
    graph::Graph,
    model::{Facts, Token},
    session::{self, Result, Session},
    workspace::Target,
};
use serde::Deserialize;
use serde_json::Value;
use shoal::dsp::Id;
use std::collections::HashMap;

#[derive(Deserialize)]
#[cfg_attr(feature = "gui-qa", derive(serde::Serialize))]
pub struct Worker {
    pub transient: Option<Temporary>,
    pub id: Id,
    pub state: String,
    pub fault: Option<String>,
    pub generation: Option<u64>,
    pub pid: Option<u32>,
    pub restart_required: bool,
    pub plugin_startup: Option<String>,
    safety_mute: bool,
    render_permitted: bool,
    pub binding: Option<Binding>,
}

#[derive(Deserialize)]
#[cfg_attr(feature = "gui-qa", derive(serde::Serialize))]
pub struct Binding {
    pub node: Token,
    pub serial: u64,
    pub ports: Vec<(Id, Token, u64)>,
}

impl Worker {
    pub fn startup_label(&self) -> Option<&'static str> {
        match self.plugin_startup.as_deref() {
            Some("queued") => Some("Waiting to load plugins…"),
            Some("loading") => Some("Loading plugins…"),
            _ => None,
        }
    }
    pub fn start_label(&self, s: &State) -> &'static str {
        if s.offline_failure(self.id).is_some() {
            "Recover and restart…"
        } else if self.restart_required {
            "Restart…"
        } else {
            "Start…"
        }
    }
}
impl State {
    pub fn offline_failure(&self, id: Id) -> Option<&str> {
        if !self.data["live_studio"].is_object() {
            return None;
        }
        self.data["studio"]["faults"][id.to_string()].as_str()
    }
}

pub struct Racks {
    pub workers: Vec<Worker>,
    pub names: HashMap<Token, String>,
}

impl Racks {
    pub fn decode(data: &Value, doc: &Session, g: &Graph) -> Result<Option<Self>> {
        let Some(rows) = data.get("muted_workers") else {
            return Ok(None);
        };
        let private = data["private_diagnostic"] == true
            || (cfg!(feature = "production") && data["live_studio"].is_object());
        if private
            && (!cfg!(feature = "private-d5") || data["fixture_routing"] != true || doc.schema < 3)
        {
            return Err("Private native diagnostic requires the matching diagnostic client".into());
        }
        let workers: Vec<Worker> =
            serde_json::from_value(rows.clone()).map_err(|e| e.to_string())?;
        let defs = doc.racks.as_deref().ok_or("Missing rack declarations")?;
        if workers.len() != defs.len() {
            return Err("Incomplete worker list".into());
        }
        let mut names = HashMap::new();
        for (w, d) in workers.iter().zip(defs) {
            if w.id != d.plan.id
                || !matches!(
                    w.state.as_str(),
                    "bound" | "stopped" | "starting" | "quarantined"
                )
                || w.safety_mute == w.render_permitted
                || (w.render_permitted && (!private || w.binding.is_none()))
                || (w.state == "bound") != w.binding.is_some()
            {
                return Err("Unexpected worker identity or safety state".into());
            }
            if let Some(t) = &w.transient
                && (w.binding.is_none()
                    || t.ticket.is_empty()
                    || t.peer.is_some()
                        && session::racks::stereo_peer(&d.plan, t.address) != t.peer
                    || d.plan
                        .clone()
                        .set_target(t.address, t.target, true)
                        .is_err())
            {
                return Err("Invalid temporary rack target".into());
            }
            let Some(b) = &w.binding else { continue };
            if w.pid.is_none() || w.generation.is_none() {
                return Err("Missing worker identity".into());
            }
            let card = g
                .cards
                .iter()
                .find(|c| c.node.key == b.node && c.node.record.serial == Some(b.serial))
                .ok_or("Stale rack node")?;
            let machine = format!("shoal-{}-{}", doc.uuid, w.id);
            if !matches!(&card.node.record.facts, Facts::Node { name: Some(n), .. } if n == &machine)
                || card.inputs.len() != d.plan.external(false).count()
                || card.outputs.len() != d.plan.external(true).count()
                || b.ports.len() != card.inputs.len() + card.outputs.len()
                || names.insert(b.node, d.name.clone()).is_some()
            {
                return Err("Rack boundary changed".into());
            }
            for ((out, p), &(id, key, serial)) in session::racks::ports(&d.plan).zip(&b.ports) {
                let side = if out { &card.outputs } else { &card.inputs };
                let machine = p.machine_name();
                let valid = side.iter().any(|item| {
                    item.key == key
                        && item.record.serial == Some(serial)
                        && matches!(&item.record.facts, Facts::Port { name:Some(n), channel, .. }
                            if n == &machine && channel == &p.channel)
                });
                if p.id != id || !valid {
                    return Err("Stale rack port".into());
                }
                if names.insert(key, p.label.clone()).is_some() {
                    return Err("Duplicate rack port".into());
                }
            }
        }
        Ok(Some(Self { workers, names }))
    }
    pub fn worker(&self, node: Token) -> Option<&Worker> {
        self.workers
            .iter()
            .find(|w| w.binding.as_ref().is_some_and(|b| b.node == node))
    }
}

impl Patchbay {
    pub fn rack_index<'g>(&self, g: &'g Graph) -> session::resolve::Index<'g> {
        let mut index = session::resolve::Index::new(g);
        if let Some(racks) = self.rack_state().and_then(|s| s.racks.as_ref()) {
            for c in &g.cards {
                if let Some(w) = racks.worker(c.node.key) {
                    index.bind(w.id, c)
                }
            }
        }
        index
    }
    pub fn rack_state(&self) -> Option<&State> {
        self.managed
            .as_ref()?
            .state
            .as_deref()
            .filter(|s| s.racks.is_some())
    }
    pub fn diagnostic(&self) -> bool {
        self.rack_state().is_some_and(State::diagnostic)
    }
    pub fn rack_name(&self, k: Token) -> Option<&str> {
        self.rack_state()?
            .racks
            .as_ref()?
            .names
            .get(&k)
            .map(String::as_str)
    }
}

impl State {
    pub fn native_label(&self) -> &'static str {
        if !self.data["live_studio"].is_object() {
            return "Private diagnostic";
        }
        if !self.active() {
            return "Studio inactive";
        }
        if self
            .racks
            .as_ref()
            .is_some_and(|r| r.workers.iter().any(|w| !w.render_permitted))
        {
            return "Live · inspect inactive racks";
        }
        "Live"
    }
    pub fn diagnostic(&self) -> bool {
        self.data["private_diagnostic"] == true
            || (cfg!(feature = "production") && self.data["live_studio"].is_object())
    }
    pub fn rack_endpoint(&self, e: &session::Endpoint) -> Option<(String, Option<Target>)> {
        let (i, d) = self
            .doc
            .racks
            .as_ref()?
            .iter()
            .enumerate()
            .find(|(_, d)| d.plan.id.to_string() == e.node)?;
        let (j, (_, p)) = session::racks::ports(&d.plan)
            .enumerate()
            .find(|(_, (_, p))| p.machine_name() == e.port)?;
        let target = self.racks.as_ref()?.workers[i]
            .binding
            .as_ref()
            .map(|b| Target {
                node: b.node,
                port: Some(b.ports[j].1),
            });
        Some((format!("{} / {}", d.name, p.label), target))
    }
}

#[derive(serde::Deserialize)]
#[cfg_attr(feature = "gui-qa", derive(serde::Serialize))]
pub struct Temporary {
    pub ticket: String,
    pub address: shoal::dsp::Address,
    pub target: shoal::dsp::Value,
    #[serde(default)]
    pub peer: Option<shoal::dsp::Address>,
}
