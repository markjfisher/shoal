//! One short-lived client per change, always on the supervisor's verified socket.
//! The registry used to check identity is also the one used for removal.
use super::*;
use pipewire as pw;
use pw::{node::Node, properties::properties, proxy::ProxyT, types::ObjectType};
use std::{
    cell::{Cell, RefCell},
    os::unix::net::UnixStream,
    rc::Rc,
};

#[derive(Default)]
pub(super) struct Observed {
    pub owned: HashMap<String, u64>,
    pub issues: Vec<String>,
}
#[derive(Default)]
struct Live {
    name: String,
    serial: Option<u64>,
    marker: Option<String>,
    class: String,
    adapter: bool,
    suspended: bool,
}
impl Live {
    fn matches(&self, d: &Device) -> bool {
        self.name == d.name
            && self.class == d.class
            && self.adapter
            && self.marker.as_ref() == Some(&d.uuid)
            && self.serial.is_some()
    }
}

fn properties_for(d: &Device) -> pw::properties::PropertiesBox {
    let mut props = properties! {
        "factory.name"=>"support.null-audio-sink",
        "node.name"=>d.name.as_str(),
        "node.description"=>d.label.as_str(),
        "media.class"=>d.class.as_str(),
        "audio.position"=>"[ FL FR ]",
        "object.linger"=>"true",
        "shoal.virtual.uuid"=>d.uuid.as_str(),
    };
    if !d.imported {
        props.insert("priority.session", "-1");
    }
    for (key, value) in [
        ("monitor.channel-volumes", d.channel_volumes),
        ("monitor.passthrough", d.passthrough),
    ] {
        if let Some(value) = value {
            props.insert(key, value.to_string());
        }
    }
    props
}

