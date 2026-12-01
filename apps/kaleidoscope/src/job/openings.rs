use eframe::egui::{Button, Id, Ui};
use kaleidoscope_doc::EntityId;
use kaleidoscope_model::{Opening, OpeningSpec};
use serde_json::json;

use super::{OPENING_HEIGHT, OpenJob};
use crate::{
    store::Store,
    theme::{SPACE_2, inspector},
};

impl OpenJob {
    pub(super) fn opening_details(
        &mut self,
        ui: &mut Ui,
        store: &mut Store,
        id: EntityId,
        spec: &OpeningSpec,
    ) {
        inspector::style(ui);
        let heading = ui.heading("Opening");
        self.opening_fields(ui, store, id, spec, heading.id);
    }

    pub(super) fn openings(&mut self, ui: &mut Ui, store: &mut Store, cabinet: EntityId) {
        ui.add_space(SPACE_2);
        inspector::dimension_heading(ui, "Openings");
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
                let heading = ui.strong(format!("Opening {number}"));
                self.opening_fields(ui, store, id, spec, heading.id);
                inspector::row(ui, " ", |ui, _label| {
                    ui.with_layout(
                        eframe::egui::Layout::right_to_left(eframe::egui::Align::Center),
                        |ui| {
                            if ui
                                .add(
                                    Button::new(format!("Delete opening {number}"))
                                        .frame_when_inactive(false),
                                )
                                .clicked()
                            {
                                self.run(store, "entity.delete", json!({"id": id}));
                                self.drafts.remove_length((id, OPENING_HEIGHT));
                            }
                        },
                    );
                });
            });
            ui.add_space(SPACE_2);
        }
        if ui
            .add(Button::new("Add opening").frame_when_inactive(false))
            .clicked()
        {
            self.run(
                store,
                "opening.add",
                json!({"cabinet": cabinet, "kind": "doors", "doors": 1}),
            );
        }
    }

    fn opening_fields(
        &mut self,
        ui: &mut Ui,
        store: &mut Store,
        id: EntityId,
        spec: &OpeningSpec,
        opening_label: Id,
    ) {
        inspector::row(ui, "Kind", |ui, label| {
            inspector::choice(
                ui,
                "kind",
                match spec.kind.as_str() {
                    "drawer" => "Drawer",
                    "doors" => "Doors",
                    other => other,
                },
            )
            .show_ui(ui, |ui| {
                for (kind, name) in [("drawer", "Drawer"), ("doors", "Doors")] {
                    if ui.selectable_label(spec.kind == kind, name).clicked() && spec.kind != kind {
                        self.run(store, "opening.set", json!({"id": id, "kind": kind}));
                    }
                }
            })
            .response
            .labelled_by(opening_label)
            .labelled_by(label.id);
        });
        if spec.kind == "doors" {
            inspector::row(ui, "Door count", |ui, label| {
                inspector::choice(
                    ui,
                    "doors",
                    if spec.doors == 1 { "1 door" } else { "2 doors" },
                )
                .show_ui(ui, |ui| {
                    for (doors, name) in [(1, "1 door"), (2, "2 doors")] {
                        if ui.selectable_label(spec.doors == doors, name).clicked()
                            && spec.doors != doors
                        {
                            self.run(store, "opening.set", json!({"id": id, "doors": doors}));
                        }
                    }
                })
                .response
                .labelled_by(opening_label)
                .labelled_by(label.id);
            });
        }
        inspector::row(ui, "Height", |ui, label| {
            self.length_row(ui, store, id, OPENING_HEIGHT, spec.height)
                .labelled_by(opening_label)
                .labelled_by(label.id);
        });
    }
}
