use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy)]
pub(super) struct Stamp {
    pub at: Instant,
    pub unix_ms: u128,
}
impl Stamp {
    pub fn now() -> Self {
        Self {
            at: Instant::now(),
            unix_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis(),
        }
    }
    fn clock(self) -> String {
        let s = self.unix_ms / 1000;
        format!(
            "{:02}:{:02}:{:02}.{:03} UTC",
            s / 3600 % 24,
            s / 60 % 60,
            s % 60,
            self.unix_ms % 1000
        )
    }
}
pub(super) struct Event {
    pub stamp: Stamp,
    pub kind: &'static str,
    pub label: String,
}
#[derive(Clone)]
pub(super) struct History {
    pub origin: Instant,
    pub samples: VecDeque<Arc<Sample>>,
    pub events: VecDeque<Arc<Event>>,
    end: Instant,
    cleared: Instant,
}
impl Default for History {
    fn default() -> Self {
        let origin = Instant::now();
        Self {
            origin,
            end: origin,
            cleared: origin,
            samples: Default::default(),
            events: Default::default(),
        }
    }
}
fn gap(a: &Sample, b: &Sample) -> bool {
    b.stamp.at.duration_since(a.stamp.at) >= 2 * STEP
        || a.instance != b.instance
        || a.uuid != b.uuid
}
impl History {
    pub fn clear(&mut self) {
        self.cleared = Instant::now();
        self.samples.clear();
        self.events.clear();
    }
    pub fn prune(&mut self, now: Instant) {
        self.end = self.end.max(now);
        while self
            .samples
            .front()
            .is_some_and(|s| self.end.duration_since(s.stamp.at) > WINDOW)
        {
            self.samples.pop_front();
        }
        while self
            .events
            .front()
            .is_some_and(|e| self.end.duration_since(e.stamp.at) > WINDOW)
        {
            self.events.pop_front();
        }
    }
    pub fn event(&mut self, stamp: Stamp, kind: &'static str, label: String) {
        self.prune(stamp.at);
        if self.events.len() == 2048 {
            self.events.pop_front();
        }
        self.events
            .push_back(Arc::new(Event { stamp, kind, label }));
    }
    pub fn push(&mut self, s: Sample) {
        let t = s.stamp;
        if t.at < self.cleared {
            return;
        }
        if let Some(prev) = self.samples.back().cloned() {
            if gap(&prev, &s) {
                self.event(
                    t,
                    "boundary",
                    if s.uuid != prev.uuid {
                        "Session changed"
                    } else if s.instance != prev.instance {
                        "Service changed"
                    } else {
                        "Sampling resumed"
                    }
                    .into(),
                );
            } else {
                for r in &s.racks {
                    let Some(old) = prev.racks.iter().find(|o| o.id == r.id) else {
                        continue;
                    };
                    if old.generation != r.generation || old.state != r.state {
                        self.event(t, "rack", format!("{} · {}", r.name, r.state));
                    } else if let (Some(a), Some(b)) = (old.timing, r.timing)
                        && (b.xruns > a.xruns || b.late > a.late)
                    {
                        self.event(
                            t,
                            "timing",
                            format!(
                                "{} · +{} late · +{} xruns",
                                r.name,
                                b.late.saturating_sub(a.late),
                                b.xruns.saturating_sub(a.xruns)
                            ),
                        );
                    }
                }
            }
        }
        self.prune(t.at);
        if self.samples.len() >= 901 {
            self.samples.pop_front();
        }
        self.samples.push_back(Arc::new(s));
    }

