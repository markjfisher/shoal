//! Service and GUI derive the same private candidate from a small definition.
//! No processor data is supplied by the port editor.
use super::*;
use shoal::{
    dsp::{Outlet, Stage},
    latency::{Join, Rule},
    network::{Cable, Kind, Network, Node, Pin},
    plugins::Chain,
};

// Legacy inlets had two jobs. Derive a separate wet key reproducibly so the
// preview, service and a retry agree. Normal ID validation rejects collisions.
pub fn wet_key(id: Id) -> Id {
    Id(id.0 ^ (1u128 << 127))
}

pub fn expanded(d: &Definition) -> Definition {
    let mut next = d.clone();
    let r = &mut next.plan;
    if r.returns.is_some() {
        return next;
    }
    let hidden = !r.has_audio_inputs();
    let thru = r.midi.as_ref().is_some_and(|m| m.output.is_some());
    let wet = |k: Id| {
        if d.plan.inputs.iter().any(|i| i.port.id == k) {
            wet_key(k)
        } else {
            k
        }
    };
    let mut returns = r.inputs.clone();
    for x in &mut returns {
        x.port.id = wet_key(x.port.id);
    }
    for x in &mut r.inputs {
        x.gain_db = 0.;
    }
    if hidden {
        r.inputs.clear()
    }
    if thru {
        r.outputs.clear();
        returns.clear();
    }
    for s in &mut r.stages {
        match &mut s.stage {
            Stage::Gain { source, .. } => *source = wet(*source),
            Stage::Mix(v) => {
                for e in v {
                    e.source = wet(e.source)
                }
            }
        }
    }
    for o in &mut r.outputs {
        if hidden {
            o.dry_input = None
        }
        for e in &mut o.sends {
            e.source = wet(e.source)
        }
    }
    if let Some(m) = &mut r.midi {
        m.instrument = false;
        m.audio_inputs = false;
    }
    r.returns = Some(returns);
    next
}

fn migrate(old: &Rack, plan: &Rack, c: &mut Chain) -> Result<()> {
    let mut g = match c.network.take() {
        Some(g) => g,
        None => Network::migrate(old, &mut c.processors)?,
    };
    let hidden = !old.has_audio_inputs();
    for rule in &mut g.timing {
        if let Rule::Delay(Join::Mixer(_), Pin(k, 0), _) = rule
            && old.inputs.iter().any(|i| i.port.id == *k)
        {
            *k = wet_key(*k);
        }
    }
    if hidden && old.midi.as_ref().is_none_or(|m| m.output.is_none()) {
        // A legacy hidden source was always silent, including when routed
        // through a weighted sum. Never attach it to a newly exposed input.
        for (index, input) in g.inputs.iter().enumerate() {
            let from = Pin(g.id, index);
            if !g.cables.iter().any(|e| e.from == from) {
                continue;
            }
            let id = input.id;
            g.nodes.push(Node {
                id,
                name: "Silence".into(),
                kind: Kind::Mix,
            });
            for e in &mut g.cables {
                if e.from == from {
                    e.from = Pin(id, 0)
                }
            }
            for rule in &mut g.timing {
                if let Rule::Delay(Join::Cable(_), pin, _) = rule
                    && *pin == from
                {
                    *pin = Pin(id, 0)
                }
            }
        }
        g.inputs.clear();
    }
    if old.midi.as_ref().is_some_and(|m| m.output.is_some()) {
        if !g.nodes.is_empty() || !g.timing.is_empty() || !old.stages.is_empty() {
            return Err(
                "Review processing on the legacy MIDI-only rack before changing ports".into(),
            );
        }
        g.cables.clear();
        g.inputs.clear();
    }
    g.outputs = plan.returns().iter().map(|i| i.port.clone()).collect();
    c.network = Some(g);
    Ok(())
}

