use std::ops::Range;

/// Words whose full stop does not end a sentence, whatever comes next.
const INSIDE: &[&str] = &[
    "e.g", "i.e", "al", "cf", "vs", "approx", "resp", "dr", "prof", "mr", "mrs", "fig", "figs",
    "eq", "eqs", "eqn", "eqns", "ref", "refs", "viz", "w.r.t", "i.i.d", "a.k.a",
];

/// Words that are abbreviations only before a number ("No. 4", "pp. 3").
const BEFORE_NUMBER: &[&str] = &[
    "no", "nos", "p", "pp", "vol", "art", "app", "v", "sec", "secs", "tab", "tabs", "ch",
];

/// Units written with one capital. After a number, J is more often the initial of a name
/// ("In 2019 J. Smith"), and so are the letters not here.
const UNITS: &str = "KCVWAFNTL";

/// The sentences of a text as byte ranges, in order, without the white space around them.
///
/// A sentence ends at `.`, `?`, `!` (or `؟`, `۔`, `。`) followed by white space, unless the next
/// word starts in lower case, a comma or another stop follows ("1, . . . , L"), or the stop
/// belongs to an abbreviation ("Fig. 3", "et al. [3]"), an initial ("J. Smith") or a number
/// ("3.5"). Closing quotes and brackets stay with their sentence. An empty line always ends one;
/// the end of a line does not.
#[must_use]
pub fn sentences(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut push = |a: usize, b: usize| {
        let s = &text[a..b];
        let t = s.trim();
        if !t.is_empty() {
            let from = a + (s.len() - s.trim_start().len());
            out.push(from..from + t.len());
        }
    };
    let mut it = text.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if c == '\n' {
            let gap = &text[i + 1..];
            let blank = gap.len() - gap.trim_start_matches([' ', '\t', '\r']).len();
            if gap[blank..].starts_with('\n') {
                push(start, i);
                start = i + 1;
            }
            continue;
        }
        if !is_stop(c) {
            continue;
        }
        let mut end = i + c.len_utf8();
        // "…?!", "end.)", "end.”": the marks after the stop belong to it.
        while let Some(&(k, n)) = it.peek() {
            if !(is_stop(n) || closes(n)) {
                break;
            }
            end = k + n.len_utf8();
            it.next();
        }
        let rest = &text[end..];
        let ends_here = match rest.chars().next() {
            None => true,
            Some(n) => c == '。' || n.is_whitespace(),
        };
        if !ends_here {
            continue;
        }
        let next = rest.trim_start().chars().next();
        // A comma or another stop goes on with it: "1, . . . , L".
        if next.is_some_and(|n| n.is_lowercase() || matches!(n, '.' | ',' | ';' | ':')) {
            continue;
        }
        if c == '.' && end == i + 1 && next.is_some() && abbreviated(&text[start..i], next) {
            continue;
        }
        push(start, end);
        start = end;
    }
    push(start, text.len());
    out
}

/// The same sentences, each with the white space after it: joined, they are the text.
#[must_use]
pub fn sentences_whole(text: &str) -> Vec<&str> {
    let all = sentences(text);
    (0..all.len())
        .map(|k| {
            let from = if k == 0 { 0 } else { all[k].start };
            let to = all.get(k + 1).map_or(text.len(), |n| n.start);
            &text[from..to]
        })
        .collect()
}

/// The sentence that byte `at` stands in (for white space between two, the one after it).
#[must_use]
pub fn sentence_at(text: &str, at: usize) -> Option<Range<usize>> {
    sentences(text).into_iter().find(|r| at < r.end)
}

fn is_stop(c: char) -> bool {
    matches!(c, '.' | '?' | '!' | '؟' | '۔' | '。')
}

fn closes(c: char) -> bool {
    matches!(c, ')' | ']' | '"' | '\'' | '”' | '’' | '»')
}

/// Whether the full stop after `before` belongs to its last word.
fn abbreviated(before: &str, next: Option<char>) -> bool {
    let last = before
        .rsplit(|c: char| c.is_whitespace() || matches!(c, '(' | '[' | '~'))
        .next()
        .unwrap_or("");
    let mut letters = last
        .trim_start_matches(|c: char| c.is_ascii_digit() || c == '°')
        .chars();
    let head = before[..before.len() - last.len()].trim_end();
    let measured = last.starts_with(|c: char| c.is_ascii_digit() || c == '°')
        || (head.ends_with(|c: char| c.is_ascii_digit() || c == '°') && !year(head));
    if let (Some(one), None) = (letters.next(), letters.next()) {
        // A unit after its number ends a sentence ("0.31 K. It fell"); an initial does not.
        if measured && UNITS.contains(one) {
            return false;
        }
        return one.is_uppercase() || (one.is_alphabetic() && next.is_some_and(is_digit));
    }
    // "J.-P. Sartre", "U.S. Army": letters with stops between them.
    if last.contains('.')
        && last
            .split(['.', '-'])
            .all(|p| p.chars().count() <= 1 && p.chars().all(char::is_uppercase))
    {
        return true;
    }
    let low = last.to_lowercase();
    INSIDE.contains(&low.as_str())
        || (BEFORE_NUMBER.contains(&low.as_str()) && next.is_some_and(is_digit))
}

