//! Kaleidoscope desktop app.

// Release builds on Windows would otherwise open a console window next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod theme;

use std::sync::Arc;

use eframe::egui;

const LOGO_PNG: &[u8] = include_bytes!("../assets/logo.png");
const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");
const LOGO_SIZE: f32 = 320.0;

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
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(Kaleidoscope::new(&cc.egui_ctx, &logo)))
        }),
    )
}

struct Kaleidoscope {
    logo: egui::TextureHandle,
    fonts_loaded: bool,
}

impl Kaleidoscope {
    fn new(ctx: &egui::Context, logo: &egui::IconData) -> Self {
        Self {
            logo: ctx.load_texture("logo", ink_mask(logo), egui::TextureOptions::LINEAR),
            fonts_loaded: false,
        }
    }
}

impl eframe::App for Kaleidoscope {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            let logo = egui::Image::new(&self.logo)
                .max_size(egui::Vec2::splat(LOGO_SIZE))
                .tint(ui.visuals().strong_text_color());
            ui.centered_and_justified(|ui| ui.add(logo));
        });
        if !self.fonts_loaded {
            theme::load_fonts(ui.ctx());
            self.fonts_loaded = true;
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
