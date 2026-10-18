//! The Library view: materials, hardware, edge banding and tools shared by every job.

use eframe::egui::{Align, Button, Layout, Ui};

use crate::{shell, theme};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Materials,
    Hardware,
    EdgeBanding,
    Tools,
}

impl Category {
    const ALL: [Self; 4] = [
        Self::Materials,
        Self::Hardware,
        Self::EdgeBanding,
        Self::Tools,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Materials => "Materials",
            Self::Hardware => "Hardware",
            Self::EdgeBanding => "Edge banding",
            Self::Tools => "Tools",
        }
    }

    fn empty(self) -> &'static str {
        match self {
            Self::Materials => "No materials yet",
            Self::Hardware => "No hardware yet",
            Self::EdgeBanding => "No edge banding yet",
            Self::Tools => "No tools yet",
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
        shell::empty_state(ui, None, category.empty());
    });
}
