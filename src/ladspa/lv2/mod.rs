//! The helper alone links Lilv. No native address escapes this single-threaded
//! owner. All allocation, state and metadata work runs outside process().
use super::*;
use std::collections::BTreeMap;
use std::ffi::{CStr, CString, c_char, c_void};
type Handle = *mut c_void;
unsafe extern "C" {
    fn lv_error() -> *const c_char;
    fn lv_probe(path: *const c_char, hash: *const c_char) -> *mut c_char;
    fn lv_free(s: *mut c_char);
    fn lv_open(path: *const c_char, name: *const c_char, state: *const c_char) -> Handle;
    fn lv_set(h: Handle, i: u32, x: f32);
    fn lv_start(h: Handle);
    fn lv_plane(h: Handle, i: u32) -> *mut f32;
    fn lv_run(h: Handle, n: u32) -> i64;
    fn lv_latency_port(h: Handle) -> u32;
    fn lv_read(h: Handle, i: u32) -> f32;
    fn lv_capture(h: Handle) -> *const c_char;
    fn lv_close(h: Handle);
}
fn error() -> String {
    // SAFETY: thread-local NUL terminated error buffer.
    unsafe { CStr::from_ptr(lv_error()).to_string_lossy().into_owned() }
}
fn string(s: &str) -> Result<CString> {
    CString::new(s).map_err(|e| e.to_string())
}
pub fn probe(path: &Path, hash: &str) -> Result<Vec<Descriptor>> {
    if bundle_hash(path)? != hash {
        return Err("Bundle changed".into());
    }
    let dir = string(path.to_str().ok_or("Invalid bundle path")?)?;
    let hash = string(hash)?;
    // SAFETY: arguments remain valid, copy returned JSON before freeing it.
    let ds: Vec<Descriptor> = unsafe {
        let text = lv_probe(dir.as_ptr(), hash.as_ptr());
        if text.is_null() {
            return Err(error());
        }
        let data = serde_json::from_slice(CStr::from_ptr(text).to_bytes());
        lv_free(text);
        data.map_err(|e| e.to_string())?
    };
    for d in &ds {
        d.validate()?
    }
    Ok(ds)
}
pub struct Unit {
    h: Handle,
    ins: Vec<(u32, Option<usize>)>,
    outs: Vec<(u32, usize)>,
    controls: Vec<(u32, String, bool)>,
    feedback: Vec<(u32, String)>,
    verified: Controls,
    dirty: bool,
    rn: bool,
    latency_port: Option<usize>,
}
impl Drop for Unit {
    fn drop(&mut self) {
        // SAFETY: sole owner, no in-flight callback.
        unsafe { lv_close(self.h) }
    }
}
impl Unit {
    pub(super) fn latency(&self, port: Option<usize>) -> u32 {
        let Some(i) = port.or(self.latency_port) else {
            return latency::UNREPORTED;
        };
        // SAFETY: the control pin was selected from the verified signature.
        latency::sample_count(unsafe { lv_read(self.h, i as u32) } as f64)
    }

