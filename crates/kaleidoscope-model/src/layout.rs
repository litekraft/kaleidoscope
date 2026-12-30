use std::collections::BTreeMap;

use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;

use crate::{
    Cabinet, CabinetPosition, Diagnostic, FrontBox, HardwareFit, JointDefaults, Opening, Part,
    PartBox, Parts, Size, Spec,
};

/// A row of cabinets side by side along the wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Run {
    /// Cabinets standing on the floor.
    Base,
    /// Cabinets off the floor.
    Wall,
}

impl Run {
    pub const ALL: [Run; 2] = [Run::Base, Run::Wall];

    /// Stable key for a reservation's run in the document and store.
    pub const fn key(self) -> &'static str {
        match self {
            Run::Base => "base",
            Run::Wall => "wall",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|run| run.key() == key)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Run::Base => "Base run",
            Run::Wall => "Wall run",
        }
    }
}

/// One cabinet in its room: its number, its run, and where it and each of its parts stand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed<'a> {
    pub id: EntityId,
    pub cabinet: &'a Cabinet,
    /// From 1, in creation order.
    pub number: u32,
    pub run: Run,
    /// The cabinet's box in the room, with its stored position as the least corner.
    pub bounds: Bounds,
    /// Each piece of each listed part, in the list's order.
    pub part_boxes: Vec<PartBox>,
    /// Opening IDs in the order used by `FrontBox::opening_index`.
    pub opening_ids: Vec<EntityId>,
    /// Each door and drawer front on the face of its box, top to bottom.
    pub front_boxes: Vec<FrontBox>,
    parts: Parts,
    hardware: HardwareFit,
}

impl Placed<'_> {
    /// The cabinet's cut parts, using the same geometry as the 3D view.
    pub fn parts(&self) -> &[Part] {
        &self.parts.parts
    }

    /// Includes omitted parts, but not hardware fit warnings.
    pub fn panel_diagnostics(&self) -> &[Diagnostic] {
        &self.parts.diagnostics
    }

    pub fn hardware(&self) -> &HardwareFit {
        &self.hardware
    }

    /// Geometry and fit diagnostics for this cabinet, using the default Library hardware.
    /// Library loading errors are reported separately by the hardware report.
    pub fn diagnostics(&self) -> impl Iterator<Item = &Diagnostic> {
        self.panel_diagnostics()
            .iter()
            .chain(self.hardware.hinge_diagnostic.iter())
            .chain(self.hardware.drawer_diagnostic.iter())
    }
}

/// A box in room space: x along the wall, y up from the floor, and z out from the wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub min: [Length; 3],
    pub size: [Length; 3],
}

impl Bounds {
    pub fn right(self) -> Length {
        self.min[0] + self.size[0]
    }

    /// Boxes sharing a face, edge or point still fit; only intersecting interiors overlap.
    pub fn overlaps(self, other: Self) -> bool {
        self.min
            .into_iter()
            .zip(self.size)
            .zip(other.min.into_iter().zip(other.size))
            .all(|((a, a_size), (b, b_size))| a.max(b) < (a + a_size).min(b + b_size))
    }
}

impl Spec {
    pub fn bounds(&self) -> Bounds {
        let CabinetPosition { x, y, z } = self.position;
        let Size {
            width,
            height,
            depth,
        } = self.size;
        Bounds {
            min: [x, y, z],
            size: [width, height, depth],
        }
    }

    pub fn run(&self) -> Run {
        if self.position.y == Length::ZERO {
            Run::Base
        } else {
            Run::Wall
        }
    }
}

