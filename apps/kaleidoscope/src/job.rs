//! One open job, edited through its session's commands and saved after every change.

mod drafts;
mod hardware;
mod openings;
mod panels;
mod placement;
mod tree;

use eframe::egui::text::LayoutJob;
use eframe::egui::text_selection::CCursorRange;
use eframe::egui::{
    self, Align, Button, CornerRadius, Frame, Key, KeyboardShortcut, Modifiers, Popup, Rect,
    Response, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, TextStyle, Ui, Vec2, pos2, vec2,
};
use eframe::egui_wgpu::RenderState;
use kaleidoscope_commands::{CommandError, Session};
use kaleidoscope_core::Length;
use kaleidoscope_doc::{EntityId, Value};
use kaleidoscope_library::{CabinetTemplate, LibraryError, cabinet_templates};
use kaleidoscope_model::{Band, Job, POSITION_Y, Placed, PropertyKind, Status, layout, property};
use serde_json::{Value as Json, json};
use uuid::Uuid;

use crate::jobs::now_ms;
use crate::shell;
use crate::store::Store;
use crate::theme::{self, SPACE_1, SPACE_2, SPACE_3, inspector};
use crate::view3d::{MoveAction, Selection as ViewSelection, SelectionFocus, View3d};

use self::{
    drafts::{Drafts, PropertyDraft},
    hardware::hardware_items,
    panels::Panels,
    placement::{PlacementDraft, Preview, snap_drag_position},
    tree::{Node, Tree},
};

const OPENING_HEIGHT: &str = "opening.height";
const NEW_NAME: &str = "Untitled job";
/// A template tile holds its drawing over two lines of name.
const TILE_HEIGHT: f32 = 88.0;
const TILE_DRAWING_HEIGHT: f32 = 40.0;
/// The tree's share of the side panel until dragged, with the job's fields under it.
const TREE_HEIGHT: f32 = 240.0;
const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const REDO: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);

struct BulkLengthRow<'a> {
    field_label: &'a str,
    key: &'a str,
    draft_key: &'static str,
    command: &'a str,
    ids: Vec<EntityId>,
    values: &'a [Length],
}

pub struct OpenJob {
    session: Session,
    /// What the store holds, so only real changes are written.
    saved: Job,
    /// The name field's text, committed as one edit when the field loses focus.
    name: String,
    /// Focuses the name field with its text selected on the next frame, so a new job is named by typing.
    rename: bool,
    drafts: Drafts,
    placement: Option<PlacementDraft>,
    drag_preview: Option<(EntityId, Preview)>,
    rejected_drop: Option<(EntityId, String)>,
    command_error: Option<String>,
    /// The current document could not be persisted. Command feedback must not clear this.
    save_error: Option<String>,
    confirm_discard: bool,
    tree: Tree,
    inspector_selection: Option<Node>,
    view: View3d,
    panels: Panels,
}

