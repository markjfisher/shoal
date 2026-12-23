//! A one-shot helper owns the temporary PipeWire clients. No signal is sent
//! during preview. Closing the panel also cancels an in-flight measurement.
use super::*;
use std::{
    io::Read,
    os::{fd::OwnedFd, unix::net::UnixStream},
    path::Path,
    process::{Child, Command, Stdio},
};
#[derive(Default)]
pub(super) struct Probe {
    pins: [Option<(Token, u64)>; 2],
    preview: bool,
    running: Option<(Child, Instant)>,
    result: Option<Result<String, String>>,
}
impl Drop for Probe {
    fn drop(&mut self) {
        self.cancel();
    }
}
impl Probe {
    fn cancel(&mut self) {
        if let Some((mut proc, _)) = self.running.take() {
            let _ = proc.kill();
            std::thread::spawn(move || {
                let _ = proc.wait();
            });
        }
    }
    fn start(&mut self, path: &Path) -> std::io::Result<()> {
        let socket = UnixStream::connect(path)?;
        socket.set_nonblocking(true)?;
        let mut cmd = Command::new(std::env::current_exe()?.with_file_name("shoal-ladspa"));
        cmd.arg("measure");
        for (token, serial) in self.pins.iter().flatten() {
            cmd.arg(token.id.to_string()).arg(serial.to_string());
        }
        let child = cmd
            .stdin(Stdio::from(OwnedFd::from(socket)))
            .stdout(Stdio::piped())
            .env("SHOAL_STUDIO_PARENT", std::process::id().to_string())
            .spawn()?;
        self.running = Some((child, Instant::now()));
        Ok(())
    }
    fn read(child: &mut Child) -> Result<String, String> {
        let mut text = String::new();
        child
            .stdout
            .take()
            .unwrap()
            .take(4096)
            .read_to_string(&mut text)
            .map_err(|e| e.to_string())?;
        let v: serde_json::Value = serde_json::from_str(&text)
            .map_err(|_| "Probe stopped before returning a measurement")?;
        if let Some(msg) = v["error"].as_str() {
            return Err(msg.into());
        }
        let frames = v["frames"].as_u64().ok_or("Incomplete result")?;
        let rate = v["rate"]
            .as_u64()
            .filter(|x| *x > 0)
            .ok_or("Unknown rate")?;
        let hint = |key: &str| {
            v[key]
                .as_f64()
                .filter(|x| *x >= 0.)
                .map_or_else(|| "unknown".into(), |x| format!("{x:.2} ms"))
        };
        Ok(format!(
            "{frames} frames · {:.3} ms   |   spread {} frames · correlation {:.2}\n{rate} Hz · {} frames/cycle · driver #{}\nPipeWire minimum buffering estimates · send {} · return {}",
            frames as f64 * 1000. / rate as f64,
            v["spread"],
            v["confidence"].as_f64().unwrap_or(0.),
            v["quantum"],
            v["driver"],
            hint("send"),
            hint("receive")
        ))
    }
    pub fn draw(&mut self, ui: &mut Ui, g: &Graph, path: &Path, edit: bool) {
        if !edit {
            self.cancel();
            self.preview = false;
            ui.label("Enable editing to send a test signal.");
            return;
        }
        let mut valid = true;
        for (i, label) in ["Send into", "Observe at"].iter().enumerate() {
            let mut options = vec![];
            for card in &g.cards {
                let node = friendly(g, card);
                for p in if i == 0 { &card.inputs } else { &card.outputs } {
                    if let (
                        Some(serial),
                        Facts::Port {
                            media: Some(crate::model::Media::Audio),
                            name,
                            ..
                        },
                    ) = (p.record.serial, &p.record.facts)
                    {
                        options.push((
                            (p.key, serial),
                            format!(
                                "{node} · {} #{}",
                                name.as_deref().unwrap_or("Audio"),
                                p.key.id
                            ),
                        ))
                    }
                }
            }
            let selected = options.iter().find(|o| Some(o.0) == self.pins[i]);
            valid &= selected.is_some();
            ui.horizontal(|ui| {
                ui.set_min_width(90.);
                ui.label(*label);
                ui.add_enabled_ui(self.running.is_none(), |ui| {
                    ComboBox::from_id_salt(label)
                        .selected_text(selected.map_or("Choose audio port", |o| &o.1))
                        .width(404.)
                        .show_ui(ui, |ui| {
                            for (key, name) in &options {
                                if ui
                                    .selectable_value(&mut self.pins[i], Some(*key), name)
                                    .changed()
                                {
                                    self.preview = false;
                                    self.result = None;
                                }
                            }
                        });
                });
            });
        }
        if !valid {
            self.cancel();
            self.preview = false;
            self.result = None;
        }
        if let Some((child, at)) = &mut self.running {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
            if let Ok(Some(_)) = child.try_wait() {
                self.result = Some(Self::read(child));
                self.running = None;
            } else if at.elapsed() > Duration::from_secs(10) {
                self.cancel();
                self.result = Some(Err("Measurement timed out".into()));
            } else {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Measuring path…");
                    if ui.button("Cancel").clicked() {
                        self.cancel()
                    }
                });
            }
        } else if self.preview {
            ui.colored_label(GOLD,"Three short noise bursts at −48 dBFS will enter the selected input and all downstream sends. Lower monitoring levels first.");
            ui.label("Use a quiet route. Hardware needs a physical return. Temporary links close automatically. No recording is saved.");
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    self.preview = false
                }
                if ui.button("Send test signal").clicked() {
                    self.preview = false;
                    if let Err(e) = self.start(path) {
                        self.result = Some(Err(e.to_string()))
                    }
                }
            });
        } else if ui.add_enabled(valid, Button::new("Review path…")).clicked() {
            self.preview = true;
            self.result = None;
        }
        if let Some(result) = &self.result {
            match result {
                Ok(text) => ui.colored_label(MINT, text),
                Err(msg) => ui.colored_label(GOLD, msg),
            };
        }
    }
}
