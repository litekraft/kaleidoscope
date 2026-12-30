use std::collections::BTreeMap;

use kaleidoscope_core::Length;
use kaleidoscope_doc::{Document, Entity, EntityId, Value};

use crate::{JointDefaults, Run, Stock};

pub const ROOM: &str = "room";
pub const RESERVATION: &str = "reservation";

/// The one room every job starts with. It comes with the job and is not an edit of its own.
pub const KITCHEN: &str = "Kitchen";

const NAME: &str = "name";
const WALL_LENGTH: &str = "wall.length";

/// A space in a job where its cabinets stand. In its job's document a room is an entity of kind [`ROOM`] under the job entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Room {
    pub id: EntityId,
    pub name: String,
    /// The measured right end from the fixed left origin. The drawn wall has no such limit.
    pub wall_length: Option<Length>,
    pub stock: Stock,
    pub joint_defaults: JointDefaults,
    pub reservations: BTreeMap<EntityId, Reservation>,
}

impl Room {
    /// The room a new job starts with.
    pub fn kitchen(id: EntityId) -> Self {
        Room {
            id,
            name: KITCHEN.into(),
            wall_length: None,
            stock: Stock::default(),
            joint_defaults: JointDefaults::default(),
            reservations: BTreeMap::new(),
        }
    }

    /// The entity to insert under the job entity `job`.
    pub fn entity(&self, job: EntityId) -> Entity {
        let mut entity = Entity::new(ROOM);
        entity.parent = Some(job);
        entity
            .props
            .insert(NAME.into(), Value::Text(self.name.clone()));
        self.stock.write(&mut entity.props);
        self.joint_defaults.write(&mut entity.props);
        if let Some(length) = self.wall_length {
            entity
                .props
                .insert(WALL_LENGTH.into(), Value::Length(length));
        }
        entity
    }

    /// The job's room, where new cabinets go: its Kitchen, since a job has one (see `docs/decisions.md`, a room lays its cabinets out along one wall). `None` when the document has no readable room.
    pub fn find(doc: &Document) -> Option<Room> {
        let (id, entity) = doc.iter().find(|(_, e)| e.kind == ROOM)?;
        let name = entity.props.get(NAME).and_then(Value::as_text)?;
        let wall_length = match entity.props.get(WALL_LENGTH) {
            None => None,
            Some(value) => Some(value.as_length().filter(|length| *length > Length::ZERO)?),
        };
        let reservations = doc
            .iter()
            .filter(|(_, e)| e.kind == RESERVATION && e.parent == Some(id))
            .map(|(id, e)| Some((id, Reservation::read(e)?)))
            .collect::<Option<_>>()?;
        Some(Room {
            id,
            name: name.into(),
            wall_length,
            stock: Stock::read(&entity.props)?,
            joint_defaults: JointDefaults::read(&entity.props)?,
            reservations,
        })
    }
}

/// A fixed span of one run, independent of the cabinets or the gaps between them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reservation {
    pub name: String,
    pub run: Run,
    pub start_x: Length,
    pub end_x: Length,
}

const RUN: &str = "run";
const START_X: &str = "start_x";
const END_X: &str = "end_x";

impl Reservation {
    pub(crate) fn entity(&self, room: EntityId) -> Entity {
        Entity {
            kind: RESERVATION.into(),
            parent: Some(room),
            props: BTreeMap::from([
                (NAME.into(), Value::Text(self.name.clone())),
                (RUN.into(), Value::Text(self.run.key().into())),
                (START_X.into(), Value::Length(self.start_x)),
                (END_X.into(), Value::Length(self.end_x)),
            ]),
        }
    }

    fn read(entity: &Entity) -> Option<Self> {
        let start_x = entity.props.get(START_X)?.as_length()?;
        let end_x = entity.props.get(END_X)?.as_length()?;
        if start_x < Length::ZERO || end_x <= start_x {
            return None;
        }
        Some(Reservation {
            name: entity.props.get(NAME)?.as_text()?.into(),
            run: Run::from_key(entity.props.get(RUN)?.as_text()?)?,
            start_x,
            end_x,
        })
    }
}
