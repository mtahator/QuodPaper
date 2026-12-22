//! Method cards, section by section (design §6, §16.3, E4): the prompt for one section, the
//! quote check, and the reduce of partial cards. The model call is the facade's.

use std::collections::BTreeMap;

use ep_connections_contract::work::{CardField, CardLine};

/// The longest section text sent in one call (characters); longer ones are cut in windows.
pub const WINDOW: usize = 6000;

/// The fields, as the model writes them (what each means is said in the card prompt).
pub const FIELDS: [(CardField, &str); 10] = [
    (CardField::Problem, "problem"),
    (CardField::Input, "input"),
    (CardField::Output, "output"),
    (CardField::Objective, "objective"),
    (CardField::Core, "core"),
    (CardField::Equations, "equations"),
    (CardField::Assumptions, "assumptions"),
    (CardField::Steps, "steps"),
    (CardField::Names, "names"),
    (CardField::Uses, "uses"),
];

/// The user message: the section's title; its text goes in the data part.
#[must_use]
pub fn user(title: &str) -> String {
    format!("Fill the method card from the section \"{title}\" given as data. Answer JSON only.")
}

/// The JSON Schema of the answer.
pub const SCHEMA: &str = r#"{"type":"object","properties":{"lines":{"type":"array","items":{"type":"object","properties":{"field":{"type":"string","enum":["problem","input","output","objective","core","equations","assumptions","steps","names","uses"]},"value":{"type":"string"},"quote":{"type":"string"}},"required":["field","value","quote"]}}},"required":["lines"]}"#;

/// The field of a name the model wrote.
#[must_use]
pub fn field(name: &str) -> Option<CardField> {
    FIELDS.iter().find(|(_, n)| *n == name).map(|(f, _)| *f)
}

/// Is `quote` in `text` word for word (design §6 Check, [`ep_text::quote`])? A card's quote has
/// at least three words: fewer say too little to prove anything.
#[must_use]
pub fn found(text: &str, quote: &str) -> bool {
    let q = quote
        .trim()
        .trim_matches(|c| c == '"' || c == '…' || c == '.');
    q.split_whitespace().count() >= 3 && ep_text::quote::find(text, q).is_some()
}

/// The longest quote a card line keeps, in bytes (design §20.7).
pub const QUOTE_CHARS: usize = 300;

/// The lines of one section's answer that pass the check, and how many were dropped.
#[must_use]
pub fn check(lines: Vec<(String, String, String)>, section: &str) -> (Vec<CardLine>, usize) {
    let mut kept: BTreeMap<CardField, CardLine> = BTreeMap::new();
    let mut dropped = 0;
    for (name, value, quote) in lines {
        let Some(f) = field(&name) else {
            dropped += 1;
            continue;
        };
        // A quote of a page is no quote (design §20.7): at most about 30 words.
        if value.trim().is_empty() || quote.len() > QUOTE_CHARS || !found(section, &quote) {
            dropped += 1;
            continue;
        }
        kept.entry(f).or_insert(CardLine {
            field: f,
            value: value.trim().to_owned(),
            quote: quote.trim().to_owned(),
            alternatives: Vec::new(),
        });
    }
    (kept.into_values().collect(), dropped)
}

/// Partial cards into one (design §6 Reduce): a field keeps its first checked line; other
/// sections' values are its alternatives.
#[must_use]
pub fn reduce(parts: Vec<Vec<CardLine>>) -> Vec<CardLine> {
    let mut out: BTreeMap<CardField, CardLine> = BTreeMap::new();
    for part in parts {
        for l in part {
            match out.get_mut(&l.field) {
                Some(k) => {
                    if ep_text::fold(&k.value) != ep_text::fold(&l.value)
                        && !k.alternatives.contains(&l.value)
                    {
                        k.alternatives.push(l.value);
                    }
                }
                None => {
                    out.insert(l.field, l);
                }
            }
        }
    }
    out.into_values().collect()
}

/// A long section in overlapping windows of at most [`WINDOW`] characters (cut at sentence ends
/// where it can).
#[must_use]
pub fn windows(text: &str) -> Vec<&str> {
    if text.len() <= WINDOW {
        return vec![text];
    }
    let mut out = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let mut end = (start + WINDOW).min(text.len());
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        if end < text.len()
            && let Some(p) = text[start..end].rfind(". ")
            && p > WINDOW / 2
        {
            end = start + p + 1;
        }
        out.push(&text[start..end]);
        if end >= text.len() {
            break;
        }
        // Overlap by a tenth.
        let mut next = end.saturating_sub(WINDOW / 10).max(start + 1);
        while !text.is_char_boundary(next) {
            next += 1;
        }
        start = next;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(f: &str, v: &str, q: &str) -> (String, String, String) {
        (f.into(), v.into(), q.into())
    }

    const SECTION: &str = "The proper orthogonal decomposition finds the modes that hold the most \
        energy. It solves an eigen-\nvalue problem of the correlation matrix.";

    #[test]
    fn a_line_stays_only_when_its_quote_is_in_the_section() {
        let (kept, dropped) = check(
            vec![
                line(
                    "core",
                    "eigen-decomposition of a covariance",
                    "solves an eigenvalue problem of the correlation matrix",
                ),
                line(
                    "objective",
                    "most energy in few modes",
                    "finds the modes that hold the most energy",
                ),
                line("problem", "made up", "this sentence is not in the section"),
                line("colour", "no such field", "finds the modes that hold"),
                line("output", "modes", "modes"),
            ],
            SECTION,
        );
        assert_eq!(
            kept.iter().map(|l| l.field).collect::<Vec<_>>(),
            [CardField::Objective, CardField::Core]
        );
        assert_eq!(dropped, 3);
    }

    #[test]
    fn partial_cards_reduce_to_one_with_alternatives() {
        let a = check(
            vec![line(
                "core",
                "eigen-decomposition",
                "solves an eigenvalue problem",
            )],
            SECTION,
        )
        .0;
        let b = check(
            vec![line(
                "core",
                "singular value decomposition",
                "finds the modes that hold",
            )],
            SECTION,
        )
        .0;
        let c = check(
            vec![line(
                "core",
                "Eigen-decomposition",
                "solves an eigenvalue problem",
            )],
            SECTION,
        )
        .0;
        let r = reduce(vec![a, b, c]);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].value, "eigen-decomposition");
        assert_eq!(r[0].alternatives, ["singular value decomposition"]);
    }

    #[test]
    fn long_sections_come_in_overlapping_windows() {
        let s = "A sentence of the section. ".repeat(600);
        let w = windows(&s);
        assert!(w.len() >= 3);
        assert!(w.iter().all(|x| x.len() <= WINDOW));
        assert_eq!(windows("short").len(), 1);
    }

    #[test]
    fn what_print_does_to_a_quote_does_not_matter_but_a_short_one_proves_nothing() {
        let text = "It \u{fb01}nds the \u{201c}best\u{201d} modes of the \u{fb02}ow.";
        assert!(found(text, "finds the \"best\" modes of the flow"));
        assert!(!found(text, "the flow"));
        assert!(!found(text, "finds the worst modes"));
    }
}
