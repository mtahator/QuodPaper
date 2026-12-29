//! A paper's profile (design §16.2, step E3): what the engine keeps of a paper to connect it.
//!
//! The facade fills a [`PaperText`] from the other engines (Knowledge passages, Document
//! formulas and citations, Inference vectors); the core turns it into a [`Profile`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::PaperId;

/// The version of the profile rules; a profile of another version is made again. Before 6 a
/// profile held formulas that were never proven; since 7 it also holds those a model looked at.
pub const PROFILE_VERSION: u32 = 11;

/// `connections.profile_paper` input.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "PaperProfileRequest")]
pub struct ProfileRequest {
    /// The paper.
    pub paper: PaperId,
    /// Make it again even when the kept one is current.
    #[serde(default)]
    pub force: bool,
}

/// `connections.profile_library` input: profile every paper of the open library (or these).
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "PaperProfileLibrary")]
pub struct ProfileLibrary {
    /// Only these papers.
    #[serde(default)]
    pub papers: Option<Vec<PaperId>>,
    /// Make them again even when current.
    #[serde(default)]
    pub force: bool,
}

/// What a profile holds, in numbers (`connections.profile_paper` output).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "PaperProfileInfo")]
pub struct ProfileInfo {
    /// The paper.
    pub paper: PaperId,
    /// [`PROFILE_VERSION`] it was made with.
    pub version: u32,
    /// Paragraphs kept.
    pub paragraphs: usize,
    /// Paragraph vectors (0 without an embedding model).
    pub vectors: usize,
    /// Equations that signed.
    pub equations: usize,
    /// Display formulas proven to be the printed ones.
    #[serde(default)]
    pub proven: usize,
    /// Display formulas read by a model and not proven: used too.
    #[serde(default)]
    pub enhanced: usize,
    /// Display formulas the person wrote and nothing proves: used too.
    #[serde(default)]
    pub edited: usize,
    /// Display formulas the person confirmed and the app has not proven: used too.
    #[serde(default)]
    pub confirmed: usize,
    /// Display formulas left out: the app's own reading that is not proven, and what cannot be drawn.
    #[serde(default)]
    pub left_out: usize,
    /// Method mentions.
    pub mentions: usize,
    /// The embedding model of the vectors.
    #[serde(default)]
    pub embedder: Option<String>,
    /// Paragraphs the embedding model refused even cut short: they have no vector (design §20.5).
    #[serde(default)]
    pub unembedded: usize,
    /// When it was made (Unix ms).
    pub made_ms: i64,
}

/// What a paragraph does in its paper (from the section role).
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "ConnectionsParagraphRole")]
pub enum ParagraphRole {
    /// The abstract (the first paragraph before the introduction, or a section so named).
    Abstract,
    /// Introduction.
    Introduction,
    /// Background and related work.
    Background,
    /// Method, model, theory, formulation.
    Method,
    /// Data and experiments.
    Data,
    /// Results.
    Results,
    /// Discussion.
    Discussion,
    /// Conclusion.
    Conclusion,
    /// Anything else.
    #[default]
    Other,
}

/// One paragraph of the paper, as the facade hands it over.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ConnectionsTextParagraph")]
pub struct TextParagraph {
    /// 0-based, in reading order.
    pub n: u32,
    /// Its role.
    pub role: ParagraphRole,
    /// Its section's heading.
    pub section: String,
    /// First and last page (1-based).
    pub pages: [u32; 2],
    /// Its text, word for word.
    pub text: String,
}

/// A display formula with its LaTeX: proven to be the printed one (ADR-019), read by a model
/// (ADR-020), or written by the person.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ConnectionsTextFormula")]
pub struct TextFormula {
    /// 1-based page.
    pub page: u32,
    /// LaTeX.
    pub latex: String,
    /// A model looked at it, and it is not proven.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub enhanced: bool,
    /// The person wrote it, and it is not proven.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub edited: bool,
    /// The person confirmed it, whoever wrote it, and the app has not proven it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirmed: bool,
}

/// A citation marker in the text, with the reference entries it points to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ConnectionsTextMarker")]
pub struct TextMarker {
    /// 1-based page.
    pub page: u32,
    /// The marker as printed: "[12]", "(Smith et al., 2020)".
    pub text: String,
    /// Indices into [`PaperText::references`].
    pub entries: Vec<u32>,
}

