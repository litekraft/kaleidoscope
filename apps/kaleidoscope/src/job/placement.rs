//! Exact entry is a draft until Place or Enter dispatches the move.

use eframe::egui::text::LayoutJob;
use eframe::egui::{
    Align, Align2, Button, Frame, Id, Key, Label, Layout, TextEdit, TextFormat, TextStyle, Ui,
    UiBuilder, vec2,
};
use kaleidoscope_commands::{CommandError, PlacementBlocker};
use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;
use kaleidoscope_model::{Bounds, Room};
use serde::Deserialize;
use serde_json::json;

use crate::store::Store;
use crate::theme::{SPACE_2, inspector};
use crate::view3d::{Placement, PlacementMark};

use super::{Node, OpenJob};

pub(super) struct PlacementDraft {
    id: EntityId,
    field_id: Id,
    stored: Length,
    text: String,
    preview: Option<Preview>,
}

pub(super) struct Preview {
    x: Length,
    blocker: Option<PlacementBlocker>,
}

impl Preview {
    pub(super) fn in_view(&self, mut bounds: Bounds, room: &Room) -> Placement {
        bounds.min[0] = self.x;
        let blocker = match self.blocker.as_ref() {
            Some(PlacementBlocker::Cabinet { id, .. }) => Some(PlacementMark::Cabinet(*id)),
            Some(PlacementBlocker::Reservation { id, .. }) => {
                room.reservations
                    .get(id)
                    .map(|r| PlacementMark::Reservation {
                        run: r.run,
                        start: r.start_x,
                        end: r.end_x,
                    })
            }
            Some(PlacementBlocker::LeftWallEnd) => Some(PlacementMark::WallEnd(Length::ZERO)),
            Some(PlacementBlocker::RightWallEnd { x }) => Some(PlacementMark::WallEnd(*x)),
            None => None,
        };
        Placement { bounds, blocker }
    }
}

#[derive(Deserialize)]
struct MoveCheck {
    blocker: Option<PlacementBlocker>,
}

impl OpenJob {
    pub(super) fn placement_row(
        &mut self,
        ui: &mut Ui,
        store: &mut Store,
        id: EntityId,
        stored: Length,
    ) {
        const PLACE_WIDTH: f32 = 44.0;
        let unsaved = self
            .saved
            .cabinets
            .get(&id)
            .is_none_or(|c| c.spec.position.x != stored);
        let initial = position_text(stored);
        let field_id = ui.make_persistent_id((id, "exact_placement"));
        let mut draft = self
            .placement
            .take()
            .and_then(|draft| {
                if draft.id == id && draft.stored == stored {
                    Some(draft)
                } else {
                    draft.discard(ui);
                    None
                }
            })
            .unwrap_or_else(|| PlacementDraft {
                id,
                field_id,
                stored,
                text: initial.clone(),
                preview: None,
            });
        let label = ui.weak("Left edge from wall").on_hover_text(
            "Distance from the left wall end. Enter or Place to commit; Esc to cancel.",
        );
        let submit = ui
            .horizontal(|ui| {
                let width = ui.available_width() - PLACE_WIDTH - ui.spacing().item_spacing.x;
                let field = ui
                    .add(
                        inspector::number(&mut draft.text)
                            .id(field_id)
                            .desired_width(width)
                            .align(Align2::LEFT_CENTER),
                    )
                    .labelled_by(label.id)
                    .on_hover_text(stored.to_exact_string());
                let place = ui.add_enabled(
                    draft.text != initial || unsaved,
                    Button::new("Place").min_size(vec2(PLACE_WIDTH, 0.0)),
                );
                if place.clicked() {
                    place.surrender_focus();
                    true
                } else {
                    field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
                }
            })
            .inner;
        let edited = draft.text != initial;
        if edited || (unsaved && submit) {
            let destination = if edited {
                Length::parse_coordinate(&draft.text)
            } else {
                Ok(stored)
            };
            match destination.and_then(|x| self.update_placement(store, id, x, submit)) {
                Ok(None) => {
                    draft.discard(ui);
                    ui.ctx().request_repaint();
                }
                Ok(Some(preview)) => {
                    draft.preview = Some(preview);
                    self.placement = Some(draft);
                }
                Err(error) => {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                    draft.preview = None;
                    self.placement = Some(draft);
                }
            }
        }
        if unsaved {
            ui.colored_label(ui.visuals().error_fg_color, "Position not saved");
        }
        inspector::rule(ui);
    }

