//! The job's own fields. Its entity comes with the document and is never created or deleted by commands (see `docs/decisions.md`, a job is one document).

use kaleidoscope_model::{JobFields, Status};
use serde::Deserialize;
use serde_json::{Value as Json, json};

use crate::registry::{CommandSpec, params};
use crate::{CommandError, Session};

pub const COMMANDS: &[CommandSpec] = &[CommandSpec {
    id: "job.set",
    label: "Edit Job",
    menu: &[],
    shortcut: None,
    params: r#"{"name"?: string, "status"?: "quoting" | "approved" | "design" | "build" | "on_hold" | "completed"}"#,
    enabled: has_job,
    run: set,
    journal: true,
}];

fn has_job(s: &Session) -> Result<(), String> {
    match JobFields::find(s.document()) {
        Some(_) => Ok(()),
        None => Err("no job is open".into()),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetParams {
    name: Option<String>,
    status: Option<String>,
}

fn set(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    let p: SetParams = params("job.set", p)?;
    let bad = |msg: String| CommandError::BadParams {
        id: "job.set".into(),
        msg,
    };
    let (id, fields) = JobFields::find(s.document()).ok_or_else(|| bad("no job is open".into()))?;
    let mut edited = fields.clone();
    if let Some(name) = p.name {
        let name = name.trim();
        if name.is_empty() {
            return Err(bad("a job needs a name".into()));
        }
        edited.name = name.into();
    }
    if let Some(key) = p.status {
        edited.status = Status::from_key(&key).ok_or_else(|| {
            let keys: Vec<&str> = Status::ALL.iter().map(|s| s.key()).collect();
            bad(format!(
                "unknown status `{key}`, expected one of {}",
                keys.join(", ")
            ))
        })?;
    }
    let label = match (edited.name != fields.name, edited.status != fields.status) {
        (true, false) => "Rename job",
        (false, true) => "Set job status",
        _ => "Edit job",
    };
    let ops = edited.ops_from(s.document(), id)?;
    s.commit(label, ops)?;
    Ok(json!({}))
}
