//! Exact lengths stored as integer nanometres.
//!
//! Every metric length to the nanometre and every inch fraction down to 1/64" is a whole number of nanometres, so the lengths a shop types add up and compare exactly. Stored dimensions never use floats. Conversion to/from inches and millimetres happens at the edges (UI, I/O).

use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, Neg, Sub};

use serde::{Deserialize, Serialize};

mod parse;

const NM_PER_MM: i64 = 1_000_000;
/// 1 inch = 25.4 mm exactly.
const NM_PER_INCH: i64 = 25_400_000;
const NM_PER_32ND: u64 = NM_PER_INCH as u64 / 32;
const NM_PER_64TH: u64 = NM_PER_INCH as u64 / 64;

/// Serialized as a plain integer number of nanometres.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Length(i64);

impl Length {
    pub const ZERO: Length = Length(0);

    pub const fn from_nm(nm: i64) -> Self {
        Length(nm)
    }

    pub const fn nm(self) -> i64 {
        self.0
    }

    /// Returns `None` on overflow.
    pub fn from_mm(mm: i64) -> Option<Self> {
        mm.checked_mul(NM_PER_MM).map(Length)
    }

    /// Rounds to the nearest nanometre. Returns `None` for non-finite or out-of-range input.
    pub fn from_mm_f64(mm: f64) -> Option<Self> {
        f64_to_nm(mm * NM_PER_MM as f64)
    }

    /// Rounds to the nearest nanometre. Returns `None` for non-finite or out-of-range input.
    pub fn from_inches_f64(inches: f64) -> Option<Self> {
        f64_to_nm(inches * NM_PER_INCH as f64)
    }

    pub fn as_mm_f64(self) -> f64 {
        self.0 as f64 / NM_PER_MM as f64
    }

    pub fn as_inches_f64(self) -> f64 {
        self.0 as f64 / NM_PER_INCH as f64
    }

    pub fn checked_add(self, rhs: Length) -> Option<Length> {
        self.0.checked_add(rhs.0).map(Length)
    }

    pub fn checked_sub(self, rhs: Length) -> Option<Length> {
        self.0.checked_sub(rhs.0).map(Length)
    }

    /// Divides into `pieces` near-equal shares that add up to exactly `self`: each rounds down to 1/32", and the leftover goes back from the last piece (see `docs/decisions.md`, lengths are typed as napkin math).
    pub fn split(self, pieces: usize) -> impl Iterator<Item = Length> {
        let grid = i128::from(NM_PER_32ND);
        // Zero pieces map nothing, so this only keeps the division defined.
        let n = (pieces as i128).max(1);
        let total = i128::from(self.0);
        let (floor, rest) = (total.div_euclid(grid), total.rem_euclid(grid));
        let (share, leftover) = (floor.div_euclid(n), floor.rem_euclid(n));
        (0..pieces).map(move |i| {
            let i = i as i128;
            // `rest` goes on a piece with no extra 1/32", which keeps it within 1/32" of its share.
            let extra = if i >= n - leftover {
                grid
            } else if i == n - leftover - 1 {
                rest
            } else {
                0
            };
            Length((share * grid + extra) as i64)
        })
    }

    /// Decimal inches and millimetres, for seeing a value off the 1/32" grid: `34.5" = 876.3 mm`. Both round to the nearest millionth, which keeps millimetres exact.
    pub fn to_exact_string(self) -> String {
        format!(
            "{}\" = {} mm",
            self.decimal(NM_PER_INCH),
            self.to_mm_string()
        )
    }

    /// Editable text for [`Length::parse_coordinate`]: exact inch fractions down to 1/64",
    /// or decimal millimetres if the coordinate is off that grid.
    pub fn to_coordinate_string(self) -> String {
        let nm = self.0.unsigned_abs();
        if nm.is_multiple_of(NM_PER_64TH) {
            InchFraction {
                ticks: nm / NM_PER_64TH,
                per_inch: 64,
                negative: self.0 < 0,
            }
            .to_string()
        } else {
            format!("{} mm", self.to_mm_string())
        }
    }

    /// Exact decimal millimetres without a unit suffix.
    pub fn to_mm_string(self) -> String {
        self.decimal(NM_PER_MM)
    }

    fn decimal(self, nm_per_unit: i64) -> String {
        let per_unit = u128::from(nm_per_unit.unsigned_abs());
        let millionths = (u128::from(self.0.unsigned_abs()) * 1_000_000 + per_unit / 2) / per_unit;
        let (whole, fraction) = (millionths / 1_000_000, millionths % 1_000_000);
        let sign = if self.0 < 0 && millionths > 0 {
            "-"
        } else {
            ""
        };
        if fraction == 0 {
            return format!("{sign}{whole}");
        }
        let digits = format!("{fraction:06}");
        format!("{sign}{whole}.{}", digits.trim_end_matches('0'))
    }
}

