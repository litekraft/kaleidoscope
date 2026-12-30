//! The parts a cabinet's spec builds, its box, toe kick and shelves, and where each sits in the cabinet (see "How the MVP cabinet is built" in `docs/decisions.md`).

use std::fmt;

use kaleidoscope_core::Length;
use serde::{Serialize, Serializer};

use crate::cabinet::{FULL_TOP, STRETCHERS, Size, Spec, Toe};
use crate::{Diagnostic, FrontBox, Joint, JointConnection, JointDefaults, Opening};

/// `n/d` inches, exact for every fraction down to 1/64".
pub(crate) const fn inches(n: i64, d: i64) -> Length {
    Length::from_nm(25_400_000 * n / d)
}

const STRETCHER_WIDTH: Length = inches(4, 1);
const SHELF_SIDE_GAP: Length = inches(1, 16);
const SHELF_FRONT_SETBACK: Length = inches(1, 2);

/// A cabinet's parts in the decision's order, and diagnostics from building them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parts {
    pub parts: Vec<Part>,
    pub diagnostics: Vec<Diagnostic>,
}

impl Parts {
    pub(crate) fn add_fronts(&mut self, fronts: &[FrontBox], diagnostic: Option<Diagnostic>) {
        for front in fronts {
            let [width, height, thickness] = front.size;
            let (part, length, width) = if front.drawer {
                (PartName::DrawerFront, width, height)
            } else {
                (PartName::Door, height, width)
            };
            self.parts
                .push(Part::new(part, 1, length, width, thickness, Band::All));
        }
        if fronts
            .iter()
            .any(|front| !front.drawer && front.size[0] > inches(24, 1))
        {
            self.diagnostics.push(Diagnostic::WideDoor);
        }
        self.diagnostics.extend(diagnostic);
    }
}

/// One or more identical pieces of plywood. `length` runs along the grain and `width` across it, so `length` can be the shorter side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Part {
    pub name: PartName,
    pub count: u32,
    pub length: Length,
    pub width: Length,
    pub thickness: Length,
    pub band: Band,
    pub notch: Option<Notch>,
}

/// Which part of the cabinet a piece is. Declared in the decision's order, which lists keep. Serialized as its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PartName {
    Side,
    Bottom,
    FrontStretcher,
    RearStretcher,
    Top,
    Back,
    ToeKick,
    Shelf,
    Door,
    DrawerFront,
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
            PartName::Door => "Door",
            PartName::DrawerFront => "Drawer front",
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

/// Where a part, or one piece of it, stands in the room: a box with x along the wall from its left end, y up from the floor and z out from the wall. [`layout`](crate::layout) gives each cabinet's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartBox {
    /// The name of the part on the list.
    pub part: PartName,
    pub min: [Length; 3],
    pub size: [Length; 3],
}

/// A rectangle cut from a side's front bottom corner for the toe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Notch {
    pub height: Length,
    pub depth: Length,
}

/// From one length to another along an axis of a cabinet.
type Span = (Length, Length);

impl Spec {
    pub fn parts(&self, defaults: JointDefaults) -> Parts {
        self.build([Length::ZERO; 3], defaults).parts
    }

    /// Cabinet parts including the fronts made by its ordered openings.
    pub fn parts_with_openings(&self, openings: &[&Opening], defaults: JointDefaults) -> Parts {
        let (fronts, diagnostic) = self.fronts([Length::ZERO; 3], openings);
        let mut parts = self.parts(defaults);
        parts.add_fronts(&fronts, diagnostic);
        parts
    }

    /// Inside width, depth, floor and ceiling, relative to the least corner.
    pub(crate) fn interior(&self) -> [Length; 4] {
        let carcass = self.stock.carcass.length();
        [
            self.size.width - carcass - carcass,
            self.size.depth - self.stock.back.length(),
            self.toe.height + carcass,
            self.size.height - carcass,
        ]
    }

