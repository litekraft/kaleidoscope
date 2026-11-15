//! Cabinets and the Library templates they start from.

use std::collections::{BTreeMap, BTreeSet};

use kaleidoscope_doc::{DocError, Entity, EntityId, Op, Value};
use kaleidoscope_library::{Uuid, cabinet_templates};
use kaleidoscope_model::{CABINET, Cabinet, PROPERTIES, PropertyKind, Room, property};
use serde::Deserialize;
use serde_json::{Value as Json, json};

use crate::registry::{CommandSpec, always, params};
use crate::{CommandError, Session};

pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        id: "cabinet.templates",
        label: "Cabinet Templates",
        menu: &[],
        shortcut: None,
        params: "{}",
        enabled: always,
        run: list,
        journal: false,
    },
    CommandSpec {
        id: "cabinet.create",
        label: "New Cabinet",
        menu: &[],
        shortcut: None,
        params: r#"{"template": uuid} (from cabinet.templates)"#,
        enabled: has_room,
        run: create,
        journal: true,
    },
    CommandSpec {
        id: "cabinet.set",
        label: "Set Cabinet Property",
        menu: &[],
        shortcut: None,
        params: r#"{"id": uuid, "key": string, "value": value} (keys and kinds from cabinet.templates)"#,
        enabled: always,
        run: set,
        journal: true,
    },
    CommandSpec {
        id: "cabinet.set_many",
        label: "Set Property on Cabinets",
        menu: &[],
        shortcut: None,
        params: r#"{"ids": [uuid], "key": string, "value": value} (one undo step; keys and kinds from cabinet.templates)"#,
        enabled: always,
        run: set_many,
        journal: true,
    },
    CommandSpec {
        id: "cabinet.parts",
        label: "Cabinet Parts",
        menu: &[],
        shortcut: None,
        params: r#"{"id": uuid}"#,
        enabled: always,
        run: parts,
        journal: false,
    },
];

fn list(_: &mut Session, _: &Json) -> Result<Json, CommandError> {
    let templates: Vec<Json> = cabinet_templates()?
        .iter()
        .map(|t| json!({ "id": t.id, "name": t.name, "props": Cabinet::from_template(t).props() }))
        .collect();
    let properties: serde_json::Map<String, Json> = PROPERTIES
        .iter()
        .map(|p| {
            let kind = match p.kind {
                PropertyKind::Text => json!({ "kind": "text" }),
                PropertyKind::Choice(suggestions) => {
                    json!({ "kind": "choice", "suggestions": suggestions })
                }
                PropertyKind::Length { allows_zero } => {
                    json!({ "kind": "length", "allows_zero": allows_zero })
                }
                PropertyKind::Count { max } => json!({ "kind": "count", "max": max }),
            };
            (p.key.to_string(), kind)
        })
        .collect();
    Ok(json!({ "templates": templates, "properties": properties }))
}

fn has_room(s: &Session) -> Result<(), String> {
    match Room::find(s.document()) {
        Some(_) => Ok(()),
        None => Err(NO_ROOM.into()),
    }
}

const NO_ROOM: &str = "this job has no room for cabinets";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateParams {
    template: Uuid,
}

fn create(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    let p: CreateParams = params("cabinet.create", p)?;
    let template = cabinet_templates()?
        .iter()
        .find(|t| t.id == p.template)
        .ok_or_else(|| CommandError::BadParams {
            id: "cabinet.create".into(),
            msg: format!("no cabinet template {} in the Library", p.template),
        })?;
    let room = Room::find(s.document()).ok_or_else(|| CommandError::BadParams {
        id: "cabinet.create".into(),
        msg: NO_ROOM.into(),
    })?;
    let id = s.new_id();
    s.commit(
        format!("Create {}", template.name),
        vec![Op::Insert {
            id,
            entity: Cabinet::from_template(template).entity(room.id),
        }],
    )?;
    Ok(json!({ "id": id }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetParams {
    id: EntityId,
    key: String,
    value: Value,
}

fn set(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    let p: SetParams = params("cabinet.set", p)?;
    set_on(s, "cabinet.set", [p.id], p.key, p.value)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetManyParams {
    ids: BTreeSet<EntityId>,
    key: String,
    value: Value,
}

fn set_many(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    let p: SetManyParams = params("cabinet.set_many", p)?;
    set_on(s, "cabinet.set_many", p.ids, p.key, p.value)
}

/// Sets `key` on every cabinet in `ids` as one undo step, or changes nothing if any value or ID is refused.
fn set_on(
    s: &mut Session,
    command: &str,
    ids: impl IntoIterator<Item = EntityId>,
    key: String,
    value: Value,
) -> Result<Json, CommandError> {
    let bad = |msg: String| CommandError::BadParams {
        id: command.into(),
        msg,
    };
    let property = property(&key).ok_or_else(|| bad(format!("no cabinet property `{key}`")))?;
    property.check(&value).map_err(bad)?;
    let mut ops = Vec::new();
    for id in ids {
        let old = cabinet_entity(s, command, id)?.props.get(&key).cloned();
        if old.as_ref() != Some(&value) {
            ops.push(Op::Set {
                id,
                key: key.clone(),
                old,
                new: Some(value.clone()),
            });
        }
    }
    s.commit(format!("Set {key}"), ops)?;
    Ok(json!({}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PartsParams {
    id: EntityId,
}

fn parts(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    let p: PartsParams = params("cabinet.parts", p)?;
    Ok(json!(read_cabinet(s, "cabinet.parts", p.id)?.spec.parts()))
}

/// `Err` if `id` is missing, not a cabinet or holds a value that cannot be read.
pub(crate) fn read_cabinet(
    s: &Session,
    command: &str,
    id: EntityId,
) -> Result<Cabinet, CommandError> {
    Cabinet::read(cabinet_entity(s, command, id)?).ok_or_else(|| unreadable(command, id))
}

/// Every cabinet in the job, as numbering and placing them needs. `Err` names one that cannot be read.
pub(crate) fn read_cabinets(
    s: &Session,
    command: &str,
) -> Result<BTreeMap<EntityId, Cabinet>, CommandError> {
    Cabinet::all(s.document()).map_err(|id| unreadable(command, id))
}

fn unreadable(command: &str, id: EntityId) -> CommandError {
    CommandError::BadParams {
        id: command.into(),
        msg: format!("cabinet {id} has a value that cannot be read"),
    }
}

/// `Err` if `id` is missing or not a cabinet.
pub(crate) fn cabinet_entity<'a>(
    s: &'a Session,
    command: &str,
    id: EntityId,
) -> Result<&'a Entity, CommandError> {
    let entity = s.document().get(id).ok_or(DocError::NotFound(id))?;
    if entity.kind != CABINET {
        return Err(CommandError::BadParams {
            id: command.into(),
            msg: format!("{id} is a {}, not a cabinet", entity.kind),
        });
    }
    Ok(entity)
}
