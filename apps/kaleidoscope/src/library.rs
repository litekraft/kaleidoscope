//! The Library view: cabinet templates, materials and hardware shared by every job.

use eframe::egui::{Align, Button, Layout, RichText, Ui};
use kaleidoscope_library::cabinet_templates;

use crate::{shell, theme};

/// Every part is cut from this stock until the Library gains material entries.
const STOCK: &str = "3/4\" plywood";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Cabinets,
    Materials,
    Hardware,
}

impl Category {
    const ALL: [Self; 3] = [Self::Cabinets, Self::Materials, Self::Hardware];

    fn name(self) -> &'static str {
        match self {
            Self::Cabinets => "Cabinets",
            Self::Materials => "Materials",
            Self::Hardware => "Hardware",
        }
    }
}

pub fn ui(ui: &mut Ui, category: &mut Category) {
    shell::side_panel(ui, "library_categories", |ui| {
        ui.heading("Library");
        ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
            for c in Category::ALL {
                let button = Button::new(c.name()).frame_when_inactive(false);
                if ui.add(theme::select(ui, button, *category == c)).clicked() {
                    *category = c;
                }
            }
        });
    });
    shell::work_area(ui, |ui| {
        ui.heading(category.name());
        match category {
            Category::Cabinets => cabinets(ui),
            Category::Materials => {
                ui.label(STOCK);
            }
            Category::Hardware => shell::empty_state(ui, None, "No hardware yet"),
        }
    });
}

fn cabinets(ui: &mut Ui) {
    match cabinet_templates() {
        Ok(templates) => {
            for t in templates {
                let [w, h, d] = [t.width, t.height, t.depth].map(|l| l.as_inches_f64());
                ui.horizontal(|ui| {
                    ui.label(&t.name);
                    ui.weak(format!("{w}\" × {h}\" × {d}\""));
                });
            }
        }
        Err(e) => {
            ui.label(RichText::new(e.to_string()).color(ui.visuals().error_fg_color));
        }
    }
}
