//! PipeWire-authoritative scene. Only validated observer records produce cards, pins and wires.
use super::navigation::Navigation;
use crate::{
    feed::{Phase, View},
    graph::{CARD_WIDTH, Card, FIRST_PIN, Graph, Item, ROW_STEP},
    model::{Facts, Media, Token},
    workspace::{MIN_PIN_SCALE, Target, pin_reach},
};
use eframe::egui::*;
use std::{collections::HashMap, path::Path};

pub(super) const BG: Color32 = Color32::from_rgb(14, 20, 27);
pub(super) const PANEL: Color32 = Color32::from_rgb(24, 33, 44);
const BORDER: Color32 = Color32::from_rgb(54, 70, 87);
pub(super) const TEXT: Color32 = Color32::from_rgb(228, 237, 245);
pub(super) const DIM: Color32 = Color32::from_rgb(153, 173, 193);
pub(super) const MINT: Color32 = Color32::from_rgb(89, 224, 193);
const BLUE: Color32 = Color32::from_rgb(122, 184, 255);
pub(super) const GOLD: Color32 = Color32::from_rgb(255, 190, 108);
const LILAC: Color32 = Color32::from_rgb(189, 162, 255);
const RED: Color32 = Color32::from_rgb(255, 136, 123);

// Use the physical horizontal axis, including the first pixel event of a
// Wayland gesture. Keep movement in logical screen points at every zoom.
pub(super) fn wheel_pan(unit: MouseWheelUnit, x: f32, line: f32, width: f32) -> f32 {
    match unit {
        MouseWheelUnit::Point => x,
        MouseWheelUnit::Line => x * line,
        MouseWheelUnit::Page => x * width,
    }
}

fn label(p: &Painter, at: Pos2, align: Align2, value: impl ToString, size: f32, color: Color32) {
    p.text(at, align, value, FontId::proportional(size), color);
}

fn legend(p: &Painter, at: Pos2, name: &str, accent: Color32) {
    p.circle_filled(at, 4., accent);
    label(p, at + vec2(12., 0.), Align2::LEFT_CENTER, name, 14., TEXT);
}

pub(super) fn mark(p: &Painter, at: Pos2) {
    for (i, h) in [4., 9., 15., 7., 11., 5.].into_iter().enumerate() {
        let pt = at + vec2(i as f32 * 5., 0.);
        p.rect_filled(Rect::from_center_size(pt, vec2(3., h * 2.)), 2, MINT);
    }
}

fn health(ui: &mut Ui, rect: Rect, view: &View, menu_height: f32) -> bool {
    let p = ui.painter();
    let center = rect.center().y;
    let (name, reason, color) = match &view.phase {
        Phase::Connecting => ("Connecting", "Waiting for PipeWire", GOLD),
        Phase::Synchronizing => ("Synchronizing", "Reading registry and bound objects", GOLD),
        Phase::Incomplete(reason) => ("Incomplete", reason.as_str(), GOLD),
        Phase::Disconnected(reason) => ("Disconnected", reason.as_str(), RED),
        Phase::Live => ("Live", "", MINT),
    };
    legend(p, pos2(rect.right() - 123., center), name, color);
    if matches!(view.phase, Phase::Live) {
        return false;
    }
    let rect = rect.translate(vec2(0., menu_height));
    let y = rect.bottom() + 20.;
    let banner = Rect::from_min_size(rect.left_bottom(), vec2(rect.width(), 40.));
    p.rect_filled(banner, 0, color.gamma_multiply(0.16));
    let prefix = if view.graph.is_some() {
        "Stale graph"
    } else {
        name
    };
    label(
        &p.with_clip_rect(banner.shrink2(vec2(130., 0.))),
        pos2(rect.left() + 132., y),
        Align2::LEFT_CENTER,
        reason,
        14.,
        TEXT,
    );
    label(
        p,
        pos2(rect.left() + 24., y),
        Align2::LEFT_CENTER,
        prefix,
        15.,
        color,
    );
    if matches!(view.phase, Phase::Disconnected(_)) {
        let retry = Rect::from_center_size(pos2(rect.right() - 72., y), vec2(108., 28.));
        return ui.put(retry, Button::new("Retry    R")).clicked();
    }
    false
}

