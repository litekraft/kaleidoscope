//! Undo and redo.

use serde_json::{Value as Json, json};

use crate::registry::{CommandKind, CommandSpec};
use crate::{CommandError, Session};

pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        id: "edit.undo",
        label: "Undo",
        menu: &["Edit"],
        shortcut: Some("Cmd+Z"),
        params: "{}",
        enabled: can_undo,
        run: undo,
        kind: CommandKind::History,
    },
    CommandSpec {
        id: "edit.redo",
        label: "Redo",
        menu: &["Edit"],
        shortcut: Some("Cmd+Shift+Z"),
        params: "{}",
        enabled: can_redo,
        run: redo,
        kind: CommandKind::History,
    },
];

fn can_undo(s: &Session) -> Result<(), String> {
    if s.can_undo() {
        Ok(())
    } else {
        Err("nothing to undo".into())
    }
}

fn can_redo(s: &Session) -> Result<(), String> {
    if s.can_redo() {
        Ok(())
    } else {
        Err("nothing to redo".into())
    }
}

fn undo(s: &mut Session, _: &Json) -> Result<Json, CommandError> {
    Ok(json!({ "undone": s.undo()? }))
}

fn redo(s: &mut Session, _: &Json) -> Result<Json, CommandError> {
    Ok(json!({ "redone": s.redo()? }))
}
