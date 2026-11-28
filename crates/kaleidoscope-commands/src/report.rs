//! The lists a shop reads off a job, for the cabinets a front end chooses.

use std::collections::BTreeSet;

use kaleidoscope_doc::EntityId;
use kaleidoscope_model::{Opening, layout};
use kaleidoscope_report::{
    drawer_lines, drawer_warning, hinge_lines, hinge_warning, panel_lines, pull_lines,
    shelf_pin_line,
};
use serde::Deserialize;
use serde_json::{Value as Json, json};

use crate::cabinet::{cabinet_entity, read_cabinets};
use crate::registry::{CommandSpec, always, params};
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
        journal: false,
    },
    CommandSpec {
        id: "report.hardware",
        label: "Hardware List",
        menu: &[],
        shortcut: None,
        params: r#"{"ids": [uuid]}"#,
        enabled: always,
        run: hardware,
        journal: false,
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
    let mut lines = Vec::new();
    let openings = Opening::all(s.document())
        .map_err(|id| crate::opening::unreadable("report.hardware", id))?;
    let placed = layout(&cabinets, &openings);
    let selected = || placed.iter().filter(|c| p.ids.contains(&c.id));
    let mut warnings = Vec::new();
    if let Some(hinge) = kaleidoscope_library::hinges()?.first() {
        for cabinet in selected() {
            if let Some(warning) = hinge_warning(&cabinet.front_boxes, hinge) {
                warnings.push(json!({"cabinet": cabinet.id, "warning": warning}));
            }
        }
        lines.extend(hinge_lines(selected().flat_map(|c| &c.front_boxes), hinge));
    }
    if let Some(slide) = kaleidoscope_library::slides()?.first() {
        for cabinet in selected() {
            if let Some(warning) = drawer_warning(cabinet, slide) {
                warnings.push(json!({"cabinet": cabinet.id, "warning": warning}));
            }
        }
        lines.extend(drawer_lines(selected(), slide));
    }
    if let Some(pin) = kaleidoscope_library::shelf_pins()?.first() {
        lines.extend(shelf_pin_line(
            p.ids
                .iter()
                .filter_map(|id| cabinets.get(id))
                .map(|c| c.spec.shelves),
            pin,
        ));
    }
    if let Some(pull) = kaleidoscope_library::pulls()?.first() {
        lines.extend(pull_lines(selected().flat_map(|c| &c.front_boxes), pull));
    }
    Ok(json!({"lines": lines, "warnings": warnings}))
}

fn panels(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    let p: ReportParams = params("report.panels", p)?;
    for &id in &p.ids {
        cabinet_entity(s, "report.panels", id)?;
    }
    let cabinets = read_cabinets(s, "report.panels")?;
    let openings =
        Opening::all(s.document()).map_err(|id| crate::opening::unreadable("report.panels", id))?;
    let parts: Vec<_> = layout(&cabinets, &openings)
        .into_iter()
        .filter(|c| p.ids.contains(&c.id))
        .map(|c| (c.number, c.parts().parts))
        .collect();
    let lines = panel_lines(parts.iter().map(|(number, parts)| (*number, &parts[..])));
    Ok(json!({ "lines": lines }))
}
