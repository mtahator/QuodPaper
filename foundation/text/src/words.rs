//! The words of a text, for comparing: without everyday words and endings.

/// English words that say nothing about the subject, and the words people ask with.
const STOP: &str = " a about above after again against all also am an and any are as at be because been before being below between both but by can could did different do does doing down during each few find for from further get give had has have having he her here hers him his how i if in into is it its itself just like look looking make me more most my near no nor not now of off on once one only or other our out over own paper papers pdf per place please same search see she should show so some such than that the their them then there these they this those through to too under until up us use used using various very want was we were what when where which while who why will with would you your document documents article page pages section chapter figure figures fig table tables chart charts graph graphs plot plots diagram equation equations ";

/// Whether a word says nothing about the subject.
#[must_use]
pub fn is_stop(w: &str) -> bool {
    w.len() < 2 && !w.chars().all(char::is_alphanumeric) || STOP.contains(&format!(" {w} "))
}

/// A word without the simplest English endings, for comparing.
#[must_use]
pub fn stem(w: &str) -> String {
    let w = w.to_lowercase();
    // Carbon dioxide and its equivalent are named for each other.
    if matches!(w.as_str(), "co2e" | "co2eq") {
        return "co2".into();
    }
    if !w.is_ascii() || w.len() < 5 {
        return w;
    }
    for (end, to) in [
        ("ies", "y"),
        ("sses", "ss"),
        ("ing", ""),
        ("edly", ""),
        ("ed", ""),
        ("es", ""),
        ("ly", ""),
        ("s", ""),
    ] {
        if let Some(b) = w.strip_suffix(end)
            && b.len() >= 4
            && !(end == "s" && b.ends_with('s'))
        {
            let b = format!("{b}{to}");
            return b.strip_suffix('e').map_or(b.clone(), str::to_string);
        }
    }
    w.strip_suffix('e').map_or(w.clone(), str::to_string)
}

/// Words of a text, lower case.
pub fn words(s: &str) -> impl Iterator<Item = String> + '_ {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
}

/// Words that carry meaning, reduced for comparing. A formula and its name are one word
/// ([`crate::formulas`]): "CO₂", "CO 2" and "carbon dioxide".
pub fn content(s: &str) -> impl Iterator<Item = String> {
    let words: Vec<String> = words(&crate::formulas::named(s)).collect();
    words.into_iter().filter(|w| !is_stop(w)).map(|w| stem(&w))
}

/// What stands in quotation marks. An apostrophe within a word ("Table 1's") is none.
#[must_use]
pub fn quoted(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut open: Option<(char, String)> = None;
    let mut before = ' ';
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        let after = chars.peek().copied().unwrap_or(' ');
        match &mut open {
            Some((end, said)) => {
                if c == *end && !after.is_alphanumeric() {
                    let said = said.trim();
                    if said.chars().count() > 1 {
                        out.push(said.to_owned());
                    }
                    open = None;
                } else {
                    said.push(c);
                }
            }
            None if !before.is_alphanumeric() => {
                let end = match c {
                    '"' | '\'' | '`' => c,
                    '“' => '”',
                    '‘' => '’',
                    _ => '\0',
                };
                if end != '\0' {
                    open = Some((end, String::new()));
                }
            }
            None => {}
        }
        before = c;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_in_quotation_marks_are_found() {
        assert_eq!(
            quoted("Is \"hidden state\" the same as “state” or 'x_t'?"),
            ["hidden state", "state", "x_t"]
        );
        assert_eq!(quoted("Table 1's and the model's errors"), [""; 0]);
        assert_eq!(quoted("an open \" mark"), [""; 0]);
    }

    #[test]
    fn word_forms_meet() {
        for (a, b) in [
            ("savings", "saving"),
            ("technologies", "technology"),
            ("emissions", "emission"),
            ("compared", "compare"),
            ("charts", "chart"),
        ] {
            assert_eq!(stem(a), stem(b), "{a} {b}");
        }
        let all = |s: &str| content(s).collect::<Vec<_>>();
        assert_eq!(
            all("CO₂ emissions"),
            all("emission of carbon dioxide")
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
        );
        assert_eq!(all("the CO 2e emission"), all("CO2 emissions"));
        assert_ne!(stem("gas"), stem("ga"));
        assert!(is_stop("the") && !is_stop("npv"));
    }
}
