//! Window-local menu visibility. Keep session polling and shortcuts independent of painting.
use super::*;

#[derive(Default)]
pub(super) struct Strip {
    visible: bool,
    armed: Option<Key>,
}

impl Strip {
    fn input(&mut self, events: &[Event]) {
        for event in events {
            match *event {
                Event::Key {
                    key: key @ (Key::AltLeft | Key::AltRight),
                    pressed,
                    repeat,
                    modifiers,
                    ..
                } => {
                    if repeat {
                        continue;
                    }
                    if pressed {
                        self.armed = (self.armed.is_none()
                            && !modifiers.ctrl
                            && !modifiers.shift
                            && !modifiers.command
                            && !modifiers.mac_cmd)
                            .then_some(key);
                    } else if self.armed.take() == Some(key) {
                        self.visible = !self.visible;
                    }
                }
                Event::Key { .. }
                | Event::Text(_)
                | Event::PointerButton { .. }
                | Event::MouseWheel { .. }
                | Event::WindowFocused(false) => self.armed = None,
                _ => {}
            }
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, contents: impl FnOnce(&mut Ui)) -> f32 {
        let ctx = ui.ctx();
        if ctx.current_pass_index() == 0 {
            let was_visible = self.visible;
            ui.input(|i| {
                if i.focused && !i.pointer.any_down() {
                    self.input(&i.events);
                } else {
                    self.armed = None;
                }
            });
            if was_visible && !self.visible {
                Popup::close_all(ctx);
            }
        }
        let fraction = ctx.animate_bool_with_time(Id::unique("shoal-menus"), self.visible, 0.14);
        if fraction <= 0. {
            return 0.;
        }
        let height = 32.;
        let offset = height * fraction;
        let area = ui.max_rect();
        let y = area.top() + super::super::TITLE_HEIGHT;
        let reveal = area.with_min_y(y).with_max_y(y + offset);
        let full = reveal.with_min_y(reveal.bottom() - height);
        let mut bar = ui.new_child(
            UiBuilder::new()
                .id_salt("application-menu")
                .max_rect(full.shrink2(vec2(16., 3.))),
        );
        bar.shrink_clip_rect(reveal);
        bar.painter().rect_filled(full, 0., PANEL);
        bar.painter().hline(
            full.x_range(),
            full.bottom() - 0.5,
            Stroke::new(1., DIM.gamma_multiply(0.25)),
        );
        bar.spacing_mut().interact_size.y = 26.;
        bar.spacing_mut().button_padding.x = 9.;
        bar.visuals_mut().override_text_color = Some(TEXT);
        bar.set_opacity(fraction);
        if !self.visible {
            bar.disable();
        }
        MenuBar::new().ui(&mut bar, contents);
        offset
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: Key, pressed: bool) -> Event {
        Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: Modifiers::ALT,
        }
    }

    #[test]
    fn shortcut_opens_sessions_with_strip_hidden() {
        let ctx = Context::default();
        let mut library = Library::default();
        let mut nav = Navigation::default();
        let input = RawInput {
            events: vec![Event::Key {
                key: Key::O,
                physical_key: Some(Key::O),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }],
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            assert_eq!(library.menubar(ui, &mut nav), 0.);
        });
        output.textures_delta.clear();
        assert!(library.page == Some(Page::Session));
    }

    #[test]
    fn chords_and_focus_loss_cancel_alt() {
        let mut strip = Strip::default();
        for other in [
            key(Key::A, true),
            Event::WindowFocused(false),
            Event::PointerButton {
                pos: Pos2::ZERO,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::ALT,
            },
        ] {
            strip.input(&[key(Key::AltLeft, true), other, key(Key::AltLeft, false)]);
            assert!(!strip.visible);
        }
        strip.input(&[key(Key::AltRight, true)]);
        assert!(!strip.visible);
        strip.input(&[key(Key::AltRight, false)]);
        assert!(strip.visible);
    }

    #[test]
    fn alt_animates_below_title_and_reclaims_all_space() {
        let ctx = Context::default();
        let mut strip = Strip::default();
        let mut frame = |time, events| {
            let mut height = 0.;
            let mut output = ctx.run_ui(
                RawInput {
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let top = ui.max_rect().top() + crate::gui::TITLE_HEIGHT;
                    height = strip.show(ui, |bar| {
                        assert!(bar.clip_rect().top() >= top);
                        bar.menu_button("Session", |ui| {
                            ui.label("Sessions");
                        });
                    });
                },
            );
            output.textures_delta.clear();
            if height == 32. {
                assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
                    Shape::Text(t) if t.galley.text() == "Session" && t.pos.x >= 16.
                )));
            }
            height
        };
        let tap = || vec![key(Key::AltLeft, true), key(Key::AltLeft, false)];
        assert_eq!(frame(0., vec![]), 0.);
        frame(0.01, tap());
        let partial = frame(0.06, vec![]);
        assert!(partial > 0. && partial < 32.);
        assert_eq!(frame(0.3, vec![]), 32.);
        let pos = pos2(36., crate::gui::TITLE_HEIGHT + 16.);
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(0.31, vec![Event::PointerMoved(pos), button(true)]);
        frame(0.32, vec![button(false)]);
        assert!(Popup::is_any_open(&ctx));
        frame(0.33, tap());
        assert!(!Popup::is_any_open(&ctx));
        assert_eq!(frame(0.6, vec![]), 0.);
    }
}
