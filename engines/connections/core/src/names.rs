//! Method names and their keys (design §16.4), and the words of a text.

/// A name's key: lower case, accents out, dashes and hyphens as spaces, possessive `'s` out,
/// no leading "the", the last word in the singular. "The Boundary-Element Methods" →
/// "boundary element method".
#[must_use]
pub fn key(name: &str) -> String {
    key_of(words(name))
}

/// The key of a name's words.
fn key_of(mut words: Vec<String>) -> String {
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

/// A text as its words, every one in the singular, a space on each side: a name's own `spaced`
/// form stands in it exactly where the name stands, plural or not.
#[must_use]
pub fn spaced(text: &str) -> String {
    let w: Vec<String> = words(text).iter().map(|x| singular(x)).collect();
    format!(" {} ", w.join(" "))
}

// own copy: not `ep_text::fold`. Keys are also node ids kept on disk, and the words of a PDF
// need their own repairs (loose accents, lost ligatures, "A*").
/// The words of a text, lower case, accents out; dashes, hyphens, slashes and punctuation split
/// words; a possessive `'s` is dropped.
#[must_use]
pub fn words(text: &str) -> Vec<String> {
    let mut r = Reader::default();
    r.read(text);
    r.words()
}

/// Reads the words of a text (see [`words`]) part by part, so that a longer stretch of it goes on
/// from a shorter one. Only the last word read can still change: a star, an accent set apart or
/// more letters may follow it.
#[derive(Default)]
pub(crate) struct Reader {
    out: Vec<String>,
    cur: String,
}

impl Reader {
    /// Read on. A part must not end between an apostrophe and the letter after it.
    pub(crate) fn read(&mut self, part: &str) {
        let (out, cur) = (&mut self.out, &mut self.cur);
        let mut chars = part.chars().peekable();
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
            if is_loose_accent(c) {
                // "Schr¨odinger", "Schr\u{fffd}odinger": an accent the font set apart, or one it
                // could not map, is no word break; one after a space belongs to the word before it.
                if cur.is_empty()
                    && let Some(last) = out.pop()
                {
                    *cur = last;
                }
                continue;
            }
            if c == '*' && !cur.is_empty() {
                // "A*" is a name of its own ("astar"), not the article "a" (design §20.1).
                cur.push_str("star");
                continue;
            }
            if c.is_alphanumeric() {
                for l in plain(c).to_lowercase() {
                    cur.push(l);
                }
            } else if !cur.is_empty() {
                out.push(std::mem::take(cur));
            }
        }
    }

    /// The words of what was read.
    fn words(&self) -> Vec<String> {
        let last = Some(&self.cur).filter(|c| !c.is_empty());
        self.out
            .iter()
            .chain(last)
            .map(|w| {
                let whole = LOST.iter().find(|(cut, _)| cut == w);
                whole.map_or_else(|| w.clone(), |(_, whole)| (*whole).to_owned())
            })
            .collect()
    }

    /// The key of what was read (see [`key`]). Everything before its last word stands: a longer
    /// stretch of the text has a key that begins with it.
    pub(crate) fn key(&self) -> String {
        key_of(self.words())
    }
}

/// Words a PDF cut by losing its "fi" or "fl" ligature, made whole (design §20.4): "nite
/// element" is "finite element". Only pieces that are no English word of their own.
const LOST: &[(&str, &str)] = &[
    ("nite", "finite"),
    ("nitely", "finitely"),
    ("nal", "final"),
    ("nally", "finally"),
    ("eld", "field"),
    ("elds", "fields"),
    ("rst", "first"),
    ("gure", "figure"),
    ("gures", "figures"),
    ("xed", "fixed"),
    ("lter", "filter"),
    ("lters", "filters"),
    ("ltering", "filtering"),
    ("ltered", "filtered"),
    ("tting", "fitting"),
    ("uid", "fluid"),
    ("uids", "fluids"),
    ("ux", "flux"),
    ("uxes", "fluxes"),
    ("uctuation", "fluctuation"),
    ("uctuations", "fluctuations"),
];

/// An accent set apart from its letter, a combining mark, or a glyph the font could not map.
fn is_loose_accent(c: char) -> bool {
    matches!(
        c,
        '\u{a8}'
            | '\u{b4}'
            | '`'
            | '\u{2c6}'
            | '\u{2dc}'
            | '\u{b8}'
            | '\u{2c7}'
            | '\u{2d8}'
            | '\u{2da}'
            | '\u{fffd}'
    ) || ('\u{300}'..='\u{36f}').contains(&c)
}

