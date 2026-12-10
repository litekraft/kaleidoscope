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
    pub(super) x: Length,
    pub(super) blocker: Option<PlacementBlocker>,
}

/// Drag destinations use a fixed quarter-inch grid from the wall origin.
pub(super) fn snap_drag_position(x: Length) -> Length {
    const QUARTER_INCH_NM: i64 = 6_350_000;
    let remainder = x.nm() % QUARTER_INCH_NM;
    let toward_zero = x.nm() - remainder;
    let nearest = if remainder.abs() >= QUARTER_INCH_NM / 2 {
        toward_zero
            .checked_add(remainder.signum() * QUARTER_INCH_NM)
            .unwrap_or(toward_zero)
    } else {
        toward_zero
    };
    Length::from_nm(nearest)
}

impl Preview {
    pub(super) fn in_view(&self, mut bounds: Bounds, room: &Room) -> (Placement, Option<&str>) {
        bounds.min[0] = self.x;
        let (blocker, name) = match self.blocker.as_ref() {
            Some(PlacementBlocker::Cabinet { id, name }) => {
                (Some(PlacementMark::Cabinet(*id)), Some(name.as_str()))
            }
            Some(PlacementBlocker::Reservation { id, name }) => (
                room.reservations
                    .get(id)
                    .map(|r| PlacementMark::Reservation {
                        run: r.run,
                        start: r.start_x,
                        end: r.end_x,
                    }),
                Some(name.as_str()),
            ),
            Some(PlacementBlocker::LeftWallEnd) => (
                Some(PlacementMark::WallEnd(Length::ZERO)),
                Some("Left wall end"),
            ),
            Some(PlacementBlocker::RightWallEnd { x }) => {
                (Some(PlacementMark::WallEnd(*x)), Some("Right wall end"))
            }
            None => (None, None),
        };
        (Placement { bounds, blocker }, name)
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
        let initial = stored.to_coordinate_string().replace('"', "″");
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
        let label = ui.weak("From left wall end (in)").on_hover_text(
            "Distance to the cabinet's left edge. Enter or Place to commit; Esc to cancel.",
        );
        let (submit, destination, focused) = ui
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
                let destination = if draft.text == initial {
                    Ok(stored)
                } else {
                    Length::parse_coordinate(&draft.text)
                };
                let place = ui.add_enabled(
                    destination.as_ref().is_ok_and(|&x| x != stored || unsaved),
                    Button::new("Place").min_size(vec2(PLACE_WIDTH, 0.0)),
                );
                if place.clicked() {
                    place.surrender_focus();
                }
                let submit = place.clicked()
                    || (field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                (submit, destination, field.has_focus())
            })
            .inner;
        if focused || submit {
            self.rejected_drop = None;
        }
        if draft.text != initial || (unsaved && submit) {
            let preview = destination.and_then(|x| {
                if x != stored || (unsaved && submit) {
                    self.update_placement(store, id, x, submit)
                } else {
                    Ok(None)
                }
            });
            match preview {
                Ok(None) if submit => {
                    draft.discard(ui);
                    ui.ctx().request_repaint();
                }
                Ok(preview) => {
                    draft.preview = preview;
                    self.placement = Some(draft);
                }
                Err(error) => {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                    draft.preview = None;
                    self.placement = Some(draft);
                }
            }
        } else if focused {
            draft.preview = None;
            self.placement = Some(draft);
        }
        if unsaved {
            ui.colored_label(ui.visuals().error_fg_color, "Position not saved");
        }
        inspector::rule(ui);
    }

    pub(super) fn update_placement(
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

    pub(super) fn preview(&self) -> Option<&Preview> {
        self.preview.as_ref()
    }

    fn discard(self, ui: &Ui) {
        ui.memory_mut(|memory| memory.surrender_focus(self.field_id));
        if let Some(mut state) = TextEdit::load_state(ui.ctx(), self.field_id) {
            state.clear_undoer();
            state.store(ui.ctx(), self.field_id);
        }
    }
}

fn readout_frame(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    let area = ui.max_rect().shrink(SPACE_2);
    ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
        Frame::popup(ui.style()).show(ui, contents);
    });
}

pub(super) fn drop_readout(ui: &mut Ui, message: &str) {
    readout_frame(ui, |ui| {
        ui.colored_label(ui.visuals().error_fg_color, message);
    });
}

pub(super) fn readout(ui: &mut Ui, preview: &Preview, blocker_name: Option<&str>, offscreen: bool) {
    readout_frame(ui, |ui| {
        let row = ui.horizontal(|ui| {
            ui.strong("Proposed position");
            let font = TextStyle::Monospace.resolve(ui.style());
            let ink = ui.visuals().text_color();
            // Fit either exact format, including the sign and any fractional digits.
            let (size, sign) = ui.fonts_mut(|fonts| {
                let size = fonts
                    .layout_no_wrap("-0000000000000.000000 mm".into(), font.clone(), ink)
                    .size();
                (size, fonts.glyph_width(&font, '-'))
            });
            let value = preview.x.to_coordinate_string().replace('"', "″");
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
        ui.set_max_width(row.response.rect.width());
        if let Some(name) = blocker_name {
            ui.colored_label(ui.visuals().error_fg_color, format!("Blocked by: {name}"));
        }
        if offscreen {
            ui.weak(if blocker_name.is_some() {
                "Preview offscreen"
            } else {
                "Preview offscreen. Use Reset view."
            });
        }
    });
}
