//! The Realization engine's contract (P1.M7.BRG.2): from a selection of a paper's method to a plan
//! the Lab can run. Experimental: in Phase 1 only this contract and a stub exist; the Lab gives
//! the real engine (Phase 2, REA.F), and the Reader shows the command only when the Lab is there.

use ep_types::{PageRect, PaperId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Version of this contract.
pub const VERSION: &str = "0.1.0";

/// Command names.
pub mod commands {
    /// Make a realization plan from a selected part of a paper (experimental).
    pub const FROM_SELECTION: &str = "realization.from_selection";
}

/// Error kinds.
pub mod errors {
    /// The Lab is not installed, or the engine is the Phase 1 stub.
    pub const NOT_AVAILABLE: &str = "not_available";
    /// Nothing was selected.
    pub const EMPTY_SELECTION: &str = "empty_selection";
}

/// What a plan is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RealizationKind {
    /// Steps of an experiment or procedure.
    Protocol,
    /// Code to write and run (a notebook).
    Notebook,
    /// A simulation and its settings.
    SimulationPlan,
    /// A derivation to follow or check.
    Derivation,
}

/// Input of `realization.from_selection`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FromSelection {
    /// The paper.
    pub paper: PaperId,
    /// The selected text, as printed.
    pub text: String,
    /// Where the selection is.
    #[serde(default)]
    pub rects: Vec<PageRect>,
    /// What to make; the engine chooses when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<RealizationKind>,
}

/// A step of a plan, with where in the paper it comes from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PlanStep {
    /// What to do.
    pub text: String,
    /// The paper's words it rests on (empty when it is inferred).
    #[serde(default)]
    pub quote: String,
    /// 1-based page of the quote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    /// Not said in the paper: inferred or missing (to be filled by the person).
    #[serde(default)]
    pub inferred: bool,
}

/// Output of `realization.from_selection`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RealizationPlan {
    /// Id of the plan in the Lab project.
    pub id: String,
    /// What it is.
    pub kind: RealizationKind,
    /// A name for it.
    pub title: String,
    /// The steps.
    pub steps: Vec<PlanStep>,
    /// What the paper does not say and the plan needs.
    #[serde(default)]
    pub missing: Vec<String>,
}
