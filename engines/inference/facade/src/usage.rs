//! What services used for each paper, and the limit (contract: *A limit for each paper*). Work that
//! runs by itself stops at the limit. Work the person asked for waits there for a yes, before its
//! first question and never in the middle. Models on this computer cost nothing and are not
//! counted.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;

use ep_bus::{CommandError, Cx};
use ep_inference_contract::{PAPER_LIMIT, PaperGoOn, PaperUse, errors, events};
use ep_inference_core::{Completion, Prepared};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::watch;

use crate::Inference;
use crate::catalog::{read_json, write_json};

/// Letters of one token, about.
const LETTERS: u64 = 4;
/// Tokens of one picture, about.
const PICTURE: u64 = 1000;
/// A question nobody answers counts as a no after this long.
const WAIT: Duration = Duration::from_mins(10);
/// Calls that are remembered as begun or refused.
const CALLS: usize = 512;

/// What was used for one paper.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Used {
    tokens: u64,
    #[serde(default)]
    about: bool,
    /// The person said yes: asked for again at this many tokens.
    #[serde(default)]
    go_on_to: u64,
}

/// The counts of all papers, kept in a file.
#[derive(Default)]
pub(crate) struct Ledger {
    file: Option<PathBuf>,
    papers: Mutex<BTreeMap<String, Used>>,
    /// A window is there that can ask the person.
    window: AtomicBool,
    /// Questions that wait for the person, by the papers they are about.
    open: Mutex<HashMap<String, watch::Sender<Option<bool>>>>,
    /// Calls of the person that passed or were refused: neither is decided again half way.
    calls: Mutex<VecDeque<(u128, bool)>>,
}

impl Ledger {
    pub(crate) fn new(file: Option<PathBuf>) -> Self {
        Self {
            papers: Mutex::new(read_json(file.as_deref())),
            file,
            ..Self::default()
        }
    }

    fn change(&self, f: impl FnOnce(&mut BTreeMap<String, Used>)) {
        let mut all = self.papers.lock();
        f(&mut all);
        if let Err(e) = write_json(self.file.as_deref(), &*all) {
            tracing::warn!(%e, "the use of papers was not written down");
        }
    }

    fn decided(&self, call: u128) -> Option<bool> {
        let calls = self.calls.lock();
        calls.iter().find(|c| c.0 == call).map(|c| c.1)
    }

    fn decide(&self, call: u128, goes_on: bool) {
        let mut calls = self.calls.lock();
        calls.push_back((call, goes_on));
        if calls.len() > CALLS {
            calls.pop_front();
        }
    }

    /// The papers that used up what they may.
    fn over(&self, papers: &[String], limit: u64, background: bool) -> Vec<String> {
        if limit == 0 {
            return Vec::new();
        }
        let all = self.papers.lock();
        let reached = |p: &&String| {
            all.get(*p)
                .is_some_and(|u| u.tokens >= limit && (background || u.tokens >= u.go_on_to))
        };
        papers.iter().filter(reached).cloned().collect()
    }
}

/// Tokens of an answer and its question, and whether they are estimated.
fn tokens_of(q: &Prepared, c: &Completion) -> (u64, bool) {
    if c.prompt_tokens > 0 {
        return (
            u64::from(c.prompt_tokens) + u64::from(c.completion_tokens),
            false,
        );
    }
    let letters = |s: &str| u64::try_from(s.chars().count()).unwrap_or(0);
    let asked: u64 = q.messages.iter().map(|m| letters(&m.content)).sum();
    let schema = q.schema.as_ref().map_or(0, |s| letters(&s.to_string()));
    let pictures = u64::try_from(q.images.len()).unwrap_or(0) * PICTURE;
    let written = u64::from(c.completion_tokens).max(letters(&c.text).div_ceil(LETTERS));
    let read = (asked + schema).div_ceil(LETTERS) + pictures;
    (read + written, true)
}

fn refused(papers: usize) -> CommandError {
    let what = if papers == 1 {
        "this paper"
    } else {
        "these papers"
    };
    CommandError::failed(
        errors::PAPER_LIMIT,
        format!("{what} reached the limit of tokens a service may use for one paper"),
    )
}

impl Inference {
    pub(crate) fn paper_limit(&self) -> u64 {
        self.choices.read().paper_limit.unwrap_or(PAPER_LIMIT)
    }

