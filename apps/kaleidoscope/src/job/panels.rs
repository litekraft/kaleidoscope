//! The panels summary ribbon and its cut-list overlay.

use eframe::egui::{self, Area, Button, Frame, Order, Rect, RichText, ScrollArea, Ui};
use kaleidoscope_model::{Placed, Stock};
use kaleidoscope_report::{
    HardwareLine, PanelBlock, PanelReport, blocks_exact_panels, hardware_report, panel_report,
};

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
        let report = panel_report(selected.iter().copied());
        let lines = report.preview();
        let total: u32 = lines.iter().map(|line| line.qty).sum();
        let (hardware, hardware_error) = match hardware_report(selected.iter().copied()) {
            Ok(report) => (report.lines, None),
            Err(error) => (Vec::new(), Some(error)),
        };
        let hardware_total: u32 = hardware.iter().map(|line| line.qty).sum();
        let diagnostics: Vec<_> = selected
            .iter()
            .flat_map(|cabinet| {
                cabinet
                    .diagnostics()
                    .map(|diagnostic| (cabinet.number, diagnostic))
            })
            .collect();
        let warnings = diagnostics.len() + usize::from(hardware_error.is_some());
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
            let default_stock = Stock::default().carcass.length();
            let show_thickness = lines.iter().any(|line| line.thickness != default_stock);
            let panels_table = panels_table(selected.len() > 1, show_thickness, lines);
            let hardware_table = hardware_table(&hardware);
            work_area.min.x = work_area.min.x.max(ui.max_rect().min.x);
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
                                copy_actions(ui, &report, &panels_table, &hardware_table);
                                for (number, diagnostic) in &diagnostics {
                                    ui.horizontal(|ui| {
                                        let color = ui.visuals().warn_fg_color;
                                        if blocks_exact_panels(diagnostic) {
                                            ui.colored_label(color, "Exact copy blocked:");
                                        }
                                        ui.colored_label(
                                            color,
                                            format!("Cabinet {number}: {diagnostic}"),
                                        );
                                    });
                                }
                                ui.horizontal_top(|ui| {
                                    ui.vertical(|ui| {
                                        ui.heading(if show_thickness {
                                            "Plywood. Length runs with the grain."
                                        } else {
                                            "All panels 3/4\" plywood. Length runs with the grain."
                                        });
                                        table_ui(ui, &panels_table);
                                    });
                                    ui.vertical(|ui| {
                                        ui.heading("Hardware");
                                        table_ui(ui, &hardware_table);
                                    });
                                });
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

fn copy_actions(ui: &mut Ui, report: &PanelReport, panels: &DisplayTable, hardware: &DisplayTable) {
    ui.horizontal(|ui| {
        if ui.button("Copy preview").clicked() {
            ui.ctx().copy_text(copy_tables(panels, hardware));
        }
        ui.label("Rounds sizes and omits notch details. Includes hardware.");
    });
    let checked = report.checked_lines();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(checked.is_ok(), Button::new("Copy exact panels"))
            .clicked()
            && let Ok(text) = report.exact_tsv()
        {
            ui.ctx().copy_text(text);
        }
        ui.label("Finished sizes in mm, not cutting blanks. Includes notches, not hardware.");
    });
    if matches!(checked, Err(PanelBlock::EmptySelection)) {
        ui.label("No panels selected.");
    }
}

struct DisplayTable {
    id: &'static str,
    headings: Vec<&'static str>,
    rows: Vec<Vec<Cell>>,
}

struct Cell {
    text: String,
    exact: Option<String>,
}

impl Cell {
    fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            exact: None,
        }
    }

    fn length(length: kaleidoscope_core::Length) -> Self {
        Self {
            text: length.to_string(),
            exact: Some(length.to_exact_string()),
        }
    }
}

fn panels_table(
    has_cabinets: bool,
    show_thickness: bool,
    lines: &[kaleidoscope_report::PanelLine],
) -> DisplayTable {
    let mut headings = vec!["Part", "Qty", "Length", "Width", "Band"];
    if show_thickness {
        headings.push("Thickness (mm)");
    }
    if has_cabinets {
        headings.push("Cabinets");
    }
    let rows = lines
        .iter()
        .map(|line| {
            let mut row = vec![
                Cell::text(&line.part),
                Cell::text(line.qty.to_string()),
                Cell::length(line.length),
                Cell::length(line.width),
                Cell::text(line.band),
            ];
            if show_thickness {
                row.push(Cell::text(line.thickness.to_mm_string()));
            }
            if has_cabinets {
                row.push(Cell::text(
                    line.cabinets
                        .iter()
                        .map(u32::to_string)
                        .collect::<Vec<_>>()
                        .join(", "),
                ));
            }
            row
        })
        .collect();
    DisplayTable {
        id: "panels_table",
        headings,
        rows,
    }
}

fn hardware_table(lines: &[HardwareLine]) -> DisplayTable {
    DisplayTable {
        id: "hardware_table",
        headings: vec!["Item", "Qty", "Spec"],
        rows: lines
            .iter()
            .map(|line| {
                vec![
                    Cell::text(&line.item),
                    Cell::text(line.qty.to_string()),
                    Cell::text(&line.spec),
                ]
            })
            .collect(),
    }
}

fn table_ui(ui: &mut Ui, table: &DisplayTable) {
    egui::Grid::new(table.id).striped(true).show(ui, |ui| {
        for &heading in &table.headings {
            ui.strong(heading);
        }
        ui.end_row();
        for row in &table.rows {
            for cell in row {
                if let Some(exact) = &cell.exact {
                    ui.label(RichText::new(&cell.text).monospace())
                        .on_hover_text(exact);
                } else {
                    ui.label(&cell.text);
                }
            }
            ui.end_row();
        }
    });
}

fn copy_tables(panels: &DisplayTable, hardware: &DisplayTable) -> String {
    [panels, hardware]
        .into_iter()
        .flat_map(|table| {
            std::iter::once(table.headings.join("\t")).chain(table.rows.iter().map(|row| {
                row.iter()
                    .map(|cell| cell.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\t")
            }))
        })
        .collect::<Vec<_>>()
        .join("\n")
}
