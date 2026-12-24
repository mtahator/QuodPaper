//! The glossary of a paper (P1.M7.UND.2): its abbreviations, each with the words the paper itself
//! gives for it, and the terms it defines ("X is defined as …", "we define X as …"). Code only:
//! nothing is made up, and each entry keeps where it stands.

use std::sync::LazyLock;

use ep_text::abbreviations;
use regex::Regex;

/// What an entry is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An abbreviation and what it stands for.
    Abbreviation,
    /// A term the paper defines.
    Term,
}

/// One entry, at byte `at` of the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The abbreviation or term.
    pub term: String,
    /// What it stands for, or its definition.
    pub meaning: String,
    /// Which.
    pub kind: Kind,
    /// Where it is defined.
    pub at: usize,
}

/// Abbreviations defined in the text, each meaning at the first place that gives it.
#[must_use]
pub fn abbreviations_in(text: &str) -> Vec<Entry> {
    abbreviations::meanings(text)
        .into_iter()
        .map(|d| Entry {
            term: d.short,
            meaning: d.long,
            kind: Kind::Abbreviation,
            at: d.at,
        })
        .collect()
}

static WE_DEFINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bwe\s+(?:define|call|denote|term)\s+(?P<term>[^,.;:()]{2,60}?)\s+(?:as|by)\s+(?P<meaning>[^.;]{3,200})")
        .unwrap_or_else(|e| unreachable!("{e}"))
});

static IS_DEFINED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?P<term>[A-Za-z][\w\-]*(?:\s+[\w\-]+){0,5}?)\s+(?:is|are)\s+defined\s+as\s+(?P<meaning>[^.;]{3,200})")
        .unwrap_or_else(|e| unreachable!("{e}"))
});

/// Words that begin a sentence or a clause, not a term.
const NOT_TERMS: [&str; 14] = [
    "the", "a", "an", "this", "that", "here", "which", "it", "in", "and", "where", "then", "thus",
    "its",
];

fn term_of(raw: &str) -> Option<String> {
    // The term is the last words (at most four) before "is defined as", after the last article or
    // clause word: "In this work the swirl number" → "swirl number".
    let words: Vec<&str> = raw.split_whitespace().collect();
    let mut from = words.len();
    while from > 0
        && words.len() - from < 4
        && !NOT_TERMS.contains(&words[from - 1].to_lowercase().as_str())
    {
        from -= 1;
    }
    let term = words[from..].join(" ");
    (term.chars().count() >= 2).then_some(term)
}

/// Terms the text defines, the first place each is defined.
#[must_use]
pub fn terms_in(text: &str) -> Vec<Entry> {
    let mut out: Vec<Entry> = vec![];
    for re in [&*WE_DEFINE, &*IS_DEFINED] {
        for c in re.captures_iter(text) {
            let (Some(t), Some(m)) = (c.name("term"), c.name("meaning")) else {
                continue;
            };
            let Some(term) = term_of(t.as_str()) else {
                continue;
            };
            let meaning = ep_text::squash(m.as_str());
            if !out.iter().any(|e| e.term.eq_ignore_ascii_case(&term)) {
                out.push(Entry {
                    term,
                    meaning,
                    kind: Kind::Term,
                    at: t.start(),
                });
            }
        }
    }
    out.sort_by_key(|e| e.at);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abbreviations_stand_for_the_paper_s_own_words() {
        let t = "The precessing vortex core (PVC) is strong. Later the PVC fades. \
                 We use PIV (particle image velocimetry) and LES. PVCs were seen again (PVC).";
        let a = abbreviations_in(t);
        let got: Vec<(&str, &str)> = a
            .iter()
            .map(|e| (e.term.as_str(), e.meaning.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("PVC", "precessing vortex core"),
                ("PIV", "particle image velocimetry")
            ]
        );
        assert_eq!(a[0].at, t.find("PVC").unwrap_or(0));
    }

    #[test]
    fn defined_terms_keep_their_definition() {
        let t = "In this work the swirl number is defined as the ratio of axial fluxes. \
                 We define the burner state as the pair of flow and heat release. Here it is defined as nothing.";
        let got: Vec<(String, String)> = terms_in(t)
            .into_iter()
            .map(|e| (e.term, e.meaning))
            .collect();
        assert_eq!(
            got,
            [
                (
                    "swirl number".to_string(),
                    "the ratio of axial fluxes".to_string()
                ),
                (
                    "burner state".to_string(),
                    "the pair of flow and heat release".to_string()
                ),
            ]
        );
    }
}