impl OpenJob {
    pub fn open(store: &mut Store, id: Uuid) -> Result<Self, String> {
        let saved = store.job(id).map_err(|e| e.to_string())?;
        let doc = saved.document().map_err(|e| e.to_string())?;
        let session = Session::open(doc, Box::new(|| EntityId::from_uuid(Uuid::now_v7())));
        Ok(OpenJob {
            session,
            name: saved.fields.name.clone(),
            rename: false,
            saved,
            drafts: Drafts::default(),
            placement: None,
            drag_preview: None,
            rejected_drop: None,
            command_error: None,
            save_error: None,
            confirm_discard: false,
            tree: Tree::default(),
            inspector_selection: None,
            view: View3d::default(),
            panels: Panels::default(),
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
        render_state: Option<&RenderState>,
    ) -> bool {
        // Undo and redo land before anything draws, so this frame shows their result.
        if !self.confirm_discard {
            self.shortcuts(ui, store);
        }
        let mut leave_requested = false;
        let job = self.job();
        let placed = layout(&job.cabinets, &job.openings);
        shell::side_panel(ui, "job_fields", |ui| {
            ui.horizontal(|ui| {
                leave_requested = ui
                    .add(Button::new("‹ Jobs").frame_when_inactive(false))
                    .clicked();
                if self.tree.selection().is_some() && ui.button("+ Add a cabinet").clicked() {
                    self.tree.select_nothing();
                }
            });
            ui.add_space(SPACE_2);
            egui::Panel::top("job_tree")
                .frame(Frame::new())
                .resizable(true)
                .default_size(TREE_HEIGHT)
                .show(ui, |ui| {
                    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                        self.tree.ui(ui, &job.room.name, &placed);
                    });
                });
            let selection = if leave_requested {
                None
            } else {
                self.tree.selection()
            };
            self.finish_departing_drafts(store, selection);
            egui::CentralPanel::default()
                .frame(Frame::new())
                .show(ui, |ui| {
                    let mut scroll = ScrollArea::vertical().auto_shrink(false);
                    let selection = self.tree.selection();
                    if matches!(selection, Some(Node::Cabinet(_))) {
                        scroll = scroll.content_margin(egui::Margin::symmetric(SPACE_1 as i8, 0));
                    }
                    if self.inspector_selection != selection {
                        scroll = scroll.vertical_scroll_offset(0.0);
                        self.inspector_selection = selection;
                        self.drafts.clear_bulk_lengths();
                    }
                    scroll.show(ui, |ui| self.inspector(ui, store, &job, &placed));
                });
        });
        self.save_warning(ui, store);
        // Read after the side panel, so a cabinet added there shows in this frame.
        let job = self.job();
        let current_placed = layout(&job.cabinets, &job.openings);
        let work_area = ui.max_rect();
        egui::Panel::bottom("panels_ribbon")
            .frame(Frame::new().fill(ui.visuals().panel_fill))
            .show(ui, |ui| {
                if let Some(cabinet) =
                    self.panels
                        .ui(ui, &current_placed, self.tree.selection(), work_area)
                {
                    self.tree.reveal_cabinet(cabinet);
                    ui.ctx().request_repaint();
                }
            });
        let selection = self.tree.selection();
        let placement_draft = self
            .placement
            .as_ref()
            .filter(|draft| draft.belongs_to(selection));
        let move_cabinet = match selection {
            Some(Node::Cabinet(id)) if !leave_requested && !self.confirm_discard => Some(id),
            _ => None,
        };
        let drag_preview = self
            .drag_preview
            .as_ref()
            .filter(|(id, _)| Some(*id) == move_cabinet);
        let preview = drag_preview
            .map(|(_, preview)| preview)
            .or_else(|| placement_draft.and_then(PlacementDraft::preview));
        let (scene_preview, blocker_name) = preview
            .and_then(|preview| {
                let bounds = job.cabinets.get(&move_cabinet?)?.spec.bounds();
                Some(preview.in_view(bounds, &job.room))
            })
            .unzip();
        let view_selection = ViewSelection {
            cabinets: current_placed
                .iter()
                .filter(|cabinet| selection.is_some_and(|node| node.includes_cabinet(cabinet)))
                .map(|cabinet| cabinet.id)
                .collect(),
            focus: match selection {
                Some(Node::Opening(cabinet, opening)) => {
                    Some(SelectionFocus::Opening(cabinet, opening))
                }
                Some(Node::Part(id, name)) => Some(SelectionFocus::Part(id, name)),
                _ => None,
            },
            preview: scene_preview,
            placement_origin: placement_draft.is_some() || drag_preview.is_some(),
            move_cabinet,
        };
        let mut movement = None;
        shell::canvas(ui, |ui| {
            let view = self.view.ui(
                ui,
                render_state,
                &job.cabinets,
                &job.openings,
                &view_selection,
            );
            if let Some(picked) = view.picked {
                match picked.and_then(|id| current_placed.iter().find(|c| c.id == id)) {
                    Some(cabinet) => self.tree.reveal_cabinet(cabinet),
                    None => self.tree.select_nothing(),
                }
                ui.ctx().request_repaint();
            }
            if let Some(preview) = preview {
                placement::readout(ui, preview, blocker_name.flatten(), view.preview_offscreen);
            } else if let Some((_, message)) = self
                .rejected_drop
                .as_ref()
                .filter(|(id, _)| Some(*id) == move_cabinet && self.tree.selection() == selection)
            {
                placement::drop_readout(ui, message);
            } else if job.cabinets.is_empty() {
                shell::empty_state(ui, None, "Pick a template to add a cabinet");
            }
            movement = view.movement;
        });
        match (move_cabinet, movement) {
            (Some(id), Some(MoveAction::Preview(x))) => {
                self.rejected_drop = None;
                let x = snap_drag_position(x);
                if self
                    .drag_preview
                    .as_ref()
                    .is_none_or(|(previous_id, preview)| *previous_id != id || preview.x != x)
                {
                    self.cancel_placement(ui);
                    match self.update_placement(store, id, x, false) {
                        Ok(preview) => {
                            self.drag_preview = preview.map(|p| (id, p));
                            ui.ctx().request_repaint();
                        }
                        Err(error) => {
                            if self.drag_preview.take().is_some()
                                || self.command_error.as_ref() != Some(&error)
                            {
                                ui.ctx().request_repaint();
                            }
                            self.command_error = Some(error);
                        }
                    }
                }
            }
            (Some(id), Some(MoveAction::Drop(x))) => {
                self.cancel_placement(ui);
                self.drag_preview = None;
                self.rejected_drop = None;
                let x = snap_drag_position(x);
                if current_placed
                    .iter()
                    .any(|c| c.id == id && c.bounds.min[0] != x)
                {
                    let message = match self.update_placement(store, id, x, true) {
                        Ok(preview) => preview
                            .and_then(|preview| preview.blocker)
                            .map(|blocker| format!("Move blocked: {blocker}")),
                        Err(error) => Some(format!("Could not move cabinet: {error}")),
                    };
                    self.rejected_drop = message.map(|message| (id, message));
                }
                ui.ctx().request_repaint();
            }
            (_, Some(MoveAction::Cancel)) | (None, _) if self.drag_preview.take().is_some() => {
                ui.ctx().request_repaint();
            }
            _ => {}
        }
        if leave_requested
            || self
                .placement
                .as_ref()
                .is_some_and(|draft| !draft.belongs_to(self.tree.selection()))
        {
            self.cancel_placement(ui);
        }
        if leave_requested
            || self
                .rejected_drop
                .as_ref()
                .is_some_and(|(id, _)| self.tree.selection() != Some(Node::Cabinet(*id)))
        {
            self.rejected_drop = None;
        }
        // Leaving can commit a focused field above, so check for save failure after the inspector runs.
        self.remain_open(ui, leave_requested)
    }

