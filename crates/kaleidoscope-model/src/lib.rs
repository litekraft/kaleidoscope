//! Layer L2: jobs, rooms and cabinets.
//!
//! A job's own fields live on its [`JOB`] entity. It comes with one [`ROOM`] named [`KITCHEN`], and every cabinet stands under it. A cabinet is a document entity of kind [`CABINET`]. It carries a full copy of its template's values plus `template_ref`, so it stands on its own (see `docs/decisions.md`). Its carcass parts come from [`Spec::carcass`] on every call and are never stored.

mod cabinet;
mod carcass;
mod job;
mod room;

pub use cabinet::{
    CABINET, Cabinet, MAX_LENGTH, PROPERTIES, Property, PropertyKind, Size, Spec, Toe, property,
};
pub use carcass::{Band, Carcass, Notch, Part};
pub use job::{JOB, Job, Status};
pub use room::{KITCHEN, ROOM, Room};
