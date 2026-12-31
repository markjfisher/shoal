//! Service-owned checkpoints. Only the coordinator writes, under the session
//! writer lock. A copy is data for an explicit edit, never a worker plan.
use super::*;
use crate::service::manager::studio::RecoveryAction;
use sha2::{Digest, Sha256};
use shoal::plugins::{Chain, Edit};
use std::collections::BTreeMap;

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Candidate {
    owner: String,
    token: String,
    base: String,
    revision: u64,
    snapshot: Snapshot,
}
type Copies = BTreeMap<Id, Candidate>;

fn context(s: &Session, id: Id) -> Result<(&Chain, String, String)> {
    let c = s
        .chains
        .iter()
        .flatten()
        .find(|c| c.rack == id)
        .ok_or("Missing chain")?;
    let midi = s
        .racks
        .iter()
        .flatten()
        .find(|d| d.plan.id == id)
        .and_then(|d| d.plan.midi.as_ref())
        .ok_or("Missing instrument")?;
    let [p] = c.processors.as_slice() else {
        return Err("Changed chain".into());
    };
    if !shoal::plugins::live_instrument(true, c.network.is_some(), p) {
        return Err("Unsupported instrument".into());
    }
    // Bind to the signal path and verified sound. Mixer levels, saved
    // presets and edits elsewhere in the session may advance independently.
    let hash = |data: Vec<u8>| format!("{:x}", Sha256::digest(data));
    let owner = serde_json::to_vec(&(
        &s.uuid, RATE, midi, id, &c.network, p.id, &p.plugin, &p.inputs, &p.outputs,
    ))
    .map_err(|e| e.to_string())?;
    let bank = serde_json::to_vec(&(&p.controls, &p.state)).map_err(|e| e.to_string())?;
    Ok((c, hash(owner), hash(bank)))
}
impl Candidate {
    fn check(&self, s: &Session, id: Id) -> Result<Option<Id>> {
        let (c, owner, base) = context(s, id)?;
        if owner != self.owner || s.revision < self.revision {
            return Err("Instrument changed".into());
        }
        let p = &c.processors[0];
        if p.state == self.snapshot.state && p.controls == self.snapshot.controls {
            return Ok(None);
        }
        if base != self.base {
            return Err("Verified base changed".into());
        }
        p.plugin
            .check_snapshot(&self.snapshot.controls, &self.snapshot.state)?;
        Ok(Some(p.id))
    }
}

fn contents(editor: &Editor) -> Result<Option<Vec<u8>>> {
    let path = editor.path().with_extension("pending-patches");
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Ok(m) if m.is_file() && m.mode() & 0o077 == 0 => (),
        _ => return Err("Cannot read private recovery file".into()),
    }
    store::read(&path).map(Some)
}
fn read(editor: &Editor) -> Result<Copies> {
    Ok(contents(editor)?
        .as_deref()
        .map(decode)
        .transpose()?
        .unwrap_or_default())
}
fn decode(bytes: &[u8]) -> Result<Copies> {
    let (hash, data) = bytes
        .split_at_checked(32)
        .ok_or("Incomplete recovery file")?;
    if hash != &Sha256::digest(data)[..] {
        return Err("Damaged recovery file".into());
    }
    let copies: Copies = serde_json::from_slice(data).map_err(|_| "Invalid recovery data")?;
    if copies.len() > 32
        || copies
            .values()
            .any(|c| c.token.len() != 36 || c.base.len() != 64 || c.owner.len() != 64)
    {
        return Err("Invalid recovery index".into());
    }
    Ok(copies)
}
fn save(editor: &Editor, copies: &Copies) -> Result<()> {
    let mut bytes = vec![0; 32];
    serde_json::to_writer(&mut bytes, copies).map_err(|e| e.to_string())?;
    let hash = Sha256::digest(&bytes[32..]);
    bytes[..32].copy_from_slice(&hash);
    store::checkpoint(&editor.path().with_extension("pending-patches"), &bytes)
}

