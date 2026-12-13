//! Zotero, read only (plan 2026-12-12 C2).

use ep_types::PaperId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A paper's id in another program.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExternalId {
    /// The program (`zotero`).
    pub source: String,
    /// Its library (`user` for the personal Zotero library).
    pub library: String,
    /// The item's key there.
    pub key: String,
    /// Its citation key (Better BibTeX, or Zotero's own field), when it has one.
    #[serde(default)]
    pub citekey: Option<String>,
}

/// Whether Zotero's local API answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ZoteroApi {
    /// Zotero runs and its local API answers.
    On,
    /// Zotero runs but *Allow other applications on this computer to communicate with Zotero* is off.
    Off,
    /// Nothing answers: Zotero is not running.
    NotRunning,
}

/// Output of `workspace.zotero_status`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ZoteroStatus {
    /// The local API.
    pub api: ZoteroApi,
    /// Better BibTeX answers (citation keys).
    pub better_bibtex: bool,
    /// Zotero's data folder, when one with `zotero.sqlite` is in the usual place.
    pub data_dir: Option<String>,
}

/// Input of `workspace.zotero_library`: where to read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ZoteroSource {
    /// Zotero's data folder: a copy of its `zotero.sqlite` is read. Without it, the running
    /// Zotero is asked.
    #[serde(default)]
    pub data_dir: Option<String>,
}

/// A Zotero collection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ZoteroCollection {
    /// Key.
    pub key: String,
    /// Name.
    pub name: String,
    /// The collection it is in.
    pub parent: Option<String>,
    /// Items directly in it.
    pub items: u32,
}

/// A Zotero item (not an attachment or a note).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ZoteroItem {
    /// Key.
    pub key: String,
    /// Zotero's item type (`journalArticle`, `book`, …).
    pub kind: String,
    /// Title.
    pub title: String,
    /// Authors, "Family, Given" (or a single name).
    pub authors: Vec<String>,
    /// Year.
    pub year: Option<String>,
    /// Journal, proceedings or book title.
    pub container: Option<String>,
    /// Volume.
    pub volume: Option<String>,
    /// Issue.
    pub issue: Option<String>,
    /// Pages.
    pub pages: Option<String>,
    /// DOI.
    pub doi: Option<String>,
    /// Web address.
    pub url: Option<String>,
    /// Tags.
    pub tags: Vec<String>,
    /// Keys of the collections it is in.
    pub collections: Vec<String>,
    /// Where its first PDF is on this computer.
    pub pdf: Option<String>,
    /// Citation key.
    pub citekey: Option<String>,
}

/// Where a Zotero library was read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ZoteroFrom {
    /// The running Zotero's local API.
    Api,
    /// A copy of `zotero.sqlite`.
    Copy,
}

/// Output of `workspace.zotero_library`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ZoteroLibrary {
    /// Where it was read from.
    pub from: ZoteroFrom,
    /// Collections.
    pub collections: Vec<ZoteroCollection>,
    /// Items.
    pub items: Vec<ZoteroItem>,
}

/// Input of `workspace.zotero_import`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ZoteroImport {
    /// As in `ZoteroSource`.
    #[serde(default)]
    pub data_dir: Option<String>,
    /// Collection keys to bring in (empty: every item).
    #[serde(default)]
    pub collections: Vec<String>,
}

/// Output of `workspace.zotero_import`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ZoteroImported {
    /// Papers new in the library.
    pub added: u32,
    /// Items already in the library.
    pub already: u32,
    /// Of those, the ones whose Zotero id, tags or folders changed.
    pub updated: u32,
    /// Items without a PDF on this computer (not brought in).
    pub without_pdf: u32,
    /// The papers, new and already there.
    pub papers: Vec<PaperId>,
}
