//! One bounded request per same-user connection. Streaming readers receive
//! complete snapshots. A full output queue closes the subscription.
use super::*;
use std::sync::Mutex;
use std::{
    fs::{self, File, OpenOptions},
    hash::{DefaultHasher, Hash, Hasher},
    io::{BufRead, BufReader, Read, Write},
    os::unix::{
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
        net::{UnixListener, UnixStream},
    },
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
};

pub const CLIENTS: usize = 12;
pub const QUEUE: usize = 8;
pub const FRAME: usize = 4 * 1024 * 1024;
pub struct Reply {
    pub canvas: bool,
    pub queue: SyncSender<Arc<Vec<u8>>>,
    pub client: std::sync::Weak<()>,
}
pub struct Listener {
    listener: UnixListener,
    path: PathBuf,
    _lock: File,
    live: Arc<()>,
    enqueue: SyncSender<(Message, Reply)>,
    pub requests: Receiver<(Message, Reply)>,
    pub peak: usize,
    pub load: Arc<Mutex<(usize, usize)>>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    pub version: u32,
    pub remote: PathBuf,
    pub session: String,
    pub op: String,
    pub argument: Option<String>,
    pub expect: Option<String>,
    pub release: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub edit: bool,
}

fn path(remote: &Path) -> Result<PathBuf> {
    let root = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or("Missing XDG_RUNTIME_DIR")?);
    if !root.is_absolute() {
        return Err("Expected an absolute runtime directory".into());
    }
    let mut hash = DefaultHasher::new();
    remote.hash(&mut hash);
    Ok(root
        .join("shoal")
        .join(format!("{:016x}.sock", hash.finish())))
}
fn peer(stream: &UnixStream) -> Result<()> {
    let u = rustix::net::sockopt::socket_peercred(stream).map_err(|e| e.to_string())?;
    verify_uid(u.uid.as_raw(), rustix::process::geteuid().as_raw())
}
fn verify_uid(peer: u32, own: u32) -> Result<()> {
    if peer != own {
        return Err("Peer uid mismatch".into());
    }
    Ok(())
}
pub(crate) fn read(reader: &mut impl BufRead) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    reader
        .take(FRAME as u64 + 1)
        .read_until(b'\n', &mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.is_empty() {
        return Err("Connection closed".into());
    }
    if bytes.len() > FRAME || bytes.last() != Some(&b'\n') {
        return Err("Oversize or incomplete frame".into());
    }
    Ok(bytes)
}
pub fn frame(value: &Value) -> Arc<Vec<u8>> {
    let mut bytes = serde_json::to_vec(value).unwrap();
    if bytes.len() >= FRAME {
        bytes = serde_json::to_vec(&error(2, "Snapshot exceeds IPC frame limit")).unwrap();
    }
    bytes.push(b'\n');
    Arc::new(bytes)
}
// A removed processor can return via undo with its entire preset bank.
// One bounded graph upload at a time, on one socket, with one queue entry.
// Keep normal requests single-frame and reuse the ordinary ticket checks.
const GRAPH_CHUNK: usize = FRAME / 3;
const GRAPH_UPLOAD: &str = "rack-plugin-parts";
static UPLOAD: Mutex<()> = Mutex::new(());

fn receive_graph(reader: &mut impl BufRead, msg: &mut Message) -> Result<()> {
    let n = msg
        .argument
        .as_deref()
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|n| (GRAPH_CHUNK..=session::BYTES).contains(n))
        .ok_or("Invalid graph upload size")?;
    if !msg.edit || msg.expect.is_none() || msg.release {
        return Err("Missing graph edit authority".into());
    }
    let mut data = String::with_capacity(n);
    while data.len() < n {
        let chunk: String = serde_json::from_slice(&read(reader)?).map_err(|e| e.to_string())?;
        let expected = (n - data.len()).min(GRAPH_CHUNK);
        if chunk.len() > expected
            || (chunk.len() != expected && (expected != GRAPH_CHUNK || chunk.len() + 3 < expected))
        {
            return Err("Invalid graph upload chunk".into());
        }
        data.push_str(&chunk);
    }
    if !data.starts_with(r#"{"modular_refs":"#) {
        return Err("Expected modular graph edit".into());
    }
    msg.argument = Some(data);
    msg.op = "rack-plugin".into();
    Ok(())
}

