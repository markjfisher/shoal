mod boundary;
mod canvas;
mod files;
mod managed;
mod mixer;
mod navigation;
mod patchbay;
#[cfg(feature = "studio")]
mod pins;
#[cfg(feature = "gui-qa")]
mod qa;
mod racks;
mod sessions;

use crate::feed::{Feed, Phase, View};
use crate::graph::Graph;
use eframe::egui::{self, Key};
use std::{path::PathBuf, sync::Arc};

const TITLE_HEIGHT: f32 = 60.;

// Explicitly selectable even in compact inspector rows. The menu copies
// the full value, including text that wraps outside the viewport.
fn copyable(ui: &mut egui::Ui, text: impl Into<String>) {
    let text = text.into();
    ui.add(egui::Label::new(&text).wrap().selectable(true))
        .context_menu(|ui| {
            if ui.button("Copy").clicked() {
                ui.ctx().copy_text(text);
                ui.close();
            }
        });
}

pub fn run(path: PathBuf, name: Option<String>, attach: bool) -> Result<(), String> {
    let authority = if attach {
        Some(managed::Authority {
            remote: path.canonicalize().unwrap_or_else(|_| path.clone()),
            name: name.clone().ok_or("Session required")?,
        })
    } else {
        None
    };
    let library = sessions::Library::start(name.filter(|_| !attach))?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("shoal")
            .with_inner_size([1600., 960.])
            .with_min_inner_size([700., 480.]),
        ..Default::default()
    };
    eframe::run_native(
        "Shoal · PipeWire patchbay",
        options,
        Box::new(move |cc| {
            Ok(Box::new(App::connect(
                path,
                1,
                cc.egui_ctx.clone(),
                library,
                authority,
            )))
        }),
    )
    .map_err(|e| e.to_string())
}

// Retain the complete snapshot so visibility can change even on an idle
// graph. Only rebuild the display projection when PipeWire publishes a change.
#[derive(Default)]
struct CanvasFilter {
    cached: Option<(Arc<Graph>, Arc<Graph>)>,
}
impl CanvasFilter {
    fn view(&mut self, source: &View, show_video: bool) -> View {
        let mut view = source.clone();
        let Some(graph) = &source.graph else {
            self.cached = None;
            return view;
        };
        if show_video {
            self.cached = None;
            return view;
        }
        if let Some((prior, filtered)) = &self.cached
            && Arc::ptr_eq(prior, graph)
        {
            view.graph = Some(filtered.clone());
            return view;
        }
        let hidden: std::collections::HashSet<_> = graph
            .cards
            .iter()
            .filter(|c| c.video_only())
            .map(|c| c.node.key)
            .collect();
        let mut visible = graph.clone();
        if !hidden.is_empty() {
            let g = Arc::make_mut(&mut visible);
            g.cards.retain(|c| !hidden.contains(&c.node.key));
            g.wires
                .retain(|w| !hidden.contains(&w.from.0) && !hidden.contains(&w.to.0));
        }
        self.cached = Some((graph.clone(), visible.clone()));
        view.graph = Some(visible);
        view
    }
}

struct App {
    path: PathBuf,
    view: View,
    filter: CanvasFilter,
    feed: Option<Feed>,
    nav: navigation::Navigation,
    library: sessions::Library,
    #[cfg(feature = "gui-qa")]
    driver: Option<qa::Driver>,
}

impl App {
    fn connect(
        path: PathBuf,
        generation: u64,
        ctx: egui::Context,
        library: sessions::Library,
        authority: Option<managed::Authority>,
    ) -> Self {
        #[cfg(feature = "gui-qa")]
        let driver = qa::Driver::new(ctx.clone());
        let view = View::initial(generation);
        let mut nav = navigation::Navigation::default();
        let feed = if let Some(a) = authority {
            nav.patch.managed = Some(managed::Attachment::new(a, ctx));
            None
        } else {
            Some(Feed::connect(path.clone(), view.clone(), move || {
                ctx.request_repaint()
            }))
        };
        Self {
            path,
            view,
            filter: Default::default(),
            feed,
            nav,
            library,
            #[cfg(feature = "gui-qa")]
            driver,
        }
    }
}

impl eframe::App for App {
    #[cfg(feature = "gui-qa")]
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        qa::pointer(input);
        if let Some(d) = &mut self.driver {
            d.input(input);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        #[cfg(feature = "gui-qa")]
        qa::pause(ui);
        self.receive(ui.ctx());
        if let Some(view) = self.feed.as_ref().and_then(Feed::take) {
            self.view = view;
            #[cfg(feature = "gui-qa")]
            if let Some(d) = &self.driver {
                d.replay(&mut self.view);
            }
        }
        let canvas_view = self.filter.view(&self.view, self.library.show_video());
        let veto = self.library.before_close(ui.ctx());
        #[cfg(feature = "lv2")]
        if !veto {
            self.nav.patch.native.before_close(ui.ctx());
        }
        self.nav
            .patch
            .begin(&self.view, self.feed.as_ref().map(|f| &f.1), ui.ctx(), veto);
        ui.painter().rect_filled(ui.max_rect(), 0, canvas::BG);
        let menu_height = self.library.menubar(ui, &mut self.nav);
        let ui = &mut ui.new_child(
            egui::UiBuilder::new()
                .id_salt("workspace")
                .max_rect(ui.available_rect_before_wrap()),
        );
        let retry = if self.nav.mixer.is_some() {
            self.nav.stop_meters();
            self.nav.show_mixer(ui, &self.view, menu_height);
            false
        } else {
            let retry = canvas::draw(
                ui,
                &canvas_view,
                &self.path,
                &mut self.nav,
                &mut self.library,
                menu_height,
            );
            self.nav.routes(ui.ctx(), &self.view);
            retry
        };
        #[cfg(feature = "studio")]
        self.nav.patch.show_rack_library(ui.ctx(), None);
        self.nav.performance_window(
            ui.ctx(),
            &self.path,
            self.view
                .graph
                .as_ref()
                .filter(|_| matches!(self.view.phase, Phase::Live)),
        );
        if let Some(g) = self.view.graph.as_deref() {
            self.nav.patch.boundary_dialog(ui.ctx(), g);
        }
        self.library.show(ui.ctx(), &mut self.nav, &canvas_view);
        self.nav.flush_volume(ui.ctx());
        self.nav
            .patch
            .finish_frame(ui.ctx(), &self.view, self.feed.as_ref().map(|f| &f.1));
        #[cfg(feature = "gui-qa")]
        if let Some(d) = &self.driver {
            d.painted(ui, &canvas_view, &self.nav, &self.library);
        }
        if matches!(self.view.phase, Phase::Disconnected(_))
            && self.nav.mixer.is_none()
            && !self.nav.patch.busy()
            && !self.library.visible()
            && (retry || ui.input(|i| i.key_pressed(Key::R)))
        {
            // Replace only the PipeWire generation and transient interaction
            // state. The editor and camera belong to the window.
            self.view = View::initial(self.view.generation + 1);
            let attached = self.nav.patch.managed.take();
            self.nav.reset_navigation();
            if let Some(a) = attached {
                self.nav.patch.managed =
                    Some(managed::Attachment::new(a.authority, ui.ctx().clone()));
                ui.ctx().request_repaint();
                return;
            }
            let ctx = ui.ctx().clone();
            self.feed = Some(Feed::connect(
                self.path.clone(),
                self.view.clone(),
                move || ctx.request_repaint(),
            ));
            ui.ctx().request_repaint();
        }
    }
}
