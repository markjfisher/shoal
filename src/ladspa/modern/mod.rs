//! Only the disposable helper links these interfaces. Handles remain owned by
//! control, including when the audio loop temporarily owns the render schedule.
use super::*;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    os::{fd::AsFd, unix::net::UnixDatagram},
};
type Handle = *mut c_void;
unsafe extern "C" {
    fn fx_open(
        path: *const c_char,
        clap: bool,
        index: i32,
        frames: i32,
        probe_view: bool,
    ) -> Handle;
    fn fx_drop(h: Handle);
    fn fx_error() -> *const c_char;
    fn fx_result() -> *const c_char;
    fn fx_start(
        h: Handle,
        id: *const c_char,
        state: *const c_char,
        rate: f64,
        frames: i32,
        active: bool,
    ) -> bool;
    fn fx_parse(h: Handle, index: usize, text: *const c_char) -> f64;
    fn fx_display() -> *const c_char;
    fn fx_capture(h: Handle) -> *const c_char;
    fn fx_offline_tick(h: Handle) -> bool;
    fn fx_run(h: Handle, n: i32) -> bool;
    fn fx_plane(h: Handle, side: i32, index: i32) -> *mut f32;
    fn fx_set(h: Handle, index: i32, x: f32);
    fn fx_get(h: Handle, index: i32) -> f64;
    fn fx_editor(h: Handle, pid: i32, context: *const c_char, scale: f64) -> bool;
    #[cfg(feature = "private-d5")]
    fn fx_tick();
    #[cfg(feature = "private-d5")]
    fn fx_ack_state(id: *const c_char, state: *const c_char) -> bool;
    #[cfg(feature = "private-d5")]
    fn fx_levels() -> *const c_char;
}
#[cfg(feature = "private-d5")]
pub fn acknowledge(p: &Instance) -> bool {
    let id = CString::new(format!("{}:{}", p.id, p.plugin.sha256)).unwrap();
    let state = CString::new(serde_json::to_vec(&p.state).unwrap()).unwrap();
    // SAFETY: called on the worker control thread with owned C strings.
    unsafe { fx_ack_state(id.as_ptr(), state.as_ptr()) }
}
#[cfg(feature = "private-d5")]
pub fn tick() {
    unsafe { fx_tick() }
}
#[cfg(feature = "private-d5")]
pub fn levels() -> Value {
    // SAFETY: the main thread owns the registry and copies the result before the next call.
    unsafe {
        let p = fx_levels();
        if p.is_null() {
            return Value::Null;
        }
        serde_json::from_slice(CStr::from_ptr(p).to_bytes()).unwrap_or_default()
    }
}
pub fn display() -> Value {
    // SAFETY: only called on the helper control thread, copying before another FFI call.
    unsafe {
        let ptr = fx_display();
        if ptr.is_null() {
            return Value::Null;
        }
        serde_json::from_slice(CStr::from_ptr(ptr).to_bytes()).unwrap_or_default()
    }
}
fn error() -> String {
    unsafe { CStr::from_ptr(fx_error()).to_string_lossy().into_owned() }
}
pub fn path(p: &Path) -> bool {
    matches!(
        p.extension().and_then(|s| s.to_str()),
        Some("clap" | "vst3")
    )
}
struct HandleOwner(Handle);
impl Drop for HandleOwner {
    fn drop(&mut self) {
        unsafe { fx_drop(self.0) }
    }
}
fn walk(
    p: &Path,
    hash: &str,
    probe_view: bool,
    mut visit: impl FnMut(Descriptor, HandleOwner) -> bool,
) -> Result<()> {
    if !path(p) || !p.is_absolute() || p.canonicalize().as_deref().ok() != Some(p) {
        return Err("Invalid module path".into());
    }
    let clap = p.extension().unwrap() == "clap";
    let binary = if clap {
        if fingerprint(&mut std::fs::File::open(p).map_err(|e| e.to_string())?)? != hash {
            return Err("Changed CLAP module".into());
        }
        p.to_owned()
    } else {
        if bundle_hash(p)? != hash {
            return Err("Changed VST3 bundle".into());
        }
        p.join("Contents/x86_64-linux")
            .join(format!("{}.so", p.file_stem().unwrap().to_string_lossy()))
    };
    let path = CString::new(binary.as_os_str().as_encoded_bytes()).unwrap();
    let mut reason = None;
    let mut found = false;
    for i in 0..128 {
        // SAFETY: result strings remain valid until the next helper call on this thread.
        unsafe {
            let h = fx_open(path.as_ptr(), clap, i, MAX_FRAMES as _, probe_view);
            if h.is_null() {
                let e = error();
                if e.is_empty() {
                    break;
                }
                reason.get_or_insert(e);
                continue;
            }
            let owner = HandleOwner(h);
            let mut v: Value = serde_json::from_slice(CStr::from_ptr(fx_result()).to_bytes())
                .map_err(|e| e.to_string())?;
            v["sha256"] = json!(hash);
            let d: Descriptor = serde_json::from_value(v).map_err(|e| e.to_string())?;
            if let Err(e) = d.validate() {
                reason.get_or_insert(e);
                continue;
            }
            found = true;
            if visit(d, owner) {
                break;
            }
        }
    }
    if found {
        Ok(())
    } else {
        Err(reason.unwrap_or_else(|| "No compatible audio effects".into()))
    }
}
pub fn probe(p: &Path, hash: &str) -> Result<Vec<Descriptor>> {
    let mut v = vec![];
    walk(p, hash, true, |d, _| {
        v.push(d);
        v.len() >= 64
    })?;
    Ok(v)
}
pub struct Unit {
    handle: HandleOwner,
    ins: Vec<Option<usize>>,
    outs: Vec<usize>,
    control_slots: Vec<i32>,
}
// The verifier never opens an editor. Only a positive discovery result for
// this exact descriptor allows skipping the capability query. An unknown
// or absent editor, other formats and all interactive loads use the full probe.
fn needs_view(probe: Probe, d: &Descriptor) -> bool {
    probe != Probe::VerifyEditor
        || d.format != "VST3"
        || d.metadata.as_ref().and_then(|m| m.editor) != Some(true)
}

