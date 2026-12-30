//! Layer L2: jobs, rooms, cabinets and their openings.
//!
//! A job's own fields live on its [`JOB`] entity. It comes with one [`ROOM`] named [`KITCHEN`], and every cabinet stands under it. [`Job`] holds all of them and turns into the job's document and back. A cabinet is a document entity of kind [`CABINET`]. It carries a full copy of its template's values plus `template_ref`, so it stands on its own (see `docs/decisions.md`). Its front is a stack of [`OPENING`] entities under it, ordered top to bottom by their [`Position`]. [`layout`] numbers the room's cabinets and draws their boxes and parts from their stored [`CabinetPosition`]s.

mod cabinet;
mod diagnostic;
mod fronts;
mod hardware;
mod job;
mod joint;
mod layout;
mod opening;
mod parts;
mod position;
mod room;
mod stock;

pub use cabinet::{
    CABINET, Cabinet, CabinetPosition, MAX_LENGTH, POSITION_X, POSITION_Y, PROPERTIES, Property,
    PropertyKind, Size, Spec, Toe, property,
};
pub use diagnostic::{Diagnostic, DiagnosticTarget};
pub use fronts::FrontBox;
pub use hardware::{DrawerFit, HardwareFit};
pub use job::{JOB, Job, JobFields, ReadError, Status};
pub use joint::{Joint, JointConnection, JointDefaults, JointOverrides};
pub use layout::{Bounds, Placed, Run, countertops, layout};
pub use opening::{OPENING, Opening, OpeningSpec};
pub use parts::{Band, Notch, Part, PartBox, PartName, Parts};
pub use position::Position;
pub use room::{KITCHEN, RESERVATION, ROOM, Reservation, Room};
pub use stock::{Stock, Thickness};
