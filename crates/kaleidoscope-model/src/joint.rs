use std::collections::BTreeMap;

use kaleidoscope_doc::Value;
use serde::{Deserialize, Serialize};

/// The selected construction for both sides of a straight-case connection.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Joint {
    #[default]
    Butt,
    Stopped,
}

impl Joint {
    pub const fn key(self) -> &'static str {
        match self {
            Self::Butt => "butt",
            Self::Stopped => "stopped",
        }
    }

    fn read(value: &Value) -> Option<Self> {
        match value.as_text()? {
            "butt" => Some(Self::Butt),
            "stopped" => Some(Self::Stopped),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JointConnection {
    Bottom,
    FullTop,
}

impl JointConnection {
    pub const fn property(self) -> &'static str {
        match self {
            Self::Bottom => "joint.bottom",
            Self::FullTop => "joint.full_top",
        }
    }
}

/// A Kitchen's defaults, resolved when parts are derived, not copied on cabinet creation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JointDefaults {
    pub bottom: Joint,
    pub full_top: Joint,
}

/// An explicit choice is kept even when it equals the Kitchen default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JointOverrides {
    #[serde(deserialize_with = "Option::deserialize")]
    pub bottom: Option<Joint>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub full_top: Option<Joint>,
}

impl JointDefaults {
    pub(crate) fn read(props: &BTreeMap<String, Value>) -> Option<Self> {
        Some(Self {
            bottom: Joint::read(props.get(JointConnection::Bottom.property())?)?,
            full_top: Joint::read(props.get(JointConnection::FullTop.property())?)?,
        })
    }

    pub(crate) fn write(self, props: &mut BTreeMap<String, Value>) {
        JointOverrides {
            bottom: Some(self.bottom),
            full_top: Some(self.full_top),
        }
        .write(props);
    }
}

impl JointOverrides {
    pub(crate) fn read(props: &BTreeMap<String, Value>) -> Option<Self> {
        let read = |connection: JointConnection| match props.get(connection.property()) {
            Some(value) => Joint::read(value).map(Some),
            None => Some(None),
        };
        Some(Self {
            bottom: read(JointConnection::Bottom)?,
            full_top: read(JointConnection::FullTop)?,
        })
    }

    pub(crate) fn write(self, props: &mut BTreeMap<String, Value>) {
        for (connection, joint) in [
            (JointConnection::Bottom, self.bottom),
            (JointConnection::FullTop, self.full_top),
        ] {
            if let Some(joint) = joint {
                props.insert(
                    connection.property().into(),
                    Value::Text(joint.key().into()),
                );
            }
        }
    }
}
