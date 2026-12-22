//! Numbers in an answer must stand in what it was made from (guarantee 5).

//! Where sentences end and which numbers a text names are `ep_text`'s rules.

use std::sync::LazyLock;

use ep_text::numbers::missing;
use ep_text::sentences_whole;
use regex::Regex;

/// A unit of one capital that ends a sentence, and the capital that begins the next.
static UNIT: LazyLock<Regex> = LazyLock::new(|| crate::re(r"\d\s?°?[A-Z]\.\s+(?P<next>\p{Lu})"));

/// The sentences of a text, each with the space after it (joined, they are the text).
///
/// `ep_text`'s rule, and a sentence also ends after a unit of one capital ("0.31 K. It"), which
/// that rule takes for the initial of a name: one unsupported number would take two sentences.
// own copy: of the sentence rule only for units; the rest is `ep_text::sentences_whole`.
#[must_use]
pub fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for s in sentences_whole(text) {
        let mut from = 0;
        for next in UNIT.captures_iter(s).filter_map(|c| c.name("next")) {
            out.push(&s[from..next.start()]);
            from = next.start();
        }
        out.push(&s[from..]);
    }
    out
}

/// Without a last sentence that was cut off; as it is when there is no other.
#[must_use]
pub fn whole(text: &str) -> String {
    let t = text.trim();
    let mut all = sentences(t);
    let cut = !t.ends_with(['.', '!', '?', '"', ')', ']', '\u{201d}']);
    if cut && all.len() > 1 {
        all.pop();
    }
    all.concat().trim().to_string()
}

/// An answer without the sentences that name a number which stands in no source, and how many
/// were left out.
#[must_use]
pub fn supported(answer: &str, sources: &[&str]) -> (String, u32) {
    let known = sources.join("\n");
    let (mut kept, mut left) = (String::new(), 0);
    for s in sentences(answer) {
        if missing(s, &known).is_empty() {
            kept.push_str(s);
        } else {
            left += 1;
        }
    }
    (kept.trim().to_string(), left)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_from_nowhere_takes_its_sentence_with_it() {
        let src = "The RMSE is 0.310 K for 1,200 samples (Fig. 3).";
        let (t, left) = supported(
            "The error is 0.31 K. It was halved by 47 %. There were 1200 samples in Fig. 3.",
            &[src],
        );
        assert_eq!(t, "The error is 0.31 K. There were 1200 samples in Fig. 3.");
        assert_eq!(left, 1);
    }

    #[test]
    fn a_sentence_that_was_cut_off_is_left_out() {
        assert_eq!(whole("It grows. It shows the"), "It grows.");
        assert_eq!(whole(" It shows the "), "It shows the", "there is no other");
        assert_eq!(whole("It grows (see Fig. 3)"), "It grows (see Fig. 3)");
    }

    #[test]
    fn digits_of_names_are_not_numbers() {
        assert_eq!(supported("The L2 error of CO2 and x_1 falls.", &[""]).1, 0);
        assert_eq!(supported("It falls to 31K.", &["31 K"]).1, 0);
        assert_eq!(supported("It falls to 31K.", &["3.1 K"]).1, 1);
    }

    #[test]
    fn spellings_of_one_number_are_the_same() {
        for (a, b) in [
            ("0.50", ".5"),
            ("1,234", "1234"),
            ("0,25", "0.25"),
            ("1e+3", "1E3"),
            ("6.99 × 10⁻³", "6.99e-3"),
            ("10", "10"),
        ] {
            let said = format!("It is {a}.");
            assert_eq!(supported(&said, &[&format!("x 0{b}")]).1, 0, "{a} {b}");
        }
        assert_eq!(supported("It is 10.", &["1"]).1, 1);
    }

    #[test]
    fn sentences_join_to_the_text() {
        let t =
            "As in Fig. 3, it grows. E.g. at 2.5 m it is small! Why? Because (cf. Eq. 4) it is.";
        let s = sentences(t);
        assert_eq!(s.concat(), t);
        assert_eq!(s.len(), 4, "{s:?}");
    }
}
