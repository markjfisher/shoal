//! GUI-session sampler and independent native viewport. Only the sampler
//! reads process counters. The renderer consumes bounded immutable samples.
mod csv;
mod history;
use super::*;
use crate::gui::managed::Authority;
use history::{History, Stamp};
use std::sync::{Arc, Mutex};
#[cfg(feature = "production")]
mod measure;
use crate::gui::{
    canvas::{BG, GOLD},
    managed::State,
};
use std::{
    collections::{HashMap, VecDeque},
    fs,
    time::{Duration, Instant},
};

pub(super) fn id() -> ViewportId {
    ViewportId::from_hash_of("shoal.performance")
}
const STEP: Duration = Duration::from_secs(1);
const WINDOW: Duration = Duration::from_secs(15 * 60);
const BLUE: Color32 = Color32::from_rgb(117, 182, 255);
type Shared<T> = Arc<Mutex<T>>;
#[derive(Default)]
pub(super) struct Performance {
    pub open: bool,
    source: Option<Shared<Option<Source>>>,
    history: Shared<History>,
    panel: Shared<Panel>,
    size: Option<Vec2>,
}

#[derive(Default)]
struct Panel {
    closed: bool,
    size: Option<Vec2>,
    paused: Option<History>,
    offset: f64,
    all: bool,
    marker: String,
    confirm: bool,
    export: csv::Export,
    #[cfg(feature = "production")]
    probe: measure::Probe,
    #[cfg(feature = "production")]
    measuring: bool,
}

#[derive(Clone)]
struct Source {
    state: Arc<State>,
    reports: Option<meters::Reports>,
    authority: Authority,
    taps: Vec<u32>,
    rack_meters: usize,
}

#[derive(Default)]
struct Sampler {
    instance: String,
    counters: VecDeque<(Instant, HashMap<u32, Counter>)>,
}

struct Sample {
    stamp: Stamp,
    instance: String,
    session: String,
    uuid: String,
    revision: u64,
    cpu: [Option<f64>; 2],
    unit: bool,
    racks: Vec<Row>,
    engine: Option<f64>,
    taps: usize,
    meter_cpu: Option<f64>,
    rack_meters: usize,
}

struct Row {
    id: String,
    generation: Option<u64>,
    state: String,
    name: String,
    cpu: Option<f64>,
    host: Option<f64>,
    bridged: Option<f64>,
    timing: Option<Timing>,
}

#[derive(Clone, Copy)]
struct Timing {
    rate: u64,
    frames: u64,
    peak_ms: f64,
    budget_ms: f64,
    xruns: u64,
    late: u64,
}

impl Timing {
    fn read(report: &serde_json::Value) -> Option<Self> {
        let rate = report["rate"].as_u64()?;
        let frames = report["progress"]["last"]["duration"].as_u64()?;
        if rate == 0 || frames == 0 {
            return None;
        }
        Some(Self {
            rate,
            frames,
            peak_ms: report["peak_render_ns"].as_u64()? as f64 / 1e6,
            budget_ms: frames as f64 * 1000. / rate as f64,
            xruns: report["progress"]["xruns"].as_u64()?,
            late: report["late"].as_u64()?,
        })
    }
}

#[derive(Clone, Copy)]
struct Counter {
    born: u64,
    seconds: f64,
}

impl Counter {
    fn parse(stat: &str, hz: u64) -> Option<Self> {
        // comm can contain spaces and closing parentheses. First field here is #3.
        let mut fields = stat.rsplit_once(')')?.1.split_whitespace();
        let user = fields.nth(11)?.parse::<u64>().ok()?;
        let system = fields.next()?.parse::<u64>().ok()?;
        let born = fields.nth(6)?.parse().ok()?;
        Some(Self {
            born,
            seconds: (user + system) as f64 / hz as f64,
        })
    }
    fn read(pid: u32, thread: bool) -> Option<Self> {
        let path = if thread {
            format!("/proc/self/task/{pid}")
        } else {
            format!("/proc/{pid}")
        };
        let mut counter = Self::parse(
            &fs::read_to_string(format!("{path}/stat")).ok()?,
            rustix::param::clock_ticks_per_second(),
        )?;
        if thread {
            // Taps are often below the granularity of one scheduler tick.
            let stat = fs::read_to_string(format!("{path}/schedstat")).ok()?;
            counter.seconds = stat.split_whitespace().next()?.parse::<u64>().ok()? as f64 / 1e9;
        }
        Some(counter)
    }
    // Only use a dedicated Shoal unit. A manual launch can share its
    // cgroup with a shell, the GUI or unrelated desktop processes.
    fn unit(pid: u32) -> Option<Self> {
        let group = fs::read_to_string(format!("/proc/{pid}/cgroup")).ok()?;
        let relative = group.trim().strip_prefix("0::/")?;
        if !relative.ends_with("/shoal.service") || relative.contains("..") {
            return None;
        }
        let stat = fs::read_to_string(format!("/sys/fs/cgroup/{relative}/cpu.stat")).ok()?;
        let micros = stat
            .lines()
            .find_map(|l| l.strip_prefix("usage_usec "))?
            .parse::<u64>()
            .ok()?;
        Some(Self {
            born: pid.into(),
            seconds: micros as f64 / 1e6,
        })
    }
    fn percent(self, old: Self, elapsed: f64) -> Option<f64> {
        (old.born == self.born && self.seconds >= old.seconds && elapsed > 0.)
            .then(|| 100. * (self.seconds - old.seconds) / elapsed)
    }
}

