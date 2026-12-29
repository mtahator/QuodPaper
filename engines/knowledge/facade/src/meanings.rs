//! What abbreviations stand for in a paper (docs/design/meanings-2026-12-23.md): what a person
//! said, else what the paper says, else what the words around them tell. Found once per file and
//! kept with the index; what a person said is kept with the paper, by Workspace.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use ep_bus::{CommandError, Cx};
use ep_knowledge_contract::{
    Meaning, MeaningFrom, MeaningsRequest, PaperId, Passage, Role, SetMeaning, errors,
};
use ep_text::abbreviations::{all, definable, faithful, key};
use ep_text::meanings::{self, Told, long_key, plain_to_all, which_written_in, written_in};
use ep_workspace_contract::PaperDigest;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::Knowledge;
use super::passages::Store;

/// Raised when they are found in another way: kept ones are then found again.
pub(crate) const VERSION: u32 = 2;
/// Characters of a paper's beginning taken as its title and abstract.
const HEADING: usize = 1500;
/// Most characters of what a person may say.
const LONGEST: usize = 120;
/// Abbreviations of a question looked at.
const ASKED: usize = 3;
/// Abbreviations of an answer looked at.
const ANSWERED: usize = 12;
/// Meanings of them searched for.
const MOST: usize = 4;

/// The meanings of one paper, as kept with the index.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct KeptMeanings {
    pub(crate) version: u32,
    /// Content hash of the file they were found in.
    pub(crate) file: String,
    found: Vec<Meaning>,
    /// Abbreviations nothing in the paper tells.
    unknown: Vec<String>,
}

/// The text of a paper, and where the passages stand in it.
pub(crate) fn text_of(passages: &[Passage]) -> (String, Vec<(usize, u32)>) {
    let (mut text, mut at) = (String::new(), vec![]);
    for p in passages.iter().filter(|p| {
        !matches!(
            p.role,
            Role::References | Role::Administrative | Role::Legal
        )
    }) {
        at.push((text.len(), p.pages[0]));
        text.push_str(&p.text);
        text.push('\n');
    }
    (text, at)
}

/// The meanings a paper's passages tell.
pub(crate) fn found_in(file: &str, passages: &[Passage]) -> KeptMeanings {
    let (text, at) = text_of(passages);
    let of = meanings::of_text(&text, ep_text::head(&text, HEADING), &[]);
    let page = |byte: usize| {
        let n = at.partition_point(|(from, _)| *from <= byte);
        n.checked_sub(1).map(|n| at[n].1)
    };
    KeptMeanings {
        version: VERSION,
        file: file.to_string(),
        unknown: meanings::unknown(&text, &of),
        found: of
            .into_iter()
            .map(|m| Meaning {
                page: page(m.at),
                short: m.short,
                long: m.long,
                field: m.field.map(str::to_string),
                from: match m.told {
                    Told::Text => MeaningFrom::Paper,
                    Told::Cues => MeaningFrom::Cues,
                },
            })
            .collect(),
    }
}

/// Written-out forms by abbreviation, as the papers of the index define them.
pub(crate) type Defined = BTreeMap<String, Vec<String>>;

/// What the papers of the index themselves define these abbreviations as.
pub(crate) fn defined(st: &Store, shorts: &[String]) -> Defined {
    let wanted: HashSet<String> = shorts.iter().map(|s| key(s)).collect();
    let mut out = Defined::new();
    if wanted.is_empty() {
        return out;
    }
    for k in st.all_meanings() {
        for m in k.found.iter().filter(|m| m.from == MeaningFrom::Paper) {
            let short = key(&m.short);
            if wanted.contains(&short) {
                let longs = out.entry(short).or_default();
                if !longs.iter().any(|l| long_key(l) == long_key(&m.long)) {
                    longs.push(m.long.clone());
                }
            }
        }
    }
    out
}

/// Which of the written-out forms stand in the text of a paper.
pub(crate) fn said_in(passages: &[Passage], longs: &[String]) -> Vec<bool> {
    which_written_in(&text_of(passages).0, longs)
}