pub fn draw(
    ui: &mut Ui,
    view: &View,
    path: &Path,
    nav: &mut Navigation,
    lib: &mut super::sessions::Library,
    menu_height: f32,
) -> bool {
    let rect = ui.max_rect();
    let p = ui.painter().clone();
    let top = rect.with_max_y(rect.top() + super::TITLE_HEIGHT);
    let y = top.center().y;
    p.rect_filled(top, 0, PANEL);
    mark(&p, pos2(rect.left() + 26., y));
    label(
        &p,
        pos2(rect.left() + 66., y),
        Align2::LEFT_CENTER,
        "Shoal",
        24.,
        TEXT,
    );
    if rect.width() >= if nav.patch.enabled { 1450. } else { 1080. } {
        label(
            &p,
            pos2(rect.left() + 148., y),
            Align2::LEFT_CENTER,
            "/    System graph",
            17.,
            DIM,
        );
    }
    if nav.patch.socket.is_empty() {
        nav.patch.socket = path.display().to_string();
    }
    nav.patch.toggle(
        ui,
        Rect::from_center_size(pos2(rect.right() - 210., y), vec2(132., 30.)),
        matches!(view.phase, Phase::Live),
    );
    let retry = health(ui, top, view, menu_height);
    let live = matches!(view.phase, Phase::Live);
    let body = rect
        .with_min_y(top.bottom() + menu_height + if live { 0. } else { 40. })
        .with_max_y(rect.bottom() - 42.);
    let bottom = rect.with_min_y(body.bottom());
    let y = bottom.center().y;
    p.rect_filled(bottom, 0, PANEL);
    // Reserve room for the actual socket label plus a gap before Sessions.
    // Long custom socket names yield to the controls and patch feedback.
    let socket = format!(
        "PipeWire   /   {}",
        path.file_name().unwrap_or_default().to_string_lossy()
    );
    let font = FontId::proportional(14.);
    let width = p
        .layout_no_wrap(socket.clone(), font.clone(), DIM)
        .size()
        .x
        .ceil();
    let available = (bottom.width() - 500.).clamp(0., 270.);
    let mut next = bottom.left() + 24.;
    if available >= 64. {
        let area = bottom
            .with_min_x(next)
            .with_max_x(next + width.min(available));
        ui.put(
            area,
            Label::new(RichText::new(socket).font(font).color(DIM))
                .truncate()
                .selectable(false),
        )
        .on_hover_text(&nav.patch.socket);
        next = area.right() + 16.;
    }
    if nav.patch.managed.is_none()
        || nav
            .patch
            .managed
            .as_ref()
            .is_some_and(|a| a.state.is_some())
    {
        next = lib.footer(ui, bottom.with_min_x(next), nav, live) + 12.;
    }
    if let Some(graph) = &view.graph {
        nav.meter_settings(
            ui.ctx(),
            graph,
            &mut lib.interface,
            (view.generation, view.revision),
        );
        nav.visibility(lib.show_video());
        nav.sync(graph, view.revision, nav.area(body), live);
        if live {
            nav.resize(graph, rect.size());
            lib.sync(view, nav, graph);
            nav.declarations(graph);
            nav.toolbar(ui, top, graph);
            nav.panel(ui, body, graph);
        }
        let body = if live { nav.area(body) } else { body };
        nav.sync(graph, view.revision, body, live);
        if live {
            if lib.blocks_input(ui) || over_floating_window(ui, nav) {
                // Never finish a cable over a floating document panel.
                nav.cancel_press();
                nav.hover = None;
                nav.patch.hovered = None;
            } else if !nav.definition_input(ui, body) {
                nav.input(ui, body, graph);
            }
            lib.track(ui.ctx(), nav);
            let clip = body.shrink2(vec2(22., 4.));
            nav.prepare_meters(ui.ctx(), graph, clip);
            nav.prepare_levels(ui.ctx(), graph, clip);
        } else {
            nav.clear_levels();
            nav.stop_meters();
        }
        nav.patch.feedback(ui, bottom, next, graph);
        if live
            && !nav.patch.has_feedback()
            && !nav.ws.selected.is_empty()
            && bottom.center().x > next + 185.
        {
            label(
                &p,
                bottom.center(),
                Align2::CENTER_CENTER,
                nav.counts(graph),
                14.,
                MINT,
            );
        } else if !nav.patch.has_feedback() && bottom.center().x > next + 185. {
            for (i, (color, name)) in [(MINT, "FL"), (BLUE, "FR"), (GOLD, "AUX"), (LILAC, "Other")]
                .iter()
                .enumerate()
            {
                legend(
                    &p,
                    pos2(bottom.center().x - 150. + i as f32 * 85., y),
                    name,
                    *color,
                );
            }
        }
        let mut scene = Scene::default();
        scene.paint(ui, body, graph, nav);
        if live && !lib.blocks_input(ui) {
            nav.card_levels(ui);
            nav.paint_meters(ui);
        }
        nav.paint_definitions(ui, body, live);
        if let Some(r) = nav.marquee {
            p.rect(
                r,
                2.,
                MINT.gamma_multiply(0.12),
                Stroke::new(1.5, MINT),
                StrokeKind::Inside,
            );
        }
        if live {
            nav.context(ui, graph);
            if std::mem::take(&mut nav.open_views) {
                lib.sessions();
            }
        }
        #[cfg(feature = "gui-qa")]
        {
            nav.highlighted = scene.lit.iter().map(|(_, port)| port.id).collect();
        }
        if !live {
            p.rect_filled(body, 0, Color32::from_black_alpha(95));
        }
        #[cfg(feature = "gui-qa")]
        super::qa::painted(ui, view, &scene.items, &scene.drawn);
    } else {
        label(
            &p,
            body.center(),
            Align2::CENTER_CENTER,
            "No confirmed topology",
            20.,
            DIM,
        );
        #[cfg(feature = "gui-qa")]
        super::qa::painted(ui, view, &[], &[]);
    }
    retry
}

#[derive(Default)]
struct Scene<'a> {
    #[cfg(feature = "gui-qa")]
    drawn: Vec<[u32; 5]>,
    items: Vec<&'a Item>,
    pins: HashMap<(Token, Token), Pos2>,
    hover: Option<Target>,
    active: Vec<Target>,
    cables: Vec<Token>,
    frozen: Option<Vec<Token>>,
    front: Vec<Shape>,
    picked: std::collections::HashSet<Token>,
    lit: std::collections::HashSet<(Token, Token)>,
    selected: std::collections::HashSet<Token>,
    titles: HashMap<Token, String>,
}

pub(super) fn channel_color(ch: Option<&str>) -> Color32 {
    match ch {
        Some("FL") => MINT,
        Some("FR") => BLUE,
        Some(c) if c.starts_with("AUX") => GOLD,
        _ => LILAC,
    }
}