// Each Linux task lists its own direct children. Stay within the worker
// rather than scanning every process or charging a shared wineserver to it.
fn bridge_pids(root: &std::path::Path, worker: u32) -> Option<Vec<u32>> {
    let tasks = fs::read_dir(root.join(worker.to_string()).join("task")).ok()?;
    let mut children = Vec::new();
    for task in tasks {
        let list = fs::read_to_string(task.ok()?.path().join("children")).ok()?;
        for pid in list.split_whitespace() {
            children.push(pid.parse::<u32>().ok()?);
        }
    }
    children.sort_unstable();
    children.dedup();
    let mut bridges = Vec::new();
    for pid in children {
        let args = fs::read(root.join(pid.to_string()).join("cmdline")).ok()?;
        let mut args = args.split(|&b| b == 0).filter(|s| !s.is_empty());
        let Some(exe) = args.next() else { continue };
        // Dedicated hosts receive the parent PID as their final argument.
        if matches!(
            exe.rsplit(|&b| b == b'/').next()?,
            b"yabridge-host.exe.so"
                | b"yabridge-host-32.exe.so"
                | b"yabridge-host.exe"
                | b"yabridge-host-32.exe"
        ) && args.next_back() == Some(worker.to_string().as_bytes())
        {
            bridges.push(pid);
        }
    }
    Some(bridges)
}

fn bridge_cpu(pids: &[u32], mut sample: impl FnMut(u32) -> Option<f64>) -> Option<f64> {
    // Prime every counter even if one of the hosts is new this interval.
    let mut total = Some(0.);
    for &pid in pids {
        total = total.zip(sample(pid)).map(|(a, b)| a + b);
    }
    total
}

impl Source {
    fn timings(&self) -> HashMap<String, Timing> {
        let state = &self.state;
        let workers = &state.racks.as_ref().unwrap().workers;
        let extract = |v: &serde_json::Value| {
            workers
                .iter()
                .filter_map(|w| {
                    let id = w.id.to_string();
                    let row = &v["racks"][&id];
                    let report = &row["report"];
                    if v["instance"] != state.data["instance"]
                        || row["stamp"] != state.data["sequence"]
                        || report["source"] != "private-native"
                        || report["generation"].as_u64()? != w.generation?
                    {
                        return None;
                    }
                    Some((id, Timing::read(report)?))
                })
                .collect()
        };
        if let Some(reports) = &self.reports
            && let Some((at, v)) = &*reports.lock().unwrap()
            && at.elapsed() < STEP
            && v["instance"] == state.data["instance"]
        {
            return extract(v);
        }
        if state.diagnostic() && workers.iter().any(|w| w.pid.is_some()) {
            let msg = self.authority.message("performance", None, None, false);
            if let Ok(v) = Authority::call(msg) {
                return extract(&v);
            }
        }
        HashMap::new()
    }
}

impl Sampler {
    fn sample(&mut self, source: &Source) -> Sample {
        let state = &source.state;
        let timings = source.timings();
        let stamp = Stamp::now();
        let now = stamp.at;
        let instance = state.data["instance"].as_str().unwrap_or_default();
        if self.instance != instance
            || self
                .counters
                .back()
                .is_some_and(|(t, _)| now - *t >= 2 * STEP)
        {
            self.counters.clear();
            self.instance = instance.to_owned();
        }
        // Smooth low tick counts over up to five intervals.
        let mut counters = HashMap::new();
        let mut delta = |key, counter: Counter| {
            counters.insert(key, counter);
            let (at, old) = self
                .counters
                .iter()
                .rev()
                .map_while(|(at, map)| {
                    let old = map.get(&key)?;
                    (old.born == counter.born).then_some((*at, *old))
                })
                .last()?;
            counter.percent(old, (now - at).as_secs_f64())
        };
        let pid = state.data["live_studio"]["engine_pid"]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok());
        let unit = pid.and_then(Counter::unit);

