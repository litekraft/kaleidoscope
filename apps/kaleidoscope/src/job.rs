//! One open job, edited through its session's commands and saved after every change.

use std::collections::BTreeMap;

use eframe::egui::text_selection::CCursorRange;
use eframe::egui::{
    Button, ComboBox, Key, KeyboardShortcut, Modifiers, ScrollArea, TextEdit, TextureHandle, Ui,
};
use eframe::egui_wgpu::RenderState;
use kaleidoscope_commands::Session;
use kaleidoscope_doc::EntityId;
use kaleidoscope_library::cabinet_templates;
use kaleidoscope_model::{Cabinet, Job, Spec, Status};
use serde_json::{Value as Json, json};
use uuid::Uuid;

use crate::jobs::now_ms;
use crate::shell;
use crate::store::Store;
use crate::theme::{SPACE_2, SPACE_3};
use crate::view3d::View3d;

const NEW_NAME: &str = "Untitled job";
const LOGO_SIZE: f32 = 240.0;
const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const REDO: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);

pub struct OpenJob {
    id: Uuid,
    session: Session,
    /// What the store holds, so only real changes are written.
    saved: Job,
    saved_cabinets: BTreeMap<EntityId, Cabinet>,
    /// The name field's text, committed as one edit when the field loses focus.
    name: String,
    /// Focuses the name field with its text selected on the next frame, so a new job is named by typing.
    rename: bool,
    error: Option<String>,
    view: View3d,
}

impl OpenJob {
    pub fn open(store: &mut Store, id: Uuid) -> Result<Self, String> {
        let saved = store.job(id).map_err(|e| e.to_string())?;
        let room = store.room(id).map_err(|e| e.to_string())?;
        let cabinets = store.cabinets(id).map_err(|e| e.to_string())?;
        let doc = saved
            .document(EntityId::from_uuid(id), &room, &cabinets)
            .map_err(|e| e.to_string())?;
        let session = Session::open(doc, Box::new(|| EntityId::from_uuid(Uuid::now_v7())));
        Ok(OpenJob {
            id,
            session,
            name: saved.name.clone(),
            saved,
            saved_cabinets: cabinets,
            rename: false,
            error: None,
            view: View3d::default(),
        })
    }

    /// Creates a job and opens it, ready to be named.
    pub fn create(store: &mut Store) -> Result<Self, String> {
        let id = Uuid::now_v7();
        store
            .create_job(id, NEW_NAME, now_ms())
            .map_err(|e| e.to_string())?;
        Ok(OpenJob {
            rename: true,
            ..OpenJob::open(store, id)?
        })
    }

