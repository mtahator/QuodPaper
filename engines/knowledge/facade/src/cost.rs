//! What reading by itself will take at a service, and the person's yes to it (contract: *Before
//! many papers are read*).

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use ep_bus::{CommandError, Cx};
use ep_inference_contract::{PAPER_LIMIT, PaperUse, commands as inference};
use ep_knowledge_contract::{
    Digest, DigestAnswer, DigestLibrary, DigestStatus, MayRead, ReadingCost, Source,
};
use serde_json::json;

use super::Knowledge;
use super::digest::is_read;

/// Tokens of a paper whose digest does not say how many it takes: about the middle of the papers
/// measured.
const UNKNOWN: u64 = 25_000;
/// Tokens for the links of one paper on the map, explained when the papers are read, and its share
/// of the names of the groups.
const LINKS: u64 = 2_300;

/// What waits for a yes, and what has one.
#[derive(Default)]
pub(crate) struct Cost {
    /// Where the papers with a yes are kept.
    file: Option<PathBuf>,
    yes: HashSet<String>,
    /// The person said "later": asked again when the app starts again, or when they want all read.
    later: bool,
    /// Papers held back, and their tokens.
    held: (HashSet<String>, u64),
    /// The same for the work of other engines.
    others: (HashSet<String>, u64),
}

impl Cost {
    fn shown(&self) -> Option<ReadingCost> {
        let papers = self.held.0.union(&self.others.0).count();
        (papers > 0).then(|| ReadingCost {
            papers: u32::try_from(papers).unwrap_or(u32::MAX),
            tokens: self.held.1 + self.others.1,
            links: !self.others.0.is_empty(),
            later: self.later,
        })
    }
}

/// A paper to be read: its id, about how many tokens it takes, and whether it was named.
pub(crate) struct Left {
    pub id: String,
    pub tokens: u64,
    pub named: bool,
}

/// About how many tokens are left to read of a paper with this digest.
pub(crate) fn left_of(d: Option<&Digest>) -> u64 {
    let Some(d) = d else { return UNKNOWN + LINKS };
    let all = if d.tokens == 0 {
        UNKNOWN
    } else {
        u64::from(d.tokens)
    };
    let count = |n: usize| u64::try_from(n).unwrap_or(0);
    let to_read = || d.sections.iter().filter(|s| is_read(s.role));
    let left = to_read().filter(|s| s.source == Source::None).count();
    all * count(left) / count(to_read().count()).max(1) + LINKS
}

impl Knowledge {
    /// Keep the papers with a yes in this file.
    pub fn keep_answers(&self, file: PathBuf) {
        let mut c = self.cost.lock();
        c.yes = std::fs::read_to_string(&file)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        c.file = Some(file);
    }

    /// The most tokens that are used without asking: what one paper may use.
    async fn small(&self, cx: &Cx, papers: &[String]) -> (u64, Vec<PaperUse>) {
        let used: Vec<PaperUse> = self
            .call(cx, inference::PAPER_USE, json!({ "papers": papers }))
            .await
            .unwrap_or_default();
        let limit = used.first().map_or(PAPER_LIMIT, |u| u.limit);
        (if limit == 0 { PAPER_LIMIT } else { limit }, used)
    }

    /// Of the papers left to read, those that wait for a yes: all that a service would read, when
    /// they take more than a little together. Papers that were named go on while they are few.
    pub(crate) async fn held_back(
        &self,
        cx: &Cx,
        left: Vec<Left>,
        all: bool,
    ) -> Result<HashSet<String>, CommandError> {
        let (open, waited): (Vec<Left>, _) = {
            let c = self.cost.lock();
            let waited = c.held.0.clone();
            let open = left.into_iter().filter(|l| !c.yes.contains(&l.id));
            (open.collect(), waited)
        };
        let ids: Vec<String> = open.iter().map(|l| l.id.clone()).collect();
        let (small, used) = self.small(cx, &ids).await;
        let sum = |of: &[Left]| of.iter().map(|l| l.tokens).sum::<u64>();
        let (named, rest): (Vec<Left>, Vec<Left>) = open.into_iter().partition(|l| l.named);
        let mut open = rest;
        if sum(&named) > small {
            open.extend(named);
        }
        // What was asked about waits for the answer, also when little of it is left.
        let small = if open.iter().any(|l| waited.contains(&l.id)) {
            0
        } else {
            small
        };
        let mut held = Vec::new();
        // Cheap first: few papers, or none that a service reads.
        if sum(&open) > small {
            for mut l in open {
                if self.at_once(cx, &l.id).await > 1 {
                    // No more than the paper may still use.
                    if let Some(u) = used.iter().find(|u| u.paper == l.id && u.limit > 0) {
                        l.tokens = l.tokens.min(u.limit.saturating_sub(u.tokens));
                    }
                    held.push(l);
                }
            }
        }
        if sum(&held) <= small {
            held.clear();
        }
        let tokens = sum(&held);
        let held: HashSet<String> = held.into_iter().map(|l| l.id).collect();
        if all || !held.is_empty() {
            self.cost.lock().held = (held.clone(), tokens);
            self.say_cost(cx);
        }
        Ok(held)
    }

