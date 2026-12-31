use super::*;
use crate::gui::files::Browser;
use std::{
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

#[derive(Default)]
pub(super) struct Export {
    chooser: Option<Browser>,
    path: Option<String>,
    writing: Option<std::thread::JoinHandle<io::Result<()>>>,
    status: String,
}
impl Export {
    pub fn button(&mut self, ui: &mut Ui) {
        if ui
            .add_enabled(
                self.chooser.is_none() && self.writing.is_none(),
                Button::new("Export CSV…"),
            )
            .on_hover_text(
                "Export all retained samples and events, including live samples while paused",
            )
            .clicked()
        {
            self.status.clear();
            match Browser::performance() {
                Ok(b) => self.chooser = Some(b),
                Err(e) => {
                    self.status = e;
                    self.path = Some(String::new());
                }
            }
        }
    }
    pub fn poll(&mut self, ui: &mut Ui, history: &Shared<History>) {
        let mut save = None;
        if let Some(b) = &mut self.chooser {
            match b.poll(ui.ctx()) {
                Ok(None) => {}
                result => {
                    self.chooser = None;
                    match result {
                        Ok(Some(path)) if !path.is_empty() => save = Some(path),
                        Err(e) => self.status = e,
                        _ => {}
                    }
                }
            }
        }
        if let Some(path) = &mut self.path {
            let mut done = false;
            ui.horizontal(|ui| {
                ui.text_edit_singleline(path);
                if ui
                    .add_enabled(Path::new(path).is_absolute(), Button::new("Save CSV"))
                    .clicked()
                {
                    save = Some(path.clone());
                    done = true;
                }
                if ui.button("Cancel").clicked() {
                    done = true;
                }
            });
            if done {
                self.path = None;
                self.status.clear();
            }
        }
        if let Some(path) = save {
            let snapshot = history.lock().unwrap().clone();
            self.status = "Exporting…".into();
            self.writing = Some(std::thread::spawn(move || {
                let mut f = io::BufWriter::new(
                    fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .mode(0o600)
                        .open(path)?,
                );
                write_csv(&mut f, &snapshot)?;
                f.flush()
            }));
        }
        if self.writing.as_ref().is_some_and(|j| j.is_finished()) {
            self.status = match self.writing.take().unwrap().join() {
                Ok(Ok(())) => "History exported".into(),
                Ok(Err(e)) if e.kind() == io::ErrorKind::AlreadyExists => {
                    "File already exists. Choose a new name.".into()
                }
                _ => "Could not export history. Check the destination.".into(),
            };
        }
        if self.writing.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        if !self.status.is_empty() {
            ui.small(&self.status);
        }
    }
}

fn field(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}
fn num(n: Option<impl ToString>) -> String {
    n.map(|x| x.to_string()).unwrap_or_default()
}
pub(super) fn write_csv(mut out: impl Write, h: &History) -> io::Result<()> {
    writeln!(
        out,
        "kind,unix_ms,elapsed_ms,event,session,session_id,revision,service_instance,cpu_scope,service_cpu_pct,gui_cpu_pct,engine_cpu_pct,meter_cpu_pct,taps,rack_meters,rack_id,rack_name,generation,state,rack_cpu_pct,host_cpu_pct,bridge_cpu_pct,rate_hz,quantum_frames,peak_ms,budget_ms,late_count,xrun_count"
    )?;
    let time = |t: Stamp| {
        format!(
            "{},{}",
            t.unix_ms,
            t.at.duration_since(h.origin).as_millis()
        )
    };
    for s in &h.samples {
        let base = format!(
            "sample,{},,{},{},{},{},{},{},{},{},{},{},{}",
            time(s.stamp),
            field(&s.session),
            field(&s.uuid),
            s.revision,
            field(&s.instance),
            if s.unit { "unit" } else { "engine+racks" },
            num(s.cpu[0]),
            num(s.cpu[1]),
            num(s.engine),
            num(s.meter_cpu),
            s.taps,
            s.rack_meters
        );
        if s.racks.is_empty() {
            writeln!(out, "{base}{}", ",".repeat(13))?;
        }
        for r in &s.racks {
            write!(
                out,
                "{base},{},{},{},{},{},{},{}",
                field(&r.id),
                field(&r.name),
                num(r.generation),
                field(&r.state),
                num(r.cpu),
                num(r.host),
                num(r.bridged)
            )?;
            if let Some(t) = r.timing {
                writeln!(
                    out,
                    ",{},{},{},{},{},{}",
                    t.rate, t.frames, t.peak_ms, t.budget_ms, t.late, t.xruns
                )?;
            } else {
                writeln!(out, ",,,,,,")?;
            }
        }
    }
    for e in &h.events {
        writeln!(
            out,
            "{},{},{}{}",
            e.kind,
            time(e.stamp),
            field(&e.label),
            ",".repeat(24)
        )?;
    }
    Ok(())
}
