use serde::{Deserialize, Serialize};

use crate::{DocError, Document, Entity, EntityId, Value};

/// One invertible change to a [`Document`]. Every variant carries what is needed to undo it, and applying it checks that the document still matches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    Insert {
        id: EntityId,
        entity: Entity,
    },
    /// Carries the full entity, so the inverse can restore it.
    Delete {
        id: EntityId,
        entity: Entity,
    },
    /// `None` means the property is absent.
    Set {
        id: EntityId,
        key: String,
        old: Option<Value>,
        new: Option<Value>,
    },
    Reparent {
        id: EntityId,
        old: Option<EntityId>,
        new: Option<EntityId>,
    },
}

impl Op {
    pub fn inverse(&self) -> Op {
        match self {
            Op::Insert { id, entity } => Op::Delete {
                id: *id,
                entity: entity.clone(),
            },
            Op::Delete { id, entity } => Op::Insert {
                id: *id,
                entity: entity.clone(),
            },
            Op::Set { id, key, old, new } => Op::Set {
                id: *id,
                key: key.clone(),
                old: new.clone(),
                new: old.clone(),
            },
            Op::Reparent { id, old, new } => Op::Reparent {
                id: *id,
                old: *new,
                new: *old,
            },
        }
    }

    pub fn entity(&self) -> EntityId {
        match self {
            Op::Insert { id, .. }
            | Op::Delete { id, .. }
            | Op::Set { id, .. }
            | Op::Reparent { id, .. } => *id,
        }
    }
}

fn conflict(id: EntityId, detail: impl Into<String>) -> DocError {
    DocError::Conflict {
        id,
        detail: detail.into(),
    }
}

fn check_parent(doc: &Document, parent: Option<EntityId>) -> Result<(), DocError> {
    match parent {
        Some(p) if doc.get(p).is_none() => Err(DocError::NotFound(p)),
        _ => Ok(()),
    }
}

