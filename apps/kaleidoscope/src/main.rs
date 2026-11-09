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
        depth_buffer: job::prototype::view3d::DEPTH_BITS,
        multisampling: job::prototype::view3d::SAMPLES,
        ..Default::default()
    };
    eframe::run_native(
        "Kaleidoscope",
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx);
            if let Some(render_state) = cc.wgpu_render_state.clone() {
                job::prototype::view3d::RENDER_STATE.set(render_state).ok();
            }
            Ok(Box::new(Kaleidoscope::new(&cc.egui_ctx, &logo)))
        }),
    )
}

struct Kaleidoscope {
    logo: egui::TextureHandle,
    started: bool,
    view: View,
    jobs: jobs::Jobs,
    category: Category,
}

impl Kaleidoscope {
    fn new(ctx: &egui::Context, logo: &egui::IconData) -> Self {
        Self {
            logo: ctx.load_texture("logo", ink_mask(logo), egui::TextureOptions::LINEAR),
            started: false,
            view: View::Jobs,
            jobs: jobs::Jobs::default(),
            category: Category::Cabinets,
        }
    }
}

impl eframe::App for Kaleidoscope {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        job::prototype::feed_scripted(raw_input);
    }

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
            if cfg!(debug_assertions) {
                self.jobs.open_prototype();
            } else {
                self.jobs.open(store::default_path());
            }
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
