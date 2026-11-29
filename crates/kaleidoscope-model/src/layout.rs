use std::collections::BTreeMap;

use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;

use crate::{Cabinet, FrontBox, Opening, PartBox, Parts};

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

    pub const fn label(self) -> &'static str {
        match self {
            Run::Base => "Base run",
            Run::Wall => "Wall run",
        }
    }
}

/// One cabinet as its room lays it out: its number, its run, and where it and each of its parts stand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed<'a> {
    pub id: EntityId,
    pub cabinet: &'a Cabinet,
    /// From 1, in creation order.
    pub number: u32,
    pub run: Run,
    /// The cabinet's box in the room. Its least corner is its place: along the wall from the left end, at its elevation, with its back against the wall.
    pub bounds: Bounds,
    /// Each piece of each listed part, in the list's order.
    pub part_boxes: Vec<PartBox>,
    /// Opening IDs in the order used by `FrontBox::opening_index`.
    pub opening_ids: Vec<EntityId>,
    /// Each door and drawer front on the face of its box, top to bottom.
    pub front_boxes: Vec<FrontBox>,
    skipped_fronts: bool,
}

impl Placed<'_> {
    /// Inside width, depth, floor and ceiling of the box. Heights are in room coordinates.
    pub fn interior(&self) -> [Length; 4] {
        use crate::parts::T;

        let [width, height, depth] = self.bounds.size;
        let y = self.bounds.min[1];
        [
            width - T - T,
            depth - T,
            y + self.cabinet.spec.toe.height + T,
            y + height - T,
        ]
    }

    /// The cabinet's cut parts and warnings, using the same fronts as the 3D view.
    pub fn parts(&self) -> Parts {
        self.cabinet
            .spec
            .parts_with_fronts(&self.front_boxes, self.skipped_fronts)
    }
}

/// A box in the room, square to the wall: x along the wall from its left end, y up from the floor and z out from the wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub min: [Length; 3],
    pub size: [Length; 3],
}

/// One room's cabinets in creation order, each numbered and placed along the wall, calculated and never stored (see `docs/decisions.md`, a room lays its cabinets out along one wall). Every list and view reads cabinets, their places and their boxes from here.
pub fn layout<'a>(
    cabinets: &'a BTreeMap<EntityId, Cabinet>,
    openings: &BTreeMap<EntityId, Opening>,
) -> Vec<Placed<'a>> {
    let stacks = stacks(openings);
    let (base, wall): (Vec<_>, Vec<_>) = cabinets
        .iter()
        .partition(|(_, c)| c.spec.elevation == Length::ZERO);
    let base = pack(base, &[]);
    let wall = pack(wall, &base);
    let in_creation_order: BTreeMap<_, _> = [(Run::Base, base), (Run::Wall, wall)]
        .into_iter()
        .flat_map(|(run, packed)| {
            packed
                .into_iter()
                .map(move |(id, cabinet, span)| (id, (cabinet, run, span)))
        })
        .collect();
    in_creation_order
        .into_iter()
        .zip(1..)
        .map(|((id, (cabinet, run, span)), number)| {
            let size = cabinet.spec.size;
            let min = [span.left, cabinet.spec.elevation, Length::ZERO];
            let (opening_ids, stack): (Vec<_>, Vec<_>) =
                stacks.get(&id).into_iter().flatten().copied().unzip();
            let (front_boxes, skipped_fronts) = cabinet.spec.fronts(min, &stack);
            Placed {
                id,
                cabinet,
                number,
                run,
                bounds: Bounds {
                    min,
                    size: [size.width, size.height, size.depth],
                },
                part_boxes: cabinet.spec.boxes(min),
                opening_ids,
                front_boxes,
                skipped_fronts,
            }
        })
        .collect()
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

/// The stretch of wall a cabinet covers and the height its top reaches.
#[derive(Debug, Clone, Copy)]
struct Span {
    left: Length,
    right: Length,
    reach: Length,
}

