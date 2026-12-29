//! The cross-paper matrix (plan 2026-12-12 C9; P1.M7.UND.3): one question per column, one cell
//! per paper, each filled only from that paper with a located quote, else *Not stated*.

use ep_types::{PageQuad, PaperId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What a column asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MatrixKind {
    /// Datasets used.
    Datasets,
    /// Metrics reported.
    Metrics,
    /// Baselines compared with.
    Baselines,
    /// Hyperparameters.
    Hyperparameters,
    /// PICO: the population.
    Population,
    /// PICO: the intervention.
    Intervention,
    /// PICO: the comparison.
    Comparison,
    /// PICO: the outcomes.
    Outcome,
    /// The person's own question (`question`).
    Custom,
}

/// A column of the matrix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MatrixColumn {
    /// What it asks.
    pub kind: MatrixKind,
    /// The question of a custom column.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
}

/// Input of `knowledge.matrix_cell`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MatrixCellRequest {
    /// The paper of the row.
    pub paper: PaperId,
    /// The column.
    pub column: MatrixColumn,
    /// Make it again, also when it is kept.
    #[serde(default)]
    pub again: bool,
}

/// Input of `knowledge.matrix_kept`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MatrixKeptRequest {
    /// The rows.
    pub papers: Vec<PaperId>,
    /// The columns.
    pub columns: Vec<MatrixColumn>,
}

/// A cell that is there already.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeptCell {
    /// Its column, as a place in the columns asked about.
    pub column: u32,
    /// The cell.
    pub cell: MatrixCell,
}

/// Output of `knowledge.matrix_kept`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MatrixKept {
    /// The cells that are there, row by row.
    pub cells: Vec<KeptCell>,
    /// How many of the others are worth asking for at the same time: one when a model on this
    /// computer answers, a few when a server does.
    pub at_once: u32,
}

/// Whether the paper says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CellStatus {
    /// Said in the paper; `value` and `quote` are filled.
    Stated,
    /// Something may be there: the paper names what was asked about (`names`) and no answer was
    /// found, an answer came that its quote does not prove (`value`), or not every passage that may
    /// answer was read.
    Unproven,
    /// Not found in the paper, which does not name it either.
    NotStated,
}

/// Words of the paper, and where they stand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CellQuote {
    /// The words, exactly as printed.
    pub quote: String,
    /// 1-based page.
    pub page: u32,
    /// Where the passage holding them is.
    #[serde(default)]
    pub quads: Vec<PageQuad>,
}

/// Output of `knowledge.matrix_cell`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MatrixCell {
    /// The paper.
    pub paper: PaperId,
    /// Stated or not.
    pub status: CellStatus,
    /// The answer, short. Only [`CellStatus::Stated`] is one the paper's words prove.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// The words of the paper it rests on, exactly as printed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
    /// 1-based page of the quote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    /// Where the passage holding the quote is.
    #[serde(default)]
    pub quads: Vec<PageQuad>,
    /// Where the paper names what was asked about, when `quote` does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub names: Option<CellQuote>,
    /// The model that answered (empty when no passage was found).
    #[serde(default)]
    pub model: String,
}
