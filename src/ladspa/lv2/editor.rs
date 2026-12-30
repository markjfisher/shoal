//! Isolated XWayland UI host. One datagram per control, never audio or pointers.
use super::*;
use std::{
    os::{fd::AsFd, unix::net::UnixDatagram},
    time::Duration,
};
unsafe extern "C" {
    fn lv_editor(
        h: Handle,
        path: *const c_char,
        title: *const c_char,
        mirror: bool,
        scale: f32,
    ) -> Handle;
    fn lv_editor_event(editor: Handle, index: u32, value: f32);
    fn lv_editor_raise(editor: Handle);
    fn lv_editor_idle(editor: Handle) -> i32;
    fn lv_editor_close(editor: Handle);
}
pub(crate) fn run(path: &Path, hash: &str, uri: &str, scale: &str) -> Result<()> {
    let socket = UnixDatagram::from(
        io::stdin()
            .as_fd()
            .try_clone_to_owned()
            .map_err(|e| e.to_string())?,
    );
    socket.set_nonblocking(true).map_err(|e| e.to_string())?;
    let result = serve(&socket, path, hash, uri, scale);
    if let Err(e) = &result {
        let _ = socket.send(format!("!{e}").as_bytes());
    }
    result
}
fn serve(socket: &UnixDatagram, path: &Path, hash: &str, uri: &str, scale: &str) -> Result<()> {
    let plugin = probe(path, hash)?
        .into_iter()
        .find(|p| p.label == uri)
        .ok_or("Missing plugin URI")?;
    let pins = &plugin.metadata.as_ref().unwrap().pins;
    let mirror = uri == RN;
    if !mirror
        && pins
            .iter()
            .any(|pin| !matches!(pin.kind.as_str(), "control" | "audio"))
    {
        return Err("This editor needs an unsupported event protocol".into());
    }
    let mut buf = [0; 32768];
    let len = socket.recv(&mut buf).map_err(|e| e.to_string())?;
    let mut controls: Controls = serde_json::from_slice(&buf[..len]).map_err(|e| e.to_string())?;
    plugin.check_snapshot(&controls, &Default::default())?;
    let dir = string(path.to_str().ok_or("Invalid bundle path")?)?;
    let name = string(uri)?;
    let title = string(&format!("Shoal - {}", plugin.name))?;
    let scale = scale
        .parse::<f32>()
        .ok()
        .filter(|s| (0.5..=4.).contains(s))
        .unwrap_or(1.);
    // SAFETY: single owner in a disposable process, with a verified descriptor.
    // RNNoise's UI accesses a local instance, never the live render worker.
    unsafe {
        let h = lv_open(
            dir.as_ptr(),
            name.as_ptr(),
            if mirror {
                c"{}".as_ptr()
            } else {
                std::ptr::null()
            },
        );
        if h.is_null() {
            return Err(error());
        }
        for (i, pin) in pins.iter().enumerate() {
            if let Some(x) = controls.get(&pin.key) {
                lv_set(h, i as u32, *x);
            }
        }
        if mirror {
            lv_start(h);
            if lv_run(h, 1) < 0 {
                return Err(error());
            }
        }
        let editor = lv_editor(h, dir.as_ptr(), title.as_ptr(), mirror, scale);
        if editor.is_null() {
            return Err(error());
        }
        for (i, pin) in pins.iter().enumerate() {
            if pin.kind == "control"
                && let Some(x) = controls.get(&pin.key)
            {
                lv_editor_event(editor, i as u32, *x);
            }
        }
        let mut beat = None;
        let mut sample = None;
        loop {
            let mut update = false;
            let mut closing = false;
            for _ in 0..128 {
                let n = match socket.recv(&mut buf) {
                    Ok(n) => n,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(e) => return Err(e.to_string()),
                };
                if &buf[..n] == b"raise" {
                    lv_editor_raise(editor);
                    continue;
                }
                if &buf[..n] == b"close" {
                    closing = true;
                    break;
                }
                let (index, x): (usize, f32) =
                    serde_json::from_slice(&buf[..n]).map_err(|e| e.to_string())?;
                let pin = pins.get(index).ok_or("Invalid port")?;
                if !x.is_finite() {
                    return Err("Invalid control".into());
                }
                if pin.kind == "control" {
                    lv_editor_event(editor, index as u32, x);
                }
                if plugin.editable(index) {
                    controls.insert(pin.key.clone(), x);
                    lv_set(h, index as u32, x);
                    update = true;
                }
            }
            if mirror && update && lv_run(h, 1) < 0 {
                return Err(error());
            }
            let idle = lv_editor_idle(editor);
            if idle < 0 {
                return Err(error());
            }
            if mirror
                && (closing
                    || idle != 0
                    || sample.is_none_or(|at: Instant| at.elapsed() >= Duration::from_millis(50)))
            {
                sample = Some(Instant::now());
                let state = lv_capture(h);
                if state.is_null() {
                    return Err(error());
                }
                let state = serde_json::from_slice(CStr::from_ptr(state).to_bytes())
                    .map_err(|e| e.to_string())?;
                let observed = read_rn(&state)?;
                for (i, pin) in pins.iter().enumerate() {
                    if let Some(&x) = observed.get(&pin.key)
                        && let Some(old) = controls.get_mut(&pin.key)
                        && (*old - x).abs() > 1e-5
                    {
                        let x = if pin.key.ends_with(":vad_threshold") {
                            (x * 100.).round() / 100.
                        } else {
                            x
                        };
                        if !plugin.valid(i, x) {
                            return Err("Invalid RNNoise editor value".into());
                        }
                        *old = x;
                        lv_set(h, i as u32, x);
                        socket
                            .send(json!([i, x]).to_string().as_bytes())
                            .map_err(|e| e.to_string())?;
                    }
                }
            }
            if closing || idle != 0 {
                lv_editor_close(editor);
                lv_close(h);
                return Ok(());
            }
            if beat.is_none_or(|at: Instant| at.elapsed() >= Duration::from_millis(500)) {
                socket.send(b"ready").map_err(|e| e.to_string())?;
                beat = Some(Instant::now());
            }
            std::thread::sleep(Duration::from_millis(16));
        }
    }
}
