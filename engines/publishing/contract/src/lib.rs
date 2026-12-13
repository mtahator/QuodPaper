//! Contract of the Publishing engine — citations and reference files.
//!
//! See `engines/publishing/CONTRACT.md` (plan 2026-12-12 §7 C1).
#![deny(missing_docs)]

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use ep_types::PaperId;

/// Contract version; experimental until a second host uses it.
pub const VERSION: &str = "0.1.0";

/// Command names.
pub mod commands {
    /// Citations of papers or references in a style.
    pub const CITE: &str = "publishing.cite";
    /// Papers or references as a reference file (BibTeX, RIS, CSL-JSON, `EndNote` XML).
    pub const EXPORT: &str = "publishing.export";
}

/// Error kinds reported in `CommandError::Failed { kind }`.
pub mod errors {
    /// No such paper.
    pub const NOT_FOUND: &str = "not_found";
    /// Nothing to cite.
    pub const EMPTY: &str = "empty";
}

/// A citation style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    /// APA 7th edition.
    Apa,
    /// IEEE.
    Ieee,
    /// Chicago author-date, 17th edition.
    Chicago,
    /// American Chemical Society.
    Acs,
    /// Vancouver (ICMJE / NLM).
    Vancouver,
    /// Harvard (Cite Them Right).
    Harvard,
    /// MLA 9th edition.
    Mla,
}

/// A reference file format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    /// BibTeX (`.bib`).
    Bibtex,
    /// RIS (`.ris`).
    Ris,
    /// CSL-JSON (`.json`).
    CslJson,
    /// `EndNote` XML (`.xml`).
    EndnoteXml,
}

/// What kind of work an item is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A journal article.
    #[default]
    Article,
    /// A book.
    Book,
    /// A chapter of a book.
    Chapter,
    /// A paper in conference proceedings.
    Conference,
    /// A thesis.
    Thesis,
    /// A report or preprint.
    Report,
    /// A web page.
    Web,
}

/// What is known about a work. Every field but the title may be missing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Item {
    /// Kind.
    #[serde(default)]
    pub kind: Kind,
    /// Title, as written.
    pub title: String,
    /// Authors in order, each as written ("Family, Given", "Given Family" or "Family IJ").
    #[serde(default)]
    pub authors: Vec<String>,
    /// Year.
    #[serde(default)]
    pub year: Option<String>,
    /// Journal, proceedings or book the work is in.
    #[serde(default)]
    pub container: Option<String>,
    /// Volume.
    #[serde(default)]
    pub volume: Option<String>,
    /// Issue.
    #[serde(default)]
    pub issue: Option<String>,
    /// Pages ("123-130") or article number.
    #[serde(default)]
    pub pages: Option<String>,
    /// Publisher.
    #[serde(default)]
    pub publisher: Option<String>,
    /// DOI, without `https://doi.org/`.
    #[serde(default)]
    pub doi: Option<String>,
    /// Web address.
    #[serde(default)]
    pub url: Option<String>,
    /// The entry as printed in a reference list; missing details are read from it.
    #[serde(default)]
    pub text: Option<String>,
}

/// Something to cite.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Source {
    /// An entry of a paper's reference list, as the Document engine read it.
    Reference {
        /// The paper whose list it is in.
        paper: PaperId,
        /// The entry (`Reference::index`).
        index: u32,
    },
    /// A paper of the library.
    Paper {
        /// Which paper.
        paper: PaperId,
    },
    /// A work given whole (a reference of a paper).
    Item {
        /// The work.
        item: Box<Item>,
    },
}

/// Input of `publishing.cite`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CiteRequest {
    /// What to cite, in order.
    pub sources: Vec<Source>,
    /// Style.
    pub style: Style,
}

/// One formatted entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Entry {
    /// Plain text.
    pub text: String,
    /// The same with `<i>` and `<b>`, everything else escaped.
    pub html: String,
}

/// Output of `publishing.cite`: the entries in the style's order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Cited {
    /// Entries.
    pub entries: Vec<Entry>,
}

/// Input of `publishing.export`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExportRequest {
    /// What to export, in order.
    pub sources: Vec<Source>,
    /// Format.
    pub format: Format,
}

/// Output of `publishing.export`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Exported {
    /// The file's contents.
    pub text: String,
    /// File extension, without the dot.
    pub extension: String,
    /// The key of each item, in order (BibTeX keys; ids in the other formats).
    pub keys: Vec<String>,
}
