//! Stable columns for parameter gestures. Only the summary is rounded.
use super::*;

// Thousands of interactive rows would otherwise be laid out every frame.
pub(super) fn bank_page(ui: &mut Ui, t: &Instance, inline: bool) -> Vec<usize> {
    const PAGE: usize = 32;
    let id = ui.make_persistent_id(("parameter-bank", t.id, inline));
    let (mut query, mut page) = ui
        .data(|d| d.get_temp::<(String, usize)>(id))
        .unwrap_or_default();
    if ui
        .add(
            TextEdit::singleline(&mut query)
                .id(id.with("search"))
                .hint_text("Find a parameter"),
        )
        .changed()
    {
        page = 0;
    }
    let search = query.trim().to_lowercase();
    let rows: Vec<_> = t
        .plugin
        .ports
        .iter()
        .enumerate()
        .filter(|(i, b)| {
            (t.plugin.editable(*i) || inline && !b.audio && !b.input)
                && (search.is_empty() || b.name.to_lowercase().contains(&search))
        })
        .map(|(i, _)| i)
        .collect();
    let last = rows.len().saturating_sub(1) / PAGE;
    page = page.min(last);
    ui.horizontal(|ui| {
        if ui.add_enabled(page > 0, Button::new("Previous")).clicked() {
            page -= 1;
        }
        if ui.add_enabled(page < last, Button::new("Next")).clicked() {
            page += 1;
        }
        if rows.is_empty() {
            ui.small("No matches");
        } else {
            ui.small(format!(
                "{}–{} of {}",
                page * PAGE + 1,
                ((page + 1) * PAGE).min(rows.len()),
                rows.len()
            ));
        }
    });
    ui.data_mut(|d| d.insert_temp(id, (query, page)));
    rows.into_iter().skip(page * PAGE).take(PAGE).collect()
}

pub(super) fn summary(value: f32, unit: &str) -> String {
    let number = if value == 0. {
        "0".into()
    } else if value.abs() < 0.001 || value.abs() >= 100_000. {
        format!("{value:.2e}")
    } else {
        let s = format!("{value:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    match unit {
        "" | "normalised" => number,
        _ => format!("{number} {unit}"),
    }
}

// Plugin text may be a program name, a formatted unit or a plain number.
// Avoid inferring a range or a curve from the normalised parameter.
pub(super) fn pretty(name: &str, text: &str) -> String {
    let text = text.trim();
    let (number, unit) = text.split_once(' ').unwrap_or((text, ""));
    let Ok(v) = number.parse::<f64>() else {
        return text.into();
    };
    let unit = unit.trim();
    if !v.is_finite() || v.abs() >= 1e7 || v != 0. && v.abs() < 0.001 {
        return text.into();
    }
    let digits = if v.abs() >= 10. {
        1
    } else if v.abs() >= 1. {
        2
    } else {
        3
    };
    let decimal = format!("{v:.digits$}");
    let compact = decimal.trim_end_matches('0').trim_end_matches('.');
    if name.eq_ignore_ascii_case("Ratio") && unit.is_empty() {
        format!("{compact}:1")
    } else if unit.is_empty() {
        compact.into()
    } else {
        format!("{compact} {unit}")
    }
}

pub(super) fn different(saved: f32, actual: f32) -> bool {
    (saved - actual).abs() > 1e-4 * saved.abs().max(1.)
}

pub(super) fn row(
    ui: &mut Ui,
    name: &str,
    saved: &str,
    status: Option<&str>,
    selected: Option<bool>,
) -> Response {
    let header = selected.is_none();
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), if header { 22. } else { 28. }),
        if header {
            Sense::hover()
        } else {
            Sense::click()
        },
    );
    if !header {
        let fill = if selected == Some(true) {
            ui.visuals().selection.bg_fill
        } else if response.hovered() || response.has_focus() {
            ui.visuals().widgets.hovered.bg_fill
        } else {
            Color32::from_rgb(31, 43, 56)
        };
        ui.painter().rect_filled(rect, 4., fill);
        response.widget_info(|| {
            WidgetInfo::selected(
                Role::Button,
                ui.is_enabled(),
                selected == Some(true),
                format!("{name} {saved}"),
            )
        });
    }
    let r = rect.shrink2(vec2(7., 0.));
    let split = r.right() - (r.width() * 0.38).min(112.);
    let badge = if status.is_some() {
        (r.width() * 0.26).min(68.)
    } else {
        0.
    };
    let cell = |left: f32, right: f32, align: Align, text: &str, color| {
        let area = r.with_min_x(left).with_max_x(right);
        let font = FontId::proportional(if header { 12. } else { 14. });
        let galley = WidgetText::from(RichText::new(text).font(font)).into_galley(
            ui,
            Some(TextWrapMode::Truncate),
            area.width().max(0.),
            TextStyle::Body,
        );
        let pos = Align2([align, Align::Center])
            .align_size_within_rect(galley.size(), area)
            .min;
        ui.painter()
            .galley(pos, galley, if header { DIM } else { color });
    };
    cell(r.left(), split - badge - 4., Align::Min, name, TEXT);
    cell(split, r.right(), Align::Max, saved, MINT);
    if let Some(value) = status {
        cell(split - badge, split, Align::Max, value, GOLD);
    }
    response
}

