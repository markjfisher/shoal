//! Rack navigation and tool strips. Keep wrapping local to each group of tools.
use super::*;

const VIOLET: Color32 = Color32::from_rgb(193, 170, 255);
const BLUE: Color32 = Color32::from_rgb(126, 190, 255);

#[derive(Clone, Copy)]
pub(super) enum Strip {
    Midi,
    Structure,
    Layout,
}

fn mark_strip(ui: &mut Ui, strip: Strip) {
    let (area, _) = ui.allocate_exact_size(vec2(24., 22.), Sense::hover());
    let p = ui.painter();
    let at = |x, y| area.center() + vec2(x, y);
    match strip {
        Strip::Midi => {
            for x in [-8., -4., 0., 4., 8.] {
                p.rect_filled(Rect::from_center_size(at(x, 0.), vec2(3., 14.)), 1., VIOLET);
            }
            for x in [-6., -2., 6.] {
                p.rect_filled(Rect::from_center_size(at(x, -3.), vec2(3., 8.)), 0., PANEL);
            }
        }
        Strip::Structure => {
            for y in [-6., 6.] {
                p.line_segment([at(-7., 0.), at(7., y)], Stroke::new(1.5, MINT));
                p.circle_filled(at(7., y), 3., MINT);
            }
            p.circle_filled(at(-7., 0.), 3., MINT);
        }
        Strip::Layout => {
            for x in [-5., 5.] {
                for y in [-4., 4.] {
                    p.rect_filled(Rect::from_center_size(at(x, y), vec2(8., 6.)), 1., BLUE);
                }
            }
        }
    }
}

pub(super) fn strip(ui: &mut Ui, strip: Strip, tools: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(PANEL)
        .corner_radius(7)
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            compact(ui);
            ui.horizontal_wrapped(|ui| {
                mark_strip(ui, strip);
                tools(ui);
            });
        });
}

fn compact(ui: &mut Ui) {
    // Set the row height before laying out the first label or icon.
    ui.spacing_mut().interact_size.y = 28.;
    ui.spacing_mut().item_spacing = vec2(6., 4.);
    ui.spacing_mut().button_padding = vec2(8., 4.);
    ui.style_mut().override_font_id = Some(FontId::proportional(15.));
}

pub(super) fn divider(ui: &mut Ui) {
    ui.add(Separator::default().vertical().spacing(8.).shrink(5.));
}

pub(super) fn views(ui: &mut Ui, tools: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| {
        compact(ui);
        ui.horizontal_wrapped(tools);
    });
}

pub(super) fn tab(ui: &mut Ui, enabled: bool, label: &str, selected: bool) -> Response {
    let text = RichText::new(label)
        .size(16.)
        .color(if selected { MINT } else { DIM });
    let response = ui.add_enabled(
        enabled,
        Button::new(text)
            .frame_when_inactive(false)
            .selected(selected),
    );
    if selected {
        let rect = response.rect.shrink2(vec2(6., 0.));
        ui.painter().line_segment(
            [rect.left_bottom(), rect.right_bottom()],
            Stroke::new(2., MINT),
        );
    }
    response
}

pub(super) fn midi(
    ui: &mut Ui,
    thru: bool,
    listen: &str,
    send: &str,
    transpose: i8,
    enabled: bool,
) -> bool {
    let mut clicked = false;
    strip(ui, Strip::Midi, |ui| {
        ui.add(Label::new(RichText::new("MIDI In").color(VIOLET)).extend());
        let (arrow, _) = ui.allocate_exact_size(vec2(14., 12.), Sense::hover());
        ui.painter().arrow(
            arrow.left_center(),
            vec2(arrow.width(), 0.),
            Stroke::new(1.5, VIOLET),
        );
        let destination = if thru { "MIDI Out" } else { "plugins" };
        ui.add(Label::new(RichText::new(destination).color(VIOLET)).extend());
        divider(ui);
        ui.add(Label::new(listen).extend());
        ui.add(Label::new(RichText::new(format!("·  {send}")).color(DIM)).extend());
        ui.add(Label::new(format!("·  {transpose:+} st")).extend());
        ui.add_space(4.);
        clicked = ui
            .add_enabled(
                enabled,
                Button::new(if thru {
                    "MIDI settings…"
                } else {
                    "MIDI & audio ports…"
                }),
            )
            .clicked();
    });
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midi_text_aligns_with_settings_and_wraps_inside_the_pane() {
        let ctx = Context::default();
        for width in [1080., 360., 240.] {
            for thru in [false, true] {
                for enabled in [true, false] {
                    let mut output = ctx.run_ui(RawInput::default(), |ui| {
                        ui.set_width(width);
                        midi(ui, thru, "All channels", "Keep channel", 0, enabled);
                        assert!(ui.min_rect().width() <= width + 1.);
                    });
                    output.textures_delta.clear();
                    let labels: Vec<_> = output
                        .shapes
                        .iter()
                        .filter_map(|shape| {
                            if let Shape::Text(t) = &shape.shape {
                                Some((t.galley.text(), t.pos.y + t.galley.size().y / 2.))
                            } else {
                                None
                            }
                        })
                        .collect();
                    assert_eq!(labels.len(), 6, "{labels:?}");
                    assert_eq!(labels[0].0, "MIDI In");
                    assert_eq!(
                        labels[1],
                        (if thru { "MIDI Out" } else { "plugins" }, labels[0].1)
                    );
                    if width > 900. {
                        assert!(
                            labels.iter().all(|(_, y)| (y - labels[0].1).abs() <= 1.),
                            "{labels:?}"
                        );
                    } else {
                        assert!(labels[5].1 > labels[0].1, "{labels:?}");
                    }
                }
            }
        }
    }
}
