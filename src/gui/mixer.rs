//! Saved rack plan and proposed parameter targets. No renderer or link authority.
mod controls;
mod mapping;
#[cfg(feature = "service-qa")]
mod meters;
mod sends;
#[cfg(feature = "studio")]
pub(in crate::gui) mod studio;
#[cfg(feature = "lv2")]
pub(super) use studio::Windows;
#[cfg(feature = "studio")]
mod toolbar;
use super::{
    canvas::{BG, DIM, GOLD, MINT, PANEL, TEXT, channel_color, mark},
    managed::State,
    navigation::Navigation,
    patchbay::Patchbay,
};
use crate::{
    feed::{Phase, View},
    model::Token,
};
use eframe::egui::*;
use shoal::dsp::{Id as KeyId, Rack, Send, Stage};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq)]
#[cfg_attr(feature = "gui-qa", derive(serde::Serialize))]
pub(super) enum Focus {
    Source(KeyId),
    Cell(KeyId, KeyId),
    Output(KeyId),
}

pub struct Page {
    #[cfg(feature = "studio")]
    pub(super) studio: Option<studio::Panel>,
    pub id: KeyId,
    snapshot: Arc<State>,
    controls: controls::Editor,
    sends: sends::Editor,
    #[cfg(feature = "service-qa")]
    pub(super) offline: Option<meters::Panel>,
    pub(super) focus: Option<Focus>,
}

