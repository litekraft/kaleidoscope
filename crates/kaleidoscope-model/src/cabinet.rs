use std::collections::BTreeMap;

use kaleidoscope_core::Length;
use kaleidoscope_doc::{Document, Entity, EntityId, Value};
use kaleidoscope_library::{CabinetTemplate, Uuid};
use serde::{Deserialize, Serialize};

use crate::{Joint, JointConnection, JointDefaults, JointOverrides};

pub const CABINET: &str = "cabinet";

/// How a cabinet property is edited and checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyKind {
    Text,
    /// Free text; the suggestions are what the UI offers first (see `docs/decisions.md`).
    Choice(&'static [&'static str]),
    /// At most [`MAX_LENGTH`], and above zero unless it `allows_zero`.
    Length {
        allows_zero: bool,
    },
    /// A whole number from 0 to `max`.
    Count {
        max: u8,
    },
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
            (PropertyKind::Length { allows_zero: true }, Value::Length(l)) if *l < Length::ZERO => {
                Err(format!("`{}` must be zero or more", self.key))
            }
            (PropertyKind::Length { allows_zero: false }, Value::Length(l))
                if *l <= Length::ZERO =>
            {
                Err(format!("`{}` must be greater than zero", self.key))
            }
            (PropertyKind::Length { .. }, Value::Length(l)) if *l > MAX_LENGTH => {
                Err(format!("`{}` must be at most {MAX_LENGTH}", self.key))
            }
            (PropertyKind::Length { .. }, Value::Length(_)) => Ok(()),
            (PropertyKind::Length { .. }, _) => Err(format!("`{}` must be a length", self.key)),
            (PropertyKind::Count { max }, Value::Int(n)) if (0..=i64::from(max)).contains(n) => {
                Ok(())
            }
            (PropertyKind::Count { max }, _) => Err(format!(
                "`{}` must be a whole number from 0 to {max}",
                self.key
            )),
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
        kind: PropertyKind::Choice(&["base", "wall", "tall"]),
    },
    Property {
        key: WIDTH,
        kind: PropertyKind::Length { allows_zero: false },
    },
    Property {
        key: HEIGHT,
        kind: PropertyKind::Length { allows_zero: false },
    },
    Property {
        key: DEPTH,
        kind: PropertyKind::Length { allows_zero: false },
    },
    Property {
        key: TOE_HEIGHT,
        kind: PropertyKind::Length { allows_zero: true },
    },
    Property {
        key: TOE_SETBACK,
        kind: PropertyKind::Length { allows_zero: true },
    },
    Property {
        key: TOP,
        kind: PropertyKind::Choice(&[STRETCHERS, FULL_TOP]),
    },
    Property {
        key: SHELVES,
        kind: PropertyKind::Count { max: 20 },
    },
    Property {
        key: POSITION_Y,
        kind: PropertyKind::Length { allows_zero: true },
    },
];

pub fn property(key: &str) -> Option<&'static Property> {
    PROPERTIES.iter().find(|p| p.key == key)
}

const TEMPLATE_REF: &str = "template_ref";
const NAME: &str = "name";
const TYPE: &str = "type";
const WIDTH: &str = "size.width";
pub(crate) const HEIGHT: &str = "size.height";
pub(crate) const DEPTH: &str = "size.depth";
pub(crate) const TOE_HEIGHT: &str = "toe.height";
pub(crate) const TOE_SETBACK: &str = "toe.setback";
pub(crate) const TOP: &str = "top";
pub(crate) const SHELVES: &str = "shelves";
pub const POSITION_X: &str = "position.x";
pub const POSITION_Y: &str = "position.y";
const POSITION_Z: &str = "position.z";

/// The `top` values the parts know.
pub(crate) const STRETCHERS: &str = "stretchers";
pub(crate) const FULL_TOP: &str = "full top";

/// A cabinet: the template it was copied from and its spec. In its job's document the spec's leaves are properties of an entity of kind [`CABINET`], keyed by their path in the spec (`size.width`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cabinet {
    pub template_ref: Uuid,
    pub spec: Spec,
}

/// Everything about a cabinet besides its links, nested by topic. Stored as JSON, versioned by the database migrations (see `docs/decisions.md`, a cabinet's parameters are a JSON spec).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub name: String,
    #[serde(rename = "type")]
    pub cabinet_type: String,
    pub size: Size,
    pub toe: Toe,
    pub top: String,
    pub shelves: u8,
    pub position: CabinetPosition,
    pub stock: crate::Stock,
    pub joint_overrides: JointOverrides,
}

