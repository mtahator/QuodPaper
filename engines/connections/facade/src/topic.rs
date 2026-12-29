//! Names of the groups of a map by a model (`docs/design/plan-0.3.2.md`, *Names by a model*): asked
//! of a service when a map is opened, kept while the group has the same papers.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ep_bus::{CommandError, Cx};
use ep_connections_contract::profile::Profile;
use ep_connections_contract::work::{LibraryMap, MapQuery};
use ep_connections_contract::{PaperId, events};
use ep_connections_core::ports::Tables;
use ep_connections_core::topic::{self, Named, Topic};
use ep_knowledge_contract::DigestStatus;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::task::JoinSet;

use crate::model::{PROMPTS, ask, hash};
use crate::prepare::apart;
use crate::{Connections, store_failed};

/// Memo kind of the names: by the papers of the group; empty when the answer was no name.
const TOPIC: &str = "topic";
/// Questions out at the same time.
const TOGETHER: usize = 8;
/// Failures after which the round ends.
const FAILURES: usize = 3;
/// Tokens of a question besides its text: what the model is told and its answer.
const ASKED: usize = 300;

/// What a model answers, and what is kept of it when it was checked.
#[derive(Serialize, Deserialize)]
struct Answer {
    #[serde(default)]
    name: String,
    #[serde(default)]
    about: String,
}

/// The key of a group: other papers, or other words of the prompt, are asked about anew.
fn key(papers: &[PaperId]) -> Result<String, CommandError> {
    let all = papers.iter().map(ToString::to_string).collect::<Vec<_>>();
    Ok(format!(
        "{}:{}",
        PROMPTS.get("topic")?.version,
        hash(&all.join(" "))
    ))
}

/// What is kept of a group.
enum Kept {
    /// It was never asked about.
    Nothing,
    /// The answer was no name.
    Refused,
    Name(Named),
}

fn kept(t: &dyn Tables, papers: &[PaperId]) -> Result<Kept, CommandError> {
    let said = t.memo(TOPIC, &key(papers)?).map_err(store_failed)?;
    Ok(said.map_or(Kept::Nothing, |s| {
        serde_json::from_str::<Answer>(&s).map_or(Kept::Refused, |a| {
            Kept::Name(Named {
                name: a.name,
                about: (!a.about.is_empty()).then_some(a.about),
            })
        })
    }))
}

/// A question to be asked.
struct Question {
    topic: Topic,
    user: String,
    data: String,
}

impl Connections {
    /// The map asked for, with the names a model gave; the groups that have none are asked about
    /// behind it.
    pub(crate) async fn named_map(
        self: &Arc<Self>,
        cx: &Cx,
        i: &MapQuery,
    ) -> Result<LibraryMap, CommandError> {
        let mut m = self.library_map(cx, i).await?;
        let t = self.tables(cx).await?;
        let mut names = BTreeMap::new();
        let mut open = false;
        for g in topic::topics(&m) {
            match kept(t.as_ref(), &g.papers)? {
                Kept::Name(n) => {
                    names.insert(g.papers, n);
                }
                Kept::Refused => {}
                Kept::Nothing => open = true,
            }
        }
        topic::put(&mut m, &names);
        if open {
            tokio::spawn(Arc::clone(self).name_topics(apart(cx), m.clone()));
        }
        Ok(m)
    }

    /// Ask a service for the names that are missing. Nothing is asked while papers are being read
    /// (the groups still change), nor of a model on this computer, nor without the person's yes
    /// when it takes much.
    async fn name_topics(self: Arc<Self>, cx: Cx, m: LibraryMap) {
        let Ok(_one) = self.naming.try_lock() else {
            return;
        };
        let reading: Result<DigestStatus, _> =
            self.call(&cx, "knowledge.digest_status", json!(null)).await;
        if reading.is_ok_and(|s| s.running) {
            return;
        }
        if self.ask_for_names(&cx, &m).await.unwrap_or(false) {
            self.publish(&cx, events::NAMED, json!({}));
        }
    }

    /// The questions about groups a service may read about. A name beside it that comes from papers
    /// kept offline is not told.
    async fn topic_questions(
        &self,
        cx: &Cx,
        t: &dyn Tables,
        m: &LibraryMap,
        by: &BTreeMap<PaperId, &Profile>,
    ) -> Result<Vec<Question>, CommandError> {
        let mut out = Vec::new();
        for g in topic::topics(m) {
            if !matches!(kept(t, &g.papers)?, Kept::Nothing) || self.at_once(cx, &g.told).await <= 1
            {
                continue;
            }
            let mut beside = Vec::new();
            for (name, papers) in &g.beside {
                if self.at_once(cx, papers).await > 1 {
                    beside.push(name.as_str());
                }
            }
            let told: Vec<&Profile> = g.told.iter().filter_map(|p| by.get(p).copied()).collect();
            let (user, data) = topic::prompt(&told, &beside);
            out.push(Question {
                topic: g,
                user,
                data,
            });
        }
        Ok(out)
    }

    /// Whether a new name was kept.
    async fn ask_for_names(
        self: &Arc<Self>,
        cx: &Cx,
        m: &LibraryMap,
    ) -> Result<bool, CommandError> {
        let t = self.tables(cx).await?;
        let (_, profiles) = self.library_registry(cx).await?;
        let by: BTreeMap<PaperId, &Profile> = profiles.iter().map(|p| (p.paper, p)).collect();
        let questions = self.topic_questions(cx, t.as_ref(), m, &by).await?;
        let papers: BTreeSet<PaperId> = questions
            .iter()
            .flat_map(|q| q.topic.told.clone())
            .collect();
        let tokens = questions
            .iter()
            .map(|q| (q.user.chars().count() + q.data.chars().count()) / 4 + ASKED)
            .sum();
        if questions.is_empty() || !self.may_ask(cx, &papers, tokens).await {
            return Ok(false);
        }
        let mut waiting = questions.into_iter();
        let mut work = JoinSet::new();
        let (mut failed, mut named) = (0, false);
        loop {
            while work.len() < TOGETHER
                && failed < FAILURES
                && let Some(q) = waiting.next()
            {
                let (me, own) = (Arc::clone(self), apart(cx));
                work.spawn(async move {
                    let reach = me.model.of_papers(&own, &q.topic.told, &[], None).await;
                    let _mark = me.model.mark(&own, reach);
                    let question = ask("topic", q.user, q.data, topic::SCHEMA)?;
                    let r = me.model.text(&own, question).await?;
                    Ok::<_, CommandError>((q.topic, r.content))
                });
            }
            let Some(done) = work.join_next().await else {
                return Ok(named);
            };
            let Ok(Ok((g, said))) = done else {
                failed += 1;
                continue;
            };
            let all: Vec<&Profile> = g.papers.iter().filter_map(|p| by.get(p).copied()).collect();
            let beside: Vec<&str> = g.beside.iter().map(|(n, _)| n.as_str()).collect();
            let name = serde_json::from_str::<Answer>(&said)
                .ok()
                .and_then(|a| topic::checked(&a.name, &a.about, &all, &beside));
            named |= name.is_some();
            let text = name.and_then(|n| {
                let about = n.about.unwrap_or_default();
                serde_json::to_string(&Answer {
                    name: n.name,
                    about,
                })
                .ok()
            });
            t.put_memo(TOPIC, &key(&g.papers)?, &text.unwrap_or_default())
                .map_err(store_failed)?;
        }
    }
}
