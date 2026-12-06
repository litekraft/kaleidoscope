use serde::de::DeserializeOwned;
use serde_json::Value as Json;

use crate::{CommandError, Session, cabinet, edit, entity, job, meta, opening, report};

pub type Run = fn(&mut Session, &Json) -> Result<Json, CommandError>;
/// `Err` carries a human-readable reason, shown in disabled menu items and returned to agents.
pub type Enabled = fn(&Session) -> Result<(), String>;

pub(crate) enum CommandKind {
    Query,
    /// An edit recorded in the action journal.
    Edit,
    /// Undo or redo, which edits the document without recording a new action.
    History,
}

/// Metadata and implementation for one command.
pub struct CommandSpec {
    /// Stable id, e.g. `entity.create`. Never renamed once released.
    pub id: &'static str,
    pub label: &'static str,
    /// Menu placement, e.g. `["Edit"]`. Empty means not shown in menus.
    pub menu: &'static [&'static str],
    /// Default shortcut (`Cmd+Z`); front ends map `Cmd` per platform.
    pub shortcut: Option<&'static str>,
    /// Parameter description for people and agents.
    pub params: &'static str,
    pub enabled: Enabled,
    pub run: Run,
    pub(crate) kind: CommandKind,
}

impl CommandSpec {
    /// A query only reads the document. An edit that has nothing to change is still an edit.
    pub fn is_query(&self) -> bool {
        matches!(self.kind, CommandKind::Query)
    }
}

pub fn commands() -> impl Iterator<Item = &'static CommandSpec> {
    [
        meta::COMMANDS,
        edit::COMMANDS,
        entity::COMMANDS,
        job::COMMANDS,
        cabinet::COMMANDS,
        opening::COMMANDS,
        report::COMMANDS,
    ]
    .into_iter()
    .flatten()
}

pub fn find(id: &str) -> Option<&'static CommandSpec> {
    commands().find(|c| c.id == id)
}

pub fn always(_: &Session) -> Result<(), String> {
    Ok(())
}

/// Parses command parameters into a typed struct. `null` counts as `{}`.
pub fn params<T: DeserializeOwned>(id: &str, p: &Json) -> Result<T, CommandError> {
    let p = if p.is_null() {
        Json::Object(Default::default())
    } else {
        p.clone()
    };
    serde_json::from_value(p).map_err(|e| CommandError::bad_params(id, e.to_string()))
}