    /// The list, and its boxes with the cabinet's least corner at `at`, built together so they always agree.
    pub(crate) fn build(&self, at: [Length; 3], defaults: JointDefaults) -> Built {
        let Size {
            width: w,
            height: h,
            depth: d,
        } = self.size;
        let Toe {
            height: k,
            setback: s,
        } = self.toe;
        let zero = Length::ZERO;
        let carcass = self.stock.carcass.length();
        let back = self.stock.back.length();
        let shelf = self.stock.shelf.length();
        let [wi, di, floor, ceiling] = self.interior();
        let between = (carcass, w - carcass);
        let in_front = (back, d);
        let at_bottom = (k, floor);
        let at_top = (ceiling, h);
        let inside_height = at_top.0 - at_bottom.1;
        let mut built = Built {
            at,
            ..Built::default()
        };
        for (connection, part) in [
            (JointConnection::Bottom, PartName::Bottom),
            (JointConnection::FullTop, PartName::Top),
        ] {
            if self.effective_joint(connection, defaults) == Some(Joint::Stopped) {
                built
                    .parts
                    .diagnostics
                    .push(Diagnostic::StoppedJointPending { part });
            }
        }
        let has_toe = k > zero;
        let notch = (has_toe && s > zero).then_some(Notch {
            height: k,
            depth: s,
        });
        let side = |x: Span| match notch {
            Some(n) => vec![
                [x, (zero, n.height), (back, d - n.depth)],
                [x, (n.height, h), in_front],
            ],
            None => vec![[x, (zero, h), in_front]],
        };
        built.add(
            Part {
                notch,
                ..Part::new(PartName::Side, 2, h, di, carcass, Band::Front)
            },
            [(zero, carcass), (w - carcass, w)]
                .into_iter()
                .flat_map(side),
        );
        built.add(
            Part::new(PartName::Bottom, 1, wi, di, carcass, Band::Front),
            [[between, at_bottom, in_front]],
        );
        let top = self.top.as_str();
        match top {
            STRETCHERS => {
                let front = (d - STRETCHER_WIDTH, d);
                let rear = (back, back + STRETCHER_WIDTH);
                let shortfall = rear.1 - front.0;
                if shortfall > zero {
                    built
                        .parts
                        .diagnostics
                        .push(Diagnostic::StretcherDepthConflict { shortfall });
                }
                built.add(
                    Part::new(
                        PartName::FrontStretcher,
                        1,
                        wi,
                        STRETCHER_WIDTH,
                        carcass,
                        Band::Front,
                    ),
                    [[between, at_top, front]],
                );
                built.add(
                    Part::new(
                        PartName::RearStretcher,
                        1,
                        wi,
                        STRETCHER_WIDTH,
                        carcass,
                        Band::None,
                    ),
                    [[between, at_top, rear]],
                );
            }
            FULL_TOP => built.add(
                Part::new(PartName::Top, 1, wi, di, carcass, Band::Front),
                [[between, at_top, in_front]],
            ),
            other => built
                .parts
                .diagnostics
                .push(Diagnostic::UnknownTop(other.into())),
        }
        if inside_height < zero && wi > zero && di > zero && matches!(top, STRETCHERS | FULL_TOP) {
            built
                .parts
                .diagnostics
                .push(Diagnostic::CarcassHeightConflict {
                    shortfall: -inside_height,
                });
        }
        built.add(
            Part::new(PartName::Back, 1, h - k, w, back, Band::None),
            [[(zero, w), (k, h), (zero, back)]],
        );
        if has_toe {
            if k >= h {
                built
                    .parts
                    .diagnostics
                    .push(Diagnostic::ToeReachesCabinetHeight);
            }
            let face = d - s;
            let rear = face - carcass;
            // The kick can reach the rear plane, but the notch cannot exceed the side's depth.
            let excess = (-rear).max(s - di);
            if excess > zero {
                built
                    .parts
                    .diagnostics
                    .push(Diagnostic::ToeSetbackTooDeep { excess });
            }
            built.add(
                Part::new(PartName::ToeKick, 1, wi, k, carcass, Band::None),
                [[between, (zero, k), (rear, face)]],
            );
        }
        if self.shelves > 0 {
            let shelf_stack = shelf.nm().checked_mul(i64::from(self.shelves));
            let Some(occupied) = shelf_stack
                .map(Length::from_nm)
                .filter(|&t| t <= inside_height)
            else {
                built
                    .parts
                    .diagnostics
                    .push(Diagnostic::ShelfStackDoesNotFit);
                return built;
            };
            let side_gap = Length::from_nm(SHELF_SIDE_GAP.nm() / 2);
            let across = (carcass + side_gap, w - carcass - side_gap);
            let deep = (back, d - SHELF_FRONT_SETBACK);
            built.add(
                Part::new(
                    PartName::Shelf,
                    self.shelves.into(),
                    wi - SHELF_SIDE_GAP,
                    di - SHELF_FRONT_SETBACK,
                    shelf,
                    Band::Front,
                ),
                self.shelf_heights(floor, inside_height - occupied)
                    .map(|y| [across, (y, y + shelf), deep]),
            );
        }
        built
    }