        let total = unit.and_then(|v| delta(0, v));
        let mut cpu = |pid, thread| delta(pid, Counter::read(pid, thread)?);
        let gui = cpu(std::process::id(), false);
        let engine = pid.and_then(|pid| cpu(pid, false));
        let mut service = engine;
        let mut meter_cpu = Some(0.);
        for &tid in &source.taps {
            meter_cpu = meter_cpu.zip(cpu(tid, true)).map(|(a, b)| a + b);
        }
        let mut racks = Vec::new();
        for (w, d) in state
            .racks
            .as_ref()
            .unwrap()
            .workers
            .iter()
            .zip(state.doc.racks.iter().flatten())
        {
            let host = w.pid.and_then(|pid| cpu(pid, false));
            let bridged = w
                .pid
                .and_then(|pid| bridge_pids(std::path::Path::new("/proc"), pid))
                .and_then(|pids| bridge_cpu(&pids, |pid| cpu(pid, false)));
            let used = host.zip(bridged).map(|(a, b)| a + b);
            if w.pid.is_some() {
                service = service.zip(used).map(|(a, b)| a + b);
            }
            let id = w.id.to_string();
            let timing = timings.get(&id).copied();
            racks.push(Row {
                id,
                generation: w.generation,
                state: w.state.clone(),
                name: d.name.clone(),
                cpu: used,
                host,
                bridged,
                timing,
            });
        }
        racks.sort_by(|a, b| {
            b.cpu
                .partial_cmp(&a.cpu)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        self.counters.push_back((now, counters));
        if self.counters.len() > 5 {
            self.counters.pop_front();
        }
        Sample {
            stamp,
            instance: self.instance.clone(),
            session: source.authority.name.clone(),
            uuid: state.doc.uuid.clone(),
            revision: state.doc.revision,
            cpu: [if unit.is_some() { total } else { service }, gui],
            unit: unit.is_some(),
            racks,
            engine,
            taps: source.taps.len(),
            meter_cpu,
            rack_meters: source.rack_meters,
        }
    }
}

fn percent(v: Option<f64>) -> String {
    v.map_or_else(|| "—".into(), |v| format!("{v:.2}%"))
}

impl Sample {
    fn draw(&self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("Routing engine");
            ui.monospace(percent(self.engine));
            ui.add_space(10.);
            ui.label("Meter threads");
            ui.monospace(percent(self.meter_cpu));
            ui.small(format!(
                "{} taps  ·  {} rack meters",
                self.taps, self.rack_meters
            ));
        });
        ui.small("CPU averages up to 5 seconds. Meter threads are included in GUI CPU.");
        ui.separator();
        ui.add_space(4.);
        ui.label(RichText::new("Rack processing").strong());
        ScrollArea::both().max_height(300.).show(ui, |ui| {
            Grid::new("rack-performance")
                .max_col_width(135.)
                .striped(true)
                .spacing(vec2(16., 7.))
                .show(ui, |ui| {
                    for label in [
                        "Rack",
                        "Total CPU",
                        "Host",
                        "Bridged plugins",
                        "Peak",
                        "Buffer",
                        "Late",
                        "Xruns",
                    ] {
                        ui.colored_label(DIM, label);
                    }
                    ui.end_row();
                    for r in &self.racks {
                        ui.add(Label::new(&r.name).truncate())
                            .on_hover_text(&r.name);
                        ui.label(RichText::new(percent(r.cpu)).monospace().color(MINT));
                        ui.monospace(percent(r.host));
                        ui.monospace(percent(r.bridged));
                        if let Some(t) = &r.timing {
                            ui.monospace(format!("{:.3} ms", t.peak_ms));
                            ui.monospace(format!("{:.2} ms", t.budget_ms))
                                .on_hover_text(format!(
                                    "{} Hz · {} frames per cycle",
                                    t.rate, t.frames
                                ));
                            for count in [t.late, t.xruns] {
                                ui.colored_label(
                                    if count > 0 { GOLD } else { DIM },
                                    count.to_string(),
                                );
                            }
                        } else {
                            for _ in 0..4 {
                                ui.colored_label(DIM, "—");
                            }
                        }
                        ui.end_row();
                    }
                });
        });
        ui.add_space(6.);
        ui.small("Total CPU includes the rack host and its dedicated yabridge processes. Shared Wine services are excluded from rack totals.");
        ui.small("Peak is the longest render since rack start. Buffer is the current time available per cycle.");
        ui.small("Late counts renders that used the full buffer or longer. Xruns count PipeWire recovery flags seen by each rack. A single event can affect several racks.");
        ui.small("Sampled once per second. A dash means no reading was available.");
    }
}

