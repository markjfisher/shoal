//! The only unsafe boundary. LADSPA 1.1, linux x86_64, /usr/include/ladspa.h.
//! All descriptor pointers, strings and callbacks are foreign and trusted
//! only inside this disposable process. No foreign pointer crosses IPC.
use libloading::Library;
use shoal::latency;
use shoal::{
    dsp::{MAX_FRAMES, Rack},
    plugins::*,
};
use std::{
    ffi::{CStr, c_char, c_ulong, c_void},
    fs::File,
    os::fd::AsRawFd,
    path::Path,
};
type Handle = *mut c_void;
type Callback = unsafe extern "C" fn(Handle);
type Lookup = unsafe extern "C" fn(c_ulong) -> *const Raw;
#[repr(C)]
struct Hint {
    flags: i32,
    low: f32,
    high: f32,
}
#[repr(C)]
struct Raw {
    uid: c_ulong,
    label: *const c_char,
    properties: i32,
    name: *const c_char,
    maker: *const c_char,
    copyright: *const c_char,
    count: c_ulong,
    flags: *const i32,
    names: *const *const c_char,
    hints: *const Hint,
    data: *mut c_void,
    create: Option<unsafe extern "C" fn(*const Raw, c_ulong) -> Handle>,
    connect: Option<unsafe extern "C" fn(Handle, c_ulong, *mut f32)>,
    activate: Option<Callback>,
    run: Option<unsafe extern "C" fn(Handle, c_ulong)>,
    add: Option<unsafe extern "C" fn(Handle, c_ulong)>,
    adding_gain: Option<unsafe extern "C" fn(Handle, f32)>,
    deactivate: Option<Callback>,
    cleanup: Option<Callback>,
}
fn port(name: String, flags: i32, h: &Hint) -> Result<Port> {
    if !matches!(flags, 5 | 6 | 9 | 10) {
        return Err("Invalid LADSPA port flags".into());
    }
    let f = h.flags;
    let scale = if f & 8 != 0 { RATE as f32 } else { 1. };
    let toggle = f & 4 != 0;
    let min = if toggle {
        Some(0.)
    } else {
        (f & 1 != 0).then_some(h.low * scale)
    };
    let max = if toggle {
        Some(1.)
    } else {
        (f & 2 != 0).then_some(h.high * scale)
    };
    let (lo, hi) = (min.unwrap_or(0.), max.unwrap_or(1.));
    if !lo.is_finite() || !hi.is_finite() || min.is_some() && max.is_some() && lo > hi {
        return Err("Invalid control range".into());
    }
    let logarithmic = f & 16 != 0;
    let interpolate = |t: f32| {
        if logarithmic && lo > 0. && hi > 0. {
            (lo.ln() * (1. - t) + hi.ln() * t).exp()
        } else {
            lo * (1. - t) + hi * t
        }
    };
    let mut default = match f & 0x3c0 {
        64 => lo,
        128 => interpolate(0.25),
        192 => interpolate(0.5),
        256 => interpolate(0.75),
        320 => hi,
        576 => 1.,
        640 => 100.,
        704 => 440.,
        _ => 0.,
    };
    if let Some(l) = min {
        default = default.max(l)
    }
    if let Some(u) = max {
        default = default.min(u)
    }
    let integer = f & 32 != 0;
    if integer || toggle {
        default = default.round()
    }
    Ok(Port {
        name,
        audio: flags & 8 != 0,
        input: flags & 1 != 0,
        min,
        max,
        default,
        integer,
        toggle,
        logarithmic,
    })
}

