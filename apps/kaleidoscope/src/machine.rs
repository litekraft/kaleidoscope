//! The Machine view: the shop's CNC router and its limits. A machine list joins it once a shop sets
//! up a second machine.

use eframe::egui::Ui;

use crate::shell;

pub fn ui(ui: &mut Ui) {
    shell::work_area(ui, |ui| {
        ui.heading("Machine");
        shell::empty_state(ui, None, "No machine set up yet");
    });
}