/// One room's cabinets in creation order, numbered from 1, with boxes at their stored positions.
pub fn layout<'a>(
    cabinets: &'a BTreeMap<EntityId, Cabinet>,
    openings: &BTreeMap<EntityId, Opening>,
    joint_defaults: JointDefaults,
) -> Vec<Placed<'a>> {
    let stacks = stacks(openings);
    cabinets
        .iter()
        .zip(1..)
        .map(|((&id, cabinet), number)| {
            let bounds = cabinet.spec.bounds();
            let (opening_ids, stack): (Vec<_>, Vec<_>) =
                stacks.get(&id).into_iter().flatten().copied().unzip();
            let (front_boxes, front_diagnostic) = cabinet.spec.fronts(bounds.min, &stack);
            let mut built = cabinet.spec.build(bounds.min, joint_defaults);
            built.parts.add_fronts(&front_boxes, front_diagnostic);
            let [width, depth, floor, ceiling] = cabinet.spec.interior();
            let y = bounds.min[1];
            let hardware = HardwareFit::new(&front_boxes, [width, depth, y + floor, y + ceiling]);
            Placed {
                id,
                cabinet,
                number,
                run: cabinet.spec.run(),
                bounds,
                part_boxes: built.boxes,
                opening_ids,
                front_boxes,
                parts: built.parts,
                hardware,
            }
        })
        .collect()
}

