//! Many papers at the same time, and ahead of the map (design §21): together when their questions
//! go to a server on another computer, one after the other when they are answered here.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ep_bus::{BusEvent, CommandError, Cx, IdSource, RandomIds, Recv, SystemClock};
use ep_connections_contract::profile::{PROFILE_VERSION, ProfileInfo};
use ep_connections_contract::work::ExplainRequest;
use ep_connections_contract::{Edge, PaperId, events};
use ep_connections_core::explain;
use ep_document_contract::intel_events::EQUATION_CHECKED;
use ep_knowledge_contract::{DigestStatus, events as knowledge};
use ep_types::{Actor, Hash};
use serde_json::json;
use tokio::task::JoinSet;

use crate::ahead::SETTLE;
use crate::ear::Ear;
use crate::{Connections, store_failed};

/// Papers or links begun at the same time, at most.
const TOGETHER: usize = 60;
/// Links of each paper explained ahead.
const EXPLAINED: usize = 3;
/// The shortest time between making the links twice while papers are coming.
const LINKS_EVERY: Duration = Duration::from_secs(5);
/// How long equations that may be used are gathered before the links are made again with them.
const PROVEN_EVERY: Duration = Duration::from_secs(10);
/// How often links are explained and made again in a row, at most.
const ROUNDS: usize = 4;
/// Failures in a row after which nothing more is explained ahead.
const FAILURES: usize = 3;
/// Tokens of an explanation besides its question: what the model is told, its answer, and now and
/// then the second question.
const EXPLAIN: usize = 400;

/// The questions' task, as the models are chosen for it.
const TASK: &str = "connections";

/// A context of its own within `cx`: what it may send is marked apart from the others at work.
pub(crate) fn apart(cx: &Cx) -> Cx {
    let mut own = cx.detached();
    own.cancel = cx.cancel.clone();
    own
}

/// When the links are made again while papers are still coming.
struct Links {
    next: Instant,
    /// Papers were profiled since they were last made.
    stale: bool,
}

impl Links {
    fn new() -> Self {
        Self {
            next: Instant::now() + LINKS_EVERY,
            stale: false,
        }
    }

    fn due(&self) -> bool {
        self.stale && Instant::now() >= self.next
    }

    /// Made just now, in this time.
    fn made(&mut self, took: Duration) {
        self.stale = false;
        self.next = Instant::now() + LINKS_EVERY.max(took * 10);
    }
}

/// The strongest links of each paper that have not been explained, nor found wanting.
fn to_explain(mut edges: Vec<Edge>) -> Vec<Edge> {
    edges.sort_by(|a, b| {
        b.confidence
            .total_cmp(&a.confidence)
            .then_with(|| a.id.cmp(&b.id))
    });
    let mut of: BTreeMap<PaperId, usize> = BTreeMap::new();
    edges.retain(|e| {
        let wanted = [e.a, e.b]
            .iter()
            .any(|p| of.get(p).copied().unwrap_or(0) < EXPLAINED);
        if wanted {
            *of.entry(e.a).or_default() += 1;
            *of.entry(e.b).or_default() += 1;
        }
        wanted && e.explanation.is_none() && e.explanation_dropped.is_none()
    });
    edges
}

impl Connections {
    /// How many questions about these papers may go out at the same time: 1 on this computer.
    pub(crate) async fn at_once(&self, cx: &Cx, papers: &[PaperId]) -> usize {
        let own = apart(cx);
        let sensitivity = self.model.of_papers(&own, papers, &[], None).await;
        let _mark = self.model.mark(&own, sensitivity);
        self.model.at_once(&own, TASK).await
    }

