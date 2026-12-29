//! Contract of the Knowledge engine — digests of papers and asking the library.
//!
//! See `engines/knowledge/CONTRACT.md`.
#![deny(missing_docs)]

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use ep_types::{BlobRef, PaperId};

mod chat;
mod matrix;
mod meanings;
mod passages;
mod reading;
mod scholar;
mod terms;
pub use chat::*;
pub use matrix::*;
pub use meanings::*;
pub use passages::*;
pub use reading::*;
pub use scholar::*;
pub use terms::*;

/// Contract version; experimental until a second host uses it (Draft 2.2 §8.3).
pub const VERSION: &str = "0.28.0";

/// Version of the digest format; older digests are made again.
pub const DIGEST_VERSION: u32 = 1;

/// Command names.
pub mod commands {
    /// Make (or finish) the digest of a paper.
    pub const DIGEST_PAPER: &str = "knowledge.digest_paper";
    /// What digests there are.
    pub const DIGESTS: &str = "knowledge.digests";
    /// The digest of a paper.
    pub const GET_DIGEST: &str = "knowledge.get_digest";
    /// Make digests of the library in the background.
    pub const DIGEST_LIBRARY: &str = "knowledge.digest_library";
    /// Stop making digests.
    pub const DIGEST_STOP: &str = "knowledge.digest_stop";
    /// State of making digests.
    pub const DIGEST_STATUS: &str = "knowledge.digest_status";
    /// The answer to how much reading many papers takes.
    pub const DIGEST_ANSWER: &str = "knowledge.digest_answer";
    /// Whether another engine may send questions about papers that nobody waits for.
    pub const MAY_READ: &str = "knowledge.may_read";
    /// Ask the library.
    pub const FIND: &str = "knowledge.find";
    /// One cell of the cross-paper matrix, from its paper, with a located quote (plan C9).
    pub const MATRIX_CELL: &str = "knowledge.matrix_cell";
    /// The cells of a matrix that are there; none is made.
    pub const MATRIX_KEPT: &str = "knowledge.matrix_kept";
    /// The AI outline of a paper: bullets per key section, each with a located quote.
    pub const OUTLINE: &str = "knowledge.outline";
    /// The AI outline kept with a paper, if there is one; nothing is made.
    pub const KEPT_OUTLINE: &str = "knowledge.kept_outline";
    /// Quick Read: for a question, what the paper answers, how, and its caveats, with quotes.
    pub const QUICK_READ: &str = "knowledge.quick_read";
    /// Make the passages of a paper and index them.
    pub const INDEX_PAPER: &str = "knowledge.index_paper";
    /// What is indexed.
    pub const INDEX_STATUS: &str = "knowledge.index_status";
    /// The passages of a paper.
    pub const PASSAGES: &str = "knowledge.passages";
    /// The vectors a paper's passages have; none is made.
    pub const PASSAGE_VECTORS: &str = "knowledge.passage_vectors";
    /// Hybrid search over passages.
    pub const SEARCH: &str = "knowledge.search";
    /// A quote's exact place on the page.
    pub const LOCATE: &str = "knowledge.locate";
    /// Ask a chat with papers.
    pub const PAPER_CHAT: &str = "knowledge.paper_chat";
    /// The chats.
    pub const CHATS: &str = "knowledge.chats";
    /// One chat.
    pub const CHAT: &str = "knowledge.chat";
    /// Rename a chat.
    pub const RENAME_CHAT: &str = "knowledge.rename_chat";
    /// Remove a chat.
    pub const REMOVE_CHAT: &str = "knowledge.remove_chat";
    /// Where a term is defined and used.
    pub const TERM_USAGE: &str = "knowledge.term_usage";
    /// What the abbreviations of a paper stand for in it.
    pub const MEANINGS: &str = "knowledge.meanings";
    /// Say what an abbreviation stands for in a paper.
    pub const SET_MEANING: &str = "knowledge.set_meaning";
    /// A narrow yes/no question.
    pub const JUDGE: &str = "knowledge.judge";
    /// The reference list of a paper, with what is known of each entry.
    pub const REFERENCES: &str = "knowledge.references";
    /// A bibliography entry as a work.
    pub const RESOLVE_REFERENCE: &str = "knowledge.resolve_reference";
    /// Match a paper's whole reference list with what the sources say it cites.
    pub const MATCH_REFERENCES: &str = "knowledge.match_references";
    /// Search scholarly sources.
    pub const SCHOLAR_SEARCH: &str = "knowledge.scholar_search";
    /// Papers citing a work.
    pub const CITING: &str = "knowledge.citing";
    /// The comments on a work, the replies to them, its corrections and retractions.
    pub const NOTICES: &str = "knowledge.notices";
    /// Papers related to a work.
    pub const RELATED: &str = "knowledge.related";
    /// The works a work cites (its references).
    pub const WORK_REFERENCES: &str = "knowledge.work_references";
    /// Look a work up by its DOI.
    pub const FIND_WORK: &str = "knowledge.find_work";
    /// Look the details of a paper up, once, and keep them with it.
    pub const LOOK_UP_PAPER: &str = "knowledge.look_up_paper";
    /// Add the open-access copy of a work to the library.
    pub const FETCH_FULLTEXT: &str = "knowledge.fetch_fulltext";
    /// What was asked of the network.
    pub const NETWORK_LOG: &str = "knowledge.network_log";
    /// Whether scholarly sources may be asked.
    pub const NETWORK_SETTING: &str = "knowledge.network_setting";
    /// Allow or stop asking scholarly sources.
    pub const SET_NETWORK: &str = "knowledge.set_network";
    /// Whether the text of some papers must stay on this computer.
    // own copy: the name itself.
    pub const SENSITIVITY: &str = "knowledge.sensitivity";
    /// What AI said and what changed about a paper.
    pub const HISTORY: &str = "knowledge.history";
    /// Delete provenance entries.
    pub const FORGET: &str = "knowledge.forget";
    /// Correct a provenance entry.
    pub const EDIT_MEMORY: &str = "knowledge.edit_memory";
}

