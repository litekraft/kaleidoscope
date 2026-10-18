use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Globally unique entity ID. The app mints UUIDv7s, so IDs never collide and never need coordination, and tests mint deterministic ones (see `docs/decisions.md`, operation log). Written as a hyphenated UUID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EntityId(Uuid);

impl EntityId {
    pub const fn from_uuid(uuid: Uuid) -> Self {
        EntityId(uuid)
    }

    pub const fn from_u128(v: u128) -> Self {
        EntityId(Uuid::from_u128(v))
    }

    pub const fn uuid(self) -> Uuid {
        self.0
    }
}

impl fmt::Display for EntityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for EntityId {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Uuid::try_parse(s)
            .map(EntityId)
            .map_err(|e| format!("bad entity id `{s}`: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "01a14f98-58bf-75ce-a7b2-9ea3f4a14603";

    #[test]
    fn display_and_parse_round_trip() {
        let id: EntityId = ID.parse().unwrap();
        assert_eq!(id.to_string(), ID);
    }

    #[test]
    fn rejects_malformed_ids() {
        for bad in ["", "7:42", "01a14f98-58bf-75ce-a7b2", "not-a-uuid"] {
            assert!(bad.parse::<EntityId>().is_err(), "{bad} should not parse");
        }
    }

    #[test]
    fn serializes_as_a_string() {
        let id: EntityId = ID.parse().unwrap();
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(json, format!("\"{ID}\""));
        assert_eq!(serde_json::from_str::<EntityId>(&json).unwrap(), id);
        assert!(serde_json::from_str::<EntityId>("\"7:42\"").is_err());
    }
}