/// Whether a text ends with a year: "In 2019 K. Smith" names a person.
fn year(text: &str) -> bool {
    let last = text
        .rsplit(|c: char| !c.is_ascii_digit())
        .next()
        .unwrap_or("");
    last.len() == 4
        && (last.starts_with("19") || last.starts_with("20"))
        && !text[..text.len() - 4].ends_with(['.', ','])
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn cut(t: &str) -> Vec<&str> {
        sentences(t).into_iter().map(|r| &t[r]).collect()
    }

    #[test]
    fn abbreviations_initials_and_numbers_do_not_end_a_sentence() {
        for (text, wanted) in [
            (
                "We follow Smith et al. [3] here. See Eq. (4) and Fig. 2 for details. The end.",
                vec![
                    "We follow Smith et al. [3] here.",
                    "See Eq. (4) and Fig. 2 for details.",
                    "The end.",
                ],
            ),
            (
                "See Fig. 3 for the NPV of 3.5 million. Wood, e.g. Chips, is cheap! J. Smith agrees. Is it?",
                vec![
                    "See Fig. 3 for the NPV of 3.5 million.",
                    "Wood, e.g. Chips, is cheap!",
                    "J. Smith agrees.",
                    "Is it?",
                ],
            ),
            (
                "The answer is no. We stop. See no. 4 of it.",
                vec!["The answer is no.", "We stop.", "See no. 4 of it."],
            ),
            (
                "It took 30 sec. We saw Sec. 4 in 5 ms. Then it ended.",
                vec![
                    "It took 30 sec.",
                    "We saw Sec. 4 in 5 ms.",
                    "Then it ended.",
                ],
            ),
            (
                "By J.-P. Sartre and A. N. Other. Next.",
                vec!["By J.-P. Sartre and A. N. Other.", "Next."],
            ),
            (
                "It grew by 40%. 12 samples were lost.",
                vec!["It grew by 40%.", "12 samples were lost."],
            ),
        ] {
            assert_eq!(cut(text), wanted);
        }
    }

    #[test]
    fn a_unit_ends_a_sentence_and_an_initial_does_not() {
        assert_eq!(
            cut("It rose by 0.31 K. It was 20 °C. Then 31K. Later 1.2 V. In 2019 K. Smith left."),
            [
                "It rose by 0.31 K.",
                "It was 20 °C.",
                "Then 31K.",
                "Later 1.2 V.",
                "In 2019 K. Smith left."
            ]
        );
    }

    #[test]
    fn dots_of_a_list_do_not_end_a_sentence() {
        assert_eq!(
            cut("For ℓ = 1, . . . , L, we let µ be the mean. Then x1, ..., xn follow. The end."),
            [
                "For ℓ = 1, . . . , L, we let µ be the mean.",
                "Then x1, ..., xn follow.",
                "The end."
            ]
        );
    }

    #[test]
    fn closing_marks_stay_and_empty_lines_end() {
        assert_eq!(
            cut("He said “it works.” Then (it broke.) Why?! No"),
            ["He said “it works.”", "Then (it broke.)", "Why?!", "No"]
        );
        assert_eq!(
            cut("2 Methods\n\nWe ran it\nover two lines. \n \nEnd"),
            ["2 Methods", "We ran it\nover two lines.", "End"]
        );
        assert_eq!(cut("آیا کار می‌کند؟ بله."), ["آیا کار می‌کند؟", "بله."]);
        assert_eq!(cut(" \n").len(), 0);
    }

    #[test]
    fn a_place_has_its_sentence() {
        let t = "One is. Two is.";
        assert_eq!(sentence_at(t, 3).map(|r| &t[r]), Some("One is."));
        assert_eq!(sentence_at(t, 7).map(|r| &t[r]), Some("Two is."));
        assert_eq!(sentence_at(t, 99), None);
    }

    proptest! {
        #[test]
        fn nothing_is_lost(t in "[ a-zA-Zé0-9.?!()\"\n]{0,80}") {
            let r = sentences(&t);
            prop_assert!(r.windows(2).all(|w| w[0].end <= w[1].start));
            let kept: String = r.iter().map(|r| &t[r.clone()]).collect();
            let solid = |s: &str| s.split_whitespace().collect::<String>();
            prop_assert_eq!(solid(&kept), solid(&t));
            if !r.is_empty() {
                prop_assert_eq!(sentences_whole(&t).concat(), t);
            }
        }
    }
}
