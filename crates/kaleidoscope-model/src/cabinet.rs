use std::collections::BTreeMap;

use kaleidoscope_core::Length;
use kaleidoscope_doc::Value;
use kaleidoscope_library::CabinetTemplate;

pub const CABINET: &str = "cabinet";

/// How a cabinet property is edited and checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyKind {
    Text,
    /// Free text; the suggestions are what the UI offers first (see `docs/decisions.md`).
    Choice(&'static [&'static str]),
    Length,
}

/// Longest length a cabinet property accepts. Anything larger is a typo, not a cabinet.
pub const MAX_LENGTH: Length = Length::from_nm(5_000_000_000);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Property {
    pub key: &'static str,
    pub kind: PropertyKind,
}

impl Property {
    /// `Err` says why the value is not allowed.
    pub fn check(&self, value: &Value) -> Result<(), String> {
        match (self.kind, value) {
            (PropertyKind::Text | PropertyKind::Choice(_), Value::Text(_)) => Ok(()),
            (PropertyKind::Length, Value::Length(l)) if *l <= Length::ZERO => {
                Err(format!("`{}` must be greater than zero", self.key))
            }
            (PropertyKind::Length, Value::Length(l)) if *l > MAX_LENGTH => {
                Err(format!("`{}` must be at most {MAX_LENGTH}", self.key))
            }
            (PropertyKind::Length, Value::Length(_)) => Ok(()),
            (PropertyKind::Length, _) => Err(format!("`{}` must be a length", self.key)),
            (PropertyKind::Text | PropertyKind::Choice(_), _) => {
                Err(format!("`{}` must be text", self.key))
            }
        }
    }
}

/// The cabinet properties a user can edit, in display order.
pub const PROPERTIES: &[Property] = &[
    Property {
        key: "name",
        kind: PropertyKind::Text,
    },
    Property {
        key: "type",
        kind: PropertyKind::Choice(&["base", "wall", "tall", "vanity"]),
    },
    Property {
        key: "width",
        kind: PropertyKind::Length,
    },
    Property {
        key: "height",
        kind: PropertyKind::Length,
    },
    Property {
        key: "depth",
        kind: PropertyKind::Length,
    },
];

pub fn property(key: &str) -> Option<&'static Property> {
    PROPERTIES.iter().find(|p| p.key == key)
}

/// The properties a new cabinet copies from its template, plus `template_ref` pointing back to it.
pub fn props_from(template: &CabinetTemplate) -> BTreeMap<String, Value> {
    BTreeMap::from([
        ("template_ref".into(), Value::Text(template.id.to_string())),
        ("name".into(), Value::Text(template.name.clone())),
        ("type".into(), Value::Text(template.cabinet_type.clone())),
        ("width".into(), Value::Length(template.width)),
        ("height".into(), Value::Length(template.height)),
        ("depth".into(), Value::Length(template.depth)),
    ])
}