    fn save_warning(&mut self, ui: &mut Ui, store: &mut Store) {
        let Some(error) = &self.save_error else {
            return;
        };
        let frame = Frame::side_top_panel(ui.style())
            .inner_margin(egui::Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8));
        let retry = egui::Panel::top("job_save_warning")
            .frame(frame)
            .show(ui, |ui| {
                let retry = ui
                    .horizontal_wrapped(|ui| {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            egui::RichText::new("Changes not saved").strong(),
                        );
                        ui.button("Retry save").clicked()
                    })
                    .inner;
                ui.label(error);
                retry
            })
            .inner;
        if retry {
            self.save(store);
            ui.ctx().request_repaint();
        }
    }

    fn remain_open(&mut self, ui: &Ui, leave_requested: bool) -> bool {
        if leave_requested {
            if self.save_error.is_none() {
                return false;
            }
            self.confirm_discard = true;
        }
        if !self.confirm_discard {
            return true;
        }
        let dialog =
            egui::Modal::new(ui.make_persistent_id("discard_unsaved_job")).show(ui.ctx(), |ui| {
                ui.heading("Leave without saving?");
                ui.label("Unsaved changes will be lost. The last saved job will be kept.");
                ui.horizontal(|ui| {
                    let keep = ui.add(theme::primary(ui, "Keep editing")).clicked();
                    let discard = ui.button("Discard changes").clicked();
                    (keep, discard)
                })
                .inner
            });
        let (keep, discard) = dialog.inner;
        if keep || dialog.should_close() {
            self.confirm_discard = false;
        }
        !discard
    }

    /// The inspector under the tree, showing whatever its one selected node holds.
    fn inspector(&mut self, ui: &mut Ui, store: &mut Store, job: &Job, placed: &[Placed<'_>]) {
        ui.add_space(SPACE_3);
        match self.tree.selection() {
            None => self.nothing(ui, store),
            Some(Node::Kitchen) => {
                let cabinets: Vec<_> = placed.iter().collect();
                cabinet_list(ui, &job.room.name, &cabinets);
                self.bulk_floor_values(ui, store, &cabinets);
                self.bulk_top_drawer_height(ui, store, &cabinets, &job.openings);
            }
            Some(Node::Run(run)) => {
                let cabinets: Vec<_> = placed.iter().filter(|c| c.run == run).collect();
                cabinet_list(ui, run.label(), &cabinets);
                self.bulk_floor_values(ui, store, &cabinets);
                self.bulk_top_drawer_height(ui, store, &cabinets, &job.openings);
            }
            Some(Node::Cabinet(id)) => match placed.iter().find(|c| c.id == id) {
                Some(cabinet) => {
                    inspector::style(ui);
                    self.cabinet_values(ui, store, cabinet);
                    self.openings(ui, store, id);
                }
                None => self.nothing(ui, store),
            },
            Some(Node::Front(_)) => {
                ui.heading("Front");
            }
            Some(Node::Opening(cabinet_id, opening_id)) => {
                if let Some(cabinet) = placed.iter().find(|cabinet| cabinet.id == cabinet_id)
                    && let Some(opening) = job.openings.get(&opening_id)
                    && let Some(opening_index) =
                        cabinet.opening_ids.iter().position(|&id| id == opening_id)
                {
                    self.opening_details(ui, store, opening_id, &opening.spec);
                    ui.add_space(SPACE_2);
                    ui.strong("Fronts");
                    for (number, front) in cabinet
                        .front_boxes
                        .iter()
                        .filter(|front| front.opening_index == opening_index)
                        .enumerate()
                    {
                        let name = if front.drawer { "Drawer front" } else { "Door" };
                        ui.label(format!(
                            "{name} {} — {} × {}",
                            number + 1,
                            front.size[0],
                            front.size[1]
                        ));
                    }
                }
            }
            Some(Node::Box(_)) => {
                ui.heading("Box");
            }
            Some(Node::Hardware(_)) => {
                ui.heading("Hardware");
            }
            Some(Node::HardwareItem(id, index)) => {
                if let Some(item) = placed
                    .iter()
                    .find(|cabinet| cabinet.id == id)
                    .and_then(|cabinet| hardware_items(cabinet).into_iter().nth(index))
                {
                    ui.heading(&item.item);
                    ui.label(format!("Qty: {}", item.qty));
                    ui.label(format!("Spec: {}", item.spec));
                }
            }
            Some(Node::Part(id, name)) => {
                if let Some(part) = placed
                    .iter()
                    .find(|c| c.id == id)
                    .and_then(|c| c.parts().parts.into_iter().find(|part| part.name == name))
                {
                    ui.heading(part.name.to_string());
                    ui.label(format!("Length: {}", part.length))
                        .on_hover_text(part.length.to_exact_string());
                    ui.label(format!("Width: {}", part.width))
                        .on_hover_text(part.width.to_exact_string());
                    let band = match part.band {
                        Band::None => "None",
                        Band::Front => "Front",
                        Band::All => "All 4",
                    };
                    ui.label(format!("Band: {band}"));
                    ui.label("Grain: Along length");
                }
            }
        }
    }

    /// The job's own fields and the way to add cabinets, shown when nothing is selected.
    fn nothing(&mut self, ui: &mut Ui, store: &mut Store) {
        self.name(ui, store);
        ui.add_space(SPACE_2);
        self.status(ui, store);
        if let Some(error) = &self.command_error {
            ui.add_space(SPACE_2);
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        ui.add_space(SPACE_3);
        self.add_cabinet(ui, store);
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

    /// A length as napkin math, committed as one undo step when the field loses focus: `36"/2` stores exactly 18", never the expression. Invalid text stays red with its hint and commits nothing; Esc puts the stored value back.
    fn length_row(
        &mut self,
        ui: &mut Ui,
        store: &mut Store,
        id: EntityId,
        key: &'static str,
        stored: Option<Length>,
    ) -> Response {
        let is_opening = key == OPENING_HEIGHT;
        let mut field = self.drafts.length((id, key), stored);
        let response = ui.vertical(|ui| {
            let mut edit = inspector::number(&mut field.text).id(ui.make_persistent_id((id, key)));
            if field.error.is_some() {
                edit = edit.text_color(ui.visuals().error_fg_color);
            }
            if is_opening {
                edit = edit.hint_text("Equal share");
            }
            let response = ui.add(edit);
            let response = if let Some(length) = stored {
                response.on_hover_text(length.to_exact_string())
            } else {
                response
            };
            self.drafts.track_length_focus((id, key), response.has_focus());
            if response.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                field.reset(stored);
            } else if response.lost_focus() {
                let parsed = if is_opening && field.text.trim().is_empty() {
                    Ok(None)
                } else {
                    Length::parse(&field.text, stored.unwrap_or(Length::ZERO)).and_then(|length| {
                        if is_opening {
                            if length <= Length::ZERO {
                                return Err("Height must be above zero".into());
                            }
                        } else {
                            property(key)
                                .ok_or_else(|| format!("no cabinet property `{key}`"))?
                                .check(&Value::Length(length))?;
                        }
                        Ok(Some(length))
                    })
                };
                match parsed {
                    Ok(parsed) if parsed == stored => field.reset(stored),
                    Ok(parsed) => {
                        if is_opening {
                            self.run(store, "opening.set", json!({ "id": id, "height": parsed }));
                        } else if let Some(length) = parsed {
                            self.run(store, "cabinet.set", json!({ "id": id, "key": key, "value": { "length": length.nm() } }));
                        }
                        if let Some(error) = &self.command_error {
                            field.error = Some(error.clone());
                        } else {
                            field.reset(parsed);
                        }
                    }
                    Err(hint) => field.error = Some(hint),
                }
            }
            if let Some(error) = &field.error {
                ui.colored_label(ui.visuals().error_fg_color, error.clone());
                ui.painter().rect_stroke(
                    response.rect,
                    CornerRadius::ZERO,
                    Stroke::new(1.0, ui.visuals().error_fg_color),
                    StrokeKind::Inside,
                );
            }
            response
        }).inner;
        self.drafts.keep_length((id, key), field);
        response
    }

    fn status(&mut self, ui: &mut Ui, store: &mut Store) {
        let current = self.job().fields.status;
        let mut picked = current;
        ui.scope(|ui| {
            inspector::style(ui);
            inspector::row(ui, "Status", |ui, label| {
                inspector::choice(ui, "job_status", current.label())
                    .show_ui(ui, |ui| {
                        for status in Status::ALL {
                            ui.selectable_value(&mut picked, status, status.label());
                        }
                    })
                    .response
                    .labelled_by(label.id);
            });
        });
        if picked != current {
            self.run(store, "job.set", json!({ "status": picked.key() }));
        }
    }

    fn add_cabinet(&mut self, ui: &mut Ui, store: &mut Store) {
        ui.weak("Add a cabinet");
        if let Some(template) = template_tiles(ui, cabinet_templates()) {
            self.run(store, "cabinet.create", json!({ "template": template }));
            ui.ctx().request_repaint();
        }
    }

    fn cabinet_name(&mut self, ui: &mut Ui, store: &mut Store, id: EntityId, name: &str) {
        let field_id = ui.make_persistent_id("cabinet_name");
        if !ui.memory(|m| m.focused() == Some(field_id)) {
            self.drafts.cabinet_name = name.to_owned();
        }
        let label = ui.weak("Name");
        let mut field = inspector::field(&mut self.drafts.cabinet_name)
            .align(egui::Align2::LEFT_CENTER)
            .id(field_id)
            .show(ui);
        if std::mem::take(&mut self.drafts.cabinet_name_rename) {
            field.response.request_focus();
            field
                .state
                .cursor
                .set_char_range(Some(CCursorRange::select_all_str(
                    &self.drafts.cabinet_name,
                )));
            field.state.store(ui.ctx(), field.response.id);
        }
        let response = field.response.response.labelled_by(label.id);
        if self.drafts.cabinet_name != name
            && (response.lost_focus() || ui.input(|i| i.key_pressed(Key::Enter)))
        {
            self.run(
                store,
                "cabinet.set",
                json!({"id": id, "key": "name", "value": {"text": self.drafts.cabinet_name}}),
            );
        }
    }

    fn finish_departing_drafts(&mut self, store: &mut Store, selection: Option<Node>) {
        for (key, departing) in [
            (
                "type",
                PropertyDraft::take_departing(&mut self.drafts.cabinet_type, selection),
            ),
            (
                "top",
                PropertyDraft::take_departing(&mut self.drafts.top, selection),
            ),
        ] {
            if let Some(draft) = departing
                && draft.changed()
            {
                self.set_choice(store, draft.id, key, &draft.text);
            }
        }
        if let Some(shelves) = PropertyDraft::take_departing(&mut self.drafts.shelves, selection)
            && shelves.changed()
            && let Ok(value) = shelf_count(&shelves.text)
            && value.to_string() != shelves.stored
        {
            self.set_shelves(store, shelves.id, value);
        }
    }

    fn choice_row(
        &mut self,
        ui: &mut Ui,
        store: &mut Store,
        id: EntityId,
        key: &'static str,
        label: Response,
        stored: &str,
    ) {
        let slot = match key {
            "type" => &mut self.drafts.cabinet_type,
            "top" => &mut self.drafts.top,
            _ => return,
        };
        if slot.is_some() {
            let (field_id, draft) = PropertyDraft::field(slot, ui, id, key, stored);
            let starting = !draft.focused;
            if starting {
                ui.memory_mut(|m| m.request_focus(field_id));
            }
            let mut field = inspector::field(&mut draft.text).id(field_id).show(ui);
            if starting {
                field
                    .state
                    .cursor
                    .set_char_range(Some(CCursorRange::select_all_str(&draft.text)));
                field.state.store(ui.ctx(), field_id);
            }
            draft.focused = field.response.response.labelled_by(label.id).has_focus();
            if !draft.focused {
                if let Some(draft) = slot.take()
                    && draft.changed()
                {
                    self.set_choice(store, id, key, &draft.text);
                }
                ui.ctx().request_repaint();
            }
        } else {
            let display = |value| match (key, value) {
                ("top", "stretchers") => "Stretchers",
                ("top", "full top") => "Solid",
                _ => value,
            };
            let mut picked = None;
            let mut custom = false;
            let menu = inspector::choice(ui, (id, key), display(stored))
                .show_ui(ui, |ui| {
                    if let Some(PropertyKind::Choice(values)) = property(key).map(|p| p.kind) {
                        for &value in values {
                            if ui
                                .selectable_label(value == stored, display(value))
                                .clicked()
                            {
                                picked = Some(value);
                                ui.close();
                            }
                        }
                    }
                    ui.separator();
                    if ui.button("Custom…").clicked() {
                        custom = true;
                        ui.close();
                    }
                })
                .response
                .labelled_by(label.id);
            if custom {
                menu.surrender_focus();
                PropertyDraft::field(slot, ui, id, key, stored);
            } else if let Some(value) = picked {
                menu.surrender_focus();
                if value != stored {
                    self.set_choice(store, id, key, value);
                }
            }
        }
    }

    fn set_choice(&mut self, store: &mut Store, id: EntityId, key: &str, text: &str) {
        self.run(
            store,
            "cabinet.set",
            json!({"id": id, "key": key, "value": {"text": text}}),
        );
    }

    fn shelves_row(
        &mut self,
        ui: &mut Ui,
        store: &mut Store,
        id: EntityId,
        label: Response,
        stored: u8,
    ) {
        let committed = ui
            .vertical(|ui| {
                let (field_id, draft) = PropertyDraft::field(
                    &mut self.drafts.shelves,
                    ui,
                    id,
                    "shelves",
                    &stored.to_string(),
                );
                let field = ui
                    .add(inspector::number(&mut draft.text).id(field_id))
                    .labelled_by(label.id);
                draft.focused = field.has_focus();
                match shelf_count(&draft.text) {
                    Ok(value) if !field.has_focus() && draft.changed() => {
                        draft.text = value.to_string();
                        (value != i64::from(stored)).then_some(value)
                    }
                    Ok(_) => None,
                    Err(hint) => {
                        ui.colored_label(ui.visuals().error_fg_color, hint);
                        None
                    }
                }
            })
            .inner;
        if let Some(value) = committed {
            self.drafts.shelves = None;
            self.set_shelves(store, id, value);
        }
    }

    fn set_shelves(&mut self, store: &mut Store, id: EntityId, value: i64) {
        self.run(
            store,
            "cabinet.set",
            json!({"id": id, "key": "shelves", "value": {"int": value}}),
        );
    }

    fn bulk_length_row(&mut self, ui: &mut Ui, store: &mut Store, row: BulkLengthRow<'_>) {
        let BulkLengthRow {
            field_label,
            key,
            draft_key,
            command,
            ids,
            values,
        } = row;
        let Some((&first_value, other_values)) = values.split_first() else {
            return;
        };
        let mixed = other_values.iter().any(|value| *value != first_value);
        let stored = (!mixed).then_some(first_value);
        let Some(draft_id) = ids.first().copied() else {
            return;
        };
        let mut field = self.drafts.length((draft_id, draft_key), stored);
        inspector::row(ui, field_label, |ui, label| {
            let mut edit =
                inspector::number(&mut field.text).id(ui.make_persistent_id((draft_id, draft_key)));
            if field.error.is_some() {
                edit = edit.text_color(ui.visuals().error_fg_color);
            }
            let response = ui.add(edit).labelled_by(label.id);
            self.drafts
                .track_length_focus((draft_id, draft_key), response.has_focus());
            if response.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                field.reset(stored);
            } else if response.lost_focus() {
                match Length::parse(&field.text, stored.unwrap_or(Length::ZERO)) {
                    Ok(value) if value > Length::ZERO => {
                        if let Some(property) = property(key) {
                            if let Err(hint) = property.check(&Value::Length(value)) {
                                field.error = Some(hint);
                            } else if Some(value) != stored {
                                self.run(
                                    store,
                                    command,
                                    json!({"ids": ids, "key": key, "value": {"length": value.nm()}}),
                                );
                                field.error.clone_from(&self.command_error);
                            } else {
                                field.reset(Some(value));
                            }
                        } else if Some(value) != stored {
                            self.run(store, command, json!({"ids": ids, "height": value.nm()}));
                        } else {
                            field.reset(Some(value));
                        }
                    }
                    Ok(_) => field.error = Some(format!("{field_label} must be above zero")),
                    Err(hint) => field.error = Some(hint),
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.weak(format!(
                "{} cabinet{}",
                ids.len(),
                if ids.len() == 1 { "" } else { "s" }
            ));
            if mixed {
                ui.weak("Mixed");
            }
        });
        if let Some(error) = &field.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        self.drafts.keep_length((draft_id, draft_key), field);
    }

    fn bulk_top_drawer_height(
        &mut self,
        ui: &mut Ui,
        store: &mut Store,
        cabinets: &[&Placed<'_>],
        openings: &std::collections::BTreeMap<EntityId, kaleidoscope_model::Opening>,
    ) {
        let eligible: Vec<_> = cabinets
            .iter()
            .filter_map(|cabinet| {
                let id = *cabinet.opening_ids.first()?;
                let opening = openings.get(&id)?;
                (opening.spec.kind == "drawer").then_some((id, opening.spec.height?))
            })
            .collect();
        if eligible.is_empty() {
            return;
        }
        ui.add_space(SPACE_2);
        inspector::dimension_heading(ui, "Bulk front properties");
        let values: Vec<_> = eligible.iter().map(|(_, height)| *height).collect();
        self.bulk_length_row(
            ui,
            store,
            BulkLengthRow {
                field_label: "Top drawer height",
                key: "opening.height",
                draft_key: "bulk.opening.height",
                command: "opening.set_top_drawer_height_many",
                ids: eligible.iter().map(|(id, _)| *id).collect(),
                values: &values,
            },
        );
    }

    fn bulk_floor_values(&mut self, ui: &mut Ui, store: &mut Store, cabinets: &[&Placed<'_>]) {
        if !cabinets.iter().any(|c| {
            c.cabinet.spec.toe.height > Length::ZERO || c.cabinet.spec.position.y > Length::ZERO
        }) {
            return;
        }
        ui.add_space(SPACE_2);
        inspector::dimension_heading(ui, "Bulk floor properties");
        for (key, field_label, eligible) in [
            (
                "toe.height",
                "Toe height",
                cabinets
                    .iter()
                    .filter(|c| c.cabinet.spec.toe.height > Length::ZERO)
                    .copied()
                    .collect::<Vec<_>>(),
            ),
            (
                "toe.setback",
                "Toe setback",
                cabinets
                    .iter()
                    .filter(|c| c.cabinet.spec.toe.height > Length::ZERO)
                    .copied()
                    .collect::<Vec<_>>(),
            ),
            (
                POSITION_Y,
                "Off floor",
                cabinets
                    .iter()
                    .filter(|c| c.cabinet.spec.position.y > Length::ZERO)
                    .copied()
                    .collect::<Vec<_>>(),
            ),
        ] {
            if eligible.is_empty() {
                continue;
            }
            let values: Vec<_> = eligible
                .iter()
                .map(|c| match key {
                    "toe.height" => c.cabinet.spec.toe.height,
                    "toe.setback" => c.cabinet.spec.toe.setback,
                    _ => c.cabinet.spec.position.y,
                })
                .collect();
            self.bulk_length_row(
                ui,
                store,
                BulkLengthRow {
                    field_label,
                    key,
                    draft_key: match key {
                        "toe.height" => "bulk.toe.height",
                        "toe.setback" => "bulk.toe.setback",
                        _ => "bulk.position.y",
                    },
                    command: "cabinet.set_many",
                    ids: eligible.iter().map(|c| c.id).collect(),
                    values: &values,
                },
            );
        }
    }

    /// Everything a shop sets on an MVP cabinet. Its lengths are fields that commit one undo step each.
    fn cabinet_values(&mut self, ui: &mut Ui, store: &mut Store, cabinet: &Placed<'_>) {
        let spec = &cabinet.cabinet.spec;
        let id = cabinet.id;
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!("{:02}", cabinet.number))
                        .monospace()
                        .weak(),
                );
                ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(&spec.name).heading()).truncate());
                });
            });
        });
        ui.weak(cabinet.run.label());
        ui.add_space(SPACE_2);
        self.cabinet_name(ui, store, id, &spec.name);
        inspector::rule(ui);
        inspector::row(ui, "Type", |ui, label| {
            self.choice_row(ui, store, id, "type", label, &spec.cabinet_type);
        });
        ui.add_space(SPACE_2);
        self.placement_row(ui, store, id, spec.position.x);
        ui.add_space(SPACE_2);
        inspector::dimension_heading(ui, "Dimensions");
        let rows = [
            ("size.width", "Width", spec.size.width),
            ("size.height", "Height", spec.size.height),
            ("size.depth", "Depth", spec.size.depth),
            ("toe.height", "Toe height", spec.toe.height),
            ("toe.setback", "Toe setback", spec.toe.setback),
            (POSITION_Y, "Off floor", spec.position.y),
        ];
        let hide_toe = spec.position.y > Length::ZERO
            && spec.toe.height == Length::ZERO
            && spec.toe.setback == Length::ZERO;
        for (key, label, value) in rows {
            if !hide_toe || !matches!(key, "toe.height" | "toe.setback") {
                inspector::row(ui, label, |ui, label| {
                    self.length_row(ui, store, id, key, Some(value))
                        .labelled_by(label.id);
                });
            }
        }
        ui.add_space(SPACE_1);
        inspector::row(ui, "Top", |ui, label| {
            self.choice_row(ui, store, id, "top", label, &spec.top);
        });
        inspector::row(ui, "Shelves", |ui, label| {
            self.shelves_row(ui, store, id, label, spec.shelves);
        });
    }

    /// A focused text field keeps Cmd+Z for its own text, and an open dropdown keeps Esc to close it.
    fn shortcuts(&mut self, ui: &mut Ui, store: &mut Store) {
        if (self.placement.is_some() || self.view.is_moving() || self.rejected_drop.is_some())
            && !Popup::is_any_open(ui.ctx())
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.cancel_placement(ui);
            self.view.cancel_move();
            self.drag_preview = None;
            self.rejected_drop = None;
            self.drafts.cancel_length();
            self.drafts.cancel_property();
            return;
        }
        if self.view.is_moving() || ui.memory(|m| m.focused().is_some()) {
            return;
        }
        if ui.input(|i| i.key_pressed(Key::Escape)) && self.drafts.cancel_length() {
            return;
        }
        if !Popup::is_any_open(ui.ctx())
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
            && !self.drafts.cancel_property()
        {
            self.tree.select_nothing();
        }
        // Redo first, since Cmd+Z also matches Cmd+Shift+Z.
        for (shortcut, command) in [(REDO, "edit.redo"), (UNDO, "edit.undo")] {
            if self.session.is_enabled(command) && ui.input_mut(|i| i.consume_shortcut(&shortcut)) {
                self.drafts.clear_properties();
                self.run(store, command, Json::Null);
                return;
            }
        }
    }

    /// The job as its document holds it, or as last saved while the document cannot be read.
    fn job(&self) -> Job {
        Job::read(self.session.document()).unwrap_or_else(|_| self.saved.clone())
    }

    fn run(&mut self, store: &mut Store, command: &str, params: Json) {
        if let Err(error) = self.execute_and_save(store, command, params) {
            self.name = self.job().fields.name;
            self.command_error = Some(match error {
                CommandError::BadParams { msg, .. } => msg,
                _ => error.to_string(),
            });
        }
    }

    /// Saves after successful edits, including retries of a failed save. Field editors can handle
    /// command errors locally; storage errors still belong to the open job.
    fn execute_and_save(
        &mut self,
        store: &mut Store,
        command: &str,
        params: Json,
    ) -> Result<(), CommandError> {
        self.session.execute(command, params)?;
        self.command_error = None;
        if kaleidoscope_commands::find(command).is_some_and(|spec| !spec.is_query()) {
            self.save(store);
        }
        Ok(())
    }

    fn save(&mut self, store: &mut Store) {
        let job = match Job::read(self.session.document()) {
            Ok(job) => job,
            Err(error) => {
                self.name.clone_from(&self.saved.fields.name);
                self.save_error = Some(error.to_string());
                return;
            }
        };
        self.name.clone_from(&job.fields.name);
        if job != self.saved {
            if let Err(error) = store.save_job(&job, now_ms()) {
                self.save_error = Some(error.to_string());
                return;
            }
            self.saved = job;
        }
        self.save_error = None;
    }
}

