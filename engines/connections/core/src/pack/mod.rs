//! Cutting a page into what a knowledge pack keeps (design §9.1, §9.8): sections with their
//! roles (§6), prose paragraphs, formulas, links and the relation sentences among them (§7).
//!
//! The same cut serves the pack builder and the personal pack (§9.4), so it is pure.

mod markup;
#[cfg(test)]
mod tests;

use ep_connections_contract::Relation;
use ep_connections_contract::pack::{PackSection, SectionRole};

pub use markup::title;

/// Paragraphs shorter than this many characters are left out (§9.2).
pub const MIN_PARAGRAPH_CHARS: usize = 120;

/// What [`cut`] found in a page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cut {
    /// Sections in order; the lead is the first.
    pub sections: Vec<PackSection>,
    /// Prose paragraphs of kept sections, long enough.
    pub paragraphs: Vec<CutParagraph>,
    /// Every formula of a kept section, in order.
    pub formulas: Vec<CutFormula>,
    /// Links from kept prose, each title once, with the relation a sentence states.
    pub links: Vec<CutLink>,
    /// The first sentence of the lead, whatever its paragraph's length: what the page says it is.
    pub first_sentence: Option<String>,
}

/// A prose paragraph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutParagraph {
    /// Index of its section.
    pub section: u16,
    /// Order within the section.
    pub order: u16,
    /// Plain text.
    pub text: String,
}

/// A formula.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutFormula {
    /// Index of its section.
    pub section: u16,
    /// LaTeX as written.
    pub latex: String,
}

/// A link to another page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutLink {
    /// Title linked to.
    pub to: String,
    /// The relation a sentence states between this page and that one.
    pub relation: Option<Relation>,
    /// That sentence, word for word as in the paragraph.
    pub sentence: Option<String>,
}

impl Cut {
    /// Whether a kept section is a formulation or an algorithm (§9.2's second rule).
    #[must_use]
    pub fn has_method_section(&self) -> bool {
        self.sections
            .iter()
            .any(|s| s.kept && matches!(s.role, SectionRole::Formulation | SectionRole::Algorithm))
    }
}

/// The role of a section by its heading (§6).
#[must_use]
pub fn role_of(heading: &str) -> SectionRole {
    let h = heading.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| h.contains(w));
    if any(&[
        "history",
        "reference",
        "external link",
        "further reading",
        "notes",
        "bibliography",
        "software",
        "implementation",
        "see also",
        "sources",
        "citation",
        "footnote",
        "gallery",
        "literature",
        "libraries",
        "packages",
    ]) {
        SectionRole::Skipped
    } else if any(&[
        "relation",
        "related",
        "variant",
        "generaliz",
        "generalis",
        "special case",
        "comparison",
        "connection",
        "extension",
        "equivalence",
    ]) {
        SectionRole::Relations
    } else if any(&["application", "uses", "usage", "used in", "use in"]) {
        SectionRole::Uses
    } else if any(&[
        "algorithm",
        "method",
        "procedure",
        "computation",
        "computing",
        "steps",
        "pseudocode",
        "numerical",
        "solution",
        "solving",
        "implementation details",
        "how it works",
    ]) {
        SectionRole::Algorithm
    } else if any(&[
        "definition",
        "formulation",
        "theory",
        "derivation",
        "statement",
        "mathematical",
        "equation",
        "model",
        "description",
        "overview",
        "formal",
    ]) {
        SectionRole::Formulation
    } else {
        SectionRole::Other
    }
}

