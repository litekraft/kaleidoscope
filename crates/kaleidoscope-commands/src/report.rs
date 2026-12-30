//! The lists a shop reads off a job, for the cabinets a front end chooses.

use std::collections::BTreeSet;

use kaleidoscope_doc::EntityId;
use kaleidoscope_model::{JointDefaults, Opening, layout};
use kaleidoscope_report::{hardware_report, panel_report};
use serde::Deserialize;
use serde_json::{Value as Json, json};

use crate::cabinet::{cabinet_entity, read_cabinets, read_room};
use crate::registry::{CommandKind, CommandSpec, always, params};
use crate::{CommandError, Session};

pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        id: "report.panels",
        label: "Panels List",
        menu: &[],
        shortcut: None,
        params: r#"{"ids": [uuid]} (the cabinets to list)"#,
        enabled: always,
        run: panels,
        kind: CommandKind::Query,
    },
    CommandSpec {
        id: "report.hardware",
        label: "Hardware List",
        menu: &[],
        shortcut: None,
        params: r#"{"ids": [uuid]}"#,
        enabled: always,
        run: hardware,
        kind: CommandKind::Query,
    },
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReportParams {
    ids: BTreeSet<EntityId>,
}

fn hardware(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    let p: ReportParams = params("report.hardware", p)?;
    for &id in &p.ids {
        cabinet_entity(s, "report.hardware", id)?;
    }
    let cabinets = read_cabinets(s, "report.hardware")?;
    let openings = Opening::all(s.document())
        .map_err(|id| crate::opening::unreadable("report.hardware", id))?;
    let placed = layout(
        &cabinets,
        &openings,
        joint_defaults(s, "report.hardware", &p.ids)?,
    );
    let report = hardware_report(placed.iter().filter(|c| p.ids.contains(&c.id)))?;
    let warnings: Vec<_> = report
        .warnings
        .iter()
        .map(|warning| json!({"cabinet": warning.cabinet, "warning": warning.diagnostic.to_string()}))
        .collect();
    Ok(json!({"lines": report.lines, "warnings": warnings}))
}

fn panels(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    let p: ReportParams = params("report.panels", p)?;
    for &id in &p.ids {
        cabinet_entity(s, "report.panels", id)?;
    }
    let cabinets = read_cabinets(s, "report.panels")?;
    let openings =
        Opening::all(s.document()).map_err(|id| crate::opening::unreadable("report.panels", id))?;
    let placed = layout(
        &cabinets,
        &openings,
        joint_defaults(s, "report.panels", &p.ids)?,
    );
    let report = panel_report(placed.iter().filter(|c| p.ids.contains(&c.id)));
    let diagnostics: Vec<_> = report
        .diagnostics()
        .iter()
        .map(|entry| {
            json!({
                "cabinet": entry.cabinet,
                "number": entry.number,
                "code": entry.diagnostic.code(),
                "message": entry.diagnostic.to_string(),
            })
        })
        .collect();
    Ok(json!({
        "lines": report.preview(),
        "diagnostics": diagnostics,
        "ready": report.checked_lines().is_ok(),
    }))
}

fn joint_defaults(
    s: &Session,
    command: &str,
    ids: &BTreeSet<EntityId>,
) -> Result<JointDefaults, CommandError> {
    if ids.is_empty() {
        return Ok(JointDefaults::default());
    }
    Ok(read_room(s, command)?.joint_defaults)
}
