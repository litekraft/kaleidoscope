//! The openings that divide a cabinet's front. `entity.delete` deletes one, as it does a cabinet.

use kaleidoscope_core::Length;
use kaleidoscope_doc::{DocError, EntityId, Op};
use kaleidoscope_model::{OPENING, Opening, OpeningSpec, Position};
use serde::{Deserialize, Deserializer};
use serde_json::{Value as Json, json};

use crate::cabinet::cabinet_entity;
use crate::registry::{CommandSpec, always, params};
use crate::{CommandError, Session};

pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        id: "opening.add",
        label: "Add Opening",
        menu: &[],
        shortcut: None,
        params: r#"{"cabinet": uuid, "kind": "drawer" | "doors" | string, "doors": 1 | 2, "height"?: nm} (adds it at the bottom; no height takes an equal share)"#,
        enabled: always,
        run: add,
        journal: true,
    },
    CommandSpec {
        id: "opening.set",
        label: "Edit Opening",
        menu: &[],
        shortcut: None,
        params: r#"{"id": uuid, "kind"?: "drawer" | "doors" | string, "doors"?: 1 | 2, "height"?: nm | null} (a null height takes an equal share)"#,
        enabled: always,
        run: set,
        journal: true,
    },
];

pub(crate) fn unreadable(command: &str, id: EntityId) -> CommandError {
    CommandError::bad_params(
        command,
        format!("opening {id} has a value that cannot be read"),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddParams {
    cabinet: EntityId,
    kind: String,
    doors: u8,
    height: Option<Length>,
}

fn add(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    let command = "opening.add";
    let p: AddParams = params(command, p)?;
    cabinet_entity(s, command, p.cabinet)?;
    let spec = OpeningSpec {
        kind: p.kind,
        doors: p.doors,
        height: p.height,
    };
    spec.check()
        .map_err(|msg| CommandError::bad_params(command, msg))?;
    let stack = Opening::stack(s.document(), p.cabinet).map_err(|id| unreadable(command, id))?;
    let position = match stack.last() {
        Some((_, bottom)) => bottom.position.after(),
        None => Position::first(),
    };
    let opening = Opening {
        cabinet: p.cabinet,
        position,
        spec,
    };
    let id = s.new_id();
    s.commit(
        "Add opening",
        vec![Op::Insert {
            id,
            entity: opening.entity(),
        }],
    )?;
    Ok(json!({ "id": id }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetParams {
    id: EntityId,
    kind: Option<String>,
    doors: Option<u8>,
    #[serde(default, deserialize_with = "nullable")]
    height: Option<Option<Length>>,
}

/// Tells `"height": null`, an equal share, from leaving the height as it is.
fn nullable<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<Length>>, D::Error> {
    Option::deserialize(d).map(Some)
}

fn set(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    let command = "opening.set";
    let p: SetParams = params(command, p)?;
    let entity = s.document().get(p.id).ok_or(DocError::NotFound(p.id))?;
    if entity.kind != OPENING {
        return Err(CommandError::bad_params(
            command,
            format!("{} is a {}, not an opening", p.id, entity.kind),
        ));
    }
    let mut opening =
        Opening::read(s.document(), entity).ok_or_else(|| unreadable(command, p.id))?;
    if let Some(kind) = p.kind {
        opening.spec.kind = kind;
    }
    if let Some(doors) = p.doors {
        opening.spec.doors = doors;
    }
    if let Some(height) = p.height {
        opening.spec.height = height;
    }
    opening
        .spec
        .check()
        .map_err(|msg| CommandError::bad_params(command, msg))?;
    let ops = opening.ops_from(s.document(), p.id)?;
    s.commit("Edit opening", ops)?;
    Ok(json!({}))
}
