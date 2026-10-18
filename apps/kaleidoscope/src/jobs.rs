//! The Jobs view, where the app opens.

use eframe::egui::{self, Ui};

use crate::shell;

const LOGO_SIZE: f32 = 240.0;

pub fn ui(ui: &mut Ui, logo: &egui::TextureHandle) {
    shell::work_area(ui, |ui| {
        ui.heading("Jobs");
        let logo = egui::Image::new(logo)
            .max_size(egui::Vec2::splat(LOGO_SIZE))
            .tint(ui.visuals().strong_text_color());
        shell::empty_state(ui, Some(logo), "No jobs yet");
    });
}
