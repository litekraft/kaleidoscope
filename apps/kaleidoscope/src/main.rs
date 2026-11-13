//! Kaleidoscope desktop app.

// Release builds on Windows would otherwise open a console window next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod job;
mod jobs;
mod library;
mod machine;
mod shell;
mod store;
mod theme;
mod thumbnail;

#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;

use crate::library::Category;
use crate::shell::View;

const LOGO_PNG: &[u8] = include_bytes!("../assets/logo.png");
const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

fn main() -> eframe::Result {
    let decode = |png| {
        eframe::icon_data::from_png_bytes(png).map_err(|e| eframe::Error::AppCreation(Box::new(e)))
    };
    let logo = decode(LOGO_PNG)?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Kaleidoscope")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([640.0, 400.0])
            .with_icon(Arc::new(decode(ICON_PNG)?)),
        ..Default::default()
    };
    eframe::run_native(
        "Kaleidoscope",
        options,
        Box::new(move |cc| {
            Ok(Box::new(Kaleidoscope::new(
                cc,
                &logo,
                store::default_path(),
            )))
        }),
    )
}

struct Kaleidoscope {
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
    fn new(cc: &eframe::CreationContext, logo: &egui::IconData, db: Option<PathBuf>) -> Self {
        let ctx = &cc.egui_ctx;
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
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        shell::top_bar(ui, &mut self.view);
        match self.view {
            View::Jobs => self.jobs.ui(ui, &self.logo),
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
