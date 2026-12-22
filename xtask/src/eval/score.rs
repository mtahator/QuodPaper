//! What a measure of "found against expected" is worth, with one rule for empty sets.
//!
//! **A ratio over an empty set is 0 when the other set is not empty, and has no value (n/a) when
//! both are.** Nothing expected and nothing found is therefore *not measured*, never perfect;
//! something expected and nothing found is 0, and so is something found where nothing was expected.

use serde::{Deserialize, Serialize};

/// Counts of one measure.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Score {
    /// What was found that the golden set confirms.
    pub hits: usize,
    /// What was found.
    pub found: usize,
    /// What the golden set expects.
    #[serde(alias = "labelled")]
    pub expected: usize,
}

/// `n / d` (counts here are far below 2^52, so the conversion is exact).
#[allow(clippy::cast_precision_loss)]
pub fn share(n: usize, d: usize) -> f64 {
    n as f64 / d as f64
}

impl Score {
    /// The share of what was found that is right.
    pub fn precision(self) -> Option<f64> {
        self.ratio(self.found)
    }

    /// The share of what is expected that was found.
    pub fn recall(self) -> Option<f64> {
        self.ratio(self.expected)
    }

    /// The harmonic mean of the two.
    pub fn f1(self) -> Option<f64> {
        (self.found + self.expected > 0).then(|| share(2 * self.hits, self.found + self.expected))
    }

    fn ratio(self, of: usize) -> Option<f64> {
        if of > 0 {
            Some(share(self.hits, of))
        } else {
            (self.found + self.expected > 0).then_some(0.0)
        }
    }
}

/// A ratio as a percentage, or `n/a`.
pub fn percent(v: Option<f64>) -> String {
    v.map_or_else(|| "  n/a ".into(), |v| format!("{:>5.1}%", 100.0 * v))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(hits: usize, found: usize, expected: usize) -> [Option<f64>; 3] {
        let s = Score {
            hits,
            found,
            expected,
        };
        [s.precision(), s.recall(), s.f1()]
    }

    #[test]
    fn nothing_expected_and_nothing_found_is_not_a_perfect_score() {
        assert_eq!(all(0, 0, 0), [None; 3]);
        assert_eq!(all(0, 0, 3), [Some(0.0); 3], "nothing found");
        assert_eq!(all(0, 3, 0), [Some(0.0); 3], "nothing expected");
        assert_eq!(all(2, 4, 2), [Some(0.5), Some(1.0), Some(2.0 / 3.0)]);
    }
}
