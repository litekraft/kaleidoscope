//! Generic entity editing for kinds without typed commands. Typed kinds own their checks,
//! and room features are not edited by generic commands.

use std::collections::BTreeMap;

use kaleidoscope_doc::{DocError, Entity, EntityId, Op, Value};
use kaleidoscope_model::{CABINET, JOB, OPENING, RESERVATION, ROOM};
use serde::Deserialize;
use serde_json::{Value as Json, json};

use crate::registry::{CommandSpec, always, params};
use crate::{CommandError, Session};

pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        id: "entity.create",
        label: "Create Entity",
        menu: &[],
        shortcut: None,
        params: r#"{"kind": string, "parent"?: uuid, "props"?: {name: value}}"#,
        enabled: always,
        run: create,
        journal: true,
    },
    CommandSpec {
        id: "entity.set",
        label: "Set Property",
        menu: &[],
        shortcut: None,
        params: r#"{"id": uuid, "key": string, "value": value | null}"#,
        enabled: always,
        run: set,
        journal: true,
    },
    CommandSpec {
        id: "entity.delete",
        label: "Delete",
        menu: &["Edit"],
        shortcut: Some("Delete"),
        params: r#"{"id": uuid} (deletes children too)"#,
        enabled: always,
        run: delete,
        journal: true,
    },
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateParams {
    kind: String,
    #[serde(default)]
    parent: Option<EntityId>,
    #[serde(default)]
    props: BTreeMap<String, Value>,
}

fn create(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    let p: CreateParams = params("entity.create", p)?;
    untyped("entity.create", &p.kind)?;
    let id = s.new_id();
    let label = format!("Create {}", p.kind);
    let entity = Entity {
        kind: p.kind,
        parent: p.parent,
        props: p.props,
    };
    s.commit(label, vec![Op::Insert { id, entity }])?;
    Ok(json!({ "id": id }))
}

const ROOM_COMES_WITH_THE_JOB: &str = "a job's room comes and goes with the job";
const RESERVATION_IS_FIXED: &str = "a room's reservations cannot be edited";

fn untyped(id: &str, kind: &str) -> Result<(), CommandError> {
    let msg = match kind {
        CABINET => "cabinets are created and edited with the cabinet.* commands",
        OPENING => "openings are added and edited with the opening.* commands",
        JOB => "a job comes with its document and is edited with job.set",
        ROOM => ROOM_COMES_WITH_THE_JOB,
        RESERVATION => RESERVATION_IS_FIXED,
        _ => return Ok(()),
    };
    Err(CommandError::bad_params(id, msg))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetParams {
    id: EntityId,
    key: String,
    value: Option<Value>,
}

fn set(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    let p: SetParams = params("entity.set", p)?;
    let entity = s.document().get(p.id).ok_or(DocError::NotFound(p.id))?;
    untyped("entity.set", &entity.kind)?;
    let old = entity.props.get(&p.key).cloned();
    if old == p.value {
        return Ok(json!({}));
    }
    let label = format!("Set {}", p.key);
    s.commit(
        label,
        vec![Op::Set {
            id: p.id,
            key: p.key,
            old,
            new: p.value,
        }],
    )?;
    Ok(json!({}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteParams {
    id: EntityId,
}

fn delete(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    let p: DeleteParams = params("entity.delete", p)?;
    let doc = s.document();
    let root = doc.get(p.id).ok_or(DocError::NotFound(p.id))?;
    let refused = match root.kind.as_str() {
        JOB => Some("a job is deleted from the job list, not as an edit"),
        ROOM => Some(ROOM_COMES_WITH_THE_JOB),
        RESERVATION => Some(RESERVATION_IS_FIXED),
        _ => None,
    };
    if let Some(msg) = refused {
        return Err(CommandError::bad_params("entity.delete", msg));
    }
    let label = format!("Delete {}", root.kind);
    // Collect the subtree parents-first, then delete in reverse so children go before their parents.
    let mut order = vec![p.id];
    let mut next = 0;
    while let Some(&id) = order.get(next) {
        order.extend(doc.children(id));
        next += 1;
    }
    let ops = order
        .iter()
        .rev()
        .filter_map(|&id| {
            doc.get(id).map(|e| Op::Delete {
                id,
                entity: e.clone(),
            })
        })
        .collect();
    s.commit(label, ops)?;
    Ok(json!({ "deleted": order.len() }))
}
