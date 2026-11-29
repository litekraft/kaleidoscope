//! The panels summary ribbon and its cut-list overlay.

use eframe::egui::{self, Area, Button, Frame, Order, Rect, RichText, ScrollArea, Ui};
use kaleidoscope_model::Placed;
use kaleidoscope_report::{HardwareLine, hardware_report, panel_lines};

use super::tree::Node;

#[derive(Default)]
pub(super) struct Panels {
    open: bool,
}

impl Panels {
    pub(super) fn ui<'a, 'job>(
        &mut self,
        ui: &mut Ui,
        placed: &'a [Placed<'job>],
        selection: Option<Node>,
        mut work_area: Rect,
    ) -> Option<&'a Placed<'job>> {
        let selected: Vec<_> = placed
            .iter()
            .filter(|cabinet| selection.is_none_or(|node| node.includes_cabinet(cabinet)))
            .collect();
        let parts: Vec<_> = selected
            .iter()
            .map(|cabinet| (cabinet.number, cabinet.parts()))
            .collect();
        let lines = panel_lines(
            parts
                .iter()
                .map(|(number, parts)| (*number, parts.parts.as_slice())),
        );
        let total: u32 = lines.iter().map(|line| line.qty).sum();
        let (hardware, hardware_warnings, hardware_error) =
            match hardware_report(selected.iter().copied()) {
                Ok(report) => (report.lines, report.warnings, None),
                Err(error) => (Vec::new(), Vec::new(), Some(error)),
            };
        let hardware_total: u32 = hardware.iter().map(|line| line.qty).sum();
        let warnings = parts
            .iter()
            .map(|(_, parts)| parts.warnings.len())
            .sum::<usize>()
            + hardware_warnings.len()
            + usize::from(hardware_error.is_some());
        let index = match selection {
            Some(Node::Cabinet(id) | Node::Box(id) | Node::Part(id, _)) => {
                placed.iter().position(|c| c.id == id)
            }
            _ => None,
        };
        let caption = match (index, selected.as_slice()) {
            (Some(_), [cabinet]) => format!("{} {}", cabinet.number, cabinet.cabinet.spec.name),
            (_, [_]) => "1 cabinet".to_owned(),
            _ => format!("{} cabinets", selected.len()),
        };
        let label = match warnings {
            0 => format!("Panels · {total} · {caption}"),
            1 => format!("Panels · {total} · 1 warning · {caption}"),
            _ => format!("Panels · {total} · {warnings} warnings · {caption}"),
        };
        let previous = index
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| placed.get(i));
        let next = match index {
            Some(i) => placed.get(i + 1),
            None => selected.first().copied(),
        };
        let mut reveal = None;
        ui.horizontal(|ui| {
            for (label, cabinet) in [("‹ Previous cabinet", previous), ("Next cabinet ›", next)]
            {
                if ui
                    .add_enabled(cabinet.is_some(), Button::new(label))
                    .clicked()
                    && let Some(cabinet) = cabinet
                {
                    reveal = Some(cabinet);
                }
            }
            let verb = if self.open { "Close" } else { "Open" };
            let toggle = ui
                .add(Button::new(&label).truncate())
                .on_hover_text(format!("{label}\n{verb} panels table"));
            if toggle.clicked() {
                self.open = !self.open;
            }
            ui.ctx().accesskit_node_builder(toggle.id, |node| {
                node.set_expanded(self.open);
            });
            ui.label(if hardware_error.is_some() {
                "Hardware · unavailable".to_owned()
            } else {
                format!("Hardware · {hardware_total}")
            });
        });
        if self.open {
            work_area.max.y -= ui.min_rect().height();
            let frame = Frame::popup(ui.style());
            let margin = frame.total_margin().sum();
            let width = 1500.0_f32.min(work_area.width()) - margin.x;
            let height = 400.0_f32.min(work_area.height()) - margin.y;
            if width <= 0.0 || height <= 0.0 {
                return reveal;
            }
            Area::new(egui::Id::NULL.with("panels_overlay"))
                .order(Order::Foreground)
                .constrain_to(work_area)
                .pivot(egui::Align2::RIGHT_BOTTOM)
                .fixed_pos(work_area.right_bottom())
                .show(ui.ctx(), |ui| {
                    frame.show(ui, |ui| {
                        ScrollArea::both()
                            .auto_shrink([false, false])
                            .max_width(width)
                            .min_scrolled_width(width)
                            .max_height(height)
                            .show(ui, |ui| {
                                ui.horizontal_top(|ui| {
                                    ui.vertical(|ui| {
                                        ui.heading(
                                            "All panels 3/4\" plywood. Length runs with the grain.",
                                        );
                                        panels_table(ui, selected.len() > 1, &lines);
                                    });
                                    ui.vertical(|ui| {
                                        ui.heading("Hardware");
                                        hardware_table(ui, &hardware);
                                    });
                                });
                                let part_warnings = parts.iter().flat_map(|(number, parts)| {
                                    parts.warnings.iter().map(move |warning| (number, warning))
                                });
                                for (number, warning) in part_warnings.chain(
                                    hardware_warnings
                                        .iter()
                                        .map(|warning| (&warning.number, &warning.warning)),
                                ) {
                                    ui.colored_label(
                                        ui.visuals().warn_fg_color,
                                        format!("Cabinet {number}: {warning}"),
                                    );
                                }
                                if let Some(error) = &hardware_error {
                                    ui.colored_label(
                                        ui.visuals().warn_fg_color,
                                        format!("Hardware list unavailable: {error}"),
                                    );
                                }
                            });
                    });
                });
        }
        reveal
    }
}

fn panels_table(ui: &mut Ui, has_cabinets: bool, lines: &[kaleidoscope_report::PanelLine]) {
    egui::Grid::new("panels_table")
        .striped(true)
        .show(ui, |ui| {
            for heading in ["Part", "Qty", "Length", "Width", "Band"] {
                ui.strong(heading);
            }
            if has_cabinets {
                ui.strong("Cabinets");
            }
            ui.end_row();
            for line in lines {
                ui.label(&line.part);
                ui.label(line.qty.to_string());
                ui.label(RichText::new(line.length.to_string()).monospace())
                    .on_hover_text(line.length.to_exact_string());
                ui.label(RichText::new(line.width.to_string()).monospace())
                    .on_hover_text(line.width.to_exact_string());
                ui.label(line.band);
                if has_cabinets {
                    ui.label(
                        line.cabinets
                            .iter()
                            .map(u32::to_string)
                            .collect::<Vec<_>>()
                            .join(", "),
                    );
                }
                ui.end_row();
            }
        });
}

fn hardware_table(ui: &mut Ui, lines: &[HardwareLine]) {
    egui::Grid::new("hardware_table")
        .striped(true)
        .show(ui, |ui| {
            for heading in ["Item", "Qty", "Spec"] {
                ui.strong(heading);
            }
            ui.end_row();
            for line in lines {
                ui.label(&line.item);
                ui.label(line.qty.to_string());
                ui.label(&line.spec);
                ui.end_row();
            }
        });
}