fn f64_to_nm(nm: f64) -> Option<Length> {
    if !nm.is_finite() || nm.abs() > i64::MAX as f64 / 2.0 {
        return None;
    }
    Some(Length(nm.round() as i64))
}

impl Add for Length {
    type Output = Length;
    fn add(self, rhs: Length) -> Length {
        Length(self.0.saturating_add(rhs.0))
    }
}

impl Sub for Length {
    type Output = Length;
    fn sub(self, rhs: Length) -> Length {
        Length(self.0.saturating_sub(rhs.0))
    }
}

impl Neg for Length {
    type Output = Length;
    fn neg(self) -> Length {
        Length(self.0.saturating_neg())
    }
}

/// Inches and a reduced fraction, rounded to the nearest 1/32": `34 1/2"`, `3/4"`, `96"`.
impl fmt::Display for Length {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let nm = self.0.unsigned_abs();
        let (floor, rest) = (nm / NM_PER_32ND, nm % NM_PER_32ND);
        // A tie goes to the even 32nd, so a value exactly 1/64" from a whole inch reads as the whole inch.
        let thirty_seconds = match (2 * rest).cmp(&NM_PER_32ND) {
            Ordering::Greater => floor + 1,
            Ordering::Equal => floor + floor % 2,
            Ordering::Less => floor,
        };
        InchFraction {
            ticks: thirty_seconds,
            per_inch: 32,
            negative: self.0 < 0,
        }
        .fmt(f)
    }
}

struct InchFraction {
    ticks: u64,
    per_inch: u64,
    negative: bool,
}

