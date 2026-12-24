//! Whether a found work is the one a printed reference names. A wrong link is worse than none:
//! the title must stand in the entry (or be all but the same as the one read from it), and an
//! author and the year must agree. An entry printed without a title is known by its author, year,
//! volume and first page.

use ep_knowledge_contract::Work;
use serde_json::Value;
use unicode_normalization::char::is_combining_mark;

/// A found work, with where it was printed.
#[derive(Debug, Clone, Default)]
pub struct Candidate {
    /// The work.
    pub work: Work,
    /// Volume.
    pub volume: Option<String>,
    /// First page or article number.
    pub page: Option<String>,
    /// A preprint's record.
    pub preprint: bool,
}

impl From<Work> for Candidate {
    fn from(work: Work) -> Self {
        Self {
            work,
            ..Self::default()
        }
    }
}

/// Crossref's items with where each was printed.
#[must_use]
pub fn crossref(v: &Value) -> Vec<Candidate> {
    v["message"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| {
            let page = x["page"].as_str().or_else(|| x["article-number"].as_str());
            Some(Candidate {
                work: crate::parse::crossref(x)?,
                volume: x["volume"].as_str().map(str::to_string),
                page: page
                    .and_then(|p| p.split(['-', '–', ',']).next())
                    .map(|p| p.trim().to_string()),
                preprint: x["type"].as_str() == Some("posted-content"),
            })
        })
        .collect()
}

/// A word of a text, folded, with where it ends.
struct Word {
    text: String,
    from: usize,
    to: usize,
}

