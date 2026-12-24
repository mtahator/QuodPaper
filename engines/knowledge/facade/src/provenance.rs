//! Provenance (P1.M6.PRV.1–2, CONTRACT.md *Provenance*): every chat question and answer, every
//! explanation and every annotation change is kept in the library's store (Workspace), with the
//! model, the prompts used and what it stands on. The person can read, correct and delete each.

use std::sync::Arc;

use ep_bus::{Bus, CommandError, Cx, Envelope, RandomIds, Recv, SystemClock};
use ep_knowledge_contract::{ChatMode, ChatTurn, Cite, PaperId, TurnStatus};
use ep_types::Actor;
use ep_workspace_contract::{
    EditProvenance, ForgetProvenance, GetProvenance, Paper, Provenance, ProvenanceKind, SourceRef,
};
use serde_json::{Value, json};
use uuid::Uuid;

use super::{Knowledge, PROMPTS};

/// The prompts an answer of this kind is made with, by name and version.
fn asked(turn: &ChatTurn) -> Vec<String> {
    let names: &[&str] = match turn.mode {
        ChatMode::QuickRead => &["quick_read"],
        ChatMode::Understanding => &["chat.step", "chat.understand", "chat.correct"],
        ChatMode::Facts => &[
            "chat.step",
            "chat.answer",
            "chat.on_question",
            "chat.correct",
        ],
    };
    let mut names = names.to_vec();
    if !turn.web.is_empty() {
        names.push("chat.web_note");
    } else if turn.status == TurnStatus::Outside {
        names.push("chat.outside");
    }
    let mut out: Vec<String> = names.into_iter().map(|n| PROMPTS.used(n)).collect();
    for by in turn.looked.iter().filter_map(|l| l.asked.as_ref()) {
        if !out.contains(by) {
            out.push(by.clone());
        }
    }
    out
}

/// What an answer stands on: passages it cites, web texts it cites, and the works an answer from
/// outside the papers was made from.
fn sources(turn: &ChatTurn) -> Vec<SourceRef> {
    let page = |c: &Cite| SourceRef {
        paper: Some(c.paper),
        page: c.page,
        quote: c.quote.clone(),
    };
    let title = |t: &String| SourceRef {
        paper: None,
        page: 0,
        quote: t.clone(),
    };
    let works = turn
        .outside
        .iter()
        .filter(|_| turn.status == TurnStatus::Outside);
    turn.cites
        .iter()
        .map(page)
        .chain(turn.web.iter().map(|w| title(&w.title)))
        .chain(works.map(|o| title(&o.title)))
        .collect()
}

/// An id no other entry has. The whole id counts: the first digits of one are its time, the same
/// for two entries of one moment.
fn entry_id(cx: &Cx) -> String {
    format!("p-{}-{}", cx.clock.now_ms(), cx.ids.next().simple())
}

/// A short line for what an annotation edit did ("added highlight on p. 3: “…”").
fn annotation_line(c: &Value) -> String {
    let words = c["text"]
        .as_str()
        .filter(|t| !t.is_empty())
        .or_else(|| c["body"].as_str().filter(|t| !t.is_empty()));
    let kind = c["kind"].as_str().unwrap_or("annotation").replace('_', " ");
    let head = format!(
        "{} {kind} on p. {}",
        c["action"].as_str().unwrap_or("changed"),
        c["page"].as_u64().unwrap_or(0)
    );
    match words {
        Some(w) => format!("{head}: “{w}”"),
        None => head,
    }
}

impl Knowledge {
    /// Keep one entry; a failure is logged, never shown (the output itself is what matters).
    pub(crate) async fn remember(&self, cx: &Cx, p: Provenance) {
        if let Err(e) = self
            .call::<Value>(cx, "workspace.add_provenance", json!(p))
            .await
        {
            tracing::info!(%e, "provenance was not kept");
        }
    }