pub fn configure(base: &Session, id: Id, d: Definition, create: bool) -> Result<(Session, bool)> {
    let r = &d.plan;
    if base.schema < 3 || id != r.id || r.returns.is_none() {
        return Err("Independent ports require a studio rack".into());
    }
    let at = base.racks.iter().flatten().position(|x| x.plan.id == id);
    if at.is_some() == create {
        return Err("Rack identity changed".into());
    }
    let original = at.map(|i| &base.racks.as_ref().unwrap()[i]);
    let prev = original.map(expanded);
    let prior = prev.as_ref().map(|x| &x.plan);
    if r.stages.as_slice() != prior.map_or(&[][..], |p| p.stages.as_slice()) {
        return Err("Keep existing processing stages".into());
    }
    let mut draft = base.clone();
    draft.schema = 8;
    let chains = draft.chains.as_mut().unwrap();
    if create || !chains.iter().any(|c| c.rack == id) {
        chains.push(Chain {
            rack: id,
            processors: vec![],
            network: None,
        })
    }
    let c = chains.iter_mut().find(|c| c.rack == id).unwrap();
    if let (Some(old), Some(plan)) = (original, prior)
        && old.plan.returns.is_none()
    {
        migrate(&old.plan, plan, c)?;
    }
    let inputs: Vec<_> = r.inputs.iter().map(|i| i.port.clone()).collect();
    let outputs: Vec<_> = r.returns().iter().map(|i| i.port.clone()).collect();
    for x in r.returns() {
        let prev = prior.and_then(|p| p.returns().iter().find(|b| b.port.id == x.port.id));
        if x.gain_db != prev.map_or(0., |b| b.gain_db) {
            return Err("Use the mixer to change return gain".into());
        }
    }
    for x in &r.outputs {
        if let Some(prev) = prior.and_then(|p| p.outputs.iter().find(|b| b.port.id == x.port.id)) {
            let mut allowed = prev.clone();
            allowed.port.label.clone_from(&x.port.label);
            if &allowed != x {
                return Err("Use the mixer to change existing output settings".into());
            }
        } else {
            let mut allowed = Outlet::muted(x.port.clone());
            if let [send] = x.sends.as_slice()
                && send.coefficient == 1.
                && outputs.iter().any(|p| p.id == send.source)
            {
                allowed.sends.push(*send);
            }
            // Channel reassignment replaces an external identity. Preserve
            // the reviewed strip from a removed output, always muted.
            let replacement = prior.is_some_and(|p| {
                p.outputs.iter().any(|o| {
                    if o.port.channel == x.port.channel
                        || r.outputs.iter().any(|n| n.port.id == o.port.id)
                    {
                        return false;
                    }
                    let mut changed = o.clone();
                    changed.port = x.port.clone();
                    changed.mute = true;
                    changed == *x
                })
            });
            if *x != allowed && !replacement {
                return Err("New outputs must be muted with at most one unity return".into());
            }
        }
    }
    if create {
        // Only the initial, paired audio template connects through. Later
        // inputs never patch themselves to a synth or an existing return.
        let mut cables = vec![];
        for (i, input) in inputs.iter().enumerate() {
            if let Some(j) = outputs.iter().position(|o| o.id == wet_key(input.id)) {
                cables.push(Cable::unity(Pin(id, i), Pin(id, j)))
            }
        }
        c.network = Some(Network {
            id,
            inputs,
            outputs,
            nodes: vec![],
            cables,
            timing: vec![],
            positions: Default::default(),
        });
    } else {
        let g = c.network.as_mut().ok_or("Missing modular graph")?;
        if let Some(p) = prior {
            for input in &p.inputs {
                if !inputs.iter().any(|i| i.id == input.port.id)
                    && r.outputs.iter().any(|o| o.dry_input == Some(input.port.id))
                {
                    return Err(format!(
                        "Remove the dry bypass mapping from {} first",
                        input.port.label
                    ));
                }
            }
            for k in p
                .returns()
                .iter()
                .map(|x| x.port.id)
                .chain(p.outputs.iter().map(|o| o.port.id))
            {
                if outputs.iter().any(|x| x.id == k) || r.outputs.iter().any(|o| o.port.id == k) {
                    continue;
                }
                if r.outputs
                    .iter()
                    .any(|o| o.sends.iter().any(|s| s.source == k))
                {
                    return Err("Remove the return's mixer sends first".into());
                }
                if r.stages.iter().any(|s| match &s.stage {
                    Stage::Gain { source, .. } => *source == k,
                    Stage::Mix(v) => v.iter().any(|e| e.source == k),
                }) {
                    return Err("Disconnect this return from its mixer stage first".into());
                }
                if g.timing.iter().any(|t| {
                    t.target() == k || matches!(t,Rule::Delay(Join::Mixer(_),Pin(s,_),_) if *s==k)
                }) {
                    return Err("Remove the mixer timing override first".into());
                }
            }
        }
        g.reshape(inputs, outputs)?;
    }
    let replace = original.is_none_or(|p| disruptive(&p.plan, r));
    propose(&mut draft, at, d);
    diff(base, &draft)?;
    draft.validate()?;
    Ok((draft, replace))
}

/// One revision-locked inverse. Processor banks and presets stay in the
/// session. Only lowering a legacy chain changes its lane assignments.
#[cfg(feature = "production")]
pub struct Inverse {
    pub revision: u64,
    session: String,
    definition: Definition,
    network: Option<Network>,
    lanes: Option<Vec<Lanes>>,
}
#[cfg(feature = "production")]
struct Lanes {
    id: Id,
    inputs: Vec<Option<Id>>,
    outputs: Vec<Id>,
}