impl<'a> Scene<'a> {
    fn paint(&mut self, ui: &mut Ui, body: Rect, graph: &'a Graph, nav: &Navigation) {
        self.hover = nav.hover;
        self.frozen = nav.frozen_order();
        self.picked.extend(nav.ws.selected.links());
        self.cables
            .extend(nav.ws.selected.links().chain(nav.patch.hovered));
        self.selected.extend(nav.ws.selected.nodes());
        if !self.selected.is_empty() && nav.ws.port.is_none() {
            self.active
                .extend(self.selected.iter().copied().map(Target::node));
        } else if let Some(target) = nav.ws.focus() {
            self.active.push(target);
        }
        if let Some(target) = nav.hover {
            self.active.push(target);
        }
        if let Some(plan) = &nav.patch.preview {
            for leg in &plan.legs {
                self.lit
                    .extend([graph.canvas_end(leg.pair.0), graph.canvas_end(leg.pair.1)]);
            }
        }
        let mut canvas = ui.new_child(UiBuilder::new().max_rect(body));
        canvas.set_clip_rect(body);
        let ui = &mut canvas;
        let p = ui.painter().with_clip_rect(body);
        let mut y = body.top() + 12.;
        while y < body.bottom() {
            let mut x = body.left() + 12.;
            while x < body.right() {
                p.circle_filled(pos2(x, y), 1., Color32::from_rgb(32, 43, 55));
                x += 24.;
            }
            y += 24.;
        }
        let area = body.shrink2(vec2(34., 20.));
        if graph.cards.is_empty() {
            label(
                &p,
                area.center(),
                Align2::CENTER_CENTER,
                "No visible nodes",
                20.,
                DIM,
            );
            return;
        }
        let camera = nav.ws.camera;
        let s = camera.scale;
        let area = area.expand2(vec2(12., 16.));
        let p = p.with_clip_rect(area);
        ui.set_clip_rect(area);
        for (x, title) in &nav.ws.headings {
            let pos = nav.origin + Vec2::from(camera.screen([*x, 0.])) - vec2(0., 27.);
            label(
                &p,
                pos,
                Align2::LEFT_CENTER,
                title,
                14_f32.min(30. * s),
                DIM,
            );
        }
        let mut cards = vec![];
        let mut colors = HashMap::new();
        for card in nav.ws.ordered(graph) {
            self.titles
                .insert(card.node.key, nav.card_title(graph, card));
            let r = Rect::from_min_size(
                nav.origin + Vec2::from(camera.screen(nav.ws.positions[&card.node.key])),
                vec2(CARD_WIDTH * s, crate::graph::height(card) * s),
            );
            for (side, ports) in [(r.left(), &card.inputs), (r.right(), &card.outputs)] {
                for (j, port) in ports.iter().enumerate() {
                    if let Facts::Port { channel, media, .. } = &port.record.facts {
                        colors.insert(
                            port.key,
                            if *media == Some(Media::Midi) {
                                GOLD
                            } else {
                                channel_color(channel.as_deref())
                            },
                        );
                    }
                    self.pins.insert(
                        (card.node.key, port.key),
                        pos2(side, r.top() + (FIRST_PIN + ROW_STEP * j as f32) * s),
                    );
                }
            }
            cards.push((card, r));
        }
        let connected = self.wires(&p, graph, &colors, s, nav);
        let dashed = |start, end, ink| {
            let curve = epaint::CubicBezierShape::from_points_stroke(
                super::patchbay::curve(start, end, s),
                false,
                Color32::TRANSPARENT,
                Stroke::NONE,
            );
            p.extend(Shape::dashed_line(
                &curve.flatten(Some(0.5)),
                Stroke::new(3., ink),
                9.,
                6.,
            ));
        };
        for pair in &nav.patch.pending {
            if !graph.routing().wires.iter().any(|w| pair.matches(w))
                && let (Some(a), Some(b)) = (
                    self.pins.get(&graph.canvas_end(pair.0)),
                    self.pins.get(&graph.canvas_end(pair.1)),
                )
            {
                dashed(*a, *b, GOLD);
            }
        }
        if let Some(plan) = &nav.patch.preview {
            for l in &plan.legs {
                if l.existing.is_none() {
                    dashed(
                        self.pins[&graph.canvas_end(l.pair.0)],
                        self.pins[&graph.canvas_end(l.pair.1)],
                        GOLD,
                    );
                }
            }
        } else if let Some(drag) = nav.patch.drag
            && let Some(pos) = ui.input(|i| i.pointer.hover_pos())
            && drag.origin.distance(pos) > 5.
        {
            let start = self.pins.get(&drag.start).copied().unwrap_or(drag.origin);
            let (end, ink) = nav
                .patch
                .invalid
                .as_ref()
                .map_or((pos, GOLD), |(end, _)| (self.pins[end], RED));
            if drag.from_input {
                dashed(end, start, ink);
            } else {
                dashed(start, end, ink);
            }
        }
        let split = cards.partition_point(|(card, _)| !nav.ws.foreground.contains(&card.node.key));
        let front = cards.split_off(split);
        for (card, r) in cards {
            self.card(ui, card, r, s, &connected, nav);
        }
        p.extend(std::mem::take(&mut self.front));
        for (card, r) in front {
            self.card(ui, card, r, s, &connected, nav);
        }
        if let Some((end, reason)) = &nav.patch.invalid {
            let point = self.pins[end];
            // Keep the reason in sight even on a wide desktop.
            let text = p.layout(
                reason.clone(),
                FontId::proportional(14.),
                TEXT,
                320_f32.min((area.width() - 24.).max(1.)),
            );
            let size = text.size() + vec2(16., 10.);
            let mut tip = Rect::from_center_size(point - vec2(0., 24. + size.y / 2.), size);
            if tip.top() < area.top() {
                tip = tip.translate(vec2(0., size.y + 48.));
            }
            let tip = tip.translate(vec2(
                (area.left() - tip.left()).max(0.) - (tip.right() - area.right()).max(0.),
                0.,
            ));
            p.rect_filled(tip, 5., PANEL);
            p.galley(tip.min + vec2(8., 5.), text, TEXT);
            let radius = (9. * s).max(9.);
            p.circle(point, radius, BG, Stroke::new(2., RED));
            for sign in [-1., 1.] {
                let d = vec2(1., sign) * radius * 0.56;
                p.line_segment([point - d, point + d], Stroke::new(2., RED));
            }
        }
    }

    fn wires(
        &mut self,
        p: &Painter,
        graph: &'a Graph,
        colors: &HashMap<Token, Color32>,
        s: f32,
        nav: &Navigation,
    ) -> HashMap<(Token, Token), Vec<String>> {
        let mut names = HashMap::new();
        for card in &graph.cards {
            let Facts::Node { name: node, .. } = &card.node.record.facts else {
                unreachable!()
            };
            for port in card.inputs.iter().chain(&card.outputs) {
                let Facts::Port { name, .. } = &port.record.facts else {
                    unreachable!()
                };
                names.insert(
                    port.key,
                    format!(
                        "{} / {}  #{}",
                        nav.patch
                            .rack_name(card.node.key)
                            .or(node.as_deref())
                            .unwrap_or("Unnamed"),
                        nav.patch
                            .rack_name(port.key)
                            .or(name.as_deref())
                            .unwrap_or("Unnamed"),
                        port.key.id
                    ),
                );
            }
        }
        let mut connected = HashMap::new();
        let mut wires: Vec<_> = graph
            .wires
            .iter()
            .map(|w| {
                (
                    self.cables.contains(&w.link.key)
                        || self
                            .active
                            .iter()
                            .any(|t| t.matches(w.from) || t.matches(w.to)),
                    w,
                )
            })
            .collect();
        if let Some(order) = &self.frozen {
            wires.sort_by_key(|(_, w)| order.iter().position(|k| *k == w.link.key));
        } else {
            wires.sort_by_key(|(lit, _)| *lit);
        }
        wires.sort_by_key(|(_, w)| nav.front_wire(w));
        for (highlight, wire) in wires {
            if highlight {
                self.lit.extend([wire.from, wire.to]);
            }

            self.items.push(&wire.link);
            #[cfg(feature = "gui-qa")]
            self.drawn.push([
                wire.link.key.id,
                wire.from.0.id,
                wire.from.1.id,
                wire.to.0.id,
                wire.to.1.id,
            ]);
            let a = self.pins[&wire.from];
            let b = self.pins[&wire.to];
            let Facts::Link { state, error, .. } = &wire.link.record.facts else {
                unreachable!()
            };
            let state = state.as_deref().unwrap_or("unknown");
            let color = match state {
                "active" => colors[&wire.from.1],
                "paused" => GOLD,
                "error" => RED,
                _ => DIM,
            };
            for (key, dir, peer) in [(wire.from, "to", wire.to.1), (wire.to, "from", wire.from.1)] {
                connected.entry(key).or_insert_with(Vec::new).push(format!(
                    "Link #{}   {dir} {}   ·   {state} {}",
                    wire.link.key.id,
                    names[&peer],
                    error.as_deref().unwrap_or_default()
                ));
            }
            let color = if (!self.active.is_empty() || !self.cables.is_empty()) && !highlight {
                color.gamma_multiply(0.32)
            } else {
                color
            };
            let points = super::patchbay::curve(a, b, s);
            let selected = self.picked.contains(&wire.link.key);
            let width = if selected {
                4.8
            } else if highlight {
                3.8
            } else {
                2.
            };
            let front = nav.front_wire(wire);
            let mut draw = |shape: Shape| {
                if front {
                    self.front.push(shape);
                } else {
                    p.add(shape);
                }
            };
            for (weight, ink) in [(if selected { 7.5 } else { 6. }, BG), (width, color)] {
                draw(
                    epaint::CubicBezierShape::from_points_stroke(
                        points,
                        false,
                        Color32::TRANSPARENT,
                        Stroke::new((weight * s).max(if highlight { 2. } else { 0.8 }), ink),
                    )
                    .into(),
                );
            }
            if state != "active" {
                let galley = p.layout_no_wrap(state.into(), FontId::proportional(13. * s), color);
                let rect = Align2::CENTER_BOTTOM.anchor_size(a.lerp(b, 0.5), galley.size());
                draw(Shape::galley(rect.min, galley, color));
            }
        }
        connected
    }