    /// A chat turn: the question and the answer (with the passages or works it stands on).
    pub(crate) async fn remember_turn(
        &self,
        cx: &Cx,
        chat: &str,
        turn: &ChatTurn,
        papers: &[PaperId],
    ) {
        let paper = turn
            .cites
            .first()
            .map(|c| c.paper)
            .or_else(|| (papers.len() == 1).then(|| papers[0]));
        let at = turn.asked_ms;
        self.remember(
            cx,
            Provenance {
                id: entry_id(cx),
                paper,
                kind: ProvenanceKind::Question,
                at_ms: at,
                text: turn.question.clone(),
                model: None,
                assets: vec![],
                sources: vec![],
                chat: Some(chat.to_string()),
                edited: None,
            },
        )
        .await;
        if turn.answer.is_empty() {
            return;
        }
        self.remember(
            cx,
            Provenance {
                id: entry_id(cx),
                paper,
                kind: ProvenanceKind::Answer,
                at_ms: at + turn.total_ms.max(1),
                text: turn.answer.clone(),
                model: turn.model.clone(),
                assets: asked(turn),
                sources: sources(turn),
                chat: Some(chat.to_string()),
                edited: None,
            },
        )
        .await;
    }

    /// The paper whose file has this content hash.
    async fn paper_of_file(&self, cx: &Cx, hash: &str) -> Option<PaperId> {
        let papers: Vec<Paper> = self
            .call(
                cx,
                "workspace.list_papers",
                json!({ "limit": 10_000, "offset": 0, "sort": "added" }),
            )
            .await
            .ok()?;
        papers
            .into_iter()
            .find(|p| p.file.hash.to_string() == hash)
            .map(|p| p.id)
    }

    /// An event of another engine that is kept as provenance.
    async fn on_event(&self, cx: &Cx, kind: &str, data: &Value, at_ms: i64) {
        match kind {
            ep_understanding_events::EXPLAINED => {
                let paper = match data["paper"].as_str().and_then(|p| p.parse().ok()) {
                    Some(p) => Some(p),
                    None => match data["file"].as_str() {
                        Some(h) => self.paper_of_file(cx, h).await,
                        None => None,
                    },
                };
                let page = u32::try_from(data["page"].as_u64().unwrap_or(0)).unwrap_or(0);
                let sources = data["sources"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|s| SourceRef {
                        paper,
                        page: u32::try_from(s["page"].as_u64().unwrap_or(0)).unwrap_or(0),
                        quote: s["quote"].as_str().unwrap_or_default().to_string(),
                    })
                    .collect();
                let about = data["about"].as_str().unwrap_or_default();
                let text = data["text"].as_str().unwrap_or_default();
                if text.is_empty() {
                    return;
                }
                let text = if about.is_empty() {
                    format!("p. {page}: {text}")
                } else {
                    format!("“{about}” (p. {page}): {text}")
                };
                self.remember(
                    cx,
                    Provenance {
                        id: entry_id(cx),
                        paper,
                        kind: ProvenanceKind::Explanation,
                        at_ms,
                        text,
                        model: data["model"].as_str().map(str::to_string),
                        assets: data["assets"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|a| a.as_str().map(str::to_string))
                            .collect(),
                        sources,
                        chat: None,
                        edited: None,
                    },
                )
                .await;
            }
            ep_document_contract::intel_events::PREPARED => {
                if let Some(file) = data["file"]["hash"].as_str() {
                    self.prepared(cx, file).await;
                }
            }
            ep_inference_contract::events::NETWORK_REQUEST => self.other_request(data, at_ms),
            ep_annotation_events::CHANGED => {
                let Some(paper) = data["paper"].as_str().and_then(|p| p.parse().ok()) else {
                    return;
                };
                let lines: Vec<String> = data["changes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(annotation_line)
                    .collect();
                if lines.is_empty() {
                    return;
                }
                self.remember(
                    cx,
                    Provenance {
                        id: entry_id(cx),
                        paper: Some(paper),
                        kind: ProvenanceKind::Annotation,
                        at_ms,
                        text: lines.join("\n"),
                        model: None,
                        assets: vec![],
                        sources: vec![],
                        chat: None,
                        edited: None,
                    },
                )
                .await;
            }
            _ => {}
        }
    }

    /// Subscribe to explanations and annotation edits; listen at once when a runtime runs,
    /// otherwise when the host calls [`Knowledge::listen`] from its runtime.
    pub(crate) fn listen_for_provenance(self: &Arc<Self>, bus: &Arc<Bus>) {
        let subs = [
            ep_understanding_events::EXPLAINED,
            ep_annotation_events::CHANGED,
            ep_inference_contract::events::NETWORK_REQUEST,
            ep_document_contract::intel_events::PREPARED,
        ]
        .map(|prefix| bus.events().subscribe(prefix));
        self.waiting.lock().extend(subs);
        if tokio::runtime::Handle::try_current().is_ok() {
            self.listen();
        }
    }

    /// Start keeping explanations and annotation edits as provenance (call from the runtime;
    /// `register` does it when it runs in one).
    ///
    /// # Panics
    /// Outside a Tokio runtime.
    pub fn listen(self: &Arc<Self>) {
        let subs: Vec<_> = std::mem::take(&mut *self.waiting.lock());
        for mut sub in subs {
            let me = Arc::downgrade(self);
            tokio::spawn(async move {
                let cx = Cx::new(
                    Actor::System,
                    Uuid::nil(),
                    Arc::new(SystemClock),
                    Arc::new(RandomIds),
                );
                loop {
                    match sub.recv().await {
                        Recv::Event(e) => {
                            let Some(me) = me.upgrade() else { return };
                            me.on_event(&cx, &e.kind, &e.data, e.at_ms).await;
                        }
                        Recv::Missed(n) => tracing::warn!(n, "provenance events missed"),
                        Recv::Closed => return,
                    }
                }
            });
        }
    }

    /// `knowledge.history`: what AI said and what changed about a paper, newest first.
    pub(crate) async fn history(
        &self,
        cx: &Cx,
        i: GetProvenance,
    ) -> Result<Vec<Provenance>, CommandError> {
        self.call(cx, "workspace.provenance", json!(i)).await
    }

    /// `knowledge.edit_memory`: the person's correction, kept beside the original.
    pub(crate) async fn edit_memory(
        &self,
        cx: &Cx,
        i: EditProvenance,
    ) -> Result<Provenance, CommandError> {
        self.call(cx, "workspace.edit_provenance", json!(i)).await
    }

    /// `knowledge.forget`: delete entries. The person approved this command; the Workspace's own
    /// deletion is sent with the same approval.
    pub(crate) async fn forget(&self, cx: &Cx, i: ForgetProvenance) -> Result<(), CommandError> {
        let bus = self.bus()?;
        let mut env = Envelope::new("workspace.forget_provenance", json!(i));
        env.actor = cx.actor.clone();
        match bus.call(env.clone()).await {
            Ok(_) => Ok(()),
            Err(CommandError::NeedsApproval { rule, .. }) => {
                let mut env = Envelope::new("workspace.forget_provenance", json!(i));
                env.actor = cx.actor.clone();
                env.approved.insert(rule);
                bus.call(env).await.map(|_| ())
            }
            Err(e) => Err(e),
        }
    }
}

/// Event names of other engines that are kept as provenance.
mod ep_understanding_events {
    pub const EXPLAINED: &str = "understanding.explained";
}
mod ep_annotation_events {
    pub const CHANGED: &str = "document.annotations_changed";
}

#[cfg(test)]
mod tests {
    use super::*;
    use ep_knowledge_contract::{OutsideSource, WebSource};

