//! Whether a quote stands in a text word for word, and where.
//!
//! What a PDF does to a text does not matter: ligatures, white space, words broken at a line end,
//! soft hyphens, the shape of quotes and dashes, capitals. What changes the meaning does: letters,
//! digits, the point inside a number, a minus sign, and signs such as `<`, `±` or `%`.

use std::ops::Range;

use unicode_normalization::UnicodeNormalization;

/// The kept characters of a text and the bytes each came from.
struct Kept {
    chars: Vec<char>,
    from: Vec<Range<usize>>,
}

/// Signs that change what a text says.
fn means(c: char) -> bool {
    matches!(
        c,
        '<' | '>'
            | '='
            | '≤'
            | '≥'
            | '≠'
            | '≈'
            | '±'
            | '∓'
            | '+'
            | '%'
            | '‰'
            | '×'
            | '÷'
            | '∼'
            | '~'
    )
}

fn is_dash(c: char) -> bool {
    matches!(c, '-' | '\u{2010}'..='\u{2015}' | '\u{2212}')
}

impl Kept {
    fn new(text: &str) -> Self {
        let mut out = Self {
            chars: vec![],
            from: vec![],
        };
        let mut before: Option<char> = None;
        let mut it = text.char_indices().peekable();
        while let Some((i, c)) = it.next() {
            let at = i..i + c.len_utf8();
            let next = it.peek().map(|(_, n)| *n);
            let digit_next = next.is_some_and(|n| n.is_ascii_digit());
            let digit_before = before.is_some_and(|b| b.is_ascii_digit());
            if is_dash(c) {
                // A minus: before a digit, and not between two words or numbers ("2-3", "E-5").
                if digit_next && !before.is_some_and(char::is_alphanumeric) {
                    out.push('-', &at);
                }
            } else if matches!(c, '.' | ',') {
                if digit_next && digit_before {
                    out.push(c, &at);
                }
            } else if means(c) {
                out.push(if c == '∼' { '~' } else { c }, &at);
            } else {
                let mut buf = [0u8; 4];
                for k in c
                    .encode_utf8(&mut buf)
                    .nfkc()
                    .flat_map(char::to_lowercase)
                    .filter(|k| k.is_alphanumeric())
                {
                    out.push(k, &at);
                }
            }
            before = Some(c);
        }
        out
    }

    fn push(&mut self, c: char, at: &Range<usize>) {
        self.chars.push(c);
        self.from.push(at.clone());
    }
}

/// Where a quote stands in a text (bytes), the first place when there are several.
#[must_use]
pub fn find(text: &str, quote: &str) -> Option<Range<usize>> {
    let q = Kept::new(quote).chars;
    let first = *q.first()?;
    let t = Kept::new(text);
    let last = t.chars.len().checked_sub(q.len())?;
    (0..=last)
        .filter(|&i| t.chars[i] == first && t.chars[i..i + q.len()] == q[..])
        .map(|i| t.from[i].start..t.from[i + q.len() - 1].end)
        .find(|r| whole_words(text, r))
}

/// Whether a range starts and ends at the edge of a word ("art" does not stand in "part").
fn whole_words(text: &str, r: &Range<usize>) -> bool {
    let joined = |a: Option<char>, b: Option<char>| {
        matches!((a, b), (Some(a), Some(b))
            if (a.is_ascii_alphabetic() && b.is_ascii_alphabetic())
            || (a.is_ascii_digit() && b.is_ascii_digit()))
    };
    // "1.5" does not stand in "1.52", nor "5" in "1.5".
    let decimal_before = {
        let mut b = text[..r.start].chars().rev();
        matches!((b.next(), b.next()), (Some('.' | ','), Some(d)) if d.is_ascii_digit())
            && text[r.start..].starts_with(|c: char| c.is_ascii_digit())
    };
    let decimal_after = {
        let mut a = text[r.end..].chars();
        matches!((a.next(), a.next()), (Some('.' | ','), Some(d)) if d.is_ascii_digit())
            && text[..r.end].ends_with(|c: char| c.is_ascii_digit())
    };
    !decimal_before
        && !decimal_after
        && !joined(
            text[..r.start].chars().next_back(),
            text[r.start..].chars().next(),
        )
        && !joined(
            text[..r.end].chars().next_back(),
            text[r.end..].chars().next(),
        )
}

/// Whether a quote of at least `least` letters and digits stands in the text word for word.
/// Shorter quotes say too little to prove anything.
#[must_use]
pub fn stands(text: &str, quote: &str, least: usize) -> bool {
    quote.chars().filter(|c| c.is_alphanumeric()).count() >= least && find(text, quote).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn what_a_pdf_does_to_a_text_does_not_matter() {
        let t = "We use the \u{fb01}nite ele-\nment method for “heat” trans\u{ad}fer.\nNext.";
        let q = "The finite element method for \"heat\" transfer";
        assert_eq!(
            find(t, q).map(|r| &t[r]),
            Some("the \u{fb01}nite ele-\nment method for “heat” trans\u{ad}fer")
        );
        assert!(stands(
            "state–of–the–art on  CIFAR-10",
            "state-of-the-art on CIFAR-10",
            8
        ));
    }

    #[test]
    fn what_changes_the_meaning_does() {
        for (t, q) in [
            ("a loss of 1.5 percent", "a loss of 15 percent"),
            ("a change of -5 points", "a change of 5 points"),
            ("where a < b holds", "where a > b holds"),
            ("it fell by 1.52 percent", "it fell by 1.5"),
            ("it fell by 11.5 percent", "1.5 percent"),
            ("partial words here", "art"),
            ("we evaluate on it", "we evaluated on it"),
        ] {
            assert_eq!(find(t, q), None, "{q} in {t}");
        }
        assert!(find("a change of \u{2212}5 points", "a change of -5 points").is_some());
        assert!(find("pages 2–3 of it", "pages 2-3").is_some());
    }

    #[test]
    fn short_and_empty_quotes_prove_nothing() {
        assert!(!stands("we do", "we", 8));
        assert_eq!(find("we do", " … "), None);
        assert_eq!(find("", "we"), None);
    }

    proptest! {
        #[test]
        fn a_run_of_words_is_always_found(
            words in prop::collection::vec("[a-zé]{1,6}|[0-9]{1,3}", 1..12),
            a in 0usize..12,
            n in 1usize..12,
        ) {
            let t = words.join(" ");
            let a = a.min(words.len() - 1);
            let b = (a + n).min(words.len());
            let q = words[a..b].join("\n ");
            prop_assert!(find(&t, &q).is_some(), "{q:?} in {t:?}");
        }
    }
}
