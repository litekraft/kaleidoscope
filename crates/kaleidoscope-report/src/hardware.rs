use std::collections::BTreeMap;

use kaleidoscope_core::Length;
use kaleidoscope_library::{Hinge, Pull, ShelfPin, Slide};
use kaleidoscope_model::{FrontBox, Placed};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HardwareLine {
    pub item: String,
    pub qty: u32,
    pub spec: String,
}

pub fn hinge_lines<'a>(
    fronts: impl IntoIterator<Item = &'a FrontBox>,
    hinge: &Hinge,
) -> Vec<HardwareLine> {
    let mut total = 0u32;
    for front in fronts.into_iter().filter(|front| !front.drawer) {
        let height = front.size[1];
        let qty = hinge
            .fit
            .bands
            .iter()
            .find(|band| height <= band.up_to)
            .map_or_else(
                || hinge.fit.bands.last().map_or(0, |band| band.hinges),
                |band| band.hinges,
            );
        total += u32::from(qty);
    }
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

pub fn hinge_warning(fronts: &[FrontBox], hinge: &Hinge) -> Option<String> {
    let maximum = hinge.fit.bands.last()?;
    fronts
        .iter()
        .any(|front| !front.drawer && front.size[1] > maximum.up_to)
        .then(|| {
            format!(
                "A door is over {} tall; {} hinges are listed per door",
                maximum.up_to, maximum.hinges,
            )
        })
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

#[derive(Clone, Copy)]
enum DrawerFit {
    NoSlide,
    Slide {
        length: Length,
        size: Option<[Length; 3]>,
    },
}

fn drawer_fits<'a>(
    cabinet: &'a Placed<'_>,
    slide: &'a Slide,
) -> impl Iterator<Item = DrawerFit> + 'a {
    let fit = &slide.fit;
    let [width, depth, bottom, top] = cabinet.interior();
    let width = width - fit.box_width_deduction;
    let length = fit
        .lengths
        .iter()
        .copied()
        .filter(|length| *length <= depth - fit.depth_clearance)
        .max();
    let fronts = &cabinet.front_boxes;
    let midpoint = |lower: Length, upper: Length| lower + Length::from_nm((upper - lower).nm() / 2);
    let step = 12_700_000; // 1/2 inch
    fronts
        .iter()
        .enumerate()
        .filter(|(_, front)| front.drawer)
        .map(move |(index, front)| {
            let Some(length) = length else {
                return DrawerFit::NoSlide;
            };
            let front_top = front.min[1] + front.size[1];
            let upper = index
                .checked_sub(1)
                .and_then(|i| fronts.get(i))
                .map_or(top, |above| midpoint(front_top, above.min[1]).min(top));
            let lower = fronts.get(index + 1).map_or(bottom, |below| {
                midpoint(below.min[1] + below.size[1], front.min[1]).max(bottom)
            });
            let height = Length::from_nm(
                (upper - lower - fit.box_height_deduction)
                    .nm()
                    .div_euclid(step)
                    * step,
            );
            let size =
                (width > Length::ZERO && height > Length::ZERO).then_some([width, length, height]);
            DrawerFit::Slide { length, size }
        })
}

pub fn drawer_warning(cabinet: &Placed<'_>, slide: &Slide) -> Option<&'static str> {
    let (mut no_slide, mut no_box) = (false, false);
    for fit in drawer_fits(cabinet, slide) {
        match fit {
            DrawerFit::NoSlide => no_slide = true,
            DrawerFit::Slide { size: None, .. } => no_box = true,
            DrawerFit::Slide { size: Some(_), .. } => (),
        }
    }
    match (no_slide, no_box) {
        (true, _) => Some(
            "No Library slide fits this cabinet's drawers; slides, locking devices and boxes are omitted",
        ),
        (false, true) => Some("A drawer box does not fit and is omitted"),
        _ => None,
    }
}

pub fn drawer_lines<'a>(
    cabinets: impl IntoIterator<Item = &'a Placed<'a>>,
    slide: &Slide,
) -> Vec<HardwareLine> {
    let (mut slides, mut boxes) = (BTreeMap::new(), BTreeMap::new());
    let mut locks = 0;
    for cabinet in cabinets {
        for fit in drawer_fits(cabinet, slide) {
            if let DrawerFit::Slide { length, size } = fit {
                *slides.entry(length).or_insert(0) += 1;
                locks += 1;
                if let Some(size) = size {
                    *boxes.entry(size).or_insert(0) += 1;
                }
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
