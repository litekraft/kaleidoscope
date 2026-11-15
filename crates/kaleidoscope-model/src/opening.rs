use std::collections::BTreeMap;

use kaleidoscope_core::Length;
use kaleidoscope_doc::{DocError, Document, Entity, EntityId, Op, Value};
use serde::{Deserialize, Serialize};

use crate::{CABINET, Position, Property, PropertyKind};

pub const OPENING: &str = "opening";

const POSITION: &str = "position";
const KIND: &str = "kind";
const DOORS: &str = "doors";
const HEIGHT: &str = "height";
const SHARE: &str = "share";

/// The share every opening without a fixed height takes, so they split what is left equally.
const EQUAL_SHARE: i64 = 1;

const HEIGHT_PROPERTY: Property = Property {
    key: HEIGHT,
    kind: PropertyKind::Length { allows_zero: false },
};

/// One division of a cabinet's front: a drawer, a set of doors and later a false front (see `docs/decisions.md`, a cabinet's front is a stack of openings). In its job's document it is an entity of kind [`OPENING`] under its cabinet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    /// The cabinet whose front it divides.
    pub cabinet: EntityId,
    /// Its place in the cabinet's front, which reads top to bottom.
    pub position: Position,
    pub spec: OpeningSpec,
}

/// Everything about an opening besides its cabinet and position. Stored as JSON holding a fixed `height` or a `share`; changing its shape needs a migration, as a cabinet's spec does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "StoredSpec", into = "StoredSpec")]
pub struct OpeningSpec {
    /// A choice property: drawer or doors.
    pub kind: String,
    /// How many doors it holds, 1 or 2, kept whatever its kind.
    pub doors: u8,
    /// A fixed front height, or `None` for an equal share of what the fixed heights leave.
    pub height: Option<Length>,
}

/// [`OpeningSpec`] as stored.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredSpec {
    kind: String,
    doors: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    height: Option<Length>,
    #[serde(skip_serializing_if = "Option::is_none")]
    share: Option<i64>,
}

impl TryFrom<StoredSpec> for OpeningSpec {
    type Error = String;

    fn try_from(stored: StoredSpec) -> Result<Self, String> {
        Ok(OpeningSpec {
            kind: stored.kind,
            doors: stored.doors,
            height: height_or_share(stored.height, stored.share)
                .ok_or("an opening has a fixed height or a share of 1")?,
        })
    }
}

impl From<OpeningSpec> for StoredSpec {
    fn from(spec: OpeningSpec) -> Self {
        StoredSpec {
            kind: spec.kind,
            doors: spec.doors,
            height: spec.height,
            share: spec.height.is_none().then_some(EQUAL_SHARE),
        }
    }
}

/// An opening's height from its stored `height` and `share`, or `None` unless it holds exactly one of them, with a share of 1.
fn height_or_share(height: Option<Length>, share: Option<i64>) -> Option<Option<Length>> {
    match (height, share) {
        (Some(height), None) => Some(Some(height)),
        (None, Some(EQUAL_SHARE)) => Some(None),
        _ => None,
    }
}

impl OpeningSpec {
    /// `Err` says which value `opening.add` and `opening.set` refuse, such as in an opening loaded from an edited database.
    pub fn check(&self) -> Result<(), String> {
        if !(1..=2).contains(&self.doors) {
            return Err("an opening holds 1 or 2 doors".into());
        }
        match self.height {
            Some(height) => HEIGHT_PROPERTY.check(&Value::Length(height)),
            None => Ok(()),
        }
    }
}

impl Opening {
    /// An entity holding this opening under its cabinet.
    pub fn entity(&self) -> Entity {
        let mut entity = Entity::new(OPENING);
        entity.parent = Some(self.cabinet);
        entity.props = self.props();
        entity
    }

    /// Every opening in `doc`. `Err` names an opening entity that cannot be read.
    pub fn all(doc: &Document) -> Result<BTreeMap<EntityId, Opening>, EntityId> {
        doc.iter()
            .filter(|(_, e)| e.kind == OPENING)
            .map(|(id, e)| Opening::read(doc, e).map(|o| (id, o)).ok_or(id))
            .collect()
    }

    /// The openings of `cabinet` in `doc`, top to bottom. `Err` names one that cannot be read.
    pub fn stack(doc: &Document, cabinet: EntityId) -> Result<Vec<(EntityId, Opening)>, EntityId> {
        let mut stack = doc
            .children(cabinet)
            .filter_map(|id| doc.get(id).map(|e| (id, e)))
            .filter(|(_, e)| e.kind == OPENING)
            .map(|(id, e)| Opening::read(doc, e).map(|o| (id, o)).ok_or(id))
            .collect::<Result<Vec<_>, _>>()?;
        // Stable, so openings that share a position, as two people adding at once can, stay in ID order.
        stack.sort_by(|(_, a), (_, b)| a.position.cmp(&b.position));
        Ok(stack)
    }

    /// `None` if a field of the opening entity is missing or unreadable, or it is not under a cabinet.
    pub fn read(doc: &Document, entity: &Entity) -> Option<Opening> {
        let cabinet = entity.parent?;
        if doc.get(cabinet)?.kind != CABINET {
            return None;
        }
        let prop = |key| entity.props.get(key);
        let height = match prop(HEIGHT) {
            Some(value) => Some(value.as_length()?),
            None => None,
        };
        let share = match prop(SHARE) {
            Some(value) => Some(value.as_int()?),
            None => None,
        };
        Some(Opening {
            cabinet,
            position: Position::parse(prop(POSITION)?.as_text()?)?,
            spec: OpeningSpec {
                kind: prop(KIND)?.as_text()?.into(),
                doors: u8::try_from(prop(DOORS)?.as_int()?).ok()?,
                height: height_or_share(height, share)?,
            },
        })
    }

    /// The entity's properties: its position and its spec's fields, with `share` in place of a height it lacks.
    pub fn props(&self) -> BTreeMap<String, Value> {
        let OpeningSpec {
            kind,
            doors,
            height,
        } = &self.spec;
        let mut props = BTreeMap::from([
            (POSITION.into(), Value::Text(self.position.as_str().into())),
            (KIND.into(), Value::Text(kind.clone())),
            (DOORS.into(), Value::Int((*doors).into())),
        ]);
        match height {
            Some(height) => props.insert(HEIGHT.into(), Value::Length(*height)),
            None => props.insert(SHARE.into(), Value::Int(EQUAL_SHARE)),
        };
        props
    }

    /// The operations that turn the opening entity `id` in `doc` into `self`. Empty when nothing differs.
    pub fn ops_from(&self, doc: &Document, id: EntityId) -> Result<Vec<Op>, DocError> {
        let entity = doc.get(id).ok_or(DocError::NotFound(id))?;
        let mut props = self.props();
        Ok([POSITION, KIND, DOORS, HEIGHT, SHARE]
            .into_iter()
            .filter_map(|key| {
                let (old, new) = (entity.props.get(key).cloned(), props.remove(key));
                (old != new).then(|| Op::Set {
                    id,
                    key: key.into(),
                    old,
                    new,
                })
            })
            .collect())
    }
}
