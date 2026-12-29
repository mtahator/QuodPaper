//! The Orchestration engine on the bus (`engines/orchestration/CONTRACT.md`): one set of tools over
//! papers for the chat, the Lab and MCP. It acts only through commands of the other engines.

mod tool;
mod tools;

use std::sync::Arc;
use std::time::Duration;

use ep_bus::{Bus, CommandError, Cx, Envelope, Link, Permission, RegisterError, Spec, Stability};
use ep_inference_client::{self as model, Model, PromptAsset};
use ep_knowledge_contract::{Chat, ChatFact, ChatMode, ChatRequest, ChatTurn, Looked, Scope};
pub use ep_orchestration_contract as contract;
use ep_orchestration_contract::{
    ChosenBy, Fact, GatherRequest, Gathered, ToolCall, ToolInfo, ToolResult, ToolStatus, UseTool,
    commands as cmd, errors,
};
use ep_orchestration_core::route::{self, Choice, route};
use ep_types::PaperId;
use ep_workspace_contract::Paper;
use parking_lot::RwLock;
use serde_json::{Value, json};

use tool::left as left_ms;
pub use tool::{Ask, Finding, PaperItem, Tool};

/// Tools the model may choose for one question, after the rules' tools found nothing.
const STEPS: usize = 3;
/// Time for all tools of one question (ms).
const GATHER_MS: i64 = 20_000;
/// Time for one tool used by itself (ms); an MCP client waits 60 s.
const TOOL_MS: i64 = 45_000;
/// Facts of one tool.
const FACTS: u32 = 6;
const MOST_FACTS: u32 = 20;
/// Tables given to an answer: more of them hide the one that is asked for.
const TABLES: usize = 2;

static PROMPTS: PromptAsset = PromptAsset::new(include_str!("../assets/prompts.toml"));

/// The engine: its tools, in the order they are offered.
pub struct Orchestration {
    model: Model,
    tools: RwLock<Vec<Arc<dyn Tool>>>,
}

fn spec(name: &'static str, summary: &'static str) -> Spec {
    Spec {
        name,
        summary,
        stability: Stability::Experimental,
        permission: Permission::read(),
    }
}

