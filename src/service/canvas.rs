//! Canvas IPC carries the confirmed projection. Inventory JSON deliberately
//! omits selector properties, so transfer just that evidence separately.
use super::*;
use session::{
    Endpoint, Node,
    resolve::{Index, candidate},
};

pub fn projection(g: &Graph) -> Value {
    let mut evidence = vec![];
    for item in g.devices.iter().chain(g.cards.iter().map(|c| &c.node)) {
        match &item.record.facts {
            Facts::Device { hardware, .. } => evidence.push(json!([hardware])),
            Facts::Node {
                profile,
                application,
                target,
                stream,
                ..
            } => evidence.push(json!([profile, application, stream, target])),
            _ => unreachable!(),
        }
    }
    json!([g, evidence])
}
#[cfg(feature = "gui")]
pub fn decode(value: Value) -> Result<Graph> {
    let (mut graph, evidence): (Graph, Vec<Vec<Option<String>>>) =
        serde_json::from_value(value).map_err(|e| e.to_string())?;
    if evidence.len() != graph.devices.len() + graph.cards.len() {
        return Err("Incomplete identity snapshot".into());
    }
    for (item, fields) in graph
        .devices
        .iter_mut()
        .chain(graph.cards.iter_mut().map(|c| &mut c.node))
        .zip(evidence)
    {
        match (&mut item.record.facts, fields.as_slice()) {
            (Facts::Device { hardware, .. }, [h]) => *hardware = h.clone(),
            (
                Facts::Node {
                    profile,
                    application,
                    target,
                    stream,
                    ..
                },
                [p, a, s, t],
            ) => {
                *profile = p.clone();
                *application = a.clone();
                *stream = s.clone();
                *target = t.clone();
            }
            _ => return Err("Invalid identity snapshot".into()),
        }
    }
    Ok(graph)
}

fn endpoint(
    s: &mut Session,
    g: &Graph,
    index: &Index,
    e: patch::End,
    out: bool,
    key: &mut impl FnMut() -> Result<String>,
) -> Result<Endpoint> {
    let (card, p) = patch::endpoint(g, e, out)?;
    if let Some(destination) = session::resolve::playback_target(card) {
        return Err(format!(
            "Stream targets {destination} · turn Remember off to patch once"
        ));
    }
    let selector = match index
        .eligible()
        .find(|(s, t)| matches!(s, session::Selector::Rack { .. }) && *t == card.node.key)
    {
        Some((s, _)) => s.clone(),
        None => candidate(g, card)?,
    };
    let stream = matches!(selector, session::Selector::Application { .. });
    if !stream {
        index.unique(&selector)?;
    }
    let node = if let Some(n) = s.nodes.iter().find(|n| n.selector == selector) {
        n.key.clone()
    } else {
        let key = key()?;
        s.nodes.push(Node {
            key: key.clone(),
            selector,
            position: None,
        });
        key
    };
    let Facts::Port {
        name: Some(port),
        channel,
        ..
    } = &p.record.facts
    else {
        return Err("Missing stable port name".into());
    };
    let endpoint = Endpoint {
        node,
        port: port.clone(),
        channel: channel.clone(),
        media: "audio".into(),
    };
    let nodes = s
        .nodes
        .iter()
        .map(|n| (n.key.as_str(), &n.selector))
        .collect();
    let resolved = if stream {
        Index::port(card, &endpoint, out)?
    } else {
        index.endpoint(&nodes, &endpoint, out)?
    };
    if resolved != e {
        return Err("Endpoint changed".into());
    }
    Ok(endpoint)
}

// Called both during hover and again inside the authority. Existing companions
// may complete a stereo preview, but only an explicit claim can save a match.
pub fn addition(
    s: &Session,
    g: &Graph,
    plan: &Plan,
    claim: bool,
    index: &Index,
) -> Result<Session> {
    prepare(s, g, plan, claim, index, session::uuid)
}

// Hover validation must never read /proc or allocate permanent identities.
#[cfg(feature = "gui")]
pub fn preview(s: &Session, g: &Graph, plan: &Plan, claim: bool, index: &Index) -> Result<()> {
    let mut id = 0;
    prepare(s, g, plan, claim, index, || {
        loop {
            id += 1;
            let key = format!("preview-{id}");
            if !s.nodes.iter().any(|n| n.key == key) && !s.routes.iter().any(|r| r.key == key) {
                break Ok(key);
            }
        }
    })
    .map(|_| ())
}

fn prepare(
    s: &Session,
    g: &Graph,
    plan: &Plan,
    claim: bool,
    index: &Index,
    mut key: impl FnMut() -> Result<String>,
) -> Result<Session> {
    let mut next = s.clone();

    if plan.remove || plan.legs.len() != if plan.stereo { 2 } else { 1 } || (claim && plan.stereo) {
        return Err("Invalid managed gesture".into());
    }
    for leg in &plan.legs {
        if leg.existing.is_some() != claim {
            continue;
        }
        let output = endpoint(&mut next, g, index, leg.pair.0, true, &mut key)?;
        let input = endpoint(&mut next, g, index, leg.pair.1, false, &mut key)?;
        if s.routes
            .iter()
            .any(|r| r.output == output && r.input == input)
        {
            return Err("Already saved · review this route in Routes".into());
        }
        next.routes.push(Route {
            key: key()?,
            input,
            output,
            paused: None,
        });
    }
    if next.routes.len() == s.routes.len() {
        return Err("No new route".into());
    }
    next.validate()?;
    Ok(next)
}

// Owner edits are additive stream-to-bus routes. The pinned hardware paths,
// processors and rack declarations cannot be rewritten through a patch.
#[cfg(feature = "owner-preview")]
pub fn application_route(s: &Session, r: &Route) -> bool {
    use session::Selector::*;
    let selector = |k: &str| s.nodes.iter().find(|n| n.key == k).map(|n| &n.selector);
    match (selector(&r.output.node), selector(&r.input.node)) {
        (Some(Application { class: a, .. }), Some(Virtual { class: b, .. })) => {
            a == "Stream/Output/Audio" && matches!(b.as_str(), "Audio/Sink" | "Audio/Sink/Virtual")
        }
        (Some(Virtual { class: b, .. }), Some(Application { class: a, .. })) => {
            a == "Stream/Input/Audio"
                && matches!(b.as_str(), "Audio/Source" | "Audio/Source/Virtual")
        }
        _ => false,
    }
}

#[cfg(feature = "gui")]
pub fn application_pair(g: &Graph, pair: Pair) -> Result<()> {
    let (a, _) = patch::endpoint(g, pair.0, true)?;
    let (b, _) = patch::endpoint(g, pair.1, false)?;
    let stream = |card: &crate::graph::Card, expected: &str| matches!(&card.node.record.facts, Facts::Node { class: Some(class), device: None, .. } if class==expected);
    if (stream(a, "Stream/Output/Audio")
        && matches!(candidate(g,b),Ok(session::Selector::Virtual{class,..}) if matches!(class.as_str(),"Audio/Sink"|"Audio/Sink/Virtual")))
        || (stream(b, "Stream/Input/Audio")
            && matches!(candidate(g,a),Ok(session::Selector::Virtual{class,..}) if matches!(class.as_str(),"Audio/Source"|"Audio/Source/Virtual")))
    {
        Ok(())
    } else {
        Err("Live preview edits connect application streams and virtual buses only".into())
    }
}