fn shelf_count(text: &str) -> Result<i64, String> {
    let metadata = property("shelves").ok_or_else(|| "no cabinet property `shelves`".to_owned())?;
    let value = text
        .trim()
        .parse::<i64>()
        .map_or_else(|_| Value::Text(text.to_owned()), Value::Int);
    metadata.check(&value)?;
    value
        .as_int()
        .ok_or_else(|| "Shelves must be a whole number".to_owned())
}

/// Every cabinet of the selected Kitchen or run, numbered as the tree numbers them.
fn cabinet_list(ui: &mut Ui, title: &str, cabinets: &[&Placed<'_>]) {
    ui.heading(title);
    let count = cabinets.len();
    ui.weak(format!(
        "{count} cabinet{}",
        if count == 1 { "" } else { "s" }
    ));
    ui.add_space(SPACE_2);
    for cabinet in cabinets {
        let spec = &cabinet.cabinet.spec;
        ui.label(format!("{} {}", cabinet.number, spec.name));
        shell::size_label(ui, [spec.size.width, spec.size.height, spec.size.depth]);
        ui.add_space(SPACE_2);
    }
}

/// A tile per template, two to a row, or the message from a Library that cannot load. Returns the template whose tile was clicked.
fn template_tiles(
    ui: &mut Ui,
    templates: Result<&[CabinetTemplate], LibraryError>,
) -> Option<Uuid> {
    let templates = match templates {
        Ok(templates) => templates,
        Err(e) => {
            ui.colored_label(ui.visuals().error_fg_color, e.to_string());
            return None;
        }
    };
    let width = ((ui.available_width() - SPACE_2) / 2.0).floor();
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(SPACE_2);
        for template in templates {
            if template_tile(ui, template, width).clicked() {
                picked = Some(template.id);
            }
        }
    });
    picked
}