impl Navigation {
    pub fn rack_key(&self, node: Token) -> Option<KeyId> {
        Some(self.patch.rack_state()?.racks.as_ref()?.worker(node)?.id)
    }
    pub fn enter_rack(&mut self, ctx: &Context, id: KeyId) {
        if let Some(snapshot) = self.patch.managed.as_mut().and_then(|a| {
            a.open = false;
            a.state.clone()
        }) {
            self.mixer = Some(Page {
                #[cfg(feature = "studio")]
                studio: (snapshot.doc.schema >= 3)
                    .then(|| studio::Panel::new(ctx, self.patch.managed.as_ref().unwrap())),
                id,
                #[cfg(feature = "service-qa")]
                offline: (snapshot.data["offline_rack"] == id.to_string())
                    .then(|| meters::Panel::new(ctx, self.patch.managed.as_ref().unwrap())),
                snapshot,
                focus: None,
                controls: Default::default(),
                sends: Default::default(),
            });
            self.hover = None;
            self.patch.hovered = None;
            ctx.request_repaint();
        }
    }
    pub fn show_mixer(&mut self, ui: &mut Ui, v: &View, menu_height: f32) {
        let mut page = self.mixer.take().unwrap();
        let current = matches!(v.phase, Phase::Live);
        if current && let Some(s) = self.patch.managed.as_ref().and_then(|a| a.state.clone()) {
            page.snapshot = s;
        }
        let id = page.id;
        let patch = &mut self.patch;
        let state = &page.snapshot;
        let Some((i, d)) = state
            .doc
            .racks
            .iter()
            .flatten()
            .enumerate()
            .find(|(_, d)| d.plan.id == id)
        else {
            patch.warn(ui.ctx(), "Rack removed · returned to system graph".into());
            self.rack_detail = None;
            self.rack_list = true;
            ui.ctx().request_repaint();
            return;
        };
        let worker = &state.racks.as_ref().unwrap().workers[i];
        let plan = &d.plan;

        let area = ui.max_rect();
        let p = ui.painter();
        let top = area.with_max_y(area.top() + super::TITLE_HEIGHT);
        p.rect_filled(top, 0, PANEL);
        mark(p, top.left_center() + vec2(22., 0.));
        let mut back = false;
        let mut bar = ui.new_child(
            UiBuilder::new()
                .max_rect(top.shrink2(vec2(65., 8.)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        bar.spacing_mut().button_padding = vec2(12., 8.);
        bar.label(RichText::new("Shoal").size(23.).color(TEXT));
        bar.separator();
        back |= patch.clicked(
            bar.button(RichText::new("‹  System graph").color(MINT))
                .on_hover_text("Return to the patchbay   Esc"),
            "back_graph",
        );
        bar.label("/");
        let title = bar.available_rect_before_wrap().shrink2(vec2(6., 0.));
        let mut right = title.right();
        if state.data["fixture_routing"] == true {
            let mode = Rect::from_center_size(pos2(right - 66., top.center().y), vec2(132., 30.));
            right = mode.left() - 16.;
            let mut control = ui.new_child(UiBuilder::new().max_rect(mode));
            let blocked = (page.controls.busy() || page.sends.busy())
                .then_some("Finish the mixer adjustment before switching to view mode.");
            #[cfg(feature = "studio")]
            let blocked =
                blocked.or_else(|| page.studio.as_ref().and_then(studio::Panel::mode_blocker));
            if !current || patch.status.pending || patch.busy() {
                control.disable();
            } else if patch.enabled
                && let Some(reason) = blocked
            {
                control.disable();
                ui.interact(mode, ui.scope_id().with("mode_blocker"), Sense::hover())
                    .on_hover_text(reason);
            }
            patch.toggle(&mut control, mode, current);
        }
        let status = bar.painter().layout_no_wrap(
            if state.diagnostic() {
                state.native_label().to_owned()
            } else {
                "Safety mute · silent".to_owned()
            },
            FontId::proportional(16.),
            GOLD,
        );
        let status_pos = pos2(
            right - status.size().x,
            title.center().y - status.size().y / 2.,
        );
        let split = status_pos.x.max(title.left() + 72.);
        bar.painter()
            .with_clip_rect(title.with_max_x(split - 12.))
            .text(
                title.left_center(),
                Align2::LEFT_CENTER,
                &d.name,
                FontId::proportional(18.),
                TEXT,
            );
        bar.painter()
            .with_clip_rect(title.with_min_x(split).with_max_x(right))
            .galley(status_pos, status, GOLD);
        #[cfg(feature = "studio")]
        let editing = page
            .studio
            .as_ref()
            .is_some_and(|s| s.draft.is_some() || s.modular.busy() || s.browsing_parameters());
        #[cfg(not(feature = "studio"))]
        let editing = false;
        back |= !editing
            && !page.sends.modal()
            && !page.sends.typing()
            && !page.sends.busy()
            && !patch.busy()
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input(|i| i.key_pressed(Key::Escape));
        let body = area.with_min_y(top.bottom() + menu_height);
        let side = inspector_area(ui, body);
        let mut main = pane(ui, body.with_max_x(side.left()).shrink(22.), "processing");
        main.style_mut().override_font_id = Some(FontId::proportional(16.));
        let mut inspector = pane(ui, side.shrink(20.), "parameter");
        inspector.visuals_mut().indent_has_left_vline = false;
        inspector.spacing_mut().indent_ends_with_horizontal_line = false;
        inspector.style_mut().override_font_id = Some(FontId::proportional(16.));
        if !current {
            main.colored_label(
                Color32::LIGHT_RED,
                "Stale snapshot · return to System graph for connection status",
            );
        }
        #[cfg(feature = "studio")]
        if let Some(m) = &plan.midi {
            let listen = if m.listen == 0 {
                "All channels".into()
            } else {
                format!("Channel {}", m.listen)
            };
            let send = if m.send == 0 {
                "Keep channel".into()
            } else {
                format!("Send on {}", m.send)
            };
            if toolbar::midi(
                &mut main,
                m.output.is_some(),
                &listen,
                &send,
                m.transpose,
                current
                    && !page.sends.busy()
                    && !page.controls.busy()
                    && !patch.status.pending
                    && !page
                        .studio
                        .as_ref()
                        .is_some_and(studio::Panel::adjusting_parameter),
            ) {
                patch.open_boundary(state, "rack-edit", Some(d), main.ctx());
            }
        }
        #[cfg(feature = "studio")]
        if let Some(st) = &mut page.studio {
            st.refresh_levels(&mut main, state, plan, current);

            let adjusting = st.draft.is_some();
            st.flush_gesture(&main, patch, state, id, current);
            if st.browsing_parameters() {
                st.parameter_window(ui.ctx(), patch, state, plan, &d.name, current, adjusting);
            }
            if st.draft.is_some() {
                back = false;
            }
            toolbar::views(&mut main, |ui| {
                if state.data["studio"]["lv2"] == true
                    && patch.clicked(
                        toolbar::tab(
                            ui,
                            !page.controls.busy() && !page.sends.busy(),
                            "Graph",
                            st.modular.graph && !st.mixer,
                        ),
                        "tab_graph",
                    )
                {
                    st.modular.leave_canvas();
                    st.browse = false;
                    st.mixer = false;
                    st.modular.graph = true;
                    st.modular.matrix = false;
                }
                if patch.clicked(
                    toolbar::tab(
                        ui,
                        !page.controls.busy() && !page.sends.busy(),
                        "Processors",
                        !st.mixer && !st.modular.graph,
                    ),
                    "tab_processors",
                ) {
                    st.modular.leave_canvas();
                    st.browse = false;
                    st.mixer = false;
                    st.modular.graph = false;
                    st.modular.matrix = false;
                }
                if patch.clicked(
                    toolbar::tab(
                        ui,
                        state.data["studio"]["temporary"][id.to_string()].is_null(),
                        "Mixer",
                        st.mixer,
                    ),
                    "tab_mixer",
                ) {
                    st.modular.leave_canvas();
                    st.browse = false;
                    st.mixer = true
                }
                if state
                    .doc
                    .chains
                    .iter()
                    .flatten()
                    .any(|c| c.rack == id && c.network.is_some())
                    && st.mixer
                    && patch.clicked(
                        ui.add_enabled(
                            !page.controls.busy() && !page.sends.busy(),
                            Button::new("Internal sends"),
                        ),
                        "internal_sends",
                    )
                {
                    st.modular.leave_canvas();
                    st.browse = false;
                    st.mixer = false;
                    st.modular.graph = true;
                    st.modular.matrix = true
                }
                if plan.midi.is_none()
                    && !st.mixer
                    && ui
                        .add_enabled(
                            current && !adjusting && !patch.status.pending,
                            Button::new("Manage ports…"),
                        )
                        .clicked()
                {
                    patch.open_boundary(state, "rack-edit", Some(d), ui.ctx())
                }
                toolbar::divider(ui);
                if let Some(label) = worker.startup_label() {
                    ui.colored_label(GOLD, label);
                } else if let Some(message) = state
                    .offline_failure(id)
                    .map(|reason| format!("Offline plugin failure · {reason}"))
                    .or_else(|| {
                        worker
                            .fault
                            .as_ref()
                            .filter(|_| state.diagnostic())
                            .map(|reason| format!("Worker failed · {reason}"))
                    })
                {
                    ui.colored_label(Color32::LIGHT_RED, message);
                    if state.active()
                        && state.data["live_studio"].is_object()
                        && worker.binding.is_none()
                        && worker.state != "starting"
                    {
                        if !patch.enabled {
                            ui.label("Enable Managed Edit to recover this rack.");
                        } else if ui
                            .add_enabled(
                                current && !adjusting && !patch.status.pending,
                                Button::new(worker.start_label(state)),
                            )
                            .clicked()
                        {
                            patch.open_boundary(state, "rack-restart", Some(d), ui.ctx());
                        }
                    }
                } else if state.data["studio"]["waiting_graph"] == id.to_string() {
                    ui.colored_label(GOLD, "Waiting for verified patch before graph edit…");
                } else if state.data["live_studio"].is_object() && worker.state == "stopped" {
                    ui.colored_label(
                        GOLD,
                        "Stopped · processor edits save automatically. Restart to hear them.",
                    );
                } else if state.diagnostic() && worker.binding.is_some() {
                    st.native_levels(ui, plan, state.native_label());
                } else {
                    ui.colored_label(MINT, "Test signal   ·   48 kHz   ·   No playback");
                }
            });
            if !st.mixer {
                st.show(&mut main, &mut inspector, patch, state, plan, current);
                if back {
                    patch.managed.as_mut().unwrap().hold = None;
                } else {
                    self.mixer = Some(page)
                }
                return;
            }
        }
        if !page.sends.busy() {
            page.controls.refresh(patch, worker, current);
        }
        page.sends.refresh(
            ui.ctx(),
            patch,
            state,
            worker,
            plan,
            current && !page.controls.busy() && !patch.busy(),
        );
        main.scope(|ui| {
            ui.spacing_mut().interact_size.y = 34.;
            ui.spacing_mut().item_spacing.y = 5.;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Mixer").size(27.).strong());
                ui.colored_label(
                    DIM,
                    format!(
                        "{} audio inputs   /   {} returns   /   {} outputs",
                        plan.external(false).filter(|p| !plan.is_midi(p)).count(),
                        plan.returns().len(),
                        plan.outputs.len()
                    ),
                );
                if current
                    && patch.clicked(
                        ui.add_enabled(
                            !patch.status.pending && !page.controls.busy() && !page.sends.busy(),
                            Button::new("Manage ports…"),
                        ),
                        "mixer_ports",
                    )
                {
                    patch.open_boundary(state, "rack-edit", Some(d), ui.ctx());
                }
                page.sends.tools(ui, patch, plan);
            });
        });
        let sources = Sources::new(plan);
        if !sources.valid(plan, page.focus) {
            page.focus = None
        }
        #[cfg(feature = "service-qa")]
        if let Some(panel) = &mut page.offline {
            panel.show(&mut main, state, worker, plan, current);
        }
        if plan.outputs.is_empty() {
            page.sends.finish(ui.ctx(), patch, state, worker, plan);
            main.label("No audio outputs · use Manage ports to add an output.");
            if back {
                patch.managed.as_mut().unwrap().hold = None;
            } else {
                self.mixer = Some(page);
            }
            return;
        }
        let mut focus = page.focus.unwrap_or(Focus::Output(plan.outputs[0].port.id));
        let before = focus;
        matrix(
            &mut main,
            patch,
            plan,
            &sources,
            &mut focus,
            &mut page.sends,
        );
        let editable = page.sends.output_editable() && patch.available();
        if let Some(arg) = outputs(&mut main, patch, plan, &sources, &mut focus, editable) {
            page.controls.send(patch, "rack-commit", arg);
        }
        if page.controls.busy() || page.sends.locked_focus() {
            focus = before;
        } else if focus != before {
            page.sends.clear_entry();
            page.controls = Default::default();
        }
        page.sends.help(&mut inspector, patch);
        ScrollArea::vertical()
            .id_salt(("inspect", id))
            .show(&mut inspector, |ui| {
                ui.colored_label(DIM, "INSPECTOR");
                inspect(ui, plan, &sources, focus);
                if let Focus::Cell(src, out) = focus {
                    page.sends.inspector(ui, patch, plan, sends::Cell(src, out));
                }
                ui.separator();
                if !current {
                    ui.colored_label(GOLD, "No confirmation · reconnect and verify saved targets");
                } else if page.sends.routing_busy(worker) && !page.sends.trimming() {
                    controls::routing_button(ui, patch, false);
                } else {
                    page.controls
                        .show(ui, patch, state, worker, focus, &sources, &mut page.sends);
                    page.controls.status(ui);
                }
                ui.separator();
                let diagnostics = CollapsingHeader::new("Diagnostics").show_unindented(ui, |ui| {
                    ui.spacing_mut().button_padding = vec2(5., 2.);
                    ui.spacing_mut().item_spacing = vec2(6., 2.);
                    let mode = if state.diagnostic() {
                        state.native_label()
                    } else {
                        "Safety mute enforced"
                    };
                    let status = if current {
                        worker.state.as_str()
                    } else {
                        "Unknown"
                    };
                    super::navigation::inspector_table(
                        ui,
                        [
                            ("Mode".into(), mode.to_owned()),
                            ("Worker".into(), status.to_owned()),
                        ],
                        false,
                    );
                    if let Some(fault) = &worker.fault {
                        ui.colored_label(Color32::LIGHT_RED, fault);
                    }
                    let mut ids = vec![("Rack ID".into(), id.to_string())];
                    if let Focus::Source(src) | Focus::Cell(src, _) = focus {
                        ids.push(("Source ID".into(), src.to_string()));
                    }
                    if let Focus::Output(out) | Focus::Cell(_, out) = focus {
                        ids.push(("Output ID".into(), out.to_string()));
                    }
                    super::navigation::inspector_table(ui, ids, true);
                });
                patch.clicked(diagnostics.header_response, "mix_diagnostics");
            });
        page.sends.finish(ui.ctx(), patch, state, worker, plan);
        back &= !page.sends.busy();
        back = page.controls.leave(ui.ctx(), patch, back);
        if back && let Some(a) = &mut patch.managed {
            a.hold = None;
        }
        if before != focus || back {
            ui.ctx().request_repaint();
        }
        if !back {
            page.focus = Some(focus);
            self.mixer = Some(page);
        }
    }
}

// Share the user's split across rack pages while the GUI is open. Window
// constraints should never overwrite the preferred width.
fn inspector_area(ui: &Ui, body: Rect) -> Rect {
    let id = Id::unique("rack-inspector-width");
    let default = (body.width() * 0.26).clamp(236., 414.);
    let max = (body.width() - 320.).max(default).min(body.width());
    let clamp = |width: f32| width.clamp(236_f32.min(max), max);
    let mut width = clamp(ui.data(|data| data.get_temp::<f32>(id)).unwrap_or(default));
    let hit = Rect::from_center_size(
        pos2(body.right() - width, body.center().y),
        vec2(12., body.height()),
    );
    let split = ui
        .interact(hit, id, Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::ResizeHorizontal)
        .on_hover_text("Drag to resize the Inspector · Double-click to reset");
    if split.double_clicked() {
        ui.data_mut(|data| data.remove::<f32>(id));
        width = default.min(max);
    } else if split.dragged()
        && let Some(pos) = split.interact_pointer_pos()
    {
        width = clamp(body.right() - pos.x);
        ui.data_mut(|data| data.insert_temp(id, width));
    }
    let side = body.with_min_x(body.right() - width);
    ui.painter().rect_filled(side, 0, PANEL);
    let active = split.hovered() || split.dragged();
    ui.painter().vline(
        side.left(),
        body.y_range(),
        Stroke::new(
            1.,
            if active {
                MINT
            } else {
                DIM.gamma_multiply(0.3)
            },
        ),
    );
    ui.painter().rect_filled(
        Rect::from_center_size(side.left_center(), vec2(4., 36.)),
        2.,
        if active { MINT } else { DIM },
    );
    side
}

fn pane(ui: &mut Ui, area: Rect, id: impl std::hash::Hash + std::fmt::Debug) -> Ui {
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt(id)
            .max_rect(area)
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_clip_rect(area.intersect(ui.clip_rect()));
    child.spacing_mut().item_spacing = vec2(10., 12.);
    child.spacing_mut().button_padding = vec2(10., 7.);
    child.visuals_mut().override_text_color = Some(TEXT);
    child.visuals_mut().widgets.inactive.weak_bg_fill = Color32::from_rgb(35, 49, 64);
    child.visuals_mut().widgets.inactive.bg_fill = Color32::from_rgb(35, 49, 64);
    child
}

struct Source {
    id: KeyId,
    name: String,
    color: Color32,
    gain: String,
}
struct Sources(Vec<Source>);
fn dry_name(r: &Rack, k: Option<KeyId>) -> &str {
    r.inputs
        .iter()
        .find(|x| Some(x.port.id) == k)
        .map_or("Silence", |x| x.port.label.as_str())
}
impl Sources {
    fn new(r: &Rack) -> Self {
        let inputs = r.returns().iter().enumerate().map(|(i, x)| Source {
            id: x.port.id,
            name: if r
                .returns()
                .iter()
                .filter(|p| p.port.label == x.port.label)
                .count()
                > 1
            {
                format!("{} (return {})", x.port.label, i + 1)
            } else {
                x.port.label.clone()
            },
            color: channel_color(x.port.channel.as_deref()),
            gain: format!("{} dB", x.gain_db),
        });
        let stages = r.stages.iter().enumerate().map(|(i, x)| {
            let (kind, gain) = match x.stage {
                Stage::Gain { db, .. } => ("Gain", format!("{db} dB")),
                Stage::Mix(_) => ("Mix", "Sum".into()),
            };
            Source {
                id: x.id,
                name: format!("{kind} {}", i + 1),
                color: TEXT,
                gain,
            }
        });
        Self(inputs.chain(stages).collect())
    }
    fn name(&self, id: KeyId) -> &str {
        &self
            .0
            .iter()
            .find(|s| s.id == id)
            .expect("validated source")
            .name
    }
    fn valid(&self, r: &Rack, f: Option<Focus>) -> bool {
        let src = |id| self.0.iter().any(|s| s.id == id);
        let out = |id| r.outputs.iter().any(|o| o.port.id == id);
        match f {
            Some(Focus::Source(s)) => src(s),
            Some(Focus::Cell(s, o)) => src(s) && out(o),
            Some(Focus::Output(o)) => out(o),
            None => false,
        }
    }
    fn sum(&self, sends: &[Send]) -> String {
        if sends.is_empty() {
            return "Silence · unmapped".into();
        }
        sends
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let sign = if s.coefficient < 0. {
                    "− "
                } else if i > 0 {
                    "+ "
                } else {
                    ""
                };
                format!("{sign}{} × {}", self.name(s.source), s.coefficient.abs())
            })
            .collect::<Vec<_>>()
            .join("  ")
    }
}
fn destination(r: &Rack, index: usize) -> String {
    let label = &r.outputs[index].port.label;
    if r.outputs.iter().filter(|o| o.port.label == *label).count() > 1 {
        format!("{label} (output {})", index + 1)
    } else {
        label.clone()
    }
}

