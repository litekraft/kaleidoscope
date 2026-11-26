//! One open job, edited through its session's commands and saved after every change.

mod openings;
mod tree;

use std::collections::BTreeMap;

use eframe::egui::text::LayoutJob;
use eframe::egui::text_selection::CCursorRange;
use eframe::egui::{
    self, Align, Area, Button, ComboBox, CornerRadius, Frame, Key, KeyboardShortcut, Modifiers,
    Order, Popup, Rect, Response, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit,
    TextStyle, Ui, Vec2, pos2, vec2,
};
use eframe::egui_wgpu::RenderState;
use kaleidoscope_commands::Session;
use kaleidoscope_core::Length;
use kaleidoscope_doc::{EntityId, Value};
use kaleidoscope_library::{CabinetTemplate, LibraryError, cabinet_templates};
use kaleidoscope_model::{Band, Job, Placed, PropertyKind, Status, layout, property};
use kaleidoscope_report::panel_lines;
use serde_json::{Value as Json, json};
use uuid::Uuid;

use crate::jobs::now_ms;
use crate::shell;
use crate::store::Store;
use crate::theme::{self, SPACE_1, SPACE_2, SPACE_3};
use crate::view3d::View3d;

use self::tree::{Node, Tree};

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

pub struct OpenJob {
    session: Session,
    /// What the store holds, so only real changes are written.
    saved: Job,
    /// The name field's text, committed as one edit when the field loses focus.
    name: String,
    /// Focuses the name field with its text selected on the next frame, so a new job is named by typing.
    rename: bool,
    /// The cabinet's name field's text, committed as one edit when the field loses focus.
    cabinet_name: String,
    /// Focuses the cabinet's name field with its text selected on the next frame.
    cabinet_name_rename: bool,
    /// The length fields' text, per cabinet and property, so a typed expression survives re-rendering until it commits or is put back.
    lengths: BTreeMap<(EntityId, &'static str), LengthField>,
    /// The length field being edited, so Esc puts it back even once it has lost focus by then.
    focused_length: Option<(EntityId, &'static str)>,
    cabinet_type: Option<PropertyDraft>,
    top: Option<PropertyDraft>,
    shelves: Option<PropertyDraft>,
    error: Option<String>,
    tree: Tree,
    inspector_selection: Option<Node>,
    view: View3d,
    panels_open: bool,
}

/// One length field's text: what was typed, and why it did not commit while it was invalid.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LengthField {
    text: String,
    error: Option<String>,
    /// The stored value the text started from, so an undo or redo puts the display form back.
    stored: Option<Length>,
}

impl LengthField {
    fn new(stored: Option<Length>) -> Self {
        LengthField {
            text: stored.map_or_else(String::new, |length| length.to_string()),
            error: None,
            stored,
        }
    }

    fn reset(&mut self, stored: Option<Length>) {
        *self = LengthField::new(stored);
    }
}

struct PropertyDraft {
    id: EntityId,
    stored: String,
    text: String,
    focused: bool,
}

impl PropertyDraft {
    fn field<'a>(
        draft: &'a mut Option<Self>,
        ui: &Ui,
        id: EntityId,
        key: &'static str,
        stored: &str,
    ) -> (egui::Id, &'a mut Self) {
        let field_id = ui.make_persistent_id((id, key));
        if draft
            .as_ref()
            .is_none_or(|d| d.id != id || d.stored != stored)
        {
            *draft = None;
            if let Some(mut state) = TextEdit::load_state(ui.ctx(), field_id) {
                state.clear_undoer();
                state.store(ui.ctx(), field_id);
            }
        }
        let draft = draft.get_or_insert_with(|| Self {
            id,
            stored: stored.to_owned(),
            text: stored.to_owned(),
            focused: false,
        });
        (field_id, draft)
    }

    fn take_departing(draft: &mut Option<Self>, selection: Option<Node>) -> Option<Self> {
        if draft
            .as_ref()
            .is_some_and(|d| selection != Some(Node::Cabinet(d.id)))
        {
            draft.take()
        } else {
            None
        }
    }

