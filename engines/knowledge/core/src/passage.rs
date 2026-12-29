//! Passages: a section's paragraphs gathered into pieces of about 700 characters, its tables cut
//! between rows, each located on its pages and given a kind (KNO.2,
//! `docs/design/smart-passages-2026-12-23.md`).

use ep_knowledge_contract::{PaperId, Passage, PassageKind, Role};
use ep_text::abbreviations;

use crate::blocks::{Unit, UnitKind};
use crate::locate::{PageChars, locate, locate_parts, quads};

/// About this many characters in a passage; no paragraph is cut before the least, and none goes
/// on over the most.
pub const SIZE: usize = 700;
const LEAST: usize = 400;
const MOST: usize = 1000;
/// A rest shorter than this is added to the passage before it.
const REST: usize = 200;
/// Tokens the search model reads of a passage, with room for the marks around it.
const TOKENS: usize = 480;
/// Characters of a sentence too short to be repeated.
const LONE: usize = 12;
/// Words of a piece of a passage looked for by itself.
const PIECE: usize = 12;
/// Longest caption and header repeated before a part of a table (characters).
const LEAD: usize = 400;

/// A section of the paper: its sentences and tables.
#[derive(Debug, Clone)]
pub struct Section {
    /// `s<n>`, as in the digest.
    pub id: String,
    /// Heading.
    pub title: String,
    /// Role.
    pub role: Role,
    /// In order.
    pub units: Vec<Unit>,
}

/// About how many tokens a search model makes of a text, rather too many than too few: a word of
/// up to six letters is one, digits go by two, each sign and each letter of a script without
/// spaces is one.
#[must_use]
pub fn tokens(text: &str) -> usize {
    let mut n = 0;
    let (mut letters, mut digits) = (0usize, 0usize);
    for c in text.chars().chain([' ']) {
        let plain = c.is_alphabetic() && (c as u32) < 0x0900;
        if !plain && letters > 0 {
            n += letters.div_ceil(6);
            letters = 0;
        }
        if !c.is_ascii_digit() && digits > 0 {
            n += digits.div_ceil(2);
            digits = 0;
        }
        if plain {
            // Letters other than those of English are taken apart sooner.
            letters += if c.is_ascii() { 1 } else { 3 };
        } else if c.is_ascii_digit() {
            digits += 1;
        } else if !c.is_whitespace() {
            n += 1;
        }
    }
    n
}

/// Units that make one passage, and what is repeated before a part of a table.
#[derive(Debug, Default, PartialEq)]
struct Group {
    units: Vec<Unit>,
    lead: Option<String>,
    table: bool,
}

fn chars(units: &[Unit]) -> usize {
    units.iter().map(|u| u.text.chars().count() + 1).sum()
}

fn all_tokens(units: &[Unit]) -> usize {
    units.iter().map(|u| tokens(&u.text)).sum()
}

