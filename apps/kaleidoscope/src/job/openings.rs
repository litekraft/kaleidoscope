use eframe::egui::{ComboBox, Ui};
use kaleidoscope_doc::EntityId;
use kaleidoscope_model::Opening;
use serde_json::json;

use super::{OPENING_HEIGHT, OpenJob};
use crate::{store::Store, theme::SPACE_2};

impl OpenJob {
    pub(super) fn openings(&mut self, ui: &mut Ui, store: &mut Store, cabinet: EntityId) {
        ui.add_space(SPACE_2);
        ui.heading("Openings");
        let stack = match Opening::stack(self.session.document(), cabinet) {
            Ok(stack) => stack,
            Err(id) => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    format!("Cannot read opening {id}"),
                );
                return;
            }
        };
        for (index, (id, row)) in stack.into_iter().enumerate() {
            let number = index + 1;
            let spec = &row.spec;
            ui.push_id(id, |ui| {
                ui.separator();
                ui.strong(format!("Opening {number}"));
                let label = ui.weak(format!("Opening {number} kind"));
                ComboBox::from_id_salt("kind")
                    .selected_text(match spec.kind.as_str() {
                        "drawer" => "Drawer",
                        "doors" => "Doors",
                        other => other,
                    })
                    .show_ui(ui, |ui| {
                        for (kind, name) in [("drawer", "Drawer"), ("doors", "Doors")] {
                            if ui.selectable_label(spec.kind == kind, name).clicked()
                                && spec.kind != kind
                            {
                                self.run(store, "opening.set", json!({"id": id, "kind": kind}));
                            }
                        }
                    })
                    .response
                    .labelled_by(label.id);
                if spec.kind == "doors" {
                    let label = ui.weak(format!("Opening {number} door count"));
                    ComboBox::from_id_salt("doors")
                        .selected_text(if spec.doors == 1 { "1 door" } else { "2 doors" })
                        .show_ui(ui, |ui| {
                            for (doors, name) in [(1, "1 door"), (2, "2 doors")] {
                                if ui.selectable_label(spec.doors == doors, name).clicked()
                                    && spec.doors != doors
                                {
                                    self.run(
                                        store,
                                        "opening.set",
                                        json!({"id": id, "doors": doors}),
                                    );
                                }
                            }
                        })
                        .response
                        .labelled_by(label.id);
                }
                ui.vertical(|ui| {
                    self.length_row(
                        ui,
                        store,
                        id,
                        OPENING_HEIGHT,
                        &format!("Opening {number} height"),
                        spec.height,
                    );
                });
                if ui.button(format!("Delete opening {number}")).clicked() {
                    self.run(store, "entity.delete", json!({"id": id}));
                    self.drafts.remove_length((id, OPENING_HEIGHT));
                }
            });
        }
        if ui.button("Add opening").clicked() {
            self.run(
                store,
                "opening.add",
                json!({"cabinet": cabinet, "kind": "doors", "doors": 1}),
            );
        }
    }
}
