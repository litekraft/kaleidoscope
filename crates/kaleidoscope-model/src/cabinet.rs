use std::collections::BTreeMap;

use kaleidoscope_core::Length;
use kaleidoscope_doc::{Document, Entity, EntityId, Value};
use kaleidoscope_library::{CabinetTemplate, Uuid};
use serde::{Deserialize, Serialize};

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
        key: NAME,
        kind: PropertyKind::Text,
    },
    Property {
        key: TYPE,
        kind: PropertyKind::Choice(&["base", "wall", "tall", "vanity"]),
    },
    Property {
        key: WIDTH,
        kind: PropertyKind::Length,
    },
    Property {
        key: HEIGHT,
        kind: PropertyKind::Length,
    },
    Property {
        key: DEPTH,
        kind: PropertyKind::Length,
    },
];

pub fn property(key: &str) -> Option<&'static Property> {
    PROPERTIES.iter().find(|p| p.key == key)
}

const TEMPLATE_REF: &str = "template_ref";
const NAME: &str = "name";
const TYPE: &str = "type";
const WIDTH: &str = "size.width";
const HEIGHT: &str = "size.height";
const DEPTH: &str = "size.depth";

/// A cabinet: the template it was copied from and its spec. In its job's document the spec's leaves are properties of an entity of kind [`CABINET`], keyed by their path in the spec (`size.width`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cabinet {
    pub template_ref: Uuid,
    pub spec: Spec,
}

/// Everything about a cabinet besides its links, nested by topic. Stored as JSON; changing its shape needs a migration that rewrites every saved spec (see `docs/decisions.md`, a cabinet's parameters are a JSON spec).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub name: String,
    #[serde(rename = "type")]
    pub cabinet_type: String,
    pub size: Size,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Size {
    pub width: Length,
    pub height: Length,
    pub depth: Length,
}

impl Cabinet {
    /// A full copy of the template's values, with `template_ref` pointing back to it.
    pub fn from_template(template: &CabinetTemplate) -> Self {
        Cabinet {
            template_ref: template.id,
            spec: Spec {
                name: template.name.clone(),
                cabinet_type: template.cabinet_type.clone(),
                size: Size {
                    width: template.width,
                    height: template.height,
                    depth: template.depth,
                },
            },
        }
    }

    /// An entity holding this cabinet under its room (see `docs/decisions.md`, a room lays its cabinets out along one wall).
    pub fn entity(&self, room: EntityId) -> Entity {
        let mut entity = Entity::new(CABINET);
        entity.parent = Some(room);
        entity.props = self.props();
        entity
    }

    /// `Err` says which value `cabinet.set` would refuse, such as a cabinet loaded from an edited database.
    pub fn check(&self) -> Result<(), String> {
        self.props()
            .iter()
            .filter_map(|(key, value)| property(key).map(|p| p.check(value)))
            .collect()
    }

    /// Every cabinet in `doc`. `Err` names a cabinet entity that cannot be read.
    pub fn all(doc: &Document) -> Result<BTreeMap<EntityId, Cabinet>, EntityId> {
        doc.iter()
            .filter(|(_, e)| e.kind == CABINET)
            .map(|(id, e)| Cabinet::read(e).map(|c| (id, c)).ok_or(id))
            .collect()
    }

    /// `None` if a field of the cabinet entity is missing or unreadable.
    fn read(entity: &Entity) -> Option<Cabinet> {
        let text = |key| match entity.props.get(key) {
            Some(Value::Text(t)) => Some(t.clone()),
            _ => None,
        };
        let length = |key| match entity.props.get(key) {
            Some(Value::Length(l)) => Some(*l),
            _ => None,
        };
        Some(Cabinet {
            template_ref: Uuid::try_parse(&text(TEMPLATE_REF)?).ok()?,
            spec: Spec {
                name: text(NAME)?,
                cabinet_type: text(TYPE)?,
                size: Size {
                    width: length(WIDTH)?,
                    height: length(HEIGHT)?,
                    depth: length(DEPTH)?,
                },
            },
        })
    }

    /// The entity's properties: `template_ref` and each leaf of the spec under its path.
    pub fn props(&self) -> BTreeMap<String, Value> {
        let Spec {
            name,
            cabinet_type,
            size,
        } = &self.spec;
        BTreeMap::from([
            (
                TEMPLATE_REF.into(),
                Value::Text(self.template_ref.to_string()),
            ),
            (NAME.into(), Value::Text(name.clone())),
            (TYPE.into(), Value::Text(cabinet_type.clone())),
            (WIDTH.into(), Value::Length(size.width)),
            (HEIGHT.into(), Value::Length(size.height)),
            (DEPTH.into(), Value::Length(size.depth)),
        ])
    }
}
