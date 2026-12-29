//! Words broken at the end of a line, whole again (plan 0.3.2, point 21).
//!
//! A page holds "equa\u{ad}tions" and "climate\u{ad}oriented" alike: the hyphen of the print is
//! gone. What the word is elsewhere in the paper tells which hyphens stay.

use std::collections::{HashMap, HashSet};

/// Words that leave the hyphen before them open: "long- and short-term".
const OPEN: [&str; 8] = ["and", "or", "to", "nor", "as", "versus", "vs", "but"];
/// Shortest half that may be a word of a compound.
const HALF: usize = 3;
/// Halves from this length on are words of their own when the paper has both and never the whole.
const LONG: usize = 5;

/// How a paper writes its words.
#[derive(Debug, Default)]
pub struct Words {
    /// Words that stand whole, and how often: with their hyphens, and without.
    whole: HashMap<String, usize>,
    /// First and second halves of compounds.
    first: HashSet<String>,
    second: HashSet<String>,
}

fn part(c: char) -> bool {
    c.is_alphanumeric()
}

impl Words {
    /// The words of `texts` that are not broken.
    pub fn of<'a>(texts: impl IntoIterator<Item = &'a str>) -> Self {
        let mut out = Self::default();
        for t in texts {
            for w in t.split(|c: char| !(part(c) || c == '-' || c == '\u{ad}')) {
                if w.is_empty() || w.contains('\u{ad}') || w.ends_with('-') || w.starts_with('-') {
                    continue;
                }
                let w = w.to_lowercase();
                if let Some((a, b)) = w.split_once('-')
                    && !b.contains('-')
                {
                    out.first.insert(a.to_owned());
                    out.second.insert(b.to_owned());
                }
                *out.whole.entry(w).or_default() += 1;
            }
        }
        out
    }

    fn count(&self, w: &str) -> usize {
        self.whole.get(w).copied().unwrap_or(0)
    }

    /// Whether the hyphen between two halves is part of the word.
    fn compound(&self, a: &str, b: &str) -> bool {
        // "Sub-Saharan", "COVID-19".
        if b.starts_with(|c: char| c.is_uppercase() || c.is_ascii_digit())
            || a.ends_with(|c: char| c.is_ascii_digit())
        {
            return !a.chars().all(char::is_uppercase) || !b.chars().all(char::is_uppercase);
        }
        let (a, b) = (a.to_lowercase(), b.to_lowercase());
        let (one, two) = (
            self.count(&format!("{a}{b}")),
            self.count(&format!("{a}-{b}")),
        );
        if one + two > 0 {
            return two > one;
        }
        let word = |w: &str| w.chars().count() >= HALF && self.count(w) > 0;
        let long = |w: &str| w.chars().count() >= LONG;
        // Both are words, and one of them makes compounds elsewhere, or both are long: "further|more"
        // and "back|ground" have a short half.
        word(&a)
            && word(&b)
            && (self.second.contains(&b) || self.first.contains(&a) || long(&a) && long(&b))
    }

    /// Whether [`Words::mend`] may change `text`, white space made one.
    #[must_use]
    pub fn broken(text: &str) -> bool {
        text.contains('\u{ad}') || text.contains("- ")
    }

    /// `text` with its broken words whole.
    #[must_use]
    pub fn mend(&self, text: &str) -> String {
        if !Self::broken(text) {
            return text.to_owned();
        }
        let c: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        let mut i = 0;
        while i < c.len() {
            let soft = c[i] == '\u{ad}';
            if !(soft || c[i] == '-' && c.get(i + 1) == Some(&' ')) {
                out.push(c[i]);
                i += 1;
                continue;
            }
            let next = (i + 1..c.len())
                .find(|&k| !c[k].is_whitespace() && c[k] != '\u{ad}')
                .unwrap_or(c.len());
            let after: String = c[next..].iter().take_while(|c| part(**c)).collect();
            let from = out.trim_end_matches(part).len();
            let before = &out[from..];
            if soft {
                // Unseen where no word is broken: "x\u{ad} y".
                if !before.is_empty() && !after.is_empty() {
                    if self.compound(before, &after) {
                        out.push('-');
                    }
                    i = next;
                } else {
                    i += 1;
                }
                continue;
            }
            // A hyphen of the print before a space: a line's end, or a compound left open.
            let letters = |w: &str| !w.is_empty() && w.chars().all(char::is_alphabetic);
            let low = after.to_lowercase();
            if letters(before)
                && after.starts_with(char::is_lowercase)
                && !OPEN.contains(&low.as_str())
            {
                let whole = format!("{}{low}", before.to_lowercase());
                if self.compound(before, &after) || self.count(&low) > 0 && self.count(&whole) == 0
                {
                    out.push('-');
                }
                i = next;
            } else {
                out.push('-');
                i += 1;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_word_is_written_as_the_paper_writes_it() {
        let w = Words::of([
            "The equations of a time-dependent field, and a climate-oriented plan of the wood.",
            "It is based on data; policy-based choices. The background is dark on the ground \
             in back of it. A one-dimensional and a physics-informed model of physics.",
        ]);
        for (broken, whole) in [
            ("the equa\u{ad}tions hold", "the equations hold"),
            ("train\u{ad}ing", "training"),
            ("time\u{ad}dependent", "time-dependent"),
            ("a wood\u{ad}based plan", "a wood-based plan"),
            ("physics\u{ad}choices", "physics-choices"),
            ("the back\u{ad}ground", "the background"),
            ("one-dimen\u{ad}sional", "one-dimensional"),
            ("equa\u{ad}\ntions", "equations"),
            ("Sub\u{ad}Saharan", "Sub-Saharan"),
            ("COVID\u{ad}19", "COVID-19"),
            ("EQUA\u{ad}TIONS", "EQUATIONS"),
            ("expo- nential decay", "exponential decay"),
            ("physics- informed", "physics-informed"),
            ("state- of the art", "state-of the art"),
            ("long- and short-term", "long- and short-term"),
            ("x- and y-axis", "x- and y-axis"),
            ("a - b", "a - b"),
            ("the end\u{ad}", "the end"),
        ] {
            assert_eq!(w.mend(broken), whole, "{broken:?}");
        }
    }
}
