//! One GUI-owned passive monitor per visible, selected desktop node.
//! No autoconnection, default target, saved route, audio file or output port.
use pipewire as pw;
use pw::{
    properties::properties,
    proxy::ProxyT,
    spa,
    stream::{StreamBox, StreamFlags},
    types::ObjectType,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    os::unix::net::UnixStream,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant},
};

#[derive(PartialEq, Debug)]
pub(super) struct Source {
    pub node: (u32, u64),
    pub ports: Vec<(u32, u64)>,
}
type Frame = Option<(Instant, Vec<f32>)>;
pub(super) struct Tap {
    pub source: Source,
    pub tid: Arc<std::sync::OnceLock<u32>>,
    pub frame: Arc<Mutex<Frame>>,
}
impl Tap {
    pub fn new(path: PathBuf, source: Source) -> Self {
        let frame = Arc::new(Mutex::new(None));
        let weak = Arc::downgrade(&frame);
        let node = source.node;
        let ports = source.ports.clone();
        let tid = Arc::new(std::sync::OnceLock::new());
        let thread_id = tid.clone();
        std::thread::spawn(move || {
            let _ = thread_id.set(rustix::thread::gettid().as_raw_nonzero().get() as u32);
            if let Err(e) = run(path, Source { node, ports }, weak) {
                eprintln!("Meter #{}: {e}", node.0);
            }
        });
        Self { source, frame, tid }
    }
}

fn accumulate(peaks: &mut [f32], bytes: &[u8]) {
    for samples in bytes.chunks_exact(4 * peaks.len()) {
        for (peak, word) in peaks.iter_mut().zip(samples.as_chunks::<4>().0) {
            let v = f32::from_le_bytes(*word);
            if v.is_finite() {
                *peak = peak.max(v.abs());
            }
        }
    }
}

#[derive(PartialEq)]
enum Object {
    Node(u64),
    Output { parent: u32, serial: u64 },
    Input { parent: u32, index: usize },
}

impl Source {
    fn matches(&self, objects: &HashMap<u32, Object>) -> bool {
        objects.get(&self.node.0) == Some(&Object::Node(self.node.1))
            && self.ports.iter().all(|&(id, serial)| {
                objects.get(&id)
                    == Some(&Object::Output {
                        parent: self.node.0,
                        serial,
                    })
            })
    }
}

