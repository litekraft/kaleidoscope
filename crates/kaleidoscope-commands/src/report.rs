//! The lists a shop reads off a job, for the cabinets a front end chooses.

use std::collections::{BTreeMap, BTreeSet};

use kaleidoscope_doc::EntityId;
use kaleidoscope_model::CABINET;
use kaleidoscope_report::panel_lines;
use serde::Deserialize;
use serde_json::{Value as Json, json};

use crate::cabinet::read_cabinet;
use crate::registry::{CommandSpec, always, params};
use crate::{CommandError, Session};

pub const COMMANDS: &[CommandSpec] = &[CommandSpec {
    id: "report.panels",
    label: "Panels List",
    menu: &[],
    shortcut: None,
    params: r#"{"ids": [uuid]} (the cabinets to list)"#,
    enabled: always,
    run: panels,
    journal: false,
}];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PanelsParams {
    ids: BTreeSet<EntityId>,
}

fn panels(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    let p: PanelsParams = params("report.panels", p)?;
    let chosen = p
        .ids
        .into_iter()
        .map(|id| Ok((id, read_cabinet(s, "report.panels", id)?)))
        .collect::<Result<BTreeMap<_, _>, CommandError>>()?;
    // Cabinets are numbered from 1 in ID order, which UUIDv7 IDs make their creation order.
    let parts: Vec<_> = s
        .document()
        .iter()
        .filter(|(_, e)| e.kind == CABINET)
        .zip(1..)
        .filter_map(|((id, _), number)| chosen.get(&id).map(|c| (number, c.spec.parts().parts)))
        .collect();
    let lines = panel_lines(parts.iter().map(|(number, parts)| (*number, &parts[..])));
    Ok(json!({ "lines": lines }))
}