/// Event names.
pub mod events {
    /// State of making digests: `DigestStatus`.
    pub const DIGESTING: &str = "knowledge.digesting";
    /// A digest was made: `{ paper, level, complete }`.
    pub const DIGESTED: &str = "knowledge.digested";
    /// A search so far: `{ id, step, result }`.
    pub const FINDING: &str = "knowledge.finding";
    /// A paper was indexed: `IndexInfo`.
    pub const INDEXED: &str = "knowledge.indexed";
    /// A chat answer so far: `Chatting`.
    pub const CHATTING: &str = "knowledge.chatting";
    /// A request to the network: `NetworkEntry`.
    pub const NETWORK: &str = "knowledge.network";
    /// Asking scholarly sources was allowed or stopped: `NetworkSetting`.
    pub const NETWORK_CHANGED: &str = "knowledge.network_changed";
}

/// Error kinds besides those of the engines used.
pub mod errors {
    /// The question holds no word to look for.
    pub const NOTHING_TO_FIND: &str = "nothing_to_find";
    /// The paper has no text.
    pub const NO_TEXT: &str = "no_text";
    /// The paper is not indexed and could not be.
    pub const NOT_INDEXED: &str = "not_indexed";
    /// No such chat.
    pub const NO_CHAT: &str = "no_chat";
    /// The person has not allowed the network.
    pub const NETWORK_OFF: &str = "network_off";
    /// The work has no open-access file.
    pub const NOT_OPEN_ACCESS: &str = "not_open_access";
    /// Free copies are known, but their websites did not let the app have them.
    pub const COPY_REFUSED: &str = "copy_refused";
    /// Free copies are known, but nothing is at their addresses any more.
    pub const COPY_MISSING: &str = "copy_missing";
    /// Free copies are known, but their websites did not answer or are out of order.
    pub const COPY_NO_ANSWER: &str = "copy_no_answer";
    /// Free copies are known, but their addresses lead to pages without a PDF.
    pub const COPY_NO_PDF: &str = "copy_no_pdf";
    /// No source knows a work of this DOI, or it is no DOI.
    pub const UNKNOWN_WORK: &str = "unknown_work";
    /// A scholarly source failed after retries.
    pub const SOURCE_FAILED: &str = "source_failed";
    /// A scholarly source asks to be left alone for a while; what was asked may be had later.
    pub const SOURCES_WAIT: &str = "sources_wait";
    /// No judge of that name.
    pub const UNKNOWN_JUDGE: &str = "unknown_judge";
}

