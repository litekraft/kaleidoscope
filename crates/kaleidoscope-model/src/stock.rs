use std::collections::BTreeMap;

use kaleidoscope_core::Length;
use kaleidoscope_doc::Value;
use serde::{Deserialize, Serialize};

use crate::parts::inches;

/// A measured stock thickness, stored as a positive length in nanometres.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Length")]
pub struct Thickness(Length);

impl TryFrom<Length> for Thickness {
    type Error = &'static str;

    fn try_from(length: Length) -> Result<Self, Self::Error> {
        if length > Length::ZERO {
            Ok(Self(length))
        } else {
            Err("stock thickness must be positive")
        }
    }
}

impl Thickness {
    pub fn length(self) -> Length {
        self.0
    }
}

/// A Kitchen's starting values or a cabinet's independent copy, including unused roles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stock {
    pub carcass: Thickness,
    pub back: Thickness,
    pub shelf: Thickness,
    pub front: Thickness,
    pub drawer_box: Thickness,
    pub drawer_bottom: Thickness,
}

impl Default for Stock {
    fn default() -> Self {
        let panel = Thickness(inches(3, 4));
        let drawer = Thickness(inches(1, 2));
        Self {
            carcass: panel,
            back: panel,
            shelf: panel,
            front: panel,
            drawer_box: drawer,
            drawer_bottom: drawer,
        }
    }
}

const CARCASS: &str = "stock.carcass";
const BACK: &str = "stock.back";
const SHELF: &str = "stock.shelf";
pub(crate) const FRONT: &str = "stock.front";
const DRAWER_BOX: &str = "stock.drawer_box";
const DRAWER_BOTTOM: &str = "stock.drawer_bottom";

impl Stock {
    /// Independently editable thicknesses on both a Kitchen and its cabinets.
    pub const KEYS: [&'static str; 6] = [CARCASS, BACK, SHELF, FRONT, DRAWER_BOX, DRAWER_BOTTOM];

    pub fn check_value(key: &str, value: &Value) -> Result<(), &'static str> {
        if !Self::KEYS.contains(&key) {
            return Err("not a stock thickness key");
        }
        let length = value
            .as_length()
            .ok_or("stock thickness must be a length")?;
        Thickness::try_from(length).map(|_| ())
    }

    pub(crate) fn read(props: &BTreeMap<String, Value>) -> Option<Self> {
        let get = |key: &str| Thickness::try_from(props.get(key)?.as_length()?).ok();
        Some(Self {
            carcass: get(CARCASS)?,
            back: get(BACK)?,
            shelf: get(SHELF)?,
            front: get(FRONT)?,
            drawer_box: get(DRAWER_BOX)?,
            drawer_bottom: get(DRAWER_BOTTOM)?,
        })
    }

    pub(crate) fn write(self, props: &mut BTreeMap<String, Value>) {
        for (key, thickness) in [
            (CARCASS, self.carcass),
            (BACK, self.back),
            (SHELF, self.shelf),
            (FRONT, self.front),
            (DRAWER_BOX, self.drawer_box),
            (DRAWER_BOTTOM, self.drawer_bottom),
        ] {
            props.insert(key.into(), Value::Length(thickness.length()));
        }
    }
}
