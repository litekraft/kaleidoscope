use std::collections::BTreeMap;

use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;
use kaleidoscope_library::{Hinge, LibraryError, Pull, ShelfPin, Slide};
use kaleidoscope_model::{Diagnostic, DrawerFit, FrontBox, PartName, Placed};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HardwareLine {
    pub item: String,
    pub qty: u32,
    pub spec: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardwareWarning {
    pub cabinet: EntityId,
    pub diagnostic: Diagnostic,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardwareReport {
    pub lines: Vec<HardwareLine>,
    pub warnings: Vec<HardwareWarning>,
}

/// Lists hardware and cabinet-specific warnings for the already placed selection.
pub fn hardware_report<'a, 'job: 'a>(
    cabinets: impl IntoIterator<Item = &'a Placed<'job>>,
) -> Result<HardwareReport, LibraryError> {
    let cabinets: Vec<_> = cabinets.into_iter().collect();
    let mut report = HardwareReport {
        lines: Vec::new(),
        warnings: Vec::new(),
    };
    if let Some(hinge) = kaleidoscope_library::hinges()?.first() {
        for cabinet in &cabinets {
            if let Some(diagnostic) = &cabinet.hardware().hinge_diagnostic {
                report.warnings.push(HardwareWarning {
                    cabinet: cabinet.id,
                    diagnostic: diagnostic.clone(),
                });
            }
        }
        let total = cabinets
            .iter()
            .map(|cabinet| cabinet.hardware().hinges)
            .sum();
        report.lines.extend(hinge_lines(total, hinge));
    }
    if let Some(slide) = kaleidoscope_library::slides()?.first() {
        for cabinet in &cabinets {
            if let Some(diagnostic) = &cabinet.hardware().drawer_diagnostic {
                report.warnings.push(HardwareWarning {
                    cabinet: cabinet.id,
                    diagnostic: diagnostic.clone(),
                });
            }
        }
        report.lines.extend(drawer_lines(
            cabinets
                .iter()
                .flat_map(|c| c.hardware().drawers.iter().copied()),
            slide,
        ));
    }
    if let Some(pin) = kaleidoscope_library::shelf_pins()?.first()
        && let Some(line) = shelf_pin_line(
            cabinets
                .iter()
                .flat_map(|c| c.parts())
                .filter(|p| p.name == PartName::Shelf)
                .map(|p| p.count),
            pin,
        )
    {
        report.lines.push(line);
    }
    if let Some(pull) = kaleidoscope_library::pulls()?.first() {
        report.lines.extend(pull_lines(
            cabinets.iter().flat_map(|c| &c.front_boxes),
            pull,
        ));
    }
    Ok(report)
}

fn hinge_lines(total: u32, hinge: &Hinge) -> Vec<HardwareLine> {
    if total == 0 {
        return Vec::new();
    }
    vec![
        HardwareLine {
            item: hinge.name.clone(),
            qty: total,
            spec: hinge.plate.clone(),
        },
        HardwareLine {
            item: hinge.plate.clone(),
            qty: total,
            spec: hinge.plate.clone(),
        },
    ]
}

/// All chosen cabinets use the same shelf pin in the MVP, so they share one line.
fn shelf_pin_line(shelves: impl IntoIterator<Item = u32>, pin: &ShelfPin) -> Option<HardwareLine> {
    let qty = shelves.into_iter().sum::<u32>() * u32::from(pin.fit.pins_per_shelf);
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

fn drawer_lines(drawers: impl IntoIterator<Item = DrawerFit>, slide: &Slide) -> Vec<HardwareLine> {
    let (mut slides, mut boxes) = (BTreeMap::new(), BTreeMap::new());
    let mut locks = 0;
    for fit in drawers {
        if let DrawerFit::Slide { length, size } = fit {
            *slides.entry(length).or_insert(0) += 1;
            locks += 1;
            if let Some(size) = size {
                *boxes.entry(size).or_insert(0) += 1;
            }
        }
    }
    let mut lines: Vec<_> = slides
        .into_iter()
        .rev()
        .map(|(length, qty)| HardwareLine {
            item: slide.name.clone(),
            qty,
            spec: format!("{length} pair"),
        })
        .collect();
    if locks > 0 {
        lines.push(HardwareLine {
            item: slide.locking_device.clone(),
            qty: locks,
            spec: "pair".into(),
        });
    }
    lines.extend(
        boxes
            .into_iter()
            .rev()
            .map(|([width, length, height], qty)| HardwareLine {
                item: "Drawer box".into(),
                qty,
                spec: format!("{width} W × {length} L × {height} H"),
            }),
    );
    lines
}

fn pull_lines<'a>(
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