fn mix_description(s: &Sources, sends: &[Send]) -> String {
    if sends.is_empty() {
        return "No sends · silence".into();
    }
    sends
        .iter()
        .map(|send| {
            let source = s.name(send.source);
            match send.coefficient {
                1. => format!("{source} · unity (+1)"),
                0. => format!("{source} · silent (0)"),
                n => format!("{source} · {n:+}"),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn inspect(ui: &mut Ui, r: &Rack, s: &Sources, focus: Focus) {
    match focus {
        Focus::Source(id) => {
            let mut rows = vec![("Source".into(), s.name(id).to_owned())];
            if let Some(input) = r.returns().iter().find(|x| x.port.id == id) {
                rows.push(("Return gain".into(), format!("{} dB", input.gain_db)));
                rows.push((
                    "Channel".into(),
                    input.port.channel.clone().unwrap_or_else(|| "None".into()),
                ));
            } else if let Some(p) = r.stages.iter().find(|p| p.id == id) {
                match &p.stage {
                    Stage::Gain { source, db } => {
                        rows.push(("Input".into(), s.name(*source).to_owned()));
                        rows.push(("Gain".into(), format!("{db} dB")));
                    }
                    Stage::Mix(sends) => rows.push(("Mix".into(), mix_description(s, sends))),
                }
            }
            super::navigation::inspector_table(ui, rows, false);
        }
        Focus::Cell(src, id) => {
            let index = r.outputs.iter().position(|x| x.port.id == id).unwrap();
            let o = &r.outputs[index];
            super::navigation::inspector_table(
                ui,
                [
                    ("Source".into(), s.name(src).to_owned()),
                    ("Output".into(), destination(r, index)),
                ],
                false,
            );
            if o.mute {
                ui.colored_label(GOLD, "Output muted");
            }
            if o.bypass {
                ui.colored_label(
                    GOLD,
                    format!("Bypass on · {} replaces the mix", dry_name(r, o.dry_input)),
                );
            }
            if !o.mute && !o.bypass {
                ui.label(format!("Output trim · {} dB", o.trim_db));
            }
        }
        Focus::Output(id) => {
            let index = r.outputs.iter().position(|o| o.port.id == id).unwrap();
            let o = &r.outputs[index];
            let switch = |on| if on { "On" } else { "Off" };
            let source = if o.bypass {
                "Bypass source"
            } else {
                "If bypassed"
            };
            super::navigation::inspector_table(
                ui,
                [
                    ("Output".into(), destination(r, index)),
                    ("Output enabled".into(), switch(!o.mute).into()),
                    ("Output mix".into(), mix_description(s, &o.sends)),
                    ("Trim".into(), format!("{} dB", o.trim_db)),
                    ("Bypass".into(), switch(o.bypass).into()),
                    (source.into(), dry_name(r, o.dry_input).to_owned()),
                ],
                false,
            );
            if o.bypass {
                ui.colored_label(GOLD, "Bypass skips the output mix and trim.");
            }
        }
    }
}

fn item(ui: &mut Ui, rect: Rect, label: &str, color: Color32, selected: bool) -> Response {
    ui.put(
        rect.shrink2(vec2(5., 6.)),
        Button::new(RichText::new(label).size(16.).color(color))
            .truncate()
            .selected(selected),
    )
    .on_hover_text(label)
}
fn matrix(
    ui: &mut Ui,
    patch: &mut Patchbay,
    r: &Rack,
    s: &Sources,
    focus: &mut Focus,
    ed: &mut sends::Editor,
) {
    let row = if s.0.len() <= 6 { 72. } else { 54. };
    let height =
        (row * (s.0.len() as f32 + 1.) + 24.).min((ui.available_height() * 0.60).max(128.));
    let area = ui.allocate_space(vec2(ui.available_width(), height)).1;
    ui.painter().rect_filled(area, 9, PANEL);
    let area = area.shrink(10.);
    let left = (area.width() * 0.36).clamp(142., 380.);
    let col = ((area.width() - left) / r.outputs.len() as f32).max(172.);
    let body = area
        .with_min_x(area.left() + left)
        .with_min_y(area.top() + row);
    let mut grid = pane(ui, body, "cells");
    let mut target = None;
    if !s.0.is_empty()
        && !ed.busy()
        && !ed.typing()
        && !ed.modal()
        && !patch.busy()
        && !ui.ctx().egui_wants_keyboard_input()
    {
        ui.input(|i| {
            let mut y =
                s.0.iter()
                    .position(|v| matches!(*focus,Focus::Cell(k,_)|Focus::Source(k) if k==v.id))
                    .unwrap_or_default();
            let mut x = r
                .outputs
                .iter()
                .position(|o| matches!(*focus,Focus::Cell(_,k)|Focus::Output(k) if k==o.port.id))
                .unwrap_or_default();
            if i.key_pressed(Key::End) {
                y = s.0.len() - 1;
                x = r.outputs.len() - 1
            } else if i.key_pressed(Key::Home) {
                x = 0;
                y = 0
            } else if i.key_pressed(Key::ArrowUp) {
                y = y.saturating_sub(1)
            } else if i.key_pressed(Key::ArrowDown) {
                y = (y + 1).min(s.0.len() - 1)
            } else if i.key_pressed(Key::ArrowLeft) {
                x = x.saturating_sub(1)
            } else if i.key_pressed(Key::ArrowRight) {
                x = (x + 1).min(r.outputs.len() - 1)
            } else {
                return;
            }
            *focus = Focus::Cell(s.0[y].id, r.outputs[x].port.id);
            target = Some(vec2(x as f32 * col, y as f32 * row));
        });
    }
    ed.keyboard(ui, r, *focus);
    let mut scroll = ScrollArea::both().id_salt(r.id).auto_shrink([false, false]);
    if let Some(offset) = target {
        scroll = scroll.scroll_offset(offset);
    }
    let mut offset = Vec2::ZERO;
    scroll.show_viewport(&mut grid, |ui, visible| {
        offset = visible.min.to_vec2();
        let origin = ui.min_rect().min;
        ui.set_min_size(vec2(col * r.outputs.len() as f32, row * s.0.len() as f32));
        for (j, out) in r.outputs.iter().enumerate() {
            let x = col * j as f32;
            if x + col < visible.left() || x > visible.right() {
                continue;
            }
            for (i, source) in s.0.iter().enumerate() {
                let y = row * i as f32;
                if y + row < visible.top() || y > visible.bottom() {
                    continue;
                }
                let rect = Rect::from_min_size(origin + vec2(x, y), vec2(col, row));
                ed.cell(
                    ui,
                    patch,
                    r,
                    focus,
                    sends::Cell(source.id, out.port.id),
                    (rect, &format!("cell{i}_{j}")),
                );
            }
        }
    });

    let mut header = pane(
        ui,
        area.with_min_x(body.left()).with_max_y(body.top()),
        "outputs",
    );
    for (j, out) in r.outputs.iter().enumerate() {
        let rect = Rect::from_min_size(
            header.clip_rect().min + vec2(col * j as f32 - offset.x, 0.),
            vec2(col, row),
        );
        let key = Focus::Output(out.port.id);
        if rect.intersects(header.clip_rect())
            && item(
                &mut header,
                rect,
                &destination(r, j),
                channel_color(out.port.channel.as_deref()),
                *focus == key || matches!(*focus,Focus::Cell(_,k) if k==out.port.id),
            )
            .clicked()
        {
            *focus = key
        }
    }
    ui.painter().text(
        area.left_top() + vec2(10., row / 2.),
        Align2::LEFT_CENTER,
        "Sources   /   Gain",
        FontId::proportional(13.),
        DIM,
    );
    let mut labels = pane(
        ui,
        area.with_max_x(body.left()).with_min_y(body.top()),
        "inputs",
    );
    for (i, src) in s.0.iter().enumerate() {
        let rect = Rect::from_min_size(
            labels.clip_rect().min + vec2(0., row * i as f32 - offset.y),
            vec2(left, row),
        );
        let key = Focus::Source(src.id);
        if rect.intersects(labels.clip_rect())
            && patch.clicked(
                item(
                    &mut labels,
                    rect,
                    &format!("{}    /    {}", src.name, src.gain),
                    src.color,
                    *focus == key || matches!(*focus,Focus::Cell(k,_) if k==src.id),
                ),
                &format!("source{i}"),
            )
        {
            *focus = key;
        }
    }
}
// The saved output switch is independent of master mute and signal presence.
fn output_switch(ui: &mut Ui, name: &str, on: bool, editable: bool) -> Response {
    ui.add_enabled(editable, |ui: &mut Ui| {
        let (rect, response) = ui.allocate_exact_size(vec2(86., 34.), Sense::click());
        response.widget_info(|| {
            WidgetInfo::selected(
                Role::Switch,
                ui.is_enabled(),
                on,
                format!("Enable output {name}"),
            )
        });
        let track = Rect::from_center_size(rect.left_center() + vec2(23., 0.), vec2(38., 20.));
        let t = ui.ctx().animate_bool(response.id, on);
        let color = if on { MINT } else { DIM };
        let p = ui.painter();
        p.rect_filled(
            track,
            10,
            if on {
                Color32::from_rgb(25, 87, 86)
            } else {
                Color32::from_rgb(47, 68, 85)
            },
        );
        if response.hovered() || response.has_focus() {
            p.rect_stroke(track, 10, Stroke::new(1., color), StrokeKind::Inside);
        }
        p.circle_filled(track.center() + vec2(18. * (t - 0.5), 0.), 7., color);
        p.text(
            track.right_center() + vec2(9., 0.),
            Align2::LEFT_CENTER,
            if on { "On" } else { "Off" },
            FontSelection::Default.resolve(ui.style()),
            color,
        );
        response
    })
    .on_hover_text(format!(
        "{} output {name} only · keeps the mix and rack master unchanged",
        if on { "Disable" } else { "Enable" }
    ))
}

fn output_command(rack: KeyId, out: &shoal::dsp::Outlet) -> String {
    serde_json::json!({"address":{"rack":rack,"processor":out.port.id,"key":"mute"},"values":[!out.mute]}).to_string()
}

fn outputs(
    ui: &mut Ui,
    patch: &mut Patchbay,
    r: &Rack,
    s: &Sources,
    focus: &mut Focus,
    editable: bool,
) -> Option<String> {
    let mut command = None;
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(DIM, "Outputs   /   Output mix");
        if r.has_audio_outputs() {
            ui.separator();
            ui.colored_label(
                if r.master.mute { GOLD } else { DIM },
                format!(
                    "Rack master {:+.1} dB{}",
                    r.master.gain_db,
                    if r.master.mute { " · Muted" } else { "" }
                ),
            )
            .on_hover_text("Adjust the rack master on the System graph");
        }
    });
    let scroll = ScrollArea::vertical().id_salt(("sums", r.id));
    scroll.show(ui, |ui| {
        for (i, out) in r.outputs.iter().enumerate() {
            let key = Focus::Output(out.port.id);
            let mode = if out.bypass {
                format!("Bypass · {}", dry_name(r, out.dry_input))
            } else {
                "Output mix".into()
            };

            let rect = ui.allocate_space(vec2(ui.available_width(), 68.)).1;
            if !ui.is_rect_visible(rect) {
                continue;
            }
            ui.painter().rect_filled(rect, 7, PANEL);
            let name = rect.with_max_x(rect.left() + (rect.width() * 0.25).min(256.));
            let color = if out.mute {
                DIM
            } else {
                channel_color(out.port.channel.as_deref())
            };
            let label = destination(r, i);
            let button = item(ui, name, &label, color, key == *focus);
            if patch.clicked(button, &format!("output{i}")) {
                *focus = key;
            }
            let toggle = Rect::from_min_size(rect.right_center() - vec2(96., 17.), vec2(86., 34.));
            let mut switch_ui = pane(ui, toggle, ("enable-output", out.port.id));
            let switch = output_switch(&mut switch_ui, &label, !out.mute, editable);
            if patch.clicked(switch, &format!("output_enabled{i}")) && editable {
                command = Some(output_command(r.id, out));
            }
            let details = rect
                .with_min_x(name.right() + 8.)
                .with_max_x(toggle.left())
                .shrink(7.);
            if details.width() < 1. {
                continue;
            }
            let mut line = pane(ui, details, ("sum", i));
            line.spacing_mut().item_spacing.y = 3.;
            let sum = s.sum(&out.sends);
            line.add(
                Label::new(RichText::new(&sum).color(if out.mute { DIM } else { TEXT })).truncate(),
            )
            .on_hover_text(&sum);
            let status = format!("Trim  {} dB   ·   {mode}", out.trim_db);
            line.add(Label::new(RichText::new(status).color(DIM)).truncate());
        }
    });
    command
}

#[cfg(test)]
#[test]
fn rack_inspector_drag_resize_and_reset() {
    let ctx = Context::default();
    let draw = |width, events| {
        let mut side = Rect::NOTHING;
        let mut out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 600.))),
                events,
                ..Default::default()
            },
            |ui| side = inspector_area(ui, ui.max_rect()),
        );
        out.textures_delta.clear();
        side
    };
    let click = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    };
    let initial = draw(1600., vec![]);
    let start = initial.left_center();
    let end = start - vec2(200., 0.);
    draw(1600., vec![Event::PointerMoved(start), click(start, true)]);
    draw(1600., vec![Event::PointerMoved(end)]);
    let wide = draw(1600., vec![click(end, false)]);
    assert_eq!(wide.width(), initial.width() + 200.);
    assert!(draw(720., vec![]).width() <= 400.);
    assert_eq!(draw(1600., vec![]), wide);
    for _ in 0..2 {
        draw(1600., vec![Event::PointerMoved(end), click(end, true)]);
        draw(1600., vec![click(end, false)]);
    }
    assert_eq!(draw(1600., vec![]), initial);
}

