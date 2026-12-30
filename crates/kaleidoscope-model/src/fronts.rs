//! The fronts a cabinet's openings put on the face of its box (see "How the MVP cabinet is built" and "A cabinet's front is a stack of openings" in `docs/decisions.md`).

use kaleidoscope_core::Length;

use crate::cabinet::{Size, Spec};
use crate::parts::inches;
use crate::{Diagnostic, Opening};

/// The reveal at each outer edge of the front.
const REVEAL: Length = inches(1, 16);
/// The gap between two fronts, and between the doors of a pair.
const GAP: Length = inches(1, 8);
/// An opening of this kind is a drawer, whatever its number of doors.
const DRAWER: &str = "drawer";

/// One front on the face of its box: x along the wall from the cabinet's left end, y up from its bottom and z out from the wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrontBox {
    /// The opening's index in the ordered stack, including openings that generated no front.
    pub opening_index: usize,
    pub min: [Length; 3],
    pub size: [Length; 3],
    pub drawer: bool,
    /// This is the right leaf of a door pair, so its meeting edge is on the left.
    pub right_leaf: bool,
}

impl Spec {
    /// The fronts its `stack` of openings puts on the face of the box, top to bottom, with the cabinet's least corner at `at`. A stack that overruns the cabinet's face draws only the fronts that fit on it.
    pub(crate) fn fronts(
        &self,
        at: [Length; 3],
        stack: &[&Opening],
    ) -> (Vec<FrontBox>, Option<Diagnostic>) {
        if stack.is_empty() {
            return (Vec::new(), None);
        }
        let Size {
            width: w,
            height: h,
            depth: d,
        } = self.size;
        let thickness = self.stock.front.length();
        if d.checked_add(thickness).is_none()
            || at[2]
                .checked_add(d)
                .and_then(|face| face.checked_add(thickness))
                .is_none()
        {
            return (Vec::new(), Some(Diagnostic::FrontDepthOverflow));
        }
        let zero = Length::ZERO;
        let across = w - REVEAL - REVEAL;
        let fixed: Length = stack
            .iter()
            .filter_map(|opening| opening.spec.height)
            .fold(zero, |total, height| total + height);
        let gaps = Length::from_nm(GAP.nm() * stack.len().saturating_sub(1) as i64);
        let shared = stack
            .iter()
            .filter(|opening| opening.spec.height.is_none())
            .count();
        let shared_space = (h - self.toe.height - REVEAL - REVEAL - gaps - fixed).max(zero);
        let mut shares = shared_space.split(shared).collect::<Vec<_>>().into_iter();
        let mut top = h - REVEAL;
        let mut fronts = Vec::new();
        let mut skipped = false;
        for (opening_index, opening) in stack.iter().enumerate() {
            let height = match opening.spec.height {
                Some(height) => height,
                None => shares.next().unwrap_or(zero),
            };
            let bottom = top - height;
            let widths: Vec<Length> = if opening.spec.kind == DRAWER {
                vec![across]
            } else {
                match opening.spec.doors {
                    2 => (across - GAP).split(2).collect(),
                    _ => vec![across],
                }
            };
            let mut left = REVEAL;
            for (index, width) in widths.into_iter().enumerate() {
                if width > zero && height > zero && bottom >= self.toe.height + REVEAL {
                    fronts.push(FrontBox {
                        opening_index,
                        min: [at[0] + left, at[1] + bottom, at[2] + d],
                        size: [width, height, thickness],
                        drawer: opening.spec.kind == DRAWER,
                        right_leaf: index == 1,
                    });
                } else {
                    skipped = true;
                }
                left = left + width + GAP;
            }
            top = bottom - GAP;
        }
        (
            fronts,
            skipped.then_some(Diagnostic::OpeningStackDoesNotFit),
        )
    }
}

#[cfg(test)]
mod tests {
    use kaleidoscope_core::Length;

    use super::*;
    use crate::opening::OpeningSpec;
    use crate::{Position, Size, Spec, Toe};

    fn inches(v: f64) -> Length {
        Length::from_inches_f64(v).unwrap()
    }

    /// A 24" × 34 1/2" × 24" base with stretchers and one shelf.
    fn base() -> Spec {
        Spec {
            stock: Default::default(),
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
            top: crate::cabinet::STRETCHERS.into(),
            shelves: 1,
            position: crate::CabinetPosition::default(),
            joint_overrides: Default::default(),
        }
    }

    /// An opening of `kind` with `doors` doors and an optional fixed `height`, its position in the stack ignored here.
    fn opening(kind: &str, doors: u8, height: Option<f64>) -> Opening {
        Opening {
            cabinet: kaleidoscope_doc::EntityId::from_u128(1),
            position: Position::first(),
            spec: OpeningSpec {
                kind: kind.into(),
                doors,
                height: height.map(inches),
            },
        }
    }

    /// The fronts `spec` puts on `stack` with its least corner at `at`.
    fn fronts(spec: &Spec, at: [Length; 3], stack: &[Opening]) -> Vec<FrontBox> {
        let stack: Vec<&Opening> = stack.iter().collect();
        spec.fronts(at, &stack).0
    }