// WINDOW
impl Performance {
    fn update(&mut self, source: Option<Source>) {
        if self.source.is_none() && source.is_none() {
            return;
        }
        let slot = self.source.get_or_insert_with(|| {
            let slot = Arc::new(Mutex::new(None::<Source>));
            let weak = Arc::downgrade(&slot);
            let history = self.history.clone();
            std::thread::spawn(move || {
                let mut sampler = Sampler::default();
                loop {
                    let start = Instant::now();
                    let Some(slot) = weak.upgrade() else { break };
                    let source = slot.lock().unwrap().clone();
                    drop(slot);
                    if let Some(source) = source {
                        let sample = sampler.sample(&source);
                        history.lock().unwrap().push(sample);
                    } else {
                        history.lock().unwrap().prune(start);
                    }
                    std::thread::sleep(STEP.saturating_sub(start.elapsed()));
                }
            });
            slot
        });
        *slot.lock().unwrap() = source;
    }
}
impl Navigation {
    pub(in crate::gui) fn performance_window(
        &mut self,
        ctx: &Context,
        path: &std::path::Path,
        graph: Option<&Arc<Graph>>,
    ) {
        let source = graph.and_then(|_| {
            let a = self.patch.managed.as_ref()?;
            let state = a.state.as_ref()?;
            state.racks.as_ref()?;
            let reports = self.meters.watch.clone();
            #[cfg(feature = "studio")]
            let reports =
                reports.or_else(|| self.mixer.as_ref()?.studio.as_ref().map(|s| s.slot.clone()));
            Some(Source {
                state: state.clone(),
                authority: a.authority.clone(),
                reports,
                taps: self.meters.threads().collect(),
                rack_meters: self.meters.active_racks(),
            })
        });
        let perf = &mut self.performance;
        perf.update(source);
        if let Ok(mut p) = perf.panel.try_lock() {
            if std::mem::take(&mut p.closed) {
                perf.open = false;
            }
            if !perf.open {
                perf.size = p.size;
                p.paused = None;
                p.confirm = false;
                #[cfg(feature = "production")]
                if p.measuring {
                    p.measuring = false;
                    p.probe = Default::default();
                }
            }
        }
        if !perf.open {
            return;
        }
        let (panel, history) = (perf.panel.clone(), perf.history.clone());
        let (graph, path, enabled) = (graph.cloned(), path.to_owned(), self.patch.enabled);
        ctx.show_viewport_deferred(
            id(),
            ViewportBuilder::default()
                .with_title("Shoal · Performance")
                .with_inner_size(perf.size.unwrap_or(vec2(880., 610.)))
                .with_min_inner_size([570., 420.])
                .with_resizable(true),
            move |ui, _| {
                let mut p = panel.lock().unwrap();
                if ui.ctx().input(|i| i.viewport().close_requested()) {
                    p.closed = true;
                    ui.ctx().request_repaint_of(ViewportId::ROOT);
                    return;
                }
                p.size = Some(ui.max_rect().size());

                ui.painter().rect_filled(ui.max_rect(), 0, PANEL);
                Frame::new().inner_margin(16).show(ui, |ui| {
                    p.draw(ui, &history, graph.as_deref(), &path, enabled);
                });
            },
        );
    }
}
impl Panel {
    fn draw(
        &mut self,
        ui: &mut Ui,
        history: &Shared<History>,
        _graph: Option<&Graph>,
        _path: &std::path::Path,
        _enabled: bool,
    ) {
        #[cfg(feature = "production")]
        if let Some(graph) = _graph {
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(!self.measuring, "Performance")
                    .clicked()
                {
                    self.measuring = false;
                    self.probe = Default::default();
                }
                if ui
                    .selectable_label(self.measuring, "Measure path")
                    .clicked()
                {
                    self.measuring = true;
                }
            });
            ui.separator();
            if self.measuring {
                ui.heading("End-to-end latency");
                ui.small("Measures the selected route at 48 kHz. Does not change compensation.");
                ui.ctx().request_repaint_after(STEP);
                self.probe.draw(ui, graph, _path, _enabled);
                return;
            }
        } else if self.measuring {
            self.measuring = false;
            self.probe = Default::default();
        }
        ui.horizontal_wrapped(|ui| {
            if self.paused.is_some() {
                if ui.button("Resume").clicked() {
                    self.paused = None;
                }
            } else if ui.button("Pause").clicked() {
                let mut h = history.lock().unwrap();
                h.event(Stamp::now(), "pause", "Display paused".into());
                self.paused = Some(h.clone());
                self.offset = 0.;
            }
            ui.checkbox(&mut self.all, "Fit history");
            ui.add(
                TextEdit::singleline(&mut self.marker)
                    .hint_text("Event label")
                    .char_limit(120)
                    .desired_width(130.),
            );
            if ui
                .button("Mark")
                .on_hover_text("Mark the current live time")
                .clicked()
            {
                let label = std::mem::take(&mut self.marker);
                history.lock().unwrap().event(
                    Stamp::now(),
                    "marker",
                    if label.is_empty() {
                        "Marker".into()
                    } else {
                        label
                    },
                );
            }
            self.export.button(ui);
            if ui.button("Clear…").clicked() {
                self.confirm = true;
            }
        });
        self.export.poll(ui, history);
        if self.confirm {
            ui.horizontal(|ui| {
                ui.label("Clear all samples and events?");
                if ui.button("Clear history").clicked() {
                    history.lock().unwrap().clear();
                    self.paused = None;
                    self.confirm = false;
                }
                if ui.button("Cancel").clicked() {
                    self.confirm = false;
                }
            });
        }
        if self.paused.is_none() {
            ui.ctx().request_repaint_after(STEP);
        }
        let live;
        let h = if let Some(snapshot) = &self.paused {
            snapshot
        } else {
            live = history.lock().unwrap().clone();
            &live
        };
        ScrollArea::vertical().show(ui, |ui| {
            h.draw(ui, self.all, self.paused.is_some(), &mut self.offset);
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cpu_accounting_handles_names_elapsed_time_and_pid_reuse() {
        let stat = "312 (worker ) one) R 1 2 3 4 5 6 7 8 9 10 23 7 55 66 0 0 1 0 4455 0";
        let first = Counter::parse(stat, 100).unwrap();
        assert_eq!(first.born, 4455);
        assert_eq!(first.seconds, 0.30);
        let next = Counter {
            seconds: 0.35,
            ..first
        };
        assert!((next.percent(first, 2.).unwrap() - 2.5).abs() < 0.001);
        assert!(next.percent(first, 0.).is_none());
        assert!(first.percent(next, 1.).is_none());
        assert!(next.percent(Counter { born: 9, ..first }, 1.).is_none());
    }
    #[test]
    fn dedicated_bridges_across_worker_threads_are_counted_once() {
        let root = std::env::temp_dir().join(format!("shoal-bridges-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        for (tid, children) in [(10, "21 22 23"), (11, "21 24")] {
            let path = root.join(format!("10/task/{tid}"));
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("children"), children).unwrap();
        }
        for (pid, exe, parent) in [
            (21, "yabridge-host.exe.so", 10),
            (22, "wineserver", 10),
            (23, "yabridge-host.exe.so", 99),
            (24, "yabridge-host-32.exe.so", 10),
        ] {
            let path = root.join(pid.to_string());
            fs::create_dir(&path).unwrap();
            fs::write(
                path.join("cmdline"),
                format!("/dir with spaces/{exe}\0VST3\0{parent}\0\0"),
            )
            .unwrap();
        }
        let pids = bridge_pids(&root, 10).unwrap();
        assert_eq!(pids, [21, 24]);
        assert_eq!(bridge_cpu(&pids, |pid| Some(pid as f64)), Some(45.));
        let mut seen = vec![];
        assert_eq!(
            bridge_cpu(&pids, |pid| {
                seen.push(pid);
                None
            }),
            None
        );
        assert_eq!(seen, pids);
        assert_eq!(bridge_cpu(&[], |_| unreachable!()), Some(0.));
        fs::remove_file(root.join("24/cmdline")).unwrap();
        assert!(bridge_pids(&root, 10).is_none());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn worker_budget_uses_current_quantum_and_independent_counters() {
        let mut v = serde_json::json!({"rate":48000,"peak_render_ns":525000,"progress":{"last":{"duration":1024},"xruns":2},"late":3});
        let t = Timing::read(&v).unwrap();
        assert_eq!(t.peak_ms, 0.525);
        assert!((t.budget_ms - 21.33333).abs() < 0.001);
        assert_eq!((t.xruns, t.late), (2, 3));
        v["progress"]["last"] = serde_json::Value::Null;
        assert!(Timing::read(&v).is_none());
    }
}