/// How much a digest holds.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "DigestLevel")]
pub enum Level {
    /// Headings, captions and telling words (no model).
    #[default]
    Basic,
    /// Written summaries too.
    Full,
}

/// Where a section's summary comes from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "SummarySource")]
pub enum Source {
    /// Written by the model and checked against the section.
    Written,
    /// The section's own sentences.
    Quoted,
    /// There is none.
    #[default]
    None,
}

/// What a section does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)] // the names say it
#[schemars(rename = "SectionRole")]
pub enum Role {
    Introduction,
    Background,
    Method,
    Data,
    Results,
    Discussion,
    Conclusion,
    Instructions,
    Legal,
    Administrative,
    Appendix,
    References,
    #[default]
    Other,
}

/// A sentence of the paper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Quote {
    /// 1-based page.
    pub page: u32,
    /// Word for word.
    pub text: String,
}

/// Whether a paper uses a method it names.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "DigestUsage")]
pub enum Usage {
    /// It uses or proposes it.
    Used,
    /// It only names it: others use it, or it is compared with it.
    Mentioned,
    /// The words do not tell.
    #[default]
    Unclear,
}

/// A method a section names, as the model read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "DigestMethod")]
pub struct Method {
    /// Its name, as it stands in the quote.
    pub name: String,
    /// Whether the paper uses it.
    pub usage: Usage,
    /// The sentence that shows it, word for word.
    pub quote: Quote,
}

/// The digest of one section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SectionDigest {
    /// Stable within the digest (`s12`).
    pub id: String,
    /// Heading, or the pages.
    pub title: String,
    /// Depth of the heading, from 1.
    pub level: u32,
    /// First and last page (1-based).
    pub pages: (u32, u32),
    /// What it does.
    #[serde(default)]
    pub role: Role,
    /// 1–3 sentences (empty when there is none).
    #[serde(default)]
    pub summary: String,
    /// Subjects, cleaned.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Important words, as they stand in the section.
    #[serde(default)]
    pub terms: Vec<String>,
    /// Sentences that carry the summary.
    #[serde(default)]
    pub support: Vec<Quote>,
    /// The methods it names; missing when no model was asked for them (0.28.0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub methods: Option<Vec<Method>>,
    /// Where the summary comes from.
    #[serde(default)]
    pub source: Source,
}

/// Kind of a labelled object or of a place.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "PlaceKind")]
pub enum Kind {
    /// A figure or chart.
    Figure,
    /// A table.
    Table,
    /// An equation.
    Equation,
    /// A section.
    Section,
    /// Running text.
    #[default]
    Text,
}

/// A labelled figure, table or equation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "DigestObject")]
pub struct ObjectDigest {
    /// Kind.
    pub kind: Kind,
    /// Label as printed (`Figure 2.3`).
    pub label: String,
    /// 1-based page.
    pub page: u32,
    /// Top on its page (points).
    pub y: f32,
    /// Id in the Document engine.
    pub object: String,
    /// Its area on the page in points (left, top, right, bottom).
    #[serde(default)]
    pub rect: Option<[f32; 4]>,
    /// Caption or text of it.
    #[serde(default)]
    pub caption: String,
}

