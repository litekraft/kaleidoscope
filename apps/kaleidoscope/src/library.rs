//! The Library view: cabinet templates, materials and hardware shared by every job.

use eframe::egui::{Align, Button, Layout, RichText, Ui};
use kaleidoscope_library::{LibraryError, cabinet_templates, hinges, pulls, shelf_pins, slides};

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
        let shown = match category {
            Category::Cabinets => cabinets(ui),
            Category::Materials => {
                ui.label(STOCK);
                Ok(())
            }
            Category::Hardware => hardware(ui),
        };
        if let Err(e) = shown {
            ui.label(RichText::new(e.to_string()).color(ui.visuals().error_fg_color));
        }
    });
}

fn cabinets(ui: &mut Ui) -> Result<(), LibraryError> {
    for t in cabinet_templates()? {
        ui.horizontal(|ui| {
            ui.label(&t.name);
            shell::size_label(ui, [t.width, t.height, t.depth]);
        });
    }
    Ok(())
}

fn hardware(ui: &mut Ui) -> Result<(), LibraryError> {
    let entries = hinges()?
        .iter()
        .map(|h| ("Hinge", &h.name))
        .chain(slides()?.iter().map(|s| ("Slide", &s.name)))
        .chain(shelf_pins()?.iter().map(|p| ("Shelf pin", &p.name)))
        .chain(pulls()?.iter().map(|p| ("Pull", &p.name)));
    for (kind, name) in entries {
        ui.horizontal(|ui| {
            ui.label(name);
            ui.weak(kind);
        });
    }
    Ok(())
}