fn matches_signature(expected: &Descriptor, mut actual: Descriptor, probe: Probe) -> bool {
    // Never advertise a capability based on an offline load. For this local
    // comparison only, retain the discovery bit. All other fields, including
    // the freshly computed hash, class, buses and parameter bank must match.
    if !needs_view(probe, expected)
        && let Some(meta) = &mut actual.metadata
    {
        meta.editor = expected.metadata.as_ref().and_then(|m| m.editor);
    }
    &actual == expected
}

impl Unit {
    pub(super) fn offline_tick(&self) -> Result<()> {
        // SAFETY: called synchronously between offline blocks with no editor thread.
        if unsafe { fx_offline_tick(self.handle.0) } {
            Ok(())
        } else {
            Err("Offline effect restart failed".into())
        }
    }
    pub(super) fn latency(&self) -> u32 {
        // SAFETY: index -1 reads only the host's atomic latency, never the plugin.
        let x = unsafe { fx_get(self.handle.0, -1) };
        if x < 0. {
            latency::UNREPORTED
        } else {
            latency::sample_count(x)
        }
    }

    fn load(path: &Path, p: &Instance, active: bool, probe: Probe) -> Result<Self> {
        p.validate_controls()?;
        let mut handle = None;
        let probe_view = needs_view(probe, &p.plugin);
        walk(path, &p.plugin.sha256, probe_view, |d, h| {
            if matches_signature(&p.plugin, d, probe) {
                handle = Some(h);
                true
            } else {
                false
            }
        })?;
        let offset = p.plugin.ports.iter().take_while(|b| b.audio).count();
        // Validated snapshots have exactly the editable keys. Precompute their
        // BTreeMap order so an audio-side swap needs no string lookups.
        let mut keys: Vec<_> = (offset..p.plugin.ports.len())
            .filter(|&i| p.plugin.editable(i))
            .map(|i| ((i - offset) as i32, p.plugin.key(i)))
            .collect();
        keys.sort_unstable_by(|a, b| a.1.cmp(&b.1));
        let mut u = Self {
            handle: handle.ok_or("Changed plugin signature")?,
            ins: vec![],
            outs: vec![],
            control_slots: keys.into_iter().map(|(slot, _)| slot).collect(),
        };
        u.set(p);
        let s = CString::new(serde_json::to_vec(&p.state).unwrap()).unwrap();
        let id = CString::new(format!("{}:{}", p.id, p.plugin.sha256)).unwrap();
        if !unsafe {
            fx_start(
                u.handle.0,
                id.as_ptr(),
                s.as_ptr(),
                RATE as _,
                MAX_FRAMES as _,
                active,
            )
        } {
            return Err(error());
        }
        Ok(u)
    }
    pub fn new(path: &Path, p: &Instance, r: &dsp::Rack, probe: Probe) -> Result<Self> {
        let mut u = Self::load(path, p, true, probe)?;
        let index = |id| {
            r.inputs
                .iter()
                .position(|i| i.port.id == id)
                .ok_or_else(|| "Missing lane".to_owned())
        };
        for x in &p.inputs {
            u.ins.push(x.map(index).transpose()?)
        }
        for &x in &p.outputs {
            u.outs.push(index(x)?)
        }
        Ok(u)
    }
    pub fn set(&mut self, p: &Instance) {
        for (&i, &value) in self.control_slots.iter().zip(p.controls.values()) {
            unsafe { fx_set(self.handle.0, i, value) }
        }
    }
    pub fn process(
        &mut self,
        lanes: &mut [Vec<f32>],
        n: usize,
    ) -> std::result::Result<u64, &'static str> {
        assert!((1..=MAX_FRAMES).contains(&n));
        let h = self.handle.0;
        // SAFETY: descriptor equality and validated lane counts establish the plane
        // bounds. All channel storage was allocated before activation.
        unsafe {
            for (i, lane) in self.ins.iter().enumerate() {
                let dst = std::slice::from_raw_parts_mut(fx_plane(h, 0, i as _), n);
                if let Some(j) = lane {
                    dst.copy_from_slice(&lanes[*j][..n])
                } else {
                    dst.fill(0.)
                }
            }
            for i in 0..self.outs.len() {
                std::slice::from_raw_parts_mut(fx_plane(h, 1, i as _), n).fill(0.)
            }
            let start = Instant::now();
            if !fx_run(h, n as _) {
                return Err("Plugin failed or requested a restart");
            }
            let ns = start.elapsed().as_nanos() as u64;
            for (i, &j) in self.outs.iter().enumerate() {
                let src = std::slice::from_raw_parts(fx_plane(h, 1, i as _), n);
                if !src.iter().all(|x| x.is_finite()) {
                    return Err(crate::INVALID_AUDIO);
                }
                lanes[j][..n].copy_from_slice(src)
            }
            Ok(ns)
        }
    }
    pub fn readings(&self, p: &Instance) -> Result<Controls> {
        let mut values = Controls::new();
        let mut k = 0;
        // A bridged VST3 controller can still report its previous value
        // immediately after process and setParamNormalized. Share one short
        // retry budget across the offline bank. Never replay the edit.
        let mut retries = if p.plugin.format == "VST3" { 5 } else { 0 };
        for (i, b) in p.plugin.ports.iter().enumerate() {
            if !b.audio {
                let key = p.plugin.key(i);
                let value = loop {
                    let v = unsafe { fx_get(self.handle.0, k) } as f32;
                    if !v.is_finite() {
                        return Err("Invalid parameter".into());
                    }
                    let Some(&want) = p.controls.get(&key) else {
                        break v;
                    };
                    if (want - v).abs() <= 1e-4 * want.abs().max(1.) {
                        break v;
                    }
                    if retries == 0 || !p.plugin.valid(i, v) {
                        return Err(format!(
                            "{} refused {} · requested {want}, got {v}",
                            p.plugin.name, b.name
                        ));
                    }
                    retries -= 1;
                    std::thread::sleep(std::time::Duration::from_millis(5));
                };
                values.insert(key, value);
                k += 1;
            }
        }
        Ok(values)
    }
    pub fn capture(&self) -> Result<State> {
        unsafe {
            let ptr = fx_capture(self.handle.0);
            if ptr.is_null() {
                return Err(error());
            }
            let mut state = serde_json::from_slice(CStr::from_ptr(ptr).to_bytes())
                .map_err(|e| e.to_string())?;
            seal_streams(&mut state);
            Ok(state)
        }
    }
}
pub fn parse_value(path: &Path) -> Result<()> {
    let sock = UnixDatagram::from(
        io::stdin()
            .as_fd()
            .try_clone_to_owned()
            .map_err(|e| e.to_string())?,
    );
    let mut buf = vec![0; shoal::plugins::EDITOR_BYTES];
    let n = sock.recv(&mut buf).map_err(|e| e.to_string())?;
    let (p, index, text): (Instance, usize, String) =
        serde_json::from_slice(&buf[..n]).map_err(|e| e.to_string())?;
    let unit = Unit::load(path, &p, false, Probe::Full)?;
    let reply = unit.parse(&p, index, &text).map(f32::to_le_bytes);
    sock.send(reply.as_ref().map_or(&[][..], |bytes| &bytes[..]))
        .map_err(|e| e.to_string())?;
    Ok(())
}

