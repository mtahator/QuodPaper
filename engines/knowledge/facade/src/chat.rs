//! Chatting with papers (contract: *Chatting with papers*). Code searches first; the model may look
//! for exact words (`find_in_paper`) or passages by meaning (`search`) up to three times, then
//! answers from the numbered evidence only; code checks the cites and the numbers.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ep_bus::{CommandError, Cx, Envelope, Task};
use ep_document_contract::SearchResult as DocResult;
use ep_inference_client::{Ask, Correction};
use ep_inference_contract::{Message, Role as Who};
use ep_knowledge_contract::{
    Chat, ChatFact, ChatInfo, ChatMode, ChatRequest, ChatStep, ChatTurn, Chatting, Cite, Looked,
    OutsideSource, PaperId, Passage, PassageSearch, QuickReadRequest, Role, ScholarName,
    ScholarSearch, Scope, SearchPlan, Step, Tool, TurnStatus, WebSource, Work, errors, events,
};
use ep_knowledge_core::chat::{
    Evidence, check_answer, cites, evidence_block, exact_terms, refuses, room,
    without_closing_refusal,
};
use ep_knowledge_core::tables::faults as table_faults;
use ep_knowledge_core::{content, head};
use ep_types::PageQuad;
use ep_workspace_contract::KeptChat;
use parking_lot::Mutex;
use serde_json::{Value, json};

use super::digest::Item;
use super::meanings::{own_words, text_of};
use super::settle::{Asked, Question, Reply};
use super::tables;
use super::{Knowledge, PROMPTS};

/// Tool steps before the model must answer.
const TOOLS: usize = 2;
/// Passages found by code before the model is asked.
const FIRST: u32 = 8;
/// Time the model may spend looking further before it answers (ms).
const LOOK_MS: i64 = 20_000;
/// Passages of the sections a question names, per paper, and their characters.
const SECTION_PASSAGES: usize = 6;
const SECTION_CHARS: usize = 6000;
/// Passages found before the model looks further.
const PLANNED_MOST: usize = 12;
/// The same for a question that asks several things, and those found for each of them.
const PARTS_MOST: usize = 16;
const PART_MOST: usize = 6;
const PART_SECTIONS: usize = 3;
/// Exact hits per look.
const EXACT: usize = 12;
/// Facts taken with a question.
const GIVEN: usize = 12;
/// Questions and answers of the chat given to the model.
const HISTORY: usize = 4;
/// Papers whose files are searched for exact words.
const EXACT_PAPERS: usize = 20;

/// Summaries of sections given in Understanding mode, per paper.
const OVERVIEW_SECTIONS: usize = 10;
/// Papers whose understanding is given.
const OVERVIEW_PAPERS: usize = 3;

/// Words about how to answer, not what about: kept out of web searches.
const ASKING: &[&str] = &[
    "answer",
    "answers",
    "brief",
    "briefly",
    "short",
    "shortly",
    "list",
    "points",
    "bullet",
    "bullets",
    "explain",
    "describe",
    "summary",
    "summarise",
    "summarize",
    "detail",
    "details",
    "detailed",
    "simple",
    "simply",
    "words",
    "sentence",
    "sentences",
    "tell",
    "write",
];

/// Whether a word of the question goes into a search of outside sources.
fn searched(w: &str) -> bool {
    !ep_knowledge_core::is_stop(w) && !ASKING.contains(&w.to_lowercase().as_str())
}

const NOT_SAID: &str = "The paper does not say.";

/// Works from outside sources read for an answer.
const OUTSIDE_WORKS: usize = 4;
/// Characters of web text shown to the model, in all.
const WEB_CHARS: usize = 3000;
/// Sources asked when Web is on.
const WEB_SOURCES: [ScholarName; 3] = [
    ScholarName::Wikipedia,
    ScholarName::OpenAlex,
    ScholarName::SemanticScholar,
];

/// A web text read for an answer.
#[derive(Debug, Clone)]
struct WebText {
    n: u32,
    title: String,
    url: Option<String>,
    source: String,
    text: String,
}

/// A source's short name, as shown on its chip.
fn source_name(s: ScholarName) -> &'static str {
    match s {
        ScholarName::Wikipedia => "Wikipedia",
        ScholarName::OpenAlex => "OpenAlex",
        ScholarName::SemanticScholar => "Semantic Scholar",
        ScholarName::Arxiv => "arXiv",
        ScholarName::Crossref => "Crossref",
        ScholarName::EuropePmc => "Europe PMC",
        ScholarName::Entry => "",
    }
}

/// Numbered web texts, as data for the model, after the passages.
fn web_block(web: &[WebText]) -> String {
    let mut out = String::new();
    for w in web {
        let line = format!("[{}] (web: {} - {}) {}\n", w.n, w.source, w.title, w.text);
        if out.len() + line.len() > WEB_CHARS {
            break;
        }
        out.push_str(&line);
    }
    out
}

/// A piece of evidence with what is needed to cite it.
#[derive(Debug, Clone)]
pub(super) struct Found {
    pub(super) ev: Evidence,
    pub(super) paper: PaperId,
    pub(super) passage: Option<String>,
    pub(super) quads: Vec<PageQuad>,
    /// It is a table, or a part of one, as lines of text.
    pub(super) table: bool,
    /// The tables it lies on, read cell by cell.
    pub(super) tables: Vec<Arc<tables::TableRead>>,
}

/// A search in its own words, however they are put: the same one is not made twice.
fn search_key(words: &str) -> String {
    let mut w: Vec<String> = content(words).collect();
    w.sort_unstable();
    w.dedup();
    if w.is_empty() {
        words.trim().to_lowercase()
    } else {
        w.join(" ")
    }
}

/// The first of each list, then the second of each: every part has its best passages first.
fn in_turns(lists: Vec<Vec<Found>>) -> Vec<Found> {
    let mut out = vec![];
    let mut lists: Vec<_> = lists.into_iter().map(Vec::into_iter).collect();
    loop {
        let more: Vec<Found> = lists.iter_mut().filter_map(Iterator::next).collect();
        if more.is_empty() {
            return out;
        }
        add_new(&mut out, more, usize::MAX);
    }
}

/// "1 passage", "7 passages".
fn passages_said(n: usize) -> String {
    format!("{n} passage{}", if n == 1 { "" } else { "s" })
}

fn step_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "enough": { "type": "boolean" },
            "missing": { "type": "string", "maxLength": 160 },
            "queries": { "type": "array", "items": { "type": "string", "maxLength": 80 }, "maxItems": 3 },
            "exact": { "type": "array", "items": { "type": "string", "maxLength": 40 }, "maxItems": 3 },
            "sections": { "type": "array", "maxItems": 3, "items": { "enum": [
                "introduction", "background", "method", "data", "results", "discussion", "conclusion", "appendix"
            ] } }
        },
        "required": ["enough", "missing", "queries", "exact", "sections"],
        "additionalProperties": false
    })
}

