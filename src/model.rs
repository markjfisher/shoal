//! Process-local identity and a projection of the four observed interface types.
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, serde::Deserialize)]
pub struct Token {
    generation: u64,
    binding: u64,
    pub id: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, serde::Deserialize)]
pub struct Record {
    pub id: u32,
    pub serial: Option<u64>,
    pub permissions: u32,
    #[serde(flatten)]
    pub facts: Facts,
}

// Existing session selectors store a plain serial string. A structured PCI
// identity can never collide with a device claiming a similarly formatted serial.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum HardwareId {
    Serial(String),
    Pci {
        path: String,
        vendor: String,
        product: String,
        name: String,
    },
}

impl HardwareId {
    pub fn valid(&self) -> bool {
        let Self::Pci {
            path,
            vendor,
            product,
            name,
        } = self
        else {
            return true;
        };
        let Some(addr) = path.strip_prefix("pci-") else {
            return false;
        };
        let id = |s: &str| {
            s.strip_prefix("0x")
                .is_some_and(|v| v.len() == 4 && v.bytes().all(|b| b.is_ascii_hexdigit()))
        };
        // Domain:bus:slot.function, with a five-bit slot and three-bit function.
        addr.len() == 12
            && addr.bytes().enumerate().all(|(i, b)| match i {
                4 | 7 => b == b':',
                10 => b == b'.',
                8 => matches!(b, b'0' | b'1'),
                11 => matches!(b, b'0'..=b'7'),
                _ => b.is_ascii_hexdigit(),
            })
            && id(vendor)
            && id(product)
            && !name.trim().is_empty()
            && name.len() <= 4096
            && !name.chars().any(char::is_control)
    }
    pub fn key(&self) -> (&'static str, &str) {
        match self {
            Self::Serial(s) => ("device.serial", s),
            Self::Pci { path, .. } => ("device.bus-path", path),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, serde::Deserialize)]
#[serde(tag = "type")]
pub enum Facts {
    Device {
        #[serde(skip)]
        hardware: Option<HardwareId>,
        name: Option<String>,
        description: Option<String>,
        class: Option<String>,
    },
    Node {
        name: Option<String>,
        description: Option<String>,
        class: Option<String>,
        device: Option<u32>,
        #[serde(skip)]
        profile: Option<String>,
        #[serde(skip)]
        application: Option<String>,
        #[serde(skip)]
        client: Option<u32>,
        #[serde(skip)]
        target: Option<String>,
        #[serde(skip)]
        stream: Option<String>,
        state: Option<String>,
        error: Option<String>,
    },
    Port {
        node: Option<u32>,
        local_id: Option<u32>,
        name: Option<String>,
        direction: Direction,
        channel: Option<String>,
        format: Option<String>,
        media: Option<Media>,
        physical: Option<bool>,
        monitor: Option<bool>,
        /// Live grouping evidence only. ALSA numbers can change on reconnect.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        alsa_card: Option<u32>,
    },
    Link {
        output_node: u32,
        output_port: u32,
        input_node: u32,
        input_port: u32,
        state: Option<String>,
        error: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Input,
    Output,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Media {
    Audio,
    Midi,
    Video,
    Control,
}

impl Facts {
    /// Stable endpoint protocol. MIDI 1 bytes and Universal MIDI Packets
    /// share a pin shape but are not interchangeable on restoration.
    pub fn route_media(&self) -> Option<&'static str> {
        match self {
            Self::Port {
                media: Some(Media::Audio),
                ..
            } => Some("audio"),
            Self::Port {
                media: Some(Media::Midi),
                format: Some(f),
                ..
            } => match f.split_whitespace().last()? {
                s if s.eq_ignore_ascii_case("ump") => Some("ump"),
                s if s.eq_ignore_ascii_case("midi") => Some("midi"),
                _ => None,
            },
            _ => None,
        }
    }
}

impl Media {
    pub fn from_format(format: &str) -> Option<Self> {
        match format.to_ascii_lowercase().split_whitespace().last()? {
            "midi" | "ump" => Some(Self::Midi),
            "audio" => Some(Self::Audio),
            "video" => Some(Self::Video),
            "control" => Some(Self::Control),
            _ => None,
        }
    }
}

#[derive(Default)]
struct Entry {
    binding: u64,
    record: Option<Record>,
}

pub struct Inventory {
    #[cfg(feature = "service")]
    pub policy: crate::patch::destination::Policy,
    pub generation: u64,
    next: u64,
    entries: BTreeMap<u32, Entry>,
    // Optional identity evidence only. Clients never become inventory objects.
    clients: BTreeMap<u32, (u64, Option<String>)>,
    pub dirty: bool,
}

impl Inventory {
    pub fn new(generation: u64) -> Self {
        Self {
            generation,
            #[cfg(feature = "service")]
            policy: Default::default(),
            next: 0,
            entries: BTreeMap::new(),
            clients: BTreeMap::new(),
            dirty: true,
        }
    }

