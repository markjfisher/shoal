//! Explicit headless control experiment. No filter, routing or audio authority.
//! Apply is synchronous on the sole manager thread. A later queued edit must
//! present a fresh ticket even if the first client has already disconnected.
use super::*;
use session::{Node, Selector, racks::Definition};
use shoal::dsp::{Address, Id, Value as Target};

// At most six watches and four transient sockets. Leave capacity for
// inspection, explicit cancel and safety controls.
const MAX_LEASES: usize = ipc::CLIENTS / 3;
pub(super) struct Model {
    pub edit: bool,
    workers: HashMap<Id, Worker>,
    generation: u64,
}
#[derive(Default)]
struct Worker {
    generation: u64,
    ack: Option<Ack>,
    running: bool,
    fault: Option<&'static str>,
    lease: Option<Lease>,
    coalesced: u64,
}
// Last confirmed control target. No audio samples or RT events exist here.
#[derive(serde::Serialize)]
struct Ack {
    sequence: u64,
    revision: u64,
    target: Definition,
}

struct Lease {
    client: std::sync::Weak<()>,
    _hold: std::sync::mpsc::SyncSender<Arc<Vec<u8>>>,
    address: Address,
    target: Target,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    address: Address,
    values: Vec<Target>,
}

impl Model {
    pub fn new(edit: bool) -> Self {
        Self {
            edit,
            workers: HashMap::new(),
            generation: 0,
        }
    }
    pub fn expire(&mut self) -> bool {
        let mut changed = false;
        for w in self.workers.values_mut() {
            if w.lease
                .as_ref()
                .is_some_and(|l| l.client.strong_count() == 0)
            {
                w.lease = None;
                changed = true
            }
        }
        changed
    }
    pub fn report(&self, s: &Session, status: &mut Value) {
        status["model_edit"] = json!(self.edit);
        status["limits"]["adjustments"] = json!(MAX_LEASES);
        let mut rows = Vec::new();
        for d in s.racks.iter().flatten() {
            let id = d.plan.id;
            let stopped = Worker::default();
            let w = self.workers.get(&id).unwrap_or(&stopped);
            let (state, next) = if w.fault.is_some() {
                ("review", "rack-recover")
            } else if w.running {
                ("simulated", "rack-stop")
            } else {
                ("stopped", "rack-restart")
            };
            let transient = w
                .lease
                .as_ref()
                .map(|l| json!({"address":l.address,"target":l.target}));
            rows.push(json!({
                "id":id,"committed":d,"state":state,"generation":w.generation,"next":next,
                "binding":null,"inhibition":"control model only · safety mute forced","safety_mute":true,
                "audio_applied":null,"applied_sequence":null,"ramp":"unavailable","fault":w.fault,
                "model_ack":w.ack,"coalesced":w.coalesced,"transient":transient
            }));
        }
        status["racks"] = Value::Array(rows);
    }
}

#[cfg(feature = "service-qa")]
fn checkpoint(at: &str) {
    if std::env::var("SHOAL_INTERRUPT").as_deref() == Ok(at) {
        std::process::exit(72)
    }
}
#[cfg(not(feature = "service-qa"))]
fn checkpoint(_: &str) {}

impl Manager {
    pub(super) fn check_model(&self, s: &Session) -> Result<()> {
        s.validate()?;
        let graph = self.view.graph.as_deref().ok_or("No topology")?;
        let risks = session::resolve::rack_feedback(s, graph, &session::resolve::Index::new(graph));
        if !risks.is_empty() {
            return Err(risks.join(" / "));
        }
        self.preflight(s)
    }

    pub(super) fn preview_definition(&self, input: &str) -> Result<Vec<String>> {
        let d: Definition = serde_json::from_str(input).map_err(|e| e.to_string())?;
        let id = d.plan.id;
        let base = &self.editor.base;
        let mut draft = base.clone();
        let defs = draft.racks.as_mut().ok_or("Upgrade first")?;
        let exists = defs.iter().position(|r| r.plan.id == id);
        propose(&mut draft, exists, d);
        self.check_model(&draft)?;
        let mut lines = session::racks::diff(base, &draft)?;
        if exists.is_some() {
            lines.push("Replacement requires a stopped model".into());
        }
        Ok(lines)
    }

