use kaleidoscope_doc::{Document, Entity, EntityId, Value};

pub const ROOM: &str = "room";

/// The one room every job starts with. It comes with the job and is not an edit of its own.
pub const KITCHEN: &str = "Kitchen";

const NAME: &str = "name";

/// A space in a job where its cabinets stand. In its job's document a room is an entity of kind [`ROOM`] under the job entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Room {
    pub id: EntityId,
    pub name: String,
}

impl Room {
    /// The room a new job starts with.
    pub fn kitchen(id: EntityId) -> Self {
        Room {
            id,
            name: KITCHEN.into(),
        }
    }

    /// The entity to insert under the job entity `job`.
    pub fn entity(&self, job: EntityId) -> Entity {
        let mut entity = Entity::new(ROOM);
        entity.parent = Some(job);
        entity
            .props
            .insert(NAME.into(), Value::Text(self.name.clone()));
        entity
    }

    /// The job's Kitchen, or `None` when the document has no room of that name.
    pub fn kitchen_in(doc: &Document) -> Option<EntityId> {
        doc.iter()
            .find(|(_, e)| {
                e.kind == ROOM
                    && matches!(e.props.get(NAME), Some(Value::Text(name)) if name == KITCHEN)
            })
            .map(|(id, _)| id)
    }
}