impl fmt::Display for InchFraction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut denominator = self.per_inch;
        let (whole, mut numerator) = (self.ticks / denominator, self.ticks % denominator);
        while numerator > 0 && numerator.is_multiple_of(2) {
            numerator /= 2;
            denominator /= 2;
        }
        let sign = if self.negative && self.ticks > 0 {
            "-"
        } else {
            ""
        };
        match (whole, numerator) {
            (_, 0) => write!(f, "{sign}{whole}\""),
            (0, _) => write!(f, "{sign}{numerator}/{denominator}\""),
            _ => write!(f, "{sign}{whole} {numerator}/{denominator}\""),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inch_is_exactly_25_4_mm() {
        assert_eq!(
            Length::from_inches_f64(1.0),
            Some(Length::from_nm(25_400_000))
        );
    }

    #[test]
    fn rejects_non_finite() {
        assert_eq!(Length::from_mm_f64(f64::NAN), None);
        assert_eq!(Length::from_inches_f64(f64::INFINITY), None);
    }

    #[test]
    fn sums_are_exact() {
        let hundredth_inch = Length::from_nm(254_000);
        let total = (0..100).fold(Length::ZERO, |acc, _| acc + hundredth_inch);
        assert_eq!(total, Length::from_inches_f64(1.0).unwrap_or_default());
    }

    #[test]
    fn inch_fractions_down_to_a_64th_add_up_exactly() {
        let inches = |v| Length::from_inches_f64(v).unwrap_or_default();
        assert_eq!(inches(1.0 / 64.0), Length::from_nm(396_875));
        assert_eq!(
            inches(10.0625) + inches(10.0625) + inches(9.875),
            inches(30.0)
        );
    }

    fn inches(v: f64) -> Length {
        Length::from_inches_f64(v).unwrap_or_default()
    }

    #[test]
    fn shows_inches_and_a_fraction() {
        assert_eq!(inches(34.5).to_string(), "34 1/2\"");
        assert_eq!(inches(0.75).to_string(), "3/4\"");
        assert_eq!(inches(96.0).to_string(), "96\"");
    }

    #[test]
    fn reduces_fractions() {
        assert_eq!(inches(1.5).to_string(), "1 1/2\"");
        assert_eq!(inches(0.0625).to_string(), "1/16\"");
        assert_eq!(inches(3.0 + 11.0 / 32.0).to_string(), "3 11/32\"");
    }

    #[test]
    fn within_a_64th_of_a_whole_inch_reads_as_the_whole_inch() {
        assert_eq!(inches(23.99).to_string(), "24\"");
        assert_eq!(inches(23.0 + 63.0 / 64.0).to_string(), "24\"");
        assert_eq!(inches(24.0 + 1.0 / 64.0).to_string(), "24\"");
    }

    #[test]
    fn negative_lengths_show_a_sign_unless_they_round_to_zero() {
        assert_eq!((-inches(1.75)).to_string(), "-1 3/4\"");
        assert_eq!(Length::from_nm(-1).to_string(), "0\"");
        assert_eq!(Length::from_nm(-1).to_exact_string(), "0\" = -0.000001 mm");
        assert_eq!(Length::from_nm(i64::MIN).to_string(), "-363124883340 3/4\"");
    }

    #[test]
    fn exact_string_shows_decimal_inches_and_millimetres() {
        assert_eq!(inches(34.5).to_exact_string(), "34.5\" = 876.3 mm");
        assert_eq!(inches(23.99).to_exact_string(), "23.99\" = 609.346 mm");
        assert_eq!(
            inches(1.0 / 64.0).to_exact_string(),
            "0.015625\" = 0.396875 mm"
        );
        assert_eq!(
            Length::from_mm(900).unwrap_or_default().to_exact_string(),
            "35.433071\" = 900 mm"
        );
    }

    #[test]
    fn ten_inches_in_three_pieces_rounds_down_and_hands_the_leftover_back() {
        assert_eq!(
            inches(10.0).split(3).collect::<Vec<_>>(),
            [
                inches(3.0 + 5.0 / 16.0),
                inches(3.0 + 11.0 / 32.0),
                inches(3.0 + 11.0 / 32.0)
            ]
        );
    }

    #[test]
    fn what_is_under_a_32nd_goes_to_the_next_piece_back() {
        let sixty_fourth = inches(1.0 / 64.0);
        assert_eq!(
            (inches(10.0) + sixty_fourth).split(3).collect::<Vec<_>>(),
            [
                inches(3.0 + 5.0 / 16.0) + sixty_fourth,
                inches(3.0 + 11.0 / 32.0),
                inches(3.0 + 11.0 / 32.0)
            ]
        );
        assert_eq!(
            (inches(9.9375) + sixty_fourth).split(3).collect::<Vec<_>>(),
            [
                inches(3.0 + 5.0 / 16.0),
                inches(3.0 + 5.0 / 16.0),
                inches(3.0 + 5.0 / 16.0) + sixty_fourth
            ]
        );
    }

    /// Every whole 32nd up to 12", each also nudged off the grid by 1 nm, 1/64" and 1 nm short of the next 32nd, split into 1 to 12 pieces.
    fn splits() -> impl Iterator<Item = (Length, usize)> {
        let grid = inches(1.0 / 32.0).nm();
        (0..=12 * 32).flat_map(move |k| {
            [0, 1, grid / 2, grid - 1]
                .into_iter()
                .flat_map(move |off| (1..=12).map(move |n| (Length::from_nm(k * grid + off), n)))
        })
    }

    #[test]
    fn pieces_add_up_to_exactly_the_total() {
        for (total, n) in splits() {
            let sum = total.split(n).fold(Length::ZERO, |acc, piece| acc + piece);
            assert_eq!(sum, total, "{} in {n} pieces", total.to_exact_string());
        }
    }

    #[test]
    fn each_piece_is_within_a_32nd_of_its_exact_share() {
        let grid = i128::from(inches(1.0 / 32.0).nm());
        for (total, n) in splits() {
            for piece in total.split(n) {
                let off_by_n_times =
                    (i128::from(piece.nm()) * n as i128 - i128::from(total.nm())).abs();
                assert!(
                    off_by_n_times <= grid * n as i128,
                    "{} in {n} pieces gives {}",
                    total.to_exact_string(),
                    piece.to_exact_string()
                );
            }
        }
    }

    #[test]
    fn one_piece_is_the_total_and_zero_pieces_are_nothing() {
        let total = inches(30.5) + Length::from_nm(500_000);
        assert_eq!(total.split(1).collect::<Vec<_>>(), [total]);
        assert_eq!(total.split(0).collect::<Vec<_>>(), []);
    }

    #[test]
    fn extreme_totals_and_counts_split_without_overflow() {
        for total in [Length::from_nm(i64::MAX), Length::from_nm(i64::MIN)] {
            for n in 1..=3 {
                let sum = total.split(n).fold(Length::ZERO, |acc, piece| acc + piece);
                assert_eq!(sum, total, "{} in {n} pieces", total.to_exact_string());
            }
        }
        assert_eq!(inches(10.0).split(usize::MAX).next(), Some(Length::ZERO));
    }

    #[test]
    fn checked_ops_detect_overflow() {
        assert_eq!(
            Length::from_nm(i64::MAX).checked_add(Length::from_nm(1)),
            None
        );
        assert_eq!(Length::from_mm(i64::MAX), None);
    }
}
