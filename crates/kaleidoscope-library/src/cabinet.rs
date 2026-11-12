use kaleidoscope_core::Length;
use serde::Deserialize;
use uuid::Uuid;

use crate::{Entry, Files};

pub(crate) const ENTRIES: Files<'static> = &[
    ("base", include_str!("../../../library/cabinets/base.toml")),
    ("wall", include_str!("../../../library/cabinets/wall.toml")),
    ("tall", include_str!("../../../library/cabinets/tall.toml")),
    (
        "vanity",
        include_str!("../../../library/cabinets/vanity.toml"),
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
}

impl Entry for CabinetTemplate {
    fn id(&self) -> Uuid {
        self.id
    }
}