/// The digest of a paper.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Digest {
    /// Format.
    pub version: u32,
    /// Paper id.
    pub paper: String,
    /// Content hash of the file it was made from (a changed file is read again).
    #[serde(default)]
    pub file: Option<String>,
    /// Pages of the document.
    pub pages: u32,
    /// How much it holds.
    pub level: Level,
    /// Every section that can have a summary was looked at.
    #[serde(default)]
    pub complete: bool,
    /// Title.
    pub title: String,
    /// What the document is (`research paper`, `report`, …).
    #[serde(default)]
    pub kind: String,
    /// 3–5 sentences (empty when basic).
    #[serde(default)]
    pub summary: String,
    /// Subjects, cleaned.
    #[serde(default)]
    pub topics: Vec<String>,
    /// Questions it can answer.
    #[serde(default)]
    pub questions: Vec<String>,
    /// Sections in order.
    pub sections: Vec<SectionDigest>,
    /// Labelled objects in order.
    pub objects: Vec<ObjectDigest>,
    /// Model that wrote it.
    #[serde(default)]
    pub model: Option<String>,
    /// About how many tokens reading the whole paper takes; 0: not known (an older digest).
    #[serde(default)]
    pub tokens: u32,
    /// When, ms since the Unix epoch.
    pub made_ms: i64,
}

/// What there is for a paper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DigestInfo {
    /// Paper id.
    pub paper: String,
    /// How much; missing when there is none.
    #[serde(default)]
    pub level: Option<Level>,
    /// Finished.
    pub complete: bool,
    /// Understood: every section was read and it belongs to the file as it is now.
    pub ready: bool,
    /// Why it cannot be understood (`no_text`), when that was tried.
    #[serde(default)]
    pub problem: Option<String>,
    /// Summary.
    pub summary: String,
    /// Subjects.
    pub topics: Vec<String>,
    /// What the document is.
    pub kind: String,
    /// Number of sections.
    pub sections: u32,
    /// Model.
    #[serde(default)]
    pub model: Option<String>,
    /// When.
    pub made_ms: i64,
}

/// Input naming a paper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DigestRequest {
    /// Paper id.
    pub paper: PaperId,
    /// Make it again.
    #[serde(default)]
    pub force: bool,
}

/// Input naming papers (all of the library when missing).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "DigestPapers")]
pub struct Papers {
    /// Paper ids.
    #[serde(default)]
    pub papers: Option<Vec<PaperId>>,
}

/// Input of `knowledge.digest_library`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DigestLibrary {
    /// Written summaries too (needs a model).
    #[serde(default)]
    pub full: bool,
    /// Written summaries of these papers, next in the row (also while it works).
    #[serde(default)]
    pub papers: Option<Vec<PaperId>>,
    /// Make those of `papers` anew.
    #[serde(default)]
    pub force: bool,
    /// Nobody asked: it does nothing after the person has stopped it, and waits when the battery is low.
    #[serde(default)]
    pub auto: bool,
}

/// State of making digests.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DigestStatus {
    /// Working.
    pub running: bool,
    /// Written summaries are being made.
    pub full: bool,
    /// Papers done.
    pub done: u32,
    /// Papers.
    pub total: u32,
    /// Id of the paper at work (the first one of `at_work`).
    #[serde(default)]
    pub paper: Option<String>,
    /// Every paper at work: one with a model on this computer, many at the same time with a server.
    #[serde(default)]
    pub at_work: Vec<AtWork>,
    /// Papers waiting because they were asked for.
    #[serde(default)]
    pub next: Vec<String>,
    /// Title of the paper at work.
    #[serde(default)]
    pub current: Option<String>,
    /// Section at work (`12 / 30`); with several papers, of all their sections.
    #[serde(default)]
    pub step: Option<String>,
    /// Why it waits.
    #[serde(default)]
    pub waiting: Option<Waiting>,
    /// Papers that wait for the person's yes, because a service would read many of them.
    #[serde(default)]
    pub cost: Option<ReadingCost>,
    /// The person stopped it.
    #[serde(default)]
    pub stopped: bool,
    /// Why it ended early (an error kind, or a text).
    #[serde(default)]
    pub error: Option<String>,
}

