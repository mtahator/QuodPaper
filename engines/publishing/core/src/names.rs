//! Personal names as printed, read into family and given parts.

/// A name. `literal` names (organisations, non-Latin scripts) are kept whole in `family`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Name {
    /// Family name, with its particles ("van der Berg").
    pub family: String,
    /// Given names or initials, as written.
    pub given: String,
    /// Kept whole: never inverted or cut into initials.
    pub literal: bool,
}

const PARTICLES: &[&str] = &[
    "van", "von", "der", "den", "de", "del", "della", "di", "da", "du", "la", "le", "ten", "ter",
    "bin", "al", "el", "dos", "das",
];

const ORGANISATION: &[&str] = &[
    "organization",
    "organisation",
    "association",
    "institute",
    "commission",
    "committee",
    "consortium",
    "society",
    "group",
    "council",
    "agency",
    "university",
    "department",
    "collaboration",
    "foundation",
    "office",
    "ministry",
    "bureau",
    "panel",
];

/// A letter of a script other than Latin (Persian, Arabic, Chinese, Cyrillic, …).
fn foreign(c: char) -> bool {
    c.is_alphabetic() && c > '\u{024F}' && !('\u{1E00}'..='\u{1EFF}').contains(&c)
}

fn upper_letters(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_uppercase())
}

/// Read a name as printed. `None` for an empty one.
#[must_use]
pub fn parse(raw: &str) -> Option<Name> {
    let s = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .to_string();
    if s.is_empty() {
        return None;
    }
    let lower = s.to_lowercase();
    if s.chars().any(foreign)
        || lower
            .split(|c: char| !c.is_alphabetic())
            .any(|w| ORGANISATION.contains(&w))
    {
        return Some(Name {
            family: s,
            given: String::new(),
            literal: true,
        });
    }
    if let Some((family, given)) = s.split_once(',') {
        return Some(Name {
            family: family.trim().to_string(),
            given: given.trim().to_string(),
            literal: false,
        });
    }
    let tokens: Vec<&str> = s.split(' ').collect();
    let n = tokens.len();
    if n == 1 {
        return Some(Name {
            family: s,
            given: String::new(),
            literal: false,
        });
    }
    // "Smith JA": the initials come last, without dots.
    let last = tokens[n - 1];
    if last.len() <= 3 && upper_letters(last) && !upper_letters(tokens[0]) {
        return Some(Name {
            family: tokens[..n - 1].join(" "),
            given: last
                .chars()
                .map(|c| format!("{c}."))
                .collect::<Vec<_>>()
                .join(" "),
            literal: false,
        });
    }
    let mut start = n - 1;
    while start > 1 && PARTICLES.contains(&tokens[start - 1]) {
        start -= 1;
    }
    Some(Name {
        family: tokens[start..].join(" "),
        given: tokens[..start].join(" "),
        literal: false,
    })
}

/// Initials of given names: "John Andrew" → "J. A." (`dots`, `spaces`), "J.A." (dots only),
/// "JA" (neither). "Jean-Pierre" keeps its hyphen: "J.-P.".
#[must_use]
pub fn initials(given: &str, dots: bool, spaces: bool) -> String {
    let dot = if dots { "." } else { "" };
    let mut out: Vec<String> = vec![];
    for part in given.split(|c: char| c.is_whitespace() || c == '.') {
        if part.is_empty() {
            continue;
        }
        if part.contains('-') {
            let pieces: Vec<String> = part
                .split('-')
                .filter_map(|p| p.chars().next())
                .map(|c| format!("{}{dot}", c.to_uppercase()))
                .collect();
            out.push(pieces.join("-"));
        } else if part.len() <= 3 && upper_letters(part) && part.len() > 1 {
            out.extend(part.chars().map(|c| format!("{c}{dot}")));
        } else if let Some(c) = part.chars().next() {
            out.push(format!("{}{dot}", c.to_uppercase()));
        }
    }
    out.join(if spaces { " " } else { "" })
}

impl Name {
    /// "Smith, J. A." (or "Smith, J.A." without `spaces`).
    #[must_use]
    pub fn family_initials(&self, spaces: bool) -> String {
        let i = initials(&self.given, true, spaces);
        if self.literal || i.is_empty() {
            self.family.clone()
        } else {
            format!("{}, {i}", self.family)
        }
    }

    /// "J. A. Smith".
    #[must_use]
    pub fn initials_family(&self) -> String {
        let i = initials(&self.given, true, true);
        if self.literal || i.is_empty() {
            self.family.clone()
        } else {
            format!("{i} {}", self.family)
        }
    }

    /// "Smith JA".
    #[must_use]
    pub fn vancouver(&self) -> String {
        let i = initials(&self.given, false, false);
        if self.literal || i.is_empty() {
            self.family.clone()
        } else {
            format!("{} {i}", self.family)
        }
    }

    /// "Smith, John A.".
    #[must_use]
    pub fn family_given(&self) -> String {
        if self.literal || self.given.is_empty() {
            self.family.clone()
        } else {
            format!("{}, {}", self.family, self.given)
        }
    }

    /// "John A. Smith".
    #[must_use]
    pub fn given_family(&self) -> String {
        if self.literal || self.given.is_empty() {
            self.family.clone()
        } else {
            format!("{} {}", self.given, self.family)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(s: &str) -> Name {
        parse(s).unwrap_or_else(|| panic!("{s} is a name"))
    }

    #[test]
    fn names_are_read_in_their_printed_forms() {
        assert_eq!(n("Smith, John A.").family, "Smith");
        assert_eq!(n("John A. Smith").given, "John A.");
        assert_eq!(n("Ludwig van Beethoven").family, "van Beethoven");
        assert_eq!(n("Smith JA").family_initials(true), "Smith, J. A.");
        assert_eq!(n("Jean-Pierre Sartre").initials_family(), "J.-P. Sartre");
        assert_eq!(n("John Andrew Smith").vancouver(), "Smith JA");
        assert_eq!(n("Smith, J.").family_initials(false), "Smith, J.");
        assert_eq!(n("Plato").family_given(), "Plato");
    }

    #[test]
    fn persian_names_and_organisations_are_kept_whole() {
        let p = n("علی رضایی");
        assert!(p.literal);
        assert_eq!(p.initials_family(), "علی رضایی");
        assert_eq!(p.vancouver(), "علی رضایی");
        let o = n("World Health Organization");
        assert_eq!(o.family_initials(true), "World Health Organization");
        // Latin letters with marks are Latin.
        assert!(!n("José Núñez").literal);
        assert!(!n("Nguyễn Văn An").literal);
    }
}
