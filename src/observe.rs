use crate::model::{Direction, Facts, HardwareId, Inventory, Media, Record, Token};
use pipewire as pw;
use pw::{
    device::Device,
    link::{Link, LinkChangeMask, LinkState},
    node::{Node, NodeChangeMask, NodeState},
    port::Port,
    proxy::{Listener, ProxyT},
    registry::{GlobalObject, Registry},
    spa::utils::dict::DictRef,
    types::ObjectType,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    io::{self, Write},
    os::unix::net::UnixStream,
    path::Path,
    rc::Rc,
    time::{Duration, Instant},
};

type Shared = Rc<RefCell<Inventory>>;

// Drop the hook before its proxy. Both stay on the dispatch thread.
struct Binding {
    local: u32,
    _listener: Box<dyn Listener>,
    _proxy: Rc<dyn std::any::Any>,
}

// Registry removal can precede the server's reply to our bind. Keep only
// local proxy/global pairs retired on this connection, through the first
// sync sent after removal. A subsequent allocation supersedes the pair.
#[derive(Default)]
struct RetiredBinds(HashMap<u32, RetiredBind>);

struct RetiredBind {
    global: u32,
    missing: bool,
    until: Option<i32>,
}

impl RetiredBinds {
    fn retire(&mut self, local: u32, global: u32) {
        self.0.insert(
            local,
            RetiredBind {
                global,
                missing: false,
                until: None,
            },
        );
    }
    fn sync(&mut self, seq: i32) {
        for bind in self.0.values_mut() {
            bind.until.get_or_insert(seq);
        }
    }
    fn done(&mut self, seq: i32) {
        self.0.retain(|_, bind| bind.until != Some(seq));
    }
    fn consume(&mut self, local: u32, code: i32, msg: &str) -> bool {
        if code != -2 {
            return false;
        }
        if local == pw::core::PW_ID_CORE {
            // Dropping the removed proxy also queued PW_CORE_METHOD_DESTROY
            // (7). Accept exactly its matching failed cleanup, once.
            let Some(id) = msg
                .strip_prefix("unknown resource ")
                .and_then(|s| s.strip_suffix(" op:7"))
                .and_then(|s| s.parse::<u32>().ok())
            else {
                return false;
            };
            if self.0.get(&id).is_some_and(|b| b.missing) {
                self.0.remove(&id);
                return true;
            }
            return false;
        }
        if let Some(bind) = self.0.get_mut(&local)
            && !bind.missing
            && msg == format!("no global {}", bind.global)
        {
            bind.missing = true;
            return true;
        }
        false
    }
}

struct Properties<'a>(Option<&'a DictRef>);

impl Properties<'_> {
    fn string(&self, key: &str) -> Option<String> {
        self.0?.get(key).map(str::to_owned)
    }
    fn hardware(&self) -> Option<HardwareId> {
        if let Some(serial) = self
            .string("device.serial")
            .filter(|s| !s.trim().is_empty())
        {
            return Some(HardwareId::Serial(serial));
        }
        let p = self.0?;
        if p.get("device.bus") != Some("pci") || p.get("media.class") != Some("Audio/Device") {
            return None;
        }
        let id = HardwareId::Pci {
            path: self.string("device.bus-path")?.to_ascii_lowercase(),
            vendor: self.string("device.vendor.id")?.to_ascii_lowercase(),
            product: self.string("device.product.id")?.to_ascii_lowercase(),
            name: self.string("device.name")?,
        };
        id.valid().then_some(id)
    }

    fn number<T: std::str::FromStr>(&self, key: &str) -> Option<T> {
        parse(key, self.0?.get(key)?)
    }
    fn flag(&self, key: &str) -> Option<bool> {
        match self.0?.get(key)? {
            "1" => Some(true),
            "0" => Some(false),
            s => parse(key, s),
        }
    }
}

fn parse<T: std::str::FromStr>(key: &str, value: &str) -> Option<T> {
    value
        .parse()
        .map_err(|_| eprintln!("invalid {key} value {value:?}, treating as unknown"))
        .ok()
}

// Preserve the existing application namespace across node and client evidence.
fn identity(p: &Properties<'_>) -> Option<String> {
    p.string("application.id")
        .filter(|id| !id.trim().is_empty())
        .map(|id| {
            if id.starts_with("process:") || id.starts_with("id:") {
                format!("id:{id}")
            } else {
                id
            }
        })
        .or_else(|| {
            let binary = p.string("application.process.binary")?;
            let name = p.string("application.name")?;
            if binary.trim().is_empty() || name.trim().is_empty() {
                return None;
            }
            Some(format!("process:{}:{binary}:{name}", binary.len()))
        })
}

