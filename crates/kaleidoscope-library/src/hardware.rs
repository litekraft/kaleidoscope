//! The hardware a cabinet lists (see "What hardware an MVP cabinet lists" in `docs/decisions.md`).
//!
//! Each entry splits its fit, every number that can change a part, from its look, everything else (see "Hardware entries split fit from look"). Fits compare by value: products with equal fits build the same cabinet.

use kaleidoscope_core::Length;
use serde::Deserialize;
use uuid::Uuid;

use crate::Files;

pub(crate) const HINGES: Files<'static> = &[(
    "clip-top-blumotion-110",
    include_str!("../../../library/hinges/clip-top-blumotion-110.toml"),
)];

pub(crate) const SLIDES: Files<'static> = &[(
    "tandem-563h",
    include_str!("../../../library/slides/tandem-563h.toml"),
)];

pub(crate) const SHELF_PINS: Files<'static> = &[(
    "shelf-pin-5mm",
    include_str!("../../../library/shelf-pins/shelf-pin-5mm.toml"),
)];

pub(crate) const PULLS: Files<'static> = &[(
    "bar-pulls",
    include_str!("../../../library/pulls/bar-pulls.toml"),
)];

/// A concealed hinge, each one on its own mounting plate.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hinge {
    pub id: Uuid,
    pub name: String,
    pub source: String,
    pub plate: String,
    pub fit: HingeFit,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HingeFit {
    /// How many hinges a door takes, by its height.
    pub bands: Vec<HingeBand>,
}

/// A door up to `up_to` tall takes `hinges` hinges.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HingeBand {
    pub up_to: Length,
    pub hinges: u8,
}

/// An undermount drawer slide, bought as a pair with a pair of locking devices.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slide {
    pub id: Uuid,
    pub name: String,
    pub source: String,
    pub locking_device: String,
    pub fit: SlideFit,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlideFit {
    pub lengths: Vec<Length>,
    /// A slide fits where its length plus this is within the cabinet's inside depth.
    pub depth_clearance: Length,
    /// A drawer box is this much narrower than the cabinet's inside width.
    pub box_width_deduction: Length,
    /// A drawer box is at least this much shorter than its opening.
    pub box_height_deduction: Length,
}

/// A pin a shelf rests on, bought by the shelf.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShelfPin {
    pub id: Uuid,
    pub name: String,
    pub source: String,
    pub diameter: Length,
    pub fit: ShelfPinFit,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShelfPinFit {
    pub pins_per_shelf: u8,
}

/// A line of pulls for doors and drawer fronts, made in several hole spacings and finishes.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pull {
    pub id: Uuid,
    pub name: String,
    pub source: String,
    pub finishes: Vec<String>,
    pub fit: PullFit,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PullFit {
    pub hole_spacings: Vec<Length>,
}