    /// The underside of each shelf, sharing the available clear space on the 1/32" grid.
    fn shelf_heights(&self, low: Length, clear: Length) -> impl Iterator<Item = Length> {
        let n = usize::from(self.shelves);
        let thickness = self.stock.shelf.length();
        clear.split(n + 1).take(n).scan(low, move |y, gap| {
            let underside = *y + gap;
            *y = underside + thickness;
            Some(underside)
        })
    }
}

#[derive(Default)]
pub(crate) struct Built {
    pub(crate) parts: Parts,
    pub(crate) boxes: Vec<PartBox>,
    /// Where the cabinet's least corner stands.
    at: [Length; 3],
}

impl Built {
    /// Lists `part` with its boxes, each spanning a stretch along x, y and z of the cabinet, or warns when it works out too small to cut. A box left with no room, such as below a notch as deep as its side, is skipped.
    fn add(&mut self, part: Part, boxes: impl IntoIterator<Item = [Span; 3]>) {
        if part.length > Length::ZERO && part.width > Length::ZERO {
            let [ax, ay, az] = self.at;
            self.boxes.extend(
                boxes
                    .into_iter()
                    .filter(|spans| spans.iter().all(|(from, to)| from < to))
                    .map(|[x, y, z]| {
                        let spans = [(x, ax), (y, ay), (z, az)];
                        PartBox {
                            part: part.name,
                            min: spans.map(|((from, _), at)| at + from),
                            size: spans.map(|((from, to), _)| to - from),
                        }
                    }),
            );
            self.parts.parts.push(part);
        } else {
            self.parts.diagnostics.push(Diagnostic::PartTooSmall {
                part: part.name,
                length: part.length,
                width: part.width,
            });
        }
    }
}

