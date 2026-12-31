//! Shared control-side validation and publication. No audio acknowledgement.
use super::*;
use shoal::dsp::{Address, Rack, Value as Target};

pub(super) const MAX_LEASES: usize = ipc::CLIENTS / 3;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Change {
    pub address: Address,
    pub values: Vec<Target>,
    #[serde(default)]
    pub peer: Option<Address>,
    // Linked trim undo can restore unequal starting levels in one publication.
    #[serde(default)]
    pub peer_trim_db: Option<f32>,
    // An in-flight fader may only replace its own last accepted preview.
    #[serde(default)]
    pub continuation: Option<String>,
}
impl Change {
    pub fn parse(arg: &str) -> Result<Self> {
        serde_json::from_str(arg).map_err(|e| e.to_string())
    }

    pub fn apply(&self, rack: &mut Rack, transient: bool, held: Option<&Lease>) -> Result<()> {
        if self.peer.is_some() && session::racks::stereo_peer(rack, self.address) != self.peer {
            return Err("Stereo pair changed".into());
        }
        if self.peer_trim_db.is_some()
            && (transient
                || held.is_some()
                || self.peer.is_none()
                || self.address.key != shoal::dsp::Key::Trim)
        {
            return Err("Independent peer value requires a saved stereo trim pair".into());
        }
        let previewable = if self.address.processor == rack.id {
            self.address.key == shoal::dsp::Key::Trim && rack.has_audio_outputs()
        } else {
            matches!(
                self.address.key,
                shoal::dsp::Key::Trim | shoal::dsp::Key::Send(_)
            ) && rack
                .outputs
                .iter()
                .any(|o| o.port.id == self.address.processor)
        };
        if (self.continuation.is_some() || transient && held.is_some())
            && (self.continuation.as_deref() != held.map(|l| l.ticket.as_str()) || !previewable)
        {
            return Err("Preview changed · check the current level".into());
        }
        if held.is_some_and(|l| l.address != self.address || l.peer != self.peer) {
            return Err("Commit the adjusted address or cancel first".into());
        }
        if self.values.is_empty()
            || self.values.len() > 256
            || (!transient && self.values.len() != 1)
        {
            return Err("Expected one commit value or 1–256 adjustment values".into());
        }
        for &value in &self.values {
            rack.set_target(self.address, value, transient)
                .map_err(|e| format!("Parameter · {e:?}"))?;
        }
        if let Some(peer) = self.peer {
            rack.set_target(
                peer,
                self.peer_trim_db
                    .map(Target::Number)
                    .unwrap_or(*self.values.last().unwrap()),
                transient,
            )
            .map_err(|e| format!("Stereo parameter · {e:?}"))?;
        }
        Ok(())
    }
}

pub(super) struct Lease {
    client: std::sync::Weak<()>,
    _hold: std::sync::mpsc::SyncSender<Arc<Vec<u8>>>,
    address: Address,
    peer: Option<Address>,
    target: Target,
    started: Instant,
    pub ticket: String,
}
impl Lease {
    pub fn new(c: &Change, reply: &Reply) -> Self {
        Self {
            client: reply.client.clone(),
            _hold: reply.queue.clone(),
            address: c.address,
            peer: c.peer,
            target: *c.values.last().unwrap(),
            started: Instant::now(),
            ticket: String::new(),
        }
    }
    pub fn expired(&self, limit: Option<Duration>) -> bool {
        self.client.strong_count() == 0 || limit.is_some_and(|max| self.started.elapsed() >= max)
    }
    pub fn report(&self) -> Value {
        json!({"address":self.address,"target":self.target,"peer":self.peer})
    }
}

#[cfg(feature = "service-qa")]
pub(super) fn checkpoint(at: &str) {
    if std::env::var("SHOAL_INTERRUPT").as_deref() == Ok(at) {
        std::process::exit(72)
    }
}
#[cfg(not(feature = "service-qa"))]
pub(super) fn checkpoint(_: &str) {}

impl Manager {
    pub(super) fn publish_plan(&mut self, draft: &Session) -> Result<bool> {
        session::racks::diff(&self.editor.base, draft)?;
        if &self.editor.base == draft {
            return Ok(false);
        }
        #[cfg(feature = "private-d5")]
        self.check_diagnostic(draft)?;
        checkpoint("before-publication");
        if let Err(e) = self.editor.stage(draft) {
            self.active = false;
            self.fault = Some(e.clone());
            return Err(e);
        }
        checkpoint("before-dispatch");
        Ok(true)
    }
}
#[cfg(any(feature = "private-d5", feature = "service-qa"))]
impl Lease {
    pub(super) fn apply_to(&self, plan: &mut Rack) -> bool {
        self.peer.is_none_or(|peer| {
            session::racks::stereo_peer(plan, self.address) == Some(peer)
                && plan.set_target(peer, self.target, true).is_ok()
        }) && plan.set_target(self.address, self.target, true).is_ok()
    }
}