pub(super) fn input(text: &str, shown: &str) -> String {
    let text = text.trim();
    if shown.ends_with(":1") {
        return text.strip_suffix(":1").unwrap_or(text).trim().into();
    }
    if let Some((_, suffix)) = shown.split_once(' ')
        && let Some(number) = text.strip_suffix(suffix)
        && number.trim().parse::<f64>().is_ok()
    {
        return number.trim().into();
    }
    text.into()
}

impl Panel {
    pub(super) fn display_value(&mut self, t: &Instance, i: usize) -> String {
        let id = t.id;
        let key = t.plugin.key(i);
        let (label, scale, unit) = card::units(t, i);
        let raw = t.controls[&key];
        let report = &self.shown["display"][id.to_string()][&key];
        if t.plugin.ports[i].toggle {
            return if raw == 0. { "Off".into() } else { "On".into() };
        }
        if let Some(text) = report[1].as_str().filter(|s| !s.trim().is_empty())
            && let Some(x) = report[0].as_f64()
        {
            let shown = pretty(label, text);
            if x as f32 == raw {
                self.formatted.insert((id, i), (raw, shown.clone()));
            }
            if x as f32 == raw || self.draft.as_ref().is_some_and(|a| a.matches(id, &key)) {
                return shown;
            }
        }
        if let Some((x, text)) = self.formatted.get(&(id, i))
            && *x == raw
        {
            return text.clone();
        }
        if unit == "normalised" && self.shown.is_null() {
            return "…".into();
        }
        summary(
            card::display(raw, scale),
            if unit == "normalised" { "norm." } else { unit },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saving_keeps_the_next_row_in_place() {
        let ctx = Context::default();
        for width in [196., 374.] {
            let mut first = None;
            for badge in [None, Some("Saving…"), Some("Differs"), None] {
                let mut output = ctx.run_ui(RawInput::default(), |ui| {
                    ui.set_width(width);
                    row(ui, "Attack", "33.7 ms", badge, Some(false));
                    let next = row(ui, "Release", "80 ms", None, Some(false));
                    assert_eq!(*first.get_or_insert(next.rect), next.rect);
                    assert!(ui.min_rect().width() <= width + 1.);
                });
                output.textures_delta.clear();
            }
        }
    }

    #[test]
    fn plugin_text_keeps_units_and_named_values() {
        assert_eq!(pretty("Attack", "33.741467 ms"), "33.7 ms");
        assert_eq!(pretty("Release", "80.000000 ms"), "80 ms");
        assert_eq!(pretty("Ratio", "4.000000  "), "4:1");
        assert_eq!(pretty("Threshold", "0.000000 dB"), "0 dB");
        assert_eq!(pretty("Program", "Zero"), "Zero");
        assert!(!different(0.09909909, 0.0990991));
        assert!(different(0.33, 0.4));
    }

    #[test]
    fn entry_accepts_the_displayed_unit_or_a_bare_number() {
        assert_eq!(input("5 ms", "33.7 ms"), "5");
        assert_eq!(input("10:1", "4:1"), "10");
        assert_eq!(input("-30 dB", "0 dB"), "-30");
        assert_eq!(input("-30", "0 dB"), "-30");
        assert_eq!(input("5 Hz", "10 ms"), "5 Hz");
    }

    #[test]
    fn compact_values_keep_small_nonzero_settings_visible() {
        assert_eq!(summary(0.3367514, "normalised"), "0.337");
        assert_eq!(summary(200., "ms"), "200 ms");
        assert_eq!(summary(-0., ""), "0");
        assert_eq!(summary(0.00001, ""), "1.00e-5");
    }
}