    pub fn draw(&self, ui: &mut Ui, all: bool, paused: bool, offset: &mut f64) {
        let width = ui.available_width();
        let span = if all {
            WINDOW.as_secs_f64()
        } else {
            ((width - 60.) / 3.).clamp(60., 900.) as f64
        };
        let end = self.end.duration_since(self.origin).as_secs_f64();
        let retained = self
            .end
            .duration_since(self.cleared.max(self.origin))
            .min(WINDOW);
        let max_scroll = (retained.as_secs_f64() - span).max(0.);
        *offset = offset.min(max_scroll);
        if paused {
            ui.horizontal(|ui| {
                ui.colored_label(GOLD, "Paused · still collecting");
                if max_scroll > 0. {
                    let mut pos = max_scroll - *offset;
                    ui.add(
                        Slider::new(&mut pos, 0.0..=max_scroll)
                            .show_value(false)
                            .step_by(1.),
                    )
                    .on_hover_text("Scroll through earlier samples");
                    *offset = max_scroll - pos;
                    ui.label(format!("{:.0} s earlier", *offset));
                }
            });
        } else {
            *offset = 0.;
        }
        let start = end - *offset - span;
        let elapsed = |t: Instant| t.duration_since(self.origin).as_secs_f64() - start;
        let visible = |t: Instant| (-1e-6..=span + 1e-6).contains(&elapsed(t));
        let (rect, response) = ui.allocate_exact_size(vec2(width, 160.), Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 5, BG);
        let area = rect.shrink2(vec2(10., 18.)).with_min_x(rect.left() + 50.);
        let x = |t| area.left() + area.width() * (elapsed(t) / span) as f32;
        let samples = || self.samples.iter().filter(|s| visible(s.stamp.at));
        let max = (samples()
            .flat_map(|s| s.cpu.into_iter().flatten())
            .fold(0., f64::max)
            / 10.)
            .ceil()
            .max(1.)
            * 10.;
        for n in 0..=2 {
            let f = n as f32 / 2.;
            let y = area.bottom() - area.height() * f;
            p.hline(area.x_range(), y, (1., PANEL));
            p.text(
                pos2(area.left() - 5., y),
                Align2::RIGHT_CENTER,
                format!("{:.0}%", max * f as f64),
                FontId::monospace(11.),
                DIM,
            );
        }
        for i in 0..=4 {
            let f = i as f32 / 4.;
            let ago = *offset + span * (1. - f as f64);
            let label = if ago < 0.5 {
                if paused {
                    "Pause".into()
                } else {
                    "Live".into()
                }
            } else {
                format!("-{:.0}s", ago)
            };
            p.text(
                pos2(area.left() + f * area.width(), area.bottom() + 2.),
                match i {
                    0 => Align2::LEFT_TOP,
                    4 => Align2::RIGHT_TOP,
                    _ => Align2::CENTER_TOP,
                },
                label,
                FontId::monospace(11.),
                DIM,
            );
        }
        // Keep every vertex, including subpixel spikes in the full-history view.
        let mut previous: Option<&Sample> = None;
        for s in samples() {
            if let Some(a) = previous {
                if gap(a, s) {
                    p.rect_filled(
                        Rect::from_x_y_ranges(x(a.stamp.at)..=x(s.stamp.at), area.y_range()),
                        0,
                        DIM.gamma_multiply(0.24),
                    );
                } else {
                    for (i, color) in [MINT, BLUE].into_iter().enumerate() {
                        if let (Some(v), Some(w)) = (a.cpu[i], s.cpu[i]) {
                            let point = |t, v: f64| {
                                pos2(x(t), area.bottom() - area.height() * (v / max) as f32)
                            };
                            p.line_segment(
                                [point(a.stamp.at, v), point(s.stamp.at, w)],
                                (1.5, color),
                            );
                        }
                    }
                }
            }
            previous = Some(s);
        }
        if let Some(s) = previous
            && span - elapsed(s.stamp.at) >= 2.
        {
            p.rect_filled(
                Rect::from_x_y_ranges(x(s.stamp.at)..=area.right(), area.y_range()),
                0,
                DIM.gamma_multiply(0.24),
            );
        }
        let hover = response
            .hover_pos()
            .map(|pt| pt.x.clamp(area.left(), area.right()));
        let mut tooltip = Vec::new();
        for e in self.events.iter().filter(|e| visible(e.stamp.at)) {
            let ex = x(e.stamp.at);
            let color = match e.kind {
                "pause" => GOLD,
                "marker" => TEXT,
                _ => DIM,
            };
            p.vline(ex, area.y_range(), (1., color));
            if tooltip.len() < 8 && hover.is_some_and(|hx| (hx - ex).abs() <= 4.) {
                tooltip.push(format!("{} · {}", e.stamp.clock(), e.label));
            }
        }
        let selected = if let Some(hx) = hover {
            p.vline(hx, area.y_range(), (1., TEXT));
            samples()
                .min_by(|a, b| {
                    (x(a.stamp.at) - hx)
                        .abs()
                        .total_cmp(&(x(b.stamp.at) - hx).abs())
                })
                .filter(|s| (x(s.stamp.at) - hx).abs() <= area.width() / span as f32)
                .map(Arc::as_ref)
        } else {
            previous.filter(|s| span - elapsed(s.stamp.at) < 2.)
        };
        if let Some(s) = selected {
            tooltip.push(format!(
                "{} · {}\nService / engine + racks {} · GUI {}",
                s.stamp.clock(),
                s.session,
                percent(s.cpu[0]),
                percent(s.cpu[1])
            ));
        } else {
            tooltip.push("No sample".into());
        }
        response.on_hover_text(tooltip.join("\n"));
        ui.horizontal(|ui| {
            ui.small(format!(
                "{span:.0} s · gold pause · white marker · grey gap"
            ));
            if let Some(s) = selected {
                ui.small(s.stamp.clock());
            }
        });
        let Some(s) = selected else {
            ui.label("No current reading");
            return;
        };
        ui.horizontal_wrapped(|ui| {
            for (label, color, v) in [
                (
                    if s.unit { "Service" } else { "Engine + racks" },
                    MINT,
                    s.cpu[0],
                ),
                ("GUI", BLUE, s.cpu[1]),
            ] {
                ui.colored_label(color, label);
                ui.label(RichText::new(percent(v)).color(color).size(20.).monospace());
                ui.add_space(12.);
            }
            ui.small("100% = one logical CPU");
        });
        s.draw(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(h: &History, i: u64) -> Sample {
        Sample {
            stamp: Stamp {
                at: h.origin + Duration::from_secs(i),
                unix_ms: 1700000000000 + i as u128 * 1000,
            },
            instance: "engine".into(),
            session: "studio".into(),
            uuid: "id".into(),
            revision: 3,
            cpu: [Some(if i == 500 { 91. } else { 1. }), Some(2.)],
            unit: true,
            racks: vec![],
            engine: Some(0.25),
            taps: 0,
            meter_cpu: None,
            rack_meters: 0,
        }
    }
    #[test]
    fn rolling_history_freezes_without_stopping_or_discarding_peaks() {
        let mut h = History::default();
        for i in 0..=910 {
            h.push(sample(&h, i));
        }
        assert_eq!(h.samples.len(), 901);
        assert_eq!(h.samples.front().unwrap().stamp.at, h.origin + 10 * STEP);
        h.event(h.samples.back().unwrap().stamp, "pause", "Paused".into());
        let frozen = h.clone();
        h.push(sample(&h, 1811));
        assert_eq!(h.samples.len(), 1);
        assert_eq!(h.events.len(), 1);
        assert_eq!(h.events[0].kind, "boundary");
        assert_eq!(frozen.events[0].kind, "pause");
        let ctx = Context::default();
        for width in [570., 1300., 570.] {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 620.))),
                    ..Default::default()
                },
                |ui| {
                    frozen.draw(ui, true, true, &mut 0.);
                },
            );
            output.textures_delta.clear();
            assert!(output.shapes.iter().any(|shape|matches!(&shape.shape,Shape::LineSegment{points,..} if (points[1].y-points[0].y).abs()>100. && points[0].x!=points[1].x)));
        }
        assert_eq!(frozen.samples.len(), 901);
        h.clear();
        assert!(h.samples.is_empty() && h.events.is_empty());
    }
    #[test]
    fn missed_samples_and_restarts_break_lines_but_markers_do_not() {
        let mut h = History::default();
        let a = sample(&h, 0);
        let mut b = sample(&h, 1);
        assert!(!gap(&a, &b));
        b.instance = "replacement".into();
        assert!(gap(&a, &b));
        assert!(gap(&a, &sample(&h, 3)));
        for i in 0..2100 {
            h.event(a.stamp, "marker", i.to_string());
        }
        assert_eq!(h.events.len(), 2048);
        h.clear();
        h.push(a);
        assert!(h.samples.is_empty());
    }
    #[test]
    fn csv_contains_every_rack_and_event_with_units_and_both_clocks() {
        let mut h = History::default();
        h.push(sample(&h, 0));
        let mut s = sample(&h, 1);
        for timing in [
            None,
            Some(Timing {
                rate: 48000,
                frames: 480,
                peak_ms: 1.25,
                budget_ms: 10.,
                xruns: 2,
                late: 3,
            }),
        ] {
            s.racks.push(Row {
                id: "id".into(),
                name: "Voice".into(),
                generation: Some(1),
                state: "bound".into(),
                cpu: Some(1.),
                host: None,
                bridged: None,
                timing,
            });
        }
        h.event(s.stamp, "marker", "Edit \"one\"".into());
        h.push(s);
        let mut data = vec![];
        csv::write_csv(&mut data, &h).unwrap();
        let csv = String::from_utf8(data).unwrap();
        assert_eq!(csv.lines().count(), 5);
        assert!(csv.lines().all(|line| line.split(',').count() == 28));
        assert!(csv.contains("rate_hz,quantum_frames,peak_ms,budget_ms"));
        assert!(csv.contains(",48000,480,1.25,10,3,2"));
        assert!(csv.contains("marker,1700000001000,1000,\"Edit \"\"one\"\"\""));
    }
}
