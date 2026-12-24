//! The Orchestration engine's contract: tools over papers with one input and one output, for the
//! chat, the Lab and MCP (docs/design/harness-2026-12-22.md).
#![deny(missing_docs)]

use ep_types::{PageQuad, PaperId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Version of this contract.
pub const VERSION: &str = "0.3.0";

/// Command names.
pub mod commands {
    /// The tools there are.
    pub const TOOLS: &str = "orchestration.tools";
    /// Use one tool.
    pub const USE_TOOL: &str = "orchestration.use_tool";
    /// Find what a question needs, with the tools it needs; no answer is written.
    pub const GATHER: &str = "orchestration.gather";
    /// Gather, then answer in a chat with papers.
    pub const CHAT: &str = "orchestration.chat";
}

/// Error kinds.
pub mod events {
    /// What a tool is doing for a question of a chat, for the person: `Looking`.
    pub const LOOKING: &str = "orchestration.looking";
}

/// Kinds of errors.
pub mod errors {
    /// No tool of that name.
    pub const NO_TOOL: &str = "no_tool";
    /// Nothing was asked.
    pub const EMPTY_QUERY: &str = "empty_query";
}

/// A tool, as a model or a program chooses it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ToolInfo {
    /// Its name.
    pub name: String,
    /// What it finds, and for what `query`.
    pub summary: String,
    /// It asks the language model.
    pub needs_model: bool,
}

/// Input of `orchestration.use_tool`: the same for every tool.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UseTool {
    /// The tool's name (`orchestration.tools`).
    pub tool: String,
    /// What to look for: a question, words or a term.
    pub query: String,
    /// Only in these papers (ids); missing: the whole library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub papers: Option<Vec<PaperId>>,
    /// At most this many facts (6; at most 20).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// Something found, with its place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Fact {
    /// The tool that found it.
    pub tool: String,
    /// The paper.
    pub paper: PaperId,
    /// Its title.
    pub title: String,
    /// 1-based page.
    pub page: u32,
    /// Where on the page.
    pub quads: Vec<PageQuad>,
    /// Words printed in the paper.
    pub quote: String,
    /// What the tool makes of it, when that is more than the words: a table's cells, a computed
    /// value and the cells it stands on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
}

/// How a use of a tool ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolStatus {
    /// Facts were found.
    Found,
    /// It looked, and there is nothing.
    Nothing,
    /// It could not look (`reason`): no model, no time, a file that cannot be read.
    Unavailable,
}

/// Output of `orchestration.use_tool`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ToolResult {
    /// The tool.
    pub tool: String,
    /// How it ended.
    pub status: ToolStatus,
    /// What was found, best first.
    pub facts: Vec<Fact>,
    /// Why it could not look.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Time taken.
    pub ms: u64,
}

/// Input of `orchestration.gather`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GatherRequest {
    /// The question.
    pub question: String,
    /// Only in these papers (ids); missing: the whole library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub papers: Option<Vec<PaperId>>,
}

/// Who chose a tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChosenBy {
    /// Rules on the question's words.
    Rules,
    /// The language model, from the tools not used yet.
    Model,
}

/// Event `orchestration.looking`, while the tools look for a question of `orchestration.chat`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Looking {
    /// The stream id of the question.
    pub id: String,
    /// What is being done: "Reading Table 1 (page 14)".
    pub detail: String,
}

/// One use of a tool, as the trace keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ToolCall {
    /// The tool.
    pub tool: String,
    /// What was asked of it.
    pub query: String,
    /// Who chose it.
    pub chosen_by: ChosenBy,
    /// How it ended.
    pub status: ToolStatus,
    /// Why it could not look.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Facts found.
    pub facts: u32,
    /// Time taken.
    pub ms: u64,
}

/// Output of `orchestration.gather`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Gathered {
    /// What was found, in the order of the tools.
    pub facts: Vec<Fact>,
    /// Every tool used.
    pub trace: Vec<ToolCall>,
}
