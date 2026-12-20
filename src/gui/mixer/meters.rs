//! QA-only diagnostic stream. Never supply synthetic data to worker status.
use super::*;
use crate::{
    gui::{managed::Attachment, racks::Worker},
    service::ipc,
};
use serde_json::{Value, json};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Latest {
    waiting: Option<(Instant, Value)>,
    skipped: u64,
}
pub(crate) struct Panel {
    slot: Arc<Mutex<Latest>>,
    last: Option<(Instant, Value)>,
    pub shown: Value,
}
impl Panel {
    pub fn new(ctx: &Context, a: &Attachment) -> Self {
        let slot = Arc::new(Mutex::new(Latest::default()));
        let weak = Arc::downgrade(&slot);
        let request = a.authority.message("offline-watch", None, None, false);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = ipc::exchange(request, |v| {
                let state = weak.upgrade().ok_or("Disconnected")?;
                let mut data = state.lock().unwrap();
                if data.waiting.replace((Instant::now(), v)).is_some() {
                    data.skipped += 1
                }
                ctx.request_repaint();
                Ok(())
            });
            if let Some(state) = weak.upgrade() {
                state.lock().unwrap().waiting = Some((Instant::now(), Value::Null));
                ctx.request_repaint();
            }
        });
        Self {
            slot,
            last: None,
            shown: Value::Null,
        }
    }
    pub fn show(&mut self, ui: &mut Ui, state: &State, w: &Worker, plan: &Rack, current: bool) {
        let skipped = {
            let mut data = self.slot.lock().unwrap();
            if let Some(frame) = data.waiting.take() {
                self.last = Some(frame)
            }
            data.skipped
        };
        ui.ctx().request_repaint_after(Duration::from_millis(500));
        let stamp = json!({"instance":state.data["instance"],"generation":w.generation,"revision":state.doc.revision,"ticket":w.transient.as_ref().map(|t|&t.ticket)});
        self.shown = Value::Null;
        Frame::new()
            .fill(PANEL)
            .inner_margin(12.)
            .corner_radius(6)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.colored_label(
                    GOLD,
                    "OFFLINE TEST   /   Synthetic input · 100 ms windows · no audio output",
                );
                let Some((_, v)) = self.last.as_ref().filter(|(at, v)| {
                    current
                        && w.binding.is_some()
                        && at.elapsed() < Duration::from_millis(500)
                        && v["rack"] == plan.id.to_string()
                        && v["source"] == "offline"
                        && v["stamp"] == stamp
                        && v["report"]["offline"] == true
                        && v["report"]["generation"] == stamp["generation"]
                }) else {
                    ui.colored_label(DIM, "No current offline telemetry");
                    return;
                };
                self.shown = v.clone();
                self.shown["ui_skipped"] = json!(skipped);
                let report = &v["report"];
                if !report["first_failure"].is_null() {
                    let first = &report["first_failure"];
                    ui.colored_label(
                        Color32::LIGHT_RED,
                        format!(
                            "Faulted silence · {} at block {}, sample {} · {} failed blocks",
                            first[2].as_str().unwrap_or("fault"),
                            first[0],
                            first[1],
                            report["failed_blocks"]
                        ),
                    );
                    ui.label("Latched stop · verify the cause before explicit restart");
                    return;
                }
                if report["invalid_inputs"] != 0 || report["invalid_outputs"] != 0 {
                    ui.colored_label(
                        Color32::LIGHT_RED,
                        format!(
                            "Non-finite samples silenced · Input {}   /   Arithmetic {}",
                            report["invalid_inputs"], report["invalid_outputs"]
                        ),
                    );
                }
                let scene = match report["scene"].as_str() {
                    Some("disconnected") => "Input 1 disconnected",
                    Some("silence") => "Digital silence",
                    Some("impulse") => "Signed impulses",
                    Some("invalid") => "Non-finite input",
                    _ => "Test tones",
                };
                ui.label(format!(
                    "{}   /   Window {}   ·   Accepted {}   /   Applied {}   /   Ramp complete {}",
                    scene,
                    report["meters"]["window"],
                    report["accepted"],
                    report["applied"][0],
                    report["settled"][0]
                ));
                ScrollArea::vertical()
                    .id_salt("test levels")
                    .max_height(120.)
                    .show(ui, |ui| {
                        ui.columns(2, |cols| {
                            for (i, x) in plan.inputs.iter().enumerate() {
                                lane(
                                    &mut cols[0],
                                    &x.port.label,
                                    &report["meters"]["inputs"][i],
                                    false,
                                );
                            }
                            for (i, x) in plan.outputs.iter().enumerate() {
                                lane(
                                    &mut cols[1],
                                    &destination(plan, i),
                                    &report["meters"]["outputs"][i],
                                    x.mute,
                                );
                            }
                        });
                    });
            });
    }
}
fn lane(ui: &mut Ui, name: &str, v: &Value, muted: bool) {
    let (Some(peak), Some(rms), Some(hold)) =
        (v["peak"].as_f64(), v["rms"].as_f64(), v["hold"].as_f64())
    else {
        ui.label("Unavailable");
        return;
    };
    let color = if v["over_range"] == true {
        Color32::LIGHT_RED
    } else {
        MINT
    };
    let suffix = if muted {
        " · muted"
    } else if v["over_range"] == true {
        " · OVER"
    } else {
        ""
    };
    ui.add(
        Label::new(
            RichText::new(format!(
                "{name}{suffix}   /   Peak {peak:.3}   RMS {rms:.3}   Hold {hold:.3}"
            ))
            .color(color),
        )
        .truncate(),
    );
    ui.add(
        ProgressBar::new(peak.min(1.) as f32)
            .fill(color)
            .desired_height(5.),
    );
}