    fn update_placement(
        &mut self,
        store: &mut Store,
        id: EntityId,
        x: Length,
        submit: bool,
    ) -> Result<Option<Preview>, String> {
        let params = json!({"id": id, "x": x});
        let blocker = if submit {
            match self.execute_and_save(store, "cabinet.move", params) {
                Ok(()) => return Ok(None),
                Err(CommandError::PlacementBlocked(blocker)) => Some(blocker),
                Err(error) => return Err(error.to_string()),
            }
        } else {
            let result = self
                .session
                .execute("cabinet.preview_move", params)
                .map_err(|e| e.to_string())?;
            serde_json::from_value::<MoveCheck>(result)
                .map_err(|e| e.to_string())?
                .blocker
        };
        Ok(Some(Preview { x, blocker }))
    }

    pub(super) fn cancel_placement(&mut self, ui: &Ui) {
        if let Some(draft) = self.placement.take() {
            draft.discard(ui);
        }
    }
}

impl PlacementDraft {
    pub(super) fn belongs_to(&self, selection: Option<Node>) -> bool {
        selection == Some(Node::Cabinet(self.id))
    }

    pub(super) fn preview(&self, selection: Option<Node>) -> Option<&Preview> {
        self.preview.as_ref().filter(|_| self.belongs_to(selection))
    }

    fn discard(self, ui: &Ui) {
        ui.memory_mut(|memory| memory.surrender_focus(self.field_id));
        if let Some(mut state) = TextEdit::load_state(ui.ctx(), self.field_id) {
            state.clear_undoer();
            state.store(ui.ctx(), self.field_id);
        }
    }
}

pub(super) fn readout(ui: &mut Ui, preview: &Preview) {
    let area = ui.max_rect().shrink(SPACE_2);
    ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
        Frame::popup(ui.style()).show(ui, |ui| {
            let row = ui.horizontal(|ui| {
                ui.strong("Proposed position");
                let font = TextStyle::Monospace.resolve(ui.style());
                let ink = ui.visuals().text_color();
                // Fit the full signed inch range of a Length, with room for a mixed fraction.
                let (size, sign) = ui.fonts_mut(|fonts| {
                    let size = fonts
                        .layout_no_wrap("-000000000000 00/00″".into(), font.clone(), ink)
                        .size();
                    (size, fonts.glyph_width(&font, '-'))
                });
                let value = position_text(preview.x);
                let mut text = LayoutJob::default();
                text.append(
                    &value,
                    if value.starts_with('-') { 0.0 } else { sign },
                    TextFormat::simple(font, ink),
                );
                ui.allocate_ui_with_layout(size, Layout::top_down_justified(Align::Min), |ui| {
                    ui.add(Label::new(text).extend())
                        .on_hover_text(preview.x.to_exact_string());
                });
            });
            if let Some(blocker) = &preview.blocker {
                ui.set_max_width(row.response.rect.width());
                let name = match blocker {
                    PlacementBlocker::Cabinet { name, .. }
                    | PlacementBlocker::Reservation { name, .. } => name,
                    PlacementBlocker::LeftWallEnd => "Left wall end",
                    PlacementBlocker::RightWallEnd { .. } => "Right wall end",
                };
                ui.colored_label(ui.visuals().error_fg_color, format!("Blocked by: {name}"));
            }
        });
    });
}

fn position_text(x: Length) -> String {
    x.to_string().replace('"', "″")
}