    /// Show what waits for a yes, when that changed.
    fn say_cost(&self, cx: &Cx) {
        let now = self.cost.lock().shown();
        if self.status.lock().cost != now {
            self.set(cx, |s| s.cost = now);
        }
    }

    /// Another engine asks before it sends questions about these papers that nobody waits for.
    pub(crate) fn may_read(&self, cx: &Cx, i: &MayRead, small: u64) -> bool {
        let (yes, tell) = {
            let mut c = self.cost.lock();
            let open: HashSet<String> = i
                .papers
                .iter()
                .map(ToString::to_string)
                .filter(|p| !c.yes.contains(p))
                .collect();
            // Papers that wait are not read by another way.
            let waits = open.iter().any(|p| c.held.0.contains(p));
            // Nor is part of a question answered by asking for less.
            let asked = open.iter().any(|p| c.others.0.contains(p));
            let yes = open.is_empty() || (!waits && !asked && i.tokens <= small);
            if waits {
                // What waits here counts the links of its papers already.
                c.others = Default::default();
            } else if !yes {
                c.others.0.extend(open);
                c.others.1 = c.others.1.max(i.tokens);
            }
            (yes, c.shown())
        };
        if self.status.lock().cost != tell {
            self.set(cx, |s| s.cost = tell);
        }
        yes
    }

    pub(crate) async fn may_read_now(&self, cx: &Cx, i: &MayRead) -> bool {
        let ids: Vec<String> = i.papers.iter().map(ToString::to_string).collect();
        let (small, _) = self.small(cx, &ids).await;
        self.may_read(cx, i, small)
    }

    /// The person wants everything read: a "later" is over.
    pub(crate) fn ask_again(&self) {
        self.cost.lock().later = false;
    }

    /// The person's answer.
    pub(crate) fn answer_cost(
        self: &Arc<Self>,
        cx: &Cx,
        i: DigestAnswer,
    ) -> Result<DigestStatus, CommandError> {
        if !i.start {
            self.cost.lock().later = true;
            self.say_cost(cx);
            return Ok(self.status.lock().clone());
        }
        {
            let mut c = self.cost.lock();
            let (held, others) = (std::mem::take(&mut c.held), std::mem::take(&mut c.others));
            c.yes.extend(held.0);
            c.yes.extend(others.0);
            c.later = false;
            if let Some(f) = &c.file {
                let io = |e: std::io::Error| CommandError::failed("io", e.to_string());
                if let Some(d) = f.parent() {
                    std::fs::create_dir_all(d).map_err(io)?;
                }
                let text = serde_json::to_string(&c.yes).unwrap_or_default();
                std::fs::write(f, text).map_err(io)?;
            }
        }
        self.say_cost(cx);
        // A round at work looks again at what it may begin.
        self.named.fetch_add(1, Ordering::SeqCst);
        Ok(self.start(
            cx,
            &DigestLibrary {
                full: true,
                papers: None,
                force: false,
                auto: false,
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{Digest, LINKS, Source, UNKNOWN, left_of};
    use ep_knowledge_contract::SectionDigest;

    #[test]
    fn a_paper_read_in_part_takes_what_is_left() {
        let section = |source| SectionDigest {
            source,
            ..SectionDigest::default()
        };
        let mut d = Digest {
            tokens: 4_000,
            sections: vec![
                section(Source::Written),
                section(Source::None),
                section(Source::None),
                section(Source::Quoted),
            ],
            ..Digest::default()
        };
        assert_eq!(left_of(Some(&d)), 2_000 + LINKS);
        d.tokens = 0;
        assert_eq!(left_of(Some(&d)), UNKNOWN / 2 + LINKS);
        assert_eq!(left_of(None), UNKNOWN + LINKS);
    }
}
