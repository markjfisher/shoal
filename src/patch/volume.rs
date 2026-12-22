//! Live node controls. Never persist, replay, or infer a level from the last write.
use super::Token;
use pipewire::spa::{
    pod::{
        Object, Pod, Property, Value, ValueArray, deserialize::PodDeserializer,
        serialize::PodSerializer,
    },
    sys::*,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub type Shared = Arc<Mutex<Bank>>;
#[derive(Default)]
pub struct Bank {
    pub levels: HashMap<Token, Level>,
    pub changed: bool,
    pending: Option<Pending>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Level {
    pub token: Token,
    pub values: Vec<f32>,
    scalar: bool,
    pub channels: Vec<u32>,
    pub mute: Option<bool>,
    pub adjustable: bool,
    pub mutable: bool,
}
#[derive(Serialize, Deserialize)]
pub struct Edit {
    pub before: Level,
    pub action: Action,
}
#[derive(Serialize, Deserialize)]
pub enum Action {
    Mute(bool),
    Volume {
        index: usize,
        linked: bool,
        percent: f32,
    },
}
struct Pending {
    ticket: String,
    before: Level,
    after: Level,
    bytes: Vec<u8>,
    until: Instant,
    sent: Option<u32>,
    rejected: bool,
}

// Pod::as_bytes excludes trailing alignment. The SPA deserializer consumes
// that padding too, including for mono and odd channel counts.
fn array(pod: &Pod) -> Option<ValueArray> {
    let mut bytes = pod.as_bytes().to_vec();
    bytes.resize(bytes.len().next_multiple_of(8), 0);
    match PodDeserializer::deserialize_any_from(&bytes).ok()?.1 {
        Value::ValueArray(a) => Some(a),
        _ => None,
    }
}

#[derive(Debug, PartialEq)]
pub enum Confirmation {
    Applied,
    Rejected,
    Unconfirmed,
}

impl Level {
    pub fn stereo(&self) -> bool {
        self.values.len() == 2
            && self.channels.len() == 2
            && self.channels.contains(&SPA_AUDIO_CHANNEL_FL)
            && self.channels.contains(&SPA_AUDIO_CHANNEL_FR)
    }
    #[allow(non_upper_case_globals)] // SPA property names
    fn parse(token: Token, pod: &Pod, write: bool) -> Option<Self> {
        let mut l = Self {
            token,
            values: vec![],
            scalar: true,
            channels: vec![],
            mute: None,
            adjustable: false,
            mutable: false,
        };
        for p in pod.as_object().ok()?.props() {
            let writable = write && p.flags().bits() & SPA_POD_PROP_FLAG_READONLY == 0;
            let v = p.value();
            match p.key().0 {
                SPA_PROP_mute => {
                    l.mute = Some(v.get_bool().ok()?);
                    l.mutable = writable;
                }
                SPA_PROP_volume if l.scalar => {
                    l.values = vec![v.get_float().ok()?];
                    l.adjustable = writable;
                }
                SPA_PROP_channelVolumes => {
                    let ValueArray::Float(a) = array(v)? else {
                        return None;
                    };
                    l.scalar = false;
                    l.values = a;
                    l.adjustable = writable;
                }
                SPA_PROP_channelMap => {
                    if let Some(ValueArray::Id(ids)) = array(v) {
                        l.channels = ids.into_iter().map(|v| v.0).collect();
                    }
                }
                _ => {}
            }
        }
        if l.values.len() > 256 || l.values.iter().any(|v| !v.is_finite() || *v < 0.) {
            return None;
        }
        (!l.values.is_empty() || l.mute.is_some()).then_some(l)
    }
    fn apply(&mut self, action: Action) -> Result<Vec<u8>, String> {
        let (key, value) = match action {
            Action::Mute(m) if self.mute.is_some() && self.mutable => {
                self.mute = Some(m);
                (SPA_PROP_mute, Value::Bool(m))
            }
            Action::Volume {
                index,
                linked,
                percent,
            } if self.adjustable
                && index < self.values.len()
                && (0.0..=150.).contains(&percent)
                && (!linked || self.stereo()) =>
            {
                let v = (percent / 100.).powi(3);
                if linked {
                    self.values.fill(v)
                } else {
                    self.values[index] = v
                }
                if self.scalar {
                    (SPA_PROP_volume, Value::Float(v))
                } else {
                    (
                        SPA_PROP_channelVolumes,
                        Value::ValueArray(ValueArray::Float(self.values.clone())),
                    )
                }
            }
            _ => return Err("Unavailable control or invalid level".into()),
        };
        let props = Value::Object(Object {
            type_: SPA_TYPE_OBJECT_Props,
            id: SPA_PARAM_Props,
            properties: vec![Property::new(key, value)],
        });
        PodSerializer::serialize(std::io::Cursor::new(vec![]), &props)
            .map(|v| v.0.into_inner())
            .map_err(|_| "Cannot encode level".into())
    }
}
impl Bank {
    pub fn observe(&mut self, token: Token, pod: &Pod, write: bool) {
        let Some(level) = Level::parse(token, pod, write) else {
            self.remove(token.id);
            return;
        };
        if self.levels.get(&token) != Some(&level) {
            self.levels.insert(token, level);
            self.changed = true;
        }
    }
    pub fn remove(&mut self, id: u32) {
        let n = self.levels.len();
        self.levels.retain(|k, _| k.id != id);
        self.changed |= self.levels.len() != n;
    }
    pub fn begin(&mut self, edit: Edit, ticket: String) -> Result<(), String> {
        let before = edit.before;
        if self.pending.is_some() || self.levels.get(&before.token) != Some(&before) {
            return Err("Level changed · review current values".into());
        }
        let mut after = before.clone();
        let bytes = after.apply(edit.action)?;
        if after == before {
            return Err("Level already set".into());
        }
        self.pending = Some(Pending {
            ticket,
            before,
            after,
            bytes,
            until: Instant::now() + Duration::from_secs(2),
            sent: None,
            rejected: false,
        });
        Ok(())
    }
    pub fn dispatch(&mut self, send: impl FnOnce(Token, &Pod) -> Option<u32>) {
        let Some(p) = &mut self.pending else { return };
        if p.sent.is_some() || p.rejected {
            return;
        }
        let t = p.before.token;
        if self.levels.get(&t) == Some(&p.before) && Instant::now() < p.until {
            p.sent = Pod::from_bytes(&p.bytes).and_then(|pod| send(t, pod));
        }
        p.rejected = p.sent.is_none();
    }
    pub fn refused(&mut self, local: u32) -> bool {
        if let Some(p) = &mut self.pending
            && p.sent == Some(local)
        {
            p.rejected = true;
            return true;
        }
        false
    }
    pub fn finish(&mut self) -> Option<(String, Confirmation)> {
        let p = self.pending.as_ref()?;
        let status = if p.rejected {
            Confirmation::Rejected
        } else if p.sent.is_some() && self.levels.get(&p.before.token) == Some(&p.after) {
            Confirmation::Applied
        } else if Instant::now() >= p.until || !self.levels.contains_key(&p.before.token) {
            if p.sent.is_some() {
                Confirmation::Unconfirmed
            } else {
                Confirmation::Rejected
            }
        } else {
            return None;
        };
        Some((self.pending.take()?.ticket, status))
    }
}

#[test]
fn native_edit_preserves_surround_and_rejects_stale_or_invalid_writes() {
    let token = crate::model::Inventory::new(1).announce(3);
    let level = Level {
        token,
        values: vec![1., 0.5, 1.],
        channels: vec![
            SPA_AUDIO_CHANNEL_FL,
            SPA_AUDIO_CHANNEL_FR,
            SPA_AUDIO_CHANNEL_FC,
        ],
        mute: Some(false),
        adjustable: true,
        mutable: true,
        scalar: false,
    };
    let mut bank = Bank::default();
    bank.levels.insert(token, level.clone());
    let edit = |linked, percent| Edit {
        before: level.clone(),
        action: Action::Volume {
            index: 0,
            linked,
            percent,
        },
    };
    for e in [
        edit(true, 50.),
        edit(false, f32::NAN),
        edit(false, -1.),
        edit(false, 151.),
    ] {
        assert!(bank.begin(e, "bad".into()).is_err());
    }
    bank.begin(edit(false, 150.), "boost".into()).unwrap();
    bank.dispatch(|t, p| {
        let values = Level::parse(t, p, true).unwrap();
        assert_eq!(values.values, [3.375, 0.5, 1.]);
        assert!(values.mute.is_none());
        Some(8)
    });
    bank.dispatch(|_, _| panic!("must never replay"));
    assert!(bank.finish().is_none());
    bank.remove(token.id);
    assert_eq!(
        bank.finish(),
        Some(("boost".into(), Confirmation::Unconfirmed))
    );
    bank.levels.insert(token, level.clone());
    bank.begin(edit(false, 0.), "race".into()).unwrap();
    bank.levels.get_mut(&token).unwrap().mute = Some(true);
    bank.dispatch(|_, _| panic!("stale"));
    assert_eq!(bank.finish(), Some(("race".into(), Confirmation::Rejected)));
}
