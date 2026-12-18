mod canvas;
mod navigation;
mod patchbay;
#[cfg(feature = "gui-qa")]
mod qa;
mod sessions;
use crate::feed::{Feed, Phase, View};
use eframe::egui::{self, Key};
use std::path::PathBuf;

pub fn run(path: PathBuf, name: Option<String>) -> Result<(), String> {
    let library = sessions::Library::start(name)?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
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
            )))
        }),
    )
    .map_err(|e| e.to_string())
}

struct App {
    path: PathBuf,
    view: View,
    feed: Feed,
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
    ) -> Self {
        #[cfg(feature = "gui-qa")]
        let driver = qa::Driver::new(ctx.clone());
        let view = View::initial(generation);
        let feed = Feed::connect(path.clone(), view.clone(), move || ctx.request_repaint());
        Self {
            path,
            view,
            feed,
            nav: Default::default(),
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
        if let Some(view) = self.feed.take() {
            self.view = view;
            #[cfg(feature = "gui-qa")]
            if let Some(d) = &self.driver {
                d.replay(&mut self.view);
            }
        }
        let veto = self.library.before_close(ui.ctx());
        self.nav
            .patch
            .begin(&self.view, &self.feed.1, ui.ctx(), veto);
        let retry = canvas::draw(ui, &self.view, &self.path, &mut self.nav, &mut self.library);
        self.library.show(ui.ctx(), &mut self.nav, &self.view);
        self.nav
            .patch
            .finish_frame(ui.ctx(), &self.view, &self.feed.1);
        #[cfg(feature = "gui-qa")]
        if let Some(d) = &self.driver {
            d.painted(ui, &self.view, &self.nav, &self.library);
        }
        if matches!(self.view.phase, Phase::Disconnected(_))
            && !self.nav.patch.busy()
            && !self.library.visible()
            && (retry || ui.input(|i| i.key_pressed(Key::R)))
        {
            // Replace only the PipeWire generation and transient interaction
            // state. The editor and camera belong to the window.
            self.view = View::initial(self.view.generation + 1);
            self.nav = Default::default();
            let ctx = ui.ctx().clone();
            self.feed = Feed::connect(self.path.clone(), self.view.clone(), move || {
                ctx.request_repaint()
            });
            ui.ctx().request_repaint();
        }
    }
}