    pub fn new(path: &Path, p: &Instance, r: &dsp::Rack) -> Result<Self> {
        p.validate(r)?;
        let ds = probe(path, &p.plugin.sha256)?;
        if !ds.contains(&p.plugin) {
            return Err("Changed LV2 signature".into());
        }
        let dir = string(path.to_str().ok_or("Invalid path")?)?;
        let uri = string(&p.plugin.label)?;
        let state = string(&json!(p.state).to_string())?;
        // SAFETY: strings are borrowed during construction only. The host
        // owns all connected planes, the instance and its world.
        let h = unsafe { lv_open(dir.as_ptr(), uri.as_ptr(), state.as_ptr()) };
        if h.is_null() {
            return Err(error());
        }
        let mut u = Self {
            h,
            ins: vec![],
            outs: vec![],
            controls: vec![],
            feedback: vec![],
            verified: Controls::new(),
            dirty: true,
            rn: p.plugin.label == RN,
            latency_port: None,
        };
        let lane = |id| r.inputs.iter().position(|i| i.port.id == id).unwrap();
        let pins = &p.plugin.metadata.as_ref().unwrap().pins;
        for (i, b) in p.plugin.ports.iter().enumerate() {
            let pin = &pins[i];
            let index = i as u32;
            if b.audio {
                if b.input {
                    u.ins.push((index, p.inputs[u.ins.len()].map(lane)))
                } else {
                    u.outs.push((index, lane(p.outputs[u.outs.len()])))
                }
            } else if p.plugin.editable(i) {
                u.controls
                    .push((index, pin.key.clone(), pin.kind != "control"))
            } else if !b.input && pin.kind == "control" {
                u.feedback.push((index, pin.key.clone()))
            }
        }
        // SAFETY: live Lilv instance, queried once on the owner thread.
        let legacy = unsafe { lv_latency_port(h) };
        u.latency_port = latency::control(p, None).or_else(|| {
            u.feedback
                .iter()
                .find(|(i, _)| *i == legacy)
                .map(|_| legacy as usize)
        });
        u.set(p);
        // SAFETY: restore and connections are complete before activation.
        unsafe { lv_start(h) }
        Ok(u)
    }
    pub fn set(&mut self, p: &Instance) {
        for (i, key, _) in &self.controls {
            let x = p.controls[key];
            self.dirty |= self.verified.get(key) != Some(&x);
            // SAFETY: matching descriptor, fixed indices and no active run.
            unsafe { lv_set(self.h, *i, x) }
        }
    }
    pub fn process(
        &mut self,
        lanes: &mut [Vec<f32>],
        n: usize,
    ) -> std::result::Result<u64, &'static str> {
        assert!((1..=MAX_FRAMES).contains(&n));
        // SAFETY: all audio planes are unique 2048-float allocations. No
        // reference into one is retained across lv_run.
        unsafe {
            for &(pin, lane) in &self.ins {
                let plane = std::slice::from_raw_parts_mut(lv_plane(self.h, pin), n);
                if let Some(i) = lane {
                    plane.copy_from_slice(&lanes[i][..n])
                } else {
                    plane.fill(0.)
                }
            }
            for &(pin, _) in &self.outs {
                std::slice::from_raw_parts_mut(lv_plane(self.h, pin), n).fill(f32::NAN)
            }
            let ns = lv_run(self.h, n as u32);
            if ns < 0 {
                return Err("Invalid LV2 Atom event or host resource limit");
            }
            for &(pin, i) in &self.outs {
                let out = std::slice::from_raw_parts(lv_plane(self.h, pin), n);
                if out.iter().any(|x| !x.is_finite()) {
                    return Err(crate::INVALID_AUDIO);
                }
                lanes[i][..n].copy_from_slice(out)
            }
            Ok(ns as u64)
        }
    }
    pub fn capture(&self) -> Result<State> {
        // SAFETY: owner thread between blocks. Copy before any next host call.
        let s: State = unsafe {
            let data = lv_capture(self.h);
            if data.is_null() {
                return Err(error());
            }
            serde_json::from_slice(CStr::from_ptr(data).to_bytes()).map_err(|e| e.to_string())?
        };
        check_state(&s)?;
        Ok(s)
    }
    pub fn readings(&mut self, p: &Instance) -> Result<Controls> {
        if self.dirty {
            let rn = if self.rn {
                read_rn(&self.capture()?)?
            } else {
                Controls::new()
            };
            for (i, key, patch) in &self.controls {
                // SAFETY: indices were verified against this exact instance.
                let mut x = unsafe { lv_read(self.h, *i) };
                if *patch && x.is_nan() && self.rn {
                    x = *rn.get(key).ok_or("Missing RNNoise state property")?
                }
                if !x.is_finite() || (p.controls[key] - x).abs() > 1e-5 {
                    return Err(format!(
                        "Unconfirmed LV2 value {x} expected {} · {key}",
                        p.controls[key]
                    ));
                }
                self.verified.insert(key.clone(), x);
            }
            self.dirty = false;
        }
        let mut out = self.verified.clone();
        for (i, key) in &self.feedback {
            // SAFETY: stable output-control index after the last run.
            let x = unsafe { lv_read(self.h, *i) };
            if !x.is_finite() {
                if Some(*i as usize) == self.latency_port {
                    continue;
                }
                return Err("Invalid LV2 control".into());
            }
            out.insert(key.clone(), x);
        }
        Ok(out)
    }
}
// This RNNoise revision emits no patch:Set replies. Read its JUCE binary
// XML envelope for verification only. Always persist the original StateString.
fn read_rn(s: &State) -> Result<Controls> {
    let err = "Unrecognised RNNoise state";
    let text = s
        .get(&format!("{RN}:StateString"))
        .and_then(|p| p.value.as_str())
        .ok_or(err)?;
    let (len, body) = text.split_once('.').ok_or(err)?;
    let mut bytes = Vec::new();
    let (mut bits, mut count) = (0u16, 0);
    for b in body.bytes() {
        let val = b".ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+"
            .iter()
            .position(|x| *x == b)
            .ok_or(err)?;
        bits |= (val as u16) << count;
        count += 6;
        if count >= 8 {
            bytes.push(bits as u8);
            bits >>= 8;
            count -= 8
        }
    }
    if len.parse::<usize>().ok() != Some(bytes.len())
        || bytes.len() < 9
        || !bytes.starts_with(b"VC2!")
    {
        return Err(err.into());
    }
    let xml = std::str::from_utf8(&bytes[8..]).map_err(|_| err)?;
    let mut values = BTreeMap::new();
    for part in xml.split("<PARAM id=\"").skip(1) {
        let (id, value) = part.split_once("\" value=\"").ok_or(err)?;
        values.insert(
            format!("{RN}:{id}"),
            value
                .split_once('"')
                .ok_or(err)?
                .0
                .parse()
                .map_err(|_| err)?,
        );
    }
    Ok(values)
}
pub(super) mod editor;
