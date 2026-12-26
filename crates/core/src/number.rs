use std::fmt;

use serde::{Deserialize, Serialize, Serializer};

/// A number as wg-easy stores it. Its older releases accepted fractions, so
/// saved values are kept as they are until an administrator corrects them.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Deserialize)]
#[serde(transparent)]
pub struct Number(f64);

const LARGEST_EXACT_INTEGER: f64 = 9_007_199_254_740_991.0;

impl Number {
    pub fn get(self) -> f64 {
        self.0
    }

    pub fn is_zero(self) -> bool {
        self.0 == 0.0
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "the range is checked first"
    )]
    pub fn as_integer(self) -> Option<i64> {
        let is_exact = self.0.fract() == 0.0 && self.0.abs() <= LARGEST_EXACT_INTEGER;
        is_exact.then_some(self.0 as i64)
    }
}

impl From<f64> for Number {
    fn from(value: f64) -> Self {
        Self(value)
    }
}

impl From<u32> for Number {
    fn from(value: u32) -> Self {
        Self(value.into())
    }
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl Serialize for Number {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.as_integer() {
            Some(integer) => serializer.serialize_i64(integer),
            None => serializer.serialize_f64(self.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_numbers_are_written_without_a_fraction() {
        assert_eq!(Number::from(1420_u32).to_string(), "1420");
        assert_eq!(
            serde_json::to_string(&Number::from(1420_u32)).unwrap(),
            "1420"
        );
    }

    #[test]
    fn fractions_from_older_releases_survive() {
        assert_eq!(Number::from(1420.5).to_string(), "1420.5");
        assert_eq!(
            serde_json::to_string(&Number::from(1420.5)).unwrap(),
            "1420.5"
        );
        assert_eq!(Number::from(1420.5).as_integer(), None);
    }
}