/// Packs one run's `cabinets` side by side from the left end in creation order, moving each past any of `obstacles`, ordered left to right, that reaches above its bottom.
fn pack<'a>(
    cabinets: Vec<(&EntityId, &'a Cabinet)>,
    obstacles: &[(EntityId, &Cabinet, Span)],
) -> Vec<(EntityId, &'a Cabinet, Span)> {
    let mut end = Length::ZERO;
    cabinets
        .into_iter()
        .map(|(&id, cabinet)| {
            let (size, bottom) = (cabinet.spec.size, cabinet.spec.elevation);
            let left = obstacles
                .iter()
                .map(|(_, _, o)| o)
                .filter(|o| o.reach > bottom)
                .fold(end, |left, o| {
                    if o.left < left + size.width && left < o.right {
                        o.right
                    } else {
                        left
                    }
                });
            end = left + size.width;
            let span = Span {
                left,
                right: end,
                reach: bottom + size.height,
            };
            (id, cabinet, span)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use kaleidoscope_library::Uuid;

    use super::Run::{Base, Wall};
    use super::*;
    use crate::{PartName, Size, Spec, Toe};

    fn inches(v: f64) -> Length {
        Length::from_inches_f64(v).unwrap()
    }

    /// Width, height and elevation in inches.
    fn cabinet(cabinet_type: &str, width: f64, height: f64, elevation: f64) -> Cabinet {
        Cabinet {
            template_ref: Uuid::nil(),
            spec: Spec {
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
                elevation: inches(elevation),
            },
        }
    }

    fn base(width: f64) -> Cabinet {
        cabinet("base", width, 34.5, 0.0)
    }

    fn wall(width: f64) -> Cabinet {
        cabinet("wall", width, 30.0, 54.0)
    }

    fn tall(width: f64) -> Cabinet {
        cabinet("tall", width, 84.0, 0.0)
    }

    /// Cabinets keyed 1, 2, 3… in the order given, which is creation order.
    fn created(cabinets: impl IntoIterator<Item = Cabinet>) -> BTreeMap<EntityId, Cabinet> {
        (1..).map(EntityId::from_u128).zip(cabinets).collect()
    }

    /// Each cabinet's run and distance in inches from the wall's left end, in the order laid out.
    fn places(cabinets: &BTreeMap<EntityId, Cabinet>) -> Vec<(Run, f64)> {
        layout(cabinets, &BTreeMap::new())
            .iter()
            .map(|c| (c.run, c.bounds.min[0].as_inches_f64()))
            .collect()
    }

    #[test]
    fn cabinets_come_in_creation_order_numbered_from_1() {
        let id = EntityId::from_u128;
        let cabinets = BTreeMap::from([
            (id(30), wall(18.0)),
            (id(7), base(24.0)),
            (id(12), base(36.0)),
        ]);
        let numbered: Vec<_> = layout(&cabinets, &BTreeMap::new())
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

    /// A base, a tall cabinet, and a wall cabinet 12" deep that moves past the tall one, which reaches above its bottom.
    fn kitchen() -> BTreeMap<EntityId, Cabinet> {
        let mut hung = wall(30.0);
        hung.spec.size.depth = inches(12.0);
        created([base(24.0), tall(24.0), hung])
    }

    #[test]
    fn each_cabinets_box_stands_at_its_place_along_the_wall_and_its_elevation() {
        let boxes: Vec<_> = layout(&kitchen(), &BTreeMap::new())
            .iter()
            .map(|c| c.bounds)
            .collect();
        assert_eq!(
            boxes,
            [
                bounds([0.0, 0.0, 0.0], [24.0, 34.5, 24.0]),
                bounds([24.0, 0.0, 0.0], [48.0, 84.0, 24.0]),
                bounds([48.0, 54.0, 0.0], [78.0, 84.0, 12.0]),
            ]
        );
    }

    /// A box of `part` from its least corner to its greatest, in inches.
    fn piece(part: PartName, min: [f64; 3], max: [f64; 3]) -> PartBox {
        let Bounds { min, size } = bounds(min, max);
        PartBox { part, min, size }
    }

    #[test]
    fn each_part_stands_in_the_room_at_its_cabinets_place_and_elevation() {
        let cabinets = kitchen();
        let placed = layout(&cabinets, &BTreeMap::new());
        // A 30" × 30" × 12" full top with no toe, 48" along the wall and 54" off the floor.
        assert_eq!(
            placed[2].part_boxes,
            [
                piece(PartName::Side, [48.0, 54.0, 0.75], [48.75, 84.0, 12.0]),
                piece(PartName::Side, [77.25, 54.0, 0.75], [78.0, 84.0, 12.0]),
                piece(PartName::Bottom, [48.75, 54.0, 0.75], [77.25, 54.75, 12.0]),
                piece(PartName::Top, [48.75, 83.25, 0.75], [77.25, 84.0, 12.0]),
                piece(PartName::Back, [48.0, 54.0, 0.0], [78.0, 84.0, 0.75]),
            ]
        );
    }

    #[test]
    fn the_base_run_packs_its_cabinets_side_by_side_from_the_left_end() {
        let cabinets = created([base(24.0), base(36.0), base(18.0)]);
        assert_eq!(places(&cabinets), [(Base, 0.0), (Base, 24.0), (Base, 60.0)]);
    }

    #[test]
    fn cabinets_off_the_floor_pack_into_the_wall_run_from_the_left_end() {
        let cabinets = created([base(24.0), wall(18.0), base(36.0), wall(30.0)]);
        assert_eq!(
            places(&cabinets),
            [(Base, 0.0), (Wall, 0.0), (Base, 24.0), (Wall, 18.0)]
        );
    }

    #[test]
    fn the_wall_run_moves_past_base_run_cabinets_that_reach_above_its_bottom() {
        let up_to_the_tall = wall(24.0);
        let cabinets = created([
            base(24.0),
            tall(24.0),
            up_to_the_tall,
            wall(30.0),
            tall(18.0),
            base(36.0),
        ]);
        assert_eq!(
            places(&cabinets),
            [
                (Base, 0.0),
                (Base, 24.0),
                (Wall, 0.0),
                (Wall, 66.0),
                (Base, 48.0),
                (Base, 66.0),
            ]
        );
    }

    #[test]
    fn a_base_cabinet_that_stops_at_or_below_a_wall_cabinets_bottom_does_not_move_it() {
        let up_to_the_wall_cabinets = cabinet("base", 24.0, 54.0, 0.0);
        let cabinets = created([base(24.0), up_to_the_wall_cabinets, wall(48.0)]);
        assert_eq!(places(&cabinets), [(Base, 0.0), (Base, 24.0), (Wall, 0.0)]);
    }

    #[test]
    fn the_run_follows_elevation_never_the_type() {
        let on_the_floor = cabinet("wall", 24.0, 30.0, 0.0);
        let hung = cabinet("base", 18.0, 34.5, 54.0);
        let cabinets = created([on_the_floor, hung]);
        assert_eq!(places(&cabinets), [(Base, 0.0), (Wall, 0.0)]);
    }
}
