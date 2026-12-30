//! Cabinets and the Library templates they start from.

mod placement;

use std::collections::{BTreeMap, BTreeSet};

use kaleidoscope_doc::{DocError, Entity, EntityId, Op, Value};
use kaleidoscope_library::{Uuid, cabinet_templates};
use kaleidoscope_model::{
    CABINET, Cabinet, Joint, JointConnection, Opening, OpeningSpec, POSITION_Y, PROPERTIES,
    Position, PropertyKind, Room, Run, Stock, property,
};
use serde::Deserialize;
use serde_json::{Value as Json, json};

use crate::registry::{CommandKind, CommandSpec, always, params};
use crate::{CommandError, Session};

pub use self::placement::PlacementBlocker;
use self::placement::require_fit;

pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        id: "cabinet.templates",
        label: "Cabinet Templates",
        menu: &[],
        shortcut: None,
        params: "{}",
        enabled: always,
        run: list,
        kind: CommandKind::Query,
    },
    CommandSpec {
        id: "cabinet.create",
        label: "New Cabinet",
        menu: &[],
        shortcut: None,
        params: r#"{"template": uuid} (from cabinet.templates)"#,
        enabled: has_room,
        run: create,
        kind: CommandKind::Edit,
    },
    CommandSpec {
        id: "cabinet.duplicate",
        label: "Duplicate Cabinet",
        menu: &[],
        shortcut: None,
        params: r#"{"id": uuid} (append a copy to its run)"#,
        enabled: has_room,
        run: duplicate,
        kind: CommandKind::Edit,
    },
    CommandSpec {
        id: "cabinet.set",
        label: "Set Cabinet Property",
        menu: &[],
        shortcut: None,
        params: r#"{"id": uuid, "key": string, "value": value} (keys and kinds from cabinet.templates)"#,
        enabled: always,
        run: set,
        kind: CommandKind::Edit,
    },
    CommandSpec {
        id: "cabinet.set_many",
        label: "Set Property on Cabinets",
        menu: &[],
        shortcut: None,
        params: r#"{"ids": [uuid], "key": string, "value": value} (one undo step; keys and kinds from cabinet.templates)"#,
        enabled: always,
        run: set_many,
        kind: CommandKind::Edit,
    },
    CommandSpec {
        id: "room.set_stock",
        label: "Set Kitchen Stock",
        menu: &[],
        shortcut: None,
        params: r#"{"key": string, "value": {"length": integer}} (stock.* key from cabinet.templates; sets every cabinet and future additions)"#,
        enabled: has_room,
        run: set_stock,
        kind: CommandKind::Edit,
    },
    CommandSpec {
        id: "room.set_joint",
        label: "Set Kitchen Joint Default",
        menu: &[],
        shortcut: None,
        params: r#"{"connection": "bottom" | "full_top", "joint": "butt" | "stopped"}"#,
        enabled: has_room,
        run: set_joint_default,
        kind: CommandKind::Edit,
    },
    CommandSpec {
        id: "cabinet.set_joint",
        label: "Set Cabinet Joint Override",
        menu: &[],
        shortcut: None,
        params: r#"{"id": uuid, "connection": "bottom" | "full_top", "joint": "butt" | "stopped" | null} (null inherits)"#,
        enabled: always,
        run: set_joint_override,
        kind: CommandKind::Edit,
    },
    CommandSpec {
        id: "cabinet.preview_move",
        label: "Preview Cabinet Move",
        menu: &[],
        shortcut: None,
        params: r#"{"id": uuid, "x": integer} (nanometres from the left wall end)"#,
        enabled: always,
        run: placement::preview_move,
        kind: CommandKind::Query,
    },
    CommandSpec {
        id: "cabinet.move",
        label: "Move Cabinet",
        menu: &[],
        shortcut: None,
        params: r#"{"id": uuid, "x": integer} (nanometres from the left wall end)"#,
        enabled: always,
        run: placement::move_cabinet,
        kind: CommandKind::Edit,
    },
    CommandSpec {
        id: "cabinet.parts",
        label: "Cabinet Parts",
        menu: &[],
        shortcut: None,
        params: r#"{"id": uuid}"#,
        enabled: always,
        run: parts,
        kind: CommandKind::Query,
    },
];

