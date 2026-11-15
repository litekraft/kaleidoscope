//! Layer L2: jobs, rooms and cabinets.
//!
//! A job's own fields live on its [`JOB`] entity. It comes with one [`ROOM`] named [`KITCHEN`], and every cabinet stands under it. [`Job`] holds all of them and turns into the job's document and back. A cabinet is a document entity of kind [`CABINET`]. It carries a full copy of its template's values plus `template_ref`, so it stands on its own (see `docs/decisions.md`). [`layout`] numbers the room's cabinets and places each one and its parts along the wall.

mod cabinet;
mod job;
mod layout;
mod parts;
mod room;

pub use cabinet::{
    CABINET, Cabinet, MAX_LENGTH, PROPERTIES, Property, PropertyKind, Size, Spec, Toe, property,
};
pub use job::{JOB, Job, JobFields, ReadError, Status};
pub use layout::{Bounds, Placed, Run, layout};
pub use parts::{Band, Notch, Part, PartBox, PartName, Parts};
pub use room::{KITCHEN, ROOM, Room};
