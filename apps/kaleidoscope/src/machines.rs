//! The Machines view: the shop's CNC machines and their limits.

use eframe::egui::Ui;

use crate::shell;

pub fn ui(ui: &mut Ui) {
    shell::side_panel(ui, "machine_list", 320.0, |ui| {
        ui.heading("Machines");
    });
    shell::work_area(ui, |ui| shell::empty_state(ui, None, "No machines yet"));
}
