//! The lists a shop reads off a job, for the cabinets a front end chooses.

use std::collections::BTreeSet;

use kaleidoscope_doc::EntityId;
use kaleidoscope_model::{Opening, layout};
use kaleidoscope_report::panel_lines;
use serde::Deserialize;
use serde_json::{Value as Json, json};

use crate::cabinet::{cabinet_entity, read_cabinets};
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
    for &id in &p.ids {
        cabinet_entity(s, "report.panels", id)?;
    }
    let cabinets = read_cabinets(s, "report.panels")?;
    let openings =
        Opening::all(s.document()).map_err(|id| crate::opening::unreadable("report.panels", id))?;
    let parts: Vec<_> = layout(&cabinets, &openings)
        .into_iter()
        .filter(|c| p.ids.contains(&c.id))
        .map(|c| (c.number, c.cabinet.spec.parts().parts))
        .collect();
    let lines = panel_lines(parts.iter().map(|(number, parts)| (*number, &parts[..])));
    Ok(json!({ "lines": lines }))
}
