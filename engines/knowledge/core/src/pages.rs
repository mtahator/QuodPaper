//! Sentences that run over the end of a page, made whole (`docs/design/smart-passages-2026-12-23.md`).

use crate::split::{Heading, find_heading};

/// A sentence going on for longer than this (characters) on the next page is a table or code.
const MOST: usize = 1200;
/// A caption at the end of a page has at most this many sentences; with more, text follows it.
const CAPTION: usize = 3;

/// Words that end no sentence and no heading: a name may follow them on the next page.
const LEADING: [&str; 26] = [
    "a", "an", "and", "as", "at", "between", "by", "for", "from", "if", "in", "into", "is", "of",
    "on", "or", "see", "than", "that", "the", "to", "using", "we", "when", "which", "with",
];

/// Words that begin a sentence rather than go on with one.
const BEGINNING: [&str; 14] = [
    "A", "As", "For", "Here", "However", "If", "In", "It", "Let", "Suppose", "The", "These",
    "This", "We",
];

/// A line that is not empty: its bytes in the page, without the white space around it.
struct Line<'a> {
    start: usize,
    end: usize,
    text: &'a str,
}

fn lines(page: &str) -> Vec<Line<'_>> {
    let mut at = 0;
    page.split_inclusive('\n')
        .filter_map(|l| {
            let from = at;
            at += l.len();
            let text = l.trim();
            let start = from + (l.len() - l.trim_start().len());
            (!text.is_empty()).then_some(Line {
                start,
                end: start + text.len(),
                text,
            })
        })
        .collect()
}

/// "Figure 8: …", "Table 2. …", "FIG. 6. …", "Table 3 Settings": a caption, not "Table 2 we see".
pub(crate) fn caption(line: &str) -> bool {
    let mut words = line.split_whitespace();
    let name = words.next().unwrap_or("").trim_end_matches('.');
    if ![
        "figure",
        "fig",
        "table",
        "tab",
        "scheme",
        "listing",
        "algorithm",
    ]
    .contains(&name.to_lowercase().as_str())
    {
        return false;
    }
    let number = words.next().unwrap_or("");
    let bare = number.trim_end_matches([':', '.', '|']);
    let numbered = bare.chars().count() <= 6
        && bare.chars().any(|c| c.is_ascii_digit())
        && bare.chars().all(|c| c.is_alphanumeric() || c == '.');
    let roman = !bare.is_empty() && bare.chars().all(|c| "IVX".contains(c));
    (numbered || roman)
        && (bare.len() < number.len()
            || words.next().is_none_or(|w| {
                w.starts_with(|c: char| c.is_uppercase() || matches!(c, ':' | '|' | '.' | '–'))
            }))
}

/// A line that stands below the text of a page: a caption, a footnote, a note of the publisher.
fn aside(line: &str) -> bool {
    let mut c = line.chars();
    let (a, b, d) = (c.next(), c.next(), c.next());
    caption(line)
        || a.is_some_and(|a| "*∗†‡§¶".contains(a))
        || line.starts_with("Preprint submitted")
        // "7Equivalently, …": the number of a footnote.
        || a.is_some_and(|c| c.is_ascii_digit())
            && b.is_some_and(char::is_uppercase)
            && d.is_some_and(char::is_lowercase)
}

/// Whether a line of prose stops before its sentence does: its last word is a word, or a comma or
/// a hyphen follows it.
fn unfinished(line: &str) -> bool {
    let word = |w: &str| w.chars().filter(|c| c.is_lowercase()).count() >= 2;
    let last = line.split_whitespace().last().unwrap_or("");
    let bare = last
        .trim_end_matches([',', '-', '–', '\u{ad}'])
        .trim_start_matches(['(', '“', '"', '‘']);
    let whole = |c: char| c.is_alphabetic() || matches!(c, '-' | '’' | '\'' | '\u{ad}');
    line.split_whitespace().filter(|w| word(w)).count() >= 2
        && (!bare.is_empty() && bare.chars().all(whole) || last.ends_with(','))
}

/// Whether a line goes on with a sentence begun before it.
fn goes_on(line: &str) -> bool {
    let mut words = line.split_whitespace();
    let first = words.next().unwrap_or("");
    let bare = first.trim_end_matches([',', '.', ';', ':', ')']);
    let letters = first.starts_with(char::is_lowercase)
        && bare
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, '-' | '’' | '\'' | '\u{ad}'));
    // One letter is a symbol, but for the article.
    letters
        && (bare.chars().count() > 1 || bare == "a")
        && (words.next().is_some() || bare == "where" || line.ends_with('.'))
}