fn node_update(
    old: Option<&Facts>,
    p: Properties<'_>,
    mask: NodeChangeMask,
    state_change: Option<NodeState<'_>>,
) -> Facts {
    let mut next = old.cloned().unwrap_or(Facts::Node {
        name: None,
        description: None,
        class: None,
        device: None,
        profile: None,
        application: None,
        client: None,
        target: None,
        stream: None,
        state: None,
        error: None,
    });
    if let Facts::Node {
        name,
        description,
        class,
        device,
        profile,
        application,
        client,
        target,
        stream,
        state,
        error,
    } = &mut next
    {
        if mask.contains(NodeChangeMask::PROPS) {
            *name = p.string("node.name");
            *description = p.string("node.description");
            *class = p.string("media.class");
            *device = p.number("device.id");
            *profile = p.string("device.profile.name");
            *application = identity(&p);
            *client = p.number("client.id");
            *target = ["target.object", "node.target"]
                .into_iter()
                .filter_map(|k| p.string(k))
                .find(|t| !matches!(t.trim(), "" | "-1" | "4294967295"));
            *stream = p.string("media.name");
        }
        if let Some(new_state) = state_change {
            *error = None;
            *state = Some(
                match new_state {
                    NodeState::Error(s) => {
                        *error = Some(s.into());
                        "error"
                    }
                    NodeState::Creating => "creating",
                    NodeState::Suspended => "suspended",
                    NodeState::Idle => "idle",
                    NodeState::Running => "running",
                }
                .into(),
            );
        }
    }
    next
}

#[cfg(feature = "service")]
fn playback(p: &Properties<'_>) -> crate::patch::destination::Stream {
    let key = if p.string("media.role").as_deref() == Some("Notification") {
        Some("media.role:Notification".into())
    } else {
        [
            "application.id",
            "application.name",
            "media.name",
            "node.name",
        ]
        .into_iter()
        .find_map(|k| p.string(k).map(|s| format!("{k}:{s}")))
    };
    crate::patch::destination::Stream {
        scope: key.map(|key| format!("Output/Audio:{key}")),
        object: p.string("target.object"),
        legacy: p.string("node.target"),
        fixed: p.flag("node.dont-reconnect") == Some(true)
            && p.flag("node.exclusive") != Some(true),
        blocked: ["node.dont-move", "node.dont-reconnect", "node.exclusive"]
            .into_iter()
            .any(|k| p.flag(k) == Some(true))
            || p.flag("state.restore-target") == Some(false),
    }
}

#[cfg(feature = "service")]
fn update_playback(inv: &mut Inventory, id: u32, props: Option<&DictRef>) {
    if let Some(props) = props
        && props.get("media.class") == Some("Stream/Output/Audio")
    {
        let stream = playback(&Properties(Some(props)));
        if inv.policy.streams.get(&id) != Some(&stream) {
            inv.policy.streams.insert(id, stream);
            inv.dirty = true;
        }
    } else {
        inv.dirty |= inv.policy.streams.remove(&id).is_some();
    }
}