/// The relation a sentence states about its subject and the first link after the phrase, when
/// no link comes before the phrase (so the subject is the page itself).
#[must_use]
pub fn relation_in(sentence: &str, links: &[(String, usize)]) -> Option<(Relation, String)> {
    const PHRASES: [(&str, Relation); 17] = [
        ("special case of", Relation::SpecialCaseOf),
        ("particular case of", Relation::SpecialCaseOf),
        ("reduces to", Relation::GeneralisationOf),
        ("generalization of", Relation::GeneralisationOf),
        ("generalisation of", Relation::GeneralisationOf),
        ("generalizes", Relation::GeneralisationOf),
        ("generalises", Relation::GeneralisationOf),
        ("extension of", Relation::GeneralisationOf),
        ("equivalent to", Relation::Equivalent),
        ("also known as", Relation::Equivalent),
        ("identical to", Relation::Equivalent),
        ("the same as", Relation::Equivalent),
        ("also called", Relation::Equivalent),
        ("variant of", Relation::VariantOf),
        ("variation of", Relation::VariantOf),
        ("modification of", Relation::VariantOf),
        ("closely related to", Relation::SameFamily),
    ];
    let lower = sentence.to_lowercase();
    let (at, relation) = PHRASES
        .iter()
        .filter_map(|(p, r)| lower.find(p).map(|i| (i, *r)))
        .min_by_key(|(i, _)| *i)?;
    if links.iter().any(|(_, start)| *start < at) {
        return None;
    }
    links
        .iter()
        .find(|(_, start)| *start > at)
        .map(|(to, _)| (relation, to.clone()))
}

/// Sentences of a paragraph with where each starts (byte offset).
fn sentences(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = 0;
    let b = text.as_bytes();
    for (i, c) in text.char_indices() {
        let end = matches!(c, '.' | '?' | '!')
            && b.get(i + 1) == Some(&b' ')
            && b.get(i + 2).is_some_and(u8::is_ascii_uppercase)
            // "e.g. Foo", "Fig. 2": not a sentence end.
            && !text[start..i].rsplit(' ').next().is_some_and(|w| w.len() <= 3 && w.contains('.'));
        if end {
            out.push((start, &text[start..=i]));
            start = i + 2;
        }
    }
    if start < text.len() {
        out.push((start, &text[start..]));
    }
    out
}