/// A template's front drawn to scale, with its toe, over its name.
fn template_tile(ui: &mut Ui, template: &CabinetTemplate, width: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, TILE_HEIGHT), Sense::click());
    let painter = ui.painter_at(rect);
    let ink = theme::drawing(ui).ink;
    let stroke = Stroke::new(ui.visuals().widgets.noninteractive.bg_stroke.width, ink);

    let area = Rect::from_min_size(
        rect.min + Vec2::splat(SPACE_2),
        vec2(width - 2.0 * SPACE_2, TILE_DRAWING_HEIGHT),
    );
    let size = vec2(inches(template.width), inches(template.height));
    let scale = (area.size() / size).min_elem();
    let front = Rect::from_min_size(
        pos2(
            area.center().x - size.x * scale / 2.0,
            area.bottom() - size.y * scale,
        ),
        size * scale,
    );
    if front.is_finite() {
        painter.rect_stroke(front, CornerRadius::ZERO, stroke, StrokeKind::Middle);
        let toe = front.bottom() - inches(template.toe_height) * scale;
        if toe < front.bottom() {
            painter.hline(front.x_range(), toe, stroke);
        }
    }

    let mut name = LayoutJob::simple(
        template.name.clone(),
        TextStyle::Small.resolve(ui.style()),
        ink,
        area.width(),
    );
    name.halign = Align::Center;
    painter.galley(
        pos2(area.center().x, area.bottom() + SPACE_1),
        painter.layout_job(name),
        ink,
    );
    shell::tile_button(ui, rect, response, &template.name)
}