#[cfg(feature = "production")]
impl Inverse {
    pub fn capture(base: &Session, id: Id) -> Option<Self> {
        let definition = base
            .racks
            .iter()
            .flatten()
            .find(|d| d.plan.id == id)?
            .clone();
        let chain = base.chains.iter().flatten().find(|c| c.rack == id);
        Some(Self {
            revision: base.revision.checked_add(1)?,
            session: base.uuid.clone(),
            definition,
            network: chain.and_then(|c| c.network.clone()),
            lanes: chain.map(|c| {
                c.processors
                    .iter()
                    .map(|p| Lanes {
                        id: p.id,
                        inputs: p.inputs.clone(),
                        outputs: p.outputs.clone(),
                    })
                    .collect()
            }),
        })
    }
    pub fn apply(&self, base: &Session) -> Result<(Session, bool)> {
        if self.revision != base.revision || self.session != base.uuid {
            return Err("Port undo expired · session changed".into());
        }
        let id = self.definition.plan.id;
        let mut draft = base.clone();
        let current = draft
            .racks
            .iter_mut()
            .flatten()
            .find(|d| d.plan.id == id)
            .ok_or("Rack removed")?;
        let replace = disruptive(&current.plan, &self.definition.plan);
        *current = self.definition.clone();
        let chains = draft.chains.as_mut().ok_or("No studio")?;
        if let Some(lanes) = &self.lanes {
            let c = chains
                .iter_mut()
                .find(|c| c.rack == id)
                .ok_or("Missing chain")?;
            if c.processors
                .iter()
                .map(|p| p.id)
                .ne(lanes.iter().map(|p| p.id))
            {
                return Err("Processor identity changed".into());
            }
            for (p, l) in c.processors.iter_mut().zip(lanes) {
                p.inputs.clone_from(&l.inputs);
                p.outputs.clone_from(&l.outputs)
            }
            c.network.clone_from(&self.network);
        } else {
            if chains
                .iter()
                .any(|c| c.rack == id && !c.processors.is_empty())
            {
                return Err("Processor added".into());
            }
            chains.retain(|c| c.rack != id);
        }
        diff(base, &draft)?;
        draft.validate()?;
        Ok((draft, replace))
    }
}

#[cfg(all(test, feature = "production"))]
mod tests {
    use super::*;
    use shoal::dsp::{self, Inlet, Input, Output};

    fn extra(k: u128) -> Inlet {
        Inlet {
            port: Port {
                id: Id(k),
                label: "Same".into(),
                channel: None,
            },
            gain_db: 0.,
        }
    }

    fn render(s: &Session) -> Vec<f32> {
        let r = &s.racks.as_ref().unwrap()[0].plan;
        let c = &s.chains.as_ref().unwrap()[0];
        let raw = vec![vec![0.5; 1024]; r.inputs.len()];
        let mut wet = vec![vec![0.; 1024]; 1];
        if let Some(g) = &c.network {
            g.compile(r, &c.processors)
                .unwrap()
                .allocate()
                .process_into(&raw, 0, &mut wet, 1024, None, |_, local| {
                    for x in &mut local[0][..1024] {
                        *x *= *x
                    }
                    Ok(0)
                })
                .unwrap();
        } else {
            wet[0].clone_from(&raw[0]);
            for _ in &c.processors {
                for x in &mut wet[0] {
                    *x *= *x
                }
            }
        }
        let mut result = vec![0.; 1024];
        let (_ctl, mut renderer) = dsp::prepare(r, 48000).unwrap();
        renderer
            .render_returns(
                48000,
                1024,
                true,
                &raw.iter().map(|x| Input::Audio(x)).collect::<Vec<_>>(),
                Some(&wet),
                &mut [Output::Audio(&mut result)],
                None,
            )
            .unwrap();
        result
    }

