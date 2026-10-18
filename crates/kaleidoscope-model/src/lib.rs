//! Layer L2: jobs and cabinets.
//!
//! A job's own fields live on its [`JOB`] entity. A cabinet is a document entity of kind [`CABINET`]. It carries a full copy of its template's values plus `template_ref`, so it stands on its own (see `docs/decisions.md`).

mod cabinet;
mod job;

pub use cabinet::{CABINET, MAX_LENGTH, PROPERTIES, Property, PropertyKind, property, props_from};
pub use job::{JOB, Job, Status};