    #[test]
    fn entries_of_one_moment_have_their_own_ids() {
        let cx = Cx::new(
            Actor::System,
            Uuid::nil(),
            Arc::new(SystemClock),
            Arc::new(RandomIds),
        );
        let ids: std::collections::HashSet<String> = (0..1000).map(|_| entry_id(&cx)).collect();
        assert_eq!(ids.len(), 1000);
    }

    #[test]
    fn an_answer_is_kept_with_what_it_was_made_from() {
        let web = WebSource {
            n: 1,
            title: "Heat".into(),
            url: None,
            source: "Wikipedia".into(),
            quote: "Heat is".into(),
        };
        // The papers had nothing; the web did.
        let mut t = ChatTurn {
            status: TurnStatus::Outside,
            web: vec![web],
            mode: ChatMode::Facts,
            ..ChatTurn::default()
        };
        assert_eq!(sources(&t)[0].quote, "Heat");
        assert!(asked(&t).contains(&"chat.web_note@1".to_string()));
        assert!(!asked(&t).contains(&"chat.outside@1".to_string()));
        // From abstracts.
        t.web.clear();
        t.outside = vec![OutsideSource {
            title: "A work".into(),
            url: None,
            source: "open_alex".into(),
        }];
        assert_eq!(sources(&t)[0].quote, "A work");
        assert!(asked(&t).contains(&"chat.outside@1".to_string()));
        // Works that were found but not answered from are no source.
        t.status = TurnStatus::CannotAnswer;
        assert_eq!(sources(&t).len(), 0);
        t.mode = ChatMode::QuickRead;
        assert_eq!(asked(&t), ["quick_read@1"]);
    }
}
