//! What a question names, and where a paper names it: the whole text is looked at, not only the
//! passages a search ranks first.

use std::collections::{HashMap, HashSet};

use ep_text::abbreviations::{definable, key};

use crate::{content, stem};

/// A thing a question asks about by name ("Py-GC/MS", "Monte Carlo"), in every way of writing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    /// As the question or the paper writes it.
    pub ways: Vec<String>,
}

/// Fewest letters of a written-out form that a question is looked through for.
const LONG: usize = 6;

/// A word without the marks around it.
fn bare(w: &str) -> &str {
    w.trim_matches(|c: char| !c.is_alphanumeric())
}

/// Written like a name wherever it stands: "CFD", "`ResNet`", "H2", "Py-GC/MS".
fn marked(w: &str) -> bool {
    let capitals = w.chars().filter(|c| c.is_uppercase()).count();
    w.chars().count() >= 2
        && w.chars().any(char::is_alphabetic)
        && (capitals >= 2 || (capitals == 1 && definable(w).is_some()))
}

/// The things a question names. `known`: the paper's abbreviations with what they stand for. A
/// question in plain words names nothing: no quote must repeat its words.
#[must_use]
pub fn names(question: &str, known: &[(String, String)]) -> Vec<Name> {
    let words: Vec<&str> = question.split_whitespace().collect();
    let capital = |w: &str| w.starts_with(char::is_uppercase);
    // "What Data Were Used?" is a heading, and its capitals say nothing.
    let telling = words.iter().skip(1).filter(|w| w.len() > 3);
    let heading = telling.clone().count() >= 2 && telling.clone().all(|w| capital(bare(w)));
    let mut found: Vec<String> = vec![];
    let mut run: Vec<&str> = vec![];
    for (at, w) in words.iter().enumerate() {
        let one = bare(w);
        let named = marked(one) || (!heading && at > 0 && capital(one) && one.chars().count() > 2);
        if named {
            run.push(one);
        }
        // A mark after a word ends the name it closes ("CFD, FEM").
        let ends = w.ends_with([',', ';', ':', '?', '.', ')']);
        if (!named || ends) && !run.is_empty() {
            found.push(run.join(" "));
            run.clear();
        }
    }
    if !run.is_empty() {
        found.push(run.join(" "));
    }
    let quoted = question
        .split(['"', '“', '”'])
        .skip(1)
        .step_by(2)
        .map(str::trim)
        .filter(|q| q.chars().count() > 2);
    found.extend(quoted.map(str::to_owned));
    for (short, long) in known {
        if long.chars().count() >= LONG && says(question, long) {
            found.push(long.clone());
        } else if marked(short) && says(question, short) && !found.iter().any(|f| says(f, short)) {
            found.push(short.clone());
        }
    }
    let mut out: Vec<Name> = vec![];
    for f in found {
        let mut ways = vec![f.clone()];
        for (short, long) in known {
            if key(short) == key(&f) {
                ways.push(long.clone());
            } else if says(&f, long) && says(long, &f) {
                ways.push(short.clone());
            }
        }
        if !out.iter().any(|n| n.ways.iter().any(|w| ways.contains(w))) {
            out.push(Name { ways });
        }
    }
    out
}

/// The words of a text for comparing names: those of up to four letters keep their capitals, so
/// that "CAT" is no "cat".
fn parts(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| {
            if w.chars().filter(|c| c.is_uppercase()).count() >= 2 {
                key(w)
            } else {
                stem(w)
            }
        })
        .collect()
}

/// Whether a text names this, word by word, whatever stands between the words.
fn says(text: &str, name: &str) -> bool {
    let (t, n) = (parts(text), parts(name));
    !n.is_empty()
        && (t.windows(n.len()).any(|w| w == n)
            // "PyGC-MS" and "Py-GC/MS".
            || (n.len() > 1 && marked(name) && !name.contains(' ') && {
                let whole = key(&n.concat());
                (1..=n.len() + 1).any(|k| t.windows(k).any(|w| key(&w.concat()) == whole))
            }))
}

impl Name {
    /// Whether a text names it, in any of its ways.
    #[must_use]
    pub fn in_text(&self, text: &str) -> bool {
        self.ways.iter().any(|w| says(text, w))
    }
}

/// How many of the names stand in a text.
#[must_use]
pub fn named(names: &[Name], text: &str) -> usize {
    names.iter().filter(|n| n.in_text(text)).count()
}

/// The first sentence that names one of them.
#[must_use]
pub fn sentence<'a>(names: &[Name], text: &'a str) -> Option<&'a str> {
    ep_text::sentences(text)
        .into_iter()
        .map(|r| &text[r])
        .find(|s| named(names, s) > 0)
}

/// The sentence that names one of them where the quote stands: its own, the one before or the one
/// after. Farther away it may be about something else.
#[must_use]
pub fn beside<'a>(names: &[Name], text: &'a str, quote: &str) -> Option<&'a str> {
    let at = ep_text::quote::find(text, quote)?;
    let all = ep_text::sentences(text);
    let first = all.iter().position(|s| s.end > at.start)?;
    let last = all.iter().rposition(|s| s.start < at.end)?;
    all.get(first.saturating_sub(1)..=(last + 1).min(all.len() - 1))?
        .iter()
        .map(|r| &text[r.clone()])
        .find(|s| named(names, s) > 0)
}

