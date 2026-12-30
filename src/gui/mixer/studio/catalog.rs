//! One background request at a time. Never assemble pages across scans.
use super::*;
use crate::gui::managed::Authority;
use shoal::plugins::{CATALOG_ENTRIES, CatalogRow, Descriptor};
use std::sync::mpsc;

pub(super) fn path(state: &State, t: &Instance) -> Result<std::path::PathBuf, String> {
    let binding = &state.data["studio"]["bindings"][t.id.to_string()];
    binding["path"].as_str().map(Into::into).ok_or_else(|| {
        binding["error"]
            .as_str()
            .unwrap_or("Plugin discovery pending")
            .into()
    })
}

pub(super) struct Row {
    pub info: CatalogRow,
    pub search: String,
    pub text: String,
}
impl From<CatalogRow> for Row {
    fn from(d: CatalogRow) -> Self {
        let alias = if d.label.starts_with("noise_suppressor_") {
            "RNNoise"
        } else {
            ""
        };
        let search =
            format!("{} {} {} {} {}", d.name, d.label, d.maker, alias, d.format).to_lowercase();
        let text = format!(
            "{}   {alias}{}{}{}  {}    /    {} to {}    ·    {}\n{}    ·    {}",
            d.format,
            if d.midi { " · MIDI input" } else { "" },
            if d.editor { " · Native editor" } else { "" },
            if d.ambiguous { " · Ambiguous" } else { "" },
            d.name,
            d.inputs,
            d.outputs,
            d.label,
            d.maker,
            d.path.display()
        );
        Self {
            info: d,
            search,
            text,
        }
    }
}

enum Response {
    Index(Vec<Row>),
    Plugin(usize, Descriptor),
}
type Reply = Result<Response, String>;
#[derive(Default)]
pub(super) struct Browser {
    generation: String,
    pub rows: Arc<Vec<Row>>,
    pending: Option<mpsc::Receiver<Reply>>,
    pub selected: Option<usize>,
    error: Option<String>,
}
impl Browser {
    pub fn refresh(
        &mut self,
        ui: &mut Ui,
        p: &Patchbay,
        meta: &Value,
        candidate: &mut Option<Instance>,
    ) -> Option<Descriptor> {
        let generation = meta["generation"].as_str().unwrap_or_default();
        if generation != self.generation {
            *candidate = None;
            *self = Self {
                generation: generation.into(),
                ..Self::default()
            };
        }
        if generation.is_empty() {
            return None;
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(50));
                    return None;
                }
                result => {
                    self.pending = None;
                    match result.unwrap_or_else(|_| Err("Catalogue request interrupted".into())) {
                        Ok(Response::Index(rows)) => self.rows = Arc::new(rows),
                        Ok(Response::Plugin(n, d)) => {
                            if self.selected == Some(n)
                                && self.rows.get(n).is_some_and(|row| {
                                    let i = &row.info;
                                    !i.ambiguous
                                        && i.format == d.format
                                        && i.label == d.label
                                        && i.uid == d.uid
                                        && i.sha256 == d.sha256
                                })
                            {
                                return Some(d);
                            }
                            self.error = Some(
                                "Catalogue selection changed · reload and select again".into(),
                            );
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
            }
        }
        if let Some(e) = &self.error {
            ui.colored_label(GOLD, e);
            if ui.button("Reload catalogue").clicked() {
                *self = Self::default();
                *candidate = None;
            }
        } else if self.rows.is_empty() && meta["count"].as_u64().unwrap_or(0) > 0 {
            self.request(ui, p, None);
        }
        None
    }
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn request(&mut self, ui: &Ui, p: &Patchbay, selection: Option<usize>) {
        if self.busy() {
            return;
        }
        let Some(a) = &p.managed else { return };
        self.error = None;
        self.selected = selection;
        let op = if selection.is_some() {
            "catalog-descriptor"
        } else {
            "catalog-index"
        };
        let mut msg = a
            .authority
            .message(op, None, Some(self.generation.clone()), false);
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ui.ctx().clone();
        std::thread::spawn(move || {
            let mut run = || -> Reply {
                let mut rows = Vec::new();
                loop {
                    let offset = selection.unwrap_or(rows.len());
                    msg.argument = Some(offset.to_string());
                    let mut v = Authority::call(msg.clone())?;
                    if v["generation"].as_str() != msg.expect.as_deref() || v["offset"] != offset {
                        return Err("Catalogue changed".into());
                    }
                    if let Some(n) = selection {
                        let d = serde_json::from_value(v["descriptor"].take())
                            .map_err(|e| e.to_string())?;
                        return Ok(Response::Plugin(n, d));
                    }
                    let page: Vec<CatalogRow> =
                        serde_json::from_value(v["rows"].take()).map_err(|e| e.to_string())?;
                    if rows.len() + page.len() > CATALOG_ENTRIES {
                        return Err("Catalogue index too large".into());
                    }
                    if page.is_empty() {
                        return Err("Incomplete catalogue index".into());
                    }
                    rows.extend(page.into_iter().map(Row::from));
                    if v["count"] == rows.len() {
                        return Ok(Response::Index(rows));
                    }
                }
            };
            let _ = tx.send(run());
            ctx.request_repaint();
        });
    }
}
