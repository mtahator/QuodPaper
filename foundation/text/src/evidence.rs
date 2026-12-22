//! What a model was shown, numbered, and the checks of what it said against exactly that.
//!
//! The rule all model work follows (deterministic first): code gathers the evidence, the model
//! answers from it, code keeps only what the evidence bears out. Because [`Evidence`] holds only
//! what fitted its budget, a passage that was cut can never be cited.

use std::fmt::Write as _;

use crate::{head, numbers, quote, squash};

/// Numbered passages within a budget of bytes; `P` says where one comes from.
#[derive(Debug, Clone)]
pub struct Evidence<P> {
    budget: usize,
    data: String,
    items: Vec<Shown<P>>,
    left_out: usize,
}

/// One passage as it was shown.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown<P> {
    /// Where it comes from.
    pub place: P,
    /// Its text, as shown.
    pub text: String,
}

impl<P> Evidence<P> {
    /// No passages yet, and room for `budget` bytes.
    #[must_use]
    pub fn new(budget: usize) -> Self {
        Self {
            budget,
            data: String::new(),
            items: vec![],
            left_out: 0,
        }
    }

    /// Show a passage: `[n] (label) text`, at most `most` characters of the text. Returns whether
    /// it fitted; one that does not is left out whole, and later shorter ones may still fit.
    pub fn show(&mut self, place: P, label: &str, text: &str, most: usize) -> bool {
        let text = squash(head(text, most));
        let mut line = String::new();
        if !self.data.is_empty() {
            line.push_str("\n\n");
        }
        let _ = write!(line, "[{}] ", self.items.len() + 1);
        if !label.is_empty() {
            let _ = write!(line, "({label}) ");
        }
        line.push_str(&text);
        if text.is_empty() || self.data.len() + line.len() > self.budget {
            self.left_out += 1;
            return false;
        }
        self.data.push_str(&line);
        self.items.push(Shown { place, text });
        true
    }

    /// The text the model gets.
    #[must_use]
    pub fn data(&self) -> &str {
        &self.data
    }

    /// The passages shown, in order.
    #[must_use]
    pub fn items(&self) -> &[Shown<P>] {
        &self.items
    }

    /// How many did not fit.
    #[must_use]
    pub fn left_out(&self) -> usize {
        self.left_out
    }

    /// The passage with number `n` (from 1), if it was shown.
    #[must_use]
    pub fn get(&self, n: u64) -> Option<&Shown<P>> {
        let n = usize::try_from(n).ok()?;
        self.items.get(n.checked_sub(1)?)
    }

    /// The passage `n` when `quote` (at least `least` letters and digits) stands in it word for
    /// word.
    #[must_use]
    pub fn quoted(&self, n: u64, quote: &str, least: usize) -> Option<&Shown<P>> {
        self.get(n).filter(|s| quote::stands(&s.text, quote, least))
    }

    /// Numbers of `said` that stand in none of the passages shown.
    #[must_use]
    pub fn unknown_numbers(&self, said: &str) -> Vec<String> {
        let all: Vec<&str> = self.items.iter().map(|s| s.text.as_str()).collect();
        numbers::missing(said, &all.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_shown_can_be_cited() {
        let mut e = Evidence::new(60);
        assert!(e.show("a", "page 1", "The error is\n 0.31 K.", 100));
        assert!(!e.show("b", "page 2", &"long ".repeat(30), 1000));
        assert!(e.show("c", "", "It fell.", 100));
        assert_eq!(
            e.data(),
            "[1] (page 1) The error is 0.31 K.\n\n[2] It fell."
        );
        assert_eq!(e.left_out(), 1);
        assert_eq!(e.get(2).map(|s| s.place), Some("c"));
        assert!(e.get(0).is_none() && e.get(3).is_none());
        assert_eq!(
            e.quoted(1, "error is 0.31 K", 8).map(|s| s.place),
            Some("a")
        );
        assert!(e.quoted(2, "error is 0.31 K", 8).is_none());
        assert_eq!(e.unknown_numbers("0.310 K").len(), 0);
        assert_eq!(e.unknown_numbers("half of 0.62 K"), ["0.62"]);
    }
}