    pub(super) fn model_edit(
        &mut self,
        msg: &Message,
        reply: &Reply,
        ticket: &str,
    ) -> Result<String> {
        let op = msg.op.as_str();
        let arg = msg.argument.as_deref().ok_or("Missing argument")?;
        let base = &self.editor.base;
        let mut draft = base.clone();
        let defs = draft.racks.as_mut().ok_or("Upgrade first")?;
        let mut change = None;
        let mut definition = None;
        let id = match op {
            "rack-create" | "rack-edit" => {
                let d: Definition = serde_json::from_str(arg).map_err(|e| e.to_string())?;
                let id = d.plan.id;
                definition = Some(d);
                id
            }
            "rack-commit" | "rack-adjust" => {
                let c: Change = serde_json::from_str(arg).map_err(|e| e.to_string())?;
                let id = c.address.rack;
                change = Some(c);
                id
            }
            "rack-stop" | "rack-restart" | "rack-recover" | "rack-cancel" | "rack-remove" => {
                serde_json::from_value(json!(arg)).map_err(|_| "Expected rack UUID")?
            }
            _ => return Err("Unknown rack operation".into()),
        };
        let index = defs.iter().position(|d| d.plan.id == id);
        if index.is_none() && op != "rack-create" {
            return Err("Unknown rack".into());
        }
        let model = self.model.as_mut().unwrap();
        let stopped = Worker::default();
        let worker = model.workers.get(&id).unwrap_or(&stopped);
        let running = worker.running;
        if worker.fault.is_some() && op != "rack-recover" {
            return Err("Review fault and use rack-recover".into());
        }
        if worker.lease.is_some() && !matches!(op, "rack-stop" | "rack-cancel" | "rack-commit") {
            return Err("Transient adjustment active · commit or cancel first".into());
        }
        match op {
            "rack-stop" | "rack-cancel" => {
                let w = model.workers.entry(id).or_default();
                w.lease = None;
                if op == "rack-stop" {
                    w.running = false;
                    w.ack = None;
                }
                return Ok("Safety mute retained · no durable change".into());
            }
            "rack-restart" | "rack-recover" => {
                if (op == "rack-recover") != worker.fault.is_some() {
                    return Err("Recovery requires an outstanding fault".into());
                }
                self.check_model(&draft)?;
                let model = self.model.as_mut().unwrap();
                model.generation += 1;
                model.workers.insert(
                    id,
                    Worker {
                        running: true,
                        generation: model.generation,
                        ack: Some(Ack {
                            sequence: self.sequence,
                            revision: base.revision,
                            target: base.racks.as_ref().unwrap()[index.unwrap()].clone(),
                        }),
                        ..Default::default()
                    },
                );
                return Ok("Model acknowledged committed plan · no audio binding".into());
            }
            "rack-remove" => {
                if running {
                    return Err("Stop rack before removal".into());
                }
                defs.remove(index.unwrap());
                draft.nodes.retain(|n| n.selector != Selector::Rack { id });
            }
            "rack-edit" | "rack-create" => {
                if running {
                    return Err("Stop before replacing a definition".into());
                }
                if op == "rack-create" && index.is_some() {
                    return Err("Rack already exists".into());
                }
                propose(&mut draft, index, definition.unwrap())
            }
            "rack-commit" | "rack-adjust" => {
                let c = change.unwrap();
                let transient = op == "rack-adjust";
                if worker
                    .lease
                    .as_ref()
                    .is_some_and(|l| l.address != c.address)
                {
                    return Err("Commit the adjusted address or cancel first".into());
                }
                if c.values.is_empty()
                    || c.values.len() > 256
                    || (!transient && c.values.len() != 1)
                {
                    return Err("Expected one commit value or 1–256 adjustment values".into());
                }
                let rack = &mut defs[index.unwrap()].plan;
                for &value in &c.values {
                    rack.set_target(c.address, value, transient)
                        .map_err(|e| format!("Parameter · {e:?}"))?;
                }
                if transient {
                    if !running {
                        return Err("Start the model before adjusting".into());
                    }
                    if model.workers.values().filter(|w| w.lease.is_some()).count() >= MAX_LEASES {
                        return Err(
                            "Adjustment capacity reached · cancel an outstanding adjustment".into(),
                        );
                    }
                    self.check_model(&draft)?;
                    let w = self.model.as_mut().unwrap().workers.get_mut(&id).unwrap();
                    w.coalesced += c.values.len() as u64 - 1;
                    w.lease = Some(Lease {
                        client: reply.client.clone(),
                        _hold: reply.queue.clone(),
                        address: c.address,
                        target: *c.values.last().unwrap(),
                    });
                    return Ok("Transient held until cancel, commit or disconnect".into());
                }
            }
            _ => unreachable!(),
        }
        self.check_model(&draft)?;
        session::racks::diff(base, &draft)?;
        let changed = base != &draft;
        if changed {
            checkpoint("before-publication");
            if let Err(e) = self.editor.stage(&draft) {
                self.fault = Some(e.clone());
                return Err(e);
            }
            checkpoint("before-dispatch");
        }
        let model = self.model.as_mut().unwrap();
        if op == "rack-remove" {
            model.workers.remove(&id);
        }
        if !running {
            return Ok("Saved · stopped · no dispatch".into());
        }
        let w = model.workers.get_mut(&id).unwrap();
        w.lease = None;
        if !changed {
            return Ok("Unchanged · transient cleared".into());
        }
        // Test double consumes only the published document, never the draft.
        let saved = self
            .editor
            .base
            .racks
            .iter()
            .flatten()
            .find(|d| d.plan.id == id)
            .unwrap();
        let applied = Ack {
            sequence: self.sequence,
            revision: self.editor.base.revision,
            target: saved.clone(),
        };
        let trace = |_event: &str| {
            #[cfg(feature = "service-qa")]
            eprintln!(
                "{}",
                json!({"event":_event,"revision":self.editor.base.revision,"definition":saved,"sequence":self.sequence})
            );
        };
        trace("dispatch");
        checkpoint("during-apply");
        let fail = cfg!(feature = "service-qa")
            && std::env::var("SHOAL_MODEL_FAILURE").as_deref() == Ok("apply");
        if !fail {
            trace("applied");
            checkpoint("before-ack");
        }
        if fail
            || (cfg!(feature = "service-qa")
                && std::env::var("SHOAL_MODEL_FAILURE").as_deref() == Ok("ack"))
        {
            w.running = false;
            let reason = if fail {
                "Apply failed"
            } else {
                w.ack = None;
                "Acknowledgement lost"
            };
            w.fault = Some(reason);
            let text = format!("Saved · {reason} · safety muted · review before rack-recover");
            self.remember(
                ticket.into(),
                text.clone(),
                if fail {
                    Outcome::Failed
                } else {
                    Outcome::Unknown
                },
            );
            return Ok(text);
        }
        w.ack = Some(applied);
        Ok("Saved and acknowledged by model · safety muted".into())
    }
}

fn propose(s: &mut Session, index: Option<usize>, d: Definition) {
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
