//! Opt-in instrumentation for the isolated Wayland suite. Runs at the end
//! of the scene's paint list, before buffer swap. No production data export.
use crate::{feed::View, graph::Item};
use eframe::{
    egui::{self, Ui},
    egui_glow::CallbackFn,
};
use std::sync::Arc;

pub fn painted(ui: &Ui, view: &View, items: &[&Item], drawn: &[[u32; 5]]) {
    if std::env::var_os("SHOAL_QA").is_none() {
        return;
    }
    let data = serde_json::json!({
        "phase":view.phase,"revision":view.revision,"generation":view.generation,
        "drawn":drawn,"items":items.iter().map(|i|&i.record).collect::<Vec<_>>(),
    });
    ui.painter().add(egui::PaintCallback {
        rect: ui.max_rect(),
        callback: Arc::new(CallbackFn::new(move |_, _| println!("{data}"))),
    });
}

pub fn pause(ui: &Ui) {
    if std::env::var_os("SHOAL_QA").is_some() && ui.input(|i| i.key_pressed(egui::Key::P)) {
        println!("paused");
        std::thread::sleep(std::time::Duration::from_secs(2));
        println!("resumed");
    }
}

// A deterministic synthetic hover for the headless 1080p fixture.
pub fn pointer(input: &mut egui::RawInput) {
    if std::env::var_os("SHOAL_QA").is_none() {
        return;
    }
    let motion = input.events.iter().find_map(|event| match event {
        egui::Event::Key {
            key: egui::Key::H,
            pressed: true,
            ..
        } => Some(egui::Event::PointerMoved(egui::pos2(570., 172.))),
        egui::Event::Key {
            key: egui::Key::J,
            pressed: true,
            ..
        } => Some(egui::Event::PointerGone),
        _ => None,
    });
    if let Some(event) = motion {
        input.events.push(event)
    }
}