/// What a line is.
enum Line<'a> {
    Heading(usize, &'a str),
    Blank,
    Prose(&'a str),
    /// A display formula (an indented line that is only formulas).
    Display(&'a str),
    /// Lists, indents, files, magic words: not prose.
    Other,
}

fn kind(line: &str) -> Line<'_> {
    let t = line.trim();
    if t.is_empty() {
        return Line::Blank;
    }
    let level = t.chars().take_while(|&c| c == '=').count();
    if level >= 2 && t.ends_with(&"=".repeat(level)) && t.len() > 2 * level {
        return Line::Heading(level, t[level..t.len() - level].trim());
    }
    let first = t.chars().next().unwrap_or(' ');
    if matches!(first, ':' | '*' | '#' | ';') {
        let body = t.trim_start_matches([':', '*', '#', ';']).trim();
        let only_formulas = body.starts_with(markup::FORMULA_OPEN)
            && body.split(markup::FORMULA_CLOSE).all(|p| {
                p.trim().trim_matches([',', '.', ';']).is_empty()
                    || p.trim().starts_with(markup::FORMULA_OPEN)
            });
        return if first == ':' && only_formulas {
            Line::Display(body)
        } else {
            Line::Other
        };
    }
    let lower = t.to_lowercase();
    if line.starts_with(' ')
        || lower.starts_with("[[file:")
        || lower.starts_with("[[image:")
        || lower.starts_with("[[category:")
        || (t.starts_with("__") && t.ends_with("__"))
        || t.starts_with('|')
        || t.starts_with('!')
    {
        return Line::Other;
    }
    Line::Prose(t)
}

/// Cut a page's wikitext. Paragraphs shorter than `min_chars` are left out.
#[must_use]
pub fn cut(wikitext: &str, min_chars: usize) -> Cut {
    let (text, formulas) = markup::clean(wikitext);
    let mut out = Cut {
        sections: vec![PackSection {
            title: String::new(),
            level: 1,
            role: SectionRole::Lead,
            kept: true,
        }],
        ..Cut::default()
    };
    let mut block: Vec<&str> = Vec::new();
    let mut order: u16 = 0;
    let mut skipped_under: Option<usize> = None;
    let mut links: Vec<CutLink> = Vec::new();
    for line in text.lines().chain(std::iter::once("")) {
        let k = kind(line);
        if !matches!(k, Line::Prose(_)) && !block.is_empty() {
            let section = u16::try_from(out.sections.len() - 1).unwrap_or(u16::MAX);
            if out.sections.last().is_some_and(|s| s.kept) {
                paragraph(
                    &block.join(" "),
                    &formulas,
                    section,
                    &mut order,
                    min_chars,
                    &mut out,
                    &mut links,
                );
            }
            block.clear();
        }
        match k {
            Line::Heading(level, heading) => {
                let (name, _, _) = markup::plain(heading, &formulas);
                if skipped_under.is_some_and(|l| level <= l) {
                    skipped_under = None;
                }
                let role = if skipped_under.is_some() {
                    SectionRole::Skipped
                } else {
                    role_of(&name)
                };
                if role == SectionRole::Skipped && skipped_under.is_none() {
                    skipped_under = Some(level);
                }
                out.sections.push(PackSection {
                    title: name,
                    level: u8::try_from(level).unwrap_or(u8::MAX),
                    role,
                    kept: role != SectionRole::Skipped,
                });
                order = 0;
            }
            Line::Prose(t) => block.push(t),
            Line::Display(body) if out.sections.last().is_some_and(|s| s.kept) => {
                let section = u16::try_from(out.sections.len() - 1).unwrap_or(u16::MAX);
                let (_, _, used) = markup::plain(body, &formulas);
                for i in used {
                    if let Some(latex) = formulas.get(i) {
                        out.formulas.push(CutFormula {
                            section,
                            latex: latex.clone(),
                        });
                    }
                }
            }
            Line::Display(_) | Line::Blank | Line::Other => {}
        }
    }
    out.links = links;
    out
}

/// One prose block: its formulas, links and relation sentences, and the paragraph when long
/// enough.
fn paragraph(
    raw: &str,
    formulas: &[String],
    section: u16,
    order: &mut u16,
    min_chars: usize,
    out: &mut Cut,
    links: &mut Vec<CutLink>,
) {
    let (text, found, used) = markup::plain(raw, formulas);
    for i in used {
        if let Some(latex) = formulas.get(i) {
            out.formulas.push(CutFormula {
                section,
                latex: latex.clone(),
            });
        }
    }
    for (start, sentence) in sentences(&text) {
        let end = start + sentence.len();
        let inside: Vec<(String, usize)> = found
            .iter()
            .filter(|l| l.at.start >= start && l.at.start < end)
            .map(|l| (l.to.clone(), l.at.start - start))
            .collect();
        if let Some((relation, to)) = relation_in(sentence, &inside) {
            match links.iter_mut().find(|l| l.to == to) {
                Some(l) if l.relation.is_none() => {
                    l.relation = Some(relation);
                    l.sentence = Some(sentence.to_owned());
                }
                Some(_) => {}
                None => links.push(CutLink {
                    to,
                    relation: Some(relation),
                    sentence: Some(sentence.to_owned()),
                }),
            }
        }
    }
    for l in found {
        if !links.iter().any(|k| k.to == l.to) {
            links.push(CutLink {
                to: l.to,
                relation: None,
                sentence: None,
            });
        }
    }
    if section == 0 && out.first_sentence.is_none() {
        out.first_sentence = sentences(&text).first().map(|(_, s)| (*s).to_owned());
    }
    if text.chars().count() >= min_chars {
        out.paragraphs.push(CutParagraph {
            section,
            order: *order,
            text,
        });
        *order = order.saturating_add(1);
    }
}