fn inches(length: Length) -> f32 {
    length.as_inches_f64() as f32
}

fn hardware_warnings(cabinet: &Placed<'_>) -> impl Iterator<Item = String> {
    let hinge = kaleidoscope_library::hinges()
        .ok()
        .and_then(|hinges| hinges.first());
    let slide = kaleidoscope_library::slides()
        .ok()
        .and_then(|slides| slides.first());
    hinge
        .and_then(|hinge| kaleidoscope_report::hinge_warning(&cabinet.front_boxes, hinge))
        .into_iter()
        .chain(
            slide
                .and_then(|slide| kaleidoscope_report::drawer_warning(cabinet, slide))
                .map(str::to_owned),
        )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use kaleidoscope_doc::{Op, Value};
    use kaleidoscope_model::Cabinet;

    use super::*;
    use crate::store::TempDb;

    /// Runs `command` as the UI does, then reads back the cabinets the store holds.
    fn run(
        job: &mut OpenJob,
        store: &mut Store,
        command: &str,
        params: Json,
    ) -> BTreeMap<EntityId, Cabinet> {
        job.run(store, command, params);
        assert_eq!(job.command_error, None, "{command}");
        assert_eq!(job.save_error, None, "{command}");
        store.job(job.saved.id.uuid()).unwrap().cabinets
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

        let reopened = OpenJob::open(&mut store, job.saved.id.uuid()).unwrap();
        assert_eq!(reopened.job().cabinets, BTreeMap::from([(id, wide)]));
        assert_eq!(
            reopened.session.document().get(id).unwrap().parent,
            Some(reopened.saved.room.id),
            "the cabinet reopens in the job's Kitchen"
        );
    }

    #[test]
    fn an_exact_move_only_saves_x_and_undoes_once_without_changing_manufacturing() {
        let db = TempDb::new();
        let mut store = Store::open(&db.0).unwrap();
        let kitchen = Uuid::from_u128(1);
        store
            .create_job(kitchen, "Kitchen with a tall pantry", 1_000)
            .unwrap();
        let mut ids = (10..).map(EntityId::from_u128);
        let mut fixture = Session::open(
            store.job(kitchen).unwrap().document().unwrap(),
            Box::new(move || ids.next().unwrap()),
        );
        let catalog = cabinet_templates().unwrap();
        let [base, tall, moving, neighbour] = [
            "Base, 1 door",
            "Tall pantry",
            "Wall, 1 door",
            "Wall, 2 doors",
        ]
        .map(|name| {
            let template = catalog.iter().find(|t| t.name == name).unwrap();
            let result = fixture
                .execute("cabinet.create", json!({"template": template.id}))
                .unwrap();
            serde_json::from_value::<EntityId>(result["id"].clone()).unwrap()
        });
        let mut before = Job::read(fixture.document()).unwrap();
        // A nonzero Z makes resetting the back coordinate to the wall origin observable.
        before.cabinets.get_mut(&moving).unwrap().spec.position.z = Length::from_nm(396_875);
        store.save_job(&before, 2_000).unwrap();
        let summaries = store.jobs().unwrap();
        let mut opened = OpenJob::open(&mut store, kitchen).unwrap();

        const DESTINATION: i64 = 2_744_787_500; // 108 1/16"
        let destination = json!({"id": moving, "x": DESTINATION});
        let blocked = json!({"id": moving, "x": 609_600_000});
        for (proposal, blocker) in [
            (json!({"id": moving, "x": 152_400_000}), Json::Null), // Fits above the base.
            (
                blocked.clone(),
                json!({"kind": "cabinet", "id": tall, "name": "Tall pantry"}),
            ),
            (destination.clone(), Json::Null), // On the other side of the tall pantry.
        ] {
            assert_eq!(
                opened
                    .session
                    .execute("cabinet.preview_move", proposal)
                    .unwrap(),
                json!({"blocker": blocker})
            );
        }
        opened.run(&mut store, "cabinet.move", blocked);
        assert_eq!(
            opened.command_error.as_deref(),
            Some("the cabinet would overlap Tall pantry")
        );
        assert_eq!(opened.job(), before);
        assert_eq!(store.job(kitchen).unwrap(), before);
        assert_eq!(store.jobs().unwrap(), summaries, "no job timestamp write");
        assert_eq!(opened.session.revision(), 0);
        assert!(!opened.session.can_undo());
        assert!(opened.session.journal.is_empty());

        let manufacturing = |session: &mut Session| {
            let job = Job::read(session.document()).unwrap();
            let numbered: Vec<_> = layout(&job.cabinets, &job.openings)
                .iter()
                .map(|p| (p.id, p.number))
                .collect();
            let parts = session
                .execute("cabinet.parts", json!({"id": moving}))
                .unwrap();
            let scope = json!({"ids": [base, tall, moving, neighbour]});
            let panels = session.execute("report.panels", scope.clone()).unwrap();
            let hardware = session.execute("report.hardware", scope).unwrap();
            (numbered, parts, panels, hardware)
        };
        let original_output = manufacturing(&mut opened.session);
        assert_eq!(
            original_output.0,
            [(base, 1), (tall, 2), (moving, 3), (neighbour, 4)]
        );
        for lines in [
            &original_output.1["parts"],
            &original_output.2["lines"],
            &original_output.3["lines"],
        ] {
            assert!(!lines.as_array().unwrap().is_empty());
        }

        let mut moved = before.clone();
        moved.cabinets.get_mut(&moving).unwrap().spec.position.x = Length::from_nm(DESTINATION);
        let restore_writes = db.refuse_job_saves();
        opened.run(&mut store, "cabinet.move", destination.clone());
        let save_error = opened.save_error.clone();
        assert_eq!(
            save_error.as_deref(),
            Some("job database error: fixture refuses writes")
        );
        assert_eq!(opened.command_error, None);
        assert_eq!(opened.job(), moved);
        assert_eq!(store.job(kitchen).unwrap(), before);
        assert_eq!(opened.session.revision(), 1);
        restore_writes();

        opened.run(&mut store, "cabinet.preview_move", destination.clone());
        assert_eq!(opened.command_error, None);
        assert_eq!(opened.save_error, save_error);
        assert_eq!(
            store.job(kitchen).unwrap(),
            before,
            "a clear preview must not retry the save"
        );
        opened.run(&mut store, "cabinet.move", destination);
        assert_eq!(opened.command_error, None);
        assert_eq!(opened.save_error, None);
        assert_eq!(
            store.job(kitchen).unwrap(),
            moved,
            "the same placement must retry the save"
        );
        assert_eq!(manufacturing(&mut opened.session), original_output);
        assert_eq!(opened.session.revision(), 1);
        assert_eq!(
            run(&mut opened, &mut store, "edit.undo", Json::Null),
            before.cabinets
        );
        assert!(!opened.session.can_undo(), "one move, one undo step");
        assert_eq!(
            run(&mut opened, &mut store, "edit.redo", Json::Null),
            moved.cabinets
        );

        drop(opened);
        drop(store);
        let mut store = Store::open(&db.0).unwrap();
        let mut reopened = OpenJob::open(&mut store, kitchen).unwrap();
        assert_eq!(reopened.job(), moved);
        assert_eq!(manufacturing(&mut reopened.session), original_output);
        assert!(!reopened.session.can_undo());
        assert!(!reopened.session.can_redo());
    }

    #[test]
    fn rejected_move_does_not_save_an_earlier_unsaved_edit() {
        let db = TempDb::new();
        let mut store = Store::open(&db.0).unwrap();
        let kitchen = Uuid::from_u128(1);
        store.create_job(kitchen, "Smith kitchen", 1_000).unwrap();
        let moving = EntityId::from_u128(10);
        let tall = EntityId::from_u128(11);
        let templates = cabinet_templates().unwrap();
        let cabinet =
            |name: &str| Cabinet::from_template(templates.iter().find(|t| t.name == name).unwrap());
        let mut saved = store.job(kitchen).unwrap();
        let mut pantry = cabinet("Tall pantry");
        pantry.spec.position.x = Length::from_nm(609_600_000);
        saved.cabinets = BTreeMap::from([(moving, cabinet("Base, 1 door")), (tall, pantry)]);
        store.save_job(&saved, 2_000).unwrap();
        let summaries = store.jobs().unwrap();
        let mut opened = OpenJob::open(&mut store, kitchen).unwrap();

        let restore_writes = db.refuse_job_saves();
        let rename = json!({"name": "Pending kitchen"});
        opened.run(&mut store, "job.set", rename.clone());
        let save_error = opened.save_error.clone();
        assert_eq!(
            save_error.as_deref(),
            Some("job database error: fixture refuses writes")
        );
        assert_eq!(opened.command_error, None);
        let mut pending = saved.clone();
        pending.fields.name = "Pending kitchen".into();
        assert_eq!(opened.job(), pending);
        assert_eq!(store.job(kitchen).unwrap(), saved);
        let revision = opened.session.revision();
        let journal = opened.session.journal.clone();
        let proposal = json!({"id": moving, "x": 609_600_000});
        let blocker = Some("the cabinet would overlap Tall pantry");

        opened.run(&mut store, "cabinet.move", proposal.clone());
        assert_eq!(opened.command_error.as_deref(), blocker);
        assert_eq!(opened.save_error, save_error);
        restore_writes();

        opened.run(&mut store, "cabinet.move", proposal.clone());
        assert_eq!(
            store.job(kitchen).unwrap(),
            saved,
            "a reject must not retry the pending save"
        );
        assert_eq!(opened.command_error.as_deref(), blocker);
        assert_eq!(opened.save_error, save_error);
        opened.run(&mut store, "cabinet.preview_move", proposal);
        assert_eq!(opened.command_error, None);
        assert_eq!(opened.save_error, save_error);
        assert_eq!(
            store.job(kitchen).unwrap(),
            saved,
            "a preview must not retry the pending save"
        );
        assert_eq!(store.jobs().unwrap(), summaries, "no job timestamp write");
        assert_eq!(opened.job(), pending);
        assert_eq!(opened.session.revision(), revision);
        assert_eq!(opened.session.journal, journal);
        assert_eq!(opened.session.undo_label(), Some("Rename job"));

        opened.run(&mut store, "job.set", rename);
        assert_eq!(opened.command_error, None);
        assert_eq!(opened.save_error, None);
        assert_eq!(
            store.job(kitchen).unwrap(),
            pending,
            "the same name must retry the save"
        );
        assert_eq!(opened.session.revision(), revision);
    }

    /// The app embeds a Library that loads, so a broken one reaches the tiles only here.
    #[test]
    fn a_library_that_cannot_load_shows_its_message_in_place_of_the_tiles() {
        let error = LibraryError {
            entry: "base",
            msg: "missing field `width`".into(),
        };
        let tiles = Harness::new_ui(|ui| {
            template_tiles(ui, Err(error.clone()));
        });
        assert!(
            tiles
                .query_by_label("Library entry `base`: missing field `width`")
                .is_some()
        );
    }

    #[test]
    fn a_job_holding_a_cabinet_that_cannot_be_read_is_reported_and_not_saved() {
        let mut store = Store::open(Path::new(":memory:")).unwrap();
        let mut job = OpenJob::create(&mut store).unwrap();
        let template = cabinet_templates().unwrap().first().unwrap();
        run(
            &mut job,
            &mut store,
            "cabinet.create",
            json!({ "template": template.id }),
        );
        let saved = store.job(job.saved.id.uuid()).unwrap();
        let (&id, _) = saved.cabinets.first_key_value().unwrap();
        job.session
            .apply_remote(&[Op::Set {
                id,
                key: "size.width".into(),
                old: Some(Value::Length(template.width)),
                new: Some(Value::Text("wide".into())),
            }])
            .unwrap();

        job.run(&mut store, "job.set", json!({ "name": "Smith kitchen" }));

        assert_eq!(job.command_error, None);
        assert_eq!(job.save_error, Some(format!("cabinet {id} cannot be read")));
        assert_eq!(store.job(saved.id.uuid()).unwrap(), saved);
    }
}
