//! The Jobs view, where the app opens: the job list, or the job opened from it.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Label, Layout, Rect, Response, RichText, Sense,
    Stroke, StrokeKind, TextEdit, TextureHandle, Ui, UiBuilder, pos2, vec2,
};

use crate::job::OpenJob;
use crate::shell;
use crate::store::{JobSummary, Store};
use crate::theme::{self, SPACE_1, SPACE_2, SPACE_3, SPACE_4};
use crate::thumbnail::{self, Thumbnails};

const LOGO_SIZE: f32 = 240.0;
const SEARCH_WIDTH: f32 = 200.0;
const MS_PER_DAY: i64 = 86_400_000;

#[derive(Default)]
pub struct Jobs {
    store: Option<Store>,
    list: Vec<JobSummary>,
    open: Option<OpenJob>,
    search: String,
    error: Option<String>,
    thumbnails: Thumbnails,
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

    /// PROTOTYPE: debug builds open straight into a sample job in memory, away from the real database.
    pub fn open_prototype(&mut self) {
        let opened = Store::open(std::path::Path::new(":memory:"))
            .map_err(|e| e.to_string())
            .and_then(|mut store| {
                let id = uuid::Uuid::now_v7();
                store
                    .create_job(id, "Henderson kitchen", now_ms())
                    .map_err(|e| e.to_string())?;
                let job = OpenJob::open(&mut store, id)?;
                Ok((store, job))
            });
        match opened {
            Ok((store, job)) => {
                self.store = Some(store);
                self.open = Some(job);
            }
            Err(e) => self.error = Some(e),
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, logo: &TextureHandle) {
        if let (Some(job), Some(store)) = (&mut self.open, &mut self.store) {
            if !job.ui(ui, store, logo) {
                self.open = None;
                self.refresh();
            }
            return;
        }
        shell::work_area(ui, |ui| {
            self.header(ui);
            if let Some(error) = &self.error {
                ui.add_space(SPACE_2);
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            ui.add_space(SPACE_3);
            if self.list.is_empty() {
                let logo = shell::logo(logo, LOGO_SIZE, ui.visuals().strong_text_color());
                shell::empty_state(ui, Some(logo), "No jobs yet");
            } else {
                self.job_list(ui, logo);
            }
        });
    }

    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading("Jobs");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.store.is_some() && ui.add(theme::primary(ui, "New job")).clicked() {
                    self.create();
                }
                if !self.list.is_empty() {
                    ui.add(TextEdit::singleline(&mut self.search).desired_width(SEARCH_WIDTH));
                    ui.weak("Search");
                }
            });
        });
    }

    fn job_list(&mut self, ui: &mut Ui, logo: &TextureHandle) {
        let query = self.search.trim().to_lowercase();
        let found: Vec<_> = self
            .list
            .iter()
            .filter(|job| job.name.to_lowercase().contains(&query))
            .collect();
        if found.is_empty() {
            shell::empty_state(ui, None, "No jobs match");
            return;
        }
        let mut clicked = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(SPACE_3, SPACE_4);
                for job in found {
                    if tile(ui, job, logo, &mut self.thumbnails).clicked() {
                        clicked = Some(job.id);
                    }
                }
            });
        });
        if let Some(id) = clicked {
            self.show(|store| OpenJob::open(store, id));
        }
    }

    fn create(&mut self) {
        self.show(OpenJob::create);
    }

    fn show(&mut self, open: impl FnOnce(&mut Store) -> Result<OpenJob, String>) {
        let Some(store) = &mut self.store else {
            return;
        };
        match open(store) {
            Ok(job) => {
                self.open = Some(job);
                self.search.clear();
                self.error = None;
            }
            Err(e) => self.error = Some(e),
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

/// A job's thumbnail with its name and status under it; outlined in accent-strong under the pointer.
fn tile(
    ui: &mut Ui,
    job: &JobSummary,
    logo: &TextureHandle,
    thumbnails: &mut Thumbnails,
) -> Response {
    let builder = UiBuilder::new()
        .layout(Layout::top_down(Align::Min))
        .sense(Sense::click());
    let scope = ui.scope_builder(builder, |ui| {
        ui.set_width(thumbnail::SIZE.x);
        ui.spacing_mut().item_spacing = vec2(SPACE_2, SPACE_1);
        ui.style_mut().interaction.selectable_labels = false;
        let (rect, _) = ui.allocate_exact_size(thumbnail::SIZE, Sense::hover());
        let drawing = theme::drawing(ui);
        match thumbnails.texture(ui.ctx(), drawing, job.id, &job.cabinets) {
            Some(texture) => {
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                ui.painter().image(texture, rect, uv, Color32::WHITE);
            }
            None => {
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, ui.visuals().panel_fill);
                let color = ui.visuals().weak_text_color();
                ui.put(rect, shell::logo(logo, thumbnail::SIZE.y / 2.0, color));
            }
        }
        ui.add(Label::new(&job.name).truncate());
        ui.horizontal(|ui| {
            ui.weak(job.status.label());
            ui.weak(RichText::new(date(job.updated_at)).monospace());
        });
        rect
    });
    let visuals = ui.visuals();
    let response = scope.response;
    let stroke = if response.hovered() || response.has_focus() {
        Stroke::new(
            visuals.widgets.noninteractive.bg_stroke.width,
            visuals.selection.stroke.color,
        )
    } else {
        visuals.widgets.noninteractive.bg_stroke
    };
    ui.painter()
        .rect_stroke(scope.inner, CornerRadius::ZERO, stroke, StrokeKind::Inside);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// The UTC calendar date of Unix time `ms`, as YYYY-MM-DD.
fn date(ms: i64) -> String {
    // Howard Hinnant's civil_from_days.
    let z = ms.div_euclid(MS_PER_DAY) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year}-{month:02}-{day:02}")
}

/// Unix time in milliseconds, or 0 if the clock is before 1970.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use super::date;

    #[test]
    fn dates_are_utc_calendar_days() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(-1), "1969-12-31");
        assert_eq!(date(951_782_400_000), "2000-02-29");
        assert_eq!(date(1_792_281_540_000), "2026-10-17");
    }
}
