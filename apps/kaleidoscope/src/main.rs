//! Kaleidoscope desktop app.

// Release builds on Windows would otherwise open a console window next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use eframe::egui;
use kaleidoscope::{DEPTH_BITS, Kaleidoscope, LOGO_PNG, SAMPLES, STENCIL_BITS, default_path};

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
        depth_buffer: DEPTH_BITS,
        stencil_buffer: STENCIL_BITS,
        multisampling: SAMPLES,
        ..Default::default()
    };
    eframe::run_native(
        "Kaleidoscope",
        options,
        Box::new(move |cc| Ok(Box::new(Kaleidoscope::new(cc, &logo, default_path())))),
    )
}
