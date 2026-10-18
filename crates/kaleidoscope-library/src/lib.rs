//! Layer L1: Library entry types and their validation.
//!
//! Entries are TOML files under `library/`, embedded at compile time and parsed on first use (see `docs/decisions.md` and `library/README.md`).

mod cabinet;

use std::fmt;

pub use cabinet::{CabinetTemplate, cabinet_templates};
pub use uuid::Uuid;

/// A Library entry that failed to load. Names the entry's file stem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryError {
    pub entry: &'static str,
    pub msg: String,
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Library entry `{}`: {}", self.entry, self.msg)
    }
}

impl std::error::Error for LibraryError {}