impl Orchestration {
    /// The engine with its own tools.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            model: Model::default(),
            tools: RwLock::new(vec![
                Arc::new(tools::Search),
                Arc::new(tools::Exact),
                Arc::new(tools::Tables),
                Arc::new(tools::Compute),
                Arc::new(tools::Define),
            ]),
        })
    }

    /// Add a tool (the Lab, a host). One of the same name is replaced.
    pub fn add_tool(&self, t: Arc<dyn Tool>) {
        let name = t.info().name;
        let mut all = self.tools.write();
        match all.iter().position(|x| x.info().name == name) {
            Some(i) => all[i] = t,
            None => all.push(t),
        }
    }

    /// Register the commands.
    ///
    /// # Errors
    /// A name is taken.
    pub fn register(self: &Arc<Self>, bus: &Arc<Bus>) -> Result<(), RegisterError> {
        self.link().set(bus);
        let me = Arc::clone(self);
        bus.register(
            spec(
                cmd::TOOLS,
                "The tools over papers, for a model or a program to choose from",
            ),
            move |_cx: Cx, _i: Value| {
                let out = me.infos();
                async move { Ok(out) }
            },
        )?;
        let me = Arc::clone(self);
        bus.register(
            spec(
                cmd::USE_TOOL,
                "Use one tool on papers or the whole library: facts, each with its page",
            ),
            move |cx: Cx, i: UseTool| {
                let me = Arc::clone(&me);
                async move { me.use_tool(&cx, i).await }
            },
        )?;
        let me = Arc::clone(self);
        bus.register(
            spec(
                cmd::GATHER,
                "Find what a question needs with the tools it needs: facts with pages, no answer",
            ),
            move |cx: Cx, i: GatherRequest| {
                let me = Arc::clone(&me);
                async move { me.gather(&cx, i).await }
            },
        )?;
        let me = Arc::clone(self);
        bus.register(
            Spec {
                // The chat is kept in the library.
                permission: Permission::create(),
                ..spec(
                    cmd::CHAT,
                    "Ask papers: tools find the facts, then the chat answers from them",
                )
            },
            move |cx: Cx, i: ChatRequest| {
                let me = Arc::clone(&me);
                // In a task of its own: the bus drops the handler of a cancelled call, and a question
                // stopped while the tools look is still handed on, to be kept.
                async move {
                    tokio::spawn(async move { me.chat(&cx, i).await })
                        .await
                        .map_err(|e| CommandError::failed("io", e))?
                }
            },
        )
    }

    fn infos(&self) -> Vec<ToolInfo> {
        self.tools.read().iter().map(|t| t.info()).collect()
    }

    fn link(&self) -> &Link {
        self.model.link()
    }

    /// The papers asked for, or the whole library.
    async fn papers(
        &self,
        cx: &Cx,
        only: Option<&[PaperId]>,
        collection: Option<&str>,
    ) -> Result<Vec<PaperItem>, CommandError> {
        let mut input = json!({ "limit": 100_000, "offset": 0, "sort": "opened" });
        if let Some(c) = collection {
            input["collection"] = json!(c);
        }
        let all: Vec<Paper> = self.link().call(cx, "workspace.list_papers", input).await?;
        Ok(all
            .into_iter()
            .filter(|p| only.is_none_or(|o| o.contains(&p.id)))
            .map(|p| PaperItem {
                id: p.id,
                title: p.title.unwrap_or(p.original_name),
                file: p.file,
            })
            .collect())
    }

    /// Use one tool. Only a tool that does not exist, an empty query or a cancelled call is an
    /// error; what goes wrong inside the tool is `unavailable`, with the reason.
    #[allow(clippy::too_many_arguments)] // one use: what, where, how much, until when, for whom
    async fn run(
        &self,
        cx: &Cx,
        name: &str,
        query: &str,
        papers: &[PaperItem],
        limit: u32,
        until: i64,
        stream: Option<&str>,
    ) -> Result<ToolResult, CommandError> {
        let tool = self
            .tools
            .read()
            .iter()
            .find(|t| t.info().name == name)
            .cloned()
            .ok_or_else(|| CommandError::failed(errors::NO_TOOL, name))?;
        let query = query.trim();
        if query.is_empty() {
            return Err(CommandError::failed(
                errors::EMPTY_QUERY,
                "say what to look for",
            ));
        }
        let started = cx.clock.now_ms();
        let limit = limit.clamp(1, MOST_FACTS) as usize;
        let found = tool
            .find(Ask {
                cx,
                link: self.link(),
                stream,
                query,
                papers,
                limit,
                until,
            })
            .await;
        let (status, mut facts, reason) = match found {
            Ok(f) if f.is_empty() => (ToolStatus::Nothing, f, None),
            Ok(f) => (ToolStatus::Found, f, None),
            Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
            Err(e) => (ToolStatus::Unavailable, vec![], Some(why(e))),
        };
        facts.truncate(limit);
        Ok(ToolResult {
            tool: name.to_string(),
            status,
            facts,
            reason,
            ms: u64::try_from(cx.clock.now_ms() - started).unwrap_or(0),
        })
    }

    /// `orchestration.use_tool`.
    ///
    /// # Errors
    /// No such tool, an empty query, or the library cannot be read.
    pub async fn use_tool(&self, cx: &Cx, i: UseTool) -> Result<ToolResult, CommandError> {
        let papers = self.papers(cx, i.papers.as_deref(), None).await?;
        let until = cx.clock.now_ms() + TOOL_MS;
        self.run(
            cx,
            &i.tool,
            &i.query,
            &papers,
            i.limit.unwrap_or(FACTS),
            until,
            None,
        )
        .await
    }

    /// `orchestration.gather`.
    ///
    /// # Errors
    /// An empty question, or the library cannot be read.
    pub async fn gather(&self, cx: &Cx, i: GatherRequest) -> Result<Gathered, CommandError> {
        let papers = self.papers(cx, i.papers.as_deref(), None).await?;
        self.collect(cx, &i.question, &papers, true, None).await
    }

    /// The tools of the rules, then those the model chooses while nothing is found. `passages`:
    /// also search passages (the chat does so by itself).
    async fn collect(
        &self,
        cx: &Cx,
        question: &str,
        papers: &[PaperItem],
        passages: bool,
        stream: Option<&str>,
    ) -> Result<Gathered, CommandError> {
        let question = question.trim();
        if question.is_empty() {
            return Err(CommandError::failed(errors::EMPTY_QUERY, "ask a question"));
        }
        let until = cx.clock.now_ms() + GATHER_MS;
        let mut out = Gathered::default();
        let rules = route(question);
        let known = rules.iter().any(|c| c.sure);
        let mut first: Vec<(String, String)> = rules
            .into_iter()
            .map(|c| (c.tool.to_string(), c.query))
            .collect();
        if passages && !known {
            first.push((route::SEARCH.into(), question.into()));
        }
        for (tool, query) in first {
            self.step(
                cx,
                &mut out,
                &tool,
                &query,
                ChosenBy::Rules,
                papers,
                until,
                stream,
            )
            .await?;
        }
        // A question no rule is sure of is one for the passages, not for a choice that costs seconds.
        if known && out.facts.is_empty() {
            for _ in 0..STEPS {
                if cx.clock.now_ms() >= until {
                    break;
                }
                let left: Vec<ToolInfo> = self
                    .infos()
                    .into_iter()
                    .filter(|t| passages || t.name != route::SEARCH)
                    .filter(|t| !out.trace.iter().any(|c| c.tool == t.name))
                    .collect();
                let Some((tool, query)) = self.choose(cx, question, &left, papers, until).await?
                else {
                    break;
                };
                self.step(
                    cx,
                    &mut out,
                    &tool,
                    &query,
                    ChosenBy::Model,
                    papers,
                    until,
                    stream,
                )
                .await?;
                if !out.facts.is_empty() {
                    break;
                }
            }
        }
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)] // one step: what, by whom, where, until when
    async fn step(
        &self,
        cx: &Cx,
        out: &mut Gathered,
        tool: &str,
        query: &str,
        chosen_by: ChosenBy,
        papers: &[PaperItem],
        until: i64,
        stream: Option<&str>,
    ) -> Result<(), CommandError> {
        let r = self
            .run(cx, tool, query, papers, FACTS, until, stream)
            .await?;
        out.trace.push(ToolCall {
            tool: r.tool,
            query: query.to_string(),
            chosen_by,
            status: r.status,
            reason: r.reason,
            facts: u32::try_from(r.facts.len()).unwrap_or(0),
            ms: r.ms,
        });
        out.facts.extend(r.facts);
        Ok(())
    }

    /// The model picks one of the tools left, from a closed list. None: no tool, no model.
    async fn choose(
        &self,
        cx: &Cx,
        question: &str,
        left: &[ToolInfo],
        papers: &[PaperItem],
        until: i64,
    ) -> Result<Option<(String, String)>, CommandError> {
        if left.is_empty() {
            return Ok(None);
        }
        let Ok(ms) = left_ms(cx, until) else {
            return Ok(None);
        };
        let ids: Vec<PaperId> = papers.iter().map(|p| p.id).collect();
        let list: Vec<String> = left
            .iter()
            .map(|t| format!("- {}: {}", t.name, t.summary))
            .collect();
        let names: Vec<&str> = left
            .iter()
            .map(|t| t.name.as_str())
            .chain(std::iter::once("none"))
            .collect();
        let prompt = PROMPTS.get("tool.choose")?;
        let system = format!("{}\nTools:\n{}", prompt.system, list.join("\n"));
        let ask = model::Ask::new("tool.choose", system, format!("Question: {question}"))
            .tokens(prompt.tokens.unwrap_or(100))
            .schema(json!({
                "type": "object",
                "properties": {
                    "tool": { "type": "string", "enum": names },
                    "query": { "type": "string", "maxLength": 200 }
                },
                "required": ["tool", "query"],
                "additionalProperties": false
            }));
        let _mark = self.model.mark_papers(cx, &ids, &[], Some(ms)).await;
        // Given up when the time is over: dropping the question cancels it.
        let asked = self.model.json::<Value>(cx, ask);
        let v = match tokio::time::timeout(Duration::from_millis(ms), asked).await {
            Ok(Ok(said)) => said.value,
            Ok(Err(CommandError::Cancelled)) => return Err(CommandError::Cancelled),
            // No model, or no time: what the rules found is all there is.
            Ok(Err(_)) | Err(_) => return Ok(None),
        };
        let tool = v["tool"].as_str().unwrap_or("none");
        if !left.iter().any(|t| t.name == tool) {
            return Ok(None);
        }
        let query = v["query"].as_str().map(str::trim).unwrap_or_default();
        let query = if query.is_empty() { question } else { query };
        Ok(Some((tool.to_string(), query.to_string())))
    }

    /// `orchestration.chat`: the facts, then the chat's answer. A chat works without them, so
    /// tools that fail do not stop it.
    ///
    /// # Errors
    /// The errors of `knowledge.paper_chat`.
    pub async fn chat(&self, cx: &Cx, mut i: ChatRequest) -> Result<ChatTurn, CommandError> {
        let voice = self.model.chat_with(cx, i.model.as_deref()).await?;
        i.model.clone_from(&voice.model);
        // Also when stopped here it goes on: Knowledge keeps the question.
        if let Ok((facts, looked)) = self.facts_for(cx, &i).await {
            i.facts = facts;
            i.looked = looked;
        }
        let input = serde_json::to_value(&i).map_err(|e| CommandError::failed("bad_output", e))?;
        let bus = self.link().bus()?;
        let mut env = Envelope::new("knowledge.paper_chat", input);
        env.actor = cx.actor.clone();
        let id = env.id;
        let mut run = std::pin::pin!(bus.call(env));
        let v = tokio::select! {
            // Asked first, so that a question stopped before is taken in and then stopped.
            biased;
            r = &mut run => r?,
            () = cx.cancel.cancelled() => {
                bus.cancel(id);
                run.await?
            }
        };
        serde_json::from_value(v).map_err(|e| CommandError::failed("bad_output", e))
    }

    /// The facts for a question of a chat, and what the tools did for them.
    async fn facts_for(
        &self,
        cx: &Cx,
        i: &ChatRequest,
    ) -> Result<(Vec<ChatFact>, Vec<Looked>), CommandError> {
        // Quick read goes through the whole paper itself and takes no facts.
        if i.mode == ChatMode::QuickRead || route(&i.question).is_empty() {
            return Ok((vec![], vec![]));
        }
        let scope: Scope = match &i.chat {
            Some(id) => {
                let c: Option<Chat> = self
                    .link()
                    .call(cx, "knowledge.chat", json!({ "id": id }))
                    .await?;
                c.map(|c| c.scope).unwrap_or_default()
            }
            None => i.scope.clone().unwrap_or_default(),
        };
        let papers = self
            .papers(cx, scope.papers.as_deref(), scope.collection.as_deref())
            .await?;
        let stream = i.stream.as_ref().map(|s| s.id.as_str());
        let got = self
            .collect(cx, &i.question, &papers, false, stream)
            .await?;
        let mut tables = 0;
        let facts = got
            .facts
            .into_iter()
            .filter(|f| {
                tables += usize::from(f.tool == route::TABLE);
                f.tool != route::TABLE || tables <= TABLES
            })
            .map(for_chat)
            .collect();
        let rules = route(&i.question);
        let looked = got.trace.into_iter().map(|c| looked(c, &rules)).collect();
        Ok((facts, looked))
    }
}

/// A fact as the chat takes it. The chat reads the cells of a table at the fact's place itself, to
/// check the answer against them, so they are not said twice.
fn for_chat(f: Fact) -> ChatFact {
    let said = if f.tool == route::TABLE { None } else { f.said };
    ChatFact {
        paper: f.paper,
        page: f.page,
        quads: f.quads,
        quote: f.quote,
        said,
    }
}

/// Why a tool could not look, in words for a person.
fn why(e: CommandError) -> String {
    match e {
        CommandError::Failed { message, .. } => message,
        CommandError::DeadlineExceeded { .. } => "it took too long".into(),
        e => e.to_string(),
    }
}

/// A use of a tool as the chat keeps it.
fn looked(c: ToolCall, rules: &[Choice]) -> Looked {
    Looked {
        unsure: c.chosen_by == ChosenBy::Rules && rules.iter().any(|r| r.tool == c.tool && !r.sure),
        tool: c.tool,
        query: c.query,
        facts: c.facts,
        reason: c.reason,
        asked: (c.chosen_by == ChosenBy::Model).then(|| PROMPTS.used("tool.choose")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_prompt_asked_for_is_there() {
        assert!(PROMPTS.get("tool.choose").is_ok());
    }
}