fn bind(
    registry: &Registry,
    obj: &GlobalObject<&DictRef>,
    model: Shared,
    token: Token,
    #[cfg(feature = "service")] volumes: Option<crate::patch::volume::Shared>,
) -> Result<Binding, pw::Error> {
    let permissions = obj.permissions.bits();
    let id = token.id;
    #[cfg(feature = "service")]
    if obj.type_ == ObjectType::Link
        && let Some(client) = Properties(obj.props).number("client.id")
    {
        model.borrow_mut().policy.link_clients.insert(id, client);
    }
    // Info events carry complete property dictionaries when properties change.
    // State-only notifications must retain the previous dictionary and vice versa.
    macro_rules! listen {
        ($ty:ty, |$info:ident, $p:ident, $old:ident| $facts:expr $(, $node_props:expr,$access:ident)?) => {{
            let proxy: Rc<$ty> = Rc::new(registry.bind(obj)?);
            let builder = proxy.add_listener_local();
            $(
            #[cfg(feature = "service")]
            let $access = volumes.filter(|_| {
                permissions & 0o100 != 0 && matches!(
                    obj.props.and_then(|p| p.get("media.class")),
                    Some("Audio/Sink" | "Audio/Source" | "Audio/Source/Virtual"
                        | "Audio/Sink/Virtual" | "Stream/Output/Audio" | "Stream/Input/Audio")
                )
            });
            #[cfg(feature = "service")]
            let writable = Rc::new(Cell::new(false));
            #[cfg(feature = "service")]
            let null_channels = Rc::new(Cell::new(None));
            #[cfg(feature = "service")]
            let node = $access.as_ref().map(|_| Rc::downgrade(&proxy));
            #[cfg(feature = "service")]
            let builder = if let Some(bank) = $access {
                let writable = writable.clone();
                let null_channels = null_channels.clone();
                let current = model.clone();
                builder.param(move |_, param, _, _, pod| {
                    // Only the first result is requested. Its index is an opaque cursor.
                    if param == pw::spa::param::ParamType::Props
                        && current.borrow().current(token)
                    {
                        let mut levels = bank.lock().unwrap();
                        if let Some(pod) = pod {
                            levels.observe(token, pod, writable.get(), null_channels.get());
                        } else {
                            levels.remove(token.id);
                        }
                    }
                })
            } else {
                builder
            };
            )?
            let listener = builder
                .info(move |$info| {
                    let mut inv = model.borrow_mut();
                    $(
                    #[cfg(feature = "service")]
                    if let Some(node) = node.as_ref().and_then(std::rc::Weak::upgrade)
                        && inv.current(token)
                        && $info.change_mask().contains(NodeChangeMask::PARAMS)
                        && let Some(param) = $info.params().iter()
                        .find(|p| p.id() == pw::spa::param::ParamType::Props)
                    {
                        writable.set(permissions & 0o300 == 0o300
                            && param.flags().contains(pw::spa::param::ParamInfoFlags::WRITE));
                        // Stream subscription updates can use a different index
                        // (Chromium reports 31). Read just the primary Props on
                        // parameter changes, including those from other clients.
                        if param.flags().contains(pw::spa::param::ParamInfoFlags::READ) {
                            node.enum_params(0, Some(pw::spa::param::ParamType::Props), 0, 1);
                        }
                    }
                    #[cfg(feature = "service")]
                    if $node_props && inv.current(token) {
                        if let Some(props) = $info.props() {
                            let virtual_audio = props.get("factory.name") == Some("support.null-audio-sink")
                                && matches!(props.get("media.class"), Some("Audio/Sink" | "Audio/Sink/Virtual" | "Audio/Source/Virtual" | "Audio/Source"));
                            null_channels.set(virtual_audio.then(|| Properties(Some(props)).flag("monitor.channel-volumes").unwrap_or(false)));
                        }
                        update_playback(&mut inv, id, $info.props());
                    }
                    )?
                    inv.update(token, |prior| {
                        let $p = Properties($info.props());
                        let $old = prior.map(|r| &r.facts);
                        let serial = $p
                            .number("object.serial")
                            .or_else(|| prior.and_then(|r| r.serial));
                        Record {
                            id,
                            serial,
                            permissions,
                            facts: $facts,
                        }
                    });
                })
                .register();
            Ok(Binding {
                local: proxy.upcast_ref().id(),
                _listener: Box::new(listener),
                _proxy: proxy,
            })
        }};
    }
    match obj.type_ {
        ObjectType::Device => listen!(Device, |info, p, old| {
            if let Some(previous) = old.filter(|_| {
                !info
                    .change_mask()
                    .contains(pw::device::DeviceChangeMask::PROPS)
            }) {
                previous.clone()
            } else {
                Facts::Device {
                    hardware: p.hardware(),
                    name: p.string("device.name"),
                    description: p.string("device.description"),
                    class: p.string("media.class"),
                }
            }
        }),
        ObjectType::Port => listen!(Port, |info, p, old| {
            if let Some(previous) =
                old.filter(|_| !info.change_mask().contains(pw::port::PortChangeMask::PROPS))
            {
                previous.clone()
            } else {
                let format = p.string("format.dsp");
                Facts::Port {
                    node: p.number("node.id"),
                    local_id: p.number("port.id"),
                    name: p.string("port.name"),
                    direction: if info.direction() == pw::spa::utils::Direction::Input {
                        Direction::Input
                    } else {
                        Direction::Output
                    },
                    channel: p.string("audio.channel"),
                    media: format.as_deref().and_then(Media::from_format),
                    format,
                    physical: p.flag("port.physical"),
                    monitor: p.flag("port.monitor"),
                    alsa_card: p.number("api.alsa.card"),
                }
            }
        }),
        ObjectType::Node => listen!(
            Node,
            |info, p, old| {
                let mask = info.change_mask();
                node_update(
                    old,
                    p,
                    mask,
                    mask.contains(NodeChangeMask::STATE).then(|| info.state()),
                )
            },
            info.change_mask().contains(NodeChangeMask::PROPS),
            access
        ),
        ObjectType::Link => listen!(Link, |info, p, old| {
            if let Some(previous) =
                old.filter(|_| !info.change_mask().contains(LinkChangeMask::STATE))
            {
                previous.clone()
            } else {
                let mut error = None;
                let state = match info.state() {
                    LinkState::Error(s) => {
                        error = Some(s.into());
                        "error"
                    }
                    LinkState::Unlinked => "unlinked",
                    LinkState::Init => "init",
                    LinkState::Negotiating => "negotiating",
                    LinkState::Allocating => "allocating",
                    LinkState::Paused => "paused",
                    LinkState::Active => "active",
                };
                Facts::Link {
                    output_node: info.output_node_id(),
                    output_port: info.output_port_id(),
                    input_node: info.input_node_id(),
                    input_port: info.input_port_id(),
                    state: Some(state.into()),
                    error,
                }
            }
        }),
        _ => unreachable!("filtered by registry listener"),
    }
}

