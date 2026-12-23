//! What abbreviations stand for in a paper (docs/design/meanings-2026-12-23.md).

use ep_types::PaperId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Where a meaning is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MeaningFrom {
    /// A person said it.
    Person,
    /// The paper defines it, or writes it out.
    Paper,
    /// The words around it tell it.
    Cues,
}

/// What an abbreviation stands for in a paper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "AbbreviationMeaning")]
pub struct Meaning {
    /// The abbreviation, without the "s" of a plural.
    pub short: String,
    /// The words it stands for.
    pub long: String,
    /// The field it is used so in, when it is one with several meanings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// Where it is from.
    pub from: MeaningFrom,
    /// The page that says it, else the first with the abbreviation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
}

/// Input of `knowledge.meanings`: the paper, or the hash of its file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MeaningsRequest {
    /// The paper.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper: Option<PaperId>,
    /// Hash of its file, for who does not know the paper.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Only what is known now: a paper not read yet is not read for it.
    #[serde(default)]
    pub indexed_only: bool,
}

/// Input of `knowledge.set_meaning`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SetMeaning {
    /// The paper.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper: Option<PaperId>,
    /// Hash of its file, for who does not know the paper.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The abbreviation.
    pub short: String,
    /// The words it stands for (at most 120 characters); missing: what the paper says again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long: Option<String>,
}
