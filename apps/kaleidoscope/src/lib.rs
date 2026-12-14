//! Kaleidoscope desktop app: its views and the job store behind them. `main` opens it in a window; tests and `cargo xtask shot` run it with none.

mod job;
mod jobs;
mod library;
mod machine;
mod shell;
mod store;
mod theme;
mod thumbnail;
mod view3d;

#[cfg(test)]
mod tests;

use std::path::PathBuf;

use eframe::egui;

use crate::library::Category;
use crate::shell::View;

pub use crate::store::default_path;

/// Decoded with `eframe::icon_data::from_png_bytes` and handed to [`Kaleidoscope::new`].
pub const LOGO_PNG: &[u8] = include_bytes!("../assets/logo.png");

pub struct Kaleidoscope {
    logo: egui::TextureHandle,
    /// The job database, opened after the first frame.
    db: Option<PathBuf>,
    started: bool,
    view: View,
    jobs: jobs::Jobs,
    category: Category,
}

impl Kaleidoscope {
    /// `db` is `None` when the OS gives the app nowhere to keep data.
    pub fn new(cc: &eframe::CreationContext, logo: &egui::IconData, db: Option<PathBuf>) -> Self {
        let ctx = &cc.egui_ctx;
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        theme::apply(ctx);
        Self {
            logo: ctx.load_texture("logo", ink_mask(logo), egui::TextureOptions::LINEAR),
            db,
            started: false,
            view: View::Jobs,
            jobs: jobs::Jobs::default(),
            category: Category::Cabinets,
        }
    }
}

impl eframe::App for Kaleidoscope {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        shell::top_bar(ui, &mut self.view);
        match self.view {
            View::Jobs => self.jobs.ui(ui, &self.logo, frame.wgpu_render_state()),
            View::Machine => machine::ui(ui),
            View::Library => library::ui(ui, &mut self.category),
        }
        // Fonts and the job database load after the first frame, so the window opens without waiting on them.
        if !self.started {
            theme::load_fonts(ui.ctx());
            self.jobs.open(self.db.clone());
            ui.ctx().request_repaint();
            self.started = true;
        }
    }
}

/// The logo is dark ink on white. Turning darkness into alpha lets the tint follow the light or dark theme.
fn ink_mask(logo: &egui::IconData) -> egui::ColorImage {
    let size = [logo.width as usize, logo.height as usize];
    let pixels = logo
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[r, g, b, _]| {
            let lightness = (u16::from(r) + u16::from(g) + u16::from(b)) / 3;
            egui::Color32::from_white_alpha(u8::MAX - u8::try_from(lightness).unwrap_or(u8::MAX))
        })
        .collect();
    egui::ColorImage::new(size, pixels)
}
