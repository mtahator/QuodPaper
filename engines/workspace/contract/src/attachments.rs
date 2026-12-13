//! Supplementary files of a paper (plan 2026-12-12 C7): its SI PDF and data sheets.

use ep_types::{BlobRef, PaperId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What an attached file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentKind {
    /// A PDF, kept as a paper of the library (`as_paper`).
    Pdf,
    /// Comma-separated values.
    Csv,
    /// Tab-separated values.
    Tsv,
}

/// A file attached to a paper.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Attachment {
    /// The paper it belongs to.
    pub paper: PaperId,
    /// The stored file.
    pub file: BlobRef,
    /// Its file name ("Supplementary Data 1.csv").
    pub name: String,
    /// What it is.
    pub kind: AttachmentKind,
    /// A PDF: the paper of the library that holds it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_paper: Option<PaperId>,
    /// When it was attached (ms since 1970).
    pub added_ms: i64,
}

/// Input of `workspace.attach`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Attach {
    /// The paper.
    pub paper: PaperId,
    /// The file on this computer.
    pub path: String,
}

/// Input of `workspace.attachments`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AttachmentsQuery {
    /// One paper's; all of them when missing.
    #[serde(default)]
    pub paper: Option<PaperId>,
}

/// Input of `workspace.detach`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Detach {
    /// The paper.
    pub paper: PaperId,
    /// The attached file.
    pub file: BlobRef,
}