    fn card(
        &mut self,
        ui: &mut Ui,
        card: &'a Card,
        r: Rect,
        s: f32,
        links: &HashMap<(Token, Token), Vec<String>>,
        nav: &Navigation,
    ) {
        self.items.push(&card.node);
        let Facts::Node {
            name,
            description,
            class,
            device,
            state,
            error,
            ..
        } = &card.node.record.facts
        else {
            unreachable!()
        };
        let class = class.as_deref().unwrap_or("Unknown");
        let state = state.as_deref().unwrap_or("unknown");
        let idle = matches!(state, "idle" | "suspended" | "creating");
        let (kind, accent) = if nav.patch.rack_name(card.node.key).is_some() {
            (
                if nav.patch.diagnostic() {
                    "Rack   ·   Native DSP"
                } else {
                    "Rack   ·   Safety mute"
                },
                GOLD,
            )
        } else if device.is_some() {
            ("Device", GOLD)
        } else if class.starts_with("Stream/") {
            ("Application", BLUE)
        } else if class == "Midi/Device" {
            ("MIDI device", GOLD)
        } else if class == "Audio/Source/Virtual" {
            ("Virtual source", LILAC)
        } else if class == "Audio/Source" {
            ("Source", LILAC)
        } else if class == "Audio/Sink" {
            ("Sink", MINT)
        } else {
            (class, DIM)
        };
        let p = ui.painter();
        let selected = self.selected.contains(&card.node.key);
        let hover = self.hover.is_some_and(|h| h.node == card.node.key);
        let peer = self.lit.iter().any(|(key, _)| *key == card.node.key);
        let outline = if selected {
            MINT
        } else if hover {
            TEXT
        } else if peer {
            BLUE
        } else {
            BORDER
        };
        p.rect(
            r,
            8,
            if state == "error" {
                Color32::from_rgb(53, 32, 40)
            } else if idle {
                Color32::from_rgb(18, 25, 33)
            } else {
                PANEL
            },
            Stroke::new(if selected || hover { 2. } else { 1. }, outline),
            StrokeKind::Inside,
        );
        let header = r.with_max_y(r.top() + 46. * s);
        let accent = match state {
            "error" => RED,
            _ if idle => DIM,
            _ => accent,
        };
        p.rect_filled(
            Rect::from_min_size(r.min + vec2(12., 10.) * s, vec2(3., 28.) * s),
            2,
            accent,
        );
        let title = name
            .as_deref()
            .or(description.as_deref())
            .unwrap_or("Unnamed");
        let tag = kind;
        let id = card.node.record.id;
        let left = header.with_max_x(
            nav.level_rect(card.node.key)
                .or_else(|| nav.meter_rect(card.node.key))
                .map_or(r.right() - 12. * s, |rect| rect.left() - 6. * s),
        );
        let at = r.min + vec2(24., 15.) * s;
        let mut job = text::LayoutJob::simple_singleline(
            self.titles[&card.node.key].clone(),
            FontId::proportional(17. * s),
            TEXT,
        );
        job.wrap = text::TextWrapping::truncate_at_width((left.right() - at.x).max(1.));
        let title_line = p.layout_job(job);
        let pos = Align2::LEFT_CENTER.anchor_size(at, title_line.size()).min;
        p.with_clip_rect(left)
            .galley(pos, title_line, if idle { DIM } else { TEXT });
        label(
            &p.with_clip_rect(left),
            r.min + vec2(24., 32.) * s,
            Align2::LEFT_CENTER,
            tag,
            12. * s,
            accent,
        );
        ui.interact(
            header.intersect(ui.clip_rect()),
            Id::unique(card.node.key),
            Sense::hover(),
        )
        .on_hover_text(format!(
            "{title}   #{id}\n{}\n{class}   ·   {state}   {}",
            description.as_deref().unwrap_or("No description"),
            error.as_deref().unwrap_or_default()
        ));
        p.line_segment(
            [header.left_bottom(), header.right_bottom()],
            Stroke::new(1., BORDER),
        );

        for (input, side) in [(true, &card.inputs), (false, &card.outputs)] {
            for port in side {
                self.items.push(port);
                let key = (card.node.key, port.key);
                let point = self.pins[&key];
                let Facts::Port {
                    name,
                    media,
                    format,
                    channel,
                    physical,
                    ..
                } = &port.record.facts
                else {
                    unreachable!()
                };
                let name = name.as_deref().unwrap_or("Unnamed");
                let (tag, ink) = match media {
                    Some(Media::Audio) => ("", channel_color(channel.as_deref())),
                    Some(Media::Midi) if port.record.facts.route_media() == Some("ump") => {
                        ("UMP ", GOLD)
                    }
                    Some(Media::Midi) => ("MIDI ", GOLD),
                    Some(Media::Control) => ("CTRL ", LILAC),
                    Some(Media::Video) => ("VIDEO ", BLUE),
                    None if card.video_only() => ("VIDEO ", BLUE),
                    None => ("? ", DIM),
                };
                let display = nav.patch.rack_name(port.key).unwrap_or(name);
                let mut text = format!("{tag}{}", display.strip_prefix(tag).unwrap_or(display));
                if let Some(ch) = channel
                    && !display.ends_with(ch)
                {
                    text.push_str(&format!(" {ch}"))
                }
                if class == "Midi/Device" {
                    let short = display.split_once(": ").map_or(display, |(_, s)| s);
                    let short = short
                        .strip_suffix(" (capture)")
                        .or_else(|| short.strip_suffix(" (playback)"))
                        .unwrap_or(short);
                    let dir = if input { "In" } else { "Out" };
                    text = format!("{dir} · {short}");
                } else if *physical == Some(true) {
                    text.insert_str(0, "HW ")
                }
                let connected = links.get(&key);
                let lit =
                    self.lit.contains(&key) || self.active.iter().any(|t| t.port == Some(port.key));
                let radius = if s >= MIN_PIN_SCALE {
                    (5. * s).max(2.25)
                } else {
                    5. * s
                };
                if lit {
                    p.circle_stroke(point, (8. * s).max(radius + 1.), Stroke::new(1.5, TEXT));
                }
                let fill = if connected.is_some() { ink } else { BG };
                let edge = Stroke::new(1.6 * s, if connected.is_some() { ink } else { DIM });
                if *media == Some(Media::Audio) {
                    p.circle(point, radius, fill, edge);
                } else {
                    p.rect(
                        Rect::from_center_size(point, Vec2::splat(2. * radius)),
                        1,
                        fill,
                        edge,
                        StrokeKind::Middle,
                    );
                }
                let (sign, anchor, dir) = if input {
                    (1., Align2::LEFT_CENTER, "Input")
                } else {
                    (-1., Align2::RIGHT_CENTER, "Output")
                };
                let hit =
                    Rect::from_center_size(point + vec2(sign * 84. * s, 0.), vec2(186., 22.) * s);
                label(
                    &p.with_clip_rect(hit.shrink2(vec2(8. * s, 0.))),
                    point + vec2(sign * 14. * s, 0.),
                    anchor,
                    text,
                    14. * s,
                    if lit {
                        ink
                    } else if connected.is_some() {
                        TEXT
                    } else {
                        DIM
                    },
                );
                let wires = connected
                    .map(|l| l.join("\n"))
                    .unwrap_or_else(|| "Unlinked".into());
                if s < MIN_PIN_SCALE {
                    continue;
                }
                let mut hover = hit;
                if input {
                    hover.min.x = point.x - pin_reach(s);
                } else {
                    hover.max.x = point.x + pin_reach(s);
                }
                ui.interact(
                    hover.intersect(ui.clip_rect()),
                    Id::unique(key),
                    Sense::hover(),
                )
                .on_hover_text(format!(
                    "{}   /   {display}   #{}\n{dir}   ·   {}   ·   {}\n{wires}",
                    self.titles[&card.node.key],
                    port.key.id,
                    if *media == Some(Media::Midi) {
                        "All channels"
                    } else {
                        channel.as_deref().unwrap_or("Unknown channel")
                    },
                    format.as_deref().unwrap_or("Unknown format")
                ));
            }
        }
    }
}