/// The meanings, with those a person gave in the place of the others.
fn with_given(mut of: Vec<Meaning>, given: &BTreeMap<String, String>) -> Vec<Meaning> {
    for (short, long) in given {
        let page = of
            .iter()
            .find(|m| key(&m.short) == *short)
            .and_then(|m| m.page);
        of.retain(|m| key(&m.short) != *short);
        of.push(Meaning {
            short: short.clone(),
            long: long.clone(),
            field: None,
            from: MeaningFrom::Person,
            page,
        });
    }
    of
}

/// The papers of a search in which an abbreviation of the question has one meaning.
#[derive(Debug, Clone)]
pub(crate) struct Group {
    /// The question with the words the abbreviation stands for.
    pub(crate) query: String,
    /// "CFD: contract for difference".
    pub(crate) said: String,
    /// Those words alone.
    pub(crate) long: String,
    pub(crate) papers: HashSet<String>,
}

impl Knowledge {
    /// The paper of a request, by its id or its file.
    async fn paper_of(
        &self,
        cx: &Cx,
        paper: Option<PaperId>,
        file: Option<&str>,
    ) -> Result<PaperId, CommandError> {
        if let Some(p) = paper {
            return Ok(p);
        }
        let file = file.ok_or_else(|| CommandError::InvalidInput {
            message: "name the paper or its file".into(),
        })?;
        self.library(cx, None)
            .await?
            .into_iter()
            .find(|i| i.file.hash.to_string() == file)
            .and_then(|i| i.id.parse().ok())
            .ok_or_else(|| CommandError::failed(errors::NOT_INDEXED, "no paper with this file"))
    }

    /// What persons said, by paper and abbreviation.
    async fn given(
        &self,
        cx: &Cx,
        papers: Option<&[PaperId]>,
    ) -> Result<HashMap<String, BTreeMap<String, String>>, CommandError> {
        let kept: Vec<PaperDigest> = self
            .call(cx, "workspace.get_meanings", json!({ "papers": papers }))
            .await?;
        Ok(kept
            .into_iter()
            .filter_map(|k| Some((k.paper.to_string(), serde_json::from_value(k.data).ok()?)))
            .collect())
    }

    /// The meanings of a paper of the index; what only another paper defines counts when those
    /// very words stand in this one. `elsewhere`: what the papers define ([`defined`]), all of it or
    /// what a question asks for.
    pub(crate) fn meanings_in(st: &Store, paper: &str, elsewhere: &Defined) -> Vec<Meaning> {
        let Some(own) = st.meanings(paper) else {
            return vec![];
        };
        let mut of = own.found.clone();
        for short in &own.unknown {
            let Some(longs) = elsewhere.get(short) else {
                continue;
            };
            let mut here = longs
                .iter()
                .zip(st.says(paper, longs))
                .filter_map(|(long, says)| says.then_some(long));
            if let (Some(long), None) = (here.next(), here.next()) {
                of.push(Meaning {
                    short: short.clone(),
                    long: long.clone(),
                    field: None,
                    from: MeaningFrom::Paper,
                    page: None,
                });
            }
        }
        of
    }

    /// What the abbreviations of a paper stand for in it.
    ///
    /// # Errors
    /// No such paper, or an engine failed.
    pub async fn meanings(
        &self,
        cx: &Cx,
        i: MeaningsRequest,
    ) -> Result<Vec<Meaning>, CommandError> {
        let paper = self.paper_of(cx, i.paper, i.file.as_deref()).await?;
        if !i.indexed_only {
            self.passages_of(cx, paper).await?;
        }
        let st = self.store(cx).await?;
        let id = paper.to_string();
        let given = self.given(cx, Some(&[paper])).await?;
        let unknown = st.meanings(&id).map(|m| m.unknown.clone());
        let elsewhere = defined(&st, &unknown.unwrap_or_default());
        let mut of = Self::meanings_in(&st, &id, &elsewhere);
        if let Some(g) = given.get(&id) {
            of = with_given(of, g);
        }
        of.sort_by_key(|m| (m.short.to_lowercase(), m.page));
        Ok(of)
    }