/// Words of content of a name: singular, stop words and one- or two-letter words out.
#[must_use]
pub fn content(name: &str) -> std::collections::BTreeSet<String> {
    words(name)
        .into_iter()
        .filter(|w| w.chars().count() >= 3 && !is_stop(w))
        .map(|w| singular(&w))
        .collect()
}

/// Can a key stand as a name: not empty, and not only one- or two-letter pieces (`R_e` → "r e",
/// "m.m" → "m m", "E.L" → "e l").
#[must_use]
pub fn holds(name: &str) -> bool {
    let k = key(name);
    !k.is_empty() && k.split(' ').any(|w| w.chars().count() >= 3)
}

/// Is `name`, a redirect or alias of the page `title`, a name of the page's method (design
/// §20.1): a name of two words of content or more ("Gaussian process regression" of "Kriging"),
/// one that shares a word of content with the title, or the title's abbreviation (three letters
/// or more, the initials of its words). A single other word is no name: "Estimated" is none of
/// "Estimation", "Eigenimage" none of "Principal component analysis".
#[must_use]
pub fn names_page(name: &str, title: &str) -> bool {
    if !holds(name) {
        return false;
    }
    let short = name.trim();
    if short.chars().count() >= 3 && short.chars().all(|c| c.is_ascii_uppercase()) {
        // The title without what its brackets say ("Neural network (machine learning)").
        let plain = title.split('(').next().unwrap_or(title);
        let initials: String = words(plain)
            .iter()
            .filter(|w| !is_stop(w))
            .filter_map(|w| w.chars().next())
            .collect();
        return initials == short.to_lowercase();
    }
    // A name that shares a word with the page's title (or a stem: "Bayesian" and "Bayes") is
    // one of its names; one that shares none must be a name of three words or more ("Gaussian
    // process regression" for Kriging): two words alone are as often another thing
    // ("systematic error" is no bias of an estimator).
    let plain = title.split('(').next().unwrap_or(title);
    let own = content(name);
    let page = content(plain);
    let stem = |a: &str, b: &str| {
        let n = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
        n >= 4 && (n == a.chars().count() || n == b.chars().count())
    };
    own.len() >= 3
        || own
            .iter()
            .any(|w| page.iter().any(|t| w == t || stem(w, t)))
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
    fn a_symbol_is_kept_and_letters_cut_apart_are_no_name() {
        assert_eq!(key("A* algorithm"), "astar algorithm");
        assert_eq!(key("A* search algorithm"), "astar search algorithm");
        assert!(!holds("R_e"));
        assert!(!holds("m.m"));
        assert!(!holds("E.L"));
        assert!(holds("PCA"));
        assert!(holds("k-means clustering"));
    }

    #[test]
    fn a_redirect_names_a_page_only_by_its_words_or_its_initials() {
        assert!(!names_page("Estimated", "Estimation"));
        assert!(!names_page("Overestimate", "Estimation"));
        assert!(!names_page("Eigenimage", "Principal component analysis"));
        assert!(!names_page("R_e", "Galaxy effective radius"));
        assert!(names_page("Gaussian process regression", "Kriging"));
        assert!(names_page("Bayesian filtering", "Bayes filter"));
        assert!(names_page("Steepest descent", "Gradient descent"));
        assert!(names_page("PCA", "Principal component analysis"));
        assert!(names_page("FEM", "Finite element method"));
        assert!(names_page("Finite elements", "Finite element method"));
        assert!(!names_page("Systematic error", "Bias of an estimator"));
        assert!(names_page(
            "Neural nets",
            "Neural network (machine learning)"
        ));
        assert!(!names_page("SNN", "Neural network (machine learning)"));
        assert!(!names_page("MM", "Mathematical morphology"));
    }

    #[test]
    fn a_loose_accent_or_an_unmapped_glyph_does_not_cut_a_word() {
        assert_eq!(key("Schr\u{fffd}odinger equation"), "schrodinger equation");
        assert_eq!(key("Schr\u{a8}odinger equation"), "schrodinger equation");
        assert_eq!(key("Schr \u{a8}odinger equation"), "schrodinger equation");
        assert_eq!(key("Schro\u{308}dinger equation"), "schrodinger equation");
    }

    #[test]
    fn a_word_cut_by_a_lost_ligature_is_whole() {
        assert_eq!(key("nite element method"), "finite element method");
        assert_eq!(
            key("computational uid dynamics"),
            "computational fluid dynamic"
        );
        assert_eq!(words("the rst eld"), ["the", "first", "field"]);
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