const DEADLINE: Duration = Duration::from_secs(4);

#[derive(Default)]
struct Health {
    failure: RefCell<Option<String>>,
}

impl Health {
    fn bind_failed(&self, interface: &str, id: u32, error: impl std::fmt::Display) {
        self.fail(format!("bind {interface} {id} failed: {error}"));
    }

    fn fail(&self, reason: String) {
        self.failure.borrow_mut().get_or_insert(reason);
    }
    fn check(&self, elapsed: Duration, waiting: &str) -> Result<(), String> {
        if let Some(e) = self.failure.take() {
            return Err(e);
        }
        if elapsed >= DEADLINE {
            return Err(format!("timeout waiting for {waiting}"));
        }
        Ok(())
    }
}

#[derive(serde::Serialize)]
struct Frame<'a> {
    schema: u32,
    generation: u64,
    sequence: u64,
    complete: bool,
    objects: Vec<&'a Record>,
}

type ResultBox = Result<(), Box<dyn std::error::Error>>;

pub trait Observer {
    #[cfg(feature = "service")]
    fn manager_pid(&self) -> Option<&std::sync::atomic::AtomicI32> {
        None
    }
    #[cfg(any(feature = "gui", feature = "service"))]
    fn patch(&self) -> Option<(&crate::feed::View, &crate::patch::Server)> {
        None
    }
    fn generation(&self) -> u64 {
        1
    }
    fn syncing(&mut self) {}
    fn incomplete(&mut self, _reason: &str) {}
    fn finished(&self) -> bool {
        false
    }
    fn ready(&self) -> bool {
        true
    }
    fn snapshot(&mut self, inventory: &Inventory, records: Vec<&Record>) -> ResultBox;
}

struct Cli {
    watch: Option<Duration>,
    until: Option<Instant>,
    sequence: u64,
}

impl Observer for Cli {
    fn finished(&self) -> bool {
        self.until.is_some_and(|end| Instant::now() >= end)
    }
    fn snapshot(&mut self, inventory: &Inventory, records: Vec<&Record>) -> ResultBox {
        let frame = Frame {
            schema: 1,
            generation: inventory.generation,
            sequence: self.sequence,
            complete: true,
            objects: records,
        };
        let line = serde_json::to_vec(&frame)?;
        let mut out = io::stdout().lock();
        out.write_all(&line)?;
        writeln!(out)?;
        out.flush()?;
        self.sequence += 1;
        self.until
            .get_or_insert_with(|| Instant::now() + self.watch.unwrap_or_default());
        Ok(())
    }
}

pub fn run(path: &Path, watch: Option<Duration>) -> ResultBox {
    observe(
        path,
        &mut Cli {
            watch,
            until: None,
            sequence: 0,
        },
    )
}

