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
    let (mut graph, evidence): (Graph, Vec<Value>) =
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
        match &mut item.record.facts {
            Facts::Device { hardware, .. } => {
                [*hardware] =
                    serde_json::from_value::<[_; 1]>(fields).map_err(|e| e.to_string())?;
            }
            Facts::Node {
                profile,
                application,
                target,
                stream,
                ..
            } => {
                [*profile, *application, *stream, *target] =
                    serde_json::from_value::<[_; 4]>(fields).map_err(|e| e.to_string())?;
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
    let selector = match index
        .eligible()
        .find(|(s, t)| matches!(s, session::Selector::Rack { .. }) && *t == card.node.key)
    {
        Some((s, _)) => s.clone(),
        None => candidate(g, card)?,
    };
    let stream = matches!(selector, session::Selector::Application { .. });
    let media = p
        .record
        .facts
        .route_media()
        .ok_or("Unsupported port protocol")?;
    if !stream || media != "audio" {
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
        channel: if media == "audio" {
            channel.clone()
        } else {
            None
        },
        media: media.into(),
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
        let source = patch::endpoint(g, leg.pair.0, true)?.0;
        let include_target = if output.media == "audio" {
            session::resolve::declared(g, source)?
        } else {
            None
        };
        if let Some(sel) = &include_target {
            if claim || next.schema < 3 {
                return Err("Use a reviewed playback connection".into());
            }
            index.unique(sel)?;
            next.schema = next.schema.max(6);
        }
        // Widen the existing default rule in place semantically. Keep
        // its key so old bindings and divergence evidence still apply.
        let route_key = if let Some(i) = next
            .routes
            .iter()
            .position(|r| r.output == output && r.input == input)
        {
            let old = &next.routes[i];
            if include_target.is_none() || old.include_target.is_some() || old.paused.is_some() {
                return Err("Already saved · review this route in Routes".into());
            }
            next.routes.remove(i).key
        } else {
            key()?
        };
        next.routes.push(Route {
            replace: false,
            include_target,
            key: route_key,
            input,
            output,
            paused: None,
        });
    }
    if !plan.legs.iter().any(|l| l.existing.is_some() == claim) {
        return Err("No new route".into());
    }
    next.validate()?;
    Ok(next)
}

// A direct replacement belongs to the existing application selector, never
// the broader desktop key. The original sink is part of the saved scope.
pub fn promoted(s: &Session, g: &Graph, source: Token) -> Option<Token> {
    let original = patch::destination::fixed_target(g, source)?;
    let selector = |token| candidate(g, g.cards.iter().find(|c| c.node.key == token)?).ok();
    let app = selector(source)?;
    let target = selector(original)?;
    let route = s.routes.iter().find(|r| {
        r.replace
            && r.include_target.as_ref() == Some(&target)
            && plan::application_selector(s, r) == Some(&app)
    })?;
    let dst = &s.nodes.iter().find(|n| n.key == route.input.node)?.selector;
    Some(Index::new(g).unique(dst).ok()?.node.key)
}

pub fn replacement(
    s: &Session,
    g: &Graph,
    m: &patch::destination::Move,
    mut key: impl FnMut() -> Result<String>,
) -> Result<Session> {
    let index = Index::new(g);
    let mut next = s.clone();
    let member = &m.members[0];
    let src = patch::endpoint(g, member.plan.legs[0].pair.0, true)?.0;
    let app = candidate(g, src)?;
    let target = session::resolve::declared(g, src)?.ok_or("No application output")?;
    if index.unique(&target)?.node.key != member.previous
        || !matches!(app, session::Selector::Application { .. })
    {
        return Err("The application output changed".into());
    }
    let mut found = false;
    for (r, old) in next.routes.iter_mut().zip(&s.routes) {
        if old.replace
            && old.include_target.as_ref() == Some(&target)
            && plan::application_selector(s, old) == Some(&app)
        {
            if !m.reset {
                return Err(
                    "Restore the original output before choosing another primary destination"
                        .into(),
                );
            }
            r.replace = false;
            found = true;
        }
    }
    if m.reset {
        if !found {
            return Err("No saved replacement".into());
        }
        return Ok(next);
    }
    next.schema = next.schema.max(7);
    for leg in &member.plan.legs {
        let output = endpoint(&mut next, g, &index, leg.pair.0, true, &mut key)?;
        let input = endpoint(&mut next, g, &index, leg.pair.1, false, &mut key)?;
        if let Some(r) = next
            .routes
            .iter_mut()
            .find(|r| r.output == output && r.input == input)
        {
            if r.paused.is_some() || r.include_target.as_ref().is_some_and(|t| t != &target) {
                return Err("Review the existing saved connection first".into());
            }
            r.include_target = Some(target.clone());
            r.replace = true;
        } else {
            next.routes.push(Route {
                output,
                input,
                key: key()?,
                include_target: Some(target.clone()),
                replace: true,
                paused: None,
            });
        }
    }
    next.validate()?;
    Ok(next)
}
