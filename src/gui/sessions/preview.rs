//! Read-only projection of saved positions. Snap to cells so labels stay legible.
use super::*;
use std::collections::HashMap;
pub(super) fn graph(ui: &mut Ui, s: &Session, nav: &Navigation, g: &Graph, h: f32) {
    let cols = (ui.available_width() / 105.).floor().max(1.) as usize;
    let index = nav.patch.rack_index(g.routing());
    let mut nodes = Vec::new();
    let mut missing = 0;
    for n in &s.nodes {
        let rack = matches!(n.selector, Selector::Rack { .. });
        let absent = !rack && index.unique(&n.selector).is_err();
        missing += usize::from(absent);
        let name = match &n.selector {
            Selector::Rack { id } => s
                .racks
                .iter()
                .flatten()
                .find(|d| d.plan.id == *id)
                .map_or("Rack", |d| d.name.as_str()),
            Selector::Virtual { name, .. } => name,
            Selector::Application { id, .. } => id,
            Selector::Hardware { profile, .. } => profile,
        };
        nodes.push((Some(&n.key), name, n.position, absent, rack));
    }
    for d in s.racks.iter().flatten() {
        if !s
            .nodes
            .iter()
            .any(|n| n.selector == Selector::Rack { id: d.plan.id })
        {
            nodes.push((None, &d.name, None, false, true));
        }
    }
    let rows = nodes.len().div_ceil(cols);
    let h = h.max(rows as f32 * 26. + 12.);
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let painter = ui.painter_at(r);
    painter.rect_filled(r, 6., Color32::from_rgb(14, 20, 27));
    if nodes.is_empty() {
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            "Empty session · no saved routing",
            FontId::proportional(14.),
            DIM,
        );
        return;
    }
    let mut bounds = Rect::NOTHING;
    for (_, _, p, _, _) in &nodes {
        if let Some([x, y]) = p {
            bounds.extend_with(pos2(*x, *y));
        }
    }
    let area = r.shrink2(vec2(53., 16.));
    let mut positions = HashMap::new();
    let mut centers = Vec::with_capacity(nodes.len());
    let grid = cols.min(nodes.len()).max(1);
    let rows = nodes.len().div_ceil(grid);
    let mut used = std::collections::HashSet::new();
    let mut vacant = 0usize;
    let max_rows = (r.height() / 24.).floor().max(1.) as usize;
    let cell = vec2(r.width() / cols as f32, r.height() / max_rows as f32);
    for (i, (key, _, p, _, _)) in nodes.iter().enumerate() {
        let p = if nodes.len() == 1 {
            area.center()
        } else if let Some([x, y]) = p {
            let relative = pos2(*x, *y) - bounds.center();
            area.center()
                + vec2(
                    relative.x * area.width() / bounds.width().max(1.),
                    relative.y * area.height() / bounds.height().max(1.),
                )
        } else {
            pos2(
                area.left()
                    + area.width() * (i % grid) as f32 / grid.saturating_sub(1).max(1) as f32,
                area.top()
                    + area.height() * (i / grid) as f32 / rows.saturating_sub(1).max(1) as f32,
            )
        };
        let mut slot = (((p.y - r.top()) / cell.y) as usize).min(max_rows - 1) * cols
            + (((p.x - r.left()) / cell.x) as usize).min(cols - 1);
        if !used.insert(slot) {
            while used.contains(&vacant) {
                vacant += 1;
            }
            slot = vacant;
            used.insert(slot);
        }
        let p = r.min + vec2((slot % cols) as f32 + 0.5, (slot / cols) as f32 + 0.5) * cell;
        centers.push(p);
        if let Some(key) = key {
            positions.insert(*key, p);
        }
    }
    for route in &s.routes {
        if let (Some(a), Some(b)) = (
            positions.get(&route.output.node),
            positions.get(&route.input.node),
        ) {
            painter.line_segment(
                [*a, *b],
                Stroke::new(1.5, if route.paused.is_some() { DIM } else { MINT }),
            );
        }
    }
    for ((_, name, _, absent, rack), p) in nodes.into_iter().zip(centers) {
        let box_rect = Rect::from_center_size(p, vec2(98., 21.));
        if response.hover_pos().is_some_and(|q| box_rect.contains(q)) {
            response.clone().on_hover_text(name);
        }
        painter.rect_filled(box_rect, 4., Color32::from_rgb(35, 49, 63));
        let color = if absent {
            Color32::LIGHT_RED
        } else if rack {
            Color32::GOLD
        } else {
            TEXT
        };
        painter.with_clip_rect(box_rect.intersect(r)).text(
            p,
            Align2::CENTER_CENTER,
            name.chars().take(16).collect::<String>(),
            FontId::proportional(11.),
            color,
        );
    }
    if missing > 0 {
        ui.colored_label(
            Color32::LIGHT_RED,
            format!("{missing} unavailable or ambiguous · shown in red"),
        );
    }
}
