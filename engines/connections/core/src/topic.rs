//! A name and one line for a group of papers on the map, written by a model from the papers' own
//! words. The model never decides which papers belong together, and a group has a name without it.

use std::collections::{BTreeMap, BTreeSet};

use ep_connections_contract::PaperId;
use ep_connections_contract::profile::Profile;
use ep_connections_contract::work::{LibraryMap, MapField};

use crate::map::{generic, keyed_words, len, opening_text, sub};

/// Papers of a group the model reads: those nearest its centre.
const TOLD: usize = 3;
/// Characters of the opening of each.
const EACH: usize = 900;
/// Groups beside it that the model is told of.
const BESIDE: usize = 4;
/// The longest name, in characters and in words, and the longest line.
const NAME: usize = 60;
const NAME_WORDS: usize = 7;
const LINE: usize = 240;

/// The form of an answer.
pub const SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "name": { "type": "string", "maxLength": 60 },
    "about": { "type": "string", "maxLength": 240 }
  },
  "required": ["name", "about"],
  "additionalProperties": false
}"#;

/// What a model wrote of a group, checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    /// Its name.
    pub name: String,
    /// One line on what its papers are about.
    pub about: Option<String>,
}

/// A group a model may name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Topic {
    /// All its papers, sorted: the group is the same while these are.
    pub papers: Vec<PaperId>,
    /// Those the model reads.
    pub told: Vec<PaperId>,
    /// The names of the groups beside it, each with its papers.
    pub beside: Vec<(String, Vec<PaperId>)>,
}

/// Every level of a map, the broad one first.
fn levels(m: &LibraryMap) -> impl Iterator<Item = &Vec<MapField>> {
    std::iter::once(&m.fields).chain(m.finer.iter().map(|l| &l.fields))
}

/// The papers of a group, sorted.
#[must_use]
pub fn members(m: &LibraryMap, f: &MapField) -> Vec<PaperId> {
    let mut v: Vec<PaperId> = f
        .papers
        .iter()
        .filter_map(|&i| m.papers.get(i).map(|p| p.paper))
        .collect();
    v.sort_unstable();
    v
}

/// The groups of a map, each once whatever the levels it is on.
#[must_use]
pub fn topics(m: &LibraryMap) -> Vec<Topic> {
    let wide = |a: [f32; 3]| a.map(f64::from);
    let apart = |a: [f32; 3], b: [f32; 3]| len(sub(wide(a), wide(b)));
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for fields in levels(m) {
        for (at, f) in fields.iter().enumerate() {
            let papers = members(m, f);
            if !seen.insert(papers.clone()) {
                continue;
            }
            let mut near: Vec<(f64, PaperId)> = f
                .papers
                .iter()
                .filter_map(|&i| m.papers.get(i))
                .map(|p| (apart(p.at, f.centre), p.paper))
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            let mut beside: Vec<(f64, &MapField)> = fields
                .iter()
                .enumerate()
                .filter(|(i, x)| *i != at && x.name != "—")
                .map(|(_, x)| (apart(x.centre, f.centre), x))
                .collect();
            beside.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
            out.push(Topic {
                papers,
                told: near.into_iter().take(TOLD).map(|(_, p)| p).collect(),
                beside: beside
                    .into_iter()
                    .take(BESIDE)
                    .map(|(_, x)| (x.name.clone(), members(m, x)))
                    .collect(),
            });
        }
    }
    out
}

/// The question about a group, and its data.
#[must_use]
pub fn prompt(told: &[&Profile], beside: &[&str]) -> (String, String) {
    let mut user = "Name the group these papers belong to.".to_owned();
    if !beside.is_empty() {
        user.push_str(" The groups beside it are called: ");
        user.push_str(&beside.join("; "));
        user.push('.');
    }
    let data = told
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let title = p.title.as_deref().unwrap_or("Without a title");
            let opening = ep_text::squash(&opening_text(p));
            format!(
                "[paper {}] {title}\n{}",
                i + 1,
                ep_text::head(&opening, EACH)
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    (user, data)
}

/// The telling words of a text, by their keys.
fn words(text: &str) -> BTreeSet<String> {
    keyed_words(text)
        .into_iter()
        .flatten()
        .map(|w| w.0)
        .collect()
}

/// What a model answered, when it is made of the words of the group's papers: every telling word
/// of the name, and most of those of the line. `papers` are all papers of the group; `others` the
/// names of the other groups. No name: `None`; a line that fails is left out.
#[must_use]
pub fn checked(name: &str, about: &str, papers: &[&Profile], others: &[&str]) -> Option<Named> {
    let source = papers
        .iter()
        .map(|p| format!("{} . {}", p.title.as_deref().unwrap_or(""), opening_text(p)))
        .collect::<Vec<_>>()
        .join(" . ");
    let there = words(&source);
    let name = ep_text::squash(name);
    let name = name.trim_matches(|c: char| c.is_whitespace() || ".,;:\"'“”*".contains(c));
    let own = words(name);
    let good = !own.is_empty()
        && own.is_subset(&there)
        && name.chars().count() <= NAME
        && name.split_whitespace().count() <= NAME_WORDS
        && !generic(name)
        && ep_text::numbers::missing(name, &source).is_empty()
        && !others
            .iter()
            .any(|o| o.to_lowercase() == name.to_lowercase());
    if !good {
        return None;
    }
    let line = ep_text::squash(about);
    let said = words(&line);
    let found = said.intersection(&there).count();
    let holds = !said.is_empty()
        && found * 10 >= said.len() * 7
        && line.chars().count() <= LINE
        && ep_text::numbers::missing(&line, &source).is_empty();
    let mut name = name.to_owned();
    if let Some(first) = name.get(..1) {
        let upper = first.to_uppercase();
        name.replace_range(..1, &upper);
    }
    Some(Named {
        name,
        about: holds.then_some(line),
    })
}

/// Put the names a model gave on a map, by the papers of a group. A name two groups would have
/// stays with the first.
pub fn put(m: &mut LibraryMap, names: &BTreeMap<Vec<PaperId>, Named>) {
    let keys: Vec<Vec<Vec<PaperId>>> = levels(m)
        .map(|fields| fields.iter().map(|f| members(m, f)).collect())
        .collect();
    let mut taken: BTreeMap<String, Vec<PaperId>> = BTreeMap::new();
    for (f, key) in levels(m).flatten().zip(keys.iter().flatten()) {
        if !names.contains_key(key) {
            taken.insert(f.name.to_lowercase(), key.clone());
        }
    }
    let all = std::iter::once(&mut m.fields).chain(m.finer.iter_mut().map(|l| &mut l.fields));
    for (f, key) in all.flatten().zip(keys.into_iter().flatten()) {
        let Some(n) = names.get(&key) else { continue };
        let of = taken
            .entry(n.name.to_lowercase())
            .or_insert_with(|| key.clone());
        if *of == key {
            f.name.clone_from(&n.name);
            f.about.clone_from(&n.about);
            "model".clone_into(&mut f.named_by);
        }
    }
}

#[cfg(test)]
mod tests;
