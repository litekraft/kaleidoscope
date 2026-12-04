use std::collections::BTreeMap;
use std::fmt;

use kaleidoscope_doc::{DocError, Document, Entity, EntityId, Op, Value};

use crate::{Cabinet, Opening, Room};

pub const JOB: &str = "job";
const NAME: &str = "name";
const STATUS: &str = "status";

/// Everything a job's document holds: its fields, its room, its cabinets and their openings (see `docs/decisions.md`, a job is one document).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    /// The job entity's ID, which is also the job's ID in the store.
    pub id: EntityId,
    pub fields: JobFields,
    pub room: Room,
    pub cabinets: BTreeMap<EntityId, Cabinet>,
    pub openings: BTreeMap<EntityId, Opening>,
}

impl Job {
    /// A document holding the job, its room with reservations and cabinets, and each cabinet's openings.
    pub fn document(&self) -> Result<Document, DocError> {
        let mut doc = Document::new();
        doc.apply(&Op::Insert {
            id: self.id,
            entity: self.fields.entity(),
        })?;
        doc.apply(&Op::Insert {
            id: self.room.id,
            entity: self.room.entity(self.id),
        })?;
        for (&id, reservation) in &self.room.reservations {
            doc.apply(&Op::Insert {
                id,
                entity: reservation.entity(self.room.id),
            })?;
        }
        for (&id, cabinet) in &self.cabinets {
            doc.apply(&Op::Insert {
                id,
                entity: cabinet.entity(self.room.id),
            })?;
        }
        for (&id, opening) in &self.openings {
            doc.apply(&Op::Insert {
                id,
                entity: opening.entity(),
            })?;
        }
        Ok(doc)
    }

    /// The job `doc` holds. `Err` says which part of it cannot be read.
    pub fn read(doc: &Document) -> Result<Job, ReadError> {
        let (id, fields) = JobFields::find(doc).ok_or(ReadError::Fields)?;
        Ok(Job {
            id,
            fields,
            room: Room::find(doc).ok_or(ReadError::Room)?,
            cabinets: Cabinet::all(doc).map_err(ReadError::Cabinet)?,
            openings: Opening::all(doc).map_err(ReadError::Opening)?,
        })
    }
}

/// Why a document does not read as a [`Job`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    Fields,
    Room,
    Cabinet(EntityId),
    Opening(EntityId),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::Fields => write!(f, "the job's name and status cannot be read"),
            ReadError::Room => write!(f, "the job's room cannot be read"),
            ReadError::Cabinet(id) => write!(f, "cabinet {id} cannot be read"),
            ReadError::Opening(id) => write!(f, "opening {id} cannot be read"),
        }
    }
}

impl std::error::Error for ReadError {}

/// A job's own fields. In its document they live on the single top-level entity of kind [`JOB`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobFields {
    pub name: String,
    pub status: Status,
}

impl JobFields {
    /// The top-level job entity holding these fields.
    fn entity(&self) -> Entity {
        let mut entity = Entity::new(JOB);
        entity.props = self.props();
        entity
    }

    /// The document's job entity and its fields, or `None` if it has no readable job.
    pub fn find(doc: &Document) -> Option<(EntityId, JobFields)> {
        let (id, entity) = doc
            .iter()
            .find(|(_, e)| e.kind == JOB && e.parent.is_none())?;
        let text = |key| entity.props.get(key).and_then(Value::as_text);
        let fields = JobFields {
            name: text(NAME)?.to_string(),
            status: Status::from_key(text(STATUS)?)?,
        };
        Some((id, fields))
    }

    /// The operations that turn the job entity `id` in `doc` into `self`. Empty when nothing differs.
    pub fn ops_from(&self, doc: &Document, id: EntityId) -> Result<Vec<Op>, DocError> {
        let entity = doc.get(id).ok_or(DocError::NotFound(id))?;
        Ok(self
            .props()
            .into_iter()
            .filter(|(key, new)| entity.props.get(key) != Some(new))
            .map(|(key, new)| Op::Set {
                id,
                old: entity.props.get(&key).cloned(),
                key,
                new: Some(new),
            })
            .collect())
    }

    fn props(&self) -> BTreeMap<String, Value> {
        BTreeMap::from([
            (NAME.into(), Value::Text(self.name.clone())),
            (STATUS.into(), Value::Text(self.status.key().into())),
        ])
    }
}

/// Where a job stands. A fixed list, unlike choice properties (see `docs/decisions.md`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Quoting,
    Approved,
    Design,
    Build,
    OnHold,
    Completed,
}

impl Status {
    /// In the order a job usually moves through them.
    pub const ALL: [Status; 6] = [
        Status::Quoting,
        Status::Approved,
        Status::Design,
        Status::Build,
        Status::OnHold,
        Status::Completed,
    ];

    /// Stable key for storage and command parameters. Never renamed once released.
    pub const fn key(self) -> &'static str {
        match self {
            Status::Quoting => "quoting",
            Status::Approved => "approved",
            Status::Design => "design",
            Status::Build => "build",
            Status::OnHold => "on_hold",
            Status::Completed => "completed",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Status::Quoting => "Quoting",
            Status::Approved => "Approved",
            Status::Design => "Design",
            Status::Build => "Build",
            Status::OnHold => "On Hold",
            Status::Completed => "Completed",
        }
    }

    pub fn from_key(key: &str) -> Option<Status> {
        Status::ALL.into_iter().find(|s| s.key() == key)
    }
}