/// Lower case, without accents, markup or anything but letters and digits.
fn fold(s: &str) -> String {
    ep_text::fold(s)
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn words(s: &str) -> Vec<Word> {
    let mut out: Vec<Word> = vec![];
    let mut from = None;
    for (i, c) in s.char_indices().chain([(s.len(), ' ')]) {
        if c.is_alphanumeric() || is_combining_mark(c) {
            from.get_or_insert(i);
        } else if let Some(a) = from.take() {
            let text = fold(&s[a..i]);
            if !text.is_empty() {
                out.push(Word {
                    text,
                    from: a,
                    to: i,
                });
            }
        }
    }
    out
}

/// Without the markup sources put in titles: "CO<sub>2</sub>".
fn plain(title: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for (i, c) in title.char_indices() {
        match c {
            '<' if title[i + 1..].starts_with(|c: char| c == '/' || c.is_ascii_alphabetic()) => {
                tag = true;
            }
            '>' if tag => tag = false,
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// How much two titles are the same, 0 to 1: the pairs of letters they share.
#[must_use]
pub fn likeness(a: &str, b: &str) -> f32 {
    let pairs = |s: &str| -> Vec<(char, char)> {
        let c: Vec<char> = fold(&plain(s)).chars().collect();
        c.windows(2).map(|w| (w[0], w[1])).collect()
    };
    let (a, mut b) = (pairs(a), pairs(b));
    let all = a.len() + b.len();
    if all == 0 {
        return 0.0;
    }
    let shared = a
        .iter()
        .filter(|p| {
            b.iter()
                .position(|q| q == *p)
                .map(|i| b.swap_remove(i))
                .is_some()
        })
        .count();
    #[allow(clippy::cast_precision_loss)]
    {
        2.0 * shared as f32 / all as f32
    }
}

/// The numbers and part numbers of a title: "Part II" is not "Part I", "55-2010" not "55-2013".
fn numbers(title: &str) -> Vec<String> {
    words(title)
        .into_iter()
        .map(|w| w.text)
        .filter(|w| {
            w.chars().any(|c| c.is_ascii_digit())
                || matches!(w.as_str(), "ii" | "iii" | "iv" | "vi")
        })
        .collect()
}

/// Whether a whole title stands in the entry, bounded by something that ends a title.
fn stands_in(title: &str, entry: &str, in_entry: &[Word]) -> bool {
    let wanted = fold(title);
    if wanted.chars().count() < 12 {
        return false;
    }
    (0..in_entry.len()).any(|i| {
        let mut left = wanted.as_str();
        for w in &in_entry[i..] {
            let Some(rest) = left.strip_prefix(w.text.as_str()) else {
                return false;
            };
            left = rest;
            if left.is_empty() {
                let next = entry[w.to..].trim_start().chars().next();
                let before = entry[..in_entry[i].from].trim_end().chars().next_back();
                return next.is_none_or(|c| !c.is_alphanumeric() && c != '-')
                    && before.is_none_or(|c| !c.is_alphabetic() && c != '-');
            }
        }
        false
    })
}

/// Whether one of an author's names stands in the entry (the family name first of all).
fn named(author: &str, in_entry: &[Word]) -> bool {
    let names = words(author);
    let has = |n: &str| in_entry.iter().any(|w| w.text == n);
    let Some(last) = names.last() else {
        return false;
    };
    // "García-Sánchez", and a name the text layer broke in two.
    has(&last.text)
        || names
            .iter()
            .any(|n| n.text.chars().count() >= 4 && has(&n.text))
        || last.text.chars().count() >= 5 && {
            let run: String = in_entry.iter().map(|w| w.text.as_str()).collect();
            run.contains(&last.text)
        }
}

/// A printed reference, as far as it was read.
#[derive(Debug, Clone, Copy)]
pub struct Printed<'a> {
    /// The whole entry.
    pub entry: &'a str,
    /// Its title.
    pub title: Option<&'a str>,
    /// Its year.
    pub year: Option<u32>,
}

/// How well a candidate fits, or `None` when it is not the work named. Larger is better.
fn fit(printed: Printed<'_>, c: &Candidate, in_entry: &[Word]) -> Option<(u8, u8, u8, u8)> {
    let work = &c.work;
    let has = |n: &Option<String>| {
        n.as_deref()
            .map(fold)
            .is_some_and(|n| !n.is_empty() && in_entry.iter().any(|w| w.text == n))
    };
    let first = work.authors.first().is_some_and(|a| named(a, in_entry));
    let authors = work
        .authors
        .iter()
        .take(6)
        .filter(|a| named(a, in_entry))
        .count();
    let apart = match (printed.year, work.year) {
        (Some(a), Some(b)) => Some(a.abs_diff(b)),
        _ => None,
    };
    let place = has(&c.volume) && has(&c.page);

    let title = plain(&work.title);
    let same_numbers = {
        let read = printed.title.map(numbers);
        numbers(&title)
            .iter()
            .all(|n| in_entry.iter().any(|w| w.text == *n))
            && read.is_none_or(|l| {
                let found = numbers(&title);
                l.iter().all(|n| found.contains(n))
            })
    };
    let whole = stands_in(&title, printed.entry, in_entry);
    let alike = printed.title.map_or(0.0, |t| likeness(t, &title));
    // A title that is the start of a longer one names another work, unless a stop follows it.
    let shorter = printed
        .title
        .is_some_and(|t| fold(&title).len() * 2 < fold(t).len());
    let titled = alike >= 0.93 && same_numbers || whole && !shorter;

    let known = if work.authors.is_empty() {
        // No author to compare: the title must be long enough to be one work's only.
        words(&title).len() >= 5
    } else {
        first || authors >= 2
    };
    let year = match apart {
        None => true,
        Some(d) if d <= 1 => true,
        // A preprint printed later in a journal: the same title and authors.
        Some(d) => d <= 3 && authors >= 2 && (alike >= 0.98 || whole),
    };
    let by_title = titled && known && year;
    let by_place = place && first && apart == Some(0) && printed.title.is_none_or(|_| alike >= 0.6);
    if !by_title && !by_place {
        return None;
    }
    let near = 3 - u8::try_from(apart.unwrap_or(1).min(3)).unwrap_or(3);
    let printed_as_preprint = {
        let t = printed.entry.to_lowercase();
        t.contains("arxiv") || t.contains("preprint") || t.contains("biorxiv")
    };
    Some((
        u8::from(place),
        near,
        u8::from(c.preprint == printed_as_preprint),
        u8::from(alike >= 0.98 || whole),
    ))
}

/// The candidate that is the work named, if one is.
#[must_use]
pub fn best(p: Printed<'_>, from: Vec<Candidate>) -> Option<Work> {
    let in_entry = words(p.entry);
    let mut out: Option<((u8, u8, u8, u8), Work)> = None;
    for c in from {
        if let Some(f) = fit(p, &c, &in_entry)
            && out.as_ref().is_none_or(|(b, _)| f > *b)
        {
            out = Some((f, c.work));
        }
    }
    out.map(|(_, w)| w)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work(title: &str, authors: &[&str], year: u32) -> Candidate {
        Work {
            title: title.into(),
            authors: authors.iter().map(ToString::to_string).collect(),
            year: Some(year),
            ..Work::default()
        }
        .into()
    }

    fn found(entry: &str, title: Option<&str>, year: u32, c: Candidate) -> bool {
        let p = Printed {
            entry,
            title,
            year: Some(year),
        };
        best(p, vec![c]).is_some()
    }

    #[test]
    fn the_work_named_is_taken_and_one_like_it_is_not() {
        let e = "[3] F. Bahlke, M. Müller. Turbulent flows over rough walls, Part II. J. Fluid Mech. 12, 45 (2019)";
        let t = Some("Turbulent flows over rough walls, Part II");
        let by = ["Fabian Bahlke", "Maria Muller"];
        assert!(found(
            e,
            t,
            2019,
            work("Turbulent flows over rough walls, Part II", &by, 2019)
        ));
        // Another part, a shorter title, other authors, another year.
        assert!(!found(
            e,
            t,
            2019,
            work("Turbulent flows over rough walls, Part I", &by, 2019)
        ));
        assert!(!found(e, t, 2019, work("Turbulent flows", &by, 2019)));
        assert!(!found(
            e,
            t,
            2019,
            work(
                "Turbulent flows over rough walls, Part II",
                &["A. Other"],
                2019
            )
        ));
        assert!(!found(
            e,
            t,
            2019,
            work("Turbulent flows over rough walls, Part II", &by, 2008)
        ));
    }

    #[test]
    fn a_title_read_wrong_or_broken_by_the_text_layer_is_still_found() {
        let e = "Hosseini SA, Safari H. Lattice- Boltzmann modelling of non- premixed combustion. Combust. Flame 2019";
        let c = work(
            "Lattice-Boltzmann modelling of non-premixed combustion",
            &["S. A. Hosseini"],
            2019,
        );
        assert!(found(e, Some("Boltzmann modelling of"), 2019, c.clone()));
        assert!(found(e, None, 2019, c));
    }

    #[test]
    fn a_preprint_printed_later_is_the_same_work() {
        let e = "Kingma, D. P. and Ba, J. Adam: A method for stochastic optimization. arXiv, 2014";
        let c = work(
            "Adam: A Method for Stochastic Optimization",
            &["Diederik P. Kingma", "Jimmy Ba"],
            2017,
        );
        assert!(found(
            e,
            Some("Adam: A method for stochastic optimization"),
            2014,
            c
        ));
    }

    #[test]
    fn an_entry_without_a_title_is_known_by_where_it_was_printed() {
        let e = "Launder B E and Spalding D B 1974 Comput. Methods Appl. Mech. Eng. 3 269";
        let mut c = work(
            "The numerical computation of turbulent flows",
            &["B.E. Launder", "D.B. Spalding"],
            1974,
        );
        assert!(!found(e, None, 1974, c.clone()));
        c.volume = Some("3".into());
        c.page = Some("269".into());
        assert!(found(e, None, 1974, c.clone()));
        c.page = Some("270".into());
        assert!(!found(e, None, 1974, c));
    }
}
