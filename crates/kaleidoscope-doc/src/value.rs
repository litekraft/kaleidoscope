use kaleidoscope_core::Length;
use serde::{Deserialize, Serialize};

use crate::EntityId;

/// A property value. Lengths stay exact; there is deliberately no float variant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Value {
    Bool(bool),
    Int(i64),
    Length(Length),
    Text(String),
    Ref(EntityId),
}