fn list(s: &mut Session, _: &Json) -> Result<Json, CommandError> {
    let stock = Room::find(s.document())
        .map(|room| room.stock)
        .unwrap_or_default();
    let templates: Vec<Json> = cabinet_templates()?
        .iter()
        .map(|t| {
            json!({
                "id": t.id,
                "name": t.name,
                "props": Cabinet::from_template_with_stock(t, stock).props(),
                "openings": t.openings.iter().map(|opening| json!({
                    "kind": opening.kind,
                    "doors": opening.doors,
                    "height": opening.height,
                })).collect::<Vec<_>>(),
            })
        })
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
        .chain(Stock::KEYS.map(|key| {
            (
                key.to_owned(),
                json!({"kind": "length", "allows_zero": false}),
            )
        }))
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

pub(crate) fn read_room(s: &Session, command: &str) -> Result<Room, CommandError> {
    Room::find(s.document()).ok_or_else(|| CommandError::bad_params(command, NO_ROOM))
}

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
        .ok_or_else(|| {
            CommandError::bad_params(
                "cabinet.create",
                format!("no cabinet template {} in the Library", p.template),
            )
        })?;
    let room = read_room(s, "cabinet.create")?;
    let cabinet = Cabinet::from_template_with_stock(template, room.stock);
    let openings = template.openings.iter().map(|opening| OpeningSpec {
        kind: opening.kind.clone(),
        doors: opening.doors,
        height: opening.height,
    });
    insert_at_end(s, "cabinet.create", &room, cabinet, openings, "Create")
}

fn duplicate(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    const COMMAND: &str = "cabinet.duplicate";
    let CabinetParams { id } = params(COMMAND, p)?;
    let room = read_room(s, COMMAND)?;
    let cabinet = read_cabinet(s, COMMAND, id)?;
    let stack =
        Opening::stack(s.document(), id).map_err(|id| crate::opening::unreadable(COMMAND, id))?;
    let openings = stack.into_iter().map(|(_, opening)| opening.spec);
    insert_at_end(s, COMMAND, &room, cabinet, openings, "Duplicate")
}

fn insert_at_end(
    s: &mut Session,
    command: &str,
    room: &Room,
    mut cabinet: Cabinet,
    openings: impl IntoIterator<Item = OpeningSpec>,
    verb: &str,
) -> Result<Json, CommandError> {
    let cabinets = read_cabinets(s, command)?;
    append(&mut cabinet, &cabinets);
    require_fit(command, room, &cabinet, cabinets.iter())?;
    let id = s.new_id();
    let mut ops = vec![Op::Insert {
        id,
        entity: cabinet.entity(room.id),
    }];
    let mut position = Position::first();
    for spec in openings {
        spec.check().map_err(|message| {
            CommandError::bad_params(command, format!("invalid opening: {message}"))
        })?;
        ops.push(Op::Insert {
            id: s.new_id(),
            entity: Opening {
                cabinet: id,
                position: position.clone(),
                spec,
            }
            .entity(),
        });
        position = position.after();
    }
    s.commit(format!("{verb} {}", cabinet.spec.name), ops)?;
    Ok(json!({ "id": id }))
}

