//! One-second, window-local samples. No recorder or polling in the service.
use super::*;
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

const STEP: Duration = Duration::from_secs(1);
const PANEL_WIDTH: f32 = 720.;
const WINDOW: Duration = Duration::from_secs(60);
const BLUE: Color32 = Color32::from_rgb(117, 182, 255);

#[derive(Default)]
pub(super) struct Performance {
    pub open: bool,
    session: Option<Session>,
}

#[derive(Default)]
struct Session {
    #[cfg(feature = "production")]
    probe: measure::Probe,
    #[cfg(feature = "production")]
    measuring: bool,
    instance: String,
    reports: meters::Reports,
    previous: Option<Instant>,
    counters: VecDeque<(Instant, HashMap<u32, Counter>)>,
    unit: bool,
    history: VecDeque<(Instant, [Option<f64>; 2])>,
    racks: Vec<Row>,
    engine: Option<f64>,
    taps: usize,
    meter_cpu: Option<f64>,
    rack_meters: usize,
}

struct Row {
    name: String,
    cpu: Option<f64>,
    host: Option<f64>,
    bridged: Option<f64>,
    timing: Option<Timing>,
}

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

impl Session {
    fn sample(&mut self, state: &State, meters: &meters::Meters, now: Instant) {
        self.previous = Some(now);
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
        self.unit = unit.is_some();
        let total = unit.and_then(|v| delta(0, v));
        let mut cpu = |pid, thread| delta(pid, Counter::read(pid, thread)?);
        let gui = cpu(std::process::id(), false);
        self.engine = pid.and_then(|pid| cpu(pid, false));
        let mut service = self.engine;
        self.taps = 0;
        self.meter_cpu = Some(0.);
        for tid in meters.threads() {
            self.taps += 1;
            self.meter_cpu = self.meter_cpu.zip(cpu(tid, true)).map(|(a, b)| a + b);
        }
        self.rack_meters = meters.active_racks();
        self.racks.clear();
        let reports = self.reports.lock().unwrap();
        let current = reports
            .as_ref()
            .filter(|(at, v)| at.elapsed() < STEP && v["instance"] == state.data["instance"]);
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
            let timing = current.and_then(|(_, v)| {
                let row = &v["racks"][w.id.to_string()];
                let report = &row["report"];
                if row["stamp"] != state.data["sequence"]
                    || report["source"] != "private-native"
                    || report["generation"].as_u64()? != w.generation?
                {
                    return None;
                }
                Timing::read(report)
            });
            self.racks.push(Row {
                name: d.name.clone(),
                cpu: used,
                host,
                bridged,
                timing,
            });
        }
        drop(reports);
        self.racks.sort_by(|a, b| {
            b.cpu
                .partial_cmp(&a.cpu)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        self.counters.push_back((now, counters));
        if self.counters.len() > 5 {
            self.counters.pop_front();
        }
        self.history
            .push_back((now, [if self.unit { total } else { service }, gui]));
        while self
            .history
            .front()
            .is_some_and(|(at, _)| now - *at > WINDOW)
        {
            self.history.pop_front();
        }
    }
}

fn percent(v: Option<f64>) -> String {
    v.map_or_else(|| "—".into(), |v| format!("{v:.2}%"))
}

impl Session {
    fn chart(&self, ui: &mut Ui) {
        let Some(&(now, values)) = self.history.back() else {
            return;
        };
        ui.horizontal(|ui| {
            for (label, color, value) in [
                (
                    if self.unit {
                        "Service"
                    } else {
                        "Engine + racks"
                    },
                    MINT,
                    values[0],
                ),
                ("GUI", BLUE, values[1]),
            ] {
                ui.colored_label(color, label);
                ui.label(
                    RichText::new(percent(value))
                        .color(color)
                        .size(20.)
                        .monospace(),
                );
                ui.add_space(12.);
            }
            ui.small("100% = one logical CPU");
        });
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 114.), Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 5, BG);
        let area = rect.shrink2(vec2(12., 14.)).with_min_x(rect.left() + 53.);
        let max = self
            .history
            .iter()
            .flat_map(|(_, v)| v.iter().flatten())
            .copied()
            .fold(5_f64, f64::max)
            .ceil();
        for f in [0., 0.5, 1.] {
            let y = area.bottom() - area.height() * f;
            p.hline(area.x_range(), y, Stroke::new(1., PANEL));
            p.text(
                pos2(area.left() - 7., y),
                Align2::RIGHT_CENTER,
                format!("{:.1}%", max * f as f64),
                FontId::monospace(10.),
                DIM,
            );
        }
        let x = |at: Instant| {
            area.right() - area.width() * (now - at).as_secs_f32() / WINDOW.as_secs_f32()
        };
        for (index, color) in [MINT, BLUE].into_iter().enumerate() {
            let mut prev = None;
            for &(at, values) in &self.history {
                let point = values[index]
                    .map(|v| pos2(x(at), area.bottom() - area.height() * (v / max) as f32));
                if let Some(pt) = point {
                    if let Some((last, when)) = prev
                        && at - when < STEP * 2
                    {
                        p.line_segment([last, pt], Stroke::new(1.8, color));
                    }
                    if at == now {
                        p.circle_filled(pt, 3., color);
                    }
                }
                prev = point.map(|pt| (pt, at));
            }
        }
        if let Some(mouse) = response.hover_pos()
            && let Some(&(at, pair)) = self.history.iter().min_by(|a, b| {
                (x(a.0) - mouse.x)
                    .abs()
                    .total_cmp(&(x(b.0) - mouse.x).abs())
            })
            && (x(at) - mouse.x).abs() < area.width() / 60.
        {
            p.vline(x(at), area.y_range(), Stroke::new(1., DIM));
            response.on_hover_text(format!(
                "{}s ago   ·   Audio {}   ·   GUI {}",
                (now - at).as_secs(),
                percent(pair[0]),
                percent(pair[1])
            ));
        }
        ui.horizontal(|ui| {
            ui.small("60s ago");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.small("Now");
            });
        });
    }
    fn draw(&self, ui: &mut Ui) {
        self.chart(ui);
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
        ui.small("Samples every second while visible. A dash means no current reading.");
    }
}