pub fn observe(path: &Path, sink: &mut impl Observer) -> ResultBox {
    let start = Instant::now();
    // A connected fd avoids libpipewire's environment overrides and remote fallback.
    let socket = UnixStream::connect(path)?;
    #[cfg(feature = "service")]
    if let Some(pid) = sink.manager_pid() {
        let peer = rustix::net::sockopt::socket_peercred(&socket)?;
        if peer.uid != rustix::process::geteuid() {
            return Err("Different PipeWire server uid".into());
        }
        pid.store(peer.pid.as_raw_pid(), std::sync::atomic::Ordering::Release);
    }
    socket.set_nonblocking(true)?;
    let main = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&main, None)?;
    let core = context.connect_fd_rc(socket.into(), None)?;
    sink.syncing();
    let registry = core.get_registry_rc()?;
    let model = Rc::new(RefCell::new(Inventory::new(sink.generation())));
    let health = Rc::new(Health::default());
    let done = Rc::new(Cell::new(None));
    #[cfg(any(feature = "gui", feature = "service"))]
    let errors: crate::patch::native::Errors = Default::default();
    #[cfg(any(feature = "gui", feature = "service"))]
    let mut worker = crate::patch::Worker::default();
    #[cfg(feature = "service")]
    let removal = Rc::new(Cell::new(None));
    #[cfg(feature = "service")]
    let rejection = Rc::new(RefCell::new(None));
    let retired = Rc::new(RefCell::new(RetiredBinds::default()));
    let sync = || {
        let seq = core.sync(0)?;
        retired.borrow_mut().sync(seq.raw());
        Ok::<_, pw::Error>(seq)
    };
    #[cfg(feature = "service")]
    let metadata_local = Rc::new(Cell::new(None));
    #[cfg(feature = "service")]
    let volumes = sink.patch().map(|(_, s)| s.volume.clone());
    let _core_listener = core
        .add_listener_local()
        .done({
            let done = done.clone();
            let retired = retired.clone();
            move |id, seq| {
                if id == pw::core::PW_ID_CORE {
                    retired.borrow_mut().done(seq.raw());
                    done.set(Some(seq))
                }
            }
        })
        .error({
            let health = health.clone();
            #[cfg(any(feature = "gui", feature = "service"))]
            let errors = errors.clone();
            #[cfg(feature = "service")]
            let (removal, rejection) = (removal.clone(), rejection.clone());
            let retired = retired.clone();
            #[cfg(feature = "service")]
            let metadata_local = metadata_local.clone();
            #[cfg(feature = "service")]
            let volumes = volumes.clone();
            move |id, _seq, code, msg| {
                #[cfg(feature = "service")]
                if matches!(code, -13 | -1 | -22 | -95)
                    && volumes
                        .as_ref()
                        .is_some_and(|b| b.lock().unwrap().refused(id))
                {
                    return;
                }
                #[cfg(feature = "service")]
                if metadata_local.get() == Some(id) && matches!(code, -2 | -13 | -1) {
                    // A refused move does not invalidate the registry. The
                    // handoff requires positive metadata and link evidence.
                    eprintln!("Desktop metadata request refused ({code}) · {msg}");
                    return;
                }
                // A request-local registry refusal is an edit failure. Other
                // errors still invalidate the observation connection.
                #[cfg(feature = "service")]
                if removal.get() == Some(_seq) && code != -32 {
                    *rejection.borrow_mut() =
                        Some(format!("External disconnect rejected ({code}) · {msg}"));
                    removal.set(None);
                    return;
                }
                #[cfg(any(feature = "gui", feature = "service"))]
                if crate::patch::native::error(&errors, id, msg) {
                    return;
                }
                if retired.borrow_mut().consume(id, code, msg) {
                    return;
                }
                health.fail(format!("PipeWire error on proxy {id} ({code}): {msg}"))
            }
        })
        .register();

    #[cfg(feature = "service")]
    let metadata = Rc::new(RefCell::new(
        None::<(u32, pw::metadata::MetadataListener, pw::metadata::Metadata)>,
    ));
    let bindings = Rc::new(RefCell::new(HashMap::new()));
    #[cfg(feature = "service")]
    let clients = sink.patch().is_some();
    #[cfg(not(feature = "service"))]
    let clients = false;
    let _registry_listener = registry
        .add_listener_local()
        .global({
            let registry = registry.downgrade();
            let model = model.clone();
            let health = health.clone();
            let bindings = bindings.clone();
            let retired = retired.clone();
            #[cfg(feature = "service")]
            let metadata = metadata.clone();
            #[cfg(feature = "service")]
            let metadata_local = metadata_local.clone();
            #[cfg(feature = "service")]
            let volumes = volumes.clone();
            move |obj| {
                #[cfg(feature = "service")]
                if clients
                    && obj.type_ == ObjectType::Metadata
                    && obj.props.and_then(|p| p.get("metadata.name")) == Some("default")
                {
                    if metadata.borrow().is_some() || obj.permissions.bits() & 0o300 != 0o300 {
                        return;
                    }
                    let Some(registry) = registry.upgrade() else {
                        return;
                    };
                    let Ok(proxy) = registry.bind::<pw::metadata::Metadata, _>(obj) else {
                        return;
                    };
                    let id = obj.id;
                    let model = model.clone();
                    model.borrow_mut().policy.metadata = Some(id);
                    model.borrow_mut().policy.manager = Properties(obj.props).number("client.id");
                    model.borrow_mut().dirty = true;
                    let listener = proxy
                        .add_listener_local()
                        .property(move |subject, key, _, value| {
                            let mut inv = model.borrow_mut();
                            inv.dirty |= inv.policy.property(subject, key, value);
                            0
                        })
                        .register();
                    retired.borrow_mut().0.remove(&proxy.upcast_ref().id());
                    metadata_local.set(Some(proxy.upcast_ref().id()));
                    *metadata.borrow_mut() = Some((id, listener, proxy));
                    return;
                }
                if clients && obj.type_ == ObjectType::Client {
                    // Missing metadata leaves the stream temporary-only.
                    let Some(registry) = registry.upgrade() else {
                        return;
                    };
                    let Ok(proxy) = registry.bind::<pw::client::Client, _>(obj) else {
                        return;
                    };
                    let id = obj.id;
                    let model = model.clone();
                    let key = model.borrow_mut().announce_client(id);
                    let listener = proxy
                        .add_listener_local()
                        .info(move |info| {
                            if let Some(props) = info.props() {
                                model.borrow_mut().client_info(
                                    id,
                                    key,
                                    identity(&Properties(Some(props))),
                                );
                            }
                        })
                        .register();
                    retired.borrow_mut().0.remove(&proxy.upcast_ref().id());
                    bindings.borrow_mut().insert(
                        id,
                        Binding {
                            local: proxy.upcast_ref().id(),
                            _listener: Box::new(listener),
                            _proxy: Rc::new(proxy),
                        },
                    );
                    return;
                }
                if !matches!(
                    obj.type_,
                    ObjectType::Node | ObjectType::Port | ObjectType::Device | ObjectType::Link
                ) {
                    return;
                }
                let Some(registry) = registry.upgrade() else {
                    return;
                };
                let token = model.borrow_mut().announce(obj.id);
                match bind(
                    &registry,
                    obj,
                    model.clone(),
                    token,
                    #[cfg(feature = "service")]
                    volumes.clone(),
                ) {
                    Ok(binding) => {
                        retired.borrow_mut().0.remove(&binding.local);
                        bindings.borrow_mut().insert(obj.id, binding);
                    }
                    Err(e) => health.bind_failed(obj.type_.to_str(), obj.id, e),
                }
            }
        })
        .global_remove({
            let bindings = bindings.clone();
            let retired = retired.clone();
            let model = model.clone();
            #[cfg(feature = "service")]
            let metadata = metadata.clone();
            move |id| {
                #[cfg(feature = "service")]
                if metadata.borrow().as_ref().is_some_and(|m| m.0 == id) {
                    let (_, _listener, proxy) = metadata.borrow_mut().take().unwrap();
                    retired.borrow_mut().retire(proxy.upcast_ref().id(), id);
                    metadata_local.set(None);
                    drop(_listener);
                    let mut inv = model.borrow_mut();
                    inv.policy.metadata = None;
                    inv.policy.manager = None;
                    inv.policy.default_sink = None;
                    inv.policy.default_source = None;
                    inv.policy.targets.clear();
                    inv.dirty = true;
                }
                #[cfg(feature = "service")]
                if let Some(bank) = &volumes {
                    bank.lock().unwrap().remove(id)
                }
                model.borrow_mut().remove(id);
                if let Some(binding) = bindings.borrow_mut().remove(&id) {
                    retired.borrow_mut().retire(binding.local, id);
                }
            }
        })
        .register();

    let dispatch = || {
        main.loop_()
            .iterate(pw::loop_::Timeout::Finite(Duration::from_millis(25)));
    };
    // First barrier covers registry enumeration. The second covers binds issued
    // by enumeration callbacks. New arrivals remain pending until info arrives.
    for phase in ["registry sync", "bind sync"] {
        let seq = sync()?;
        while done.get() != Some(seq) {
            if sink.finished() {
                return Ok(());
            }
            dispatch();
            health.check(start.elapsed(), phase)?;
        }
    }

    let mut pending = Some(start);
    let mut probe = None;
    let mut last_probe = Instant::now();
    loop {
        health.check(Duration::ZERO, "server")?;
        // Silence is normal. Probe the connection, not the rate of graph changes.
        if let Some(seq) = probe {
            if done.get() == Some(seq) {
                probe = None;
            } else {
                health.check(last_probe.elapsed(), "server heartbeat")?;
            }
        } else if last_probe.elapsed() >= Duration::from_millis(500) {
            probe = Some(sync()?);
            last_probe = Instant::now();
        }

        // Classify related link and endpoint removals only after a round trip.
        // Never drain the event loop with an outstanding inventory borrow.
        #[cfg(feature = "service")]
        if sink.manager_pid().is_some() && model.borrow().dirty {
            // New globals can arrive while dispatching the barrier. Their
            // bind requests follow it. Cover outstanding new binds before
            // classifying the snapshot, under the same absolute deadline.
            let since = Instant::now();
            loop {
                let covered = model.borrow().bind_watermark();
                let seq = sync()?;
                while done.get() != Some(seq) {
                    dispatch();
                    health.check(since.elapsed(), "manager sync")?;
                }
                if !model.borrow().needs_bind_sync(covered) {
                    break;
                }
            }
            probe = None;
            last_probe = Instant::now();
        }
        let mut inventory = model.borrow_mut();
        if inventory.dirty {
            match inventory.snapshot() {
                Err(reason) => {
                    sink.incomplete(&reason);
                    let since = pending.get_or_insert_with(Instant::now);
                    health.check(since.elapsed(), &reason)?;
                }
                Ok(records) if sink.ready() => {
                    sink.snapshot(&inventory, records)?;
                    inventory.dirty = false;
                    pending = None;
                }
                Ok(_) => pending = None,
            }
        }
        if sink.finished() {
            inventory.snapshot()?;
            return Ok(());
        }
        #[cfg(any(feature = "gui", feature = "service"))]
        if let Some(reason) = rejection.borrow_mut().take() {
            worker.reject_removal(reason);
        }
        #[cfg(any(feature = "gui", feature = "service"))]
        if (!inventory.dirty || pending.is_some())
            && let Some((view, server)) = sink.patch()
            && worker.tick_registry(
                view,
                server,
                |pair, i| crate::patch::native::Handle::create(&core, &errors, pair, i),
                |id| {
                    if let pw::spa::utils::result::SpaSuccess::Async(seq) = registry
                        .destroy_global(id)
                        .into_result()
                        .map_err(|e| e.to_string())?
                    {
                        removal.set(Some(seq.raw()));
                    }
                    Ok(())
                },
            )
        {
            // Refresh from the reducer after a server round trip. No command replay.
            last_probe = Instant::now();
            probe = Some(sync()?);
            inventory.dirty = true;
        }
        #[cfg(feature = "service")]
        if let Some((view, server)) = sink.patch() {
            server.volume.lock().unwrap().dispatch(|token, pod| {
                if inventory.dirty
                    || !inventory.current(token)
                    || !matches!(view.phase, crate::feed::Phase::Live)
                {
                    return None;
                }
                let bindings = bindings.borrow();
                let binding = bindings.get(&token.id)?;
                binding._proxy.downcast_ref::<Node>()?.set_param(
                    pw::spa::param::ParamType::Props,
                    0,
                    pod,
                );
                Some(binding.local)
            });
        }
        #[cfg(feature = "service")]
        if let Some((view, server)) = sink.patch()
            && let Ok(write) = server.destinations.try_recv()
        {
            let valid = !inventory.dirty
                && view.revision == write.revision
                && view.generation == write.generation
                && matches!(view.phase, crate::feed::Phase::Live)
                && Instant::now() < write.until;
            let meta = metadata.borrow();
            let sent = if valid && let Some((_, _, proxy)) = meta.as_ref() {
                for id in write.subjects {
                    proxy.set_property(id, "target.object", Some("Spa:Id"), Some(&write.value));
                }
                true
            } else {
                false
            };
            let _ = write.sent.send(sent);
        }
        #[cfg(feature = "service")]
        if !worker.removing() {
            removal.set(None);
        }
        drop(inventory);
        dispatch();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pw::properties::properties;

    #[test]
    fn expired_or_unrelated_bind_errors_stay_fatal() {
        let mut retired = RetiredBinds::default();
        retired.retire(240, 229);
        retired.sync(5);
        retired.retire(241, 230);
        retired.sync(6);
        assert!(!retired.consume(0, -2, "no global 229"));
        assert!(!retired.consume(239, -2, "no global 229"));
        assert!(!retired.consume(240, -32, "no global 229"));
        assert!(!retired.consume(240, -2, "no global 230"));
        assert!(!retired.consume(240, -2, "other"));
        retired.done(5);
        assert!(!retired.consume(240, -2, "no global 229"));
        assert!(!retired.consume(0, -2, "unknown resource 241 op:7"));
        assert!(retired.consume(241, -2, "no global 230"));
        assert!(!retired.consume(0, -2, "unknown resource 240 op:7"));
        assert!(!retired.consume(0, -2, "unknown resource 241 op:6"));
        assert!(retired.consume(0, -2, "unknown resource 241 op:7"));
        assert!(!retired.consume(0, -2, "unknown resource 241 op:7"));
        assert!(!retired.consume(241, -2, "no global 230"));
    }

    #[test]
    fn pci_fallback_requires_complete_audio_device_properties_and_prefers_serial() {
        let mut p = properties! {
            "device.bus"=>"pci", "media.class"=>"Audio/Device",
            "device.bus-path"=>"pci-0000:01:00.1",
            "device.vendor.id"=>"0x10de", "device.name"=>"alsa_card.pci-0000_01_00.1"
        };
        assert_eq!(Properties(Some(p.dict())).hardware(), None);
        p.insert("device.product.id", "0x22bc");
        assert!(matches!(
            Properties(Some(p.dict())).hardware(),
            Some(HardwareId::Pci { .. })
        ));
        p.insert("device.bus-path", "pci-0000:01:00.8");
        assert_eq!(Properties(Some(p.dict())).hardware(), None);
        p.insert("device.bus-path", "pci-0000:01:00.1");
        p.insert("device.bus", "usb");
        assert_eq!(Properties(Some(p.dict())).hardware(), None);
        p.insert("device.bus", "pci");
        p.insert("device.serial", "stable");
        assert_eq!(
            Properties(Some(p.dict())).hardware(),
            Some(HardwareId::Serial("stable".into()))
        );
    }

    #[cfg(feature = "service")]
    #[test]
    fn desktop_scope_uses_node_properties_and_notification_exception() {
        let p = properties! {"application.name"=>"Game","media.name"=>"Track","application.process.binary"=>"wine"};
        assert_eq!(
            playback(&Properties(Some(p.dict()))).scope.as_deref(),
            Some("Output/Audio:application.name:Game")
        );
        let p = properties! {"media.role"=>"Notification","application.id"=>"org.app","node.dont-move"=>"true"};
        let d = playback(&Properties(Some(p.dict())));
        assert_eq!(
            d.scope.as_deref(),
            Some("Output/Audio:media.role:Notification")
        );
        assert!(d.blocked);
    }

    #[test]
    fn playback_target_and_identity_require_evidence() {
        let p = properties! {"application.name"=>"Viewer","client.id"=>"7","node.target"=>"32"};
        let read = |p| node_update(None, Properties(Some(p)), NodeChangeMask::PROPS, None);
        assert!(
            matches!(read(p.dict()),Facts::Node {target:Some(t), client:Some(7), application:None,..} if t=="32")
        );
        let p = properties! {"target.object"=>"chat", "node.target"=>"32", "application.id"=>"id:player"};
        assert!(
            matches!(read(p.dict()),Facts::Node {target:Some(t),application:Some(id),..} if t=="chat" && id=="id:id:player")
        );
        let p = properties! {"node.target"=>"-1","target.object"=>"4294967295"};
        assert!(matches!(read(p.dict()), Facts::Node { target: None, .. }));
    }

    #[test]
    fn state_and_property_changes_are_independent() {
        let props = properties! {"node.name"=>"mic", "device.id"=>"9"};
        let initial = node_update(
            None,
            Properties(Some(props.dict())),
            NodeChangeMask::PROPS,
            Some(NodeState::Idle),
        );
        let updated = node_update(
            Some(&initial),
            Properties(None),
            NodeChangeMask::STATE,
            Some(NodeState::Running),
        );
        assert!(
            matches!(&updated,Facts::Node{name:Some(n),device:Some(9),state:Some(s),..} if n=="mic" && s=="running")
        );
        let new = properties! {"node.name"=>"renamed"};
        let renamed = node_update(
            Some(&updated),
            Properties(Some(new.dict())),
            NodeChangeMask::PROPS,
            None,
        );
        assert!(
            matches!(&renamed,Facts::Node{name:Some(n),device:None,state:Some(s),..} if n=="renamed" && s=="running")
        );
    }

    #[test]
    fn malformed_optional_values_are_unknown() {
        let props = properties! {"device.id"=>"-4","port.monitor"=>"perhaps"};
        let p = Properties(Some(props.dict()));
        assert_eq!(p.number::<u32>("device.id"), None);
        assert_eq!(p.flag("port.monitor"), None);
    }

    #[test]
    fn denied_bind_fails_before_publication() {
        let health = Health::default();
        health.bind_failed("Node", 6, io::Error::from(io::ErrorKind::PermissionDenied));
        assert!(
            health
                .check(Duration::ZERO, "bind sync")
                .unwrap_err()
                .contains("permission denied")
        );
    }

    #[test]
    fn missing_sync_has_a_deadline() {
        let health = Health::default();
        assert!(health.check(Duration::ZERO, "registry sync").is_ok());
        assert!(
            health
                .check(DEADLINE, "registry sync")
                .unwrap_err()
                .contains("registry sync")
        );
    }
}