impl Part {
    fn new(
        name: PartName,
        count: u32,
        length: Length,
        width: Length,
        thickness: Length,
        band: Band,
    ) -> Self {
        Part {
            name,
            count,
            length,
            width,
            thickness,
            band,
            notch: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use kaleidoscope_doc::EntityId;
    use kaleidoscope_library::Uuid;

    use super::*;
    use crate::{Bounds, Cabinet, Placed, layout};

    fn inches(v: f64) -> Length {
        Length::from_inches_f64(v).unwrap()
    }

    /// The worked example in "How the MVP cabinet is built": a 24" × 34 1/2" × 24" base with stretchers and one shelf.
    fn base() -> Spec {
        Spec {
            stock: Default::default(),
            joint_overrides: Default::default(),
            name: "Base".into(),
            cabinet_type: "base".into(),
            size: Size {
                width: inches(24.0),
                height: inches(34.5),
                depth: inches(24.0),
            },
            toe: Toe {
                height: inches(4.0),
                setback: inches(3.0),
            },
            top: STRETCHERS.into(),
            shelves: 1,
            position: crate::CabinetPosition::default(),
        }
    }

    /// The box of `spec` laid out alone in a room, and its parts' boxes. A lone cabinet on the floor stands at the wall's left end, so the room's space is its own.
    fn alone(spec: &Spec) -> (Bounds, Vec<PartBox>) {
        let cabinet = Cabinet {
            template_ref: Uuid::nil(),
            spec: spec.clone(),
        };
        let cabinets = BTreeMap::from([(EntityId::from_u128(1), cabinet)]);
        let Placed {
            bounds, part_boxes, ..
        } = layout(&cabinets, &BTreeMap::new(), JointDefaults::default()).remove(0);
        (bounds, part_boxes)
    }

    fn boxes(spec: &Spec) -> Vec<PartBox> {
        alone(spec).1
    }

    /// A box of `part` from its least corner to its greatest, in inches.
    fn piece(part: PartName, min: [f64; 3], max: [f64; 3]) -> PartBox {
        PartBox {
            part,
            min: min.map(inches),
            size: std::array::from_fn(|i| inches(max[i] - min[i])),
        }
    }

    #[test]
    fn the_worked_example_places_each_part_against_the_back_between_the_sides() {
        assert_eq!(
            boxes(&base()),
            [
                piece(PartName::Side, [0.0, 0.0, 0.75], [0.75, 4.0, 21.0]),
                piece(PartName::Side, [0.0, 4.0, 0.75], [0.75, 34.5, 24.0]),
                piece(PartName::Side, [23.25, 0.0, 0.75], [24.0, 4.0, 21.0]),
                piece(PartName::Side, [23.25, 4.0, 0.75], [24.0, 34.5, 24.0]),
                piece(PartName::Bottom, [0.75, 4.0, 0.75], [23.25, 4.75, 24.0]),
                piece(
                    PartName::FrontStretcher,
                    [0.75, 33.75, 20.0],
                    [23.25, 34.5, 24.0]
                ),
                piece(
                    PartName::RearStretcher,
                    [0.75, 33.75, 0.75],
                    [23.25, 34.5, 4.75]
                ),
                piece(PartName::Back, [0.0, 4.0, 0.0], [24.0, 34.5, 0.75]),
                piece(PartName::ToeKick, [0.75, 0.0, 20.25], [23.25, 4.0, 21.0]),
                piece(
                    PartName::Shelf,
                    [0.78125, 18.875, 0.75],
                    [23.21875, 19.625, 23.5]
                ),
            ]
        );
    }

    #[test]
    fn a_full_top_and_no_toe_stand_the_sides_and_back_on_the_cabinets_bottom() {
        let wall = Spec {
            size: Size {
                width: inches(30.0),
                height: inches(30.0),
                depth: inches(12.0),
            },
            toe: Toe {
                height: Length::ZERO,
                setback: Length::ZERO,
            },
            top: FULL_TOP.into(),
            shelves: 2,
            ..base()
        };
        assert_eq!(
            boxes(&wall),
            [
                piece(PartName::Side, [0.0, 0.0, 0.75], [0.75, 30.0, 12.0]),
                piece(PartName::Side, [29.25, 0.0, 0.75], [30.0, 30.0, 12.0]),
                piece(PartName::Bottom, [0.75, 0.0, 0.75], [29.25, 0.75, 12.0]),
                piece(PartName::Top, [0.75, 29.25, 0.75], [29.25, 30.0, 12.0]),
                piece(PartName::Back, [0.0, 0.0, 0.0], [30.0, 30.0, 0.75]),
                piece(
                    PartName::Shelf,
                    [0.78125, 9.75, 0.75],
                    [29.21875, 10.5, 11.5]
                ),
                piece(
                    PartName::Shelf,
                    [0.78125, 19.5, 0.75],
                    [29.21875, 20.25, 11.5]
                ),
            ]
        );
    }

    #[test]
    fn a_shelf_stack_is_omitted_only_when_it_exceeds_the_available_height() {
        let mut spec = base();
        spec.shelves = 2;
        spec.size.height = inches(7.0) - Length::from_nm(1);
        let parts = spec.parts(JointDefaults::default());
        assert_eq!(parts.diagnostics, [Diagnostic::ShelfStackDoesNotFit]);
        assert!(!parts.parts.iter().any(|p| p.name == PartName::Shelf));
        assert_eq!(shelf_heights(&spec), []);

        spec.size.height = inches(7.0);
        let parts = spec.parts(JointDefaults::default());
        assert_eq!(parts.diagnostics, []);
        assert_eq!(
            parts
                .parts
                .iter()
                .find(|p| p.name == PartName::Shelf)
                .unwrap()
                .count,
            2
        );
        assert_eq!(shelf_heights(&spec), [4.75, 5.5]);
    }

    /// Each shelf's underside, in inches.
    fn shelf_heights(spec: &Spec) -> Vec<f64> {
        boxes(spec)
            .iter()
            .filter(|b| b.part == PartName::Shelf)
            .map(|b| b.min[1].as_inches_f64())
            .collect()
    }

    #[test]
    fn shelves_space_evenly_on_the_32nd_grid_with_the_leftover_above_the_top_one() {
        // 29" inside less two shelves leaves 27 1/2", which is three gaps of 9 5/32" and 1/32" over.
        let two = Spec {
            shelves: 2,
            ..base()
        };
        assert_eq!(shelf_heights(&two), [13.90625, 23.8125]);
        let four = Spec {
            shelves: 4,
            ..base()
        };
        // 29" less four shelves leaves 26": five gaps of 5 3/16", and the 1/16" over goes 1/32" each to the last two.
        assert_eq!(shelf_heights(&four), [9.9375, 15.875, 21.8125, 27.78125]);
    }

    /// The templates, and the base varied in every way the spec can vary.
    fn cabinets() -> Vec<Spec> {
        let templates = kaleidoscope_library::cabinet_templates().unwrap();
        let mut specs: Vec<Spec> = templates
            .iter()
            .map(|t| crate::Cabinet::from_template(t).spec)
            .collect();
        for shelves in [0, 3, 7, 20] {
            specs.push(Spec { shelves, ..base() });
        }
        for (height, setback) in [(4.0, 0.0), (0.0, 3.0), (6.0, 5.5), (4.0, 22.5)] {
            let toe = Toe {
                height: inches(height),
                setback: inches(setback),
            };
            specs.push(Spec { toe, ..base() });
        }
        specs.push(Spec {
            top: FULL_TOP.into(),
            ..base()
        });
        specs.push(Spec {
            top: "open".into(),
            ..base()
        });
        specs
    }

    #[test]
    fn no_two_boxes_overlap_and_every_box_sits_inside_its_cabinet() {
        for spec in cabinets() {
            let (cabinet, boxes) = alone(&spec);
            for (i, a) in boxes.iter().enumerate() {
                let inside = (0..3).all(|axis| {
                    cabinet.min[axis] <= a.min[axis]
                        && Length::ZERO < a.size[axis]
                        && a.min[axis] + a.size[axis] <= cabinet.min[axis] + cabinet.size[axis]
                });
                assert!(inside, "{a:?} sticks out of {cabinet:?}");
                for b in boxes.iter().skip(i + 1) {
                    let apart = (0..3).any(|axis| {
                        a.min[axis] + a.size[axis] <= b.min[axis]
                            || b.min[axis] + b.size[axis] <= a.min[axis]
                    });
                    assert!(apart, "{a:?} overlaps {b:?} in {spec:?}");
                }
            }
        }
    }

    fn sorted(mut size: [Length; 3]) -> [Length; 3] {
        size.sort();
        size
    }

    #[test]
    fn each_piece_on_the_list_is_a_box_of_its_size() {
        for spec in cabinets() {
            let boxes = boxes(&spec);
            for part in spec.parts(JointDefaults::default()).parts {
                let piece = match part.notch {
                    // Below the notch, then the full depth above it.
                    Some(n) => vec![
                        sorted([n.height, part.width - n.depth, part.thickness]),
                        sorted([part.length - n.height, part.width, part.thickness]),
                    ],
                    None => vec![sorted([part.length, part.width, part.thickness])],
                };
                let sizes: Vec<_> = boxes
                    .iter()
                    .filter(|b| b.part == part.name)
                    .map(|b| sorted(b.size))
                    .collect();
                assert_eq!(
                    sizes,
                    piece.repeat(part.count as usize),
                    "{part:?} in {spec:?}"
                );
            }
        }
    }

    #[test]
    fn a_notch_as_deep_as_the_side_leaves_only_the_side_above_it() {
        let spec = Spec {
            toe: Toe {
                height: inches(4.0),
                setback: inches(23.25),
            },
            ..base()
        };
        let sides: Vec<_> = boxes(&spec)
            .into_iter()
            .filter(|b| b.part == PartName::Side)
            .collect();
        assert_eq!(
            sides,
            [
                piece(PartName::Side, [0.0, 4.0, 0.75], [0.75, 34.5, 24.0]),
                piece(PartName::Side, [23.25, 4.0, 0.75], [24.0, 34.5, 24.0]),
            ]
        );
    }
}
