use kaleidoscope_core::Length;
use serde::Deserialize;
use uuid::Uuid;

use crate::Files;

pub(crate) const CABINETS: Files<'static> = &[
    ("base", include_str!("../../../library/cabinets/base.toml")),
    ("wall", include_str!("../../../library/cabinets/wall.toml")),
    ("tall", include_str!("../../../library/cabinets/tall.toml")),
    (
        "vanity",
        include_str!("../../../library/cabinets/vanity.toml"),
    ),
    (
        "base-2-doors",
        include_str!("../../../library/cabinets/base-2-doors.toml"),
    ),
    (
        "base-drawer-door",
        include_str!("../../../library/cabinets/base-drawer-door.toml"),
    ),
    (
        "base-3-drawers",
        include_str!("../../../library/cabinets/base-3-drawers.toml"),
    ),
    (
        "sink-base",
        include_str!("../../../library/cabinets/sink-base.toml"),
    ),
    (
        "wall-1-door",
        include_str!("../../../library/cabinets/wall-1-door.toml"),
    ),
];

/// A Library entry a new cabinet copies its values from.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CabinetTemplate {
    pub id: Uuid,
    pub name: String,
    pub source: String,
    #[serde(rename = "type")]
    pub cabinet_type: String,
    pub width: Length,
    pub height: Length,
    pub depth: Length,
    pub toe_height: Length,
    pub toe_setback: Length,
    pub top: String,
    pub shelves: u8,
    pub elevation: Length,
    #[serde(default)]
    pub openings: Vec<OpeningTemplate>,
}

/// An opening copied into a cabinet when it is created from a template.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpeningTemplate {
    pub kind: String,
    pub doors: u8,
    pub height: Option<Length>,
}
