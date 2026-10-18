//! Layer L1: the document store.
//!
//! A document is a set of entities keyed by globally unique [`EntityId`]s. It only changes through [`Op`]s, which check their preconditions and can be inverted. See `docs/decisions.md` (operation log) for why.

mod id;
mod op;
mod value;

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

pub use id::EntityId;
pub use op::Op;
pub use value::Value;

/// One node in the document: a kind (e.g. `"room"`, `"cabinet"`), an optional parent and named properties.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entity {
    pub kind: String,
    #[serde(default)]
    pub parent: Option<EntityId>,
    #[serde(default)]
    pub props: BTreeMap<String, Value>,
}

impl Entity {
    pub fn new(kind: impl Into<String>) -> Self {
        Entity {
            kind: kind.into(),
            parent: None,
            props: BTreeMap::new(),
        }
    }
}

/// Why an operation could not be applied. The document is unchanged when this is returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocError {
    AlreadyExists(EntityId),
    NotFound(EntityId),
    HasChildren(EntityId),
    /// The document no longer matches what the operation expected (a stale undo or a conflicting edit).
    Conflict {
        id: EntityId,
        detail: String,
    },
    Cycle(EntityId),
}

impl fmt::Display for DocError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DocError::AlreadyExists(id) => write!(f, "entity {id} already exists"),
            DocError::NotFound(id) => write!(f, "entity {id} not found"),
            DocError::HasChildren(id) => write!(f, "entity {id} still has children"),
            DocError::Conflict { id, detail } => write!(f, "conflict on entity {id}: {detail}"),
            DocError::Cycle(id) => write!(f, "moving entity {id} there would create a cycle"),
        }
    }
}

impl std::error::Error for DocError {}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    entities: BTreeMap<EntityId, Entity>,
}

impl Document {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, id: EntityId) -> Option<&Entity> {
        self.entities.get(&id)
    }

    pub fn len(&self) -> usize {
        self.entities.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (EntityId, &Entity)> {
        self.entities.iter().map(|(id, e)| (*id, e))
    }

    pub fn children(&self, parent: EntityId) -> impl Iterator<Item = EntityId> + '_ {
        self.iter()
            .filter(move |(_, e)| e.parent == Some(parent))
            .map(|(id, _)| id)
    }

    /// Applies one operation, or returns an error and leaves the document unchanged.
    pub fn apply(&mut self, op: &Op) -> Result<(), DocError> {
        op::apply(self, op)
    }

    /// Applies operations in order, all or nothing.
    pub fn apply_all(&mut self, ops: &[Op]) -> Result<(), DocError> {
        for (done, op) in ops.iter().enumerate() {
            if let Err(e) = self.apply(op) {
                // Roll back what was applied. Each inverse is valid because its operation just succeeded.
                for applied in ops.iter().take(done).rev() {
                    let _ = self.apply(&applied.inverse());
                }
                return Err(e);
            }
        }
        Ok(())
    }

    fn entities_mut(&mut self) -> &mut BTreeMap<EntityId, Entity> {
        &mut self.entities
    }
}
