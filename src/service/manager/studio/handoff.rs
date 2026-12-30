//! Hold one reviewed graph request without occupying the verification runner.
//! Only the owner's verified bank may change under the requested topology.
use super::*;

pub(super) struct Pending {
    pub owner: (u64, u64),
    pub sent: Option<u64>,
    pub started: Instant,
    pub base: Chain,
    pub session: String,
    pub plan: shoal::dsp::Rack,
    pub ticket: String,
    pub chain: Box<Chain>,
    pub unity: bool,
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
            if let Some(retained) = h.chain.processors.iter_mut().find(|p| p.id == proc.id) {
                *retained = proc.clone();
            }
            Ok(true)
        })();
        let result = match result {
            Ok(false) => {
                self.studio.as_mut().unwrap().handoff = Some(h);
                return;
            }
            Ok(true) => {
                let result = self.apply_plugin_edit(
                    Edit::Modular {
                        chain: h.chain,
                        unity: h.unity,
                    },
                    &h.ticket,
                    &h.reply,
                );
                if self.studio.as_ref().unwrap().capture.is_some() {
                    return;
                }
                result
            }
            Err(e) => Err(e),
        };
        self.sequence += 1;
        self.refresh();
        self.graph_reply(result, h.ticket, h.reply);
    }
}
