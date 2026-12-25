//! Contract of the Publishing engine — citations and reference files.
//!
//! See `engines/publishing/CONTRACT.md` (plan 2026-12-12 §7 C1).
#![deny(missing_docs)]

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use ep_types::PaperId;

/// Contract version; experimental until a second host uses it.
pub const VERSION: &str = "0.4.0";

/// Command names.
pub mod commands {
    /// Citations of papers or references in a style.
    pub const CITE: &str = "publishing.cite";
    /// Papers or references as a reference file (BibTeX, RIS, CSL-JSON, `EndNote` XML).
    pub const EXPORT: &str = "publishing.export";
    /// The library as a folder of files: PDFs with their annotations, notes, a `.bib` (plan C10).
    pub const EXPORT_LIBRARY: &str = "publishing.export_library";
    /// A paper's highlights and notes as Markdown or Typst, with citations and pages.
    pub const EXPORT_NOTES: &str = "publishing.export_notes";
}

/// Error kinds reported in `CommandError::Failed { kind }`.
pub mod errors {
    /// No such paper.
    pub const NOT_FOUND: &str = "not_found";
    /// Nothing to cite.
    pub const EMPTY: &str = "empty";
    /// The folder or a file in it cannot be written.
    pub const IO: &str = "io";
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
    /// Details a reader needs that are not known, in this order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<Detail>,
}

/// A detail of a citation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Detail {
    /// Who wrote it.
    Authors,
    /// When it came out.
    Year,
    /// The journal, proceedings or book it is in.
    Container,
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

/// Input of `publishing.export_library`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LibraryExport {
    /// The folder to write into (made when missing).
    pub folder: String,
    /// Only these papers; all papers of the open library when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub papers: Option<Vec<PaperId>>,
}

/// Output of `publishing.export_library`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LibraryExported {
    /// The folder written.
    pub folder: String,
    /// Papers written.
    pub papers: u32,
    /// Of them, PDFs written with their annotations.
    pub annotated: u32,
    /// Notes files written.
    pub notes: u32,
    /// Every file written, relative to the folder, with `/`.
    pub files: Vec<String>,
}

/// The format of `publishing.export_notes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NotesFormat {
    /// Markdown with Pandoc citations (`.md`).
    Markdown,
    /// Typst (`.typ`).
    Typst,
}

/// Input of `publishing.export_notes`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NotesExport {
    /// The paper.
    pub paper: PaperId,
    /// Markdown or Typst.
    pub format: NotesFormat,
}

/// Output of `publishing.export_notes`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NotesExported {
    /// The document.
    pub text: String,
    /// File extension, without the dot.
    pub extension: String,
    /// The paper's BibTeX entry, for `<key>.bib` beside the document.
    pub bib: String,
    /// Its BibTeX key, which the citations use.
    pub key: String,
}
