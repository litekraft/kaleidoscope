//! Layer L3: the lists a shop reads off a job.
//!
//! [`panel_lines`] merges cabinets' parts into the lines of the panels table (see "What the MVP panels and hardware list shows" in `docs/decisions.md`).

mod hardware;
pub use hardware::{
    HardwareLine, drawer_lines, drawer_warning, hinge_lines, hinge_warning, pull_lines,
    pull_spacing, shelf_pin_line,
};

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use kaleidoscope_core::Length;
use kaleidoscope_model::{Band, Notch, Part, PartName};
use serde::Serialize;

/// One line of the panels table: identical panels from any number of cabinets. `part` and `band` read as the table shows them, and the sizes are exact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PanelLine {
    pub part: String,
    pub qty: u32,
    pub length: Length,
    pub width: Length,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notch: Option<Notch>,
    pub band: &'static str,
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
            part: if key.notch.is_some() {
                format!("{}, notched", key.name)
            } else {
                key.name.to_string()
            },
            qty,
            length: key.length.0,
            width: key.width.0,
            notch: key.notch,
            band: match key.band {
                Band::None => "—",
                Band::Front => "Front",
                Band::All => "All 4",
            },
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
        }
    }
}

#[cfg(test)]
mod tests;
