//! Which language a text is in, by its letters and the letters that follow each other. No model and
//! no network: about 70 languages (`whatlang`).
//!
//! Two questions are kept apart. Whether a text is English can be told of nearly every sentence.
//! Which other language it is, is harder where two are close (Dutch and Afrikaans, Danish and
//! Norwegian), so a name may be a guess where "not English" is certain.
//!
//! A text of a paper is not plain prose: names of people and places, short names in capitals,
//! numbers and formulas say nothing of its language and are left out.

use whatlang::{Detector, Lang, Script};

/// The language of a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Language {
    /// Its name in English (`French`): the likeliest.
    pub name: &'static str,
    /// The name is more than a guess.
    pub sure: bool,
    /// Whether it is English; `None` when the text is not enough to tell.
    pub english: Option<bool>,
}

/// Small words that make a sentence English. Words that are as usual in a language near it are left
/// out ("is", "was", "in", "for", "we").
const SMALL: &[&str] = &[
    "the", "of", "and", "are", "were", "that", "with", "from", "by", "which", "this", "these",
    "to", "be", "been", "has", "our", "their", "than", "when", "where", "between", "used", "using",
];

// How far a text has to lean, from -1 (the other language) to 1 (English). Measured with
// `tests/data/languages.tsv`: no other language is above -0.68, and English below 0.1 is a
// heading or a list of nouns.
const ENGLISH: f64 = 0.1;
const OTHER: f64 = -0.6;
/// Fewer words than this do not prove another language ("Dropout regularises deep networks"), unless
/// they are written with letters English does not have.
const ENOUGH: usize = 5;
const ENOUGH_MARKED: usize = 3;
/// From here on the name of the language is taken for certain.
const NAMED: f64 = 0.25;

/// The words that tell the language: no numbers, no short names in capitals, no single letters, and
/// without the capitalised words (names, most often) when enough others are left.
fn telling(text: &str) -> Vec<&str> {
    let words: Vec<&str> = text
        .split(|c: char| !(c.is_alphabetic() || matches!(c, '\'' | '’' | '\u{ad}' | '\u{200c}')))
        .filter(|w| w.chars().filter(|c| c.is_alphabetic()).nth(1).is_some())
        .filter(|w| !w.chars().all(char::is_uppercase))
        .collect();
    let small: Vec<&str> = words
        .iter()
        .copied()
        .filter(|w| !w.starts_with(char::is_uppercase))
        .collect();
    if small.len() >= 4 { small } else { words }
}

/// The language of a text; `None` when there are no words in it.
#[must_use]
pub fn language(text: &str) -> Option<Language> {
    let words = telling(text);
    let said = if words.is_empty() {
        text.to_owned()
    } else {
        words.join(" ")
    };
    let found = whatlang::detect(&said)?;
    let named = found.confidence() >= NAMED;
    if found.script() != Script::Latin {
        // Another alphabet; but one sign ("α", "Ω") is no text.
        let letters = said.chars().filter(|c| c.is_alphabetic()).count();
        return (letters > 1).then(|| Language {
            name: name(found.lang()),
            sure: named,
            english: Some(false),
        });
    }
    if words.is_empty() {
        return None;
    }
    let small = words
        .iter()
        .filter(|w| SMALL.contains(&w.to_lowercase().as_str()))
        .count();
    let lean = lean(&said, found.lang());
    let english = if (small >= 2 && small * 6 >= words.len()) || lean >= ENGLISH {
        Some(true)
    } else if lean <= OTHER && enough(text, &said) {
        Some(false)
    } else {
        None
    };
    Some(match english {
        Some(true) => Language {
            name: name(Lang::Eng),
            sure: true,
            english,
        },
        _ => Language {
            name: name(found.lang()),
            sure: named && english.is_some(),
            english,
        },
    })
}

/// Whether there are words enough to say that a text is not English.
fn enough(text: &str, telling: &str) -> bool {
    let words = text
        .split_whitespace()
        .filter(|w| w.chars().filter(|c| c.is_alphabetic()).nth(1).is_some())
        .count();
    let marked = telling.chars().any(|c| c.is_alphabetic() && !c.is_ascii());
    words >= if marked { ENOUGH_MARKED } else { ENOUGH }
}

/// Whether a text in Latin letters is rather English (up to 1) or the language likeliest beside it
/// (down to -1).
fn lean(text: &str, likeliest: Lang) -> f64 {
    let between = |langs: Vec<Lang>| Detector::with_allowlist(langs).detect(text);
    let beside = if likeliest == Lang::Eng {
        between(
            Lang::all()
                .iter()
                .copied()
                .filter(|l| *l != Lang::Eng)
                .collect(),
        )
        .map(|i| i.lang())
    } else {
        Some(likeliest)
    };
    beside
        .and_then(|other| between(vec![other, Lang::Eng]))
        .map_or(0.0, |i| {
            if i.lang() == Lang::Eng {
                i.confidence()
            } else {
                -i.confidence()
            }
        })
}

fn name(l: Lang) -> &'static str {
    match l {
        Lang::Cmn => "Chinese",
        Lang::Nob => "Norwegian",
        l => l.eng_name(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// Sentences of papers in 37 languages: `language<TAB>text`; `?` has no language.
    const SET: &str = include_str!("../tests/data/languages.tsv");

    fn set() -> impl Iterator<Item = (&'static str, &'static str)> {
        SET.lines().filter_map(|l| l.split_once('\t'))
    }

    #[test]
    fn english_is_told_from_every_other_language() {
        let (mut wrong, mut unsure, mut all) = (vec![], vec![], 0);
        for (want, text) in set().filter(|(w, _)| *w != "?") {
            all += 1;
            match language(text).and_then(|l| l.english) {
                None => unsure.push(text),
                Some(e) if e != (want == "English") => wrong.push(text),
                Some(_) => {}
            }
        }
        assert!(all >= 100, "{all}");
        assert!(wrong.is_empty(), "{wrong:#?}");
        // Headings and lists of a few nouns.
        assert!(unsure.len() * 100 <= all * 10, "{unsure:#?}");
    }

    #[test]
    fn a_name_that_is_sure_is_the_right_one() {
        let mut wrong = vec![];
        for (want, text) in set() {
            let l = language(text);
            if l.is_some_and(|l| l.sure && l.name != want) {
                wrong.push(format!("{want}: {l:?} {text}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn what_has_no_words_has_no_language() {
        for text in [
            "",
            "3.5 ± 0.2",
            "E = mc²",
            "PINN",
            "García-Martínez",
            "x",
            "α",
        ] {
            let l = language(text);
            assert!(l.is_none_or(|l| l.english.is_none()), "{text}: {l:?}");
        }
    }
}
