use std::collections::BTreeSet;
use std::sync::OnceLock;

use kaleidoscope_core::Length;
use serde::Deserialize;
use uuid::Uuid;

use crate::LibraryError;

const ENTRIES: &[(&str, &str)] = &[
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
}

/// Every cabinet template in the Library, parsed once on first call.
pub fn cabinet_templates() -> Result<&'static [CabinetTemplate], LibraryError> {
    static TEMPLATES: OnceLock<Result<Vec<CabinetTemplate>, LibraryError>> = OnceLock::new();
    TEMPLATES
        .get_or_init(|| load(ENTRIES))
        .as_deref()
        .map_err(Clone::clone)
}

fn load(entries: &[(&'static str, &str)]) -> Result<Vec<CabinetTemplate>, LibraryError> {
    let mut ids = BTreeSet::new();
    entries
        .iter()
        .map(|&(entry, text)| {
            let err = |msg: String| LibraryError { entry, msg };
            let template: CabinetTemplate = toml::from_str(text).map_err(|e| err(e.to_string()))?;
            if template.id.get_version_num() != 7 {
                return Err(err(format!("id {} is not a UUIDv7", template.id)));
            }
            if !ids.insert(template.id) {
                return Err(err(format!("id {} is used twice", template.id)));
            }
            Ok(template)
        })
        .collect()
}