pub(crate) fn apply(doc: &mut Document, op: &Op) -> Result<(), DocError> {
    match op {
        Op::Insert { id, entity } => {
            if doc.get(*id).is_some() {
                return Err(DocError::AlreadyExists(*id));
            }
            check_parent(doc, entity.parent)?;
            doc.entities_mut().insert(*id, entity.clone());
        }
        Op::Delete { id, entity } => {
            let current = doc.get(*id).ok_or(DocError::NotFound(*id))?;
            if current != entity {
                return Err(conflict(
                    *id,
                    "entity changed since the delete was recorded",
                ));
            }
            if doc.children(*id).next().is_some() {
                return Err(DocError::HasChildren(*id));
            }
            doc.entities_mut().remove(id);
        }
        Op::Set { id, key, old, new } => {
            let current = doc.get(*id).ok_or(DocError::NotFound(*id))?;
            if current.props.get(key) != old.as_ref() {
                return Err(conflict(*id, format!("property `{key}` changed")));
            }
            let props = &mut doc
                .entities_mut()
                .get_mut(id)
                .ok_or(DocError::NotFound(*id))?
                .props;
            match new {
                Some(v) => props.insert(key.clone(), v.clone()),
                None => props.remove(key),
            };
        }
        Op::Reparent { id, old, new } => {
            let current = doc.get(*id).ok_or(DocError::NotFound(*id))?;
            if current.parent != *old {
                return Err(conflict(*id, "parent changed"));
            }
            check_parent(doc, *new)?;
            // Walking up from the new parent must never reach the entity itself. The walk is bounded by the entity count.
            let mut cursor = *new;
            for _ in 0..=doc.len() {
                match cursor {
                    Some(c) if c == *id => return Err(DocError::Cycle(*id)),
                    Some(c) => cursor = doc.get(c).and_then(|e| e.parent),
                    None => break,
                }
            }
            if let Some(e) = doc.entities_mut().get_mut(id) {
                e.parent = *new;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use kaleidoscope_core::Length;

    use super::*;

    const ROOM: EntityId = EntityId::from_u128(1);
    const CAB: EntityId = EntityId::from_u128(2);

    fn room_with_cabinet() -> Document {
        let mut doc = Document::new();
        let mut cab = Entity::new("cabinet");
        cab.parent = Some(ROOM);
        doc.apply_all(&[
            Op::Insert {
                id: ROOM,
                entity: Entity::new("room"),
            },
            Op::Insert {
                id: CAB,
                entity: cab,
            },
        ])
        .unwrap();
        doc
    }

    fn set_width(old: Option<i64>, new: Option<i64>) -> Op {
        let mm = |v: i64| Value::Length(Length::from_mm(v).unwrap());
        Op::Set {
            id: CAB,
            key: "width".into(),
            old: old.map(mm),
            new: new.map(mm),
        }
    }

    #[test]
    fn every_op_inverts_back_to_the_start() {
        let ops = [
            set_width(None, Some(600)),
            set_width(Some(600), Some(450)),
            Op::Insert {
                id: EntityId::from_u128(3),
                entity: Entity::new("room"),
            },
            Op::Reparent {
                id: CAB,
                old: Some(ROOM),
                new: Some(EntityId::from_u128(3)),
            },
        ];
        let start = room_with_cabinet();
        let mut doc = start.clone();
        doc.apply_all(&ops).unwrap();
        assert_ne!(doc, start);
        let inverse: Vec<Op> = ops.iter().rev().map(Op::inverse).collect();
        doc.apply_all(&inverse).unwrap();
        assert_eq!(doc, start);
    }

    #[test]
    fn stale_set_is_a_conflict() {
        let mut doc = room_with_cabinet();
        doc.apply(&set_width(None, Some(600))).unwrap();
        let err = doc.apply(&set_width(None, Some(450))).unwrap_err();
        assert!(matches!(err, DocError::Conflict { .. }));
    }

    #[test]
    fn insert_needs_a_free_id_and_an_existing_parent() {
        let mut doc = room_with_cabinet();
        assert_eq!(
            doc.apply(&Op::Insert {
                id: ROOM,
                entity: Entity::new("room")
            }),
            Err(DocError::AlreadyExists(ROOM))
        );
        let mut orphan = Entity::new("cabinet");
        orphan.parent = Some(EntityId::from_u128(99));
        let err = doc.apply(&Op::Insert {
            id: EntityId::from_u128(4),
            entity: orphan,
        });
        assert_eq!(err, Err(DocError::NotFound(EntityId::from_u128(99))));
    }

    #[test]
    fn cannot_delete_an_entity_with_children() {
        let mut doc = room_with_cabinet();
        let room = doc.get(ROOM).unwrap().clone();
        assert_eq!(
            doc.apply(&Op::Delete {
                id: ROOM,
                entity: room
            }),
            Err(DocError::HasChildren(ROOM))
        );
    }

    #[test]
    fn delete_of_a_changed_entity_is_a_conflict() {
        let mut doc = room_with_cabinet();
        let recorded = doc.get(CAB).unwrap().clone();
        doc.apply(&set_width(None, Some(600))).unwrap();
        assert!(matches!(
            doc.apply(&Op::Delete {
                id: CAB,
                entity: recorded
            }),
            Err(DocError::Conflict { .. })
        ));
    }

    #[test]
    fn reparent_rejects_cycles() {
        let mut doc = room_with_cabinet();
        let err = doc.apply(&Op::Reparent {
            id: ROOM,
            old: None,
            new: Some(CAB),
        });
        assert_eq!(err, Err(DocError::Cycle(ROOM)));
        let err = doc.apply(&Op::Reparent {
            id: ROOM,
            old: None,
            new: Some(ROOM),
        });
        assert_eq!(err, Err(DocError::Cycle(ROOM)));
    }

    #[test]
    fn failed_batch_leaves_the_document_unchanged() {
        let start = room_with_cabinet();
        let mut doc = start.clone();
        let err = doc.apply_all(&[set_width(None, Some(600)), set_width(None, Some(450))]);
        assert!(err.is_err());
        assert_eq!(doc, start);
    }

    #[test]
    fn ops_round_trip_through_json() {
        let op = set_width(Some(600), None);
        let json = serde_json::to_string(&op).unwrap();
        assert_eq!(serde_json::from_str::<Op>(&json).unwrap(), op);
    }
}