/// A reference entry of the paper.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ConnectionsTextReference")]
pub struct TextReference {
    /// Its index in the list.
    pub index: u32,
    /// The entry as printed.
    pub text: String,
    /// Its title, when read.
    #[serde(default)]
    pub title: Option<String>,
    /// DOI.
    #[serde(default)]
    pub doi: Option<String>,
    /// arXiv id.
    #[serde(default)]
    pub arxiv: Option<String>,
    /// Year.
    #[serde(default)]
    pub year: Option<u32>,
}

/// Everything the core needs to profile a paper.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ConnectionsPaperText")]
pub struct PaperText {
    /// The paper.
    pub paper: PaperId,
    /// Its title.
    #[serde(default)]
    pub title: Option<String>,
    /// Its DOI.
    #[serde(default)]
    pub doi: Option<String>,
    /// Its paragraphs.
    pub paragraphs: Vec<TextParagraph>,
    /// Display formulas with LaTeX (empty without the formula model).
    #[serde(default)]
    pub formulas: Vec<TextFormula>,
    /// Citation markers.
    #[serde(default)]
    pub markers: Vec<TextMarker>,
    /// Reference entries.
    #[serde(default)]
    pub references: Vec<TextReference>,
    /// What its abbreviations stand for in it, `(abbreviation, words)`: only those with one
    /// meaning in the paper.
    #[serde(default)]
    pub meanings: Vec<(String, String)>,
}

/// Where an equation of a profile comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "ConnectionsEquationFrom")]
pub enum EquationFrom {
    /// A display formula's LaTeX: proven, or read by a model.
    Formula,
    /// A line of the text that reads as an equation. Not made since profile version 6: the levels
    /// and fractions of a formula are lost in the text, so it is not proven.
    Text,
    /// The text names it ("Laplace's equation"): the family's usual form.
    Named,
}

/// An equation of the paper that signed (design §5).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "PaperProfileEquation")]
pub struct ProfileEquation {
    /// 1-based page.
    pub page: u32,
    /// Where it comes from.
    pub from: EquationFrom,
    /// What was signed: the LaTeX (for `named`, the family's usual form).
    pub latex: String,
    /// The words of the paper it was found in, word for word (the sentence or the line).
    pub quote: String,
    /// Its normal form.
    pub normal: String,
    /// Hash of the normal form.
    pub hash: String,
    /// Its family (`laplace`, `diffusion`, …, `unknown`).
    pub family: String,
    /// How many times the paper gives or names it.
    #[serde(default = "one")]
    pub count: u32,
    /// The role of the paragraph of its quote.
    #[serde(default)]
    pub role: ParagraphRole,
    /// It rests on a formula a model read, which is not proven.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub enhanced: bool,
    /// It rests on a formula the person wrote, which is not proven.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub edited: bool,
    /// It rests on a formula the person confirmed, which the app has not proven.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirmed: bool,
}

fn one() -> u32 {
    1
}

/// Whether a paper uses a method it names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "ConnectionsUsage")]
pub enum Usage {
    /// It uses, proposes or studies it.
    Used,
    /// Its words do not tell.
    #[default]
    Unclear,
    /// It only names it: what others do, or what it sets itself apart from.
    Mentioned,
}

/// A method the paper names.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ConnectionsMention")]
pub struct Mention {
    /// The name as written ("proper orthogonal decomposition").
    pub name: String,
    /// Its key (design §16.4): lower case, singular, no "the".
    pub key: String,
    /// The abbreviation given with it, if any.
    #[serde(default)]
    pub short: Option<String>,
    /// 1-based page.
    pub page: u32,
    /// The paragraph (`n`).
    pub paragraph: u32,
    /// The role of that paragraph.
    pub role: ParagraphRole,
    /// The sentence, word for word.
    pub quote: String,
    /// Reference entries cited in that sentence.
    #[serde(default)]
    pub cites: Vec<u32>,
    /// How many times the paper names it.
    pub count: u32,
    /// Whether the paper uses it, or only names it.
    #[serde(default)]
    pub usage: Usage,
    /// A model read it as the paper's own method (design §20.8): kept when the mentions are
    /// found again.
    #[serde(default)]
    pub own: bool,
}