    /// Profile these papers, making the links again meanwhile and at the end.
    pub(crate) async fn profile_many(
        self: &Arc<Self>,
        cx: &Cx,
        papers: Vec<PaperId>,
        force: bool,
    ) -> Result<Vec<ProfileInfo>, CommandError> {
        // Read once, before all of them ask for it.
        self.registry(cx).await?;
        let total = papers.len();
        self.publish(cx, events::PROFILING, json!({ "done": 0, "total": total }));
        let mut waiting = papers.into_iter().enumerate();
        let mut work = JoinSet::new();
        let mut out = Vec::new();
        let mut links = Links::new();
        let mut done = 0;
        loop {
            while work.len() < TOGETHER
                && let Some((n, paper)) = waiting.next()
            {
                let (me, own) = (Arc::clone(self), apart(cx));
                work.spawn(async move { (n, paper, me.profile_one(&own, paper, force).await) });
            }
            let Some(ended) = work.join_next().await else {
                break;
            };
            let (n, paper, made) = ended.map_err(|_| {
                CommandError::failed("internal", "reading a paper for the map broke off")
            })?;
            match made {
                Ok((info, new)) => {
                    links.stale |= new;
                    out.push((n, info));
                }
                Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
                // A paper without text (a scan not read yet) is left out, not a failure.
                Err(_) => {}
            }
            done += 1;
            self.publish(
                cx,
                events::PROFILING,
                json!({ "done": done, "total": total, "paper": paper }),
            );
            if links.due() {
                self.links_again(cx, &mut links).await?;
            }
        }
        self.links_again(cx, &mut links).await?;
        out.sort_by_key(|(n, _)| *n);
        Ok(out.into_iter().map(|(_, info)| info).collect())
    }

    async fn links_again(&self, cx: &Cx, links: &mut Links) -> Result<(), CommandError> {
        let _one = self.work.lock().await;
        let begun = Instant::now();
        self.relink(cx).await?;
        links.made(begun.elapsed());
        Ok(())
    }

    /// Profiles made by older rules are made again, quietly, when a library is open: until then
    /// their formulas are not used.
    async fn renew_old(self: Arc<Self>, cx: Cx) {
        let Some(mut opened) = self
            .model
            .link()
            .bus()
            .ok()
            .map(|b| Ear::on(b.events(), ep_workspace_contract::events::OPENED))
        else {
            return;
        };
        loop {
            tokio::time::sleep(SETTLE).await;
            let _ = self.renew(&cx).await;
            if matches!(opened.recv().await, Recv::Closed) {
                return;
            }
        }
    }

    async fn renew(self: &Arc<Self>, cx: &Cx) -> Result<(), CommandError> {
        let there = self.in_library(cx).await?;
        let t = self.tables(cx).await?;
        let old: Vec<PaperId> = t
            .profiles()
            .map_err(store_failed)?
            .into_iter()
            .filter(|p| p.version != PROFILE_VERSION && there.contains(&p.paper))
            .map(|p| p.paper)
            .collect();
        if !old.is_empty() {
            self.profile_many(cx, old, false).await?;
        }
        Ok(())
    }

    /// Use the equations of these files that may be used since, and make the links again when that
    /// changed a profile.
    async fn use_formulas(
        &self,
        cx: &Cx,
        files: &BTreeSet<Hash>,
        links: &mut Links,
    ) -> Result<(), CommandError> {
        for p in self.library_papers(cx).await? {
            if files.contains(&p.file.hash) {
                links.stale |= self.take_formulas(cx, p.id, &p.file).await.unwrap_or(false);
            }
        }
        if links.stale {
            self.links_again(cx, links).await?;
        }
        Ok(())
    }