    /// A front from its least corner to its greatest, in inches.
    fn front(min: [f64; 3], max: [f64; 3], drawer: bool) -> FrontBox {
        FrontBox {
            opening_index: 0,
            min: min.map(inches),
            size: std::array::from_fn(|i| inches(max[i] - min[i])),
            drawer,
            right_leaf: false,
        }
    }

    #[test]
    fn a_door_is_three_quarters_thick_on_the_face_and_starts_a_reveal_above_the_toe() {
        let fronts = fronts(&base(), [Length::ZERO; 3], &[opening("doors", 1, None)]);
        assert_eq!(
            fronts,
            [front(
                [1.0 / 16.0, 4.0 + 1.0 / 16.0, 24.0],
                [24.0 - 1.0 / 16.0, 34.5 - 1.0 / 16.0, 24.75],
                false
            )]
        );
    }

    #[test]
    fn a_pair_of_doors_splits_the_width_with_a_gap_between_them() {
        let fronts = fronts(&base(), [Length::ZERO; 3], &[opening("doors", 2, None)]);
        assert_eq!(
            fronts,
            [
                front(
                    [1.0 / 16.0, 4.0 + 1.0 / 16.0, 24.0],
                    [1.0 / 16.0 + 11.875, 34.5 - 1.0 / 16.0, 24.75],
                    false
                ),
                FrontBox {
                    right_leaf: true,
                    ..front(
                        [12.0625, 4.0 + 1.0 / 16.0, 24.0],
                        [24.0 - 1.0 / 16.0, 34.5 - 1.0 / 16.0, 24.75],
                        false
                    )
                },
            ]
        );
    }

    #[test]
    fn fixed_heights_come_off_first_and_the_shares_split_the_rest_on_the_32nd_grid() {
        let fronts = fronts(
            &base(),
            [Length::ZERO; 3],
            &[
                opening("drawer", 1, Some(6.0)),
                opening("drawer", 1, None),
                opening("drawer", 1, None),
            ],
        );
        let heights: Vec<_> = fronts.iter().map(|f| f.size[1].as_inches_f64()).collect();
        assert_eq!(heights, [6.0, 12.0625, 12.0625]);
        let tops: Vec<_> = fronts
            .iter()
            .map(|f| (f.min[1] + f.size[1]).as_inches_f64())
            .collect();
        assert_eq!(tops, [34.4375, 28.3125, 16.125]);
    }

    #[test]
    fn generated_fronts_keep_their_opening_index_after_a_zero_share_is_skipped() {
        let generated = fronts(
            &base(),
            [Length::ZERO; 3],
            &[
                opening("doors", 1, None),
                opening("doors", 1, None),
                opening("doors", 1, Some(30.09375)),
            ],
        );

        assert_eq!(
            generated
                .iter()
                .map(|front| front.opening_index)
                .collect::<Vec<_>>(),
            [1, 2]
        );
        assert_eq!(generated[0].size[1], inches(1.0 / 32.0));
        assert_eq!(generated[1].size[1], inches(30.09375));
    }

    #[test]
    fn a_front_stands_on_the_cabinet_at_its_place_and_elevation() {
        let fronts = fronts(
            &base(),
            [inches(12.0), inches(54.0), Length::ZERO],
            &[opening("doors", 1, None)],
        );
        assert_eq!(
            fronts,
            [front(
                [12.0 + 1.0 / 16.0, 58.0 + 1.0 / 16.0, 24.0],
                [36.0 - 1.0 / 16.0, 88.5 - 1.0 / 16.0, 24.75],
                false
            )]
        );
    }

    #[test]
    fn a_share_above_fixed_heights_that_overrun_keeps_the_stack_inside_the_cabinet() {
        let short = Spec {
            size: Size {
                width: inches(24.0),
                height: inches(10.0),
                depth: inches(24.0),
            },
            ..base()
        };
        let stack: Vec<Opening> = std::iter::once(opening("doors", 1, None))
            .chain((0..5).map(|_| opening("drawer", 1, Some(5.0))))
            .collect();
        // The share takes 0" of the overrun, so the first fixed front starts one gap below the top.
        assert_eq!(
            fronts(&short, [Length::ZERO; 3], &stack),
            [FrontBox {
                opening_index: 1,
                ..front(
                    [1.0 / 16.0, 4.0 + 1.0 / 16.0 + 3.0 / 4.0, 24.0],
                    [24.0 - 1.0 / 16.0, 10.0 - 1.0 / 16.0 - 1.0 / 8.0, 24.75],
                    true
                )
            }]
        );
    }

    #[test]
    fn an_empty_stack_or_one_that_cannot_fit_draws_no_front_to_break_the_view() {
        assert_eq!(fronts(&base(), [Length::ZERO; 3], &[]), []);
        let tiny = Spec {
            size: Size {
                width: inches(1.0),
                height: inches(4.5),
                depth: inches(24.0),
            },
            ..base()
        };
        assert_eq!(
            fronts(
                &tiny,
                [Length::ZERO; 3],
                &[opening("drawer", 1, Some(6.0)), opening("doors", 2, None),]
            ),
            []
        );
    }
}