/// "[102]. The …", "(covariance) kernel": brackets that go on with a sentence, not the entry of a
/// list ("[12] A. Smith", "(a) Results").
fn bracketed(line: &str) -> bool {
    let mut words = line.split_whitespace();
    let first = words.next().unwrap_or("");
    let bare = first.trim_end_matches(['.', ',', ';']);
    let next_small = words
        .next()
        .is_some_and(|w| w.starts_with(char::is_lowercase));
    (bare.starts_with('[') || bare.starts_with('(') && bare.chars().count() > 4)
        && bare.ends_with([']', ')'])
        && (bare.len() < first.len() || next_small)
}

/// Whether a line of text can be followed by a name: its last word leads to one ("shown in"), or
/// it is a long line of prose, not a heading or a label.
fn leads(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    words.last().is_some_and(|w| {
        w.ends_with(',')
            || LEADING.contains(w)
            || words.len() >= 8
                && w.chars().all(char::is_lowercase)
                && !line.starts_with(|c: char| c.is_ascii_digit())
    })
}

/// "7.4.2 Numerical experiments".
fn numbered(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    (2..=8).contains(&words.len())
        && words[0].starts_with(|c: char| c.is_ascii_digit())
        && words[0].chars().all(|c| c.is_ascii_digit() || c == '.')
        && words[1].starts_with(char::is_uppercase)
}

fn stops(line: &str) -> bool {
    line.trim_end_matches([')', ']', '"', '”', '’'])
        .ends_with(['.', '?', '!'])
}

