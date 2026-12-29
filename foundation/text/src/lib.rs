//! Text helpers every engine shares. Pure: no I/O, no state, so contracts and cores may use it.
//!
//! One rule for each question that several engines ask of a text:
//! where its sentences end ([`sentences`]), whether a quote stands in it ([`quote`]), which
//! numbers it names ([`numbers`]), when two spellings are the same ([`fold()`]; [`formulas`] for "CO₂"), which work an id
//! means ([`ids`]), which language it is in ([`language()`]), what a model was really shown ([`evidence`]), and whether what it says of a
//! table agrees with the cells ([`tables`]), whether a download is a PDF or a page that names one
//! ([`webpage`]), what signs broken on their way were ([`repaired()`]), and what a journal prints around a paper
//! that is not its text ([`statements`]).
//!
//! Positions are **byte** ranges, so `&text[range]` is always the text found.
#![deny(missing_docs)]

pub mod abbreviations;
pub mod cites;
pub mod evidence;
mod fold;
pub mod formulas;
pub mod ids;
mod language;
pub mod markdown;
pub mod meanings;
pub mod numbers;
pub mod pmc;
pub mod quote;
pub mod senses;
mod sentences;
mod signs;
pub mod statements;
pub mod tables;
pub mod webpage;
pub mod words;

pub use fold::fold;
pub use language::{Language, language};
pub use sentences::{sentence_at, sentences, sentences_whole};
pub use signs::repaired;

/// Collapse runs of white space.
#[must_use]
pub fn squash(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for w in s.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    out
}

/// At most the first `n` characters.
#[must_use]
pub fn head(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}

/// At most the last `n` characters.
#[must_use]
pub fn tail(s: &str, n: usize) -> &str {
    match n.checked_sub(1) {
        None => "",
        Some(k) => s.char_indices().rev().nth(k).map_or(s, |(i, _)| &s[i..]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn head_and_tail_count_characters() {
        assert_eq!((head("aéb", 2), tail("aéb", 2)), ("aé", "éb"));
        assert_eq!((head("ab", 9), tail("ab", 9)), ("ab", "ab"));
        assert_eq!((head("ab", 0), tail("ab", 0)), ("", ""));
        assert_eq!(squash("  a\n\tb  c "), "a b c");
        assert_eq!(squash(" \n"), "");
    }
}
