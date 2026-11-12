use std::collections::BTreeMap;

use kaleidoscope_doc::{DocError, Document, Entity, EntityId, Op, Value};

use crate::{Cabinet, Room};

pub const JOB: &str = "job";
const NAME: &str = "name";
const STATUS: &str = "status";

/// A job's own fields. In its document they live on the single top-level entity of kind [`JOB`] (see `docs/decisions.md`, a job is one document).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub name: String,
    pub status: Status,
}

impl Job {
    /// A document holding this job's entity, under `id`, its Kitchen and its cabinets.
    pub fn document(
        &self,
        id: EntityId,
        room: &Room,
        cabinets: &BTreeMap<EntityId, Cabinet>,
    ) -> Result<Document, DocError> {
        let mut doc = Document::new();
        let mut entity = Entity::new(JOB);
        entity.props = self.props();
        doc.apply(&Op::Insert { id, entity })?;
        doc.apply(&Op::Insert {
            id: room.id,
            entity: room.entity(id),
        })?;
        for (&id, cabinet) in cabinets {
            doc.apply(&Op::Insert {
                id,
                entity: cabinet.entity(room.id),
            })?;
        }
        Ok(doc)
    }

    /// The document's job entity and its fields, or `None` if it has no readable job.
    pub fn find(doc: &Document) -> Option<(EntityId, Job)> {
        let (id, entity) = doc
            .iter()
            .find(|(_, e)| e.kind == JOB && e.parent.is_none())?;
        let text = |key| match entity.props.get(key) {
            Some(Value::Text(t)) => Some(t.as_str()),
            _ => None,
        };
        let job = Job {
            name: text(NAME)?.to_string(),
            status: Status::from_key(text(STATUS)?)?,
        };
        Some((id, job))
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
