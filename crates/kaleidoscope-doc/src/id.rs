use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Globally unique entity ID: the creating client plus that client's own counter. Clients never need to coordinate to mint IDs. Written as `"client:seq"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct EntityId {
    pub client: u32,
    pub seq: u64,
}

impl EntityId {
    pub const fn new(client: u32, seq: u64) -> Self {
        EntityId { client, seq }
    }
}

impl fmt::Display for EntityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.client, self.seq)
    }
}

impl FromStr for EntityId {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (client, seq) = s
            .split_once(':')
            .ok_or_else(|| format!("bad entity id `{s}`: expected `client:seq`"))?;
        let client = client
            .parse()
            .map_err(|_| format!("bad entity id `{s}`: client is not a number"))?;
        let seq = seq
            .parse()
            .map_err(|_| format!("bad entity id `{s}`: seq is not a number"))?;
        Ok(EntityId { client, seq })
    }
}

impl TryFrom<String> for EntityId {
    type Error = String;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        s.parse()
    }
}

impl From<EntityId> for String {
    fn from(id: EntityId) -> String {
        id.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_and_parse_round_trip() {
        let id = EntityId::new(7, 42);
        assert_eq!(id.to_string(), "7:42");
        assert_eq!("7:42".parse::<EntityId>(), Ok(id));
    }

    #[test]
    fn rejects_malformed_ids() {
        for bad in ["", "7", "7:", ":42", "a:1", "1:b", "1:2:3", "-1:2"] {
            assert!(bad.parse::<EntityId>().is_err(), "{bad} should not parse");
        }
    }

    #[test]
    fn serializes_as_string() {
        let json = serde_json::to_string(&EntityId::new(1, 2)).unwrap();
        assert_eq!(json, "\"1:2\"");
        assert_eq!(
            serde_json::from_str::<EntityId>(&json).unwrap(),
            EntityId::new(1, 2)
        );
    }
}