#[test]
fn mixer_output_switches_only_commit_the_clicked_strip() {
    use shoal::dsp::{Outlet, Port};
    let mut r = Rack {
        id: KeyId(100),
        master: Default::default(),
        inputs: vec![],
        midi: None,
        returns: Some(vec![]),
        outputs: (1..=4)
            .map(|i| {
                Outlet::muted(Port {
                    id: KeyId(i),
                    label: format!("Channel {i}"),
                    channel: None,
                })
            })
            .collect(),
        stages: vec![],
    };
    r.outputs[0].mute = false;
    r.master.mute = true;
    let sources = Sources::new(&r);
    for width in [380., 1040.] {
        let ctx = Context::default();
        let mut patch = Patchbay::default();
        let mut draw = |editable, events| {
            let mut cmd = None;
            let mut focus = Focus::Output(KeyId(2));
            let mut out = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 500.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    cmd = outputs(ui, &mut patch, &r, &sources, &mut focus, editable);
                },
            );
            out.textures_delta.clear();
            assert!(focus == Focus::Output(KeyId(2)));
            (out, cmd)
        };
        let (initial, _) = draw(true, vec![]);
        let switches: Vec<_> = initial
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Text(t) if matches!(t.galley.text(), "On" | "Off") => {
                    Some((t.galley.text(), t.pos + t.galley.rect.center().to_vec2()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(switches.len(), 4);
        for (i, (label, pos)) in switches.into_iter().enumerate() {
            assert_eq!(label, if i == 0 { "On" } else { "Off" });
            let pos = if i == 0 { pos - vec2(38., 0.) } else { pos };
            let click = |pressed| Event::PointerButton {
                pos,
                pressed,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            };
            for editable in [true, false] {
                draw(editable, vec![]);
                draw(editable, vec![Event::PointerMoved(pos), click(true)]);
                let (_, cmd) = draw(editable, vec![click(false)]);
                if editable {
                    let v: serde_json::Value = serde_json::from_str(&cmd.unwrap()).unwrap();
                    assert_eq!(
                        v,
                        serde_json::json!({"address":{"rack":r.id,"processor":r.outputs[i].port.id,"key":"mute"},"values":[i==0]})
                    );
                } else {
                    assert!(cmd.is_none());
                }
            }
        }
    }
}
