//! The knowledge pack format (design §9.1, §9.8): one read-only folder per pack.
//!
//! | File | Holds |
//! |---|---|
//! | `manifest.toml` | [`PackManifest`], with the SHA-256 of every other file |
//! | `pages.jsonl` | one [`PackPage`] per line |
//! | `paragraphs.jsonl` | one [`PackParagraph`] per line, in vector order |
//! | `vectors.f16` | one unit-length vector per paragraph, f16 little endian |
//! | `formulas.jsonl` | one [`PackFormula`] per line |
//! | `links.jsonl` | one [`PackLink`] per line |

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Relation;

/// Version of the pack format this contract reads and writes.
pub const PACK_FORMAT: u32 = 1;

/// The files of a pack besides its manifest, in the order they are written.
pub const PACK_FILES: [&str; 5] = [
    "pages.jsonl",
    "paragraphs.jsonl",
    "vectors.f16",
    "formulas.jsonl",
    "links.jsonl",
];

/// Licence of packs made from Wikipedia.
pub const WIKIPEDIA_LICENCE: &str = "CC BY-SA 4.0";

/// `manifest.toml`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PackManifest {
    /// [`PACK_FORMAT`] when written.
    pub format: u32,
    /// Pack id, such as `core`.
    pub id: String,
    /// Name shown.
    pub name: String,
    /// Version of this pack.
    pub version: String,
    /// What the pack covers, in words.
    pub scope: String,
    /// Pages.
    pub pages: u64,
    /// Paragraphs (and vectors).
    pub paragraphs: u64,
    /// Formulas, signed or not.
    pub formulas: u64,
    /// Links between pages.
    pub links: u64,
    /// When it was built (UTC, RFC 3339).
    pub built_at: String,
    /// Where the pages came from, such as `en.wikipedia.org`.
    pub source: String,
    /// Embedding model id (its file name).
    pub embedder: String,
    /// Vector length.
    pub dims: u32,
    /// Version of the signature table used for the formulas.
    pub signature_table: u32,
    /// Licence of the text.
    pub licence: String,
    /// Attribution shown with every quote.
    pub attribution: String,
    /// SHA-256 (lowercase hex) of every file in [`PACK_FILES`].
    pub files: BTreeMap<String, String>,
}

/// What a section of a page is for (design §6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SectionRole {
    /// The text before the first heading: the problem or purpose.
    Lead,
    /// Definition, formulation, theory, derivation: objective, equations, assumptions.
    Formulation,
    /// Algorithm, method, procedure, computation: steps, input, output.
    Algorithm,
    /// Applications and uses: fields of use, names.
    Uses,
    /// Relations, variants, generalisations, special cases.
    Relations,
    /// Any other kept section.
    Other,
    /// History, references, links, notes, software: never kept.
    Skipped,
}

/// One section of a page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PackSection {
    /// Heading as written (empty for the lead).
    pub title: String,
    /// Heading level (1 for the lead, 2 for `==`, …).
    pub level: u8,
    /// Its role.
    pub role: SectionRole,
    /// Whether its paragraphs were kept.
    pub kept: bool,
}

/// One line of `pages.jsonl`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PackPage {
    /// Title.
    pub title: String,
    /// Page id at the source.
    pub page_id: u64,
    /// Revision the text was taken from.
    pub revision: u64,
    /// Link to the page.
    pub url: String,
    /// Wikidata item, such as `Q123`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wikidata: Option<String>,
    /// Sections in order.
    pub sections: Vec<PackSection>,
    /// Titles that redirect here.
    #[serde(default)]
    pub redirects: Vec<String>,
    /// Other names (Wikidata aliases).
    #[serde(default)]
    pub aliases: Vec<String>,
    /// Why the page was kept, such as `class: numerical method`.
    pub reason: String,
}

/// One line of `paragraphs.jsonl`; its line number is its vector's index.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PackParagraph {
    /// Index of the page in `pages.jsonl`.
    pub page: u32,
    /// Index of the section in its page.
    pub section: u16,
    /// Order within the section.
    pub order: u16,
    /// Plain text, as embedded.
    pub text: String,
}

/// One line of `formulas.jsonl`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PackFormula {
    /// Index of the page.
    pub page: u32,
    /// Index of the section.
    pub section: u16,
    /// LaTeX as written.
    pub latex: String,
    /// Normal form, when the formula is an equation with an unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal: Option<String>,
    /// Hash of the normal form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    /// Family, such as `Laplace`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
}

/// One line of `links.jsonl`: a link from a pack page to another page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PackLink {
    /// Index of the page the link is on.
    pub from: u32,
    /// Title linked to.
    pub to: String,
    /// Index of the linked page when it is in the pack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_page: Option<u32>,
    /// The relation a sentence states, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relation: Option<Relation>,
    /// That sentence, word for word.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sentence: Option<String>,
}