    fn changed(&self) -> bool {
        self.text != self.stored
    }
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
            cabinet_name: "".to_string(),
            cabinet_name_rename: false,
            saved,
            lengths: BTreeMap::new(),
            focused_length: None,
            cabinet_type: None,
            top: None,
            shelves: None,
            error: None,
            tree: Tree::default(),
            inspector_selection: None,
            view: View3d::default(),
            panels_open: false,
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
        self.shortcuts(ui, store);
        let mut open = true;
        let job = self.job();
        let placed = layout(&job.cabinets, &job.openings);
        shell::side_panel(ui, "job_fields", |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add(Button::new("‹ Jobs").frame_when_inactive(false))
                    .clicked()
                {
                    open = false;
                }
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
            let selection = if open { self.tree.selection() } else { None };
            self.finish_departing_drafts(store, selection);
            egui::CentralPanel::default()
                .frame(Frame::new())
                .show(ui, |ui| {
                    let mut scroll = ScrollArea::vertical().auto_shrink(false);
                    let selection = self.tree.selection();
                    if self.inspector_selection != selection {
                        scroll = scroll.vertical_scroll_offset(0.0);
                        self.inspector_selection = selection;
                    }
                    scroll.show(ui, |ui| self.inspector(ui, store, &job, &placed));
                });
        });
        // Read after the side panel, so a cabinet added there shows in this frame.
        let job = self.job();
        let current_placed = layout(&job.cabinets, &job.openings);
        let work_area = ui.max_rect();
        egui::Panel::bottom("panels_ribbon")
            .frame(Frame::new())
            .show(ui, |ui| self.panels(ui, &current_placed, work_area));
        let selection = self.tree.selection();
        let tinted = current_placed
            .iter()
            .filter(|cabinet| selection.is_some_and(|node| node.includes_cabinet(cabinet)))
            .map(|cabinet| cabinet.id)
            .collect();
        shell::canvas(ui, |ui| {
            let picked = self
                .view
                .ui(ui, render_state, &job.cabinets, &job.openings, &tinted);
            if let Some(picked) = picked {
                match picked.and_then(|id| current_placed.iter().find(|c| c.id == id)) {
                    Some(cabinet) => self.tree.reveal_cabinet(cabinet),
                    None => self.tree.select_nothing(),
                }
                ui.ctx().request_repaint();
            }
            if job.cabinets.is_empty() {
                shell::empty_state(ui, None, "Pick a template to add a cabinet");
            }
        });
        open
    }

    fn panels(&mut self, ui: &mut Ui, placed: &[Placed<'_>], mut work_area: Rect) {
        let selection = self.tree.selection();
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
        let warnings: usize = parts.iter().map(|(_, parts)| parts.warnings.len()).sum();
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
        ui.horizontal(|ui| {
            for (label, cabinet) in [("‹ Previous cabinet", previous), ("Next cabinet ›", next)]
            {
                if ui
                    .add_enabled(cabinet.is_some(), Button::new(label))
                    .clicked()
                    && let Some(cabinet) = cabinet
                {
                    self.tree.reveal_cabinet(cabinet);
                    ui.ctx().request_repaint();
                }
            }
            let verb = if self.panels_open { "Close" } else { "Open" };
            let toggle = ui
                .add(Button::new(&label).truncate())
                .on_hover_text(format!("{label}\n{verb} panels table"));
            if toggle.clicked() {
                self.panels_open = !self.panels_open;
            }
            ui.ctx().accesskit_node_builder(toggle.id, |node| {
                node.set_expanded(self.panels_open);
            });
        });
        if self.panels_open {
            work_area.max.y -= ui.min_rect().height();
            let frame = Frame::popup(ui.style());
            let margin = frame.total_margin().sum();
            let width = 720.0_f32.min(work_area.width()) - margin.x;
            let height = 400.0_f32.min(work_area.height()) - margin.y;
            if width <= 0.0 || height <= 0.0 {
                return;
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
                            .max_height(height)
                            .show(ui, |ui| {
                                ui.heading("All panels 3/4\" plywood. Length runs with the grain.");
                                for (number, parts) in &parts {
                                    for warning in &parts.warnings {
                                        ui.colored_label(
                                            ui.visuals().warn_fg_color,
                                            format!("Cabinet {number}: {warning}"),
                                        );
                                    }
                                }
                                egui::Grid::new("panels_table")
                                    .striped(true)
                                    .show(ui, |ui| {
                                        let has_cabinets = selected.len() > 1;
                                        for heading in ["Part", "Qty", "Length", "Width", "Band"] {
                                            ui.strong(heading);
                                        }
                                        if has_cabinets {
                                            ui.strong("Cabinets");
                                        }
                                        ui.end_row();
                                        for line in &lines {
                                            ui.label(&line.part);
                                            ui.label(line.qty.to_string());
                                            ui.label(
                                                RichText::new(line.length.to_string()).monospace(),
                                            )
                                            .on_hover_text(line.length.to_exact_string());
                                            ui.label(
                                                RichText::new(line.width.to_string()).monospace(),
                                            )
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
                            });
                    });
                });
        }
    }

    /// The inspector under the tree, showing whatever its one selected node holds.
    fn inspector(&mut self, ui: &mut Ui, store: &mut Store, job: &Job, placed: &[Placed<'_>]) {
        ui.add_space(SPACE_3);
        match self.tree.selection() {
            None => self.nothing(ui, store),
            Some(Node::Kitchen) => {
                cabinet_list(ui, &job.room.name, &placed.iter().collect::<Vec<_>>())
            }
            Some(Node::Run(run)) => cabinet_list(
                ui,
                run.label(),
                &placed.iter().filter(|c| c.run == run).collect::<Vec<_>>(),
            ),
            Some(Node::Cabinet(id)) => match placed.iter().find(|c| c.id == id) {
                Some(cabinet) => {
                    self.cabinet_values(ui, store, cabinet);
                    self.openings(ui, store, id);
                }
                None => self.nothing(ui, store),
            },
            Some(Node::Box(_)) => {
                ui.heading("Box");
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
        ui.add_space(SPACE_3);
        self.add_cabinet(ui, store);
        if let Some(error) = &self.error {
            ui.add_space(SPACE_2);
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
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
        label: &str,
        stored: Option<Length>,
    ) {
        let is_opening = key == OPENING_HEIGHT;
        let label_response = ui.weak(label);
        let mut field = self
            .lengths
            .entry((id, key))
            .or_insert_with(|| LengthField::new(stored))
            .clone();
        if field.stored != stored {
            field.reset(stored);
        }
        ui.vertical(|ui| {
            let mut edit = TextEdit::singleline(&mut field.text)
                .id(ui.make_persistent_id((id, key)))
                .desired_width(f32::INFINITY);
            if field.error.is_some() {
                edit = edit.text_color(ui.visuals().error_fg_color);
            }
            if is_opening {
                edit = edit.hint_text("Equal share");
            }
            let response = ui.add(edit).labelled_by(label_response.id);
            let response = if let Some(length) = stored {
                response.on_hover_text(length.to_exact_string())
            } else {
                response
            };
            if response.has_focus() {
                let editing = (id, key);
                // Esc is handled in `shortcuts`, since focus is already gone when the field sees it.
                self.focused_length = Some(editing);
            } else if self.focused_length == Some((id, key)) {
                self.focused_length = None;
            }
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
                    Ok(parsed) => {
                        field.reset(parsed);
                        if parsed != stored {
                            if is_opening {
                                self.run(store, "opening.set", json!({ "id": id, "height": parsed }));
                            } else if let Some(length) = parsed {
                                self.run(store, "cabinet.set", json!({ "id": id, "key": key, "value": { "length": length.nm() } }));
                            }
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
        });
        self.lengths.insert((id, key), field);
    }

    fn status(&mut self, ui: &mut Ui, store: &mut Store) {
        let current = self.job().fields.status;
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
        ui.weak("Add a cabinet");
        if let Some(template) = template_tiles(ui, cabinet_templates()) {
            self.run(store, "cabinet.create", json!({ "template": template }));
        }
    }

    fn cabinet_name(&mut self, ui: &mut Ui, store: &mut Store, id: EntityId, name: &str) {
        let field_id = ui.make_persistent_id("cabinet_name");
        if !ui.memory(|m| m.focused() == Some(field_id)) {
            self.cabinet_name = name.to_owned();
        }
        let label = ui.weak("Name");
        let mut field = TextEdit::singleline(&mut self.cabinet_name)
            .id(field_id)
            .desired_width(f32::INFINITY)
            .show(ui);
        if std::mem::take(&mut self.cabinet_name_rename) {
            field.response.request_focus();
            field
                .state
                .cursor
                .set_char_range(Some(CCursorRange::select_all_str(&self.cabinet_name)));
            field.state.store(ui.ctx(), field.response.id);
        }
        let response = field.response.response.labelled_by(label.id);
        if self.cabinet_name != name
            && (response.lost_focus() || ui.input(|i| i.key_pressed(Key::Enter)))
        {
            self.run(
                store,
                "cabinet.set",
                json!({"id": id, "key": "name", "value": {"text": self.cabinet_name}}),
            );
        }
    }

    fn finish_departing_drafts(&mut self, store: &mut Store, selection: Option<Node>) {
        for (key, departing) in [
            (
                "type",
                PropertyDraft::take_departing(&mut self.cabinet_type, selection),
            ),
            (
                "top",
                PropertyDraft::take_departing(&mut self.top, selection),
            ),
        ] {
            if let Some(draft) = departing
                && draft.changed()
            {
                self.set_choice(store, draft.id, key, &draft.text);
            }
        }
        if let Some(shelves) = PropertyDraft::take_departing(&mut self.shelves, selection)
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
        label: &str,
        stored: &str,
    ) {
        let slot = match key {
            "type" => &mut self.cabinet_type,
            "top" => &mut self.top,
            _ => return,
        };
        let label = ui.weak(label);
        if slot.is_some() {
            let (field_id, draft) = PropertyDraft::field(slot, ui, id, key, stored);
            let starting = !draft.focused;
            if starting {
                ui.memory_mut(|m| m.request_focus(field_id));
            }
            let mut field = TextEdit::singleline(&mut draft.text)
                .id(field_id)
                .desired_width(f32::INFINITY)
                .show(ui);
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
            let menu = ComboBox::from_id_salt((id, key))
                .width(ui.available_width())
                .selected_text(display(stored))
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
        ui.end_row();
    }

    fn set_choice(&mut self, store: &mut Store, id: EntityId, key: &str, text: &str) {
        self.run(
            store,
            "cabinet.set",
            json!({"id": id, "key": key, "value": {"text": text}}),
        );
    }

    fn shelves_row(&mut self, ui: &mut Ui, store: &mut Store, id: EntityId, stored: u8) {
        let label = ui.weak("Shelves");
        let committed = ui
            .vertical(|ui| {
                let (field_id, draft) =
                    PropertyDraft::field(&mut self.shelves, ui, id, "shelves", &stored.to_string());
                let field = ui
                    .add(
                        TextEdit::singleline(&mut draft.text)
                            .id(field_id)
                            .desired_width(f32::INFINITY),
                    )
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
            self.shelves = None;
            self.set_shelves(store, id, value);
        }
        ui.end_row();
    }

    fn set_shelves(&mut self, store: &mut Store, id: EntityId, value: i64) {
        self.run(
            store,
            "cabinet.set",
            json!({"id": id, "key": "shelves", "value": {"int": value}}),
        );
    }

    /// Everything a shop sets on an MVP cabinet. Its lengths are fields that commit one undo step each.
    fn cabinet_values(&mut self, ui: &mut Ui, store: &mut Store, cabinet: &Placed<'_>) {
        let spec = &cabinet.cabinet.spec;
        let id = cabinet.id;
        ui.heading(format!("{} {}", cabinet.number, spec.name));
        ui.weak(cabinet.run.label());
        ui.add_space(SPACE_2);
        self.cabinet_name(ui, store, id, &spec.name);
        let rows = [
            ("size.width", "Width", spec.size.width),
            ("size.height", "Height", spec.size.height),
            ("size.depth", "Depth", spec.size.depth),
            ("toe.height", "Toe height", spec.toe.height),
            ("toe.setback", "Toe setback", spec.toe.setback),
            ("elevation", "Off floor", spec.elevation),
        ];
        let hide_toe = spec.elevation > Length::ZERO
            && spec.toe.height == Length::ZERO
            && spec.toe.setback == Length::ZERO;
        egui::Grid::new("cabinet_inspector")
            .num_columns(2)
            .spacing(vec2(SPACE_2, SPACE_1))
            .show(ui, |ui| {
                self.choice_row(ui, store, id, "type", "Type", &spec.cabinet_type);
                for (key, label, value) in rows {
                    if !hide_toe || !matches!(key, "toe.height" | "toe.setback") {
                        self.length_row(ui, store, id, key, label, Some(value));
                        ui.end_row();
                    }
                }
                self.choice_row(ui, store, id, "top", "Top", &spec.top);
                self.shelves_row(ui, store, id, spec.shelves);
            });
    }

    /// A focused text field keeps Cmd+Z for its own text, and an open dropdown keeps Esc to close it.
    fn shortcuts(&mut self, ui: &mut Ui, store: &mut Store) {
        if ui.memory(|m| m.focused().is_some()) {
            return;
        }
        if ui.input(|i| i.key_pressed(Key::Escape))
            && let Some(editing) = self.focused_length.take()
            && let Some(field) = self.lengths.get_mut(&editing)
        {
            let stored = field.stored;
            field.reset(stored);
            return;
        }
        if !Popup::is_any_open(ui.ctx())
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            // egui has already surrendered focus in response to Escape.
            if self
                .cabinet_type
                .as_ref()
                .is_some_and(|draft| draft.focused)
            {
                self.cabinet_type = None;
            } else if self.top.as_ref().is_some_and(|draft| draft.focused) {
                self.top = None;
            } else if self.shelves.as_ref().is_some_and(|draft| draft.focused) {
                self.shelves = None;
            } else {
                self.tree.select_nothing();
            }
        }
        // Redo first, since Cmd+Z also matches Cmd+Shift+Z.
        for (shortcut, command) in [(REDO, "edit.redo"), (UNDO, "edit.undo")] {
            if self.session.is_enabled(command) && ui.input_mut(|i| i.consume_shortcut(&shortcut)) {
                self.cabinet_type = None;
                self.top = None;
                self.shelves = None;
                self.run(store, command, Json::Null);
                return;
            }
        }
    }

    /// The job as its document holds it, or as last saved while the document cannot be read.
    fn job(&self) -> Job {
        Job::read(self.session.document()).unwrap_or_else(|_| self.saved.clone())
    }

    /// Runs a command, saves the job if it changed and shows its fields as they now are.
    fn run(&mut self, store: &mut Store, command: &str, params: Json) {
        self.error = self
            .session
            .execute(command, params)
            .err()
            .map(|e| e.to_string());
        match Job::read(self.session.document()) {
            Ok(job) => {
                self.name = job.fields.name.clone();
                if job != self.saved {
                    match store.save_job(&job, now_ms()) {
                        Ok(()) => self.saved = job,
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
            }
            Err(e) => {
                self.name = self.saved.fields.name.clone();
                self.error = Some(format!("{e}, so the job is not saved"));
            }
        }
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use kaleidoscope_doc::{Op, Value};
    use kaleidoscope_model::Cabinet;

    use super::*;

    /// Runs `command` as the UI does, then reads back the cabinets the store holds.
    fn run(
        job: &mut OpenJob,
        store: &mut Store,
        command: &str,
        params: Json,
    ) -> BTreeMap<EntityId, Cabinet> {
        job.run(store, command, params);
        assert_eq!(job.error, None, "{command}");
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

        assert_eq!(
            job.error,
            Some(format!(
                "cabinet {id} cannot be read, so the job is not saved"
            ))
        );
        assert_eq!(store.job(saved.id.uuid()).unwrap(), saved);
    }
}