/// A word that more than this share of the passages hold leads nowhere.
const COMMON: f64 = 0.15;
/// The share of the question's telling words a passage holds that may answer it.
const HOLDS: f64 = 0.75;

/// The passages of a paper that may answer a question, by the words alone and the best first: those
/// that name what it names, then those that hold nearly all its telling words.
#[must_use]
#[allow(clippy::cast_precision_loss)] // passages of a paper
pub fn places(question: &str, names: &[Name], texts: &[&str]) -> Vec<usize> {
    let mut asked: Vec<String> = content(question).collect();
    asked.sort_unstable();
    asked.dedup();
    let held: Vec<HashSet<String>> = texts.iter().map(|t| content(t).collect()).collect();
    let all = texts.len() as f64;
    let weights: HashMap<&str, f64> = asked
        .iter()
        .filter_map(|w| {
            let df = held.iter().filter(|h| h.contains(w)).count() as f64;
            // Of a few passages a word may be in several and still be telling.
            (df > 0.0 && (df <= 2.0 || df <= all * COMMON))
                .then(|| (w.as_str(), (1.0 + all / df).ln()))
        })
        .collect();
    let total: f64 = weights.values().sum();
    let mut out: Vec<(usize, f64, usize)> = vec![];
    for (at, (text, has)) in texts.iter().zip(&held).enumerate() {
        let of_names = named(names, text);
        let met = weights.iter().filter(|(w, _)| has.contains(**w));
        let (count, weight) = met.fold((0, 0.0), |(n, s), (_, w)| (n + 1, s + w));
        if of_names > 0 || (count >= 2 && weight >= total * HOLDS) {
            out.push((of_names, weight, at));
        }
    }
    out.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.total_cmp(&a.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    out.into_iter().map(|x| x.2).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(of: &[(&str, &str)]) -> Vec<(String, String)> {
        of.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect()
    }

    fn first(question: &str, of: &[(&str, &str)]) -> Vec<String> {
        names(question, &known(of))
            .into_iter()
            .map(|n| n.ways[0].clone())
            .collect()
    }

    #[test]
    fn a_question_names_what_it_writes_as_a_name() {
        assert_eq!(
            first("Did the study use Py-GC/MS to measure samples?", &[]),
            ["Py-GC/MS"]
        );
        assert_eq!(
            first("Is a Monte Carlo method or MCMC used?", &[]),
            ["Monte Carlo", "MCMC"]
        );
        assert_eq!(
            first("Which part does \"slow release\" play?", &[]),
            ["slow release"]
        );
        // The paper gives the words an abbreviation, so they are a name.
        let ftir = [("FTIR", "Fourier-transform infrared spectroscopy")];
        let n = names(
            "Was fourier transform infrared spectroscopy used?",
            &known(&ftir),
        );
        assert!(n[0].in_text("Spectra were taken by FTIR."), "{n:?}");
        let n = names("Was FTIR used?", &known(&ftir));
        assert!(n[0].in_text("Fourier transform infrared spectroscopy was used."));
    }

    #[test]
    fn plain_questions_and_headings_name_nothing() {
        for q in [
            "How was contamination controlled?",
            "What is the largest number of samples?",
            "What Data Were Collected Here?",
            "Which datasets does this paper use?",
        ] {
            assert_eq!(names(q, &[]), [], "{q}");
        }
    }

    #[test]
    fn a_name_is_found_however_it_is_joined_and_never_inside_a_word() {
        let of = |s: &str| Name {
            ways: vec![s.into()],
        };
        for t in ["by Py–GC–MS here", "(PyGC-MS)", "the Py-GC/MS-based count"] {
            assert!(of("Py-GC/MS").in_text(t), "{t}");
        }
        assert!(!of("Py-GC/MS").in_text("GC and MS were not used in Py"));
        assert!(of("CFD").in_text("CFD-based and CFDs"));
        assert!(!of("CAT").in_text("the cat and its category"));
        assert!(of("Kalman filter").in_text("two Kalman filters"));
    }

    #[test]
    fn a_passage_that_names_it_once_is_found_wherever_it_stands() {
        let mut texts = vec!["The flow around the body was studied with care."; 60];
        texts[47] = "Residual polymer was once compared by XRD in earlier work.";
        let n = names("Is XRD used?", &[]);
        assert_eq!(places("Is XRD used?", &n, &texts), [47]);
        assert_eq!(sentence(&n, texts[47]), Some(texts[47]));
        // Plain words: the passage that holds them together, not each that holds one.
        texts[12] = "Contamination of rivers is a known problem.";
        texts[31] = "Contamination was controlled with procedural blanks in every batch.";
        let q = "How was contamination controlled?";
        assert_eq!(places(q, &names(q, &[]), &texts), [31]);
        assert_eq!(places("Which funding was received?", &[], &texts).len(), 0);
    }
}
