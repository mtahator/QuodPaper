//! The methods of a paper as a model read them. Knowledge reads a paper once, section by section,
//! and says of each method it names whether the paper uses it ([`read`]); before that, Connections
//! asked a question of its own (design §20.8), whose kept answers still count ([`merge`]). Code
//! decides what is kept: a name must stand in its quote, and the quote word for word in one
//! paragraph of the paper.

use ep_connections_contract::profile::{Mention, ParagraphRole, Profile, SaidMethod, Usage};

use crate::card::found;
use crate::names;

/// Words of the paper the model is given, about.
const READ_WORDS: usize = 1500;

/// The most methods kept from one answer.
const MOST: usize = 6;

/// What was asked: the user message and the data (the paper's title, its abstract, then its method
/// part). Kept answers are found by it.
#[must_use]
pub fn prompt(p: &Profile) -> (String, String) {
    let user = format!(
        "Paper: {}. Which methods does it use or propose? Answer JSON only.",
        p.title.as_deref().unwrap_or("untitled")
    );
    let mut data = String::new();
    let mut words = 0usize;
    let parts = p
        .paragraphs
        .iter()
        .filter(|x| x.role == ParagraphRole::Abstract)
        .chain(
            p.paragraphs
                .iter()
                .filter(|x| x.role == ParagraphRole::Method),
        );
    for x in parts {
        if words >= READ_WORDS {
            break;
        }
        let w: Vec<&str> = x.text.split_whitespace().take(READ_WORDS - words).collect();
        words += w.len();
        data.push_str(&w.join(" "));
        data.push_str("\n\n");
    }
    (user, data)
}

/// One method of the answer: the name the model gave and the sentence it copied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    /// The name.
    pub name: String,
    /// The sentence.
    pub quote: String,
}

/// Does the quote hold the name (all its words, in order, each in singular or plural)?
fn holds_name(quote: &str, name: &str) -> bool {
    let n = names::spaced(&names::key(name));
    !n.trim().is_empty() && names::spaced(quote).contains(&n)
}

/// Take what passes the check into the profile; returns how many methods were taken. A method
/// the paper already names is raised to the paper's own (its abstract); a new one is added
/// with the paragraph its quote stands in.
pub fn merge(p: &mut Profile, answer: &[Said]) -> usize {
    let mut taken = 0;
    for s in answer.iter().take(MOST) {
        // An abbreviation is the method it stands for in this paper; one with several meanings
        // that the paper does not tell names none.
        let Some(name) = meant(p, s.name.trim()) else {
            continue;
        };
        let key = names::key(&name);
        if !names::holds(&s.name)
            || !holds_name(&s.quote, &s.name)
            || names::content(&key).is_empty()
            || crate::map::generic(&name)
        {
            continue;
        }
        let Some(at) = p.paragraphs.iter().find(|x| found(&x.text, &s.quote)) else {
            continue;
        };
        let (page, paragraph) = (at.pages[0], at.n);
        take(
            &mut p.mentions,
            Mention {
                name,
                key,
                short: None,
                page,
                paragraph,
                role: ParagraphRole::Abstract,
                quote: s.quote.trim().to_owned(),
                cites: Vec::new(),
                count: 1,
                usage: Usage::Used,
                own: true,
            },
        );
        taken += 1;
    }
    taken
}

/// The methods a model read in the sections of a paper, each once: used when one section says so,
/// only named when all do that name it.
#[must_use]
pub fn together(all: Vec<SaidMethod>) -> Vec<SaidMethod> {
    let mut out: Vec<SaidMethod> = Vec::new();
    for s in all {
        let key = names::key(&s.name);
        let Some(was) = out.iter_mut().find(|x| names::key(&x.name) == key) else {
            out.push(s);
            continue;
        };
        if was.usage != Usage::Used && s.usage != was.usage {
            if s.usage == Usage::Used {
                *was = s;
            } else {
                was.usage = Usage::Unclear;
            }
        }
    }
    out
}

/// Take what the model read ([`Profile::said`]) into the mentions. It settles what the paper's
/// words leave open; where it speaks against them, the method counts as not certain.
pub(crate) fn read(p: &mut Profile) {
    for s in p.said.clone().into_iter().flatten() {
        let Some(name) = meant(p, s.name.trim()) else {
            continue;
        };
        let key = names::key(&name);
        if !names::holds(&s.name)
            || !holds_name(&s.quote, &s.name)
            || names::content(&key).is_empty()
            || crate::map::generic(&name)
        {
            continue;
        }
        let Some(at) = p.paragraphs.iter().find(|x| found(&x.text, &s.quote)) else {
            continue;
        };
        let (page, paragraph, role) = (at.pages[0], at.n, at.role);
        if let Some(m) = p.mentions.iter_mut().find(|m| m.key == key) {
            match (m.usage, s.usage) {
                (Usage::Used, Usage::Mentioned) => m.usage = Usage::Unclear,
                (Usage::Unclear | Usage::Mentioned, Usage::Used) => {
                    m.usage = Usage::Used;
                    s.quote.trim().clone_into(&mut m.quote);
                    (m.page, m.paragraph) = (page, paragraph);
                }
                (Usage::Unclear, Usage::Mentioned) => m.usage = Usage::Mentioned,
                _ => {}
            }
        } else if s.usage == Usage::Used {
            p.mentions.push(Mention {
                name,
                key,
                short: None,
                page,
                paragraph,
                role,
                quote: s.quote.trim().to_owned(),
                cites: Vec::new(),
                count: 1,
                usage: Usage::Used,
                own: false,
            });
        }
    }
}

/// The name of a method said by its abbreviation alone, as this paper means it.
fn meant(p: &Profile, name: &str) -> Option<String> {
    use ep_text::abbreviations::{definable, key};
    let Some(short) = definable(name) else {
        return Some(name.to_owned());
    };
    let long = p.meanings.iter().find(|(s, _)| key(s) == key(&short));
    match long {
        Some((_, long)) => Some(long.clone()),
        None if ep_text::meanings::senses(&short).nth(1).is_some() => None,
        None => Some(name.to_owned()),
    }
}

/// Put a method the model decided is the paper's own among the mentions. Where the paper names
/// it already, the model's name, place and quote stand, and what code found of it (abbreviation,
/// cited entries, how often) stays.
pub(crate) fn take(mentions: &mut Vec<Mention>, mut own: Mention) {
    // One taken before the rules of today.
    if crate::map::generic(&own.name) {
        return;
    }
    if let Some(at) = mentions.iter().position(|m| m.key == own.key) {
        let found = mentions.remove(at);
        own.short = found.short.or(own.short);
        own.count = found.count.max(own.count);
        if !found.cites.is_empty() {
            own.cites = found.cites;
        }
    }
    mentions.push(own);
}

#[cfg(test)]
mod tests;
