//! Inputs and outputs of the commands that do work: packs (E6), sources (E7), cards (E4) and
//! explanations (E9). See `engines/connections/CONTRACT.md`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::PaperId;

/// `connections.pack_near` input.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "NearPagesQuery")]
pub struct PackNearQuery {
    /// The paper.
    pub paper: PaperId,
    /// Pages at most (5 by default, at most 50).
    #[serde(default)]
    pub limit: Option<usize>,
}

/// A pack page near a paper's method paragraph, by meaning only: a candidate, never a decision
/// (design §16.5).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "NearPage")]
pub struct PackNear {
    /// The pack.
    pub pack: String,
    /// The page title.
    pub title: String,
    /// The page's address (for the attribution, CC BY-SA 4.0).
    pub url: String,
    /// The nearest paragraph of the page, word for word.
    pub paragraph: String,
    /// Cosine of the two paragraphs.
    pub score: f32,
    /// The paper's paragraph (`n`).
    pub from: u32,
    /// Its first page.
    pub page: u32,
}

/// `connections.pack_install` input.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "PackInstallRequest")]
pub struct PackInstall {
    /// A folder holding a built pack (`manifest.toml` and its files).
    pub folder: String,
}

/// `connections.pack_remove` input.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "PackRemoveRequest")]
pub struct PackRemove {
    /// The pack's id.
    pub id: String,
}

/// `connections.trace` input.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "TraceMention")]
pub struct TraceRequest {
    /// The paper.
    pub paper: PaperId,
    /// The mention's key or name ("proper orthogonal decomposition").
    pub mention: String,
}

/// `connections.sources` input.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "MethodSourcesQuery")]
pub struct SourcesQuery {
    /// The paper.
    pub paper: PaperId,
}

/// A source read for a method mention (design §8, §16.6).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "MethodSource")]
pub struct SourceRead {
    /// The mention's key.
    pub mention: String,
    /// The reference entry cited at the mention.
    pub entry: u32,
    /// The work's title.
    pub title: String,
    /// Its DOI.
    #[serde(default)]
    pub doi: Option<String>,
    /// Its year.
    #[serde(default)]
    pub year: Option<u32>,
    /// Its abstract.
    #[serde(default)]
    pub r#abstract: Option<String>,
    /// Kept as a source of the method: a name of it is in the title or the abstract, and the
    /// title is the entry's.
    pub kept: bool,
    /// Why it was kept or not.
    pub why: String,
    /// The method's names found in it.
    #[serde(default)]
    pub names: Vec<String>,
}

/// A field of a method card (design §6).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "CardFieldName")]
pub enum CardField {
    /// What is solved.
    Problem,
    /// What goes in.
    Input,
    /// What comes out.
    Output,
    /// What is minimised or met.
    Objective,
    /// The key operation.
    Core,
    /// The core equations.
    Equations,
    /// Assumptions.
    Assumptions,
    /// The steps.
    Steps,
    /// Names the text gives the method.
    Names,
    /// Where the text says it is used.
    Uses,
}

/// One line of a card: a short neutral value and its quote, word for word from the section.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "MethodCardLine")]
pub struct CardLine {
    /// The field.
    pub field: CardField,
    /// A short sentence in neutral words.
    pub value: String,
    /// The words of the section it comes from.
    pub quote: String,
    /// Other values given by other sections, kept apart (design §16.3).
    #[serde(default)]
    pub alternatives: Vec<String>,
}

/// What a card is made of.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schemars(rename = "MethodCardOf")]
pub enum CardOf {
    /// The method paragraphs of a paper (or one of them).
    Paper {
        /// The paper.
        paper: PaperId,
        /// One paragraph (`n`) only.
        #[serde(default)]
        paragraph: Option<u32>,
    },
    /// A pack page's kept sections.
    Page {
        /// The pack.
        pack: String,
        /// The page title.
        title: String,
    },
}

/// `connections.card` input.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "CardQuery")]
pub struct CardRequest {
    /// What to make the card of.
    pub of: CardOf,
    /// Make it again even when kept.
    #[serde(default)]
    pub force: bool,
}

/// A method card.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MethodCard {
    /// What it is of.
    pub of: CardOf,
    /// Its lines, one per field at most, in field order. Only lines whose quote was found.
    pub lines: Vec<CardLine>,
    /// Lines the model gave whose quote was not in the section (dropped, counted).
    pub dropped: usize,
    /// The model that made it.
    pub model: String,
    /// The prompt version.
    pub prompt: u32,
}

/// `connections.explain` input.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ExplainEdge")]
pub struct ExplainRequest {
    /// The edge id.
    pub id: String,
    /// Explain again even when kept.
    #[serde(default)]
    pub force: bool,
}
