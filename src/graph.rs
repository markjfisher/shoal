//! Immutable canvas projection. No widget indices or names identify endpoints.
use crate::model::{Direction, Facts, Inventory, Record, Token};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Item {
    pub key: Token,
    pub record: Record,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Card {
    pub node: Item,
    pub inputs: Vec<Item>,
    pub outputs: Vec<Item>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Wire {
    pub link: Item,
    pub from: (Token, Token),
    pub to: (Token, Token),
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Graph {
    #[serde(default)]
    pub policy: crate::patch::destination::Policy,
    pub devices: Vec<Item>,
    pub cards: Vec<Card>,
    pub wires: Vec<Wire>,
    #[serde(skip)]
    midi: Option<std::sync::Arc<MidiProjection>>,
}

// Physical MIDI cards are canvas objects only. Preserve the original
// snapshot for all patch decisions, including review labels and ownership.
struct MidiProjection {
    routing: Graph,
    // Port token -> (real bridge, displayed device)
    ports: HashMap<Token, (Token, Token)>,
}

impl Graph {
    pub fn routing(&self) -> &Self {
        self.midi.as_ref().map_or(self, |m| &m.routing)
    }

    pub fn canvas_end(&self, (node, port): (Token, Token)) -> (Token, Token) {
        if let Some(&(bridge, device)) = self.midi.as_ref().and_then(|m| m.ports.get(&port))
            && node == bridge
        {
            return (device, port);
        }
        (node, port)
    }

    #[cfg(feature = "gui")]
    pub fn routing_end(&self, (node, port): (Token, Token)) -> (Token, Token) {
        if let Some(&(bridge, device)) = self.midi.as_ref().and_then(|m| m.ports.get(&port))
            && node == device
        {
            return (bridge, port);
        }
        (node, port)
    }

    fn split_midi(self) -> Self {
        let mut ports = HashMap::new();
        let mut devices = BTreeMap::new();
        for bridge in &self.cards {
            let Facts::Node {
                class: Some(class), ..
            } = &bridge.node.record.facts
            else {
                continue;
            };
            if class != "Midi/Bridge" {
                continue;
            }
            for p in bridge.inputs.iter().chain(&bridge.outputs) {
                let Facts::Port {
                    alsa_card: Some(card),
                    name: Some(name),
                    direction,
                    media: Some(crate::model::Media::Midi),
                    ..
                } = &p.record.facts
                else {
                    continue;
                };
                let Some((title, _)) = name.split_once(": ") else {
                    continue;
                };
                if title.trim().is_empty() {
                    continue;
                }
                let device = devices
                    .entry((bridge.node.key.id, *card))
                    .or_insert_with(|| {
                        let mut node = bridge.node.clone();
                        // The first port is unique in this snapshot. Its full
                        // token expires with the port and is never persisted.
                        node.key = p.key;
                        if let Facts::Node {
                            name,
                            description,
                            class,
                            ..
                        } = &mut node.record.facts
                        {
                            *name = Some(title.into());
                            *description = Some(title.into());
                            *class = Some("Midi/Device".into());
                        }
                        Card {
                            node,
                            inputs: vec![],
                            outputs: vec![],
                        }
                    });
                ports.insert(p.key, (bridge.node.key, device.node.key));
                match direction {
                    Direction::Input => device.inputs.push(p.clone()),
                    Direction::Output => device.outputs.push(p.clone()),
                }
            }
        }
        if ports.is_empty() {
            return self;
        }
        let mut canvas = self.clone();
        canvas.cards.retain_mut(|c| {
            let before = c.inputs.len() + c.outputs.len();
            c.inputs.retain(|p| !ports.contains_key(&p.key));
            c.outputs.retain(|p| !ports.contains_key(&p.key));
            before == 0 || !c.inputs.is_empty() || !c.outputs.is_empty()
        });
        canvas.cards.extend(devices.into_values());
        for wire in &mut canvas.wires {
            for end in [&mut wire.from, &mut wire.to] {
                if let Some(&(_, device)) = ports.get(&end.1) {
                    end.0 = device;
                }
            }
        }
        canvas.midi = Some(std::sync::Arc::new(MidiProjection {
            routing: self,
            ports,
        }));
        canvas
    }
}

#[cfg(feature = "gui")]
impl Card {
    pub fn midi_device(&self) -> bool {
        self.node.key.id != self.node.record.id
    }

    pub fn video_only(&self) -> bool {
        matches!(&self.node.record.facts, Facts::Node {class:Some(class), ..}
            if class.starts_with("Video/") || matches!(class.as_str(), "Stream/Input/Video" | "Stream/Output/Video"))
            && self.inputs.iter().chain(&self.outputs).all(|p| {
                matches!(
                    p.record.facts,
                    Facts::Port {
                        media: None | Some(crate::model::Media::Video),
                        ..
                    }
                )
            })
    }
}

impl Graph {
    // Called only after Inventory::snapshot validates parents and endpoints.
    pub fn project(inventory: &Inventory, records: Vec<&Record>) -> Self {
        let mut graph = Self {
            policy: inventory.policy.clone(),
            ..Self::default()
        };
        let mut nodes = BTreeMap::new();
        let mut ports = Vec::new();
        for r in records {
            let item = Item {
                key: inventory.token(r.id),
                record: r.clone(),
            };
            match r.facts {
                Facts::Device { .. } => graph.devices.push(item),
                Facts::Node { .. } => {
                    #[cfg(feature = "service")]
                    let item = {
                        let mut item = item;
                        inventory.enrich(item.key, &mut item.record.facts);
                        item
                    };
                    nodes.insert(
                        r.id,
                        Card {
                            node: item,
                            inputs: vec![],
                            outputs: vec![],
                        },
                    );
                }
                Facts::Port {
                    node: Some(n),
                    direction,
                    ..
                } => ports.push((n, direction, item)),
                Facts::Link {
                    output_node,
                    output_port,
                    input_node,
                    input_port,
                    ..
                } => graph.wires.push(Wire {
                    link: item,
                    from: (inventory.token(output_node), inventory.token(output_port)),
                    to: (inventory.token(input_node), inventory.token(input_port)),
                }),
                _ => unreachable!("validated port parent"),
            }
        }
        for (n, direction, item) in ports {
            let card = nodes.get_mut(&n).expect("validated node");
            match direction {
                Direction::Input => card.inputs.push(item),
                Direction::Output => card.outputs.push(item),
            }
        }
        graph.cards = nodes.into_values().collect();
        for card in &mut graph.cards {
            for side in [&mut card.inputs, &mut card.outputs] {
                side.sort_by_key(|p| match p.record.facts {
                    Facts::Port { local_id, .. } => (local_id, p.key.id),
                    _ => unreachable!(),
                });
            }
        }
        graph
    }

    pub(crate) const METER_NAME: &str = "shoal.level-monitor";
    pub(crate) const METER_CLASS: &str = "Filter";

    // PipeWire scheduling helpers have nothing to patch. Keep unknown nodes
    // visible if they have ports, a parent device or a declared media class.
    pub fn for_canvas(mut self) -> Self {
        // The passive level displays are private to the GUI. Keep their
        // links in the service inventory but out of selection and layout.
        let monitors: HashSet<_> = self
            .cards
            .iter()
            .filter_map(|c| match &c.node.record.facts {
                Facts::Node {
                    name: Some(n),
                    class: Some(class),
                    ..
                } if n == Self::METER_NAME && class == Self::METER_CLASS => Some(c.node.key),
                _ => None,
            })
            .collect();
        if !monitors.is_empty() {
            self.cards.retain(|c| !monitors.contains(&c.node.key));
            self.wires
                .retain(|w| !monitors.contains(&w.to.0) && !monitors.contains(&w.from.0));
        }
        self.cards.retain(|card| {
            !card.inputs.is_empty()
                || !card.outputs.is_empty()
                || !matches!(&card.node.record.facts, Facts::Node {
                name: Some(name), class: None, device: None, ..
            } if matches!(name.as_str(), "Dummy-Driver" | "Freewheel-Driver"))
        });
        self.split_midi()
    }

    /// Group directed layers, keeping unlinked endpoints separate. Break cycles
    /// deterministically for placement only. Never discard or infer a connection.
    pub fn columns(&self) -> (Vec<Vec<&Card>>, Vec<&Card>) {
        let mut parents = HashMap::<u32, HashSet<u32>>::new();
        for wire in &self.wires {
            parents.entry(wire.from.0.id).or_default();
            parents
                .entry(wire.to.0.id)
                .or_default()
                .insert(wire.from.0.id);
        }
        let (mut remaining, idle): (Vec<_>, Vec<_>) = self
            .cards
            .iter()
            .partition(|c| parents.contains_key(&c.node.key.id));
        let mut rank = HashMap::new();
        let mut columns = vec![];
        while !remaining.is_empty() {
            let mut layer = vec![];
            remaining.retain(|c| {
                if parents[&c.node.key.id].iter().all(|p| rank.contains_key(p)) {
                    layer.push(*c);
                    false
                } else {
                    true
                }
            });
            if layer.is_empty() {
                layer.push(remaining.remove(0));
            }
            layer.sort_by_key(|c| {
                parents[&c.node.key.id]
                    .iter()
                    .filter_map(|p| rank.get(p))
                    .max()
                    .copied()
            });
            for (i, c) in layer.iter().enumerate() {
                rank.insert(c.node.key.id, i);
            }
            columns.push(layer);
        }
        (columns, idle)
    }
}

pub const CARD_WIDTH: f32 = 362.;
pub const ROW_STEP: f32 = 24.;
pub const FIRST_PIN: f32 = 62.;
const GAP: f32 = 16.;
const WIRE_SPACE: f32 = 180.;
const IDLE_SPACE: f32 = 40.;

pub struct Placement<'a> {
    pub card: &'a Card,
    pub x: f32,
    pub y: f32,
}

pub struct Layout<'a> {
    pub scale: f32,
    pub headings: Vec<(f32, String)>,
    pub cards: Vec<Placement<'a>>,
}

pub fn height(card: &Card) -> f32 {
    card_height(card.inputs.len(), card.outputs.len())
}

pub fn card_height(inputs: usize, outputs: usize) -> f32 {
    60. + inputs.max(outputs) as f32 * ROW_STEP
}

fn column_height(cards: &[&Card]) -> f32 {
    cards.iter().map(|c| height(c) + GAP).sum()
}

impl Graph {
    /// Coordinates are in logical points relative to the graph area. Reserve
    /// extra horizontal space between linked columns for wire crossings.
    pub fn layout(&self, width: f32, height_available: f32) -> Layout<'_> {
        let (mut columns, idle) = self.columns();
        let linked = columns.len();
        let max_h = columns.iter().map(|c| column_height(c)).fold(0., f32::max);
        let mut best = (0., 1);
        // Try different numbers of rows in the unlinked part of the graph.
        for chunk in (1..=idle.len().max(1)).rev() {
            let h = idle.chunks(chunk).map(column_height).fold(max_h, f32::max);
            let w = linked as f32 * CARD_WIDTH
                + linked.saturating_sub(1) as f32 * WIRE_SPACE
                + idle.len().div_ceil(chunk) as f32 * (CARD_WIDTH + IDLE_SPACE);
            let scale = (width / w).min(height_available / h);
            if scale > best.0 {
                best = (scale, chunk)
            }
        }
        columns.extend(idle.chunks(best.1).map(|chunk| chunk.to_vec()));
        let scale = best.0.clamp(0.01, 2.2);
        let channels = linked.saturating_sub(1) as f32;
        let fixed = columns.len() as f32 * CARD_WIDTH
            + columns.len().saturating_sub(linked.max(1)) as f32 * IDLE_SPACE;
        let gap = ((width / scale - fixed) / channels.max(1.)).clamp(WIRE_SPACE, 400.);
        let mut x = (width - (fixed + channels * gap) * scale) * 0.5;
        let mut cards = Vec::with_capacity(self.cards.len());
        let mut headings = Vec::new();
        for (i, col) in columns.iter().enumerate() {
            let title = if i >= linked {
                "UNLINKED"
            } else if i == 0 {
                "SOURCES"
            } else if i + 1 == linked {
                "DESTINATIONS"
            } else {
                "THROUGH"
            };
            headings.push((x, format!("{title}    /    {}", col.len())));
            let mut y = 0.;
            let extra = if i < linked && col.len() > 1 {
                (max_h - column_height(col)) / (col.len() - 1) as f32
            } else {
                0.
            };
            for card in col {
                let height = height(card) * scale;
                cards.push(Placement { card, x, y });
                y += height + (GAP + extra) * scale;
            }
            x += (CARD_WIDTH + if i + 1 < linked { gap } else { IDLE_SPACE }) * scale;
        }
        Layout {
            scale,
            headings,
            cards,
        }
    }
}