/// Where the sentence stops at the end of a page (the line), when it does; and whether only words
/// that cannot begin a sentence may go on with it.
fn stopped(page: &str, ls: &[Line<'_>]) -> Option<(usize, bool)> {
    let last = ls.len().checked_sub(1)?;
    let below = (1..=last)
        .rev()
        .find(|&i| aside(ls[i].text) && !aside(ls[i - 1].text));
    if let Some(i) = below
        && unfinished(ls[i - 1].text)
        && (!unfinished(ls[last].text) || ep_text::sentences(&page[ls[i].start..]).len() <= CAPTION)
    {
        return Some((i - 1, !leads(ls[i - 1].text)));
    }
    if numbered(ls[last].text) {
        return None;
    }
    if unfinished(ls[last].text) {
        // The end of a caption: a new sentence may well begin on the next page.
        let in_caption = below.is_some_and(|i| i + 3 > last) || aside(ls[last].text);
        return Some((last, in_caption || !leads(ls[last].text)));
    }
    // "… = Ch + O(h) (48)", and "where …" on the next page.
    (ls[last].text.ends_with(')') && !stops(ls[last].text)).then_some((last, true))
}

/// The line of a page with which the sentence goes on: the first, or the first after a caption
/// at the top.
fn resumed(ls: &[Line<'_>], only_lower: bool) -> Option<usize> {
    let first = ls.first()?.text;
    if goes_on(first) || !only_lower && bracketed(first) {
        return Some(0);
    }
    if let Some(at) = ls.iter().position(|l| caption(l.text)) {
        let after = (at + 1..ls.len()).find(|&i| goes_on(ls[i].text) && stops(ls[i - 1].text));
        if after.is_some() {
            return after;
        }
    }
    // A name begins the page: "… are shown in | Section 4".
    let shouted = !first.chars().any(char::is_lowercase);
    let begins = first
        .split_whitespace()
        .next()
        .is_some_and(|w| BEGINNING.contains(&w.trim_end_matches(',')));
    (!only_lower
        && first.starts_with(char::is_uppercase)
        && first.split_whitespace().count() >= 3
        && !shouted
        && !begins
        && !caption(first))
    .then_some(0)
}

/// The pages with every sentence that runs over the end of a page moved whole to the page it
/// begins on, past the captions and footnotes that stand between. `headings` are never moved.
#[must_use]
pub fn joined(pages: &[String], headings: &[Heading]) -> Vec<String> {
    let mut out = pages.to_vec();
    for n in 1..out.len() {
        let (a, b) = (&out[n - 1], &out[n]);
        let (la, lb) = (lines(a), lines(b));
        let Some((i, only_lower)) = stopped(a, &la) else {
            continue;
        };
        let Some(k) = resumed(&lb, only_lower) else {
            continue;
        };
        let from = lb[k].start;
        let Some(rest) = ep_text::sentences(&b[from..]).into_iter().next() else {
            continue;
        };
        let to = from + rest.end;
        let moved = &b[from..to];
        let heading = headings
            .iter()
            .filter(|h| h.page as usize == n + 1)
            .filter_map(|h| find_heading(b, &h.title))
            .any(|(s, _)| (from..to).contains(&s));
        // The heading of the last section must not take the sentence in.
        let titled = headings
            .iter()
            .filter(|h| h.page as usize == n)
            .filter_map(|h| find_heading(a, &h.title))
            .any(|(s, e)| s < la[i].end && e + 1 >= la[i].end);
        if heading || titled || moved.chars().count() > MOST {
            continue;
        }
        // A word broken over the pages stays one word.
        let between = if la[i].text.ends_with('\u{ad}') {
            ""
        } else {
            " "
        };
        let one = format!("{}{between}{moved}{}", &a[..la[i].end], &a[la[i].end..]);
        let two = format!("{}{}", &b[..from], &b[to..]);
        out[n - 1] = one;
        out[n] = two;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two(a: &str, b: &str) -> (String, String) {
        let r = joined(&[a.into(), b.into()], &[]);
        (r[0].clone(), r[1].clone())
    }

    #[test]
    fn a_sentence_that_runs_over_the_page_is_made_whole() {
        let (a, b) = two(
            "It is shown.\nThe updates are returned separately, instead of",
            "their sum (Figure 1c). Using it, a sample is\npredicted.",
        );
        assert!(
            a.ends_with("separately, instead of their sum (Figure 1c)."),
            "{a}"
        );
        assert_eq!(b.trim(), "Using it, a sample is\npredicted.");
        // A word broken over the pages.
        let (a, _) = two(
            "We go on to work with rectangular instead of polar co\u{ad}",
            "ordinates. That is, we chose this.",
        );
        assert!(a.ends_with("polar co\u{ad}ordinates."), "{a}");
        // After an equation.
        let (a, _) = two(
            "We have\nW = Ch + O(h) (48)",
            "where h is the size of a cell. So it is.",
        );
        assert!(a.ends_with("(48) where h is the size of a cell."), "{a}");
        let (a, _) = two(
            "Optical pulses in a fiber are governed by the nonlinear",
            "Schrödinger equation. It is solved.",
        );
        assert!(a.ends_with("nonlinear Schrödinger equation."), "{a}");
        let (a, _) = two("It uses the fast transform of", "[102]. The rest is known.");
        assert!(a.ends_with("transform of [102]."), "{a}");
        // A name begins the page.
        let (a, _) = two(
            "The method is described in",
            "Section 4 of this paper. We go on.",
        );
        assert!(a.ends_with("in Section 4 of this paper."), "{a}");
    }

    #[test]
    fn captions_and_footnotes_between_do_not_stand_in_the_sentence() {
        let (a, b) = two(
            "For each level of noise we do indeed have",
            "Figure 8: A plot of the distance.\nThe line has a slope of 2.\na slope close to it. Next comes this.",
        );
        assert!(a.ends_with("we do indeed have a slope close to it."), "{a}");
        assert!(
            b.starts_with("Figure 8: A plot") && !b.contains("close to it"),
            "{b}"
        );
        let (a, _) = two(
            "The pulse is governed by the nonlinear\n* Corresponding author: Y. Wang",
            "equation of the third order. It is solved.",
        );
        assert!(
            a.contains("by the nonlinear equation of the third order.\n* Corresponding"),
            "{a}"
        );
        let (a, _) = two(
            "In Table 2 we observe\nTable 2. The error of the test.\n16 0.0026 0.0011\nhttps://doi.org/10.1371/t002",
            "that the accuracy is improved. Moreover, it holds.",
        );
        assert!(
            a.contains("we observe that the accuracy is improved.\nTable 2."),
            "{a}"
        );
    }

    #[test]
    fn whole_sentences_headings_and_tables_stay_where_they_are() {
        for (a, b) in [
            ("This is the end.", "A new page begins here."),
            ("This is the end.", "small letters of a label here"),
            (
                "16 0.2 N/A N/A\nBurgers 128 0.2 N/A",
                "Table 8: The settings of it",
            ),
            ("The results are given in", "TABLE OF THE RESULTS"),
            ("The results are given in", "0.2 0.4 0.6\n0.8"),
            ("A list of the works on", "[12] A. Smith. On wind. 2010."),
            (
                "5.1 Neural network architectures",
                "Neural networks are the most popular. So it is.",
            ),
            (
                "7.4.2 Numerical experiments",
                "dataset and training of it. So it is.",
            ),
            (
                "The plot is shown in",
                "This leads to the form of it. So it is.",
            ),
        ] {
            assert_eq!(two(a, b), (a.to_string(), b.to_string()));
        }
        let pages = [
            "We come to the end of".to_string(),
            "Other matters of note. It is so.".into(),
        ];
        let head = Heading {
            title: "Other matters".into(),
            level: 1,
            page: 2,
        };
        assert_eq!(joined(&pages, &[head]), pages);
    }
}