    // A core sync only covers bind requests issued before it.
    #[cfg(feature = "service")]
    pub fn bind_watermark(&self) -> u64 {
        self.next
    }

    #[cfg(feature = "service")]
    pub fn needs_bind_sync(&self, covered: u64) -> bool {
        self.entries
            .values()
            .any(|e| e.binding > covered && e.record.is_none())
    }

    pub fn announce(&mut self, id: u32) -> Token {
        self.next += 1;
        self.entries.insert(
            id,
            Entry {
                binding: self.next,
                record: None,
            },
        );
        self.dirty = true;
        Token {
            generation: self.generation,
            binding: self.next,
            id,
        }
    }

    pub fn announce_client(&mut self, id: u32) -> u64 {
        self.next += 1;
        self.clients.insert(id, (self.next, None));
        self.next
    }
    fn uses_client(&self, id: u32) -> bool {
        self.entries.values().any(|e| {
            matches!(e.record.as_ref().map(|r| &r.facts),
                Some(Facts::Node { client: Some(c), application: None, .. }) if *c == id)
        })
    }
    pub fn client_info(&mut self, id: u32, binding: u64, identity: Option<String>) {
        if let Some((key, old)) = self.clients.get_mut(&id)
            && *key == binding
            && *old != identity
        {
            *old = identity;
            self.dirty |= self.uses_client(id);
        }
    }
    #[cfg(feature = "service")]
    pub fn enrich(&self, node: Token, facts: &mut Facts) {
        // A recycled client ID cannot identify a node that predates it.
        if let Facts::Node {
            application,
            client: Some(id),
            class: Some(class),
            ..
        } = facts
            && application.is_none()
            && class.starts_with("Stream/")
            && let Some((binding, identity)) = self.clients.get(id)
            && *binding < node.binding
        {
            application.clone_from(identity);
        }
    }
    pub fn remove(&mut self, id: u32) {
        #[cfg(feature = "service")]
        {
            self.policy.link_clients.remove(&id);
            self.policy.streams.remove(&id);
            self.policy.targets.remove(&id);
        }
        if self.clients.remove(&id).is_some() {
            self.dirty |= self.uses_client(id);
        }

        self.dirty |= self.entries.remove(&id).is_some();
    }

    // A delayed info callback cannot resurrect a removed or rebound global.
    pub fn update(&mut self, token: Token, merge: impl FnOnce(Option<&Record>) -> Record) {
        let Some(entry) = self.entries.get_mut(&token.id) else {
            return;
        };
        if token.generation != self.generation || entry.binding != token.binding {
            return;
        }
        let new = merge(entry.record.as_ref());
        if entry.record.as_ref() != Some(&new) {
            entry.record = Some(new);
            self.dirty = true;
        }
    }

    #[cfg(any(feature = "gui", feature = "service"))]
    pub fn current(&self, t: Token) -> bool {
        self.entries
            .get(&t.id)
            .is_some_and(|e| e.binding == t.binding && self.generation == t.generation)
    }
    #[cfg(feature = "service")]
    pub fn token(&self, id: u32) -> Token {
        Token {
            id,
            generation: self.generation,
            binding: self.entries[&id].binding,
        }
    }

    fn get(&self, id: u32) -> Option<&Facts> {
        Some(&self.entries.get(&id)?.record.as_ref()?.facts)
    }

    pub fn snapshot(&self) -> Result<Vec<&Record>, String> {
        let mut records = Vec::with_capacity(self.entries.len());
        for (&id, entry) in &self.entries {
            let r = entry
                .record
                .as_ref()
                .ok_or_else(|| format!("missing bind info for {id}"))?;
            let valid = match &r.facts {
                Facts::Device { .. } => true,
                Facts::Node { device, state, .. } => {
                    state.is_some()
                        && device.is_none_or(|d| matches!(self.get(d), Some(Facts::Device { .. })))
                }
                Facts::Port { node, .. } => {
                    node.is_some_and(|n| matches!(self.get(n), Some(Facts::Node { .. })))
                }
                Facts::Link {
                    input_node,
                    input_port,
                    output_node,
                    output_port,
                    state,
                    ..
                } => {
                    state.is_some()
                        && matches!(self.get(*input_port),
                        Some(Facts::Port { node: Some(n), direction: Direction::Input, .. }) if n == input_node)
                        && matches!(self.get(*output_port),
                        Some(Facts::Port { node: Some(n), direction: Direction::Output, .. }) if n == output_node)
                }
            };
            if !valid {
                return Err(format!("unresolved references or state for global {id}"));
            }
            records.push(r);
        }
        Ok(records)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: u32, serial: u64, facts: Facts) -> Record {
        Record {
            id,
            serial: Some(serial),
            permissions: 0o400,
            facts,
        }
    }

    fn node() -> Facts {
        Facts::Node {
            name: Some("same".into()),
            description: Some("shared label".into()),
            class: None,
            device: None,
            profile: None,
            application: None,
            client: None,
            target: None,
            stream: None,
            state: Some("idle".into()),
            error: None,
        }
    }

