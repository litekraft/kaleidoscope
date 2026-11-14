//! A cabinet's carcass parts, calculated from its own values on every call and never stored (see "How the MVP cabinet is built" in `docs/decisions.md`).

use kaleidoscope_core::Length;
use serde::Serialize;

use crate::cabinet::{FULL_TOP, STRETCHERS, Size, Spec, Toe};

/// `n/d` inches, exact for every fraction down to 1/64".
const fn inches(n: i64, d: i64) -> Length {
    Length::from_nm(25_400_000 * n / d)
}

/// Every part is 3/4" plywood.
const T: Length = inches(3, 4);
const STRETCHER_WIDTH: Length = inches(4, 1);
const SHELF_SIDE_GAP: Length = inches(1, 16);
const SHELF_FRONT_SETBACK: Length = inches(1, 2);

/// The parts of a cabinet's box, in the order of "How the MVP cabinet is built", and why any part stayed off the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Carcass {
    pub parts: Vec<Part>,
    pub warnings: Vec<String>,
}

/// One or more identical pieces of 3/4" plywood. `length` runs along the grain and `width` across it, so `length` can be the shorter side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Part {
    pub name: &'static str,
    pub count: u32,
    pub length: Length,
    pub width: Length,
    pub band: Band,
    pub notch: Option<Notch>,
}

/// Which edges carry edge banding. A banded front edge always runs along the part's length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Band {
    None,
    Front,
}

/// A rectangle cut from a side's front bottom corner for the toe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Notch {
    pub height: Length,
    pub depth: Length,
}

impl Spec {
    /// Reads the toe and top, never the type, so a shop's own type name builds the same way.
    pub fn carcass(&self) -> Carcass {
        let Size {
            width: w,
            height: h,
            depth: d,
        } = self.size;
        let Toe {
            height: k,
            setback: s,
        } = self.toe;
        let wi = w - T - T;
        let di = d - T;
        let mut carcass = Carcass {
            parts: Vec::new(),
            warnings: Vec::new(),
        };
        let has_toe = k > Length::ZERO;
        carcass.add(Part {
            notch: (has_toe && s > Length::ZERO).then_some(Notch {
                height: k,
                depth: s,
            }),
            ..Part::new("Side", 2, h, di, Band::Front)
        });
        carcass.add(Part::new("Bottom", 1, wi, di, Band::Front));
        match self.top.as_str() {
            STRETCHERS => {
                carcass.add(Part::new(
                    "Front stretcher",
                    1,
                    wi,
                    STRETCHER_WIDTH,
                    Band::Front,
                ));
                carcass.add(Part::new(
                    "Rear stretcher",
                    1,
                    wi,
                    STRETCHER_WIDTH,
                    Band::None,
                ));
            }
            FULL_TOP => carcass.add(Part::new("Top", 1, wi, di, Band::Front)),
            other => carcass.warnings.push(format!(
                "Top {other:?} is unknown, so no top or stretchers are listed"
            )),
        }
        carcass.add(Part::new("Back", 1, h - k, w, Band::None));
        if has_toe {
            carcass.add(Part::new("Toe kick", 1, wi, k, Band::None));
        }
        if self.shelves > 0 {
            carcass.add(Part::new(
                "Shelf",
                self.shelves.into(),
                wi - SHELF_SIDE_GAP,
                di - SHELF_FRONT_SETBACK,
                Band::Front,
            ));
        }
        carcass
    }
}

impl Carcass {
    /// A part that works out to zero or less stays off the list with a warning.
    fn add(&mut self, part: Part) {
        if part.length > Length::ZERO && part.width > Length::ZERO {
            self.parts.push(part);
        } else {
            self.warnings.push(format!(
                "{} works out to {} × {}, too small to cut",
                part.name, part.length, part.width
            ));
        }
    }
}

impl Part {
    fn new(name: &'static str, count: u32, length: Length, width: Length, band: Band) -> Self {
        Part {
            name,
            count,
            length,
            width,
            band,
            notch: None,
        }
    }
}