impl Navigation {
    pub(in crate::gui) fn performance_open(&self) -> bool {
        self.performance.open
    }
    pub(in crate::gui) fn performance_window(
        &mut self,
        ctx: &Context,
        live: bool,
        _path: &std::path::Path,
        _graph: Option<&Graph>,
    ) {
        let panel = &mut self.performance;
        if !panel.open || !live || ctx.input(|i| i.viewport().minimized == Some(true)) {
            panel.session = None;
            return;
        }
        let Some(state) = self.patch.rack_state() else {
            panel.session = None;
            return;
        };
        let Some(instance) = state.data["instance"].as_str() else {
            panel.session = None;
            return;
        };
        if panel
            .session
            .as_ref()
            .is_some_and(|s| s.instance != instance)
        {
            panel.session = None;
        }
        let session = panel.session.get_or_insert_with(|| Session {
            instance: instance.into(),
            reports: self
                .meters
                .watch
                .clone()
                .unwrap_or_else(|| meters::watch(self.patch.managed.as_ref().unwrap())),
            ..Default::default()
        });
        let now = Instant::now();
        if session.previous.is_none_or(|at| now - at >= STEP) {
            if let Some(reports) = &self.meters.watch {
                session.reports = reports.clone();
            }
            session.sample(state, &self.meters, now);
        }
        ctx.request_repaint_after(STEP.saturating_sub(session.previous.unwrap().elapsed()));
        Window::new("Performance")
            .open(&mut panel.open)
            .collapsible(false)
            .default_width(PANEL_WIDTH)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(PANEL_WIDTH);
                #[cfg(feature = "production")]
                if let Some(graph) = _graph {
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(!session.measuring, "Performance")
                            .clicked()
                        {
                            session.measuring = false;
                            session.probe = Default::default();
                        }
                        if ui
                            .selectable_label(session.measuring, "Measure path")
                            .clicked()
                        {
                            session.measuring = true;
                        }
                    });
                    ui.separator();
                    if session.measuring {
                        ui.heading("End-to-end latency");
                        ui.small(
                            "Measures the selected route at 48 kHz. Does not change compensation.",
                        );
                        session.probe.draw(ui, graph, _path, self.patch.enabled);
                        return;
                    }
                }
                session.draw(ui);
            });
        if !panel.open {
            panel.session = None;
        }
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

    #[test]
    fn panel_draws_history_and_releases_subscription_when_hidden() {
        let mut nav = Navigation::default();
        let now = Instant::now();
        let session = Session {
            history: VecDeque::from([
                (now - STEP, [Some(3.), Some(2.)]),
                (now, [Some(5.), Some(4.)]),
            ]),
            racks: vec![Row {
                name: "Voice".into(),
                cpu: Some(42.3),
                host: Some(0.8),
                bridged: Some(41.5),
                timing: Some(Timing {
                    rate: 48000,
                    frames: 1024,
                    peak_ms: 1.1,
                    budget_ms: 21.33,
                    xruns: 0,
                    late: 1,
                }),
            }],
            ..Default::default()
        };
        let ctx = Context::default();
        for _ in 0..3 {
            let mut output = ctx.run_ui(RawInput::default(), |ui| {
                Window::new("Performance")
                    .collapsible(false)
                    .resizable(false)
                    .show(ui.ctx(), |ui| {
                        ui.set_width(PANEL_WIDTH);
                        session.draw(ui);
                        assert!(ui.min_rect().width() <= PANEL_WIDTH + 1.);
                    });
            });
            output.textures_delta.clear();
        }
        let weak = std::sync::Arc::downgrade(&session.reports);
        nav.performance.session = Some(session);
        nav.performance_window(&ctx, true, std::path::Path::new(""), None);
        assert!(weak.upgrade().is_none());
        assert!(nav.performance.session.is_none());
    }
}