    #[cfg(feature = "service")]
    #[test]
    fn recycled_client_cannot_identify_a_surviving_stream() {
        let mut inventory = Inventory::new(1);
        let first = inventory.announce_client(7);
        let token = inventory.announce(9);
        let identity = |inventory: &Inventory| {
            let mut facts = node();
            if let Facts::Node { class, client, .. } = &mut facts {
                *class = Some("Stream/Output/Audio".into());
                *client = Some(7);
            }
            inventory.enrich(token, &mut facts);
            let Facts::Node { application, .. } = facts else {
                unreachable!()
            };
            application
        };
        inventory.client_info(7, first, Some("player".into()));
        assert_eq!(identity(&inventory).as_deref(), Some("player"));
        inventory.remove(7);
        let second = inventory.announce_client(7);
        inventory.client_info(7, second, Some("other".into()));
        inventory.client_info(7, first, Some("late".into()));
        assert_eq!(identity(&inventory), None);
    }

    fn port(direction: Direction) -> Facts {
        Facts::Port {
            node: Some(1),
            local_id: Some(0),
            name: None,
            direction,
            channel: None,
            format: None,
            media: None,
            physical: None,
            monitor: None,
            alsa_card: None,
        }
    }

    #[test]
    fn child_before_parent_and_missing_channel() {
        let mut model = Inventory::new(1);
        let child = model.announce(2);
        model.update(child, |_| record(2, 12, port(Direction::Output)));
        assert!(model.snapshot().is_err());
        let parent = model.announce(1);
        assert!(model.snapshot().is_err());
        model.update(parent, |_| record(1, 11, node()));
        let rows = model.snapshot().unwrap();
        assert_eq!(rows[0].id, 1);
        assert!(matches!(rows[1].facts, Facts::Port { channel: None, .. }));
        model.remove(1);
        assert!(model.snapshot().is_err());
    }

    #[test]
    fn duplicate_info_and_identical_names() {
        let mut model = Inventory::new(1);
        for id in [1, 2] {
            let token = model.announce(id);
            model.update(token, |_| record(id, id.into(), node()));
            model.dirty = false;
            model.update(token, |_| record(id, id.into(), node()));
            assert!(!model.dirty);
        }
        assert_eq!(model.snapshot().unwrap().len(), 2);
    }

    #[test]
    fn remove_while_binding_then_reuse_id() {
        let mut model = Inventory::new(1);
        let removed = model.announce(7);
        model.remove(7);
        model.update(removed, |_| panic!("resurrected"));
        assert!(model.snapshot().unwrap().is_empty());
        let first = model.announce(7);
        model.update(first, |_| record(7, 61, node()));
        model.remove(7);
        let current = model.announce(7);
        model.update(current, |_| record(7, 65, node()));
        model.update(first, |_| panic!("stale callback"));
        assert_eq!(model.snapshot().unwrap()[0].serial, Some(65));
    }

    #[test]
    fn generation_invalidates_callbacks_even_with_identical_ids_and_binding_order() {
        let old = Inventory::new(1).announce(7);
        let mut fresh = Inventory::new(2);
        fresh.announce(7);
        fresh.update(old, |_| panic!("old generation"));
        assert!(fresh.snapshot().is_err());
    }

    #[test]
    fn link_requires_both_ports_with_matching_parents_and_directions() {
        let mut model = Inventory::new(1);
        let tokens = [
            node(),
            port(Direction::Input),
            port(Direction::Input),
            Facts::Link {
                input_node: 1,
                input_port: 2,
                output_node: 1,
                output_port: 3,
                state: Some("paused".into()),
                error: None,
            },
        ];
        for (id, facts) in (1..).zip(tokens) {
            let token = model.announce(id);
            model.update(token, |_| record(id, id.into(), facts));
        }
        assert!(model.snapshot().is_err());
        let new = model.announce(3);
        model.update(new, |_| record(3, 10, port(Direction::Output)));
        assert_eq!(model.snapshot().unwrap().len(), 4);
        model.remove(3);
        assert!(model.snapshot().is_err());
    }

    #[test]
    fn unknown_format_is_not_assumed_audio() {
        assert_eq!(Media::from_format("8 bit raw midi"), Some(Media::Midi));
        assert_eq!(Media::from_format("other"), None);
    }
}

#[cfg(all(test, feature = "service"))]
#[test]
fn manager_sync_covers_only_preceding_binds() {
    let mut inv = Inventory::new(1);
    inv.announce(3);
    let covered = inv.bind_watermark();
    assert!(!inv.needs_bind_sync(covered));
    assert!(inv.snapshot().is_err());
    inv.remove(3);
    inv.announce(3);
    assert!(inv.needs_bind_sync(covered));
    assert!(!inv.needs_bind_sync(inv.bind_watermark()));
    assert!(inv.snapshot().is_err());
    inv.remove(3);
    assert!(!inv.needs_bind_sync(covered));
}