    /// `false` once the user goes back to the job list.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        store: &mut Store,
        logo: &TextureHandle,
        render_state: Option<&RenderState>,
    ) -> bool {
        // Undo and redo land before anything draws, so this frame shows their result.
        self.shortcuts(ui, store);
        let mut open = true;
        shell::side_panel(ui, "job_fields", |ui| {
            if ui
                .add(Button::new("‹ Jobs").frame_when_inactive(false))
                .clicked()
            {
                open = false;
            }
            ui.add_space(SPACE_3);
            self.name(ui, store);
            ui.add_space(SPACE_2);
            self.status(ui, store);
            ui.add_space(SPACE_3);
            self.add_cabinet(ui, store);
            if let Some(error) = &self.error {
                ui.add_space(SPACE_2);
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            ui.add_space(SPACE_3);
            cabinet_list(ui, &self.cabinets());
        });
        // Read after the side panel, so a cabinet added there shows in this frame.
        let cabinets = self.cabinets();
        shell::canvas(ui, |ui| {
            self.view.ui(ui, render_state, cabinets.values());
            if cabinets.is_empty() {
                let logo = shell::logo(logo, LOGO_SIZE, ui.visuals().strong_text_color());
                shell::empty_state(ui, Some(logo), "No cabinets yet");
            }
        });
        open
    }

    fn name(&mut self, ui: &mut Ui, store: &mut Store) {
        let label = ui.weak("Name");
        let mut field = TextEdit::singleline(&mut self.name)
            .desired_width(f32::INFINITY)
            .show(ui);
        if std::mem::take(&mut self.rename) {
            field.response.request_focus();
            field
                .state
                .cursor
                .set_char_range(Some(CCursorRange::select_all_str(&self.name)));
            field.state.store(ui.ctx(), field.response.id);
        }
        let response = field.response.response.labelled_by(label.id);
        if response.lost_focus() {
            let name = self.name.clone();
            self.run(store, "job.set", json!({ "name": name }));
        }
    }

    fn status(&mut self, ui: &mut Ui, store: &mut Store) {
        let current = self.job().status;
        let mut picked = current;
        let label = ui.weak("Status");
        ComboBox::from_id_salt("job_status")
            .width(ui.available_width())
            .selected_text(current.label())
            .show_ui(ui, |ui| {
                for status in Status::ALL {
                    ui.selectable_value(&mut picked, status, status.label());
                }
            })
            .response
            .labelled_by(label.id);
        if picked != current {
            self.run(store, "job.set", json!({ "status": picked.key() }));
        }
    }

    fn add_cabinet(&mut self, ui: &mut Ui, store: &mut Store) {
        let templates = match cabinet_templates() {
            Ok(templates) => templates,
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, e.to_string());
                return;
            }
        };
        let picked = ui
            .menu_button("Add cabinet", |ui| {
                let mut picked = None;
                for template in templates {
                    if ui.button(&template.name).clicked() {
                        picked = Some(template.id);
                    }
                }
                picked
            })
            .inner
            .flatten();
        if let Some(template) = picked {
            self.run(store, "cabinet.create", json!({ "template": template }));
        }
    }

    /// A focused text field keeps Cmd+Z for its own text.
    fn shortcuts(&mut self, ui: &mut Ui, store: &mut Store) {
        if ui.memory(|m| m.focused().is_some()) {
            return;
        }
        // Redo first, since Cmd+Z also matches Cmd+Shift+Z.
        for (shortcut, command) in [(REDO, "edit.redo"), (UNDO, "edit.undo")] {
            if self.session.is_enabled(command) && ui.input_mut(|i| i.consume_shortcut(&shortcut)) {
                self.run(store, command, Json::Null);
                return;
            }
        }
    }

    fn job(&self) -> Job {
        Job::find(self.session.document()).map_or_else(|| self.saved.clone(), |(_, job)| job)
    }

    fn cabinets(&self) -> BTreeMap<EntityId, Cabinet> {
        Cabinet::all(self.session.document()).unwrap_or_else(|_| self.saved_cabinets.clone())
    }

    /// Runs a command, saves the job if it changed and shows its fields as they now are.
    fn run(&mut self, store: &mut Store, command: &str, params: Json) {
        self.error = self
            .session
            .execute(command, params)
            .err()
            .map(|e| e.to_string());
        let job = self.job();
        match Cabinet::all(self.session.document()) {
            Ok(cabinets) if job != self.saved || cabinets != self.saved_cabinets => {
                match store.save_job(self.id, &job, &cabinets, now_ms()) {
                    Ok(()) => {
                        self.saved = job.clone();
                        self.saved_cabinets = cabinets;
                    }
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
            Ok(_) => {}
            Err(id) => {
                self.error = Some(format!(
                    "cabinet {id} cannot be read, so the job is not saved"
                ))
            }
        }
        self.name = job.name;
    }
}

fn cabinet_list(ui: &mut Ui, cabinets: &BTreeMap<EntityId, Cabinet>) {
    ScrollArea::vertical().show(ui, |ui| {
        for cabinet in cabinets.values() {
            let Spec {
                name,
                cabinet_type,
                size,
                ..
            } = &cabinet.spec;
            ui.horizontal_wrapped(|ui| {
                ui.strong(name);
                ui.weak(cabinet_type);
            });
            shell::size_label(ui, [size.width, size.height, size.depth]);
            ui.add_space(SPACE_2);
        }
    });
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use kaleidoscope_core::Length;

    use super::*;

    /// Runs `command` as the UI does, then reads back what the store holds.
    fn run(
        job: &mut OpenJob,
        store: &mut Store,
        command: &str,
        params: Json,
    ) -> BTreeMap<EntityId, Cabinet> {
        job.run(store, command, params);
        assert_eq!(job.error, None, "{command}");
        store.cabinets(job.id).unwrap()
    }

    #[test]
    fn every_cabinet_change_is_saved_and_the_job_reopens_with_it() {
        let mut store = Store::open(Path::new(":memory:")).unwrap();
        let mut job = OpenJob::create(&mut store).unwrap();
        let template = cabinet_templates().unwrap().first().unwrap();
        let base = Cabinet::from_template(template);
        let mut wide = base.clone();
        wide.spec.size.width = Length::from_mm(900).unwrap();

        let created = run(
            &mut job,
            &mut store,
            "cabinet.create",
            json!({ "template": template.id }),
        );
        let (&id, _) = created.first_key_value().unwrap();
        assert_eq!(created, BTreeMap::from([(id, base.clone())]));
        let width = json!({ "id": id, "key": "size.width", "value": { "length": 900_000_000 } });
        assert_eq!(
            run(&mut job, &mut store, "cabinet.set", width),
            BTreeMap::from([(id, wide.clone())])
        );
        assert_eq!(
            run(&mut job, &mut store, "edit.undo", Json::Null),
            BTreeMap::from([(id, base.clone())])
        );
        assert_eq!(
            run(&mut job, &mut store, "edit.undo", Json::Null),
            BTreeMap::new()
        );
        assert_eq!(
            run(&mut job, &mut store, "edit.redo", Json::Null),
            BTreeMap::from([(id, base)])
        );
        assert_eq!(
            run(&mut job, &mut store, "edit.redo", Json::Null),
            BTreeMap::from([(id, wide.clone())])
        );

        let reopened = OpenJob::open(&mut store, job.id).unwrap();
        assert_eq!(reopened.cabinets(), BTreeMap::from([(id, wide)]));
        let kitchen = store.room(job.id).unwrap().id;
        assert_eq!(
            reopened.session.document().get(id).unwrap().parent,
            Some(kitchen),
            "the cabinet reopens in the job's Kitchen"
        );
    }
}
