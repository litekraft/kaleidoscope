//! Queries about the session itself.

use serde_json::{Value as Json, json};

use crate::registry::{CommandKind, CommandSpec, always};
use crate::{CommandError, Session, commands};

pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        id: "command.list",
        label: "List Commands",
        menu: &[],
        shortcut: None,
        params: "{}",
        enabled: always,
        run: list,
        kind: CommandKind::Query,
    },
    CommandSpec {
        id: "document.inspect",
        label: "Inspect Document",
        menu: &[],
        shortcut: None,
        params: "{}",
        enabled: always,
        run: inspect,
        kind: CommandKind::Query,
    },
];

fn list(s: &mut Session, _: &Json) -> Result<Json, CommandError> {
    let list: Vec<Json> = commands()
        .map(|c| {
            json!({
                "id": c.id,
                "label": c.label,
                "menu": c.menu,
                "shortcut": c.shortcut,
                "params": c.params,
                "enabled": (c.enabled)(s).is_ok(),
            })
        })
        .collect();
    Ok(Json::Array(list))
}

fn inspect(s: &mut Session, _: &Json) -> Result<Json, CommandError> {
    let entities = serde_json::to_value(s.document())
        .map_err(|e| CommandError::bad_params("document.inspect", e.to_string()))?;
    Ok(json!({
        "revision": s.revision(),
        "undo": s.undo_label(),
        "redo": s.redo_label(),
        "document": entities,
    }))
}