fn send_graph(writer: &mut impl Write, msg: &Message, arg: &str) -> Result<()> {
    if arg.len() > session::BYTES {
        return Err("Graph edit exceeds document budget".into());
    }
    let header = Message {
        op: GRAPH_UPLOAD.into(),
        argument: Some(arg.len().to_string()),
        version: msg.version,
        remote: msg.remote.clone(),
        session: msg.session.clone(),
        expect: msg.expect.clone(),
        edit: msg.edit,
        release: msg.release,
    };
    let mut line = |mut bytes: Vec<u8>| {
        if bytes.len() >= FRAME {
            return Err("Graph upload frame too large".to_string());
        }
        bytes.push(b'\n');
        writer.write_all(&bytes).map_err(|e| e.to_string())
    };
    line(serde_json::to_vec(&header).map_err(|e| e.to_string())?)?;
    let mut rest = arg;
    while !rest.is_empty() {
        let (chunk, next) = rest.split_at(rest.floor_char_boundary(GRAPH_CHUNK));
        line(serde_json::to_vec(chunk).unwrap())?;
        rest = next;
    }
    Ok(())
}

fn connection(
    mut stream: UnixStream,
    tx: SyncSender<(Message, Reply)>,
    load: Arc<Mutex<(usize, usize)>>,
) {
    let timeout = Some(Duration::from_secs(2));
    if stream.set_read_timeout(timeout).is_err() || stream.set_write_timeout(timeout).is_err() {
        return;
    }
    let mut upload = None;
    let request = peer(&stream).and_then(|_| {
        let mut reader = BufReader::new(&stream);
        let mut msg: Message =
            serde_json::from_slice(&read(&mut reader)?).map_err(|e| e.to_string())?;
        if msg.version == 1 && msg.op == GRAPH_UPLOAD {
            upload = Some(
                UPLOAD
                    .try_lock()
                    .map_err(|_| "Another large graph edit is pending")?,
            );
            receive_graph(&mut reader, &mut msg)?;
        }
        Ok(msg)
    });
    let msg = match request {
        Ok(m) if m.version == 1 => m,
        other => {
            let why = other
                .err()
                .unwrap_or_else(|| "Unsupported IPC version · expected 1".into());
            let _ = stream.write_all(&frame(&error(2, &why)));
            return;
        }
    };
    let (send, recv) = mpsc::sync_channel(1);
    let client = Arc::new(());
    let send = Reply {
        canvas: msg.op == "canvas",
        queue: send,
        client: Arc::downgrade(&client),
    };
    let mut stats = load.lock().unwrap();
    if tx.try_send((msg, send)).is_err() {
        drop(stats);
        let _ = stream.write_all(&frame(&error(4, "Request queue full · resync")));
        return;
    }
    stats.0 += 1;
    stats.1 = stats.1.max(stats.0);
    drop(stats);
    // Reclaim an idle subscription when its reader exits even if the
    // graph is silent. The protocol accepts no second request on this fd.
    if stream
        .set_read_timeout(Some(Duration::from_millis(2)))
        .is_err()
    {
        return;
    }
    loop {
        match recv.recv_timeout(Duration::from_secs(1)) {
            Ok(bytes) => {
                if stream.write_all(&bytes).is_err() {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => match stream.read(&mut [0]) {
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    continue;
                }
                _ => break,
            },
        }
    }
}
impl Listener {
    pub fn bind(remote: &Path) -> Result<Self> {
        let path = path(remote)?;
        let dir = path.parent().unwrap();
        if !dir.exists() {
            fs::DirBuilder::new()
                .mode(0o700)
                .create(dir)
                .map_err(|e| e.to_string())?;
        }
        let meta = dir.symlink_metadata().map_err(|e| e.to_string())?;
        if !meta.is_dir()
            || meta.uid() != rustix::process::geteuid().as_raw()
            || meta.mode() & 0o077 != 0
        {
            return Err("Require a private runtime directory".into());
        }
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .open(path.with_extension("lock"))
            .map_err(|e| e.to_string())?;
        lock.try_lock().map_err(|_| "Remote already managed")?;
        if path.exists() {
            fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        let listener = UnixListener::bind(&path).map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let (enqueue, requests) = mpsc::sync_channel(QUEUE);
        Ok(Self {
            listener,
            path,
            _lock: lock,
            live: Arc::new(()),
            enqueue,
            requests,
            peak: 0,
            load: Default::default(),
        })
    }
    pub fn accept(&mut self) {
        for _ in 0..CLIENTS {
            let Ok((s, _)) = self.listener.accept() else {
                break;
            };
            if Arc::strong_count(&self.live) > CLIENTS {
                let _ = s.set_nonblocking(true);
                let _ = (&s).write_all(&frame(&error(4, "Client limit · resync")));
                continue;
            }
            let lease = self.live.clone();
            self.peak = self.peak.max(Arc::strong_count(&self.live) - 1);
            let queue = self.enqueue.clone();
            let load = self.load.clone();
            thread::spawn(move || {
                connection(s, queue, load);
                drop(lease);
            });
        }
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

// An incomplete or unavailable registry freezes the canvas. Keep the
// supervisor subscription alive through faults. Ordering errors remain fatal.
pub fn incomplete_rack_view(v: &Value) -> Option<&str> {
    if v["code"] == 4
        && v["muted_workers"].is_array()
        && v["expect"].is_string()
        && v["sequence"].is_u64()
    {
        if v["live_studio"].is_object()
            && matches!(v["phase"].as_str(), Some("Connecting" | "Synchronizing"))
        {
            return Some("Synchronizing with PipeWire");
        }
        let reason = v["phase"]["Incomplete"]
            .as_str()
            .or(v["phase"]["Disconnected"].as_str());
        reason.map(|r| v["fault"].as_str().unwrap_or(r))
    } else {
        None
    }
}

fn connect(msg: &Message) -> Result<BufReader<UnixStream>> {
    let mut stream = UnixStream::connect(path(&msg.remote)?)
        .map_err(|e| format!("Service unavailable · {e}"))?;
    peer(&stream)?;
    let watch = matches!(
        msg.op.as_str(),
        "watch"
            | "canvas"
            | "rack-adjust"
            | "offline-watch"
            | "studio-watch"
            | "rack-plugin-adjust"
    );
    if !watch {
        stream
            .set_read_timeout(Some(Duration::from_secs(if msg.op == "session-switch" {
                75
            } else if msg.op == "rack-plugin" {
                15
            } else {
                6
            })))
            .map_err(|e| e.to_string())?;
    }
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|e| e.to_string())?;
    if msg.op == "rack-plugin"
        && let Some(arg) = &msg.argument
        && arg.len() >= GRAPH_CHUNK
        && arg.starts_with(r#"{"modular_refs":"#)
    {
        send_graph(&mut stream, msg, arg)?;
        return Ok(BufReader::new(stream));
    }
    let data = serde_json::to_vec(msg).map_err(|e| e.to_string())?;
    if data.len() >= FRAME {
        return Err("Request exceeds IPC frame limit".into());
    }
    stream
        .write_all(&data)
        .and_then(|_| stream.write_all(b"\n"))
        .map_err(|e| e.to_string())?;
    Ok(BufReader::new(stream))
}

#[cfg(feature = "gui")]
pub(crate) fn parameter(msg: &Message) -> Result<(Value, UnixStream)> {
    let mut reader = connect(msg)?;
    // Subscription requests have no timeout in connect(). Preserve the
    // longer transaction deadline for rack-plugin preparation.
    if reader
        .get_ref()
        .read_timeout()
        .map_err(|e| e.to_string())?
        .is_none()
    {
        reader
            .get_ref()
            .set_read_timeout(Some(Duration::from_secs(6)))
            .map_err(|e| e.to_string())?;
    }
    let value: Value = serde_json::from_slice(&read(&mut reader)?).map_err(|e| e.to_string())?;
    if value["version"] != 1 || !value["code"].is_u64() {
        return Err("Invalid control reply".into());
    }
    Ok((value, reader.into_inner()))
}

pub fn exchange(msg: Message, receive: impl FnMut(Value) -> Result<()>) -> Result<u8> {
    replies(connect(&msg)?, &msg.op, receive)
}

fn replies(
    mut reader: BufReader<UnixStream>,
    op: &str,
    mut receive: impl FnMut(Value) -> Result<()>,
) -> Result<u8> {
    let watch = matches!(
        op,
        "watch"
            | "canvas"
            | "rack-adjust"
            | "offline-watch"
            | "studio-watch"
            | "rack-plugin-adjust"
    );
    let mut last: Option<(u64, Option<String>)> = None;
    loop {
        let value: Value =
            serde_json::from_slice(&read(&mut reader)?).map_err(|e| e.to_string())?;
        if value["version"] != 1 {
            return Err("Invalid response version".into());
        }
        let code = value["code"].as_u64().ok_or("Missing outcome")? as u8;
        if let Some(seq) = value["sequence"].as_u64() {
            // A canvas publishes live volume changes between graph revisions.
            // Only that stream may repeat a revision with the same edit ticket.
            let ticket = value["expect"].as_str();
            if let Some((prev, old_ticket)) = &last
                && prev + 1 != seq
                && !(op == "canvas"
                    && *prev == seq
                    && ticket.is_some()
                    && ticket == old_ticket.as_deref())
            {
                receive(error(3, "Revision gap · resync"))?;
                return Ok(3);
            }
            last = Some((seq, ticket.map(str::to_owned)));
        }
        let provisional = op == "canvas" && incomplete_rack_view(&value).is_some();
        receive(value)?;
        if matches!(op, "rack-adjust" | "rack-plugin-adjust") && code == 0 {
            // One request per socket. Keep the adjustment lease until the
            // manager releases it, the caller disconnects or the service exits.
            use std::io::Write;
            std::io::stdout().flush().map_err(|e| e.to_string())?;
            let mut byte = [0];
            reader.read(&mut byte).map_err(|e| e.to_string())?;
            return Ok(code);
        }
        if !watch || (code > 1 && !provisional) {
            return Ok(code);
        }
    }
}

pub fn client(msg: Message, json: bool) -> Result<u8> {
    exchange(msg, |v| {
        print(&v, json);
        Ok(())
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_tracks_reconnect_and_volume_updates_but_rejects_a_gap() {
        let (rx, mut tx) = UnixStream::pair().unwrap();
        for (seq, phase) in [
            (1, json!({"Disconnected":"waiting"})),
            (2, json!("Connecting")),
            (2, json!("Connecting")),
            (3, json!("Synchronizing")),
            (4, json!("Live")),
            (6, json!("Live")),
        ] {
            let code = if phase == "Live" { 0 } else { 4 };
            tx.write_all(&frame(&json!({"version":1, "phase":phase, "code":code,
                "expect":seq.to_string(), "sequence":seq, "live_studio":{}, "muted_workers":[]})))
                .unwrap();
        }
        drop(tx);
        let mut seen = Vec::new();
        let code = replies(BufReader::new(rx), "canvas", |v| {
            seen.push(v["sequence"].as_u64().unwrap_or_default());
            Ok(())
        })
        .unwrap();
        assert_eq!(code, 3);
        assert_eq!(seen, [1, 2, 2, 3, 4, 0]);
    }

    #[test]
    fn uid_gate() {
        assert!(super::verify_uid(101, 100).is_err());
        assert!(super::verify_uid(100, 100).is_ok());
    }
}

#[test]
fn large_graph_is_one_bounded_request_or_nothing() {
    let arg = format!(r#"{{"modular_refs":"{}"}}"#, "🎹".repeat(FRAME / 4 + 1));
    let msg = Message {
        version: 1,
        session: "test".into(),
        remote: "test".into(),
        op: "rack-plugin".into(),
        argument: None,
        edit: true,
        expect: Some("ticket".into()),
        release: false,
    };
    let mut data = vec![];
    send_graph(&mut data, &msg, &arg).unwrap();
    let mut reader = &data[..];
    let header: Message = serde_json::from_slice(&read(&mut reader).unwrap()).unwrap();
    assert_eq!(header.op, GRAPH_UPLOAD);
    let mut partial = &reader[..reader.len() - 1];
    assert!(receive_graph(&mut partial, &mut header.clone()).is_err());
    let mut oversized = header.clone();
    oversized.argument = Some((session::BYTES + 1).to_string());
    assert!(receive_graph(&mut reader, &mut oversized).is_err());
    let mut restored = header;
    receive_graph(&mut reader, &mut restored).unwrap();
    assert_eq!(restored.op, msg.op);
    assert_eq!(restored.expect, msg.expect);
    assert_eq!(restored.argument.unwrap(), arg);
    assert!(reader.is_empty());
}
