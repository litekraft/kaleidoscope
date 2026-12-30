//! Layer L3: the lists a shop reads off a job.
//!
//! [`panel_lines`] merges cabinets' parts into the lines of the panels table (see "What the MVP panels and hardware list shows" in `docs/decisions.md`).

mod hardware;
pub use hardware::{HardwareLine, HardwareReport, HardwareWarning, hardware_report, pull_spacing};

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;
use kaleidoscope_model::{Band, Diagnostic, Notch, Part, PartName, Placed};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelDiagnostic {
    pub cabinet: EntityId,
    pub number: u32,
    pub diagnostic: Diagnostic,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelReport {
    lines: Vec<PanelLine>,
    diagnostics: Vec<PanelDiagnostic>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PanelBlock<'a> {
    EmptySelection,
    Diagnostics(Vec<&'a PanelDiagnostic>),
}

/// Hardware fit and wide-door warnings do not invalidate finished panel sizes.
pub fn blocks_exact_panels(diagnostic: &Diagnostic) -> bool {
    use Diagnostic::*;
    match diagnostic {
        UnknownTop(_)
        | StoppedJointPending { .. }
        | PartTooSmall { .. }
        | OpeningStackDoesNotFit
        | FrontDepthOverflow
        | ShelfStackDoesNotFit
        | StretcherDepthConflict { .. }
        | ToeReachesCabinetHeight
        | ToeSetbackTooDeep { .. }
        | CarcassHeightConflict { .. } => true,
        WideDoor | DoorAboveHingeRange { .. } | NoDrawerSlideFits | DrawerBoxDoesNotFit => false,
    }
}

impl PanelReport {
    /// Preview rows can be incomplete or impossible to assemble.
    pub fn preview(&self) -> &[PanelLine] {
        &self.lines
    }

    pub fn diagnostics(&self) -> &[PanelDiagnostic] {
        &self.diagnostics
    }

    /// Finished panel sizes in exact millimetres, not cutting blanks.
    pub fn exact_tsv(&self) -> Result<String, PanelBlock<'_>> {
        let lines = self.checked_lines()?;
        let mut text = String::from(
            "part\tquantity\tfinished_length_mm (with grain)\tfinished_width_mm\tmaterial\tthickness_mm\tband\tnotch_height_mm\tnotch_depth_mm\tcabinets\n",
        );
        for line in lines {
            let (height, depth) = line
                .notch
                .map(|n| (n.height.to_mm_string(), n.depth.to_mm_string()))
                .unwrap_or_default();
            let cabinets = line
                .cabinets
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            text.push_str(&format!(
                "{}\t{}\t{}\t{}\tPlywood\t{}\t{}\t{height}\t{depth}\t{cabinets}\n",
                line.part,
                line.qty,
                line.length.to_mm_string(),
                line.width.to_mm_string(),
                line.thickness.to_mm_string(),
                line.band,
            ));
        }
        Ok(text)
    }

    /// All selected panels or the reasons to withhold them. Hardware fit is separate.
    pub fn checked_lines(&self) -> Result<&[PanelLine], PanelBlock<'_>> {
        let blockers: Vec<_> = self
            .diagnostics
            .iter()
            .filter(|entry| blocks_exact_panels(&entry.diagnostic))
            .collect();
        if !blockers.is_empty() {
            Err(PanelBlock::Diagnostics(blockers))
        } else if self.lines.is_empty() {
            Err(PanelBlock::EmptySelection)
        } else {
            Ok(&self.lines)
        }
    }
}

/// Collect diagnostics from the selected cabinets, even when no parts survive.
pub fn panel_report<'a, 'job: 'a>(
    cabinets: impl IntoIterator<Item = &'a Placed<'job>>,
) -> PanelReport {
    let mut diagnostics = Vec::new();
    let mut parts = Vec::new();
    for cabinet in cabinets {
        parts.push((cabinet.number, cabinet.parts()));
        for diagnostic in cabinet.panel_diagnostics() {
            diagnostics.push(PanelDiagnostic {
                cabinet: cabinet.id,
                number: cabinet.number,
                diagnostic: diagnostic.clone(),
            });
        }
    }
    PanelReport {
        lines: panel_lines(parts),
        diagnostics,
    }
}

/// One line of the panels table: identical panels from any number of cabinets. `part` and `band` read as the table shows them, and the sizes are exact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PanelLine {
    pub part: String,
    pub qty: u32,
    pub length: Length,
    pub width: Length,
    pub notch: Option<Notch>,
    pub band: &'static str,
    pub thickness: Length,
    /// The numbers of the cabinets the panels go to, in creation order.
    pub cabinets: Vec<u32>,
}

/// The panels table for `cabinets`, each given as its number and its parts.
pub fn panel_lines<'a>(cabinets: impl IntoIterator<Item = (u32, &'a [Part])>) -> Vec<PanelLine> {
    let mut merged: BTreeMap<Key, (u32, BTreeSet<u32>)> = BTreeMap::new();
    for (number, parts) in cabinets {
        for part in parts {
            let (qty, numbers) = merged.entry(Key::of(part)).or_default();
            *qty = qty.saturating_add(part.count);
            numbers.insert(number);
        }
    }
    merged
        .into_iter()
        .map(|(key, (qty, numbers))| PanelLine {
            part: key.name.to_string(),
            qty,
            length: key.length.0,
            width: key.width.0,
            notch: key.notch,
            band: match key.band {
                Band::None => "—",
                Band::Front => "Front",
                Band::All => "All 4",
            },
            thickness: key.thickness,
            cabinets: numbers.into_iter().collect(),
        })
        .collect()
}

/// What panels must share to share a line, ordered as the lines are: parts in the decision's order, then the largest area, length and width first.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    name: PartName,
    area: Reverse<i128>,
    length: Reverse<Length>,
    width: Reverse<Length>,
    notch: Option<Notch>,
    band: Band,
    thickness: Length,
}

impl Key {
    fn of(part: &Part) -> Self {
        Key {
            name: part.name,
            area: Reverse(i128::from(part.length.nm()) * i128::from(part.width.nm())),
            length: Reverse(part.length),
            width: Reverse(part.width),
            notch: part.notch,
            band: part.band,
            thickness: part.thickness,
        }
    }
}

#[cfg(test)]
mod tests;
