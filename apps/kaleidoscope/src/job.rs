//! One open job, edited through its session's commands and saved after every change.

use eframe::egui::{ComboBox, Key, KeyboardShortcut, Modifiers, TextEdit, Ui};
use kaleidoscope_commands::Session;
use kaleidoscope_doc::EntityId;
use kaleidoscope_model::{Job, Status};
use serde_json::{Value as Json, json};
use uuid::Uuid;

use crate::jobs::now_ms;
use crate::shell;
use crate::store::Store;
use crate::theme::{self, SPACE_2, SPACE_3};

const NAME_WIDTH: f32 = 480.0;
const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const REDO: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);

pub struct OpenJob {
    id: Uuid,
    session: Session,
    /// What the store holds, so only real changes are written.
    saved: Job,
    /// The name field's text, committed as one edit when the field loses focus.
    name: String,
    error: Option<String>,
}

impl OpenJob {
    pub fn open(store: &mut Store, id: Uuid) -> Result<Self, String> {
        let saved = store.job(id).map_err(|e| e.to_string())?;
        let doc = saved
            .document(EntityId::from_uuid(id))
            .map_err(|e| e.to_string())?;
        let session = Session::open(doc, Box::new(|| EntityId::from_uuid(Uuid::now_v7())));
        Ok(OpenJob {
            id,
            session,
            name: saved.name.clone(),
            saved,
            error: None,
        })
    }

    /// `false` once the user goes back to the job list.
    pub fn ui(&mut self, ui: &mut Ui, store: &mut Store) -> bool {
        let mut open = true;
        shell::work_area(ui, |ui| {
            if ui.button("‹ Jobs").clicked() {
                open = false;
            }
            ui.add_space(SPACE_3);
            let name = ui.add(
                TextEdit::singleline(&mut self.name)
                    .font(theme::title())
                    .desired_width(NAME_WIDTH),
            );
            if name.lost_focus() {
                let name = self.name.clone();
                self.run(store, "job.set", json!({ "name": name }));
            }
            ui.add_space(SPACE_2);
            self.status(ui, store);
            if let Some(error) = &self.error {
                ui.add_space(SPACE_2);
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
        });
        self.shortcuts(ui, store);
        open
    }

    fn status(&mut self, ui: &mut Ui, store: &mut Store) {
        let current = self.job().status;
        let mut picked = current;
        ui.horizontal(|ui| {
            ui.label("Status");
            ComboBox::from_id_salt("job_status")
                .selected_text(current.label())
                .show_ui(ui, |ui| {
                    for status in Status::ALL {
                        ui.selectable_value(&mut picked, status, status.label());
                    }
                });
        });
        if picked != current {
            self.run(store, "job.set", json!({ "status": picked.key() }));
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

    /// Runs a command, saves the job if it changed and shows its fields as they now are.
    fn run(&mut self, store: &mut Store, command: &str, params: Json) {
        self.error = self
            .session
            .execute(command, params)
            .err()
            .map(|e| e.to_string());
        let job = self.job();
        if job != self.saved {
            match store.update_job(self.id, &job, now_ms()) {
                Ok(()) => self.saved = job.clone(),
                Err(e) => self.error = Some(e.to_string()),
            }
        }
        self.name = job.name;
    }
}
