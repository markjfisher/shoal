// The only producer of these events is the worker's private host registry.
// Opaque streams travel once, never on the public telemetry subscription.
use super::*;
use std::ffi::CStr;

unsafe extern "C" {
    fn fx_live_release(id: *const c_char, program: u64, edit: u64) -> bool;
    fn fx_live_report(id: *const c_char) -> *const c_char;
    fn fx_live_set(id: *const c_char, program: u64, edit: u64, port: i32, value: f32) -> bool;
}
#[derive(Default)]
pub(super) struct Trial {
    pub enabled: bool,
    pub reply: Option<(u64, bool)>,
}
impl Owner {
    fn identity(&self) -> Option<CString> {
        let j = &self.request.job;
        let [p] = j.processors.as_slice() else {
            return None;
        };
        if !self.trial.enabled
            || j.network.is_none()
            || !j.plan.midi.as_ref()?.instrument
            || p.plugin.format != "VST3"
            || !p.plugin.metadata.as_ref()?.midi
            || p.plugin.metadata.as_ref()?.editor != Some(true)
        {
            return None;
        }
        CString::new(format!("{}:{}", p.id, p.plugin.sha256)).ok()
    }
    pub(super) fn command(&mut self, v: Value) {
        let accepted = (|| {
            let id = self.identity()?;
            if v["generation"] != self.request.job.generation {
                return None;
            }
            if let Some(snapshot) = v.get("release") {
                if self.applied != self.request.sequence || !self.next.is_empty() {
                    return None;
                }
                let s: shoal::plugins::Snapshot = serde_json::from_value(snapshot.clone()).ok()?;
                let p = &mut self.request.job.processors[0];
                p.plugin.check_snapshot(&s.controls, &s.state).ok()?;
                // SAFETY: same checked owner and control thread as fx_live_set.
                if !unsafe {
                    fx_live_release(id.as_ptr(), v["program"].as_u64()?, v["edit"].as_u64()?)
                } {
                    return None;
                }
                p.controls = s.controls;
                p.state = s.state;
                return Some(true);
            }
            if v["check"] == true {
                return Some(true);
            }
            let port = usize::try_from(v["port"].as_u64()?).ok()?;
            let d = &self.request.job.processors[0].plugin;
            let x = v["value"].as_f64()? as f32;
            if port >= d.ports.len() || !d.editable(port) || !d.valid(port, x) {
                return None;
            }
            // SAFETY: control thread, checked input and a live C string.
            Some(unsafe {
                fx_live_set(
                    id.as_ptr(),
                    v["program"].as_u64()?,
                    v["edit"].as_u64()?,
                    port as i32,
                    x,
                )
            })
        })()
        .unwrap_or(false);
        self.trial.reply = Some((v["serial"].as_u64().unwrap_or_default(), accepted));
    }
    pub(super) fn report(&mut self, frame: &mut Value) {
        if let Some(reply) = self.trial.reply.take() {
            frame["answer"] = json!(reply);
        }
        let id = self.identity();
        // SAFETY: null clears eligibility, otherwise the CString lives until
        // the main thread copies the result before any other host call.
        let ptr = unsafe { fx_live_report(id.as_ref().map_or(std::ptr::null(), |id| id.as_ptr())) };
        if let Some(id) = id
            && !ptr.is_null()
        {
            let mut data: Value = serde_json::from_slice(unsafe { CStr::from_ptr(ptr) }.to_bytes())
                .unwrap_or_default();
            data["identity"] = json!(id.to_str().unwrap());
            frame["live_patch"] = data;
        }
    }
}