impl Spec {
    /// Resolve a connection. A stretcher case has no full-top connection;
    /// its stored override still applies if it is changed back to a full top.
    pub fn effective_joint(
        &self,
        connection: JointConnection,
        defaults: JointDefaults,
    ) -> Option<Joint> {
        match connection {
            JointConnection::Bottom => Some(self.joint_overrides.bottom.unwrap_or(defaults.bottom)),
            JointConnection::FullTop if self.top == FULL_TOP => {
                Some(self.joint_overrides.full_top.unwrap_or(defaults.full_top))
            }
            JointConnection::FullTop => None,
        }
    }
}

/// The left/bottom/back corner of the box in room space, in exact lengths.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CabinetPosition {
    pub x: Length,
    pub y: Length,
    pub z: Length,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Size {
    pub width: Length,
    pub height: Length,
    pub depth: Length,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Toe {
    pub height: Length,
    pub setback: Length,
}

impl Cabinet {
    /// A standalone template with the starting stock of a new Kitchen.
    pub fn from_template(template: &CabinetTemplate) -> Self {
        Self::from_template_with_stock(template, crate::Stock::default())
    }

    /// Copy the template and all six starting values from the target Kitchen.
    pub fn from_template_with_stock(template: &CabinetTemplate, stock: crate::Stock) -> Self {
        Cabinet {
            template_ref: template.id,
            spec: Spec {
                stock,
                joint_overrides: JointOverrides::default(),
                name: template.name.clone(),
                cabinet_type: template.cabinet_type.clone(),
                size: Size {
                    width: template.width,
                    height: template.height,
                    depth: template.depth,
                },
                toe: Toe {
                    height: template.toe_height,
                    setback: template.toe_setback,
                },
                top: template.top.clone(),
                shelves: template.shelves,
                position: CabinetPosition {
                    y: template.elevation,
                    ..CabinetPosition::default()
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
            .collect::<Result<(), _>>()?;
        let bounds = self.spec.bounds();
        if bounds
            .min
            .into_iter()
            .zip(bounds.size)
            .any(|(min, size)| min.checked_add(size).is_none())
        {
            return Err("the cabinet box exceeds the range of room coordinates".into());
        }
        Ok(())
    }

    /// Every cabinet in `doc`. `Err` names a cabinet entity that cannot be read.
    pub fn all(doc: &Document) -> Result<BTreeMap<EntityId, Cabinet>, EntityId> {
        doc.iter()
            .filter(|(_, e)| e.kind == CABINET)
            .map(|(id, e)| Cabinet::read(e).map(|c| (id, c)).ok_or(id))
            .collect()
    }

    /// `None` if a field of the cabinet entity is missing or unreadable.
    pub fn read(entity: &Entity) -> Option<Cabinet> {
        let prop = |key| entity.props.get(key);
        let text = |key| prop(key).and_then(Value::as_text).map(str::to_string);
        let length = |key| prop(key).and_then(Value::as_length);
        let count = |key| {
            prop(key)
                .and_then(Value::as_int)
                .and_then(|n| u8::try_from(n).ok())
        };
        Some(Cabinet {
            template_ref: Uuid::try_parse(&text(TEMPLATE_REF)?).ok()?,
            spec: Spec {
                stock: crate::Stock::read(&entity.props)?,
                joint_overrides: JointOverrides::read(&entity.props)?,
                name: text(NAME)?,
                cabinet_type: text(TYPE)?,
                size: Size {
                    width: length(WIDTH)?,
                    height: length(HEIGHT)?,
                    depth: length(DEPTH)?,
                },
                toe: Toe {
                    height: length(TOE_HEIGHT)?,
                    setback: length(TOE_SETBACK)?,
                },
                top: text(TOP)?,
                shelves: count(SHELVES)?,
                position: CabinetPosition {
                    x: length(POSITION_X)?,
                    y: length(POSITION_Y)?,
                    z: length(POSITION_Z)?,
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
            toe,
            top,
            shelves,
            position,
            stock,
            joint_overrides,
        } = &self.spec;
        let mut props = BTreeMap::from([
            (
                TEMPLATE_REF.into(),
                Value::Text(self.template_ref.to_string()),
            ),
            (NAME.into(), Value::Text(name.clone())),
            (TYPE.into(), Value::Text(cabinet_type.clone())),
            (WIDTH.into(), Value::Length(size.width)),
            (HEIGHT.into(), Value::Length(size.height)),
            (DEPTH.into(), Value::Length(size.depth)),
            (TOE_HEIGHT.into(), Value::Length(toe.height)),
            (TOE_SETBACK.into(), Value::Length(toe.setback)),
            (TOP.into(), Value::Text(top.clone())),
            (SHELVES.into(), Value::Int((*shelves).into())),
            (POSITION_X.into(), Value::Length(position.x)),
            (POSITION_Y.into(), Value::Length(position.y)),
            (POSITION_Z.into(), Value::Length(position.z)),
        ]);
        stock.write(&mut props);
        joint_overrides.write(&mut props);
        props
    }
}
