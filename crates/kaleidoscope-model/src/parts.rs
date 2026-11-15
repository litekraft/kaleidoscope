//! The parts a cabinet's spec builds: its box, toe kick and shelves (see "How the MVP cabinet is built" in `docs/decisions.md`).

use std::fmt;

use kaleidoscope_core::Length;
use serde::{Serialize, Serializer};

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

/// A cabinet's parts in the decision's order, and why any part stayed off the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Parts {
    pub parts: Vec<Part>,
    pub warnings: Vec<String>,
}

/// One or more identical pieces of 3/4" plywood. `length` runs along the grain and `width` across it, so `length` can be the shorter side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Part {
    pub name: PartName,
    pub count: u32,
    pub length: Length,
    pub width: Length,
    pub band: Band,
    pub notch: Option<Notch>,
}

/// Which part of the cabinet a piece is. Declared in the decision's order, which lists keep. Serialized as its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PartName {
    Side,
    Bottom,
    FrontStretcher,
    RearStretcher,
    Top,
    Back,
    ToeKick,
    Shelf,
}

impl fmt::Display for PartName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            PartName::Side => "Side",
            PartName::Bottom => "Bottom",
            PartName::FrontStretcher => "Front stretcher",
            PartName::RearStretcher => "Rear stretcher",
            PartName::Top => "Top",
            PartName::Back => "Back",
            PartName::ToeKick => "Toe kick",
            PartName::Shelf => "Shelf",
        })
    }
}

impl Serialize for PartName {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// Which edges carry edge banding. A banded front edge always runs along the part's length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Band {
    None,
    Front,
    /// All four edges, as on doors and drawer fronts.
    All,
}

/// A rectangle cut from a side's front bottom corner for the toe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Notch {
    pub height: Length,
    pub depth: Length,
}

impl Spec {
    pub fn parts(&self) -> Parts {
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
        let mut parts = Parts {
            parts: Vec::new(),
            warnings: Vec::new(),
        };
        let has_toe = k > Length::ZERO;
        parts.add(Part {
            notch: (has_toe && s > Length::ZERO).then_some(Notch {
                height: k,
                depth: s,
            }),
            ..Part::new(PartName::Side, 2, h, di, Band::Front)
        });
        parts.add(Part::new(PartName::Bottom, 1, wi, di, Band::Front));
        match self.top.as_str() {
            STRETCHERS => {
                parts.add(Part::new(
                    PartName::FrontStretcher,
                    1,
                    wi,
                    STRETCHER_WIDTH,
                    Band::Front,
                ));
                parts.add(Part::new(
                    PartName::RearStretcher,
                    1,
                    wi,
                    STRETCHER_WIDTH,
                    Band::None,
                ));
            }
            FULL_TOP => parts.add(Part::new(PartName::Top, 1, wi, di, Band::Front)),
            other => parts.warnings.push(format!(
                "Top `{other}` is unknown, so no top or stretchers are listed"
            )),
        }
        parts.add(Part::new(PartName::Back, 1, h - k, w, Band::None));
        if has_toe {
            parts.add(Part::new(PartName::ToeKick, 1, wi, k, Band::None));
        }
        if self.shelves > 0 {
            parts.add(Part::new(
                PartName::Shelf,
                self.shelves.into(),
                wi - SHELF_SIDE_GAP,
                di - SHELF_FRONT_SETBACK,
                Band::Front,
            ));
        }
        parts
    }
}

impl Parts {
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
    fn new(name: PartName, count: u32, length: Length, width: Length, band: Band) -> Self {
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
