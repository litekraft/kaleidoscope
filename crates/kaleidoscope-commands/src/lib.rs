//! Layer L4: the session, the command registry and undo/redo.
//!
//! Every user-visible action is a command with a stable id and JSON parameters, run through [`Session::execute`]. The desktop UI and any later front end (e.g., an MCP server) use that one entry point. Commands change the document only by committing transactions of [`Op`]s, which is what keeps undo per-user and leaves room for multi-user sync (see `docs/decisions.md`).

mod cabinet;
mod edit;
mod entity;
mod job;
mod meta;
mod opening;
mod registry;
mod report;

use std::collections::VecDeque;
use std::fmt;

use kaleidoscope_doc::{DocError, Document, EntityId, Op};
use kaleidoscope_library::LibraryError;
use serde_json::Value as Json;

pub use cabinet::PlacementBlocker;
pub use registry::{CommandSpec, commands, find};

/// Oldest undo steps are dropped beyond this.
pub const MAX_UNDO: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandError {
    UnknownCommand(String),
    Disabled { id: String, reason: String },
    BadParams { id: String, msg: String },
    PlacementBlocked(PlacementBlocker),
    Doc(DocError),
    Library(LibraryError),
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CommandError::UnknownCommand(id) => write!(f, "unknown command `{id}`"),
            CommandError::Disabled { id, reason } => write!(f, "`{id}` is not available: {reason}"),
            CommandError::BadParams { id, msg } => {
                write!(f, "invalid parameters for `{id}`: {msg}")
            }
            CommandError::PlacementBlocked(blocker) => write!(f, "{blocker}"),
            CommandError::Doc(e) => write!(f, "{e}"),
            CommandError::Library(e) => write!(f, "{e}"),
        }
    }
}

impl CommandError {
    /// Refuses `command`'s parameters, saying why.
    pub(crate) fn bad_params(command: &str, msg: impl Into<String>) -> Self {
        CommandError::BadParams {
            id: command.into(),
            msg: msg.into(),
        }
    }
}

impl std::error::Error for CommandError {}

impl From<DocError> for CommandError {
    fn from(e: DocError) -> Self {
        CommandError::Doc(e)
    }
}

impl From<LibraryError> for CommandError {
    fn from(e: LibraryError) -> Self {
        CommandError::Library(e)
    }
}

/// A labelled group of operations: one undo step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    pub label: String,
    pub ops: Vec<Op>,
}

impl Transaction {
    fn inverse(&self) -> Transaction {
        Transaction {
            label: self.label.clone(),
            ops: self.ops.iter().rev().map(Op::inverse).collect(),
        }
    }
}

/// Mints a new, globally unique entity ID on every call.
pub type IdSource = Box<dyn FnMut() -> EntityId>;

/// One user's editing session on one document.
pub struct Session {
    doc: Document,
    ids: IdSource,
    undo: VecDeque<Transaction>,
    redo: Vec<Transaction>,
    revision: u64,
    /// Commands run through [`Session::execute`], for action recording and debugging. Queries and undo/redo are not recorded.
    pub journal: Vec<(String, Json)>,
}

impl Session {
    /// `ids` supplies every new entity ID. The app passes UUIDv7s, which keeps clock and randomness out of the engine.
    pub fn new(ids: IdSource) -> Self {
        Session::open(Document::new(), ids)
    }

    /// Edits an existing document, such as a job loaded from the store. Its undo history starts empty.
    pub fn open(doc: Document, ids: IdSource) -> Self {
        Session {
            doc,
            ids,
            undo: VecDeque::new(),
            redo: Vec::new(),
            revision: 0,
            journal: Vec::new(),
        }
    }

    pub fn document(&self) -> &Document {
        &self.doc
    }

    /// Increments on every change, local or remote. Front ends redraw when it moves.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn new_id(&mut self) -> EntityId {
        (self.ids)()
    }

    /// Runs a command by id.
    pub fn execute(&mut self, id: &str, params: Json) -> Result<Json, CommandError> {
        let spec = find(id).ok_or_else(|| CommandError::UnknownCommand(id.to_string()))?;
        (spec.enabled)(self).map_err(|reason| CommandError::Disabled {
            id: id.to_string(),
            reason,
        })?;
        let result = (spec.run)(self, &params)?;
        if matches!(spec.kind, registry::CommandKind::Edit) {
            self.journal.push((id.to_string(), params));
        }
        Ok(result)
    }

    pub fn is_enabled(&self, id: &str) -> bool {
        find(id).is_some_and(|spec| (spec.enabled)(self).is_ok())
    }

    /// Applies a local edit as one undo step, all or nothing.
    pub fn commit(&mut self, label: impl Into<String>, ops: Vec<Op>) -> Result<(), CommandError> {
        if ops.is_empty() {
            return Ok(());
        }
        self.doc.apply_all(&ops)?;
        self.undo.push_back(Transaction {
            label: label.into(),
            ops,
        });
        while self.undo.len() > MAX_UNDO {
            self.undo.pop_front();
        }
        self.redo.clear();
        self.revision = self.revision.saturating_add(1);
        Ok(())
    }

    /// Applies operations from another user. They never enter this session's undo history; an undo that collides with them fails as a conflict instead of reverting them.
    pub fn apply_remote(&mut self, ops: &[Op]) -> Result<(), CommandError> {
        self.doc.apply_all(ops)?;
        self.revision = self.revision.saturating_add(1);
        Ok(())
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.back().map(|t| t.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|t| t.label.as_str())
    }

    /// Reverts this session's most recent transaction. On conflict the history is left as it was.
    pub fn undo(&mut self) -> Result<Option<String>, CommandError> {
        let Some(tx) = self.undo.pop_back() else {
            return Ok(None);
        };
        if let Err(e) = self.doc.apply_all(&tx.inverse().ops) {
            self.undo.push_back(tx);
            return Err(e.into());
        }
        let label = tx.label.clone();
        self.redo.push(tx);
        self.revision = self.revision.saturating_add(1);
        Ok(Some(label))
    }

    pub fn redo(&mut self) -> Result<Option<String>, CommandError> {
        let Some(tx) = self.redo.pop() else {
            return Ok(None);
        };
        if let Err(e) = self.doc.apply_all(&tx.ops) {
            self.redo.push(tx);
            return Err(e.into());
        }
        let label = tx.label.clone();
        self.undo.push_back(tx);
        self.revision = self.revision.saturating_add(1);
        Ok(Some(label))
    }
}

#[cfg(test)]
mod tests;
