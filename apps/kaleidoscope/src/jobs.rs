//! The Jobs view, where the app opens.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use eframe::egui::{self, Button, Key, TextEdit, Ui};
use uuid::Uuid;

use crate::shell;
use crate::store::{JobSummary, Store};
use crate::theme::{SPACE_2, SPACE_3};

const LOGO_SIZE: f32 = 240.0;
const NAME_WIDTH: f32 = 240.0;

#[derive(Default)]
pub struct Jobs {
    store: Option<Store>,
    list: Vec<JobSummary>,
    new_name: String,
    error: Option<String>,
}

impl Jobs {
    /// `path` is `None` when the OS gives the app nowhere to keep data.
    pub fn open(&mut self, path: Option<PathBuf>) {
        let opened = path
            .ok_or_else(|| "this system has no data folder for Kaleidoscope".to_string())
            .and_then(|path| {
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir)
                        .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
                }
                Store::open(&path).map_err(|e| e.to_string())
            });
        match opened {
            Ok(store) => {
                self.store = Some(store);
                self.refresh();
            }
            Err(e) => self.error = Some(e),
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, logo: &egui::TextureHandle) {
        shell::work_area(ui, |ui| {
            ui.heading("Jobs");
            ui.add_space(SPACE_3);
            self.new_job(ui);
            if let Some(error) = &self.error {
                ui.add_space(SPACE_2);
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            ui.add_space(SPACE_3);
            if self.list.is_empty() {
                let logo = egui::Image::new(logo)
                    .max_size(egui::Vec2::splat(LOGO_SIZE))
                    .tint(ui.visuals().strong_text_color());
                shell::empty_state(ui, Some(logo), "No jobs yet");
            } else {
                self.job_list(ui);
            }
        });
    }

    fn new_job(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let name = ui.add(
                TextEdit::singleline(&mut self.new_name)
                    .hint_text("Job name")
                    .desired_width(NAME_WIDTH),
            );
            let ready = self.store.is_some() && !self.new_name.trim().is_empty();
            let submitted = name.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let clicked = ui.add_enabled(ready, Button::new("New Job")).clicked();
            if ready && (clicked || submitted) {
                self.create();
            }
        });
    }

    fn job_list(&self, ui: &mut Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("jobs")
                .striped(true)
                .spacing([SPACE_3, SPACE_2])
                .show(ui, |ui| {
                    ui.strong("Name");
                    ui.strong("Status");
                    ui.end_row();
                    for job in &self.list {
                        ui.label(&job.name);
                        ui.label(job.status.label());
                        ui.end_row();
                    }
                });
        });
    }

    fn create(&mut self) {
        let Some(store) = &mut self.store else {
            return;
        };
        match store.create_job(Uuid::now_v7(), self.new_name.trim(), now_ms()) {
            Ok(()) => {
                self.new_name.clear();
                self.refresh();
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    fn refresh(&mut self) {
        let Some(store) = &mut self.store else {
            return;
        };
        match store.jobs() {
            Ok(list) => {
                self.list = list;
                self.error = None;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }
}

/// Unix time in milliseconds, or 0 if the clock is before 1970.
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}