    /// Prepare papers for the map while Knowledge reads them, until the bus is gone. The app runs
    /// this beside everything else, on its runtime.
    pub async fn prepare_ahead(self: Arc<Self>) {
        let Some((mut sub, mut checked)) = self.model.link().bus().ok().map(|b| {
            let hear = |kind| Ear::on(b.events(), kind);
            (hear("knowledge.digest"), hear(EQUATION_CHECKED))
        }) else {
            return;
        };
        let ids = Arc::new(RandomIds);
        let cx = Cx::new(Actor::System, ids.next(), Arc::new(SystemClock), ids);
        tokio::spawn(Arc::clone(&self).walk_ahead(apart(&cx)));
        tokio::spawn(Arc::clone(&self).renew_old(apart(&cx)));
        tokio::spawn(Arc::clone(&self).enhance_ahead(apart(&cx)));
        // Files with an equation proven or looked at by a model since the links were made, and when
        // they are looked at.
        let mut formulas = BTreeSet::new();
        let mut look = tokio::time::Instant::now();
        let mut ahead = Ahead::default();
        let mut work = JoinSet::new();
        let mut links = Links::new();
        loop {
            tokio::select! {
                e = sub.recv() => {
                    let e = match e {
                        Recv::Closed => return,
                        Recv::Event(e) => Some(e),
                        // Where it stands now tells what the lost events would have.
                        Recv::Missed(_) => None,
                    };
                    let mut again = false;
                    for paper in self.wanted(&cx, &mut ahead, e, &mut again).await {
                        let (me, own) = (Arc::clone(&self), apart(&cx));
                        work.spawn(async move { me.profile_one(&own, paper, false).await });
                    }
                    if again && work.is_empty() {
                        tokio::spawn(Arc::clone(&self).explain_ahead(apart(&cx)));
                    }
                }
                e = checked.recv() => {
                    let files: Vec<Hash> = match e {
                        Recv::Closed => return,
                        // What a person changed may also have taken a formula away.
                        Recv::Event(e) if e.data["check"] == json!("sure")
                            || !e.data["looked_by"].is_null()
                            || e.data["by_hand"] == json!(true) => {
                            serde_json::from_value(e.data["file"].clone()).into_iter().collect()
                        }
                        Recv::Event(_) => Vec::new(),
                        // It may have been any of them.
                        Recv::Missed(_) => {
                            let all = self.library_papers(&cx).await.unwrap_or_default();
                            all.into_iter().map(|p| p.file.hash).collect()
                        }
                    };
                    if formulas.is_empty() {
                        look = (Instant::now() + PROVEN_EVERY).max(links.next).into();
                    }
                    formulas.extend(files);
                }
                () = tokio::time::sleep_until(look), if !formulas.is_empty() => {
                    let files = std::mem::take(&mut formulas);
                    let _ = self.use_formulas(&apart(&cx), &files, &mut links).await;
                }
                Some(ended) = work.join_next(), if !work.is_empty() => {
                    links.stale |= matches!(ended, Ok(Ok((_, true))));
                    let last = work.is_empty();
                    if links.due() || (last && links.stale) {
                        let _ = self.links_again(&cx, &mut links).await;
                    }
                    if last {
                        tokio::spawn(Arc::clone(&self).explain_ahead(apart(&cx)));
                    }
                }
            }
        }
    }

    /// The papers to prepare after this event of Knowledge (none: where its reading stands now).
    /// `ended` is set when a round of reading is over.
    async fn wanted(
        &self,
        cx: &Cx,
        ahead: &mut Ahead,
        e: Option<BusEvent>,
        ended: &mut bool,
    ) -> Vec<PaperId> {
        let status: DigestStatus = match e {
            Some(e) if e.kind == knowledge::DIGESTED => {
                let read = (e.data["level"] == json!("full"))
                    .then(|| serde_json::from_value(e.data["paper"].clone()).ok())
                    .flatten();
                // Read to its end, it is looked at once more: the methods found in it are told.
                let whole = e.data["complete"] == json!(true);
                return read
                    .filter(|p| ahead.seen.insert(*p) || whole)
                    .into_iter()
                    .collect();
            }
            Some(e) => match serde_json::from_value(e.data) {
                Ok(s) => s,
                Err(_) => return Vec::new(),
            },
            None => match self.call(cx, "knowledge.digest_status", json!(null)).await {
                Ok(s) => s,
                Err(_) => return Vec::new(),
            },
        };
        let mut wanted = Vec::new();
        if status.running {
            ahead.full = status.full;
            for w in &status.at_work {
                let Ok(paper) = w.paper.parse::<PaperId>() else {
                    continue;
                };
                // The local model reads the paper first; its questions for the map come after.
                if !ahead.seen.contains(&paper) && self.at_once(cx, &[paper]).await > 1 {
                    ahead.seen.insert(paper);
                    wanted.push(paper);
                }
            }
        } else if std::mem::take(&mut ahead.full) && !status.stopped && status.error.is_none() {
            *ended = true;
            let all = self.library_papers(cx).await.unwrap_or_default();
            wanted.extend(all.iter().map(|p| p.id).filter(|p| ahead.seen.insert(*p)));
        }
        wanted
    }

    /// Explain the strongest links of each paper before anyone asks, where a server on another
    /// computer answers. What is explained is kept.
    pub(crate) async fn explain_ahead(self: Arc<Self>, cx: Cx) {
        let _one = self.explaining.lock().await;
        // A link whose reason was refused is made again, with another reason or none, and others
        // take its place among the strongest: they are explained in the next round.
        for _ in 0..ROUNDS {
            if !self.explain_round(&cx).await {
                return;
            }
            let _one = self.work.lock().await;
            if self.relink(&cx).await.is_err() {
                return;
            }
        }
    }