fn run(
    path: PathBuf,
    source: Source,
    frame: Weak<Mutex<Frame>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let socket = UnixStream::connect(path)?;
    socket.set_nonblocking(true)?;
    let main = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&main, None)?;
    let core = context.connect_fd_rc(socket.into(), None)?;
    let failed = Rc::new(std::cell::Cell::new(false));
    let _core = core
        .add_listener_local()
        .error({
            let failed = failed.clone();
            move |_, _, _, _| failed.set(true)
        })
        .register();
    let registry = core.get_registry_rc()?;
    let objects = Rc::new(RefCell::new(HashMap::new()));
    let _reg = registry
        .add_listener_local()
        .global({
            let objects = objects.clone();
            move |o| {
                let Some(p) = o.props else { return };
                let Some(serial) = p.get("object.serial").and_then(|s| s.parse::<u64>().ok())
                else {
                    return;
                };
                let item = match o.type_ {
                    ObjectType::Node => Object::Node(serial),
                    ObjectType::Port => {
                        let Some(parent) = p.get("node.id").and_then(|s| s.parse().ok()) else {
                            return;
                        };
                        match p.get("port.direction") {
                            Some("out") => Object::Output { parent, serial },
                            Some("in") => {
                                let Some(index) = p.get("port.id").and_then(|s| s.parse().ok())
                                else {
                                    return;
                                };
                                Object::Input { parent, index }
                            }
                            _ => return,
                        }
                    }
                    _ => return,
                };
                objects.borrow_mut().insert(o.id, item);
            }
        })
        .global_remove({
            let objects = objects.clone();
            move |id| {
                objects.borrow_mut().remove(&id);
            }
        })
        .register();
    let n = source.ports.len();
    // WirePlumber can reconfigure Stream/Input/Audio adapters after we link
    // their stereo ports. A Filter owns its port configuration throughout.
    let stream = StreamBox::new(
        &core,
        "Shoal meter",
        properties! {
            "node.name"=>crate::graph::Graph::METER_NAME,
            "media.class"=>crate::graph::Graph::METER_CLASS,
            "media.role"=>"DSP",
            "node.autoconnect"=>"false",
            "node.passive"=>"true",
            "node.dont-move"=>"true",
            "node.dont-reconnect"=>"true",
            "node.dont-fallback"=>"true",
            "stream.dont-remix"=>"true",
            "stream.restore-props"=>"false",
            "adapter.auto-port-config"=>"{ mode = dsp monitor = false position = preserve }"
        },
    )?;
    let mut peaks = vec![0f32; n];
    let mut start = Instant::now();
    let weak = frame.clone();
    let _listener = stream
        .add_local_listener::<()>()
        .process(move |s, _| {
            let Some(mut b) = s.dequeue_buffer() else {
                return;
            };
            let Some(d) = b.datas_mut().first_mut() else {
                return;
            };
            let offset = d.chunk().offset() as usize;
            let size = d.chunk().size() as usize;
            let Some(bytes) = d.data().and_then(|a| a.get(offset..offset + size)) else {
                return;
            };
            accumulate(&mut peaks, bytes);
            if start.elapsed() >= Duration::from_millis(80) {
                if let Some(slot) = weak.upgrade() {
                    *slot.lock().unwrap() = Some((Instant::now(), peaks.clone()));
                }
                peaks.fill(0.);
                start = Instant::now();
            }
        })
        .register()?;
    let mut format = spa::param::audio::AudioInfoRaw::new();
    format.set_format(spa::param::audio::AudioFormat::F32LE);
    format.set_channels(n as u32);
    let mut pos = [0; 64];
    for (i, p) in pos[..n].iter_mut().enumerate() {
        *p = match n {
            1 => spa::sys::SPA_AUDIO_CHANNEL_MONO,
            2 => spa::sys::SPA_AUDIO_CHANNEL_FL + i as u32,
            _ => spa::sys::SPA_AUDIO_CHANNEL_AUX0 + i as u32,
        };
    }
    format.set_position(pos);
    let obj = spa::pod::Object {
        type_: spa::utils::SpaTypes::ObjectParamFormat.as_raw(),
        id: spa::param::ParamType::EnumFormat.as_raw(),
        properties: format.into(),
    };
    let bytes = spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(obj),
    )
    .map_err(|_| "monitor format")?
    .0
    .into_inner();
    stream.connect(
        spa::utils::Direction::Input,
        None,
        StreamFlags::MAP_BUFFERS | StreamFlags::DONT_RECONNECT,
        &mut [spa::pod::Pod::from_bytes(&bytes).ok_or("invalid format")?],
    )?;
    let mut links = Vec::new();
    let since = Instant::now();
    while frame.strong_count() > 0 {
        main.loop_()
            .iterate(pw::loop_::Timeout::Finite(Duration::from_millis(50)));
        let objects = objects.borrow();
        if failed.get()
            || frame.strong_count() == 0
            || matches!(
                stream.state(),
                pw::stream::StreamState::Error(_) | pw::stream::StreamState::Unconnected
            )
        {
            break;
        }
        let valid = source.matches(&objects);
        if !links.is_empty() {
            if !valid {
                break;
            }
            continue;
        }
        if since.elapsed() > Duration::from_secs(3) {
            return Err("monitor ports unavailable".into());
        }
        let dest = stream.node_id();
        if !valid || dest == u32::MAX {
            continue;
        }
        let mut inputs = vec![None; n];
        for (&id, info) in objects.iter() {
            if let Object::Input { parent, index: i } = info
                && *parent == dest
                && *i < n
            {
                inputs[*i] = Some(id);
            }
        }
        if inputs.iter().any(Option::is_none) {
            continue;
        }
        for ((out, _), input) in source.ports.iter().zip(inputs) {
            let link: pw::link::Link = core.create_object(
                "link-factory",
                &properties! {
                    "link.output.node"=>source.node.0.to_string(),
                    "link.output.port"=>out.to_string(),
                    "link.input.node"=>dest.to_string(),
                    "link.input.port"=>input.unwrap().to_string(),
                    "link.passive"=>"true",
                    "object.linger"=>"false"
                },
            )?;
            // A live proxy alone does not prove that the link still exists.
            let lost = failed.clone();
            let listener = link
                .upcast_ref()
                .add_listener_local()
                .removed(move || lost.set(true))
                .register();
            links.push((listener, link));
        }
    }
    Ok(())
}

#[test]
fn peaks_keep_channels_overload_and_ignore_incomplete_frames() {
    let mut peaks = [0.; 2];
    let buf = [-0.25f32, 1.25, 0.1, f32::NAN, 3.].map(f32::to_le_bytes);
    accumulate(&mut peaks, buf.as_flattened());
    assert_eq!(peaks, [0.25, 1.25]);
}

#[test]
fn never_follow_reused_port_ids() {
    let s = Source {
        node: (10, 100),
        ports: vec![(12, 120)],
    };
    let mut objects = HashMap::from([
        (10, Object::Node(100)),
        (
            12,
            Object::Output {
                parent: 10,
                serial: 120,
            },
        ),
    ]);
    assert!(s.matches(&objects));
    objects.insert(
        12,
        Object::Output {
            parent: 10,
            serial: 121,
        },
    );
    assert!(!s.matches(&objects));
    objects.insert(
        12,
        Object::Output {
            parent: 11,
            serial: 120,
        },
    );
    assert!(!s.matches(&objects));
}
