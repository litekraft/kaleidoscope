//! Exact lengths stored as integer nanometres.
//!
//! Every metric length to the nanometre and every inch fraction down to 1/64" is a whole number of nanometres, so the lengths a shop types add up and compare exactly. Stored dimensions never use floats. Conversion to/from inches and millimetres happens at the edges (UI, I/O).

use std::fmt;
use std::ops::{Add, Neg, Sub};

use serde::{Deserialize, Serialize};

const NM_PER_MM: i64 = 1_000_000;
/// 1 inch = 25.4 mm exactly.
const NM_PER_INCH: i64 = 25_400_000;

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

impl fmt::Display for Length {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.3} mm", self.as_mm_f64())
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

    #[test]
    fn checked_ops_detect_overflow() {
        assert_eq!(
            Length::from_nm(i64::MAX).checked_add(Length::from_nm(1)),
            None
        );
        assert_eq!(Length::from_mm(i64::MAX), None);
    }
}