#[test]
fn stereo_edits_validate_both_addresses_and_leave_other_channels_alone() {
    use shoal::dsp::{Id, Inlet, Key, Outlet, Port};
    let port = |n, c: &str| Port {
        id: Id(n),
        label: c.into(),
        channel: Some(c.into()),
    };
    let mut rack = Rack {
        master: Default::default(),
        returns: None,
        midi: None,
        id: Id(1),
        stages: vec![],
        inputs: vec![
            Inlet {
                port: port(2, "FL"),
                gain_db: 0.,
            },
            Inlet {
                port: port(3, "FR"),
                gain_db: 0.,
            },
        ],
        outputs: vec![
            Outlet::muted(port(4, "FR")),
            Outlet::muted(port(5, "FL")),
            Outlet::muted(port(6, "FC")),
        ],
    };
    for (key, id, other) in [(Key::Gain, 2, 3), (Key::Trim, 5, 4)] {
        let address = Address {
            rack: rack.id,
            processor: Id(id),
            key,
        };
        let peer = Some(Address {
            processor: Id(other),
            ..address
        });
        let arg = json!({"address":address,"peer":peer,"values":[-6.0]}).to_string();
        let mut change = Change::parse(&arg).unwrap();
        let mut draft = rack.clone();
        change.apply(&mut draft, true, None).unwrap();
        assert_ne!(rack, draft);
        if key == Key::Trim {
            let lease = Lease {
                client: Default::default(),
                _hold: std::sync::mpsc::sync_channel(1).0,
                address,
                peer,
                target: Target::Number(-6.),
                started: Instant::now(),
                ticket: "previous".into(),
            };
            let mut undo = Change::parse(&arg).unwrap();
            undo.peer_trim_db = Some(-11.);
            let mut pair = rack.clone();
            assert!(undo.apply(&mut pair, true, None).is_err());
            assert!(undo.apply(&mut pair, false, Some(&lease)).is_err());
            undo.apply(&mut pair, false, None).unwrap();
            assert_eq!(
                (pair.outputs[0].trim_db, pair.outputs[1].trim_db),
                (-11., -6.)
            );
            undo.peer_trim_db = Some(25.);
            assert!(undo.apply(&mut pair, false, None).is_err());
            undo.peer = None;
            assert!(undo.apply(&mut pair, false, None).is_err());
            let master = Address {
                processor: rack.id,
                ..address
            };
            let held = Lease {
                address: master,
                peer: None,
                client: Default::default(),
                _hold: std::sync::mpsc::sync_channel(1).0,
                target: Target::Number(-6.),
                started: Instant::now(),
                ticket: "master".into(),
            };
            let mut next = Change {
                address: master,
                values: vec![Target::Number(-9.)],
                peer: None,
                peer_trim_db: None,
                continuation: Some(held.ticket.clone()),
            };
            let mut plan = rack.clone();
            assert!(next.apply(&mut plan, true, Some(&lease)).is_err());
            next.apply(&mut plan, true, Some(&held)).unwrap();
            assert_eq!(plan.master.gain_db, -9.);
            assert_eq!(plan.outputs, rack.outputs);
            next.continuation = Some("stale".into());
            assert!(next.apply(&mut plan, false, Some(&held)).is_err());
            let mut refresh = Change::parse(&arg).unwrap();
            refresh.values = vec![Target::Number(3.)];
            let mut preview = rack.clone();
            assert!(refresh.apply(&mut preview, true, Some(&lease)).is_err());
            refresh.continuation = Some("wrong".into());
            assert!(refresh.apply(&mut preview, true, Some(&lease)).is_err());
            refresh.continuation = Some(lease.ticket.clone());
            assert!(refresh.apply(&mut preview, false, None).is_err());
            assert_eq!(preview, rack);
            refresh.apply(&mut preview, true, Some(&lease)).unwrap();
            let mut saved = rack.clone();
            refresh.apply(&mut saved, false, Some(&lease)).unwrap();
            assert_eq!(saved, preview);
            assert_eq!(
                saved.outputs.iter().map(|o| o.trim_db).collect::<Vec<_>>(),
                [3., 3., 0.]
            );
            let mute = |a: Address| Address {
                key: Key::Mute,
                ..a
            };
            Change::parse(
                &json!({"address":mute(address),"peer":peer.map(mute),"values":[false]})
                    .to_string(),
            )
            .unwrap()
            .apply(&mut saved, false, None)
            .unwrap();
            assert_eq!(
                saved.outputs.iter().map(|o| o.mute).collect::<Vec<_>>(),
                [false, false, true]
            );
        }
        change.apply(&mut rack, false, None).unwrap();
        assert_eq!(rack, draft);
        change.peer = Some(Address {
            processor: Id(6),
            ..address
        });
        assert!(change.apply(&mut rack, false, None).is_err());
    }
    assert!(rack.inputs.iter().all(|i| i.gain_db == -6.));
    assert_eq!(
        rack.outputs.iter().map(|o| o.trim_db).collect::<Vec<_>>(),
        [-6., -6., 0.]
    );
}
