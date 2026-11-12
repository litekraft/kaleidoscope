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
    pub toe_height: Length,
    pub toe_setback: Length,
    pub top: String,
    pub shelves: u8,
    pub elevation: Length,
}

/// Every cabinet template in the Library, parsed once on first call.
pub fn cabinet_templates() -> Result<&'static [CabinetTemplate], LibraryError> {
    static TEMPLATES: OnceLock<Result<Vec<CabinetTemplate>, LibraryError>> = OnceLock::new();
    TEMPLATES
        .get_or_init(|| load(ENTRIES))
        .as_deref()
        .map_err(Clone::clone)
}

/// Ids are checked for uniqueness among cabinet templates, which today is the whole Library. A second entry type needs this check across all types.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str) -> String {
        format!(
            "id = \"{id}\"\nname = \"Test\"\nsource = \"test\"\ntype = \"base\"\nwidth = 1\nheight = 1\ndepth = 1\ntoe_height = 1\ntoe_setback = 1\ntop = \"stretchers\"\nshelves = 1\nelevation = 0\n"
        )
    }

    const V7: &str = "01a14f98-58bf-75ce-a7b2-000000000001";

    #[test]
    fn rejects_an_id_used_twice() {
        let (a, b) = (entry(V7), entry(V7));
        assert_eq!(
            load(&[("a", &a), ("b", &b)]),
            Err(LibraryError {
                entry: "b",
                msg: format!("id {V7} is used twice"),
            })
        );
    }

    #[test]
    fn rejects_an_id_that_is_not_v7() {
        let v4 = "01a14f98-58bf-45ce-a7b2-000000000001";
        let a = entry(v4);
        assert_eq!(
            load(&[("a", &a)]),
            Err(LibraryError {
                entry: "a",
                msg: format!("id {v4} is not a UUIDv7"),
            })
        );
    }
}