struct Module {
    _lib: Library,
    // Keep fd numbers distinct across dlopen calls and verify exactly the
    // file being loaded, even if the original path is replaced.
    _file: File,
    lookup: Lookup,
    hash: String,
}
impl Module {
    fn open(path: &Path, expected: &str) -> Result<Self> {
        let mut file = File::open(path).map_err(|e| e.to_string())?;
        let hash = fingerprint(&mut file)?;
        if hash != expected {
            return Err("Fingerprint changed".into());
        }
        // SAFETY: Constructors also execute in this process. Keep library
        // and file alive until every handle using this descriptor is gone.
        unsafe {
            let lib = Library::new(format!("/proc/self/fd/{}", file.as_raw_fd()))
                .map_err(|e| e.to_string())?;
            let lookup = *lib
                .get::<Lookup>(b"ladspa_descriptor\0")
                .map_err(|e| e.to_string())?;
            Ok(Self {
                _lib: lib,
                _file: file,
                lookup,
                hash,
            })
        }
    }
    fn get(&self, i: usize) -> Result<Option<(&Raw, Descriptor)>> {
        // SAFETY: LADSPA guarantees static, NUL-terminated metadata and
        // count entries in all three tables for the lifetime of the module.
        unsafe {
            let Some(d) = (self.lookup)(i as _).as_ref() else {
                return Ok(None);
            };
            if !(1..=128).contains(&d.count)
                || d.flags.is_null()
                || d.hints.is_null()
                || d.names.is_null()
                || d.run.is_none()
                || d.connect.is_none()
                || d.create.is_none()
                || d.cleanup.is_none()
            {
                return Err("Malformed LADSPA descriptor".into());
            }
            let text = |ptr: *const c_char| -> Result<String> {
                if ptr.is_null() {
                    return Err("Null metadata".into());
                }
                let bytes = CStr::from_ptr(ptr).to_bytes();
                if bytes.len() > 256 {
                    return Err("Oversized metadata".into());
                }
                Ok(String::from_utf8_lossy(bytes).into_owned())
            };
            let mut ports = vec![];
            for j in 0..d.count as usize {
                ports.push(port(
                    text(*d.names.add(j))?,
                    *d.flags.add(j),
                    &*d.hints.add(j),
                )?)
            }
            let meta = Descriptor {
                metadata: None,
                format: "LADSPA".into(),
                uid: d.uid,
                label: text(d.label)?,
                name: text(d.name)?,
                maker: text(d.maker)?,
                sha256: self.hash.clone(),
                ports,
            };
            meta.validate()?;
            Ok(Some((d, meta)))
        }
    }
}
pub fn probe(path: &Path, hash: &str) -> Result<Vec<Descriptor>> {
    let lib = Module::open(path, hash)?;
    let mut out = Vec::new();
    for i in 0..=64 {
        let Some((_, d)) = lib.get(i)? else {
            if out.is_empty() {
                return Err("No descriptors".into());
            }
            return Ok(out);
        };
        if out
            .iter()
            .any(|p: &Descriptor| p.uid == d.uid && p.label == d.label)
        {
            return Err("Duplicate descriptor ID and label".into());
        }
        out.push(d);
    }
    Err("Descriptor limit exceeded".into())
}
pub struct Unit {
    _module: Module,
    handle: Handle,
    run: unsafe extern "C" fn(Handle, c_ulong),
    deactivate: Option<Callback>,
    cleanup: Callback,
    buffers: Vec<Vec<f32>>,
    inputs: Vec<(usize, Option<usize>)>,
    outputs: Vec<(usize, usize)>,
    control_in: Vec<(usize, String)>,
    control_out: Vec<(usize, String)>,
    latency_port: Option<usize>,
}
impl Unit {
    pub(super) fn latency(&self, i: usize) -> u32 {
        latency::sample_count(self.buffers[i][0] as f64)
    }

