//! A presentation overlay only. The document used for exports, duplication
//! and structural editing always remains the verified session.
use super::*;

#[derive(Default)]
pub(super) struct Live {
    pub(super) row: Value,
    recovery: Value,
    recovery_error: Value,
    damaged: Value,
    values: std::collections::BTreeMap<String, f32>,
}

impl Live {
    pub(super) fn refresh(&mut self, s: &State, rack: KeyId) {
        let k = rack.to_string();
        self.recovery = s.data["patch_recovery"][&k].clone();
        self.damaged = s.data["damaged_checkpoint"].clone();
        self.recovery_error = s.data["patch_recovery_error"].clone();
        let row = &s.data["patches"][&k];
        if row == &self.row {
            return;
        }
        self.row = row.clone();
        self.values.clear();
        if let Some(xs) = s.data["live_controls"][&k].as_array()
            && let Some(t) = s
                .doc
                .chains
                .iter()
                .flatten()
                .find(|c| c.rack == rack)
                .and_then(|c| c.processors.first())
                .filter(|t| row["id"] == t.id.to_string() && xs.len() == t.controls.len())
        {
            self.values.extend(
                t.controls
                    .keys()
                    .cloned()
                    .zip(xs.iter().map(|x| x.as_f64().unwrap() as f32)),
            );
        }
    }
    pub(super) fn raw(&self, t: &Instance, key: &str) -> f32 {
        if self.row["id"] == t.id.to_string()
            && let Some(x) = self.values.get(key)
        {
            return *x;
        }
        t.controls[key]
    }
    pub(super) fn status(&self, ui: &mut Ui, p: &mut Patchbay, rack: KeyId, ready: bool) {
        let mut request = |token: &str, discard: bool| {
            let arg = json!({"patch_recovery":{"rack":rack,"token":token,"discard":discard}});
            p.managed.as_mut().unwrap().action = Some(("rack-plugin", arg.to_string(), false));
        };
        let row = &self.row;
        if let Some(error) = self.recovery_error.as_str() {
            ui.colored_label(GOLD, format!("Patch recovery · {error}"));
            if let Some(token) = self.damaged.as_str()
                && ui
                    .add_enabled(ready, Button::new("Discard damaged recovery file"))
                    .clicked()
            {
                request(token, true);
            }
        }
        if row.is_null() {
            if let Some(token) = self.recovery["token"].as_str() {
                let available = self.recovery["available"] == true;
                ui.colored_label(
                    GOLD,
                    if available {
                        "Unverified patch available · using verified session"
                    } else {
                        "Recovery copy is outdated or invalid"
                    },
                );
                ui.horizontal_wrapped(|ui| {
                    if available
                        && ui
                            .add_enabled(ready, Button::new("Verify and recover"))
                            .clicked()
                    {
                        request(token, false);
                    }
                    if ui.add_enabled(ready, Button::new("Discard copy")).clicked() {
                        request(token, true);
                    }
                });
            }
            return;
        }
        if row["saved"] == true {
            ui.label("Live · verified and saved");
            return;
        }
        if let Some(error) = row["write_error"].as_str() {
            ui.colored_label(GOLD, format!("Checkpoint failed · {error}"));
        }
        let copy = if row["checkpoint"] == true {
            "Recovery copy synced"
        } else {
            "Latest changes unsynced"
        };
        if let Some(reason) = row["error"].as_str() {
            ui.colored_label(GOLD, format!("{copy} · {reason}"));
            if ready && row["valid"] == true && ui.button("Retry verification").clicked() {
                self.send(p, rack, json!({"retry":true}));
            }
        } else if row["capturing"] == true {
            ui.colored_label(GOLD, "Capturing patch · unsynced");
        } else if row["busy"] == true {
            ui.colored_label(GOLD, "Live · awaiting confirmation");
        } else {
            ui.colored_label(GOLD, format!("Live · {copy} · verification pending"));
        }
    }
    pub(super) fn send(&self, p: &mut Patchbay, rack: KeyId, mut args: Value) {
        for k in ["generation", "id", "program", "edit"] {
            args[k] = self.row[k].clone();
        }
        args["rack"] = json!(rack);
        p.managed.as_mut().unwrap().action =
            Some(("rack-plugin", json!({"live_patch":args}).to_string(), false));
    }
}