    #[test]
    fn legacy_linear_round_trip_preserves_nonlinear_gain_dry_routes_and_presets() {
        for bypass in [false, true] {
            let mut old = crate::session::effect_session();
            let d = &mut old.racks.as_mut().unwrap()[0];
            let id = d.plan.id;
            let o = &mut d.plan.outputs[0];
            o.mute = false;
            o.bypass = bypass;
            o.dry_input = Some(d.plan.inputs[0].port.id);
            let mut edited = expanded(d);
            edited.plan.inputs.extend([extra(201), extra(202)]);
            let undo = Inverse::capture(&old, id).unwrap();
            let expected = render(&old);
            assert!(
                (expected[1023]
                    - if bypass {
                        0.5
                    } else {
                        0.0625 * 10f32.powf(-9. / 20.)
                    })
                .abs()
                    < 1e-6
            );
            let (mut added, replace) = configure(&old, id, edited.clone(), false).unwrap();
            assert!(replace);
            added.revision += 1;
            assert_eq!(render(&added), expected);
            let restored = undo.apply(&added).unwrap().0;
            assert_eq!(restored.racks, old.racks);
            assert_eq!(restored.chains, old.chains);
            edited.plan.inputs.swap(0, 2);
            let (mut reordered, _) = configure(&added, id, edited.clone(), false).unwrap();
            reordered.revision += 1;
            assert!(undo.apply(&reordered).is_err());
            assert_eq!(render(&reordered), expected);
            let g = reordered.chains.as_ref().unwrap()[0]
                .network
                .as_ref()
                .unwrap();
            assert_eq!(g.cables[0].from, Pin(id, 2));
            let mut bad = edited.clone();
            bad.plan.inputs.pop();
            assert!(configure(&reordered, id, bad, false).is_err());
            edited.plan.inputs.drain(..2);
            let (next, _) = configure(&reordered, id, edited, false).unwrap();
            let loaded = Session::decode(&next.encode().unwrap()).unwrap();
            assert_eq!(render(&loaded), expected);
            assert_eq!(loaded.routes, old.routes);
            assert_eq!(loaded.nodes, old.nodes);
            assert_eq!(
                loaded.racks.as_ref().unwrap()[0],
                expanded(&old.racks.as_ref().unwrap()[0])
            );
            assert_eq!(
                loaded.racks.as_ref().unwrap()[1..],
                old.racks.as_ref().unwrap()[1..]
            );
            for (prev, now) in old.chains.unwrap()[0]
                .processors
                .iter()
                .zip(&loaded.chains.unwrap()[0].processors)
            {
                assert_eq!(
                    (&prev.state, &prev.presets, prev.id),
                    (&now.state, &now.presets, now.id)
                );
            }
        }
    }

    #[test]
    fn connected_hidden_input_stays_silent_and_removal_checks_mixer_and_cables() {
        let mut base = Session::decode(include_bytes!("../../../tests/m4/empty.json")).unwrap();
        base.schema = 6;
        let mut d = crate::session::effect_session().racks.unwrap().remove(1);
        let id = d.plan.id;
        d.plan.midi = Some(dsp::Midi {
            input: extra(501).port,
            output: None,
            listen: 1,
            send: 5,
            transpose: 12,
            instrument: true,
            audio_inputs: false,
        });
        for raw in &mut d.plan.inputs {
            raw.gain_db = 0.;
        }
        for o in &mut d.plan.outputs {
            o.sends.clear();
            o.trim_db = 0.;
        }
        let (mut old, _) = super::super::configure(&base, id, Some(d), true).unwrap();
        let g = old.chains.as_mut().unwrap()[0].network.as_mut().unwrap();
        let mut edge = Cable::unity(Pin(id, 1), Pin(id, 0));
        edge.weight = 0.25;
        g.cables.push(edge);
        g.timing
            .push(Rule::Delay(Join::Cable(Pin(id, 0)), Pin(id, 1), 7));
        let mut d = expanded(&old.racks.as_ref().unwrap()[0]);
        let original = d.clone();
        d.plan.inputs.extend([extra(601), extra(602)]);
        let (added, _) = configure(&old, id, d.clone(), false).unwrap();
        let g = added.chains.as_ref().unwrap()[0].network.as_ref().unwrap();
        let mut wet = vec![vec![1.; 128]; 2];
        g.compile(&d.plan, &[])
            .unwrap()
            .allocate()
            .process_into(
                &[vec![1.; 128], vec![1.; 128]],
                0,
                &mut wet,
                128,
                None,
                |_, _| unreachable!(),
            )
            .unwrap();
        assert!(wet.iter().flatten().all(|v| *v == 0.));
        d.plan.inputs.clear();
        let (mut back, _) = configure(&added, id, d.clone(), false).unwrap();
        assert_eq!(back.racks.as_ref().unwrap()[0], original);
        d.plan.returns.as_mut().unwrap().reverse();
        let (reordered, disruptive) = configure(&back, id, d.clone(), false).unwrap();
        assert!(!disruptive);
        let g = reordered.chains.as_ref().unwrap()[0]
            .network
            .as_ref()
            .unwrap();
        assert_eq!(g.cables[0].to, Pin(id, 1));
        assert_eq!(g.cables[0].weight, 0.25);
        assert_eq!(
            g.timing,
            [Rule::Delay(Join::Cable(Pin(id, 1)), g.cables[0].from, 7)]
        );
        d.plan.returns.as_mut().unwrap().pop();
        assert!(configure(&reordered, id, d.clone(), false).is_err());
        d.plan.outputs.remove(0);
        assert!(configure(&reordered, id, d, false).is_err());
        let copy = super::super::duplicate(&mut back, id).unwrap();
        assert_ne!(copy, id);
        back.validate().unwrap();
    }
}