#[derive(Default)]
pub(in crate::service::manager::muted) struct Recovery {
    revision: Option<u64>,
    rows: Value,
    error: Option<String>,
    damaged: Option<String>,
}
impl Recovery {
    pub(in crate::service::manager::muted) fn pending(&self, id: Id) -> bool {
        self.error.is_some() || !self.rows[id.to_string()].is_null()
    }
    pub(in crate::service::manager::muted) fn report(&self, v: &mut Value) {
        if !self.rows.is_null() {
            v["patch_recovery"] = self.rows.clone();
        }
        if let Some(e) = &self.error {
            v["patch_recovery_error"] = json!(e);
            v["damaged_checkpoint"] = json!(self.damaged);
        }
    }
    pub(in crate::service::manager::muted) fn scan(&mut self, editor: &Editor) {
        self.revision = Some(editor.base.revision);
        self.rows = Value::Null;
        self.damaged = None;
        self.error = self.refresh(editor).err();
    }
    fn refresh(&mut self, editor: &Editor) -> Result<()> {
        let Some(bytes) = contents(editor)? else {
            return Ok(());
        };
        let mut copies = decode(&bytes).inspect_err(|_| {
            self.damaged = Some(format!("{:x}", Sha256::digest(&bytes)));
        })?;
        let before = copies.len();
        copies.retain(|&id, c| {
            let check = c.check(&editor.base, id);
            if matches!(check, Ok(None)) {
                return false;
            }
            if editor.base.racks.iter().flatten().any(|d| d.plan.id == id) {
                self.rows[id.to_string()] = json!({"token":c.token,"available":check.is_ok()});
            }
            true
        });
        if copies.len() != before {
            save(editor, &copies)?
        }
        Ok(())
    }
}
impl Supervisor {
    pub(in crate::service::manager) fn checkpoint(&mut self, editor: &Editor, force: bool) -> bool {
        let mut changed = false;
        if self.recovery.revision != Some(editor.base.revision) {
            if !self.recovery.rows.is_null() {
                self.recovery.scan(editor);
                changed = true;
            }
            self.recovery.revision = Some(editor.base.revision);
        }
        for (&id, w) in &mut self.workers {
            let Some(l) = &mut w.native else { continue };
            let p = &mut l.patch;
            let (Some(dirty), Some(snap)) = (p.dirty, p.snapshot.as_ref()) else {
                continue;
            };
            if p.saved
                || (!force
                    && (p.write_error.is_some()
                        || (dirty.elapsed() < Duration::from_secs(1)
                            && p.eligible.is_some_and(|t| t > Instant::now()))))
            {
                continue;
            }
            let at = Instant::now();
            let result = (|| {
                let (chain, owner, base) = context(&editor.base, id)?;
                let j = l.plan.as_ref().ok_or("Missing patch owner")?;
                if j.network != chain.network
                    || j.processors.len() != 1
                    || j.processors[0].id != chain.processors[0].id
                    || j.processors[0].plugin != chain.processors[0].plugin
                    || self.live_gate.as_ref().and_then(|g| g.generations.get(&id))
                        != Some(&w.generation)
                {
                    return Err("Patch owner changed".into());
                }
                let mut copies = read(editor)?;
                // Deleted racks cannot be selected again. Bound the index even
                // during repeated rack creation and removal.
                copies.retain(|rack, _| {
                    editor
                        .base
                        .racks
                        .iter()
                        .flatten()
                        .any(|d| d.plan.id == *rack)
                });
                let token = session::uuid()?;
                copies.insert(
                    id,
                    Candidate {
                        owner,
                        token: token.clone(),
                        base,
                        revision: editor.base.revision,
                        snapshot: (**snap).clone(),
                    },
                );
                save(editor, &copies)?;
                self.recovery.error = None;
                self.recovery.rows[id.to_string()] = json!({"token":token,"available":true});
                p.dirty = None;
                p.checkpoint = true;
                Ok::<(), String>(())
            })();
            shoal::plugins::patch_timing("live-checkpoint", at);
            p.write_error = result.err();
            changed = true;
        }
        changed
    }
}
impl Manager {
    pub(in crate::service::manager) fn flush_patches(&mut self) -> Result<()> {
        if let Some(s) = &mut self.muted
            && enabled()
            && s.production()
        {
            self.checkpoint_changed |= s.checkpoint(&self.editor, true);
            for w in s.workers.values() {
                if let Some(l) = &w.native
                    && !l.patch.saved
                    && let Some(e) = &l.patch.write_error
                {
                    return Err(format!("Recovery checkpoint failed · {e}"));
                }
            }
        }
        Ok(())
    }
    pub(in crate::service::manager) fn recover_patch(
        &mut self,
        a: RecoveryAction,
    ) -> Result<Option<Edit>> {
        let s = self.muted.as_mut().ok_or("Missing service")?;
        if !enabled() || !s.production() {
            return Err("Recovery unavailable".into());
        }
        if a.discard && s.recovery.damaged.as_ref() == Some(&a.token) {
            let bytes = contents(&self.editor)?.ok_or("Missing recovery file")?;
            if format!("{:x}", Sha256::digest(bytes)) != a.token {
                return Err("Recovery file changed".into());
            }
            save(&self.editor, &Copies::new())?;
            s.recovery.scan(&self.editor);
            for w in s.workers.values_mut() {
                if let Some(l) = &mut w.native {
                    l.patch.write_error = None;
                }
            }
            return Ok(None);
        }
        if s.patch_active(a.rack) || s.recovery.rows[a.rack.to_string()]["token"] != a.token {
            return Err("Recovery selection changed".into());
        }
        let mut copies = read(&self.editor)?;
        let c = copies
            .remove(&a.rack)
            .filter(|c| c.token == a.token)
            .ok_or("Recovery copy changed")?;
        if a.discard {
            save(&self.editor, &copies)?;
            s.recovery.scan(&self.editor);
            return Ok(None);
        }
        let id = c.check(&self.editor.base, a.rack)?.ok_or("Already saved")?;
        Ok(Some(Edit::PluginState {
            rack: a.rack,
            id,
            controls: c.snapshot.controls,
            state: c.snapshot.state,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pending_requires_same_verified_instrument_and_valid_bank() {
        let j = super::super::tests::job();
        let id = j.plan.id;
        let mut s = Session::decode(include_bytes!(
            "../../../../../../tests/m3/sessions/studio.json"
        ))
        .unwrap();
        s.racks = Some(vec![Definition {
            name: "Keys".into(),
            plan: j.plan,
        }]);
        s.chains = Some(vec![Chain {
            rack: id,
            processors: j.processors,
            network: j.network,
        }]);
        let mut c = Candidate {
            token: session::uuid().unwrap(),
            owner: context(&s, id).unwrap().1,
            base: context(&s, id).unwrap().2,
            revision: s.revision,
            snapshot: Snapshot::default(),
        };
        assert!(c.check(&s, id).is_err());
        c.snapshot.controls.insert("param-7".into(), 0.7);
        assert_eq!(c.check(&s, id).unwrap(), Some(Id(1)));
        s.revision += 1;
        s.racks.as_mut().unwrap()[0].plan.outputs[0].mute = true;
        assert!(c.check(&s, id).is_ok());
        let mut other = s.clone();
        other.racks.as_mut().unwrap()[0]
            .plan
            .midi
            .as_mut()
            .unwrap()
            .instrument = false;
        assert!(context(&other, id).is_ok());
        assert!(c.check(&other, id).is_err());
        let mut other = s.clone();
        other.uuid = session::uuid().unwrap();
        assert!(c.check(&other, id).is_err());
        let mut other = s.clone();
        other.chains.as_mut().unwrap()[0].processors[0]
            .plugin
            .sha256 = "b".repeat(64);
        assert!(c.check(&other, id).is_err());
        c.snapshot.state.insert(
            "component".into(),
            shoal::plugins::Property {
                kind: format!("bytes-v1:{}", "a".repeat(64)),
                value: json!("00"),
            },
        );
        assert!(c.check(&s, id).is_err());
        c.snapshot.state.clear();
        s.chains.as_mut().unwrap()[0].processors[0]
            .controls
            .insert("param-7".into(), 0.2);
        assert!(c.check(&s, id).is_err());
        s.chains.as_mut().unwrap()[0].processors[0]
            .controls
            .clone_from(&c.snapshot.controls);
        assert_eq!(c.check(&s, id).unwrap(), None);
    }
}