/// The passages of a paper. Passages that cannot be located on their pages are left out.
#[must_use]
pub fn passages(paper: &PaperId, sections: &[Section], pages: &[PageChars<'_>]) -> Vec<Passage> {
    let mut out = vec![];
    // Placed as printed, kept with its broken words whole.
    let words = crate::hyphens::Words::of(pages.iter().map(|p| p.text));
    for s in sections {
        if matches!(s.role, Role::References) {
            continue;
        }
        for group in gather(&s.units) {
            let sentences: Vec<&str> = group.units.iter().map(|u| u.text.as_str()).collect();
            let text = sentences.join(" ");
            let from = group.units.iter().map(|u| u.page).min().unwrap_or(1);
            let to = group.units.iter().map(|u| u.page).max().unwrap_or(from);
            let window: Vec<PageChars<'_>> = pages
                .iter()
                .filter(|p| p.page + 1 >= from && p.page <= to + 1)
                .copied()
                .collect();
            // In its own words, in parts where a caption or a footnote stands in a sentence.
            let place = |t: &str, page: u32| {
                locate_parts(&window, t, Some(page)).or_else(|| locate(&window, t, Some(page)))
            };
            let mut spans = place(&text, from).map(|f| f.spans).unwrap_or_default();
            if spans.is_empty() {
                // Not as a whole, on a page of code and tables: the places of its pieces.
                let words: Vec<&str> = text.split(' ').collect();
                let each = words
                    .chunks(PIECE)
                    .filter_map(|w| place(&w.join(" "), from));
                spans = each.flat_map(|f| f.spans).collect();
            }
            let q: Vec<_> = spans
                .iter()
                .flat_map(|&(pi, a, e)| quads(&window[pi], a, e))
                .collect();
            if q.is_empty() {
                continue;
            }
            let n = u32::try_from(out.len()).unwrap_or(u32::MAX);
            let first = q.iter().map(|q| q.page).min().unwrap_or(from);
            let last = q.iter().map(|q| q.page).max().unwrap_or(to);
            out.push(Passage {
                id: format!("{paper}/{n}"),
                paper: *paper,
                n,
                section: s.id.clone(),
                section_title: words.mend(&s.title),
                role: s.role,
                kind: kind_of(s.role, &sentences),
                pages: [first, last],
                text: words.mend(&text),
                quads: q,
                lead: group.lead,
                table: group.table,
            });
        }
    }
    out
}

/// The units of a section gathered: paragraphs together, each table by itself after the text it
/// stands in.
fn gather(units: &[Unit]) -> Vec<Group> {
    let mut out: Vec<Group> = vec![];
    let mut text: Vec<Unit> = vec![];
    let mut tables: Vec<Vec<Unit>> = vec![];
    for u in units {
        match u.kind {
            UnitKind::Sentence | UnitKind::Figure => {
                // A table waits for the end of the paragraph around it.
                if u.begins && !tables.is_empty() {
                    flush(&mut text, &mut tables, &mut out);
                }
                text.extend(fitting(u));
            }
            _ if u.begins || tables.is_empty() => tables.push(vec![u.clone()]),
            _ => tables
                .last_mut()
                .into_iter()
                .for_each(|t| t.push(u.clone())),
        }
    }
    flush(&mut text, &mut tables, &mut out);
    out
}

fn flush(text: &mut Vec<Unit>, tables: &mut Vec<Vec<Unit>>, out: &mut Vec<Group>) {
    let words = std::mem::take(text);
    let mut groups = paragraphs(&words);
    // A short text before a table goes to the text before it, when nothing stands between.
    if groups.len() == 1
        && chars(&groups[0]) < REST
        && let Some(prev) = out.last_mut().filter(|p| !p.table)
        && chars(&prev.units) + chars(&groups[0]) <= MOST
        && all_tokens(&prev.units) + all_tokens(&groups[0]) <= TOKENS
    {
        prev.units.append(&mut groups[0]);
        groups.clear();
    }
    out.extend(groups.into_iter().map(|units| Group {
        units,
        ..Group::default()
    }));
    for t in std::mem::take(tables) {
        out.extend(rows(&t));
    }
}

/// Paragraphs gathered to about [`SIZE`] characters. One that would go over [`MOST`] is cut between
/// two sentences, and the last of them is repeated; between whole paragraphs nothing is.
fn paragraphs(units: &[Unit]) -> Vec<Vec<Unit>> {
    // What is never cut: a sentence with the equation it leads to and what explains it.
    let mut atoms: Vec<Vec<Unit>> = vec![];
    for u in units {
        match atoms.last_mut() {
            Some(a)
                if u.bound
                    && chars(a) + u.text.chars().count() <= MOST
                    && all_tokens(a) + tokens(&u.text) <= TOKENS =>
            {
                a.push(u.clone());
            }
            _ => atoms.push(vec![u.clone()]),
        }
    }
    // How long the paragraph goes on from each atom.
    let mut rest = vec![0; atoms.len() + 1];
    for i in (0..atoms.len()).rev() {
        let ends = atoms.get(i + 1).is_none_or(|a| a[0].begins);
        rest[i] = chars(&atoms[i]) + if ends { 0 } else { rest[i + 1] };
    }
    let mut out: Vec<Vec<Unit>> = vec![];
    let mut cur: Vec<Unit> = vec![];
    let mut fresh = 0; // units of `cur` that are not repeated from the group before
    for (i, a) in atoms.iter().enumerate() {
        let len = chars(&cur);
        let whole = a[0].begins;
        let full = len + chars(a) > MOST && len >= LEAST
            || len + chars(a) > MOST + LEAST
            || all_tokens(&cur) + all_tokens(a) > TOKENS;
        let enough = if whole {
            len >= SIZE || len >= LEAST && len + rest[i] > MOST
        } else {
            len >= SIZE && len + rest[i] > MOST
        };
        if fresh > 0 && (full || enough) {
            let last = cur.last().cloned();
            out.push(std::mem::take(&mut cur));
            fresh = 0;
            if let Some(l) = last
                && !whole
                // Not the number of an equation, "(9)".
                && l.text.chars().count() > LONE
                && l.text.chars().count() < SIZE / 2
                && tokens(&l.text) + all_tokens(a) <= TOKENS
            {
                cur.push(l);
            }
        }
        cur.extend(a.iter().cloned());
        fresh += a.len();
    }
    if fresh > 0 {
        let new = cur.len() - fresh;
        match out.last_mut() {
            Some(prev)
                if chars(&cur[new..]) < REST
                    && chars(prev) + chars(&cur[new..]) <= MOST + REST
                    && all_tokens(prev) + all_tokens(&cur[new..]) <= TOKENS =>
            {
                prev.extend(cur.drain(new..));
            }
            _ => out.push(cur),
        }
    }
    out
}

/// A table cut between its rows. A part without the caption or the header is given them to be
/// read before it.
fn rows(units: &[Unit]) -> Vec<Group> {
    let of = |k: UnitKind| -> String {
        let all: Vec<&str> = units
            .iter()
            .filter(|u| u.kind == k)
            .map(|u| u.text.as_str())
            .collect();
        all.join(" ")
    };
    let (caption, header) = (of(UnitKind::Caption), of(UnitKind::Header));
    let given = tokens(&caption).min(LEAD / 2) + tokens(&header).min(LEAD / 2);
    let mut parts: Vec<Vec<Unit>> = vec![];
    let mut cur: Vec<Unit> = vec![];
    for u in units.iter().flat_map(fitting) {
        let len = chars(&cur) + u.text.chars().count();
        let row = cur.iter().any(|c| c.kind == UnitKind::Row);
        if row && (len > MOST || all_tokens(&cur) + tokens(&u.text) + given > TOKENS) {
            parts.push(std::mem::take(&mut cur));
        }
        cur.push(u);
    }
    match parts.last_mut() {
        Some(prev)
            if chars(&cur) < REST
                && all_tokens(prev) + all_tokens(&cur) + given <= TOKENS
                && chars(prev) + chars(&cur) <= MOST + REST =>
        {
            prev.append(&mut cur);
        }
        _ => parts.push(cur),
    }
    parts
        .into_iter()
        .map(|units| {
            let has = |k: UnitKind| units.iter().any(|u| u.kind == k);
            let mut lead: Vec<&str> = vec![];
            if !has(UnitKind::Caption) && !caption.is_empty() {
                lead.push(crate::head(&caption, LEAD / 2));
            }
            if !has(UnitKind::Header) && !header.is_empty() {
                lead.push(crate::head(&header, LEAD / 2));
            }
            Group {
                lead: (!lead.is_empty()).then(|| lead.join(" ")),
                table: true,
                units,
            }
        })
        .collect()
}

/// A unit in pieces the search model can read whole: cut after a semicolon, else a comma, else a
/// word.
fn fitting(u: &Unit) -> Vec<Unit> {
    let mut out = vec![];
    let mut rest = u.text.as_str();
    let room = TOKENS - LEAD / 4;
    while tokens(rest) > room {
        // The longest beginning that fits.
        let mut ends = rest.char_indices().filter(|(_, c)| c.is_whitespace());
        let mut fit = 0;
        let mut used = 0;
        let mut from = 0;
        for (i, _) in ends.by_ref() {
            used += tokens(&rest[from..i]);
            if used > room {
                break;
            }
            fit = i;
            from = i;
        }
        if fit == 0 {
            // One word without an end.
            fit = crate::head(rest, room).len();
        }
        let least = fit / 2;
        let cut = [';', ',']
            .iter()
            .find_map(|m| {
                rest[..fit]
                    .rfind(&format!("{m} "))
                    .filter(|k| *k > least)
                    .map(|k| k + 1)
            })
            .unwrap_or(fit);
        let (a, b) = rest.split_at(cut);
        out.push(Unit {
            text: a.trim().to_string(),
            begins: u.begins && out.is_empty(),
            bound: u.bound && out.is_empty(),
            ..u.clone()
        });
        rest = b.trim_start();
    }
    if !rest.is_empty() {
        out.push(Unit {
            text: rest.to_string(),
            begins: u.begins && out.is_empty(),
            bound: u.bound && out.is_empty(),
            ..u.clone()
        });
    }
    out
}

/// What a passage mostly does.
#[must_use]
pub fn kind_of(role: Role, sentences: &[&str]) -> PassageKind {
    if sentences.iter().any(|s| defines(s)) {
        return PassageKind::Definition;
    }
    match role {
        Role::Method | Role::Data => PassageKind::Method,
        Role::Results | Role::Discussion | Role::Conclusion => PassageKind::Result,
        _ if sentences.iter().any(|s| reports(s)) => PassageKind::Result,
        _ => PassageKind::Text,
    }
}

/// Phrases that define.
const DEFINING: [&str; 14] = [
    " is defined as ",
    " are defined as ",
    " is defined by ",
    "we define ",
    " denotes ",
    " denote ",
    " refers to ",
    " is called ",
    " are called ",
    " we call ",
    " is known as ",
    " stands for ",
    " is termed ",
    " is the term ",
];

/// Whether a sentence defines something.
#[must_use]
pub fn defines(sentence: &str) -> bool {
    let low = format!(" {} ", sentence.to_lowercase());
    DEFINING.iter().any(|p| low.contains(p))
        || low.trim_start().starts_with("let ") && low.contains(" be ")
        || !abbreviations::definitions(sentence).is_empty()
}

/// Whether a sentence defines `term` (the term stands in it, and it defines).
#[must_use]
pub fn defines_term(sentence: &str, term: &str) -> bool {
    let low = sentence.to_lowercase();
    let t = term.to_lowercase();
    if !low.contains(&t) {
        return false;
    }
    abbreviations::definitions(sentence).iter().any(|d| {
        d.long.to_lowercase() == t || abbreviations::key(&d.short) == abbreviations::key(term)
    }) || defines(sentence)
}

/// Words that report a measurement.
const REPORTING: [&str; 10] = [
    "achiev",
    "outperform",
    "improv",
    "reduc",
    "increas",
    "decreas",
    "accuracy",
    "error",
    "faster",
    "lower",
];

/// Whether a sentence reports a measured number.
#[must_use]
pub fn reports(sentence: &str) -> bool {
    let low = sentence.to_lowercase();
    low.chars().any(|c| c.is_ascii_digit())
        && (low.contains('%') || REPORTING.iter().any(|w| low.contains(w)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_follow_the_section_and_the_sentences() {
        assert_eq!(
            kind_of(
                Role::Introduction,
                &["The Reynolds number is defined as the ratio of forces."]
            ),
            PassageKind::Definition
        );
        assert_eq!(
            kind_of(Role::Method, &["We train for ten epochs."]),
            PassageKind::Method
        );
        assert_eq!(
            kind_of(Role::Introduction, &["Our model achieves 93.1% accuracy."]),
            PassageKind::Result
        );
        assert_eq!(
            kind_of(Role::Introduction, &["Heat flows."]),
            PassageKind::Text
        );
        assert!(defines_term("The net present value (NPV) counts.", "NPV"));
        assert!(defines_term(
            "PIV (particle image velocimetry) is used.",
            "PIV"
        ));
        assert!(defines("Hydrogen (H2) burns."));
        assert!(defines_term("Let x be the state vector.", "x"));
        assert!(!defines_term("The state vector grows.", "x vector"));
    }

    fn unit(text: &str, begins: bool) -> Unit {
        Unit {
            page: 1,
            text: text.into(),
            begins,
            ..Unit::default()
        }
    }

    #[test]
    fn a_long_paragraph_is_cut_between_sentences_and_the_last_is_repeated() {
        let s: Vec<Unit> = (0..12)
            .map(|i| unit(&format!("Sentence {i} {}.", "word ".repeat(20)), i == 0))
            .collect();
        let g = paragraphs(&s);
        assert!(g.len() >= 2);
        for w in g.windows(2) {
            assert_eq!(w[0].last(), w[1].first(), "overlap");
        }
        assert!(g.iter().all(|p| chars(p) <= MOST));
        let all: Vec<_> = g.concat();
        assert!(s.iter().all(|x| all.contains(x)), "nothing lost");
    }

    #[test]
    fn whole_paragraphs_stay_whole_and_nothing_is_repeated_between_them() {
        // Five paragraphs of three sentences, about 460 characters each.
        let s: Vec<Unit> = (0..15)
            .map(|i| unit(&format!("Sentence {i} {}.", "word ".repeat(28)), i % 3 == 0))
            .collect();
        let g = paragraphs(&s);
        assert!(g.iter().all(|p| p[0].begins), "{g:?}");
        assert_eq!(g.concat(), s);
    }

    #[test]
    fn an_equation_stays_with_what_explains_it() {
        let mut s: Vec<Unit> = (0..5)
            .map(|i| unit(&format!("Sentence {i} {}.", "word ".repeat(25)), i == 0))
            .collect();
        for t in ["E = mc2.", "Here, m is the mass of the body at rest."] {
            s.push(Unit {
                bound: true,
                ..unit(t, false)
            });
        }
        s.extend((5..10).map(|i| unit(&format!("Sentence {i} {}.", "word ".repeat(25)), false)));
        let g = paragraphs(&s);
        let with = g
            .iter()
            .find(|p| p.iter().any(|u| u.text.starts_with("E =")))
            .unwrap();
        assert!(with.iter().any(|u| u.text.starts_with("Sentence 4")));
        assert!(with.iter().any(|u| u.text.starts_with("Here")));
    }

    #[test]
    fn a_table_is_cut_between_rows_and_each_part_knows_its_header() {
        let of = |kind, text: &str| Unit {
            kind,
            ..unit(text, kind == UnitKind::Caption)
        };
        let mut t = vec![
            of(UnitKind::Caption, "Table 2. The errors."),
            of(UnitKind::Header, "Model Heat Burgers"),
        ];
        t.extend((0..60).map(|i| of(UnitKind::Row, &format!("Model{i} 0.{i} 0.1{i} 0.2{i}"))));
        let g = gather(&t);
        assert!(g.len() > 1);
        assert_eq!(g[0].lead, None);
        for p in &g[1..] {
            assert_eq!(
                p.lead.as_deref(),
                Some("Table 2. The errors. Model Heat Burgers")
            );
        }
        for p in &g {
            assert!(p.table && all_tokens(&p.units) <= TOKENS && chars(&p.units) <= MOST + REST);
        }
        let all: Vec<Unit> = g.into_iter().flat_map(|p| p.units).collect();
        assert_eq!(all, t);
    }

    #[test]
    fn what_the_search_model_cannot_read_whole_is_cut_in_two() {
        let long = format!(
            "{}; {}.",
            "alpha beta, gamma ".repeat(70),
            "delta epsilon ".repeat(90)
        );
        let f = fitting(&unit(&long, true));
        assert!(f.len() >= 2 && f.iter().all(|u| tokens(&u.text) <= TOKENS));
        assert!(f[0].begins && !f[1].begins);
        let joined: Vec<&str> = f.iter().map(|u| u.text.as_str()).collect();
        assert_eq!(joined.join(" "), crate::squash(&long));
        let one = "x".repeat(9000);
        assert!(
            fitting(&unit(&one, true))
                .iter()
                .all(|u| tokens(&u.text) <= TOKENS)
        );
    }
}