fn over_floating_window(ui: &Ui, nav: &Navigation) -> bool {
    #[cfg(feature = "studio")]
    let parameters = nav.patch.rack_library.is_some()
        || nav
            .mixer
            .as_ref()
            .and_then(|page| page.studio.as_ref())
            .is_some_and(|panel| panel.browsing_parameters());
    #[cfg(not(feature = "studio"))]
    let parameters = false;
    (parameters || nav.devices_open() || nav.patch.managed.as_ref().is_some_and(|a| a.open))
        && ui
            .ctx()
            .pointer_latest_pos()
            .and_then(|p| ui.ctx().layer_id_at(p))
            .is_some_and(|l| l != ui.layer_id())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Direction, Inventory, Record};

    fn add(inv: &mut Inventory, id: u32, facts: Facts) {
        let token = inv.announce(id);
        inv.update(token, |_| Record {
            id,
            serial: Some(id.into()),
            permissions: 0o400,
            facts,
        });
    }

    fn node() -> Facts {
        Facts::Node {
            name: Some("Duplicate".into()),
            description: None,
            class: None,
            state: Some("idle".into()),
            device: None,
            profile: None,
            application: None,
            client: None,
            target: None,
            stream: None,
            error: None,
        }
    }

    fn port(node: u32, direction: Direction, local_id: u32) -> Facts {
        Facts::Port {
            node: Some(node),
            local_id: Some(local_id),
            name: None,
            direction,
            channel: None,
            format: None,
            media: None,
            physical: None,
            monitor: None,
            alsa_card: None,
        }
    }

    fn project(inv: &Inventory) -> Graph {
        Graph::project(inv, inv.snapshot().unwrap())
    }

    #[test]
    fn only_portless_internal_drivers_leave_the_canvas() {
        let mut inv = Inventory::new(1);
        for (id, title) in [
            (1, "Dummy-Driver"),
            (2, "Freewheel-Driver"),
            (3, "Unknown"),
            (4, "Dummy-Driver"),
            (5, "Freewheel-Driver"),
        ] {
            let mut n = node();
            if let Facts::Node { name, class, .. } = &mut n {
                *name = Some(title.into());
                if id == 5 {
                    *class = Some("Audio/Sink".into());
                }
            }
            add(&mut inv, id, n);
        }
        add(&mut inv, 6, port(4, Direction::Input, 0));
        let raw = project(&inv);
        assert_eq!(raw.cards.len(), 5);
        let canvas = raw.for_canvas();
        assert_eq!(
            canvas
                .cards
                .iter()
                .map(|c| c.node.key.id)
                .collect::<Vec<_>>(),
            [3, 4, 5]
        );
    }

    #[test]
    fn passive_meter_links_never_enter_the_canvas_or_saved_layout() {
        let mut inv = Inventory::new(1);
        add(&mut inv, 1, node());
        let mut monitor = node();
        if let Facts::Node { name, class, .. } = &mut monitor {
            *name = Some("shoal.level-monitor".into());
            *class = Some("Filter".into());
        }
        add(&mut inv, 2, monitor);
        add(&mut inv, 3, port(1, Direction::Output, 0));
        add(&mut inv, 4, port(2, Direction::Input, 0));
        add(
            &mut inv,
            5,
            Facts::Link {
                output_node: 1,
                output_port: 3,
                input_node: 2,
                input_port: 4,
                state: Some("active".into()),
                error: None,
            },
        );
        let raw = project(&inv);
        assert_eq!(raw.wires.len(), 1);
        let visible = raw.for_canvas();
        assert!(visible.wires.is_empty());
        assert_eq!(visible.cards.len(), 1);
        assert_eq!(visible.cards[0].node.key, inv.token(1));
    }

    #[test]
    fn video_visibility_is_reversible_without_a_new_snapshot() {
        use crate::session::{Session, layout::Layout, store::Interface};
        use std::sync::Arc;
        let mut settings: Interface =
            serde_json::from_str(r#"{"confirm_external_disconnect":true}"#).unwrap();
        assert!(!settings.show_video_nodes);
        let mut inv = Inventory::new(1);
        for (id, kind) in [
            (1, "Video/Source"),
            (2, "Stream/Input/Video"),
            (3, "Audio/Source"),
            (4, "Video/Source"),
        ] {
            let mut facts = node();
            if let Facts::Node { class, name, .. } = &mut facts {
                *class = Some(kind.into());
                *name = Some(format!("capture-{id}"));
            }
            add(&mut inv, id, facts);
        }
        add(&mut inv, 5, port(1, Direction::Output, 0));
        add(&mut inv, 6, port(2, Direction::Input, 0));
        add(
            &mut inv,
            7,
            Facts::Link {
                output_node: 1,
                output_port: 5,
                input_node: 2,
                input_port: 6,
                state: Some("active".into()),
                error: None,
            },
        );
        let mut audio = port(4, Direction::Output, 0);
        if let Facts::Port { media, .. } = &mut audio {
            *media = Some(Media::Audio);
        }
        add(&mut inv, 8, audio);
        let mut view = View::initial(1);
        view.phase = Phase::Live;
        view.graph = Some(Arc::new(project(&inv)));
        let mut filter = crate::gui::CanvasFilter::default();
        let mut layout = Layout::new(Session::new().unwrap());
        let mut ws = crate::workspace::Workspace::default();
        let size = [1280., 720.];
        layout.reconcile(view.graph.as_ref().unwrap(), &mut ws, size);
        ws.positions.insert(inv.token(1), [880., 390.]);
        layout.capture(&ws).unwrap();
        let saved = layout.draft.clone();
        let hidden = filter.view(&view, settings.show_video_nodes).graph.unwrap();
        assert_eq!(
            hidden
                .cards
                .iter()
                .map(|c| c.node.key.id)
                .collect::<Vec<_>>(),
            [3, 4]
        );
        assert!(hidden.wires.is_empty());
        layout.reconcile(&hidden, &mut ws, size);
        assert!(!ws.positions.contains_key(&inv.token(1)));
        layout.capture(&ws).unwrap();
        assert!(!layout.changed(&saved));
        settings.show_video_nodes = true;
        let reloaded: Interface =
            serde_json::from_value(serde_json::to_value(settings).unwrap()).unwrap();
        assert!(reloaded.confirm_external_disconnect);
        let all = filter.view(&view, reloaded.show_video_nodes).graph.unwrap();
        assert_eq!((all.cards.len(), all.wires.len()), (4, 1));
        layout.reconcile(&all, &mut ws, size);
        assert_eq!(ws.positions[&inv.token(1)], [880., 390.]);
    }

    #[test]
    fn stream_alias_is_local_to_one_live_card() {
        let mut inv = Inventory::new(1);
        let mut stream = node();
        if let Facts::Node { name, class, .. } = &mut stream {
            *name = Some("Chromium".into());
            *class = Some("Stream/Output/Audio".into());
        }
        add(&mut inv, 1, stream.clone());
        add(&mut inv, 2, stream.clone());
        let graph = project(&inv);
        let body = Rect::from_min_size(Pos2::ZERO, vec2(1280., 900.));
        let ctx = Context::default();
        let mut nav = Navigation::default();
        nav.sync(&graph, 1, body, true);
        nav.edit_alias(inv.token(1));
        for events in [vec![], vec![Event::Text("Radio".into())]] {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(body),
                    events,
                    ..Default::default()
                },
                |ui| nav.panel(ui, body, &graph),
            );
            output.textures_delta.clear();
        }
        for card in &graph.cards {
            assert_eq!(
                nav.card_title(&graph, card),
                if card.node.key.id == 1 {
                    "Radio"
                } else {
                    "Chromium"
                }
            );
            assert_eq!(crate::workspace::friendly(&graph, card), "Chromium");
        }
        inv.remove(1);
        add(&mut inv, 1, stream);
        let next = project(&inv);
        nav.sync(&next, 2, body, true);
        assert!(
            next.cards
                .iter()
                .all(|c| nav.card_title(&next, c) == "Chromium")
        );
    }

    #[test]
    fn device_panel_locates_one_node_without_reserving_canvas_height() {
        let mut inv = Inventory::new(1);
        let title = "AD104 High Definition Audio Controller Digital Stereo (HDMI)";
        for id in [63, 64] {
            add(
                &mut inv,
                id,
                Facts::Device {
                    hardware: None,
                    name: Some(format!("hw-{id}")),
                    description: Some(title.into()),
                    class: Some("Audio/Device".into()),
                },
            );
        }
        let mut output = node();
        if let Facts::Node { device, class, .. } = &mut output {
            *device = Some(64);
            *class = Some("Audio/Sink".into());
        }
        add(&mut inv, 83, output);
        let graph = project(&inv);
        for (width, edit) in [(700., false), (1280., true), (2560., true)] {
            let ctx = Context::default();
            ctx.style_mut_of(Theme::Dark, |s| s.animation_time = 0.);
            let mut nav = Navigation::default();
            nav.patch.enabled = edit;
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, 900.));
            let top = screen.with_max_y(60.);
            let body = screen.with_min_y(60.).with_max_y(858.);
            let mut frame = |events| {
                let mut output = ctx.run_ui(
                    RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        nav.sync(&graph, 1, nav.area(body), true);
                        nav.toolbar(ui, top, &graph);
                        nav.panel(ui, body, &graph);
                        nav.sync(&graph, 1, nav.area(body), true);
                        if nav.devices_open() {
                            assert_eq!(nav.area(body), body);
                        }
                        if !over_floating_window(ui, &nav) {
                            nav.input(ui, nav.area(body), &graph);
                        }
                        assert_eq!(nav.size[1], body.height() - 76.);
                    },
                );
                output.textures_delta.clear();
                output
                    .shapes
                    .into_iter()
                    .filter_map(|s| {
                        let Shape::Text(t) = s.shape else { return None };
                        let rect = t.galley.rect.translate(t.pos.to_vec2());
                        if t.galley.text() == title || t.galley.text() == "Devices" {
                            assert!(
                                s.clip_rect.expand(1.).contains_rect(rect),
                                "{width} {rect:?} {:?}",
                                s.clip_rect
                            );
                        }
                        Some((t.galley.text().to_owned(), rect.center()))
                    })
                    .collect::<HashMap<_, _>>()
            };
            let labels = frame(vec![]);
            assert!(!labels.contains_key(title));
            let click = |pos, pressed| {
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]
            };
            let pos = labels["Devices"];
            frame(click(pos, true));
            frame(click(pos, false));
            let labels = frame(vec![]);
            assert!(labels.contains_key("1 node") && labels.contains_key("0 nodes"));
            let pos = labels["Hide devices without nodes"];
            frame(click(pos, true));
            frame(click(pos, false));
            let labels = frame(vec![]);
            assert!(labels.contains_key("1 node") && !labels.contains_key("0 nodes"));
            let pos = labels["Device, node, type or ID"];
            frame(click(pos, true));
            frame(click(pos, false));
            frame(vec![Event::Text("#83".into())]);
            let labels = frame(vec![]);
            assert!(labels.contains_key("1 of 2 devices") && labels.contains_key("Locate"));
            let pos = labels["Locate"];
            frame(click(pos, true));
            frame(click(pos, false));
            assert!(frame(vec![]).contains_key("Inspector"));
            assert_eq!(nav.ws.focus(), Some(Target::node(graph.cards[0].node.key)));
            assert_eq!(nav.patch.enabled, edit);
        }
    }

    #[test]
    fn reused_node_and_reordered_ports_do_not_retarget_wires() {
        let mut inv = Inventory::new(1);
        add(&mut inv, 1, node());
        add(&mut inv, 2, node());
        add(&mut inv, 3, port(1, Direction::Output, 1));
        add(&mut inv, 4, port(2, Direction::Input, 0));
        for id in [5, 6] {
            add(
                &mut inv,
                id,
                Facts::Link {
                    output_node: 1,
                    output_port: 3,
                    input_node: 2,
                    input_port: 4,
                    state: Some("active".into()),
                    error: None,
                },
            );
        }
        let first = project(&inv);
        let original = first.wires[0].from;
        add(&mut inv, 7, port(1, Direction::Output, 0));
        let changed = project(&inv);
        assert_eq!(changed.cards[0].outputs[1].key, original.1);
        assert_eq!(changed.wires[0].from, original);
        inv.remove(1);
        assert!(inv.snapshot().is_err());
        add(&mut inv, 1, node());
        assert_ne!(project(&inv).wires[0].from, original);

        // Exercise a command drag through a mid-gesture removal, secondary
        // click and cancel. No editing callbacks exist in the read-only canvas.
        let ctx = Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1920., 1080.));
        let mut pos = Pos2::ZERO;
        let before = project(&inv);
        let mut first_pass = ctx.run_ui(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let mut scene = Scene::default();
                let mut nav = Navigation::default();
                nav.sync(&before, 1, ui.max_rect(), true);
                scene.paint(ui, ui.max_rect(), &before, &nav);
                pos = scene.pins[&before.wires[0].from];
            },
        );
        first_pass.textures_delta.clear();
        let mods = Modifiers::COMMAND;
        let button = |button, pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: mods,
        };
        let events = [
            Event::PointerMoved(pos),
            button(PointerButton::Primary, true),
            Event::PointerMoved(pos + vec2(120., 0.)),
            button(PointerButton::Primary, false),
            button(PointerButton::Secondary, true),
            button(PointerButton::Secondary, false),
            Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            },
        ];
        for (i, event) in events.into_iter().enumerate() {
            if i == 2 {
                inv.remove(7);
            }
            if i == 3 {
                add(&mut inv, 9, node());
            }
            let graph = project(&inv);
            let input = RawInput {
                screen_rect: Some(screen),
                events: vec![event],
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let mut scene = Scene::default();
                let mut nav = Navigation::default();
                nav.sync(&graph, 1, ui.max_rect(), true);
                nav.input(ui, ui.max_rect(), &graph);
                scene.paint(ui, ui.max_rect(), &graph, &nav);
                let ids: Vec<_> = scene
                    .items
                    .iter()
                    .filter(|i| matches!(i.record.facts, Facts::Link { .. }))
                    .map(|i| i.key.id)
                    .collect();
                assert_eq!(ids, [5, 6]);
                assert_eq!(scene.pins.len(), if i < 2 { 3 } else { 2 });
            });
            assert!(!output.shapes.is_empty());
            output.textures_delta.clear();
        }
    }
    #[test]
    fn zoomed_out_drag_patches_across_canvas_without_moving_cards() {
        use crate::{patch::Pair, workspace::Camera};
        let mut inv = Inventory::new(1);
        add(&mut inv, 1, node());
        add(&mut inv, 2, node());
        add(&mut inv, 3, port(1, Direction::Output, 0));
        add(&mut inv, 4, port(2, Direction::Input, 0));
        let clip = Rect::from_min_size(Pos2::ZERO, vec2(1600., 960.));
        for (scale, kind, reverse) in [
            (0.83, Media::Audio, false),
            (0.5, Media::Audio, false),
            (0.25, Media::Audio, false),
            (0.5, Media::Midi, true),
            (0.5, Media::Midi, false),
        ] {
            let mut g = project(&inv);
            for c in &mut g.cards {
                c.node.record.permissions = 0o700;
                for p in c.inputs.iter_mut().chain(&mut c.outputs) {
                    p.record.permissions = 0o500;
                    if let Facts::Port { media, format, .. } = &mut p.record.facts {
                        *media = Some(kind);
                        if kind == Media::Midi {
                            *format = Some("8 bit raw midi".into());
                        }
                    }
                }
            }
            if kind == Media::Midi {
                if let Facts::Node { class, .. } = &mut g.cards[0].node.record.facts {
                    *class = Some("Midi/Bridge".into());
                }
                if let Facts::Port {
                    alsa_card, name, ..
                } = &mut g.cards[0].outputs[0].record.facts
                {
                    *alsa_card = Some(5);
                    *name = Some("LPK25: MIDI 1 (capture)".into());
                }
            }
            let g = g.for_canvas();
            let source = g.canvas_end((inv.token(1), inv.token(3))).0;
            assert_eq!(source != inv.token(1), kind == Media::Midi);
            let mut nav = Navigation::default();
            nav.sync(&g, 1, clip, true);
            nav.patch.enabled = true;
            nav.ws.camera = Camera {
                scale,
                offset: [0., 0.],
            };
            nav.ws.positions.insert(source, [0., 0.]);
            nav.ws
                .positions
                .insert(inv.token(2), [1200. / scale, 400. / scale]);
            let before = nav.ws.positions.clone();
            let start = nav.origin + vec2(CARD_WIDTH * scale + 8., FIRST_PIN * scale);
            let end = nav.origin + vec2(1200. - 8., 400. + FIRST_PIN * scale);
            let (start, end) = if reverse { (end, start) } else { (start, end) };
            let button = |pos, pressed| Event::PointerButton {
                pos,
                pressed,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            };
            let input = RawInput {
                events: vec![
                    button(start, true),
                    Event::PointerMoved(end),
                    button(end, false),
                ],
                ..Default::default()
            };
            let mut out = Context::default().run_ui(input, |ui| nav.input(ui, clip, &g));
            out.textures_delta.clear();
            assert_eq!(nav.ws.positions, before);
            assert_eq!(
                nav.patch.pending,
                [Pair(
                    (inv.token(1), inv.token(3)),
                    (inv.token(2), inv.token(4))
                )]
            );
        }
    }

    #[test]
    fn raised_wire_crosses_background_card_but_not_its_own_or_a_raised_pin() {
        use crate::workspace::{Camera, Member};
        let mut inv = Inventory::new(9);
        for id in 1..=3 {
            add(&mut inv, id, node());
        }
        add(&mut inv, 4, port(1, Direction::Output, 0));
        add(&mut inv, 5, port(2, Direction::Input, 0));
        add(&mut inv, 6, port(3, Direction::Input, 0));
        add(
            &mut inv,
            7,
            Facts::Link {
                output_node: 1,
                output_port: 4,
                input_node: 2,
                input_port: 5,
                state: Some("active".into()),
                error: None,
            },
        );
        let g = project(&inv);
        let mut nav = Navigation::default();
        nav.sync(
            &g,
            1,
            Rect::from_min_size(Pos2::ZERO, vec2(1600., 960.)),
            true,
        );
        nav.ws.camera = Camera::default();
        for (id, x) in [(1, 0.), (2, 1050.), (3, 500.)] {
            nav.ws.positions.insert(inv.token(id), [x, 0.]);
        }
        let point = nav.origin + vec2(500., FIRST_PIN);
        assert_eq!(nav.target_at(&g, point).unwrap().port, Some(inv.token(6)));
        nav.ws.select(Target::node(inv.token(1)), false);
        nav.ws.raise(inv.token(1));
        assert_eq!(nav.target_at(&g, point), None);
        assert_eq!(nav.wires_at(&g, point), vec![inv.token(7)]);
        nav.patch.enabled = true;
        assert_eq!(nav.target_at(&g, point).unwrap().port, Some(inv.token(6)));
        nav.patch.enabled = false;
        assert_eq!(
            nav.target_at(&g, nav.origin + vec2(CARD_WIDTH, FIRST_PIN))
                .unwrap()
                .port,
            Some(inv.token(4))
        );
        assert!(nav.ws.selected.contains(Member::Node(inv.token(1))));
        nav.ws.raise(inv.token(3));
        assert_eq!(nav.target_at(&g, point).unwrap().port, Some(inv.token(6)));
        assert!(nav.wires_at(&g, point).is_empty());
    }
    #[test]
    fn selection_snapshot_survives_additions_but_never_retargets_reused_ids() {
        use crate::workspace::{Camera, Combine, Member};
        let mut inv = Inventory::new(9);
        add(&mut inv, 1, node());
        add(&mut inv, 2, node());
        add(&mut inv, 3, port(1, Direction::Output, 0));
        add(&mut inv, 4, port(2, Direction::Input, 0));
        let link = || Facts::Link {
            output_node: 1,
            output_port: 3,
            input_node: 2,
            input_port: 4,
            state: Some("paused".into()),
            error: None,
        };
        add(&mut inv, 5, link());
        let mut nav = Navigation::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1600., 960.));
        nav.sync(&project(&inv), 1, screen, true);
        nav.ws.camera = Camera::default();
        let a = inv.token(1);
        let b = inv.token(2);
        nav.ws.positions.insert(a, [50., 50.]);
        nav.ws.positions.insert(b, [800., 50.]);
        let ctx = Context::default();
        let step = |nav: &mut Navigation, g: &Graph, rev, events| {
            let input = RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| {
                nav.sync(g, rev, screen, true);
                nav.input(ui, screen, g);
            })
            .textures_delta
            .clear();
        };
        let start = pos2(500., 120.);
        let end = pos2(750., 220.);
        let press = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        for n in 0..25 {
            let rev = n * 3 + 2;
            let k = inv.token(5);
            step(
                &mut nav,
                &project(&inv),
                rev,
                vec![press(start, true), Event::PointerMoved(end)],
            );
            assert_eq!(nav.wire(), Some(k));
            add(&mut inv, 6, link());
            step(&mut nav, &project(&inv), rev + 1, vec![press(end, false)]);
            assert_eq!(nav.ws.selected.links().collect::<Vec<_>>(), [k]);
            nav.ws.selected.combine([Member::Node(a)], Combine::Add);
            inv.remove(6);
            inv.remove(5);
            add(&mut inv, 5, link());
            step(&mut nav, &project(&inv), rev + 2, vec![]);
            assert_ne!(inv.token(5), k);
            assert_eq!(nav.ws.selected.primary(), Some(Member::Node(a)));
            assert_eq!(nav.ws.selected.links().count(), 0);
        }
        let g = project(&inv);
        let set = nav.ws.selected.clone();
        step(
            &mut nav,
            &g,
            100,
            vec![
                press(start, true),
                Event::PointerMoved(end),
                Event::WindowFocused(false),
            ],
        );
        assert_eq!(nav.ws.selected, set);
        assert!(nav.marquee.is_none());
        nav.ws.positions.insert(b, [50., 50.]);
        assert_eq!(nav.ws.hit(&g, [75., 60.]).unwrap().node, b);
        nav.ws.raise(a);
        assert_eq!(nav.ws.hit(&g, [75., 60.]).unwrap().node, a);
        assert_eq!(nav.patch.sequence, 0);
    }
}