/// Numbered abstracts of outside works, as data for the model.
fn abstracts(read: &[&Work]) -> String {
    read.iter()
        .enumerate()
        .map(|(n, w)| {
            format!(
                "[{}] {} ({}): {}",
                n + 1,
                w.title,
                w.year.map(|y| y.to_string()).unwrap_or_default(),
                w.r#abstract.as_deref().unwrap_or_default()
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn new_id(cx: &Cx) -> String {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    format!(
        "c-{}-{}",
        cx.clock.now_ms(),
        N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    )
}

fn info(c: &Chat) -> ChatInfo {
    ChatInfo {
        id: c.id.clone(),
        title: c.title.clone(),
        scope: c.scope.clone(),
        turns: u32::try_from(c.turns.len()).unwrap_or(u32::MAX),
        updated_ms: c.updated_ms,
    }
}

impl Knowledge {
    fn say_chat(
        &self,
        cx: &Cx,
        stream: Option<&str>,
        chat: &str,
        step: ChatStep,
        text: Option<String>,
        turn: Option<ChatTurn>,
    ) {
        let (Some(id), Ok(bus)) = (stream, self.bus()) else {
            return;
        };
        let e = Chatting {
            id: id.to_string(),
            chat: chat.to_string(),
            step,
            text,
            detail: None,
            turn,
        };
        bus.events()
            .publish(events::CHATTING, json!(e), cx.clock.now_ms());
    }

    /// A step with what is being done, for the person.
    pub(super) fn say_detail(
        &self,
        cx: &Cx,
        stream: Option<&str>,
        chat: &str,
        step: ChatStep,
        detail: Option<String>,
    ) {
        let (Some(id), Ok(bus)) = (stream, self.bus()) else {
            return;
        };
        let e = Chatting {
            id: id.to_string(),
            chat: chat.to_string(),
            step,
            text: None,
            detail,
            turn: None,
        };
        bus.events()
            .publish(events::CHATTING, json!(e), cx.clock.now_ms());
    }

    /// The chats kept, newest first.
    pub(crate) async fn kept_chats(
        &self,
        cx: &Cx,
        ids: Option<Vec<String>>,
        paper: Option<PaperId>,
    ) -> Result<Vec<Chat>, CommandError> {
        let kept: Vec<KeptChat> = self
            .call(
                cx,
                "workspace.get_chats",
                json!({ "ids": ids, "paper": paper }),
            )
            .await?;
        let mut out: Vec<Chat> = kept
            .into_iter()
            .filter_map(|k| serde_json::from_value(k.data).ok())
            .collect();
        out.sort_by_key(|c: &Chat| std::cmp::Reverse(c.updated_ms));
        Ok(out)
    }

    /// The chats, as a list.
    pub(crate) async fn chats(
        &self,
        cx: &Cx,
        scope: Option<Scope>,
    ) -> Result<Vec<ChatInfo>, CommandError> {
        let paper = scope
            .and_then(|s| s.papers)
            .and_then(|p| p.first().copied());
        Ok(self
            .kept_chats(cx, None, paper)
            .await?
            .iter()
            .map(info)
            .collect())
    }

    /// One chat.
    pub(crate) async fn chat(&self, cx: &Cx, id: String) -> Result<Option<Chat>, CommandError> {
        Ok(self.kept_chats(cx, Some(vec![id]), None).await?.pop())
    }

    /// Keep a chat; without `cx`'s cancel, so a stopped answer is kept too.
    async fn save_chat(&self, c: &Chat, papers: &[PaperId]) -> Result<(), CommandError> {
        let bus = self.bus()?;
        bus.call(Envelope::new(
            "workspace.save_chat",
            json!({ "id": c.id, "papers": papers, "data": c }),
        ))
        .await
        .map(|_| ())
    }

    /// Rename a chat.
    pub(crate) async fn rename_chat(
        &self,
        cx: &Cx,
        id: String,
        title: String,
    ) -> Result<ChatInfo, CommandError> {
        let mut c = self
            .chat(cx, id.clone())
            .await?
            .ok_or_else(|| CommandError::failed(errors::NO_CHAT, id))?;
        c.title = head(title.trim(), 120).to_string();
        let papers = c.scope.papers.clone().unwrap_or_default();
        self.save_chat(&c, &papers).await?;
        Ok(info(&c))
    }

    /// Remove a chat.
    pub(crate) async fn remove_chat(&self, cx: &Cx, id: String) -> Result<(), CommandError> {
        self.call::<Value>(cx, "workspace.remove_chat", json!({ "id": id }))
            .await
            .map(|_| ())
    }

    /// Exact words in the papers' files.
    async fn find_exact(
        &self,
        cx: &Cx,
        items: &[Item],
        words: &[String],
        start: u32,
    ) -> Result<Vec<Found>, CommandError> {
        if words.is_empty() || items.is_empty() {
            return Ok(vec![]);
        }
        let files: Vec<String> = items.iter().map(|p| p.file.hash.to_string()).collect();
        let terms: Vec<Value> = words.iter().map(|t| json!({ "text": t })).collect();
        let r: DocResult = self
            .call(
                cx,
                "document.search",
                json!({
                    "papers": files,
                    "terms": terms,
                    "context": { "unit": "words", "before": 30, "after": 30, "merge_within": 20 },
                    "scope": { "exclude_sections": ["References", "Bibliography"] },
                    "limits": { "max_hits": EXACT, "max_hits_per_term": 6, "max_context_chars": 3000 }
                }),
            )
            .await?;
        let several = items.len() > 1;
        Ok(r.hits
            .into_iter()
            .enumerate()
            .filter_map(|(k, h)| {
                let item = items
                    .iter()
                    .find(|p| p.file.hash.to_string() == h.paper.0)?;
                let paper: PaperId = item.id.parse().ok()?;
                Some(Found {
                    ev: Evidence {
                        n: start + u32::try_from(k).unwrap_or(0),
                        paper_title: if several {
                            head(&item.title, 50).to_string()
                        } else {
                            String::new()
                        },
                        page: h.page,
                        text: ep_knowledge_core::squash(&format!(
                            "{}{}{}",
                            h.before, h.matched, h.after
                        )),
                        lead: None,
                        summary: false,
                    },
                    paper,
                    passage: None,
                    table: false,
                    quads: h.rects.iter().map(PageQuad::from_rect).collect(),
                    tables: vec![],
                })
            })
            .collect())
    }

    /// The paper as a whole, for Understanding: each paper's summary and its sections'
    /// summaries from the stored digest (marked "(summary)"), else the paper's opening passages.
    async fn overview(
        &self,
        cx: &Cx,
        scope: &Scope,
        items: &[Item],
    ) -> Result<Vec<Found>, CommandError> {
        let several = items.len() > 1;
        let mut out: Vec<Found> = vec![];
        for item in items.iter().take(OVERVIEW_PAPERS) {
            let Ok(paper) = item.id.parse::<PaperId>() else {
                continue;
            };
            let title = if several {
                head(&item.title, 50).to_string()
            } else {
                String::new()
            };
            let digest = self
                .stored(cx, Some(&item.id))
                .await
                .unwrap_or_default()
                .into_iter()
                .find(|d| !d.summary.trim().is_empty() || !d.sections.is_empty());
            let Some(d) = digest else {
                // Not understood yet: the opening (title, abstract, introduction) stands in.
                let start = u32::try_from(out.len()).unwrap_or(0) + 1;
                let first = self
                    .find_passages(
                        cx,
                        &item.title,
                        scope,
                        std::slice::from_ref(item),
                        start,
                        3,
                        true,
                    )
                    .await
                    .unwrap_or_default();
                out.extend(first);
                continue;
            };
            let mut add = |page: u32, text: String| {
                out.push(Found {
                    ev: Evidence {
                        n: u32::try_from(out.len()).unwrap_or(0) + 1,
                        paper_title: title.clone(),
                        page: page.max(1),
                        text,
                        lead: None,
                        summary: true,
                    },
                    paper,
                    passage: None,
                    table: false,
                    quads: vec![],
                    tables: vec![],
                });
            };
            if !d.summary.trim().is_empty() {
                add(1, format!("(summary of the paper) {}", d.summary.trim()));
            }
            for sec in d
                .sections
                .iter()
                .filter(|x| !x.summary.trim().is_empty())
                .take(OVERVIEW_SECTIONS)
            {
                add(
                    sec.pages.0,
                    format!(
                        "(summary of {}) {}",
                        head(&sec.title, 60),
                        sec.summary.trim()
                    ),
                );
            }
        }
        Ok(out)
    }

    /// The sections a question needs, in reading order: for a question about the paper as a whole
    /// its first page (title, abstract) and then those sections, within a budget per paper.
    async fn read_sections(
        &self,
        cx: &Cx,
        items: &[Item],
        plan: &ep_knowledge_core::plan::Plan,
    ) -> Vec<Found> {
        if plan.roles.is_empty() && !plan.whole {
            return vec![];
        }
        let several = items.len() > 1;
        let mut out: Vec<Found> = vec![];
        for item in items.iter().take(OVERVIEW_PAPERS) {
            let Ok(paper) = item.id.parse::<PaperId>() else {
                continue;
            };
            let Ok(all) = self.passages_of(cx, paper).await else {
                continue;
            };
            let skip = |p: &Passage| {
                matches!(
                    p.role,
                    Role::References | Role::Administrative | Role::Legal
                )
            };
            let mut picked: Vec<&Passage> = vec![];
            if plan.whole {
                picked.extend(all.iter().filter(|p| p.pages[0] == 1 && !skip(p)).take(3));
            }
            // The roles in the order the question names them, and in each the passages with the
            // question's cue words first; then shown in reading order.
            let cued = |p: &Passage| {
                let low = p.text.to_lowercase();
                plan.cues
                    .iter()
                    .filter(|c| low.contains(c.as_str()))
                    .count()
            };
            for role in &plan.roles {
                let mut of: Vec<&Passage> =
                    all.iter().filter(|p| p.role == *role && !skip(p)).collect();
                of.sort_by_key(|p| (std::cmp::Reverse(cued(p).min(2)), p.n));
                for p in of {
                    if !picked.iter().any(|q| q.id == p.id) {
                        picked.push(p);
                    }
                }
            }
            let mut chars = 0;
            let mut taken: Vec<&Passage> = vec![];
            for p in picked {
                if taken.len() >= SECTION_PASSAGES || chars > SECTION_CHARS {
                    break;
                }
                chars += p.text.chars().count();
                taken.push(p);
            }
            taken.sort_by_key(|p| p.n);
            for p in taken {
                out.push(Found {
                    ev: Evidence {
                        n: 0,
                        paper_title: if several {
                            head(&item.title, 50).to_string()
                        } else {
                            String::new()
                        },
                        page: p.pages[0],
                        text: p.text.clone(),
                        lead: p.lead.clone(),
                        summary: false,
                    },
                    paper,
                    passage: Some(p.id.clone()),
                    table: p.table,
                    quads: p.quads.clone(),
                    tables: vec![],
                });
            }
        }
        out
    }

    /// Passages by words and meaning, as evidence (`all`: also those not naming the words).
    #[allow(clippy::too_many_arguments)] // one search, its numbering and its filter
    async fn find_passages(
        &self,
        cx: &Cx,
        query: &str,
        scope: &Scope,
        items: &[Item],
        start: u32,
        limit: u32,
        all: bool,
    ) -> Result<Vec<Found>, CommandError> {
        let r = self
            .search(
                cx,
                PassageSearch {
                    query: query.to_string(),
                    scope: scope.clone(),
                    limit: Some(limit),
                    kinds: vec![],
                },
            )
            .await?;
        let words: Vec<String> = content(query).collect();
        let several = items.len() != 1;
        Ok(r.hits
            .into_iter()
            // A passage that names nothing of the question is no evidence.
            .filter(|h| {
                all || words.is_empty()
                    || !h.terms.is_empty()
                    || h.vector_rank.is_some_and(|v| v <= 3)
            })
            .enumerate()
            .map(|(k, h)| {
                let title = items
                    .iter()
                    .find(|i| i.id == h.passage.paper.to_string())
                    .map(|i| head(&i.title, 50).to_string())
                    .unwrap_or_default();
                Found {
                    ev: Evidence {
                        n: start + u32::try_from(k).unwrap_or(0),
                        paper_title: if several { title } else { String::new() },
                        page: h.passage.pages[0],
                        text: h.passage.text.clone(),
                        lead: h.passage.lead.clone(),
                        summary: false,
                    },
                    paper: h.passage.paper,
                    passage: Some(h.passage.id.clone()),
                    table: h.passage.table,
                    quads: h.passage.quads.clone(),
                    tables: vec![],
                }
            })
            .collect())
    }

    /// Ask a chat.
    ///
    /// # Errors
    /// No such chat, or an engine failed.
    #[allow(clippy::too_many_lines)] // one answer, step by step
    pub async fn paper_chat(&self, cx: &Cx, i: ChatRequest) -> Result<ChatTurn, CommandError> {
        let question = i.question.trim().to_string();
        if question.is_empty() {
            return Err(CommandError::failed(
                errors::NOTHING_TO_FIND,
                "ask a question",
            ));
        }
        let asked = cx.clock.now_ms();
        // Read without the cancel, so that a question stopped at once finds its chat.
        let free = Cx::new(
            cx.actor.clone(),
            cx.correlation,
            cx.clock.clone(),
            cx.ids.clone(),
        );
        // The answer ends with the model it begins with.
        let voice = self.model.chat_with(cx, i.model.as_deref()).await?;
        let mut chat = match &i.chat {
            Some(id) => self
                .chat(&free, id.clone())
                .await?
                .ok_or_else(|| CommandError::failed(errors::NO_CHAT, id.clone()))?,
            None => Chat {
                id: new_id(cx),
                title: head(&question, 80).to_string(),
                scope: i.scope.clone().unwrap_or_default(),
                turns: vec![],
                created_ms: asked,
                updated_ms: asked,
                model: None,
            },
        };
        if voice.model.is_some() {
            chat.model.clone_from(&voice.model);
        }
        let sid = i.stream.as_ref().map(|s| s.id.clone());
        let mode = i.mode;
        let looked = looked(&i);
        let kept = AtomicBool::new(false);
        let papers = chat.scope.papers.clone();
        let r = self
            .answer_in(cx, i, question.clone(), chat.clone(), asked, &kept)
            .await;
        // Stopped before anything was said: the question is kept all the same.
        if matches!(r, Err(CommandError::Cancelled)) && !kept.load(Ordering::Relaxed) {
            let turn = ChatTurn {
                question,
                status: TurnStatus::Stopped,
                looked,
                mode,
                asked_ms: asked,
                ..ChatTurn::default()
            };
            let _ = self.finish(cx, sid.as_deref(), chat, turn, papers).await;
        }
        r
    }

    #[allow(clippy::too_many_lines)] // the steps of one answer, in order
    async fn answer_in(
        &self,
        cx: &Cx,
        i: ChatRequest,
        question: String,
        chat: Chat,
        asked: i64,
        kept: &AtomicBool,
    ) -> Result<ChatTurn, CommandError> {
        let stream = i.stream.as_ref().map(|s| s.id.clone());
        let sid = stream.as_deref();
        // Quick Read of more than one paper is answered as Understanding.
        let understand = matches!(i.mode, ChatMode::Understanding | ChatMode::QuickRead);
        let papers = self.scope_papers(cx, &chat.scope).await?;
        let _mark = self.mark(cx, papers.clone(), vec![]).await;
        // Quick Read of one paper: its answer, approach and caveats, each point cited.
        if i.mode == ChatMode::QuickRead
            && let Some([paper]) = papers.as_deref()
        {
            self.say_detail(
                cx,
                sid,
                &chat.id,
                ChatStep::Reading,
                Some("Quick read".to_string()),
            );
            let q = self
                .quick_read(
                    cx,
                    QuickReadRequest {
                        paper: *paper,
                        question: question.clone(),
                    },
                )
                .await?;
            let (answer, cites) = crate::reading::quick_turn(&q);
            let addressed = q.addressed && !cites.is_empty();
            let turn = ChatTurn {
                question,
                answer: if answer.is_empty() {
                    "Not found in the passages read.".to_string()
                } else {
                    answer
                },
                status: if addressed {
                    TurnStatus::Supported
                } else {
                    TurnStatus::CannotAnswer
                },
                cites,
                mode: ChatMode::QuickRead,
                model: Some(q.model),
                asked_ms: asked,
                ..ChatTurn::default()
            };
            return self.finish(cx, sid, chat, turn, papers.clone()).await;
        }
        let mut items = vec![];
        let mut turn_steps: Vec<Step> = vec![];
        if let Some(ps) = &papers {
            // One paper that is gone does not end a question to several.
            for p in ps.iter().take(EXACT_PAPERS) {
                if let Some(i) = self.item_there(cx, *p).await? {
                    items.push(i);
                }
            }
            if let (true, Some(p)) = (items.is_empty(), ps.first()) {
                items.push(self.item(cx, *p).await?);
            }
        }
        // 1. What the question needs (plan 2026-12-12 B2): the sections it names, read in order,
        // then the question and the words the paper would use, searched.
        self.say_detail(cx, sid, &chat.id, ChatStep::Planning, None);
        let plan = ep_knowledge_core::plan::plan(&question);
        let mut found = vec![];
        // Found before the question was asked: only of this chat's papers.
        let mut given = given(&i.facts, papers.as_deref());
        // The searches made, so that none is made twice.
        let mut searched: HashSet<String> = HashSet::from([search_key(&question)]);
        // A question that asks several things is searched thing by thing: one search for all of
        // it finds the passages of its first half.
        let mut parts: Vec<Asked> = vec![];
        let mut lists: Vec<Vec<Found>> = vec![];
        for part in ep_knowledge_core::plan::parts(&question) {
            self.say_detail(
                cx,
                sid,
                &chat.id,
                ChatStep::Searching,
                Some(format!("Searching \"{}\"", head(&part.text, 60))),
            );
            let own = ep_knowledge_core::plan::plan(&part.text);
            let mut list = if own.roles.is_empty() {
                vec![]
            } else {
                self.read_sections(cx, &items, &own).await
            };
            list.truncate(PART_SECTIONS);
            searched.insert(search_key(&part.query));
            let more = self
                .find_passages(cx, &part.query, &chat.scope, &items, 1, FIRST, understand)
                .await?;
            add_new(&mut list, more, PART_MOST);
            turn_steps.push(Step {
                tool: Tool::Search,
                input: part.text.clone(),
                hits: u32::try_from(list.len()).unwrap_or(0),
            });
            let passages = list.iter().filter_map(|f| f.passage.clone()).collect();
            parts.push(Asked { part, passages });
            lists.push(list);
        }
        let most = if parts.is_empty() {
            PLANNED_MOST
        } else {
            found = in_turns(lists);
            PARTS_MOST
        };
        let read_sections = parts.is_empty() && !plan.roles.is_empty();
        if read_sections {
            let names = role_names(&plan.roles);
            self.say_detail(
                cx,
                sid,
                &chat.id,
                ChatStep::Reading,
                Some(format!("Looking in {names}")),
            );
            found = self.read_sections(cx, &items, &plan).await;
            turn_steps.push(Step {
                tool: Tool::ReadSection,
                input: names,
                hits: u32::try_from(found.len()).unwrap_or(0),
            });
        }
        self.say_detail(
            cx,
            sid,
            &chat.id,
            ChatStep::Searching,
            Some(format!("Searching \"{}\"", head(&question, 60))),
        );
        let hits = self
            .find_passages(cx, &question, &chat.scope, &items, 1, FIRST, understand)
            .await?;
        add_new(&mut found, hits, most);
        for q in plan.queries.iter().skip(1) {
            if found.len() >= most {
                break;
            }
            if !searched.insert(search_key(q)) {
                continue;
            }
            self.say_detail(
                cx,
                sid,
                &chat.id,
                ChatStep::Searching,
                Some(format!("Searching \"{q}\"")),
            );
            let more = self
                .find_passages(cx, q, &chat.scope, &items, 1, 4, false)
                .await?;
            let hits = add_new(&mut found, more, most);
            turn_steps.push(Step {
                tool: Tool::Search,
                input: q.clone(),
                hits,
            });
        }
        if items.is_empty() {
            // The whole library: exact words in the papers the passages came from.
            let mut seen = vec![];
            let mut gone = vec![];
            for f in given.iter().chain(&found) {
                if !seen.contains(&f.paper) && !gone.contains(&f.paper) && seen.len() < 5 {
                    if let Some(i) = self.item_there(cx, f.paper).await? {
                        seen.push(f.paper);
                        items.push(i);
                    } else {
                        gone.push(f.paper);
                    }
                }
            }
            given.retain(|f| !gone.contains(&f.paper));
            found.retain(|f| !gone.contains(&f.paper));
        }
        let exact = exact_terms(&question);
        searched.extend(exact.iter().map(|w| format!("exact: {}", w.to_lowercase())));
        let more = self.find_exact(cx, &items, &exact, 0).await?;
        add_new(&mut found, more, usize::MAX);
        if !given.is_empty() {
            if items.len() > 1 {
                for f in &mut given {
                    let of = items.iter().find(|i| i.id == f.paper.to_string());
                    f.ev.paper_title = of
                        .map(|i| head(&i.title, 50).to_string())
                        .unwrap_or_default();
                }
            }
            let rest = std::mem::replace(&mut found, given);
            add_new(&mut found, rest, usize::MAX);
        }
        // Understanding knows the paper as a whole too (its digest, else its opening): after the
        // passages, which hold the answer.
        if understand {
            let overview = self.overview(cx, &chat.scope, &items).await?;
            add_new(&mut found, overview, usize::MAX);
        }
        renumber(&mut found);
        let several = items.len() > 1;
        let room = room(self.model.context(cx, "chat.answer").await);
        let mut turn = ChatTurn {
            question: question.clone(),
            asked_ms: asked,
            mode: i.mode,
            steps: turn_steps,
            looked: looked(&i),
            plan: Some(SearchPlan {
                whole: plan.whole,
                about_paper: plan.about_paper,
                roles: plan.roles.clone(),
                queries: plan.queries.clone(),
            }),
            ..ChatTurn::default()
        };
        // A question about the paper itself is not sent to the web; a concept goes with its own
        // words only (B5).
        let mut web = if i.web && !plan.about_paper {
            let words = plan
                .queries
                .first()
                .cloned()
                .unwrap_or_else(|| question.clone());
            self.web_texts(cx, sid, &chat.id, &words).await
        } else {
            vec![]
        };
        if found.is_empty() && web.is_empty() {
            return self.not_said(cx, sid, chat, turn, papers, i.outside).await;
        }
        // 2. Until the passages are enough (B4): the model says what is missing and how to find
        // it (searches, exact words, sections), at most three rounds and a time budget.
        let history: Vec<Message> = chat
            .turns
            .iter()
            .rev()
            .take(HISTORY)
            .rev()
            .flat_map(|t| {
                [
                    Message::user(t.question.clone()),
                    Message {
                        role: Who::Assistant,
                        content: ep_knowledge_core::chat::without_cites(&t.answer),
                    },
                ]
            })
            .collect();
        let evs = |found: &[Found]| found.iter().map(|f| f.ev.clone()).collect::<Vec<_>>();
        let mut model = None;
        let started = cx.clock.now_ms();
        // The sections a question names were read: they hold the answer, so the model answers
        // without looking further (each look reads every passage again).
        let rounds = if read_sections { 0 } else { TOOLS };
        let step = PROMPTS.get("chat.step")?;
        // What is found from here on was asked for: it is shown after the best of the first.
        let wanted = found.iter().map(|f| f.ev.n).max().unwrap_or(0) + 1;
        for _ in 0..rounds {
            // Nothing in the papers, only web texts: straight to the answer.
            if found.is_empty() || cx.clock.now_ms() - started > LOOK_MS {
                break;
            }
            let mut msgs = vec![Message::system(step.system.as_str())];
            msgs.extend(history.clone());
            msgs.push(Message::user(format!("Question: {question}")));
            let (data, read) = evidence_block(&evs(&found), several, wanted, u32::MAX, room);
            self.say_detail(
                cx,
                sid,
                &chat.id,
                ChatStep::Reading,
                Some(format!(
                    "Reading {} to see if they are enough",
                    passages_said(read.len())
                )),
            );
            let ask = Ask::messages("chat.step", msgs)
                .data(data)
                .schema(step_schema())
                .tokens(step.tokens.unwrap_or(200));
            let reply = self.model.text(cx, ask).await;
            let out = match reply {
                Ok(s) => s,
                // Stopped while looking: kept as stopped, with nothing said.
                Err(CommandError::Cancelled) => {
                    turn.status = TurnStatus::Stopped;
                    turn.model = model;
                    kept.store(true, Ordering::Relaxed);
                    let _ = self.finish(cx, sid, chat, turn, papers).await;
                    return Err(CommandError::Cancelled);
                }
                // The model did not say in a usable way whether this is enough: it answers from
                // what was found.
                Err(e) if ep_inference_client::unreadable(&e) => {
                    tracing::info!(%e, "the look for more was not usable");
                    break;
                }
                // Without a model: the passages found, unsupported.
                Err(e) => {
                    tracing::info!(%e, "chat without a model");
                    turn.fault = fault(&e);
                    turn.status = TurnStatus::Unsupported;
                    turn.cites = found.iter().take(3).map(|f| cite(f, true)).collect();
                    return self.finish(cx, sid, chat, turn, papers).await;
                }
            };
            model = Some(out.model.clone());
            let v: Value = serde_json::from_str(&out.content).unwrap_or_default();
            let mut look = Look::of(&v);
            // What was looked for already is not looked for again.
            look.queries.retain(|q| searched.insert(search_key(q)));
            look.exact
                .retain(|w| searched.insert(format!("exact: {}", w.to_lowercase())));
            look.roles
                .retain(|r| searched.insert(format!("section: {r:?}")));
            if look.enough || look.nothing() {
                break;
            }
            let before = found.len();
            if !look.roles.is_empty() {
                let names = role_names(&look.roles);
                self.say_detail(
                    cx,
                    sid,
                    &chat.id,
                    ChatStep::Reading,
                    Some(format!("Looking in {names}")),
                );
                let p = ep_knowledge_core::plan::Plan {
                    roles: look.roles.clone(),
                    ..Default::default()
                };
                let more = self.read_sections(cx, &items, &p).await;
                let hits = add_new(&mut found, more, usize::MAX);
                turn.steps.push(Step {
                    tool: Tool::ReadSection,
                    input: names,
                    hits,
                });
            }
            for q in &look.queries {
                self.say_detail(
                    cx,
                    sid,
                    &chat.id,
                    ChatStep::Finding,
                    Some(format!("Searching \"{q}\"")),
                );
                let more = self
                    .find_passages(cx, q, &chat.scope, &items, 0, 6, understand)
                    .await?;
                let hits = add_new(&mut found, more, usize::MAX);
                turn.steps.push(Step {
                    tool: Tool::Search,
                    input: q.clone(),
                    hits,
                });
            }
            if !look.exact.is_empty() {
                self.say_detail(
                    cx,
                    sid,
                    &chat.id,
                    ChatStep::Finding,
                    Some(format!("Finding {}", look.exact.join(", "))),
                );
                let more = self.find_exact(cx, &items, &look.exact, 0).await?;
                let hits = add_new(&mut found, more, usize::MAX);
                turn.steps.push(Step {
                    tool: Tool::FindInPaper,
                    input: look.exact.join(", "),
                    hits,
                });
            }
            renumber_new(&mut found, before);
            // Nothing new: looking again would not help.
            if found.len() == before {
                break;
            }
        }
        // 3. The tables the passages lie on, and those the question names, cell by cell.
        // One the question names and no passage lies on is added after all others.
        let named = found.iter().map(|f| f.ev.n).max().unwrap_or(0) + 1;
        let say = |detail: String| {
            self.say_detail(cx, sid, &chat.id, ChatStep::Reading, Some(detail));
        };
        let mut reading = tables::Reading::new(&question, &say);
        self.with_tables(cx, &mut reading, &items, &mut found).await;
        turn.looked.append(&mut reading.looked);
        let has_tables = found.iter().any(|f| !f.tables.is_empty());
        let (data, seen) = evidence_block(&tables::shown(&found), several, wanted, named, room);
        let table_names = tables::names(&found);
        // 4. The answer, streamed.
        let from = match (seen.len(), table_names.as_str()) {
            (0, _) => "the web".to_string(),
            (n, "") => passages_said(n),
            (n, t) => format!("{}, with {t}", passages_said(n)),
        };
        self.say_detail(
            cx,
            sid,
            &chat.id,
            ChatStep::Answering,
            Some(format!("Writing the answer from {from}")),
        );
        let text = Arc::new(Mutex::new(String::new()));
        let answer_id = sid.map(|s| format!("{s}:answer"));
        let _forward = answer_id
            .as_ref()
            .and_then(|id| self.forward_tokens(cx, sid, id, &chat.id, &text));
        // Web texts are numbered after every passage found.
        for (k, w) in web.iter_mut().enumerate() {
            w.n = u32::try_from(found.len() + k).unwrap_or(0) + 1;
        }
        let mut notes = String::new();
        if has_tables {
            notes.push_str(&PROMPTS.get("chat.table_note")?.system);
        }
        if !web.is_empty() {
            notes.push_str(&PROMPTS.get("chat.web_note")?.system);
        }
        // An abbreviation stands for what each paper says, not for what the model thinks of first.
        let (meanings, differ) = self.told_meanings(cx, &question, &items).await;
        if !meanings.is_empty() {
            notes.push_str(&PROMPTS.get("chat.meaning_note")?.system);
        }
        if differ {
            notes.push_str(&PROMPTS.get("chat.meanings_note")?.system);
        }
        let after = format!("{}\n{meanings}", web_block(&web));
        let asked_for = Question {
            sid,
            chat: &chat.id.clone(),
            text: &question,
            parts: &parts,
            history: &history,
            notes: &notes,
            after: &after,
            items: &items,
            found: &found,
            several,
            wanted,
            named,
            room,
            web: !web.is_empty(),
            understand,
        };
        let prompt = if understand {
            "chat.understand"
        } else {
            "chat.answer"
        };
        let ask = asked_for
            .ask(prompt, &data, None)?
            .stream(answer_id.clone());
        let reply = self.model.text(cx, ask.clone()).await;
        let out = match reply {
            Ok(s) => s,
            Err(CommandError::Cancelled) => {
                turn.answer.clone_from(&text.lock());
                turn.status = TurnStatus::Stopped;
                turn.model = model;
                kept.store(true, Ordering::Relaxed);
                let _ = self.finish(cx, sid, chat, turn, papers).await;
                return Err(CommandError::Cancelled);
            }
            // No model was reached (the sections were read, so nothing asked one before): the
            // passages found, unsupported, as when the step finds no model.
            Err(e) if model.is_none() && !found.is_empty() => {
                tracing::info!(%e, "chat without a model");
                turn.fault = fault(&e);
                turn.status = TurnStatus::Unsupported;
                turn.cites = found.iter().take(3).map(|f| cite(f, true)).collect();
                return self.finish(cx, sid, chat, turn, papers).await;
            }
            Err(e) => return Err(e),
        };
        turn.model = Some(out.model.clone());
        // 5. Checked by code.
        let against = if table_names.is_empty() {
            "the passages".to_string()
        } else {
            format!("the passages and {table_names}")
        };
        self.say_detail(
            cx,
            sid,
            &chat.id,
            ChatStep::Checking,
            Some(format!("Checking every number against {against}")),
        );
        // Before "not in the paper": the passages alone, and each part of the question.
        let mut reply = Reply {
            answer: without_closing_refusal(out.content.trim()),
            refused: false,
            seen,
            ask,
            model: out.model,
            missing: vec![],
            not_asked: vec![],
        };
        let settled = self.settle(cx, &asked_for, &mut reply).await;
        let Reply {
            answer,
            refused,
            seen,
            ask,
            model,
            missing,
            not_asked,
        } = reply;
        turn.model = Some(model);
        if let Err(e) = settled {
            turn.answer = answer;
            turn.status = TurnStatus::Stopped;
            kept.store(true, Ordering::Relaxed);
            let _ = self.finish(cx, sid, chat, turn, papers).await;
            return Err(e);
        }
        if refused {
            return self.not_said(cx, sid, chat, turn, papers, i.outside).await;
        }
        // Only what the model was shown can be cited and counts as a source.
        let shown: Vec<&Found> = found.iter().filter(|f| seen.contains(&f.ev.n)).collect();
        let by_n = |n: u32| shown.iter().find(|f| f.ev.n == n).copied();
        let web_n = |n: u32| web.iter().find(|w| w.n == n);
        let texts = tables::shown(&found);
        let text_of = |n: u32| {
            texts
                .iter()
                .filter(|e| seen.contains(&e.n))
                .find(|e| e.n == n)
                .map(Evidence::read)
                .or_else(|| web_n(n).map(|w| w.text.clone()))
        };
        let source = |ns: &[u32]| {
            let from: Vec<&&Found> = shown
                .iter()
                .filter(|f| ns.is_empty() || ns.contains(&f.ev.n))
                .collect();
            let texts: Vec<String> = from.iter().map(|f| f.ev.read()).collect();
            let tables = from.iter().flat_map(|f| f.tables.iter().map(|t| &t.cells));
            (texts.join("\n"), tables.collect())
        };
        // What the cells contradict goes back to the model once, with what they say.
        let corrected = self
            .model
            .corrected(
                cx,
                ask,
                Correction {
                    task: "chat.correct",
                    words: &PROMPTS.get("chat.correct")?.system,
                    first: answer.clone(),
                },
                |a| {
                    let a = without_closing_refusal(a.trim());
                    (!a.is_empty() && !refuses(&a)).then_some(a)
                },
                |a| table_faults(a, &source),
                |f| format!("\"{}\" - {}", f.sentence.trim(), f.why),
            )
            .await;
        let (answer, faults) = match corrected {
            Ok(r) => r,
            Err(e) => {
                turn.answer = answer;
                turn.status = TurnStatus::Stopped;
                kept.store(true, Ordering::Relaxed);
                let _ = self.finish(cx, sid, chat, turn, papers).await;
                return Err(e);
            }
        };
        let checked = check_answer(&answer, &text_of, &faults);
        // What is left may only say that nothing is given: that is never "supported".
        if !checked.answer.is_empty() && refuses(&checked.answer) {
            return self.not_said(cx, sid, chat, turn, papers, i.outside).await;
        }
        // A sentence that was taken out may have been the whole answer to a part.
        let mut taken_out: Vec<String> = vec![];
        if !parts.is_empty() && !checked.wrong.is_empty() && !checked.answer.is_empty() {
            match self.unanswered(cx, &asked_for, &checked.answer).await {
                Ok(open) => taken_out.extend(
                    open.iter()
                        .map(|k| parts[*k].part.text.clone())
                        .filter(|p| !missing.contains(p) && !not_asked.contains(p)),
                ),
                Err(e) => {
                    turn.answer = checked.answer;
                    turn.status = TurnStatus::Stopped;
                    kept.store(true, Ordering::Relaxed);
                    let _ = self.finish(cx, sid, chat, turn, papers).await;
                    return Err(e);
                }
            }
        }
        let named = cites(&answer);
        turn.cites = named
            .iter()
            .filter_map(|n| by_n(*n))
            .map(|f| cite(f, !checked.wrong.contains(&f.ev.n)))
            .collect();
        turn.web = named
            .iter()
            .filter_map(|n| web_n(*n))
            .map(|w| WebSource {
                n: w.n,
                title: w.title.clone(),
                url: w.url.clone(),
                source: w.source.clone(),
                quote: head(&w.text, 300).to_string(),
            })
            .collect();
        turn.uncited = checked.uncited;
        let mut kept = checked.answer;
        // An abbreviation the model wrote out stands for what the papers say.
        if web.is_empty()
            && let Ok(st) = self.store(cx).await
        {
            let papers = shown.iter().map(|f| f.paper.to_string()).collect();
            kept = own_words(&kept, &self.meanings_of(cx, &st, &kept, &papers).await);
        }
        turn.status = if (turn.cites.is_empty() && turn.web.is_empty()) || kept.is_empty() {
            TurnStatus::Unsupported
        } else if found.is_empty() {
            // The papers had nothing: answered from the web alone, labelled so.
            TurnStatus::Outside
        } else if !checked.wrong.is_empty()
            || checked.uncited > 0
            || !missing.is_empty()
            || !not_asked.is_empty()
        {
            TurnStatus::Partly
        } else {
            TurnStatus::Supported
        };
        turn.answer = if kept.is_empty() { answer } else { kept };
        let whose = if several { "papers" } else { "paper" };
        for part in &missing {
            turn.answer = format!("{}\n\nNot in the {whose}: {part}", turn.answer);
        }
        // The model gave a number that its passages do not hold: that says nothing of the paper.
        for part in &taken_out {
            turn.answer = format!("{}\n\nNo answer that could be checked: {part}", turn.answer);
        }
        for part in &not_asked {
            turn.answer = format!("{}\n\nNot answered, the model failed: {part}", turn.answer);
        }
        self.finish(cx, sid, chat, turn, papers).await
    }

    /// The papers do not say: said so, or answered from outside when that was asked for.
    async fn not_said(
        &self,
        cx: &Cx,
        sid: Option<&str>,
        chat: Chat,
        mut turn: ChatTurn,
        papers: Option<Vec<PaperId>>,
        outside: bool,
    ) -> Result<ChatTurn, CommandError> {
        turn.answer = NOT_SAID.into();
        turn.status = TurnStatus::CannotAnswer;
        if outside {
            // Stopped while asking outside: what the papers gave is kept.
            if let Err(e) = self.outside(cx, sid, &chat.id, &mut turn).await {
                let _ = self.finish(cx, sid, chat, turn, papers).await;
                return Err(e);
            }
        }
        self.finish(cx, sid, chat, turn, papers).await
    }

    /// Whether an answer tells of something else than what was asked. Looked at only when half of
    /// what the question names stands nowhere in its papers, or the answer says that something is
    /// not given; the model then says so, and without its word the answer stays. An error only when the person stopped it.
    pub(super) async fn misses_question(
        &self,
        cx: &Cx,
        question: &str,
        answer: &str,
        items: &[Item],
    ) -> Result<bool, CommandError> {
        let Ok(store) = self.store(cx).await else {
            return Ok(false);
        };
        let papers: String = items
            .iter()
            .map(|i| text_of(&store.passages(&i.id)).0)
            .collect();
        let said = ep_knowledge_core::chat::without_cites(answer);
        let data = format!("Question: {question}\nAnswer: {said}");
        if !papers.is_empty()
            && ep_knowledge_core::chat::unnamed(question, &papers)
            && self
                .answers_not(
                    cx,
                    "chat.on_question",
                    &data,
                    json!({ "answers": { "type": "boolean" } }),
                )
                .await?
        {
            return Ok(true);
        }
        // A name of the question stands nowhere in the papers, or the answer says itself that
        // something is not given: what was asked, or only a detail?
        let absent = ep_knowledge_core::chat::absent_names(question, &papers);
        if (!papers.is_empty() && !absent.is_empty())
            || ep_knowledge_core::chat::says_lacking(answer)
        {
            let data = if papers.is_empty() || absent.is_empty() {
                data
            } else {
                format!(
                    "{data}\nChecked: the source never uses the name {}.",
                    absent.join(" or ")
                )
            };
            let fields = json!({
                "gives": { "type": "string", "maxLength": 160 },
                "is_given": { "type": "boolean" }
            });
            return self.answers_not(cx, "chat.answered", &data, fields).await;
        }
        Ok(false)
    }

    /// Whether the model says an answer does not give what was asked, in the `fields` it fills. A
    /// model that fails refuses nothing.
    async fn answers_not(
        &self,
        cx: &Cx,
        prompt: &str,
        data: &str,
        fields: Value,
    ) -> Result<bool, CommandError> {
        let p = PROMPTS.get(prompt)?;
        let names: Vec<&String> = fields
            .as_object()
            .into_iter()
            .flat_map(|o| o.keys())
            .collect();
        let schema = json!({
            "type": "object",
            "properties": fields,
            "required": names,
            "additionalProperties": false
        });
        let ask = Ask::new(prompt, p.system.as_str(), "Does it answer?")
            .data(data.to_string())
            .schema(schema)
            .tokens(p.tokens.unwrap_or(20));
        match self.model.text(cx, ask).await {
            Ok(r) => {
                let v: Value = serde_json::from_str(&r.content).unwrap_or_default();
                // The words that give it may say themselves that it is not given.
                let gives = v["gives"].as_str();
                Ok(v["answers"] == false
                    || v["is_given"] == false
                    || gives.is_some_and(|g| {
                        g.trim().is_empty() || ep_knowledge_core::chat::says_lacking(g)
                    }))
            }
            Err(CommandError::Cancelled) => Err(CommandError::Cancelled),
            Err(_) => Ok(false),
        }
    }

    /// The papers do not say: ask trusted outside sources (only when the person allowed the
    /// network), answer from their abstracts only, labelled as outside the paper. Only the
    /// question's words are sent. When nothing is found or nothing is said, the turn stays
    /// `cannot_answer`, with the works found listed.
    async fn outside(
        &self,
        cx: &Cx,
        sid: Option<&str>,
        chat: &str,
        turn: &mut ChatTurn,
    ) -> Result<(), CommandError> {
        if !self.may_go_out(cx) {
            return Ok(());
        }
        self.say_chat(cx, sid, chat, ChatStep::Finding, None, None);
        let query: Vec<String> = ep_knowledge_core::words(&turn.question)
            .filter(|w| searched(w))
            .take(10)
            .collect();
        if query.is_empty() {
            return Ok(());
        }
        let works = match self
            .scholar_search(
                cx,
                ScholarSearch {
                    query: query.join(" "),
                    sources: None,
                    limit: Some(8),
                },
            )
            .await
        {
            Ok(w) => w,
            Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
            Err(e) => {
                tracing::info!(?e, "outside sources failed");
                return Ok(());
            }
        };
        let read: Vec<&Work> = works
            .iter()
            .filter(|w| w.r#abstract.as_deref().is_some_and(|a| a.len() > 80))
            .take(OUTSIDE_WORKS)
            .collect();
        let source = |w: &Work| OutsideSource {
            title: w.title.clone(),
            url: w.links.doi.clone().or_else(|| w.links.page.clone()),
            source: w
                .sources
                .first()
                .and_then(|s| serde_json::to_value(s).ok())
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default(),
        };
        turn.outside = read.iter().map(|w| source(w)).collect();
        if read.is_empty() {
            return Ok(());
        }
        let data = abstracts(&read);
        let ask = Ask::prompt(
            "chat.outside",
            PROMPTS.get("chat.outside")?,
            format!("Question: {}", turn.question),
        )
        .data(data)
        .temperature(0.1);
        self.say_chat(cx, sid, chat, ChatStep::Answering, None, None);
        let out = match self.model.text(cx, ask).await {
            Ok(o) => o,
            Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
            Err(e) => {
                tracing::info!(%e, "no answer from outside sources");
                return Ok(());
            }
        };
        let answer = out.content.trim().to_string();
        if answer.is_empty() || answer.to_lowercase().contains("do not say") {
            return Ok(());
        }
        // Its numbers are checked like those of any answer: against the abstracts it cites.
        let abstract_of = |n: u32| {
            let w = read.get(usize::try_from(n).ok()?.checked_sub(1)?)?;
            Some(format!("{}. {}", w.title, w.r#abstract.as_deref()?))
        };
        let answer = check_answer(&answer, &abstract_of, &[]).answer;
        if !cites(&answer).into_iter().any(|n| abstract_of(n).is_some()) {
            return Ok(());
        }
        // `[n]` in the answer is `outside[n - 1]`.
        turn.answer = answer;
        turn.status = TurnStatus::Outside;
        turn.model = Some(out.model);
        Ok(())
    }

    /// Web is on: texts from Wikipedia and scholarly abstracts for the question's words (only when
    /// the network is allowed; only those words are sent). Numbered later, after the passages.
    async fn web_texts(
        &self,
        cx: &Cx,
        sid: Option<&str>,
        chat: &str,
        question: &str,
    ) -> Vec<WebText> {
        if !self.may_go_out(cx) {
            return vec![];
        }
        let query: Vec<String> = ep_knowledge_core::words(question)
            .filter(|w| searched(w))
            .take(10)
            .collect();
        if query.is_empty() {
            return vec![];
        }
        self.say_chat(cx, sid, chat, ChatStep::Web, None, None);
        let q = query.join(" ");
        let mut out: Vec<WebText> = vec![];
        // One search per source, so each has its say: Wikipedia first.
        for s in WEB_SOURCES {
            let works = self
                .scholar_search(
                    cx,
                    ScholarSearch {
                        query: q.clone(),
                        sources: Some(vec![s]),
                        limit: Some(if s == ScholarName::Wikipedia { 2 } else { 3 }),
                    },
                )
                .await
                .unwrap_or_else(|e| {
                    tracing::info!(?e, ?s, "web source failed");
                    vec![]
                });
            for w in works {
                let Some(text) = w.r#abstract.as_deref().filter(|a| a.len() > 80) else {
                    continue;
                };
                if out.len() >= OUTSIDE_WORKS || out.iter().any(|o| o.title == w.title) {
                    continue;
                }
                out.push(WebText {
                    n: 0,
                    title: w.title.clone(),
                    url: w.links.page.clone().or_else(|| w.links.doi.clone()),
                    source: source_name(s).to_string(),
                    text: head(text, 900).to_string(),
                });
            }
        }
        out
    }

    /// Forward the tokens of the answer `id` as `knowledge.chatting`.
    pub(super) fn forward_tokens(
        &self,
        cx: &Cx,
        sid: Option<&str>,
        id: &str,
        chat: &str,
        text: &Arc<Mutex<String>>,
    ) -> Option<Task> {
        let sid = sid?.to_string();
        let (link, cx) = (self.model.link().clone(), cx.clone());
        let (text, chat) = (text.clone(), chat.to_string());
        self.model
            .tokens(id.to_string(), move |more| {
                let now = {
                    let mut t = text.lock();
                    t.push_str(more);
                    t.clone()
                };
                let c = Chatting {
                    id: sid.clone(),
                    chat: chat.clone(),
                    step: ChatStep::Answering,
                    text: Some(now),
                    detail: None,
                    turn: None,
                };
                link.publish(&cx, events::CHATTING, json!(c));
            })
            .ok()
    }

    /// Keep the turn in its chat and say it is done.
    async fn finish(
        &self,
        cx: &Cx,
        sid: Option<&str>,
        mut chat: Chat,
        mut turn: ChatTurn,
        papers: Option<Vec<PaperId>>,
    ) -> Result<ChatTurn, CommandError> {
        turn.total_ms = cx.clock.now_ms() - turn.asked_ms;
        chat.updated_ms = cx.clock.now_ms();
        chat.turns.push(turn.clone());
        let papers: Vec<PaperId> =
            papers.unwrap_or_else(|| turn.cites.iter().map(|c| c.paper).collect());
        self.save_chat(&chat, &papers).await?;
        self.remember_turn(cx, &chat.id, &turn, &papers).await;
        self.say_chat(
            cx,
            sid,
            &chat.id,
            ChatStep::Done,
            Some(turn.answer.clone()),
            Some(turn.clone()),
        );
        Ok(turn)
    }
}

/// The uses of tools told with a question.
fn looked(i: &ChatRequest) -> Vec<Looked> {
    i.looked.iter().take(GIVEN).cloned().collect()
}

/// The facts given with a question, as evidence.
fn given(facts: &[ChatFact], papers: Option<&[PaperId]>) -> Vec<Found> {
    facts
        .iter()
        .filter(|f| papers.is_none_or(|p| p.contains(&f.paper)))
        .take(GIVEN)
        .map(|f| Found {
            ev: Evidence {
                n: 0,
                paper_title: String::new(),
                page: f.page,
                text: match &f.said {
                    Some(s) => format!("{} {}", f.quote, s),
                    None => f.quote.clone(),
                },
                lead: None,
                summary: false,
            },
            paper: f.paper,
            passage: None,
            table: false,
            quads: f.quads.clone(),
            tables: vec![],
        })
        .collect()
}

/// Add the passages not shown yet, up to `most` in all; how many were added.
fn add_new(found: &mut Vec<Found>, more: Vec<Found>, most: usize) -> u32 {
    let mut added = 0;
    for f in more {
        if found.len() >= most {
            break;
        }
        let dup = f.passage.is_some() && found.iter().any(|g| g.passage == f.passage)
            || found
                .iter()
                .any(|g| g.ev.page == f.ev.page && g.ev.text == f.ev.text);
        if !dup {
            found.push(f);
            added += 1;
        }
    }
    added
}

/// Number the evidence 1, 2, 3… in order.
fn renumber(found: &mut [Found]) {
    for (k, f) in found.iter_mut().enumerate() {
        f.ev.n = u32::try_from(k).unwrap_or(0) + 1;
    }
}

/// Number the evidence added after `from`, after the evidence before it (which keeps its numbers).
fn renumber_new(found: &mut [Found], from: usize) {
    let base = found[..from].iter().map(|f| f.ev.n).max().unwrap_or(0);
    for (k, f) in found[from..].iter_mut().enumerate() {
        f.ev.n = base + u32::try_from(k).unwrap_or(0) + 1;
    }
}

/// Sections by what they do, for the person: "Introduction, Conclusion".
fn role_names(roles: &[Role]) -> String {
    roles
        .iter()
        .map(|r| {
            let s = serde_json::to_value(r)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default();
            let mut c = s.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// What the model said after looking at the passages (B4):
/// `{enough, missing, queries, exact, sections}`.
#[derive(Debug, Default)]
struct Look {
    enough: bool,
    queries: Vec<String>,
    exact: Vec<String>,
    roles: Vec<Role>,
}

impl Look {
    /// Nothing is asked for.
    fn nothing(&self) -> bool {
        self.queries.is_empty() && self.exact.is_empty() && self.roles.is_empty()
    }

    fn of(v: &Value) -> Self {
        let strings = |k: &str, most: usize| -> Vec<String> {
            v[k].as_array()
                .into_iter()
                .flatten()
                .filter_map(|w| {
                    w.as_str()
                        .map(str::trim)
                        .filter(|w| !w.is_empty())
                        .map(str::to_string)
                })
                .take(most)
                .collect()
        };
        let roles: Vec<Role> = strings("sections", 3)
            .into_iter()
            .filter_map(|s| serde_json::from_value(Value::String(s)).ok())
            .filter(|r| *r != Role::Other)
            .collect();
        let look = Self {
            enough: v["enough"].as_bool().unwrap_or(true),
            queries: strings("queries", 3),
            exact: strings("exact", 3),
            roles,
        };
        // "Not enough" with nothing to look for is enough: answer with what there is.
        if look.nothing() {
            Self {
                enough: true,
                ..look
            }
        } else {
            look
        }
    }
}

/// What the model that was asked said instead of an answer; none when there was none to ask.
fn fault(e: &CommandError) -> Option<String> {
    match e {
        CommandError::Failed { kind, message } => {
            (kind != ep_inference_contract::errors::NO_MODEL).then(|| message.clone())
        }
        e => Some(e.to_string()),
    }
}

fn cite(f: &Found, numbers_ok: bool) -> Cite {
    Cite {
        n: f.ev.n,
        passage: f.passage.clone(),
        paper: f.paper,
        page: f.quads.first().map_or(f.ev.page, |q| q.page),
        quads: f.quads.clone(),
        quote: f.ev.text.clone(),
        numbers_ok,
    }
}