    pub fn new(path: &Path, inst: &Instance, plan: &Rack) -> Result<Self> {
        inst.validate(plan)?;
        let module = Module::open(path, &inst.plugin.sha256)?;
        let mut found = None;
        for i in 0..64 {
            let Some((d, m)) = module.get(i)? else { break };
            if m == inst.plugin {
                found = Some(d);
                break;
            }
        }
        let raw = found.ok_or("Plugin signature changed")?;
        let mut buffers = vec![];
        let (mut inputs, mut outputs, mut control_in, mut control_out) =
            (vec![], vec![], vec![], vec![]);
        let lane = |id| plan.inputs.iter().position(|p| p.port.id == id).unwrap();
        for (i, p) in inst.plugin.ports.iter().enumerate() {
            let key = format!("p{i}");
            let initial = inst.controls.get(&key).copied().unwrap_or(p.default);
            buffers.push(vec![initial; if p.audio { MAX_FRAMES } else { 1 }]);
            match (p.audio, p.input) {
                (true, true) => inputs.push((i, inst.inputs[inputs.len()].map(lane))),
                (true, false) => outputs.push((i, lane(inst.outputs[outputs.len()]))),
                (false, true) if p.editable() => control_in.push((i, key)),
                (false, false) => control_out.push((i, key)),
                _ => {}
            }
        }
        let (run, deactivate, cleanup) = (raw.run.unwrap(), raw.deactivate, raw.cleanup.unwrap());
        // SAFETY: Every port gets its own fixed allocation, never resized
        // or shared with a second instance. Call order follows LADSPA 1.1.
        let handle = unsafe {
            let h = raw.create.unwrap()(raw, RATE as _);
            if h.is_null() {
                return Err("Plugin rejected 48 kHz".into());
            }
            for (i, b) in buffers.iter_mut().enumerate() {
                raw.connect.unwrap()(h, i as _, b.as_mut_ptr())
            }
            if let Some(start) = raw.activate {
                start(h)
            }
            h
        };
        Ok(Self {
            _module: module,
            handle,
            run,
            deactivate,
            cleanup,
            buffers,
            inputs,
            outputs,
            control_in,
            control_out,
            latency_port: latency::control(inst, None),
        })
    }
    pub fn set(&mut self, inst: &Instance) {
        for (i, key) in &self.control_in {
            self.buffers[*i][0] = inst.controls[key]
        }
    }
    pub fn readings(&self) -> std::collections::BTreeMap<String, f32> {
        self.control_out
            .iter()
            .filter(|(i, _)| self.buffers[*i][0].is_finite())
            .map(|(i, k)| (k.clone(), self.buffers[*i][0]))
            .collect()
    }
    pub fn process(
        &mut self,
        lanes: &mut [Vec<f32>],
        n: usize,
    ) -> std::result::Result<u64, &'static str> {
        assert!((1..=MAX_FRAMES).contains(&n));
        for &(i, lane) in &self.inputs {
            let input = &mut self.buffers[i][..n];
            if let Some(index) = lane {
                input.copy_from_slice(&lanes[index][..n]);
            } else {
                input.fill(0.)
            }
        }
        for &(i, _) in &self.outputs {
            self.buffers[i][..n].fill(f32::NAN)
        }
        // SAFETY: live instance, single owner, count bounded by each plane.
        let start = std::time::Instant::now();
        unsafe { (self.run)(self.handle, n as _) }
        let elapsed = start.elapsed().as_nanos() as u64;
        for &(i, lane) in &self.outputs {
            let output = &self.buffers[i][..n];
            if !output.iter().all(|v| v.is_finite()) {
                return Err(crate::INVALID_AUDIO);
            }
            lanes[lane][..n].copy_from_slice(output);
        }
        if self
            .control_out
            .iter()
            .any(|(i, _)| Some(*i) != self.latency_port && !self.buffers[*i][0].is_finite())
        {
            return Err("Invalid control output");
        }
        Ok(elapsed)
    }
}
impl Drop for Unit {
    fn drop(&mut self) {
        // SAFETY: unique handle, buffers and module still owned during Drop.
        unsafe {
            if let Some(stop) = self.deactivate {
                stop(self.handle)
            }
            (self.cleanup)(self.handle)
        }
    }
}