pub(super) fn apply(socket: UnixStream, devices: &[Device], action: &Action) -> Result<Observed> {
    run(socket, devices, action).map_err(|e| e.to_string())
}
fn run(
    socket: UnixStream,
    devices: &[Device],
    action: &Action,
) -> std::result::Result<Observed, Box<dyn std::error::Error>> {
    socket.set_nonblocking(true)?;
    let main = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&main, None)?;
    let core = context.connect_fd_rc(socket.into(), None)?;
    let registry = core.get_registry_rc()?;
    let done = Rc::new(Cell::new(None));
    let cookie = Rc::new(Cell::new(None));
    let errors = Rc::new(RefCell::new(Vec::new()));
    let _events = core
        .add_listener_local()
        .info({
            let cookie = cookie.clone();
            move |i| cookie.set(Some(i.cookie()))
        })
        .done({
            let done = done.clone();
            move |id, seq| {
                if id == pw::core::PW_ID_CORE {
                    done.set(Some(seq))
                }
            }
        })
        .error({
            let errors = errors.clone();
            move |_, _, code, msg| {
                errors
                    .borrow_mut()
                    .push(format!("PipeWire ({code}) · {msg}"))
            }
        })
        .register();
    let sync = || -> std::result::Result<(), Box<dyn std::error::Error>> {
        let seq = core.sync(0)?;
        let deadline = Instant::now() + Duration::from_secs(2);
        while done.get() != Some(seq) {
            if Instant::now() > deadline {
                return Err("PipeWire timed out · check devices before retrying".into());
            }
            main.loop_()
                .iterate(pw::loop_::Timeout::Finite(Duration::from_millis(20)));
        }
        Ok(())
    };
    let live = Rc::new(RefCell::new(HashMap::new()));
    let links = Rc::new(RefCell::new(HashMap::new()));
    let bindings = Rc::new(RefCell::new(HashMap::new()));
    let names = devices
        .iter()
        .map(|d| d.name.clone())
        .collect::<HashSet<_>>();
    let _globals = registry
        .add_listener_local()
        .global({
            let registry = registry.downgrade();
            let live = live.clone();
            let bindings = bindings.clone();
            let links = links.clone();
            let track_links = !action.remove.is_empty();
            move |obj| {
                if track_links && obj.type_ == ObjectType::Link {
                    let endpoints = obj.props.and_then(|p| {
                        Some((
                            p.get("link.output.node")?.parse::<u32>().ok()?,
                            p.get("link.input.node")?.parse::<u32>().ok()?,
                        ))
                    });
                    links.borrow_mut().insert(obj.id, endpoints);
                }
                if obj.type_ != ObjectType::Node {
                    return;
                }
                let Some(name) = obj
                    .props
                    .and_then(|p| p.get("node.name"))
                    .filter(|n| names.contains(*n))
                else {
                    return;
                };
                let id = obj.id;
                live.borrow_mut().insert(
                    id,
                    Live {
                        name: name.to_string(),
                        ..Default::default()
                    },
                );
                let Some(registry) = registry.upgrade() else {
                    return;
                };
                let Ok(node) = registry.bind::<Node, _>(obj) else {
                    return;
                };
                let live = live.clone();
                let listener = node
                    .add_listener_local()
                    .info(move |info| {
                        if info.change_mask().contains(pw::node::NodeChangeMask::STATE)
                            && let Some(n) = live.borrow_mut().get_mut(&id)
                        {
                            n.suspended = matches!(info.state(), pw::node::NodeState::Suspended);
                        }
                        if info.change_mask().contains(pw::node::NodeChangeMask::PROPS)
                            && let Some(p) = info.props()
                            && let Some(n) = live.borrow_mut().get_mut(&id)
                        {
                            n.serial = p.get("object.serial").and_then(|s| s.parse().ok());
                            n.marker = p.get("shoal.virtual.uuid").map(str::to_string);
                            n.class = p.get("media.class").unwrap_or_default().to_owned();
                            n.adapter = p.get("factory.name") == Some("support.null-audio-sink")
                                && p.get("object.linger") == Some("true")
                                && p.get("node.name") == Some(&n.name);
                        }
                    })
                    .register();
                bindings.borrow_mut().insert(id, (listener, node));
            }
        })
        .global_remove({
            let live = live.clone();
            let links = links.clone();
            move |id| {
                links.borrow_mut().remove(&id);
                live.borrow_mut().remove(&id);
            }
        })
        .register();
    sync()?;
    sync()?;
    // A copied node property is insufficient. Keep the serial of each
    // positively bound creation for this PipeWire instance across upgrades.
    let cookie = cookie.get().ok_or("Missing PipeWire server identity")?;
    let path = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or("Missing runtime")?)
        .join("shoal/virtual-ownership.json");
    let exists = path.try_exists()?;
    let mut receipts: HashMap<String, u64> = HashMap::new();
    if exists {
        let (server, stored): (u32, HashMap<String, u64>) =
            serde_json::from_slice(&store::read(&path)?)?;
        if server == cookie {
            receipts = stored;
        }
    }
    let previous = receipts.clone();
    receipts.retain(|uuid, _| devices.iter().any(|d| d.uuid == *uuid));
    let mut proxies = Vec::new();
    let mut removals = HashMap::new();
    let mut result = Observed::default();
    {
        let nodes = live.borrow();
        for d in devices {
            let matched: Vec<_> = nodes.iter().filter(|(_, n)| n.name == d.name).collect();
            if let Some(expected) = action.remove.get(&d.uuid) {
                if let [(id, node)] = matched.as_slice()
                    && node.matches(d)
                    && receipts.get(&d.uuid) == Some(expected)
                    && node.serial == Some(*expected)
                {
                    removals.insert(**id, (d, *expected));
                } else if !matched.is_empty() {
                    return Err(format!(
                        "{} changed · no permission to remove the replacement",
                        d.name
                    )
                    .into());
                }
            } else if d.enabled && action.create.contains(&d.uuid) && matched.is_empty() {
                let node: Node = core.create_object("adapter", &properties_for(d))?;
                let bound = Rc::new(Cell::new(None));
                let hook = node
                    .upcast_ref()
                    .add_listener_local()
                    .bound({
                        let bound = bound.clone();
                        move |id| bound.set(Some(id))
                    })
                    .register();
                proxies.push((d, bound, hook, node));
            }
        }
    }
    if !removals.is_empty() {
        // Detach both directions before retiring the adapter. Destroying a
        // connected sink can stop a client even when it has another output.
        let attached = || -> Result<Vec<u32>> {
            let mut ids = Vec::new();
            for (&id, endpoints) in links.borrow().iter() {
                let (from, to) = endpoints.ok_or("Cannot verify PipeWire link endpoints")?;
                if removals.contains_key(&from) || removals.contains_key(&to) {
                    ids.push(id);
                }
            }
            Ok(ids)
        };
        let ids = attached()?;
        if !ids.is_empty() {
            // WirePlumber defers link history updates in mpris-pause.lua.
            // Our own core sync (even plus Idle) cannot acknowledge that.
            // Wait for policy suspension only for sinks losing input links.
            let playback: HashSet<_> = links
                .borrow()
                .values()
                .flatten()
                .filter_map(|&(_, to)| {
                    removals
                        .get(&to)
                        .filter(|(d, _)| d.class == SINK)
                        .map(|_| to)
                })
                .collect();
            for id in ids {
                registry.destroy_global(id).into_result()?;
            }
            sync()?;
            let deadline = Instant::now() + Duration::from_secs(8);
            let waiting = || {
                playback
                    .iter()
                    .any(|id| live.borrow().get(id).is_some_and(|n| !n.suspended))
            };
            while waiting() {
                if !attached()?.is_empty() || !errors.borrow().is_empty() {
                    return Err("Removal stopped · check live connections before retrying".into());
                }
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(
                        "Playback device did not suspend · check connections and retry removal"
                            .into(),
                    );
                }
                main.loop_().iterate(pw::loop_::Timeout::Finite(remaining));
            }
            sync()?;
            if waiting() || !attached()?.is_empty() || !errors.borrow().is_empty() {
                return Err(
                    "Could not confirm disconnection · review live connections and retry".into(),
                );
            }
        }
        // A sync can dispatch node removals and ID reuse. Validate the
        // entire batch again before destroying any of its nodes.
        let nodes = live.borrow();
        for (id, (d, serial)) in &removals {
            if !nodes
                .get(id)
                .is_some_and(|n| n.matches(d) && n.serial == Some(*serial))
            {
                return Err(
                    format!("{} changed during disconnection · review devices", d.name).into(),
                );
            }
        }
        for id in removals.keys() {
            registry.destroy_global(*id).into_result()?;
        }
    }
    sync()?;
    sync()?;
    for (d, bound, _, _) in &proxies {
        if let Some(id) = bound.get()
            && let Some(n) = live.borrow().get(&id)
            && n.matches(d)
        {
            receipts.insert(d.uuid.clone(), n.serial.unwrap());
        }
    }
    for d in devices {
        let nodes = live.borrow();
        let matched = nodes
            .values()
            .filter(|n| n.name == d.name)
            .collect::<Vec<_>>();
        match matched.as_slice() {
            [n] if n.matches(d) && n.serial.as_ref() == receipts.get(&d.uuid) => {
                result.owned.insert(d.uuid.clone(), n.serial.unwrap());
                if action.remove.contains_key(&d.uuid) {
                    result
                        .issues
                        .push(format!("{} · removal not confirmed", d.name));
                }
            }
            [] if d.enabled => result
                .issues
                .push(format!("{} · absent, check permissions or retry", d.name)),
            [] => (),
            _ if d.enabled || action.remove.contains_key(&d.uuid) => result
                .issues
                .push(format!("{} · name in use or ownership unverified", d.name)),
            _ => (),
        }
    }
    if receipts != previous {
        store::save_devices(&path, &serde_json::to_vec(&(cookie, receipts))?, exists)?;
    }
    result.issues.extend(errors.take());
    Ok(result)
}