/// A method a model read in the paper's text (`knowledge.get_digest`, methods of the sections).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ConnectionsSaidMethod")]
pub struct SaidMethod {
    /// The name, as it stands in the quote.
    pub name: String,
    /// Whether the paper uses it, all its sections together.
    pub usage: Usage,
    /// The sentence that shows it, word for word.
    pub quote: String,
}

/// A reference of the paper as a key for the sources channel.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[schemars(rename = "ConnectionsSourceKey")]
pub struct SourceKey {
    /// `doi:…`, `arxiv:…` or `title:…` (normalised).
    pub key: String,
    /// The entry's index.
    pub index: u32,
}

/// A paper's profile, as kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "PaperProfile")]
pub struct Profile {
    /// The paper.
    pub paper: PaperId,
    /// [`PROFILE_VERSION`].
    pub version: u32,
    /// The paper's title.
    #[serde(default)]
    pub title: Option<String>,
    /// Its own keys (`doi:…`, `title:…`), to see who cites it.
    #[serde(default)]
    pub own_keys: Vec<String>,
    /// Paragraphs kept.
    pub paragraphs: Vec<TextParagraph>,
    /// One vector per paragraph, same order, unit length (none without an embedder; an empty
    /// one for a paragraph the model refused, design §20.5).
    #[serde(default)]
    pub vectors: Vec<Vec<f32>>,
    /// The embedder of the vectors.
    #[serde(default)]
    pub embedder: Option<String>,
    /// Equations that signed.
    pub equations: Vec<ProfileEquation>,
    /// Methods named.
    pub mentions: Vec<Mention>,
    /// Term counts (lower-case words and two-word phrases, stop words out).
    pub terms: Vec<(String, u32)>,
    /// References as keys.
    pub sources: Vec<SourceKey>,
    /// Citation markers (to find what a mention cites when the names are learnt again).
    #[serde(default)]
    pub markers: Vec<TextMarker>,
    /// The reference entries (for the sources a mention cites, E7).
    #[serde(default)]
    pub references: Vec<TextReference>,
    /// The display formulas that are used, as given.
    #[serde(default)]
    pub formulas: Vec<TextFormula>,
    /// Display formulas of the paper that are not used.
    #[serde(default)]
    pub left_out: usize,
    /// What its abbreviations stood for when it was made.
    #[serde(default)]
    pub meanings: Vec<(String, String)>,
    /// The methods a model read in it; missing when none read it for them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<Vec<SaidMethod>>,
    /// When it was made (Unix ms).
    pub made_ms: i64,
}

impl Profile {
    /// The text the profile was made from (for making its mentions again with new names).
    #[must_use]
    pub fn text(&self) -> PaperText {
        PaperText {
            paper: self.paper,
            title: self.title.clone(),
            doi: None,
            paragraphs: self.paragraphs.clone(),
            formulas: self.formulas.clone(),
            markers: self.markers.clone(),
            references: self.references.clone(),
            meanings: self.meanings.clone(),
        }
    }

    /// How many of its formulas a model read, and are not proven.
    #[must_use]
    pub fn enhanced(&self) -> usize {
        self.formulas.iter().filter(|f| f.enhanced).count()
    }

    /// How many of its formulas the person wrote, and are not proven.
    #[must_use]
    pub fn edited(&self) -> usize {
        self.formulas.iter().filter(|f| f.edited).count()
    }

    /// How many of its formulas the person confirmed, and the app has not proven.
    #[must_use]
    pub fn confirmed(&self) -> usize {
        self.formulas.iter().filter(|f| f.confirmed).count()
    }

    /// How many of its formulas are proven.
    #[must_use]
    pub fn proven(&self) -> usize {
        self.formulas.len() - self.enhanced() - self.edited() - self.confirmed()
    }

    /// Its numbers.
    #[must_use]
    pub fn info(&self) -> ProfileInfo {
        ProfileInfo {
            paper: self.paper,
            version: self.version,
            paragraphs: self.paragraphs.len(),
            vectors: self.vectors.iter().filter(|v| !v.is_empty()).count(),
            unembedded: self.vectors.iter().filter(|v| v.is_empty()).count(),
            equations: self.equations.len(),
            proven: self.proven(),
            enhanced: self.enhanced(),
            edited: self.edited(),
            confirmed: self.confirmed(),
            left_out: self.left_out,
            mentions: self.mentions.len(),
            embedder: self.embedder.clone(),
            made_ms: self.made_ms,
        }
    }
}
