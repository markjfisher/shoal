//! A presentation overlay only. The document used for exports, duplication
//! and structural editing always remains the verified session.
use super::*;

#[derive(Default)]
pub(super) struct Live {
    pub(super) row: Value,
    values: std::collections::BTreeMap<String, f32>,
}

impl Live {
    pub(super) fn refresh(&mut self, s: &State, rack: KeyId) {
        let k = rack.to_string();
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
        let row = &self.row;
        if row.is_null() {
            return;
        }
        if let Some(reason) = row["error"].as_str() {
            ui.colored_label(GOLD, format!("Volatile · {reason}"));
            if ready && row["valid"] == true && ui.button("Retry verification").clicked() {
                self.send(p, rack, json!({"retry":true}));
            }
        } else if row["capturing"] == true {
            ui.colored_label(GOLD, "Capturing patch · volatile");
        } else if row["busy"] == true {
            ui.colored_label(GOLD, "Live · awaiting confirmation");
        } else if row["saved"] == true {
            ui.label("Live · verified and saved");
        } else {
            ui.colored_label(GOLD, "Live · volatile until verified and saved");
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
