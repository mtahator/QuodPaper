//! Reading aids that rest on the paper's own words (P1.M7.UND.4–5): the AI outline and Quick Read.
//! Every bullet or point carries a quote that stands, word for word, in the passage it names.

use ep_types::{PageQuad, PaperId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A point with the paper's words it rests on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct QuotedPoint {
    /// The point, short.
    pub text: String,
    /// More about it (Quick Read answers); empty when there is none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub details: String,
    /// The paper's words, exactly as printed.
    pub quote: String,
    /// 1-based page of the passage.
    pub page: u32,
    /// Where the passage is.
    #[serde(default)]
    pub quads: Vec<PageQuad>,
}

/// Input of `knowledge.outline`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OutlineRequest {
    /// The paper.
    pub paper: PaperId,
    /// Make it again, even when one is kept.
    #[serde(default)]
    pub fresh: bool,
}

/// Input of `knowledge.kept_outline`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KeptOutlineRequest {
    /// The paper.
    pub paper: PaperId,
}

/// A key section of the AI outline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct OutlineSection {
    /// The section's heading.
    pub title: String,
    /// 1-based first page.
    pub page: u32,
    /// 2–4 bullets (fewer when the others' quotes did not stand).
    pub bullets: Vec<QuotedPoint>,
}

/// Output of `knowledge.outline`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AiOutline {
    /// The paper.
    pub paper: PaperId,
    /// Key sections, in reading order; empty when nothing could be quoted.
    pub sections: Vec<OutlineSection>,
    /// The model that wrote it.
    pub model: String,
    /// Kept from before (not made now).
    #[serde(default)]
    pub kept: bool,
}

/// Input of `knowledge.quick_read`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QuickReadRequest {
    /// The paper.
    pub paper: PaperId,
    /// The question.
    pub question: String,
}

/// Output of `knowledge.quick_read`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct QuickRead {
    /// The paper.
    pub paper: PaperId,
    /// The question.
    pub question: String,
    /// Whether the paper speaks to it; when false, the lists are empty.
    pub addressed: bool,
    /// One or two sentences (written by the model; the points below carry the quotes).
    #[serde(default)]
    pub overview: String,
    /// What the paper says in answer, each with details.
    #[serde(default)]
    pub answers: Vec<QuotedPoint>,
    /// How the paper gets there.
    #[serde(default)]
    pub approach: Vec<QuotedPoint>,
    /// Limits and caveats the paper names.
    #[serde(default)]
    pub considerations: Vec<QuotedPoint>,
    /// The model (empty when no passage was found).
    #[serde(default)]
    pub model: String,
}
