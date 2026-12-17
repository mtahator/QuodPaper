//! Method names and their keys (design §16.4), and the words of a text.

/// A name's key: lower case, accents out, dashes and hyphens as spaces, possessive `'s` out,
/// no leading "the", the last word in the singular. "The Boundary-Element Methods" →
/// "boundary element method".
#[must_use]
pub fn key(name: &str) -> String {
    let mut words = words(name);
    if words
        .first()
        .is_some_and(|w| w == "the" || w == "a" || w == "an")
    {
        words.remove(0);
    }
    if let Some(last) = words.last_mut() {
        *last = singular(last);
    }
    words.join(" ")
}

/// The words of a text, lower case, accents out; dashes, hyphens, slashes and punctuation split
/// words; a possessive `'s` is dropped.
#[must_use]
pub fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\'' || c == '’' {
            // "Laplace's" → "laplace"; "Burgers'" → "burgers".
            if chars.peek().is_some_and(|n| *n == 's' || *n == 'S') {
                chars.next();
                if chars.peek().is_some_and(|n| n.is_alphanumeric()) {
                    cur.push('s');
                }
            }
            continue;
        }
        if c == '\u{ad}' {
            // A soft hyphen joins the parts of one word.
            continue;
        }
        if c.is_alphanumeric() {
            for l in plain(c).to_lowercase() {
                cur.push(l);
            }
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// A letter without its accent (the common Latin ones).
#[allow(clippy::match_same_arms)] // one arm per letter reads as the table it is
fn plain(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
        'Á' | 'À' | 'Â' | 'Ä' | 'Ã' | 'Å' => 'A',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'É' | 'È' | 'Ê' | 'Ë' => 'E',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' => 'o',
        'Ó' | 'Ò' | 'Ô' | 'Ö' | 'Õ' | 'Ø' => 'O',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
        'ç' => 'c',
        'ñ' => 'n',
        'ł' => 'l',
        'š' => 's',
        'ž' => 'z',
        'č' => 'c',
        'ř' => 'r',
        _ => c,
    }
}

/// A word in the singular ("methods" → "method", "analyses" → "analysis", "families" →
/// "family"); words that end in `ss`, `us` or `is` stay.
#[must_use]
pub fn singular(w: &str) -> String {
    let n = w.chars().count();
    if n <= 3 {
        return w.to_owned();
    }
    if let Some(s) = w.strip_suffix("yses") {
        return format!("{s}ysis");
    }
    if let Some(s) = w.strip_suffix("ies") {
        return format!("{s}y");
    }
    if let Some(s) = w.strip_suffix("sses") {
        return format!("{s}ss");
    }
    if let Some(s) = w.strip_suffix("ches").or_else(|| w.strip_suffix("shes")) {
        return format!("{s}{}", &w[s.len()..s.len() + 2]);
    }
    if w.ends_with("ss") || w.ends_with("us") || w.ends_with("is") {
        return w.to_owned();
    }
    match w.strip_suffix('s') {
        Some(s) => s.to_owned(),
        None => w.to_owned(),
    }
}

/// Words that carry no meaning of their own (for terms and name shapes).
pub const STOP: &[&str] = &[
    "a",
    "about",
    "above",
    "after",
    "again",
    "against",
    "all",
    "also",
    "am",
    "an",
    "and",
    "any",
    "are",
    "as",
    "at",
    "be",
    "because",
    "been",
    "before",
    "being",
    "below",
    "between",
    "both",
    "but",
    "by",
    "can",
    "could",
    "did",
    "do",
    "does",
    "doing",
    "down",
    "during",
    "each",
    "eq",
    "eqs",
    "et",
    "al",
    "etc",
    "fig",
    "figs",
    "few",
    "for",
    "from",
    "further",
    "had",
    "has",
    "have",
    "having",
    "he",
    "her",
    "here",
    "hers",
    "him",
    "his",
    "how",
    "i",
    "if",
    "in",
    "into",
    "is",
    "it",
    "its",
    "itself",
    "may",
    "me",
    "might",
    "more",
    "most",
    "much",
    "must",
    "my",
    "no",
    "nor",
    "not",
    "now",
    "of",
    "off",
    "on",
    "once",
    "one",
    "only",
    "or",
    "other",
    "our",
    "ours",
    "out",
    "over",
    "own",
    "same",
    "shall",
    "she",
    "should",
    "so",
    "some",
    "such",
    "than",
    "that",
    "the",
    "their",
    "theirs",
    "them",
    "then",
    "there",
    "these",
    "they",
    "this",
    "those",
    "through",
    "to",
    "too",
    "two",
    "under",
    "until",
    "up",
    "upon",
    "us",
    "use",
    "used",
    "uses",
    "using",
    "very",
    "via",
    "was",
    "we",
    "were",
    "what",
    "when",
    "where",
    "which",
    "while",
    "who",
    "whom",
    "why",
    "will",
    "with",
    "within",
    "without",
    "would",
    "you",
    "your",
    "yours",
    "thus",
    "hence",
    "however",
    "therefore",
    "where",
    "whereas",
    "since",
    "let",
    "given",
    "show",
    "shown",
    "shows",
    "see",
    "section",
    "table",
    "figure",
    "paper",
    "work",
    "study",
    "results",
    "result",
    "based",
    "first",
    "second",
    "three",
    "new",
    "well",
    "different",
    "number",
    "case",
    "cases",
    "e",
    "g",
    "ie",
    "eg",
    "respectively",
    "obtained",
    "proposed",
    "present",
    "presented",
    "approach",
];

/// Is `w` (lower case) a stop word?
#[must_use]
pub fn is_stop(w: &str) -> bool {
    STOP.contains(&w)
}

/// Similarity of two titles: shared words over the larger set (0–1), stop words out.
#[must_use]
#[allow(clippy::many_single_char_names)] // a and b are the two titles
pub fn title_similarity(a: &str, b: &str) -> f64 {
    use std::collections::BTreeSet;
    let set = |s: &str| -> BTreeSet<String> {
        words(s)
            .into_iter()
            .filter(|w| !is_stop(w))
            .map(|w| singular(&w))
            .collect()
    };
    let (x, y) = (set(a), set(b));
    let larger = x.len().max(y.len());
    if larger == 0 {
        return 0.0;
    }
    #[allow(clippy::cast_precision_loss)] // word counts
    let s = x.intersection(&y).count() as f64 / larger as f64;
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_ignore_case_hyphens_plurals_and_the() {
        assert_eq!(
            key("The Boundary-Element Methods"),
            "boundary element method"
        );
        assert_eq!(key("boundary element method"), "boundary element method");
        assert_eq!(key("Laplace's equation"), "laplace equation");
        assert_eq!(key("Karhunen–Loève expansion"), "karhunen loeve expansion");
        assert_eq!(
            key("principal component analyses"),
            "principal component analysis"
        );
        assert_eq!(key("Gaussian processes"), "gaussian process");
        assert_eq!(key("kinetic methods"), "kinetic method");
        assert_eq!(key("Navier-Stokes equations"), "navier stokes equation");
    }

    #[test]
    fn titles_are_alike_by_their_words() {
        assert!(
            title_similarity(
                "A tutorial on principal component analysis",
                "A Tutorial on Principal Component Analysis."
            ) > 0.99
        );
        assert!(title_similarity("Kalman filtering", "Deep residual learning") < 0.01);
    }
}