    /// Say what an abbreviation stands for in a paper; without words, what the paper says counts
    /// again.
    ///
    /// # Errors
    /// Not an abbreviation, words too long, no such paper, or an engine failed.
    pub async fn set_meaning(&self, cx: &Cx, i: SetMeaning) -> Result<Vec<Meaning>, CommandError> {
        let bad = |message: &str| CommandError::InvalidInput {
            message: message.into(),
        };
        let short = definable(i.short.trim()).ok_or_else(|| bad("this is no abbreviation"))?;
        let long = i.long.as_deref().map(ep_text::squash).unwrap_or_default();
        if long.chars().count() > LONGEST {
            return Err(bad("a meaning has at most 120 characters"));
        }
        let paper = self.paper_of(cx, i.paper, i.file.as_deref()).await?;
        let mut given = self
            .given(cx, Some(&[paper]))
            .await?
            .remove(&paper.to_string())
            .unwrap_or_default();
        if long.is_empty() {
            given.remove(&key(&short));
        } else {
            given.insert(key(&short), long);
        }
        self.call::<serde_json::Value>(
            cx,
            "workspace.save_meanings",
            json!({ "paper": paper, "data": given }),
        )
        .await?;
        self.meanings(
            cx,
            MeaningsRequest {
                paper: Some(paper),
                ..MeaningsRequest::default()
            },
        )
        .await
    }

    /// The meanings the abbreviations of a question have in the papers searched, each with its
    /// papers, the most used first. None when the question has no abbreviation, writes it out, or
    /// no paper tells it.
    pub(crate) async fn groups(
        &self,
        cx: &Cx,
        st: &Arc<Store>,
        question: &str,
        only: Option<&HashSet<String>>,
    ) -> Result<Vec<Group>, CommandError> {
        let shorts = all(question, ASKED);
        if shorts.is_empty() {
            return Ok(vec![]);
        }
        let given = self.given(cx, None).await.unwrap_or_default();
        let mut out: Vec<Group> = vec![];
        let papers: Vec<String> = st
            .papers()
            .into_iter()
            .filter(|p| only.is_none_or(|o| o.contains(p)))
            .collect();
        let elsewhere = defined(st, &shorts);
        for paper in papers {
            let mut of = Self::meanings_in(st, &paper, &elsewhere);
            if let Some(g) = given.get(&paper) {
                of = with_given(of, g);
            }
            for short in &shorts {
                for m in of.iter().filter(|m| key(&m.short) == key(short)) {
                    if written_in(question, &m.long) {
                        continue;
                    }
                    let same = |g: &&mut Group| {
                        long_key(&g.long) == long_key(&m.long) && g.said.starts_with(short.as_str())
                    };
                    if let Some(g) = out.iter_mut().find(same) {
                        g.papers.insert(paper.clone());
                        continue;
                    }
                    out.push(Group {
                        query: format!("{question} {}", m.long),
                        said: format!("{short}: {}", m.long),
                        long: m.long.clone(),
                        papers: HashSet::from([paper.clone()]),
                    });
                }
            }
        }
        out.sort_by(|a, b| (b.papers.len(), &a.said).cmp(&(a.papers.len(), &b.said)));
        out.truncate(MOST);
        Ok(out)
    }

    /// What the abbreviations of a text stand for in these papers of the index: those with one
    /// meaning among them, each as the text writes it.
    pub(crate) async fn meanings_of(
        &self,
        cx: &Cx,
        st: &Arc<Store>,
        text: &str,
        papers: &HashSet<String>,
    ) -> Vec<(String, String)> {
        let shorts = all(text, ANSWERED);
        if shorts.is_empty() {
            return vec![];
        }
        let given = self.given(cx, None).await.unwrap_or_default();
        let elsewhere = defined(st, &shorts);
        let mut told: Vec<Meaning> = vec![];
        for paper in papers {
            let mut of = Self::meanings_in(st, paper, &elsewhere);
            if let Some(g) = given.get(paper) {
                of = with_given(of, g);
            }
            // What the words around it tell is a guess: it corrects nobody.
            told.extend(of.into_iter().filter(|m| m.from != MeaningFrom::Cues));
        }
        shorts
            .into_iter()
            .filter_map(|short| {
                let mut of = told.iter().filter(|m| key(&m.short) == key(&short));
                let first = of.next()?;
                of.all(|m| long_key(&m.long) == long_key(&first.long))
                    .then(|| (short, first.long.clone()))
            })
            .collect()
    }

