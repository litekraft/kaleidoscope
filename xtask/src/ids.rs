//! Gives Library entries their `id`. Authors leave it out of a new entry, and the pre-commit hook mints a UUIDv7 once, so the id stays fixed from the first commit on.

use std::fs;
use std::path::{Path, PathBuf};

use uuid::Uuid;

/// `text` with `id` as its first line, or `None` when it already has one.
pub fn with_id(text: &str, id: Uuid) -> Result<Option<String>, String> {
    let table: toml::Table = text.parse().map_err(|e| format!("{e}"))?;
    if table.contains_key("id") {
        return Ok(None);
    }
    Ok(Some(format!("id = \"{id}\"\n{text}")))
}

/// Mints an id into every entry under `library` that lacks one, and returns the files it changed.
pub fn mint(library: &Path) -> Result<Vec<PathBuf>, String> {
    let mut changed = Vec::new();
    for path in toml_files(library)? {
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let Some(text) =
            with_id(&text, Uuid::now_v7()).map_err(|e| format!("{}: {e}", path.display()))?
        else {
            continue;
        };
        fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        changed.push(path);
    }
    Ok(changed)
}

fn toml_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "toml") {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: Uuid = Uuid::from_u128(0x01a14f98_58bf_75ce_a7b2_9ea3f4a14603);

    #[test]
    fn prepends_an_id_to_an_entry_without_one() {
        assert_eq!(
            with_id("name = \"Base\"\n", ID),
            Ok(Some(
                "id = \"01a14f98-58bf-75ce-a7b2-9ea3f4a14603\"\nname = \"Base\"\n".into()
            ))
        );
    }

    #[test]
    fn leaves_an_existing_id_alone() {
        let text = "name = \"Base\"\nid = \"01a14f98-58bf-75ce-a7b2-000000000001\"\n";
        assert_eq!(with_id(text, ID), Ok(None));
    }

    #[test]
    fn an_id_inside_a_table_does_not_count() {
        let minted = with_id("[hinge]\nid = \"x\"\n", ID).unwrap();
        assert!(minted.is_some_and(|t| t.starts_with("id = ")));
    }

    #[test]
    fn refuses_invalid_toml() {
        assert!(with_id("name = ", ID).is_err());
    }
}
