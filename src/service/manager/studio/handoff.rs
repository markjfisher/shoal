//! Hold one reviewed graph request without occupying the verification runner.
//! Only the owner's verified bank may change under the requested topology.
use super::*;

pub(super) enum Target {
    Ports {
        request: Box<Message>,
        observation: u64,
        name: String,
    },
    Graph {
        chain: Box<Chain>,
        unity: bool,
    },
}
pub(super) struct Pending {
    pub target: Target,
    pub owner: (u64, u64),
    pub sent: Option<u64>,
    pub started: Instant,
    pub base: Chain,
    pub session: String,
    pub plan: shoal::dsp::Rack,
    pub ticket: String,
    pub reply: Reply,
}
impl Studio {
    pub(in crate::service::manager) fn waiting(&self, msg: &Message) -> bool {
        self.handoff
            .as_ref()
            .is_some_and(|h| Some(h.ticket.as_str()) == msg.expect.as_deref())
    }
}
impl Manager {
    pub(in crate::service::manager) fn port_edit(
        &mut self,
        msg: &Message,
        reply: &Reply,
    ) -> Result<String> {
        if msg.op != "rack-edit" {
            return self.muted_edit(msg);
        }
        let arg = msg.argument.as_deref().ok_or("Missing definition")?;
        let (id, d) = if let Some(k) = arg.strip_prefix("undo:") {
            (
                serde_json::from_value(serde_json::json!(k))
                    .map_err(|_| "Expected undo rack UUID")?,
                None,
            )
        } else {
            let d: session::racks::Definition =
                serde_json::from_str(arg).map_err(|e| e.to_string())?;
            (d.plan.id, Some(d))
        };
        if self
            .studio
            .as_ref()
            .is_some_and(|s| s.temporary.contains_key(&id))
        {
            return Err("Cancel or save the temporary target first".into());
        }
        if self
            .studio
            .as_ref()
            .is_some_and(|s| s.handoff.as_ref().is_some_and(|h| h.base.rack == id))
        {
            return Err("Another structural edit is pending".into());
        }
        let Some(owner) = self.muted.as_ref().and_then(|s| s.patch_owner(id)) else {
            return self.muted_edit(msg);
        };
        let st = self.studio.as_mut().ok_or("No studio")?;
        if st.handoff.is_some() {
            return Err("Another graph edit is pending".into());
        }
        let doc = &self.editor.base;
        if let Some(d) = d {
            session::racks::configure(doc, id, Some(d), false)?;
        } else {
            self.muted
                .as_ref()
                .ok_or("Missing supervisor")?
                .port_inverse(id)?
                .apply(doc)?;
        }
        let old = doc
            .racks
            .iter()
            .flatten()
            .find(|d| d.plan.id == id)
            .ok_or("Missing rack")?;
        let c = doc
            .chains
            .iter()
            .flatten()
            .find(|c| c.rack == id)
            .ok_or("Missing graph")?;
        st.handoff = Some(Pending {
            target: Target::Ports {
                request: Box::new(msg.clone()),
                observation: self.view.revision,
                name: old.name.clone(),
            },
            owner,
            sent: None,
            started: Instant::now(),
            base: c.clone(),
            session: doc.uuid.clone(),
            plan: old.plan.clone(),
            ticket: msg.expect.clone().ok_or("Missing ticket")?,
            reply: Reply {
                client: reply.client.clone(),
                queue: reply.queue.clone(),
                canvas: false,
            },
        });
        Ok(String::new())
    }

    pub(in crate::service::manager) fn poll_handoff(&mut self) {
        let Some(mut h) = self.studio.as_mut().and_then(|s| s.handoff.take()) else {
            return;
        };
        let result = (|| {
            if h.started.elapsed() > Duration::from_secs(15)
                || h.reply.client.strong_count() == 0
                || self.stopping
                || !self.live()
                || self.fault.is_some()
                || !self.active
                || self.editor.base.uuid != h.session
                || self.moving.is_some()
            {
                return Err("Graph edit expired · check patch status and retry".into());
            }
            if self.pending.is_some() || self.studio.as_ref().unwrap().capture.is_some() {
                return Ok(false);
            }
            let doc = &self.editor.base;
            let current = doc
                .chains
                .iter()
                .flatten()
                .find(|c| c.rack == h.base.rack)
                .ok_or("Rack removed")?;
            let [proc] = current.processors.as_slice() else {
                return Err("Graph changed".into());
            };
            if let Target::Ports {
                observation, name, ..
            } = &h.target
                && (*observation != self.view.revision
                    || !doc
                        .racks
                        .iter()
                        .flatten()
                        .any(|r| r.plan.id == h.plan.id && r.name == *name))
            {
                return Err("Links or rack changed · review ports again".into());
            }
            if current.network != h.base.network
                || h.base.processors.len() != 1
                || h.base.processors[0].id != proc.id
                || h.base.processors[0].plugin != proc.plugin
                || !doc.racks.iter().flatten().any(|r| r.plan == h.plan)
            {
                return Err("Rack changed · review graph and retry".into());
            }
            if !self.muted.as_mut().ok_or("Worker unavailable")?.handoff(
                current,
                h.owner,
                &mut h.sent,
            )? {
                return Ok(false);
            }
            if store::load(&store::session_path(&self.name)?)? != *doc {
                return Err("Session changed on disk".into());
            }
            self.verify_fixture()?;
            if let Target::Graph { chain, .. } = &mut h.target
                && let Some(retained) = chain.processors.iter_mut().find(|p| p.id == proc.id)
            {
                *retained = proc.clone();
            }
            Ok(true)
        })();
        let result = match result {
            Ok(false) => {
                self.studio.as_mut().unwrap().handoff = Some(h);
                return;
            }
            Ok(true) => match h.target {
                Target::Ports { request, .. } => self.muted_edit(&request),
                Target::Graph { chain, unity } => {
                    let result =
                        self.apply_plugin_edit(Edit::Modular { chain, unity }, &h.ticket, &h.reply);
                    if self.studio.as_ref().unwrap().capture.is_some() {
                        return;
                    }
                    result
                }
            },
            Err(e) => Err(e),
        };
        self.sequence += 1;
        self.refresh();
        self.graph_reply(result, h.ticket, h.reply);
    }
}
