//! Prepare on a separate observer. Only the current manager may own devices,
//! reconcile routes or authorize audible output. Drop the candidate on failure.
use super::*;
use sha2::{Digest, Sha256};
use store::library::running_path;

pub(super) struct Transition {
    next: Box<Manager>,
    deadline: Instant,
    response: std::sync::mpsc::SyncSender<Arc<Vec<u8>>>,
    interrupted: bool,
}
impl Drop for Transition {
    fn drop(&mut self) {
        if !self.interrupted && self.next.editor.recovery_armed() {
            let _ = self.next.editor.running(false);
        }
    }
}
impl Manager {
    fn check_switch(&self) -> Result<()> {
        if !self.active || !self.live() || self.fault.is_some() {
            return Err("Check the running studio before switching".into());
        }
        if self.pending.is_some()
            || self.moving.is_some()
            || self.batch.is_some()
            || self.devices.status(None)["busy"] == true
            || self.studio.as_ref().is_some_and(|s| s.capture.is_some())
        {
            return Err("Wait for the current operation to finish".into());
        }
        if store::load(self.editor.path())? != self.editor.base {
            return Err("The running document changed on disk".into());
        }
        Ok(())
    }
    pub(super) fn library_edit(&mut self, msg: &Message, reply: &Reply) -> Result<Value> {
        if !msg.edit
            || !self.muted.as_ref().is_some_and(|s| s.production())
            || self.switching.is_some()
            || msg.expect.as_deref() != Some(&self.expect())
        {
            return Err("Studio changed or busy · review and retry".into());
        }
        self.check_switch()?;
        let (name, id, rev): (String, String, u64) =
            serde_json::from_str(msg.argument.as_deref().ok_or("Missing selection")?)
                .map_err(|e| e.to_string())?;
        if msg.op == "session-rename" {
            if id != self.editor.base.uuid
                || rev != self.editor.base.revision
                || self.studio.as_ref().unwrap().scanning()
            {
                return Err("Session changed or scanning".into());
            }
            self.editor
                .rename(&name, |path| running_path(&self.instance, path))?;
            self.name = name;
            self.studio.as_mut().unwrap().relocate(self.editor.path());
            self.dirty = true;
            return Ok(error(0, "Renamed"));
        }
        self.check_rack_links()?;
        let path = store::session_path(&name)?;
        if path.is_symlink() {
            return Err("Choose the original session".into());
        }
        let hash = format!("{:x}", Sha256::digest(store::document(&path)?));
        let mut next = prepare(
            self.remote.clone(),
            &name,
            None,
            Some((self.verified, true)),
            true,
            Some(&hash),
            self.view.generation + 1,
        )?;
        if next.editor.base.uuid != id
            || next.editor.base.revision != rev
            || id == self.editor.base.uuid
        {
            return Err("Selection changed or duplicates the active identity".into());
        }
        next.instance.clone_from(&self.instance);
        self.switching = Some(Transition {
            interrupted: next.editor.interrupted()?,
            next: Box::new(next),
            deadline: Instant::now() + Duration::from_secs(60),
            response: reply.queue.clone(),
        });
        Ok(Value::Null)
    }
    fn check_rack_links(&self) -> Result<()> {
        self.muted.as_ref().unwrap().check_external(
            self.view.graph.as_deref().ok_or("Graph unavailable")?,
            &self.owned,
        )
    }
    fn stage(&mut self) -> Result<bool> {
        self.receive();
        if matches!(self.view.phase, Phase::Disconnected(_)) {
            return Err("PipeWire disconnected during switch".into());
        }
        if !self.live() || self.studio.as_mut().unwrap().scan_candidate() {
            return Ok(false);
        }
        let pid = self.peer.load(Ordering::Acquire);
        if !self.active {
            if !self
                .muted
                .as_ref()
                .unwrap()
                .verify_connection(&self.remote, pid)
            {
                return Err("PipeWire changed".into());
            }
            self.on_connection(pid);
            let msg = Message {
                version: 1,
                op: "activate".into(),
                argument: None,
                release: false,
                expect: None,
                edit: true,
                remote: self.remote.clone(),
                session: self.name.clone(),
            };
            self.muted_edit(&msg)?;
        }
        self.muted
            .as_mut()
            .unwrap()
            .poll(&self.view, pid, &self.editor.base);
        // No links until handover. Inhibit all candidate outputs even for
        // unconnected racks, while still requiring processor initialization.
        self.rows.clear();
        self.history_gap = true;
        self.dispatch_native(0);
        self.muted.as_ref().unwrap().prepared()
    }
    pub(super) fn advance_switch(&mut self, sent: u64) {
        let Some(mut t) = self.switching.take() else {
            return;
        };
        let result = (|| -> Result<bool> {
            if Instant::now() > t.deadline {
                return Err("Timed out preparing the selected studio".into());
            }
            if !self.live() || self.fault.is_some() {
                return Err("Running studio unavailable".into());
            }
            if !t.next.stage()? {
                return Ok(false);
            }
            self.check_switch()?;
            self.check_rack_links()?;
            let n = &mut *t.next;
            if n.verified != self.verified || store::load(n.editor.path())? != n.editor.base {
                return Err("Selection or server changed during preparation".into());
            }
            n.verify_fixture()?;
            n.preflight(&n.editor.base)?;
            self.flush_patches()?;
            self.muted.as_ref().unwrap().save_holds(&self.editor)?;
            self.editor.running(false)?;
            if let Err(e) = running_path(&self.instance, n.editor.path()) {
                self.editor.running(true)?;
                return Err(e);
            }
            // No fallible work after publication. Retire only this observer's
            // non-lingering links. Ignore those incarnations until removal is seen.
            n.retiring = self
                .view
                .graph
                .as_ref()
                .unwrap()
                .wires
                .iter()
                .filter(|w| self.owned.contains(&w.link.key))
                .filter_map(|w| w.link.record.serial)
                .collect();
            n.devices = std::mem::take(&mut self.devices);
            n.watchers = std::mem::take(&mut self.watchers);
            n.sequence = sent + 1;
            n.devices.generation = n.connected;
            n.refresh();
            n.history_gap = false;
            n.dirty = true;
            std::mem::swap(self, n);
            t.interrupted = true;
            Ok(true)
        })();
        let response = match result {
            Ok(false) => {
                self.switching = Some(t);
                return;
            }
            Ok(true) => error(0, &format!("Running {}", self.name)),
            Err(e) => error(
                2,
                &format!("Switch cancelled · {e}. Current session: {}", self.name),
            ),
        };
        let _ = t.response.try_send(ipc::frame(&response));
    }
}