    fn use_of(&self, paper: &str) -> PaperUse {
        let used = self.usage.papers.lock().get(paper).cloned();
        let used = used.unwrap_or_default();
        PaperUse {
            paper: paper.to_owned(),
            tokens: used.tokens,
            about: used.about,
            limit: self.paper_limit(),
        }
    }

    pub(crate) fn paper_use(&self, papers: &[String]) -> Vec<PaperUse> {
        papers.iter().map(|p| self.use_of(p)).collect()
    }

    /// Whether these papers have room for work that runs by itself.
    #[must_use]
    pub fn papers_have_room(&self, papers: &[String]) -> bool {
        self.usage.over(papers, self.paper_limit(), true).is_empty()
    }

    /// Count an answer of a service for the papers it read, in equal parts.
    pub(crate) fn count_use(&self, cx: &Cx, papers: &[String], q: &Prepared, c: &Completion) {
        let Some(n) = u64::try_from(papers.len()).ok().filter(|n| *n > 0) else {
            return;
        };
        let (tokens, about) = tokens_of(q, c);
        self.usage.change(|all| {
            for (i, p) in (0..).zip(papers) {
                let u = all.entry(p.clone()).or_default();
                u.tokens += tokens / n + u64::from(i < tokens % n);
                u.about |= about;
            }
        });
        for p in papers {
            self.publish(events::PAPER_USED, json!(self.use_of(p)), cx);
        }
    }

    /// May a service read these papers now? Work in the background stops at the limit; the person
    /// is asked, once for a call.
    pub(crate) async fn within_limit(
        &self,
        cx: &Cx,
        papers: &[String],
        background: bool,
    ) -> Result<(), CommandError> {
        let call = cx.correlation.as_u128();
        if !background && let Some(goes_on) = self.usage.decided(call) {
            return if goes_on {
                Ok(())
            } else {
                Err(refused(papers.len()))
            };
        }
        let limit = self.paper_limit();
        let over = self.usage.over(papers, limit, background);
        if background {
            return if over.is_empty() {
                Ok(())
            } else {
                Err(refused(over.len()))
            };
        }
        let yes = over.is_empty() || self.ask_to_go_on(cx, &over, limit).await?;
        self.usage.decide(call, yes);
        if yes {
            Ok(())
        } else {
            Err(refused(over.len()))
        }
    }

    async fn ask_to_go_on(
        &self,
        cx: &Cx,
        over: &[String],
        limit: u64,
    ) -> Result<bool, CommandError> {
        if !self.usage.window.load(SeqCst) {
            return Ok(false);
        }
        let mut papers = over.to_vec();
        papers.sort_unstable();
        let id = papers.join(" ");
        // Several calls about the same papers wait for one answer.
        let (mut said, new) = {
            let mut open = self.usage.open.lock();
            let new = !open.contains_key(&id);
            let to = open
                .entry(id.clone())
                .or_insert_with(|| watch::channel(None).0);
            (to.subscribe(), new)
        };
        if new {
            let event = json!({ "id": id, "papers": papers, "limit": limit });
            self.publish(events::PAPER_LIMIT, event, cx);
        }
        let answer = tokio::select! {
            a = said.wait_for(Option::is_some) => a.ok().and_then(|a| *a),
            () = tokio::time::sleep(WAIT) => {
                self.usage.open.lock().remove(&id);
                None
            }
            () = cx.cancel.cancelled() => return Err(CommandError::Cancelled),
        };
        Ok(answer.unwrap_or(false))
    }

    /// `inference.paper_go_on`.
    pub(crate) fn paper_go_on(&self, i: &PaperGoOn) {
        self.usage.window.store(true, SeqCst);
        let Some(id) = &i.id else {
            // A page that has just begun shows none of the questions before it.
            self.usage.open.lock().clear();
            return;
        };
        if i.yes {
            let limit = self.paper_limit();
            self.usage.change(|all| {
                for p in id.split(' ') {
                    let u = all.entry(p.to_owned()).or_default();
                    u.go_on_to = u.tokens + limit;
                }
            });
        }
        if let Some(to) = self.usage.open.lock().remove(id) {
            to.send_replace(Some(i.yes));
        }
    }
}
