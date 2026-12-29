//! The paper's own methods as a local model reads them (design §20.8): one call per paper over
//! its abstract and the start of its method part. Code decides what is kept: a name must stand
//! in its quote, and the quote word for word in one paragraph of the paper. What is kept joins
//! the profile as the paper saying the method is its own.

use ep_connections_contract::profile::{Mention, ParagraphRole, Profile};

use crate::card::found;
use crate::names;

/// Words of the paper the model is given, about.
const READ_WORDS: usize = 1500;

/// The most methods kept from one answer.
const MOST: usize = 6;

/// The answer's JSON schema.
pub const SCHEMA: &str = r#"{"type":"object","properties":{"methods":{"type":"array","maxItems":6,"items":{"type":"object","properties":{"name":{"type":"string"},"quote":{"type":"string"}},"required":["name","quote"]}}},"required":["methods"]}"#;

/// The user message and the data: the paper's title, its abstract, then its method part.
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

/// Is there anything to read? A paper with no abstract and no method part is not asked.
#[must_use]
pub fn worth_asking(p: &Profile) -> bool {
    p.paragraphs
        .iter()
        .any(|x| matches!(x.role, ParagraphRole::Abstract | ParagraphRole::Method))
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
                own: true,
            },
        );
        taken += 1;
    }
    taken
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
