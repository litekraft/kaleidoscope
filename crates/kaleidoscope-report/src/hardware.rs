use std::collections::BTreeMap;

use kaleidoscope_core::Length;
use kaleidoscope_library::{Pull, ShelfPin};
use kaleidoscope_model::FrontBox;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HardwareLine {
    pub item: String,
    pub qty: u32,
    pub spec: String,
}

/// All chosen cabinets use the same shelf pin in the MVP, so they share one line.
pub fn shelf_pin_line(
    shelves: impl IntoIterator<Item = u8>,
    pin: &ShelfPin,
) -> Option<HardwareLine> {
    let qty = shelves
        .into_iter()
        .map(|count| u32::from(count) * u32::from(pin.fit.pins_per_shelf))
        .sum();
    (qty != 0).then(|| HardwareLine {
        item: pin.name.clone(),
        qty,
        spec: millimetres(pin.diameter),
    })
}

/// The hole spacing for one generated front, shared by the hardware list and 3D view.
pub fn pull_spacing(front: &FrontBox, pull: &Pull) -> Option<Length> {
    if !front.drawer {
        return Some(Length::from_nm(128_000_000));
    }
    let [width, _, _] = front.size;
    let limit = Length::from_nm(width.nm() / 3);
    let spacings = &pull.fit.hole_spacings;
    spacings
        .iter()
        .copied()
        .filter(|&spacing| spacing <= limit)
        .max()
        .or_else(|| spacings.iter().copied().min())
}

pub fn pull_lines<'a>(
    fronts: impl IntoIterator<Item = &'a FrontBox>,
    pull: &Pull,
) -> Vec<HardwareLine> {
    let mut counts = BTreeMap::new();
    for spacing in fronts
        .into_iter()
        .filter_map(|front| pull_spacing(front, pull))
    {
        *counts.entry(spacing).or_insert(0) += 1;
    }
    counts
        .into_iter()
        .map(|(spacing, qty)| HardwareLine {
            item: pull.name.clone(),
            qty,
            spec: millimetres(spacing),
        })
        .collect()
}

fn millimetres(length: Length) -> String {
    format!("{} mm", length.nm() as f64 / 1_000_000.0)
}
