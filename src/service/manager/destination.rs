//! A conversion fences only the retiring Add rules. A crash or an ambiguous
//! policy reply must not let either channel race WirePlumber on restart.
use super::*;
use patch::destination::{Move, Write};
use std::sync::mpsc;

pub(super) struct Handoff {
    pub ticket: String,
    pub keys: Vec<String>,
    review: Move,
    until: Instant,
    sent: Option<mpsc::Receiver<bool>>,
    dispatched: bool,
}
impl Manager {
    pub(super) fn destination(&mut self, arg: &str, ticket: &str) -> Result<String> {
        let review: Move = serde_json::from_str(arg).map_err(|e| e.to_string())?;
        let g = self.view.graph.as_ref().unwrap();
        let to = (!review.reset).then_some(review.sink);
        if Move::review(g, review.source, to, &self.owned)? != review {
            return Err("Playback targets changed · review again".into());
        }
        if review.direct {
            let next = canvas::replacement(&self.editor.base, g, &review, session::uuid)?;
            let plan = &review.members[0].plan;
            if !review.reset {
                let rows = self.planned(&next, g);
                for leg in &plan.legs {
                    if !rows.iter().zip(&next.routes).any(|(row, r)| {
                        r.replace
                            && row
                                .member(leg.pair)
                                .is_some_and(|m| matches!(m.state, "ready" | "satisfied"))
                    }) {
                        return Err("Cannot establish all playback channels".into());
                    }
                }
                for k in &review.members[0].primary_links {
                    self.check_removal(&patch::Removal::snapshot(g, *k, &self.owned, None)?)?;
                }
            }
            self.preflight(&next)?;
            if let Err(e) = self.editor.stage(&next) {
                self.fault = Some(e.clone());
                self.active = false;
                return Err(e);
            }
            self.dirty = true;
            self.replaced.remove(&review.source);
            if review.reset {
                if plan.legs.iter().any(|l| l.existing.is_none()) {
                    return self.once(plan.clone(), None, ticket);
                }
                return Ok("Original output restored".into());
            }
            self.refresh();
            if patch::destination::connected(self.view.graph.as_ref().unwrap(), plan) {
                return self.release_original(&review, ticket);
            }
            return Ok("Primary destination saved · waiting for all channels".into());
        }
        let removal = if review.release.is_empty() {
            None
        } else {
            Some(patch::disconnect(g, &review.release, &self.owned)?)
        };
        let mut keys = vec![];
        let mut routes = self.editor.base.routes.clone();
        for (r, row) in routes.iter_mut().zip(&self.rows) {
            if row
                .instances()
                .iter()
                .any(|m| m.link.is_some_and(|k| review.release.contains(&k)))
            {
                if r.paused.is_some() || row.attached().any(|b| !review.release.contains(&b.link)) {
                    return Err("This send also covers another destination choice · review the shared route first".into());
                }
                keys.push(r.key.clone());
                r.paused = Some(
                    "Destination handoff unconfirmed · check desktop target before resuming Add"
                        .into(),
                );
            }
        }
        if !keys.is_empty() {
            self.save(routes)?;
        }
        let mut h = Handoff {
            ticket: ticket.into(),
            keys,
            review,
            until: Instant::now() + Duration::from_secs(4),
            sent: None,
            dispatched: false,
        };
        let result = if let Some(p) = removal {
            self.once(p, None, ticket).map(|_| ())
        } else {
            self.send_destination(&mut h)
        };
        if let Err(e) = result {
            self.restore_add(&h)?;
            return Err(e);
        }
        self.moving = Some(h);
        self.remember(
            ticket.into(),
            "Waiting for WirePlumber and all playback channels".into(),
            Outcome::Pending,
        );
        Ok("Destination submitted".into())
    }

    fn restore_add(&mut self, h: &Handoff) -> Result<()> {
        if !h.keys.is_empty() {
            let mut routes = self.editor.base.routes.clone();
            for r in &mut routes {
                if h.keys.contains(&r.key) {
                    r.paused = None;
                    self.bindings.remove(&r.key);
                }
            }
            self.save(routes)?;
        }
        Ok(())
    }

    fn send_destination(&mut self, h: &mut Handoff) -> Result<()> {
        let r = &h.review;
        if !self.active
            || !self.live()
            || self.fault.is_some()
            || Instant::now() >= h.until
            || Move::review(
                self.view.graph.as_ref().unwrap(),
                r.source,
                (!r.reset).then_some(r.sink),
                &self.owned,
            )? != *r
        {
            return Err("Playback changed before dispatch".into());
        }
        let (tx, rx) = mpsc::channel();
        self.feed
            .1
            .destinations
            .try_send(Write {
                generation: self.view.generation,
                revision: self.view.revision,
                subjects: r.members.iter().map(|m| m.stream.id).collect(),
                value: r.value.clone(),
                sent: tx,
                until: h.until,
            })
            .map_err(|_| "Desktop policy unavailable")?;
        h.sent = Some(rx);
        self.writes += 1;
        Ok(())
    }