/// Display-only rectangles of countertop. Touching rectangles at the same elevation
/// form a single surface, including where its front edge steps in or out.
/// An uncovered cabinet still bounds its neighbours, so inspection never adds overhangs.
pub fn countertops(
    placed: &[Placed<'_>],
    wall_length: Option<Length>,
    uncovered: Option<EntityId>,
) -> Vec<Bounds> {
    const THICKNESS: Length = Length::from_nm(38_000_000);
    const FRONT: Length = Length::from_nm(20_000_000);
    const END: Length = Length::from_nm(10_000_000);
    let mut floor: Vec<_> = placed
        .iter()
        .filter(|p| p.run == Run::Base && p.bounds.size[0] > Length::ZERO)
        .collect();
    floor.sort_by_key(|p| p.bounds.min[0]);
    let mut tops: Vec<Bounds> = Vec::new();
    for (i, p) in floor.iter().enumerate() {
        if p.cabinet.spec.cabinet_type != "base" || uncovered == Some(p.id) {
            continue;
        }
        let [x, y, z] = p.bounds.min;
        let [_, height, depth] = p.bounds.size;
        // Only the outer ends of the whole floor row may project. Leave gaps clear.
        let left = if i == 0 {
            (x - END).max(Length::ZERO)
        } else {
            x
        };
        let mut right = p.bounds.right();
        if i + 1 == floor.len() {
            let overhang = wall_length.map_or(END, |end| (end - right).clamp(Length::ZERO, END));
            right = right + overhang;
        }
        let top = y + height;
        let front = p.front_boxes.first().map_or_else(
            || crate::Stock::default().front.length(),
            |front| front.size[2],
        );
        let reach = depth + front + FRONT;
        if let Some(last) = tops.last_mut()
            && last.right() == left
            && last.min[1] == top
            && last.min[2] == z
            && last.size[2] == reach
        {
            last.size[0] = right - last.min[0];
        } else {
            tops.push(Bounds {
                min: [left, top, z],
                size: [right - left, THICKNESS, reach],
            });
        }
    }
    tops
}

/// Each cabinet's openings, top to bottom.
fn stacks(openings: &BTreeMap<EntityId, Opening>) -> BTreeMap<EntityId, Vec<(EntityId, &Opening)>> {
    let mut stacks = BTreeMap::<_, Vec<_>>::new();
    for (&id, opening) in openings {
        stacks
            .entry(opening.cabinet)
            .or_default()
            .push((id, opening));
    }
    for stack in stacks.values_mut() {
        // Stable, so openings that share a position, as two people adding at once can, stay in ID order.
        stack.sort_by(|(_, a), (_, b)| a.position.cmp(&b.position));
    }
    stacks
}

#[cfg(test)]
mod tests {
    use kaleidoscope_library::Uuid;

    use super::Run::{Base, Wall};
    use super::*;
    use crate::{OpeningSpec, PartName, Position, Toe};

    fn inches(v: f64) -> Length {
        Length::from_inches_f64(v).unwrap()
    }

    /// Width, height and room coordinates in inches.
    fn cabinet(cabinet_type: &str, width: f64, height: f64, xyz: [f64; 3]) -> Cabinet {
        let [x, y, z] = xyz.map(inches);
        Cabinet {
            template_ref: Uuid::nil(),
            spec: Spec {
                stock: Default::default(),
                joint_overrides: Default::default(),
                name: cabinet_type.into(),
                cabinet_type: cabinet_type.into(),
                size: Size {
                    width: inches(width),
                    height: inches(height),
                    depth: inches(24.0),
                },
                toe: Toe {
                    height: Length::ZERO,
                    setback: Length::ZERO,
                },
                top: "full top".into(),
                shelves: 0,
                position: CabinetPosition { x, y, z },
            },
        }
    }

    /// Cabinets keyed 1, 2, 3… in the order given, which is creation order.
    fn created(cabinets: impl IntoIterator<Item = Cabinet>) -> BTreeMap<EntityId, Cabinet> {
        (1..).map(EntityId::from_u128).zip(cabinets).collect()
    }

    #[test]
    fn countertops_merge_in_wall_order_and_step_without_losing_front_overhang() {
        let mut shallow = cabinet("base", 18., 34., [48., 0., 0.]);
        shallow.spec.size.depth = inches(16.);
        let units = created([
            shallow,
            cabinet("base", 24., 34., [24., 0., 0.]),
            cabinet("base", 24., 34., [0., 0., 0.]),
            cabinet("wall", 24., 30., [80., 54., 0.]),
        ]);
        let placed = layout(&units, &BTreeMap::new(), JointDefaults::default());
        let tops = countertops(&placed, None, None);
        let mm = |n| Length::from_mm(n).unwrap();
        assert_eq!(
            tops,
            [
                Bounds {
                    min: [inches(0.), inches(34.), inches(0.)],
                    size: [inches(48.), mm(38), inches(24.75) + mm(20)]
                },
                Bounds {
                    min: [inches(48.), inches(34.), inches(0.)],
                    size: [inches(18.) + mm(10), mm(38), inches(16.75) + mm(20)]
                }
            ]
        );
        assert_eq!(
            countertops(&placed, Some(inches(66.)), None)[1].right(),
            inches(66.)
        );
    }

    #[test]
    fn countertops_preserve_gaps_height_changes_and_tall_boundaries() {
        let units = created([
            cabinet("base", 24., 34., [1., 0., 0.]),
            cabinet("base", 24., 34., [26., 0., 0.]),
            cabinet("base", 24., 42., [50., 0., 0.]),
            cabinet("tall", 24., 84., [74., 0., 0.]),
        ]);
        let tops = countertops(
            &layout(&units, &BTreeMap::new(), JointDefaults::default()),
            None,
            None,
        );
        assert_eq!(tops.len(), 3);
        assert_eq!(tops[0].min[0], inches(1.) - Length::from_mm(10).unwrap());
        assert_eq!(tops[0].right(), inches(25.));
        assert_eq!(tops[1].min[0], inches(26.));
        assert_eq!(tops[1].right(), inches(50.));
        assert_eq!(tops[2].min[1], inches(42.));
        assert_eq!(tops[2].right(), inches(74.));
    }

    #[test]
    fn cabinets_come_in_creation_order_numbered_from_1_not_left_to_right() {
        let id = EntityId::from_u128;
        let cabinets = BTreeMap::from([
            (id(30), cabinet("wall", 18.0, 30.0, [12.0, 54.0, 0.0])),
            (id(7), cabinet("base", 24.0, 34.5, [42.0, 0.0, 0.0])),
            (id(12), cabinet("base", 36.0, 34.5, [0.0, 0.0, 0.0])),
        ]);
        let numbered: Vec<_> = layout(&cabinets, &BTreeMap::new(), JointDefaults::default())
            .iter()
            .map(|c| (c.id, c.number, c.cabinet.spec.size.width))
            .collect();
        assert_eq!(
            numbered,
            [
                (id(7), 1, inches(24.0)),
                (id(12), 2, inches(36.0)),
                (id(30), 3, inches(18.0)),
            ]
        );
    }

    /// A box from its least corner to its greatest, in inches.
    fn bounds(min: [f64; 3], max: [f64; 3]) -> Bounds {
        Bounds {
            min: min.map(inches),
            size: std::array::from_fn(|i| inches(max[i] - min[i])),
        }
    }

    fn kitchen() -> BTreeMap<EntityId, Cabinet> {
        let mut hung = cabinet("wall", 30.0, 30.0, [54.0, 54.0, 2.0]);
        hung.spec.size.depth = inches(12.0);
        created([
            cabinet("base", 24.0, 34.5, [0.0, 0.0, 0.0]),
            cabinet("tall", 24.0, 84.0, [30.0, 0.0, 0.0]),
            hung,
        ])
    }

    #[test]
    fn each_cabinet_box_stands_at_its_room_coordinates() {
        let boxes: Vec<_> = layout(&kitchen(), &BTreeMap::new(), JointDefaults::default())
            .iter()
            .map(|c| c.bounds)
            .collect();
        assert_eq!(
            boxes,
            [
                bounds([0.0, 0.0, 0.0], [24.0, 34.5, 24.0]),
                bounds([30.0, 0.0, 0.0], [54.0, 84.0, 24.0]),
                bounds([54.0, 54.0, 2.0], [84.0, 84.0, 14.0]),
            ]
        );
    }

    /// A box of `part` from its least corner to its greatest, in inches.
    fn piece(part: PartName, min: [f64; 3], max: [f64; 3]) -> PartBox {
        let Bounds { min, size } = bounds(min, max);
        PartBox { part, min, size }
    }

    #[test]
    fn each_part_follows_its_cabinets_room_coordinates() {
        let cabinets = kitchen();
        let placed = layout(&cabinets, &BTreeMap::new(), JointDefaults::default());
        assert_eq!(
            placed[2].part_boxes,
            [
                piece(PartName::Side, [54.0, 54.0, 2.75], [54.75, 84.0, 14.0]),
                piece(PartName::Side, [83.25, 54.0, 2.75], [84.0, 84.0, 14.0]),
                piece(PartName::Bottom, [54.75, 54.0, 2.75], [83.25, 54.75, 14.0]),
                piece(PartName::Top, [54.75, 83.25, 2.75], [83.25, 84.0, 14.0]),
                piece(PartName::Back, [54.0, 54.0, 2.0], [84.0, 84.0, 2.75]),
            ]
        );
    }

    #[test]
    fn drawer_hardware_fit_is_distinct_from_the_opening_stack_fit() {
        let id = EntityId::from_u128;
        let mut shallow = cabinet("base", 24.0, 18.0, [0.0; 3]);
        shallow.spec.size.depth = inches(10.0);
        let narrow = cabinet("base", 1.75, 18.0, [24.0, 0.0, 0.0]);
        let cabinets = created([shallow, narrow]);
        let drawer = |cabinet, height| Opening {
            cabinet,
            position: Position::first(),
            spec: OpeningSpec {
                kind: "drawer".into(),
                doors: 1,
                height: Some(inches(height)),
            },
        };
        let openings = BTreeMap::from([
            (id(3), drawer(id(1), 6.0)),
            (id(4), drawer(id(1), 30.0)),
            (id(5), drawer(id(2), 6.0)),
        ]);
        let placed = layout(&cabinets, &openings, JointDefaults::default());
        assert_eq!(
            placed[0].diagnostics().collect::<Vec<_>>(),
            [
                &Diagnostic::OpeningStackDoesNotFit,
                &Diagnostic::NoDrawerSlideFits
            ]
        );
        assert_eq!(
            placed[1].diagnostics().collect::<Vec<_>>(),
            [&Diagnostic::DrawerBoxDoesNotFit]
        );
    }

    #[test]
    fn the_run_follows_the_off_floor_value_never_the_type() {
        let on_the_floor = cabinet("wall", 24.0, 30.0, [0.0, 0.0, 0.0]);
        let hung = cabinet("base", 18.0, 34.5, [0.0, 54.0, 0.0]);
        let cabinets = created([on_the_floor, hung]);
        let runs: Vec<_> = layout(&cabinets, &BTreeMap::new(), JointDefaults::default())
            .into_iter()
            .map(|c| c.run)
            .collect();
        assert_eq!(runs, [Base, Wall]);
    }
}