impl Unit {
    pub(super) fn parse(&self, p: &Instance, index: usize, text: &str) -> Result<f32> {
        if index >= p.plugin.ports.len() || !p.plugin.editable(index) {
            return Err("Not an editable parameter".into());
        }
        let slot = p.plugin.ports[..index]
            .iter()
            .filter(|port| !port.audio)
            .count();
        let text = CString::new(text).map_err(|e| e.to_string())?;
        // SAFETY: owned instance and bounded, nul-terminated text on its main thread.
        let x = unsafe { fx_parse(self.handle.0, slot, text.as_ptr()) } as f32;
        if !x.is_finite() || !p.plugin.valid(index, x) {
            return Err("Plugin could not represent that value".into());
        }
        Ok(x)
    }
}

pub fn editor(path: &Path, hash: &str, label: &str, scale: &str) -> Result<()> {
    let sock = UnixDatagram::from(
        io::stdin()
            .as_fd()
            .try_clone_to_owned()
            .map_err(|e| e.to_string())?,
    );
    let run = || -> Result<()> {
        let mut buf = vec![0; shoal::plugins::EDITOR_BYTES];
        let n = sock.recv(&mut buf).map_err(|e| e.to_string())?;
        let (p, pid): (Instance, Option<i32>) =
            serde_json::from_slice(&buf[..n]).map_err(|e| e.to_string())?;
        if p.plugin.label != label || p.plugin.sha256 != hash {
            return Err("Plugin identity changed".into());
        }
        let u = if pid.is_none() {
            Some(Unit::load(path, &p, false, Probe::Full)?)
        } else {
            None
        };
        let scale = scale.parse::<f64>().unwrap_or(1.).clamp(0.5, 4.);
        let msg = json!({"id":format!("{}:{}",p.id,hash),"scale":scale,"display":std::env::var("DISPLAY").unwrap_or_default(),"authority":std::env::var("XAUTHORITY").unwrap_or_default()});
        let s = CString::new(msg.to_string()).unwrap();
        if unsafe {
            fx_editor(
                u.as_ref().map_or(std::ptr::null_mut(), |u| u.handle.0),
                pid.unwrap_or_default(),
                s.as_ptr(),
                scale,
            )
        } {
            Ok(())
        } else {
            Err(error())
        }
    };
    let result = run();
    if let Err(e) = &result {
        let _ = sock.send(format!("!{e}").as_bytes());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn descriptor() -> Descriptor {
        serde_json::from_value(json!({
            "format":"VST3","name":"Test","label":"class","maker":"Shoal",
            "uid":0,"sha256":"a".repeat(64),
            "ports":[{"name":"Toggle","audio":false,"input":true,
            "integer":true,"toggle":true,"logarithmic":false,"min":0.0,"max":1.0,"default":0.0}],
            "lv2":{"factory":{},"stateful":true,"editor":true,
            "pins":[{"key":"param-1","kind":"control","unit":""}]}
        }))
        .unwrap()
    }

    #[test]
    fn headless_verification_only_reuses_positive_vst3_view_evidence() {
        let d = descriptor();
        let verify = Probe::VerifyEditor;
        assert!(!needs_view(verify, &d));
        assert!(needs_view(Probe::Full, &d));
        let mut actual = d.clone();
        actual.metadata.as_mut().unwrap().editor = Some(false);
        assert!(needs_view(verify, &actual));
        assert!(!matches_signature(&d, actual.clone(), Probe::Full));
        assert!(matches_signature(&d, actual.clone(), verify));
        actual.metadata.as_mut().unwrap().editor = None;
        assert!(needs_view(verify, &actual));
        let mut clap = d.clone();
        clap.format = "CLAP".into();
        assert!(needs_view(verify, &clap));
        for change in [
            (|p: &mut Descriptor| p.sha256 = "b".repeat(64)) as fn(&mut Descriptor),
            |p| p.label.push('2'),
            |p| p.metadata.as_mut().unwrap().midi = true,
            |p| p.metadata.as_mut().unwrap().stateful = false,
            |p| p.metadata.as_mut().unwrap().pins[0].key.push('2'),
            |p| p.ports[0].max = Some(2.0),
            |p| p.ports[0].audio = true,
        ] {
            let mut changed = actual.clone();
            change(&mut changed);
            assert!(!matches_signature(&d, changed, verify));
        }
    }

    #[test]
    fn vst3_switches_preserve_native_fractions_and_reject_invalid_banks() {
        let mut d = descriptor();
        let pin = d.metadata.as_ref().unwrap().pins[0].clone();
        d.ports.resize(9, d.ports[0].clone());
        d.metadata.as_mut().unwrap().pins = (0..9)
            .map(|i| {
                let mut p = pin.clone();
                p.key = format!("param-{i}");
                p
            })
            .collect();
        let mut bank = Instance::defaults(&d);
        for (i, x) in bank.values_mut().enumerate() {
            *x = (i + 1) as f32 / 10.;
        }
        let mut state: State = serde_json::from_value(json!({
            "component":{"kind":"bytes-v1","value":"abcd"}
        }))
        .unwrap();
        seal_streams(&mut state);
        let check = |controls: &Controls| d.check_snapshot(controls, &state);
        check(&bank).unwrap();
        let mut restored: Controls =
            serde_json::from_slice(&serde_json::to_vec(&bank).unwrap()).unwrap();
        assert_eq!(restored, bank);
        for value in [0., 1.] {
            restored.insert("param-0".into(), value);
            check(&restored).unwrap();
            assert_eq!(restored["param-1"], bank["param-1"]);
        }
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.01, 1.01] {
            restored.insert("param-0".into(), value);
            assert!(check(&restored).is_err());
        }
        restored.remove("param-0");
        restored.insert("other".into(), 0.);
        assert_eq!(check(&restored).unwrap_err(), "Missing parameter · param-0");
        state.get_mut("component").unwrap().value = json!("abce");
        assert!(d.check_snapshot(&bank, &state).is_err());
        d.ports[0].toggle = false;
        assert!(!d.valid(0, 0.5));
        for format in ["CLAP", "LV2", "LADSPA"] {
            d.format = format.into();
            assert!(!d.valid(1, 0.5));
            assert!(d.valid(1, 0.) && d.valid(1, 1.));
        }
    }
}