/// A paper whose digest is being made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "DigestAtWork")]
pub struct AtWork {
    /// Its id.
    pub paper: String,
    /// Its title.
    pub title: String,
    /// The section it is at, from 1; 0 before it is known.
    pub section: u32,
    /// Its sections.
    pub sections: u32,
}

/// What reading papers by itself will take at a service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadingCost {
    /// Papers.
    pub papers: u32,
    /// About how many tokens, read and written.
    pub tokens: u64,
    /// The links between papers are part of it.
    pub links: bool,
    /// The person said "later".
    pub later: bool,
}

/// Input of `knowledge.digest_answer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DigestAnswer {
    /// Read them; otherwise later.
    pub start: bool,
}

/// Input of `knowledge.may_read`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MayRead {
    /// The papers the questions are about.
    pub papers: Vec<PaperId>,
    /// About how many tokens a service would read and write.
    pub tokens: u64,
}

/// Why making digests waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "DigestWaiting")]
pub enum Waiting {
    /// The computer runs on its battery, and less than half of it is left.
    Battery,
}

/// Ask for progress as events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "FindStream")]
pub struct Stream {
    /// Id carried by every event.
    pub id: String,
}

/// Input of `knowledge.find`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FindRequest {
    /// A question, or a description of what is looked for.
    pub question: String,
    /// Only in these papers.
    #[serde(default)]
    pub papers: Option<Vec<PaperId>>,
    /// Send progress.
    #[serde(default)]
    pub stream: Option<Stream>,
}

/// A paper in which it may be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "RelatedPaper")]
pub struct Related {
    /// Paper id.
    pub paper: String,
    /// Why, in a few words (from the model).
    #[serde(default)]
    pub why: Option<String>,
    /// Score by words.
    pub score: f32,
    /// What an abbreviation of the question stands for in it ("CFD: contract for difference"),
    /// when it has another meaning in another paper found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meaning: Option<String>,
}

/// A place where it may be.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Place {
    /// Paper id.
    pub paper: String,
    /// 1-based page.
    pub page: u32,
    /// Top on its page (points).
    pub y: f32,
    /// Kind.
    pub kind: Kind,
    /// Label as printed.
    #[serde(default)]
    pub label: Option<String>,
    /// Id in the Document engine.
    #[serde(default)]
    pub object: Option<String>,
    /// Area of the object on its page in points (left, top, right, bottom).
    #[serde(default)]
    pub rect: Option<[f32; 4]>,
    /// Words of the paper.
    pub quote: String,
    /// Which words met here.
    pub terms: Vec<String>,
    /// Section it is in.
    #[serde(default)]
    pub section: Option<String>,
    /// Score by words.
    pub score: f32,
    /// Chosen as nearest.
    #[serde(default)]
    pub nearest: bool,
}

/// Hits in a paper that is not among the related ones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OtherHits {
    /// Paper id.
    pub paper: String,
    /// Hits.
    pub hits: u32,
}

/// Which digests a search could use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DigestCount {
    /// With written summaries.
    pub full: u32,
    /// Basic.
    pub basic: u32,
    /// Papers asked.
    pub total: u32,
}

/// Output of `knowledge.find`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FindResult {
    /// The question.
    pub question: String,
    /// What is looked for.
    pub looking_for: Kind,
    /// Words searched.
    pub terms: Vec<String>,
    /// Papers it can be in, best first.
    pub related: Vec<Related>,
    /// Places, nearest first.
    pub places: Vec<Place>,
    /// Hits elsewhere.
    pub others: Vec<OtherHits>,
    /// A model helped.
    pub used_model: bool,
    /// Which.
    #[serde(default)]
    pub model: Option<String>,
    /// Digests used.
    pub digests: DigestCount,
    /// Time taken.
    pub total_ms: u64,
}