    pub(super) fn released(&mut self, status: patch::Status) {
        let mut h = self.moving.take().unwrap();
        self.dirty = true;
        if status.failed || status.unknown {
            if status.stale_before_dispatch && self.restore_add(&h).is_ok() {
                self.remember(
                    h.ticket,
                    "Graph changed before release".into(),
                    Outcome::Failed,
                );
            } else {
                self.remember(
                    h.ticket,
                    format!("Handoff interrupted · {}", status.lines.join(" / ")),
                    Outcome::Unknown,
                );
            }
            return;
        }
        h.review.after_release();
        match self.send_destination(&mut h) {
            Ok(()) => self.moving = Some(h),
            Err(e) => {
                let result = self.restore_add(&h);
                self.remember(h.ticket, result.err().unwrap_or(e), Outcome::Failed);
            }
        }
    }

    pub(super) fn poll_destination(&mut self) {
        let Some(mut h) = self.moving.take() else {
            return;
        };
        if !h.dispatched
            && let Some(rx) = &h.sent
        {
            match rx.try_recv() {
                Ok(false) => {
                    let result = self.restore_add(&h);
                    self.remember(
                        h.ticket,
                        result
                            .err()
                            .unwrap_or_else(|| "Graph changed · no desktop write".into()),
                        Outcome::Failed,
                    );
                    self.dirty = true;
                    return;
                }
                Ok(true) => h.dispatched = true,
                Err(_) => {}
            }
        }
        if h.dispatched
            && self.live()
            && self
                .view
                .graph
                .as_ref()
                .is_some_and(|g| h.review.confirmed(g))
        {
            if !h.keys.is_empty() {
                let mut routes = self.editor.base.routes.clone();
                routes.retain(|r| !h.keys.contains(&r.key));
                if let Err(e) = self.save(routes) {
                    self.remember(
                        h.ticket,
                        format!("Desktop moved · failed to remove Add rules · {e}"),
                        Outcome::Unknown,
                    );
                    return;
                }
                for k in h.keys {
                    self.bindings.remove(&k);
                }
            }
            self.remember(
                h.ticket,
                "Desktop destination confirmed".into(),
                Outcome::Complete,
            );
        } else if matches!(self.view.phase, Phase::Disconnected(_)) || Instant::now() >= h.until {
            self.remember(
                h.ticket,
                "Desktop move unconfirmed · inspect target and paused sends before retrying".into(),
                Outcome::Unknown,
            );
        } else {
            self.moving = Some(h);
            return;
        }
        self.dirty = true;
    }
}

impl Manager {
    fn release_original(&mut self, review: &Move, ticket: &str) -> Result<String> {
        let g = self.view.graph.as_ref().unwrap();
        let m = &review.members[0];
        if !patch::destination::connected(g, &m.plan) {
            return Err("Waiting for playback".into());
        }
        let items = m
            .primary_links
            .iter()
            .map(|k| patch::Removal::snapshot(g, *k, &self.owned, None))
            .collect::<Result<VecDeque<_>>>()?;
        // Mark before dispatch. A later reconnect on this incarnation wins.
        self.replaced.insert(review.source);
        self.begin_removals(items, ticket)?;
        self.batch.as_mut().unwrap().destination = Some(m.plan.clone());
        Ok("Primary destination connected · releasing original output".into())
    }

    pub(super) fn replace_ready(&mut self, g: &Graph) {
        self.replaced
            .retain(|k| g.cards.iter().any(|c| c.node.key == *k));
        if let Some(review) = self.ready_move(g) {
            let ticket = format!("replace-{}", self.expect());
            if let Err(e) = self.release_original(&review, &ticket) {
                self.remember(ticket, e, Outcome::Failed)
            }
        }
    }
    pub(super) fn ready_move(&self, g: &Graph) -> Option<Move> {
        for (r, row) in self.editor.base.routes.iter().zip(&self.rows) {
            if !r.replace || r.paused.is_some() {
                continue;
            }
            #[cfg(feature = "production")]
            if self.devices.retiring(g, row) {
                continue;
            }
            for binding in row.attached() {
                let Pair((src, _), (sink, _)) = binding.pair;
                if self.replaced.contains(&src)
                    || canvas::promoted(&self.editor.base, g, src) != Some(sink)
                {
                    continue;
                }
                let Ok(review) = Move::review(g, src, Some(sink), &self.owned) else {
                    continue;
                };
                let m = &review.members[0];
                // A user can promote again after restoring the original pair.
                // Automatic removal never includes a user-created send.
                if m.primary_links.iter().any(|k| self.owned.contains(k)) {
                    continue;
                }
                if !m.plan.legs.iter().all(|l| {
                    self.rows
                        .iter()
                        .zip(&self.editor.base.routes)
                        .any(|(row, other)| {
                            other.replace
                                && other.paused.is_none()
                                && other.include_target == r.include_target
                                && row
                                    .attached()
                                    .any(|b| b.pair == l.pair && Some(b.link) == l.existing)
                        })
                }) {
                    continue;
                }
                if !patch::destination::connected(g, &m.plan) {
                    continue;
                }
                return Some(review);
            }
        }
        None
    }
}