    /// May a service be asked about these papers although nobody waits for it? Knowledge asks the
    /// person when that takes many tokens.
    pub(crate) async fn may_ask(&self, cx: &Cx, papers: &BTreeSet<PaperId>, tokens: usize) -> bool {
        let i = json!({ "papers": papers, "tokens": tokens });
        self.call(cx, "knowledge.may_read", i)
            .await
            .unwrap_or(false)
    }

    /// The same for explaining these links.
    async fn may_explain(&self, cx: &Cx, edges: &[Edge]) -> bool {
        let papers: BTreeSet<PaperId> = edges.iter().flat_map(|e| [e.a, e.b]).collect();
        let tokens: usize = edges
            .iter()
            .map(|e| {
                let (user, data) = explain::prompt(e);
                (user.chars().count() + data.chars().count()) / 4 + EXPLAIN
            })
            .sum();
        self.may_ask(cx, &papers, tokens).await
    }

    /// One round of [`Self::explain_ahead`]: whether a reason was refused.
    async fn explain_round(self: &Arc<Self>, cx: &Cx) -> bool {
        let mut refused = false;
        let Ok(edges) = self
            .tables(cx)
            .await
            .and_then(|t| t.edges().map_err(store_failed))
        else {
            return false;
        };
        // Only what a service answers is made ahead, and only as much as the person agreed to.
        let mut far = Vec::new();
        for e in to_explain(edges) {
            if self.at_once(cx, &[e.a, e.b]).await > 1 {
                far.push(e);
            }
        }
        if far.is_empty() || !self.may_explain(cx, &far).await {
            return false;
        }
        let mut waiting = far.into_iter();
        let mut work = JoinSet::new();
        let mut failed = 0;
        loop {
            while work.len() < TOGETHER
                && failed < FAILURES
                && let Some(e) = waiting.next()
            {
                let (me, own) = (Arc::clone(self), apart(cx));
                work.spawn(async move {
                    let i = ExplainRequest {
                        id: e.id,
                        force: false,
                    };
                    me.explain_one(&own, &i, true).await.map(|(_, no)| no)
                });
            }
            match work.join_next().await {
                None => return refused,
                Some(Ok(Ok(no))) => {
                    refused |= no;
                    failed = 0;
                }
                Some(_) => failed += 1,
            }
        }
    }
}

/// What was prepared, and what kind of reading is going on.
#[derive(Default)]
struct Ahead {
    /// Papers begun since the app started.
    seen: BTreeSet<PaperId>,
    /// The reading under way writes full summaries.
    full: bool,
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{Edge, to_explain};

    fn edge(id: &str, a: u32, b: u32, confidence: f64, explained: bool) -> Edge {
        let paper = |n: u32| format!("00000000-0000-0000-0000-{n:012}");
        serde_json::from_value(serde_json::json!({
            "id": id, "a": paper(a), "b": paper(b), "kind": "related", "confidence": confidence,
            "channels": [], "evidence": [],
            "explanation": explained.then_some("Both do.")
        }))
        .unwrap()
    }

    #[test]
    fn each_paper_has_its_three_strongest_links_explained_and_none_twice() {
        // Paper 1 is linked to 2..=6, which are linked to nothing else but 2 to 3.
        let edges = vec![
            edge("weak", 2, 3, 0.1, false),
            edge("e2", 1, 2, 0.9, true),
            edge("e3", 1, 3, 0.8, false),
            edge("e4", 1, 4, 0.7, false),
            edge("e5", 1, 5, 0.6, false),
        ];
        let ids: Vec<String> = to_explain(edges).into_iter().map(|e| e.id).collect();
        assert_eq!(ids, ["e3", "e4", "e5", "weak"]);

        // Four papers all linked: the fourth link of a paper waits when both have three.
        let mut all = Vec::new();
        for a in 1..=5 {
            for b in (a + 1)..=5 {
                all.push(edge(&format!("{a}{b}"), a, b, 0.5, false));
            }
        }
        let n = to_explain(all).len();
        assert!(n < 10, "{n}");
    }
}
