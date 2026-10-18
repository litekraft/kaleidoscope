//! Exact lengths stored as integer micrometres.
//!
//! Cut lists must add up exactly, so stored dimensions never use floats. Conversion to/from inches and millimetres happens at the edges (UI, I/O).

use std::fmt;
use std::ops::{Add, Neg, Sub};

use serde::{Deserialize, Serialize};

const UM_PER_MM: i64 = 1_000;
/// 1 inch = 25.4 mm exactly.
const UM_PER_INCH: i64 = 25_400;

/// Serialized as a plain integer number of micrometres.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Length(i64);

impl Length {
    pub const ZERO: Length = Length(0);

    pub const fn from_um(um: i64) -> Self {
        Length(um)
    }

    pub const fn um(self) -> i64 {
        self.0
    }

    /// Returns `None` on overflow.
    pub fn from_mm(mm: i64) -> Option<Self> {
        mm.checked_mul(UM_PER_MM).map(Length)
    }

    /// Rounds to the nearest micrometre. Returns `None` for non-finite or out-of-range input.
    pub fn from_mm_f64(mm: f64) -> Option<Self> {
        f64_to_um(mm * UM_PER_MM as f64)
    }

    /// Rounds to the nearest micrometre. Returns `None` for non-finite or out-of-range input.
    pub fn from_inches_f64(inches: f64) -> Option<Self> {
        f64_to_um(inches * UM_PER_INCH as f64)
    }

    pub fn as_mm_f64(self) -> f64 {
        self.0 as f64 / UM_PER_MM as f64
    }

    pub fn as_inches_f64(self) -> f64 {
        self.0 as f64 / UM_PER_INCH as f64
    }

    pub fn checked_add(self, rhs: Length) -> Option<Length> {
        self.0.checked_add(rhs.0).map(Length)
    }

    pub fn checked_sub(self, rhs: Length) -> Option<Length> {
        self.0.checked_sub(rhs.0).map(Length)
    }
}

fn f64_to_um(um: f64) -> Option<Length> {
    if !um.is_finite() || um.abs() > i64::MAX as f64 / 2.0 {
        return None;
    }
    Some(Length(um.round() as i64))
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
        assert_eq!(Length::from_inches_f64(1.0), Some(Length::from_um(25_400)));
    }

    #[test]
    fn rejects_non_finite() {
        assert_eq!(Length::from_mm_f64(f64::NAN), None);
        assert_eq!(Length::from_inches_f64(f64::INFINITY), None);
    }

    #[test]
    fn sums_are_exact() {
        let hundredth_inch = Length::from_um(254);
        let total = (0..100).fold(Length::ZERO, |acc, _| acc + hundredth_inch);
        assert_eq!(total, Length::from_inches_f64(1.0).unwrap_or_default());
    }

    #[test]
    fn checked_ops_detect_overflow() {
        assert_eq!(
            Length::from_um(i64::MAX).checked_add(Length::from_um(1)),
            None
        );
        assert_eq!(Length::from_mm(i64::MAX), None);
    }
}
