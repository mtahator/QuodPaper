//! How well a table fits a question: its label, and the question's words among its caption and the
//! names of its rows and columns.

use ep_text::tables::named as labels;

use crate::{telling, words};

/// A table less fitting than this is not read out.
pub const LEAST: f32 = 0.45;

/// 0–1: the share of the question's words found in the table's text; 2 more when the question
/// names the table. One word alone is no fit.
#[must_use]
pub fn fit(question: &str, number: Option<&str>, text: &str) -> f32 {
    let named = number.is_some_and(|n| labels(question).iter().any(|l| l == n));
    let asked = telling(question);
    let have = words(text);
    let met = asked.iter().filter(|w| have.contains(w)).count();
    #[allow(clippy::cast_precision_loss)] // a few words
    let share = if met < 2 {
        0.0
    } else {
        met as f32 / asked.len() as f32
    };
    share + if named { 2.0 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ERRORS: &str = "Table 2: Comparison of MAEs for room temperature (Tr) and hidden state (Tm) MLP,PhysReg MLP,PhysNet Tr,0.209,0.197,0.226";
    const TIMES: &str = "Table B.5: Training Time Required Neural Network Type,Time PhysReg MLP,3 minutes PhysNet,4 minutes";

    #[test]
    fn the_table_with_the_names_asked_for_fits_best() {
        let q = "How long does PhysNet need for training?";
        assert!(fit(q, Some("B.5"), TIMES) > fit(q, Some("2"), ERRORS));
        let q = "What is the MAE of PhysNet for the hidden state?";
        assert!(fit(q, Some("2"), ERRORS) >= LEAST);
        assert!(fit(q, Some("2"), ERRORS) > fit(q, Some("B.5"), TIMES));
    }

    #[test]
    fn a_table_named_in_the_question_comes_first() {
        let q = "What does Table 2 say about training time?";
        assert!(fit(q, Some("2"), ERRORS) > fit(q, Some("B.5"), TIMES));
    }

    #[test]
    fn a_question_on_something_else_fits_no_table() {
        let q = "Why do the authors guide the network with physics?";
        assert!(fit(q, Some("2"), ERRORS) < LEAST);
        assert!(fit("Who funded PhysNet?", Some("2"), ERRORS) < LEAST);
    }
}
