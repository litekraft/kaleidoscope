use std::collections::BTreeMap;

use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;

use crate::Cabinet;

/// A row of cabinets side by side along the wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Run {
    /// Cabinets standing on the floor.
    Base,
    /// Cabinets off the floor.
    Wall,
}

/// Where a cabinet stands along its room's wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub run: Run,
    /// From the wall's left end to the cabinet's left side.
    pub left: Length,
}

/// Every cabinet's place along the wall, calculated and never stored (see `docs/decisions.md`, a room lays its cabinets out along one wall).
pub fn layout(cabinets: &BTreeMap<EntityId, Cabinet>) -> BTreeMap<EntityId, Place> {
    let (base, wall): (Vec<_>, Vec<_>) = cabinets
        .iter()
        .partition(|(_, c)| c.spec.elevation == Length::ZERO);
    let base = pack(base, &[]);
    let wall = pack(wall, &base);
    [(Run::Base, base), (Run::Wall, wall)]
        .into_iter()
        .flat_map(|(run, packed)| {
            packed
                .into_iter()
                .map(move |(id, Span { left, .. })| (id, Place { run, left }))
        })
        .collect()
}

/// The stretch of wall a cabinet covers and how high it reaches.
#[derive(Debug, Clone, Copy)]
struct Span {
    left: Length,
    right: Length,
    top: Length,
}

/// Packs `run` side by side from the left end in creation order, moving each cabinet past any of `obstacles`, ordered left to right, that reaches above its bottom.
fn pack(run: Vec<(&EntityId, &Cabinet)>, obstacles: &[(EntityId, Span)]) -> Vec<(EntityId, Span)> {
    let mut end = Length::ZERO;
    run.into_iter()
        .map(|(&id, cabinet)| {
            let (size, bottom) = (cabinet.spec.size, cabinet.spec.elevation);
            let left = obstacles
                .iter()
                .map(|(_, o)| o)
                .filter(|o| o.top > bottom)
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
                top: bottom + size.height,
            };
            (id, span)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use kaleidoscope_library::Uuid;

    use super::*;
    use crate::{Size, Spec, Toe};

    fn inches(v: f64) -> Length {
        Length::from_inches_f64(v).unwrap()
    }

    /// A cabinet `width` × `height` inches with its bottom `elevation` inches off the floor.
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
    fn room(cabinets: impl IntoIterator<Item = Cabinet>) -> BTreeMap<EntityId, Cabinet> {
        (1..).map(EntityId::from_u128).zip(cabinets).collect()
    }

    fn places(run: Run, lefts: &[(u128, f64)]) -> BTreeMap<EntityId, Place> {
        lefts
            .iter()
            .map(|&(id, left)| {
                let place = Place {
                    run,
                    left: inches(left),
                };
                (EntityId::from_u128(id), place)
            })
            .collect()
    }

    #[test]
    fn the_base_run_packs_its_cabinets_side_by_side_from_the_left_end() {
        let cabinets = room([base(24.0), base(36.0), base(18.0)]);
        assert_eq!(
            layout(&cabinets),
            places(Run::Base, &[(1, 0.0), (2, 24.0), (3, 60.0)])
        );
    }

    #[test]
    fn cabinets_off_the_floor_pack_into_the_wall_run_from_the_left_end() {
        let cabinets = room([base(24.0), wall(18.0), base(36.0), wall(30.0)]);
        let mut expected = places(Run::Base, &[(1, 0.0), (3, 24.0)]);
        expected.extend(places(Run::Wall, &[(2, 0.0), (4, 18.0)]));
        assert_eq!(layout(&cabinets), expected);
    }

    #[test]
    fn the_wall_run_moves_past_base_run_cabinets_that_reach_above_its_bottom() {
        let cabinets = room([
            base(24.0),
            tall(24.0),
            wall(18.0),
            wall(30.0),
            tall(18.0),
            base(36.0),
        ]);
        let mut expected = places(Run::Base, &[(1, 0.0), (2, 24.0), (5, 48.0), (6, 66.0)]);
        expected.extend(places(Run::Wall, &[(3, 0.0), (4, 66.0)]));
        assert_eq!(layout(&cabinets), expected);
    }

    #[test]
    fn a_base_cabinet_that_stops_at_or_below_a_wall_cabinets_bottom_does_not_move_it() {
        let up_to_the_wall_cabinets = cabinet("base", 24.0, 54.0, 0.0);
        let cabinets = room([base(24.0), up_to_the_wall_cabinets, wall(48.0)]);
        let mut expected = places(Run::Base, &[(1, 0.0), (2, 24.0)]);
        expected.extend(places(Run::Wall, &[(3, 0.0)]));
        assert_eq!(layout(&cabinets), expected);
    }

    #[test]
    fn the_run_follows_elevation_never_the_type() {
        let on_the_floor = cabinet("wall", 24.0, 30.0, 0.0);
        let hung = cabinet("base", 18.0, 34.5, 54.0);
        let cabinets = room([on_the_floor, hung]);
        let mut expected = places(Run::Base, &[(1, 0.0)]);
        expected.extend(places(Run::Wall, &[(2, 0.0)]));
        assert_eq!(layout(&cabinets), expected);
    }
}
