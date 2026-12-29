//! Uncommitted inspector edits and their focus lifecycle.

use std::collections::BTreeMap;

use eframe::egui::{self, TextEdit, Ui};
use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;

use super::tree::Node;

type LengthKey = (EntityId, &'static str);

#[derive(Default)]
pub(super) struct Drafts {
    /// The cabinet's name field's text, committed as one edit when the field loses focus.
    pub(super) cabinet_name: String,
    /// Focuses the cabinet's name field with its text selected on the next frame.
    pub(super) cabinet_name_rename: bool,
    /// The length fields' text, per cabinet and property, so a typed expression survives re-rendering until it commits or is put back.
    lengths: BTreeMap<LengthKey, LengthField>,
    /// The length field being edited, so Esc puts it back even once it has lost focus by then.
    focused_length: Option<LengthKey>,
    pub(super) cabinet_type: Option<PropertyDraft>,
    pub(super) top: Option<PropertyDraft>,
    pub(super) shelves: Option<PropertyDraft>,
}

impl Drafts {
    pub(super) fn length(&self, key: LengthKey, stored: Option<Length>) -> LengthField {
        self.lengths
            .get(&key)
            .filter(|field| field.stored == stored)
            .cloned()
            .unwrap_or_else(|| LengthField::new(stored))
    }

    pub(super) fn keep_length(&mut self, key: LengthKey, field: LengthField) {
        self.lengths.insert(key, field);
    }

    pub(super) fn remove_length(&mut self, key: LengthKey) {
        self.lengths.remove(&key);
    }

    pub(super) fn track_length_focus(&mut self, key: LengthKey, focused: bool) {
        if focused {
            self.focused_length = Some(key);
        } else if self.focused_length == Some(key) {
            self.focused_length = None;
        }
    }

    pub(super) fn clear_bulk_lengths(&mut self) {
        self.lengths.retain(|(_, key), _| !key.starts_with("bulk."));
        if self
            .focused_length
            .is_some_and(|(_, key)| key.starts_with("bulk."))
        {
            self.focused_length = None;
        }
    }

    pub(super) fn cancel_length(&mut self) -> bool {
        // egui has already surrendered focus in response to Escape.
        let Some(field) = self
            .focused_length
            .take()
            .and_then(|key| self.lengths.get_mut(&key))
        else {
            return false;
        };
        field.reset(field.stored);
        true
    }

    pub(super) fn cancel_property(&mut self) -> bool {
        for slot in [&mut self.cabinet_type, &mut self.top, &mut self.shelves] {
            if slot.as_ref().is_some_and(|draft| draft.focused) {
                *slot = None;
                return true;
            }
        }
        false
    }

    pub(super) fn clear_properties(&mut self) {
        self.cabinet_type = None;
        self.top = None;
        self.shelves = None;
    }
}

/// One length field's text: what was typed, and why it did not commit while it was invalid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LengthField {
    pub(super) text: String,
    pub(super) error: Option<String>,
    edited: bool,
    /// The stored value the text started from, so an undo or redo puts the display form back.
    stored: Option<Length>,
}

impl LengthField {
    fn new(stored: Option<Length>) -> Self {
        LengthField {
            // The group heading carries the unit; bare numbers already parse as inches.
            text: stored.map_or_else(String::new, |length| {
                length.to_string().trim_end_matches('"').to_owned()
            }),
            error: None,
            edited: false,
            stored,
        }
    }

    pub(super) fn should_commit(&mut self, response: &egui::Response) -> bool {
        // A second layout pass can report focus loss again, now with rounded display text.
        self.edited |= response.changed();
        response.lost_focus() && self.edited
    }

    pub(super) fn reset(&mut self, stored: Option<Length>) {
        *self = LengthField::new(stored);
    }
}

pub(super) struct PropertyDraft {
    pub(super) id: EntityId,
    pub(super) stored: String,
    pub(super) text: String,
    pub(super) focused: bool,
}

impl PropertyDraft {
    pub(super) fn field<'a>(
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

    pub(super) fn take_departing(
        draft: &mut Option<Self>,
        selection: Option<Node>,
    ) -> Option<Self> {
        if draft
            .as_ref()
            .is_some_and(|d| selection != Some(Node::Cabinet(d.id)))
        {
            draft.take()
        } else {
            None
        }
    }

    pub(super) fn changed(&self) -> bool {
        self.text != self.stored
    }
}