fn append(cabinet: &mut Cabinet, existing: &BTreeMap<EntityId, Cabinet>) {
    let run = cabinet.spec.run();
    cabinet.spec.position.x = existing
        .values()
        .filter(|other| other.spec.run() == run)
        .map(|other| other.spec.bounds().right())
        .max()
        .unwrap_or_default();
    if run == Run::Wall {
        let mut floor_boxes: Vec<_> = existing
            .values()
            .filter(|other| other.spec.run() == Run::Base)
            .map(|other| other.spec.bounds())
            .collect();
        floor_boxes.sort_unstable_by_key(|bounds| bounds.min[0]);
        for bounds in floor_boxes {
            if cabinet.spec.bounds().overlaps(bounds) {
                cabinet.spec.position.x = bounds.right();
            }
        }
    }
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetStockParams {
    key: String,
    value: Value,
}

fn set_stock(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    const COMMAND: &str = "room.set_stock";
    let SetStockParams { key, value } = params(COMMAND, p)?;
    Stock::check_value(&key, &value).map_err(|msg| CommandError::bad_params(COMMAND, msg))?;
    let room = read_room(s, COMMAND)?;
    let ops = s
        .document()
        .iter()
        .filter(|(id, entity)| *id == room.id || entity.kind == CABINET)
        .filter_map(|(id, entity)| change(id, entity, &key, Some(&value)))
        .collect();
    s.commit(format!("Set Kitchen {key}"), ops)?;
    Ok(json!({}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JointDefaultParams {
    connection: JointConnection,
    joint: Joint,
}

fn set_joint_default(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    const COMMAND: &str = "room.set_joint";
    let JointDefaultParams { connection, joint } = params(COMMAND, p)?;
    let id = read_room(s, COMMAND)?.id;
    let entity = s.document().get(id).ok_or(DocError::NotFound(id))?;
    let value = Value::Text(joint.key().into());
    let ops = change(id, entity, connection.property(), Some(&value));
    s.commit("Set Kitchen joint default", ops.into_iter().collect())?;
    Ok(json!({}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JointOverrideParams {
    id: EntityId,
    connection: JointConnection,
    #[serde(deserialize_with = "Option::deserialize")]
    joint: Option<Joint>,
}

fn set_joint_override(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    const COMMAND: &str = "cabinet.set_joint";
    let JointOverrideParams {
        id,
        connection,
        joint,
    } = params(COMMAND, p)?;
    let entity = cabinet_entity(s, COMMAND, id)?;
    let value = joint.map(|joint| Value::Text(joint.key().into()));
    let ops = change(id, entity, connection.property(), value.as_ref());
    s.commit("Set cabinet joint override", ops.into_iter().collect())?;
    Ok(json!({}))
}

fn change(id: EntityId, entity: &Entity, key: &str, value: Option<&Value>) -> Option<Op> {
    let old = entity.props.get(key);
    (old != value).then(|| Op::Set {
        id,
        key: key.into(),
        old: old.cloned(),
        new: value.cloned(),
    })
}

/// Sets `key` on every cabinet in `ids` as one undo step, or changes nothing if any value or ID is refused.
fn set_on(
    s: &mut Session,
    command: &str,
    ids: impl IntoIterator<Item = EntityId>,
    key: String,
    value: Value,
) -> Result<Json, CommandError> {
    let bad = |msg: String| CommandError::bad_params(command, msg);
    if key.starts_with("stock.") {
        Stock::check_value(&key, &value).map_err(|msg| bad(msg.into()))?;
    } else {
        let property = property(&key).ok_or_else(|| bad(format!("no cabinet property `{key}`")))?;
        property.check(&value).map_err(bad)?;
    }
    let mut ops = Vec::new();
    for id in ids {
        let entity = cabinet_entity(s, command, id)?;
        ops.extend(change(id, entity, &key, Some(&value)));
    }
    if matches!(
        key.as_str(),
        "size.width" | "size.height" | "size.depth" | POSITION_Y
    ) && !ops.is_empty()
    {
        // Test the bulk edit's final state, not each new box against the others' old boxes.
        let mut proposed = s.document().clone();
        proposed.apply_all(&ops)?;
        let cabinets = Cabinet::all(&proposed).map_err(|id| unreadable(command, id))?;
        let room = read_room(s, command)?;
        for op in &ops {
            if let Op::Set { id, .. } = op {
                let cabinet = cabinets.get(id).ok_or_else(|| unreadable(command, *id))?;
                let others = cabinets.iter().filter(|(other_id, _)| *other_id != id);
                require_fit(command, &room, cabinet, others)?;
            }
        }
    }
    s.commit(format!("Set {key}"), ops)?;
    Ok(json!({}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CabinetParams {
    id: EntityId,
}

fn parts(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    const COMMAND: &str = "cabinet.parts";
    let CabinetParams { id } = params(COMMAND, p)?;
    let cabinet = read_cabinet(s, COMMAND, id)?;
    let stack =
        Opening::stack(s.document(), id).map_err(|id| crate::opening::unreadable(COMMAND, id))?;
    let stack: Vec<_> = stack.iter().map(|(_, opening)| opening).collect();
    let parts = cabinet
        .spec
        .parts_with_openings(&stack, read_room(s, COMMAND)?.joint_defaults);
    let warnings: Vec<_> = parts.diagnostics.iter().map(ToString::to_string).collect();
    Ok(json!({"parts": parts.parts, "warnings": warnings}))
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
    CommandError::bad_params(
        command,
        format!("cabinet {id} has a value that cannot be read"),
    )
}

/// `Err` if `id` is missing or not a cabinet.
pub(crate) fn cabinet_entity<'a>(
    s: &'a Session,
    command: &str,
    id: EntityId,
) -> Result<&'a Entity, CommandError> {
    let entity = s.document().get(id).ok_or(DocError::NotFound(id))?;
    if entity.kind != CABINET {
        return Err(CommandError::bad_params(
            command,
            format!("{id} is a {}, not a cabinet", entity.kind),
        ));
    }
    Ok(entity)
}