    /// What the abbreviations of a question stand for in these papers, as lines for the model.
    /// The second value: one of them has two meanings among the papers.
    pub(crate) async fn told_meanings(
        &self,
        cx: &Cx,
        question: &str,
        items: &[super::digest::Item],
    ) -> (String, bool) {
        let shorts = all(question, ASKED);
        let (mut lines, mut several) = (vec![], false);
        let mut seen: HashMap<String, String> = HashMap::new();
        if shorts.is_empty() {
            return (String::new(), false);
        }
        for item in items {
            let Ok(paper) = item.id.parse::<PaperId>() else {
                continue;
            };
            let request = MeaningsRequest {
                paper: Some(paper),
                ..MeaningsRequest::default()
            };
            let of = self.meanings(cx, request).await.unwrap_or_default();
            for short in &shorts {
                for m in of.iter().filter(|m| key(&m.short) == key(short)) {
                    if written_in(question, &m.long) {
                        continue;
                    }
                    let first = seen.entry(key(short)).or_insert_with(|| long_key(&m.long));
                    several |= *first != long_key(&m.long);
                    let place = m
                        .page
                        .filter(|_| m.from == MeaningFrom::Paper)
                        .map(|p| format!(" (p. {p})"))
                        .unwrap_or_default();
                    let whose = if items.len() > 1 {
                        format!("In \"{}\"", ep_text::head(&item.title, 50))
                    } else {
                        "In this paper".to_string()
                    };
                    // A guess is told as one.
                    let means = if m.from == MeaningFrom::Cues && !plain_to_all(short) {
                        "may mean"
                    } else {
                        "means"
                    };
                    lines.push(format!("{whose}, {short} {means} {}{place}.", m.long));
                }
            }
        }
        (lines.join("\n"), several)
    }
}

/// A text in which the abbreviations are written out as the papers do (`known`: abbreviation and
/// words). Only other words in their place are replaced: no sentence is left out.
pub(crate) fn own_words(text: &str, known: &[(String, String)]) -> String {
    if known.is_empty() {
        return text.to_string();
    }
    ep_text::sentences_whole(text)
        .into_iter()
        .map(|s| {
            let body = s.trim();
            match faithful(body, known) {
                (t, 0, true) => s.replacen(body, &t, 1),
                _ => s.to_string(),
            }
        })
        .collect()
}

/// Whether two of the groups are meanings of one abbreviation.
pub(crate) fn differ(groups: &[Group]) -> bool {
    let short = |g: &Group| g.said.split(':').next().map(key);
    groups
        .iter()
        .enumerate()
        .any(|(n, g)| groups[..n].iter().any(|o| short(o) == short(g)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(short: &str, long: &str) -> Meaning {
        Meaning {
            short: short.into(),
            long: long.into(),
            field: None,
            from: MeaningFrom::Paper,
            page: Some(3),
        }
    }

    #[test]
    fn what_a_person_said_counts_before_all() {
        let given = BTreeMap::from([("MPC".to_string(), "multi-party computation".to_string())]);
        let of = with_given(
            vec![
                m("MPC", "model predictive control"),
                m("CFD", "contract for difference"),
            ],
            &given,
        );
        assert_eq!(of.len(), 2);
        let mpc = of
            .iter()
            .find(|m| m.short == "MPC")
            .map(|m| (m.long.as_str(), m.from, m.page));
        assert_eq!(
            mpc,
            Some(("multi-party computation", MeaningFrom::Person, Some(3)))
        );
    }

    #[test]
    fn only_other_words_in_the_place_of_the_papers_are_replaced() {
        let known = [(
            "CFD".to_string(),
            "computational fluid dynamics".to_string(),
        )];
        let said = "The computed flow data (CFD) agree [1].\n\n- The model (CFD) is fast [2].";
        assert_eq!(
            own_words(said, &known),
            "The computational fluid dynamics (CFD) agree [1].\n\n- The model (CFD) is fast [2]."
        );
        assert_eq!(own_words(said, &[]), said);
    }

    #[test]
    fn meanings_of_one_abbreviation_differ() {
        let g = |said: &str| Group {
            query: String::new(),
            said: said.into(),
            long: String::new(),
            papers: HashSet::new(),
        };
        assert!(differ(&[g("CFD: a"), g("CfD: b")]));
        assert!(!differ(&[g("CFD: a"), g("LES: b")]));
    }
}
