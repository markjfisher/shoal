//! Native levels follow the desktop cubic volume scale. Commit on release only.
use super::*;
use patch::volume::{Action, Edit, Level};
use pipewire::spa::sys::*;

fn channel(l: &Level, i: usize) -> String {
    if l.values.len() == 1 {
        return "Volume".into();
    }
    match l.channels.get(i).copied() {
        Some(SPA_AUDIO_CHANNEL_FL) => "FL".into(),
        Some(SPA_AUDIO_CHANNEL_FR) => "FR".into(),
        Some(SPA_AUDIO_CHANNEL_FC) => "FC".into(),
        Some(SPA_AUDIO_CHANNEL_LFE) => "LFE".into(),
        Some(SPA_AUDIO_CHANNEL_RL) => "RL".into(),
        Some(SPA_AUDIO_CHANNEL_RR) => "RR".into(),
        Some(SPA_AUDIO_CHANNEL_SL) => "SL".into(),
        Some(SPA_AUDIO_CHANNEL_SR) => "SR".into(),
        Some(n) if (SPA_AUDIO_CHANNEL_AUX0..=SPA_AUDIO_CHANNEL_AUX63).contains(&n) => {
            format!("AUX{}", n - SPA_AUDIO_CHANNEL_AUX0)
        }
        _ => format!("Channel {}", i + 1),
    }
}

fn slider(ui: &mut Ui, l: &Level, index: usize, linked: bool) -> Option<Edit> {
    let key = ui.scope_id().with(("level", l.token, index, linked));
    let (before, mut percent) = ui
        .data(|d| d.get_temp::<(Level, f32)>(key))
        .unwrap_or_else(|| (l.clone(), l.values[index].cbrt() * 100.));
    let mut edit = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().slider_width = (ui.available_width() - 224.).clamp(70., 160.);
        ui.label(if linked {
            "FL + FR".into()
        } else {
            channel(l, index)
        });
        let r = ui.add(
            Slider::new(&mut percent, 0.0..=150.0)
                .step_by(1.)
                .show_value(false)
                .clamping(SliderClamping::Edits),
        );
        if r.dragged() {
            ui.data_mut(|d| d.insert_temp(key, (before.clone(), percent)));
        } else {
            ui.data_mut(|d| d.remove::<(Level, f32)>(key));
        }
        let db = if percent == 0. {
            "Silence".into()
        } else {
            format!("{:+.1} dB", 60. * (percent / 100.).log10())
        };
        let text = format!("{percent:.0}%  {db}");
        if percent > 100. {
            ui.colored_label(Color32::GOLD, text);
        } else {
            ui.label(text);
        }
        let unity = ui
            .small_button("100%")
            .on_hover_text("Reset to unity (0 dB)")
            .clicked();
        if unity || r.drag_stopped() || (r.changed() && !r.dragged()) {
            if unity {
                percent = 100.;
            }
            let target = (percent / 100.).powi(3);
            if before.values[index] == target
                && (!linked || before.values.iter().all(|v| *v == target))
            {
                return;
            }
            edit = Some(Edit {
                before,
                action: Action::Volume {
                    index,
                    linked,
                    percent,
                },
            });
        }
    });
    edit
}

impl Patchbay {
    pub(in crate::gui) fn linked_level(ctx: &Context, level: &Level) -> bool {
        level.stereo()
            && ctx
                .data(|d| d.get_temp(Id::unique(("volume-link", level.token))))
                .unwrap_or(level.values[0] == level.values[1])
    }

    pub(in crate::gui) fn submit_level(&mut self, edit: Edit) {
        if self.available()
            && let Some(a) = &mut self.managed
            && a.action.is_none()
        {
            a.action = Some(("node-volume", serde_json::to_string(&edit).unwrap(), false));
        }
    }

    pub fn node_volume(&mut self, ui: &mut Ui, token: Token) {
        let Some(state) = self.managed.as_ref().and_then(|a| a.state.as_ref()) else {
            return;
        };
        if !state.data["live_studio"].is_object() {
            return;
        }
        let Some(level) = state.volumes.get(&token) else {
            return;
        };
        let mut edit = None;
        ui.separator();
        ui.horizontal(|ui| {
            ui.strong("Live volume");
            if let Some(muted) = level.mute
                && ui
                    .add_enabled(
                        self.available() && level.mutable,
                        Button::new(if muted { "Unmute" } else { "Mute" }),
                    )
                    .clicked()
            {
                edit = Some(Edit {
                    before: level.clone(),
                    action: Action::Mute(!muted),
                });
            }
        });
        if !self.enabled && (level.adjustable || level.mutable) {
            ui.small("Enable editing to change live levels.");
        } else if !level.adjustable && !level.mutable {
            ui.small("Read only");
        }
        ui.add_enabled_ui(self.available() && level.adjustable, |ui| {
            let mut linked = false;
            if level.stereo() {
                let key = Id::unique(("volume-link", token));
                linked = Self::linked_level(ui.ctx(), level);
                if ui.checkbox(&mut linked, "Link FL and FR").changed() {
                    ui.data_mut(|d| d.insert_temp(key, linked));
                }
                if linked && level.values[0] != level.values[1] {
                    ui.small("Adjusting either channel sets both to the same level.");
                }
            }
            for i in 0..level.values.len() {
                if linked && i == 1 && level.values[0] == level.values[1] {
                    break;
                }
                if let Some(e) = slider(ui, level, i, linked) {
                    edit = Some(e)
                }
            }
        });
        if let Some(e) = edit {
            self.submit_level(e);
        }
        ui.separator();
    }
}

#[test]
fn wheel_is_inert_and_drag_submits_once_on_release() {
    let token = crate::model::Inventory::new(1).announce(1);
    let level: Level = serde_json::from_value(serde_json::json!({
        "token":token,"values":[1.,1.],"channels":[3,4],"scalar":false,
        "mute":false,"adjustable":true,"mutable":true
    }))
    .unwrap();
    let ctx = Context::default();
    let frame = |events| {
        let mut edit = None;
        let mut output = ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                CentralPanel::default().show(ui, |ui| {
                    edit = slider(ui, &level, 0, true);
                });
            },
        );
        output.textures_delta.clear();
        edit
    };
    let start = pos2(90., 17.);
    let end = pos2(76., 17.);
    let press = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    };
    assert!(frame(vec![]).is_none());
    assert!(
        frame(vec![
            Event::PointerMoved(start),
            Event::MouseWheel {
                phase: TouchPhase::Move,
                source: MouseWheelSource::Unknown,
                unit: MouseWheelUnit::Line,
                delta: vec2(0., -1.),
                modifiers: Modifiers::NONE
            }
        ])
        .is_none()
    );
    assert!(frame(vec![press(start, true)]).is_none());
    assert!(frame(vec![Event::PointerMoved(end)]).is_none());
    let edit = frame(vec![press(end, false)]).unwrap();
    assert_eq!(edit.before, level);
    assert!(matches!(edit.action,Action::Volume{linked:true,percent,..} if percent<100.));
    assert!(frame(vec![]).is_none());
}
