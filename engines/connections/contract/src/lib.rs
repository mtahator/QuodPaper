//! Contract of the Connections engine — typed, explained links between papers.
//!
//! See `engines/connections/CONTRACT.md` and `docs/design/connections-2026-12-16.md`.
#![deny(missing_docs)]

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use ep_types::PaperId;

pub mod pack;

/// Contract version; experimental until a second host uses it (Draft 2.2 §8.3).
pub const VERSION: &str = "0.2.0";

/// Command names.
pub mod commands {
    /// How far the engine is: papers profiled, edges, method nodes, packs.
    pub const STATUS: &str = "connections.status";
    /// Papers and the edges between them.
    pub const GRAPH: &str = "connections.graph";
    /// The strongest edges of one paper.
    pub const RELATED: &str = "connections.related";
    /// One edge with its evidence.
    pub const EDGE: &str = "connections.edge";
    /// The methods a paper uses or names.
    pub const METHODS: &str = "connections.methods";
    /// One method node: its names, relations and papers.
    pub const METHOD: &str = "connections.method";
    /// The installed knowledge packs.
    pub const PACKS: &str = "connections.packs";
}

/// Error kinds.
pub mod errors {
    /// No edge or node with that id.
    pub const NOT_FOUND: &str = "not_found";
    /// An input out of its range (a limit of 0, a confidence outside 0–1).
    pub const BAD_INPUT: &str = "bad_input";
    /// The engine's tables or the pack folder could not be read or written.
    pub const STORE: &str = "store";
}

/// The type of a connection (design §10.3), strongest kinds first.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    /// The signatures match, or match after a named reduction.
    SameEquation,
    /// One method node (or equivalent nodes), with different names in the two papers.
    SameMethodOtherNames,
    /// One method node, the same name.
    SameMethod,
    /// One paper's method is a special case or a generalisation of the other's.
    SpecialCase,
    /// One paper's method solves the other paper's problem.
    MethodAppliedToProblem,
    /// The problem fields of the cards match.
    SameProblem,
    /// The cards are close, the fields of use differ, and no stronger type applies.
    CrossFieldAnalogy,
    /// The same dataset, software, benchmark or reference genome.
    SharedData,
    /// The same source behind a method, or one paper cites the other.
    SharedSource,
    /// Only meaning or words.
    Related,
}

/// A candidate finder (design §10.1).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    /// The same or a close equation signature.
    Equation,
    /// The same method node.
    Method,
    /// Close paragraphs of the same role.
    Meaning,
    /// Close field-neutral method cards.
    Abstract,
    /// Shared rare terms and symbols.
    Words,
    /// The same physical quantities and dimensions.
    Quantities,
    /// The same data and tools.
    Data,
    /// The same sources, or a citation.
    Sources,
}

/// How one method node stands to another (design §7).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    /// The same method under another name.
    Equivalent,
    /// A special case of the other.
    SpecialCaseOf,
    /// A generalisation of the other.
    GeneralisationOf,
    /// A close method that differs in a named way.
    VariantOf,
    /// Only the meaning is close.
    SameFamily,
}

/// Which side of an edge a piece of evidence is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// Paper `a`.
    A,
    /// Paper `b`.
    B,
    /// The method node both papers meet at.
    Node,
}

/// Where a quote comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceSource {
    /// A paper of the library.
    Paper,
    /// A knowledge pack page.
    Pack,
    /// A source read for a method (a shadow paper).
    Source,
}

/// One quote behind an edge.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Evidence {
    /// Which side it stands for.
    pub side: Side,
    /// Where the quote comes from.
    pub source: EvidenceSource,
    /// The paper it is in, when it is in one.
    #[serde(default)]
    pub paper: Option<PaperId>,
    /// The page (1-based), when it is in a paper.
    #[serde(default)]
    pub page: Option<u32>,
    /// The words, as they are in the text.
    pub quote: String,
}

/// The score one channel gave an edge.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ChannelScore {
    /// The channel.
    pub channel: Channel,
    /// Its calibrated score, 0–1.
    pub score: f64,
}

/// A typed connection between two papers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Edge {
    /// Stable id of the edge.
    pub id: String,
    /// One paper.
    pub a: PaperId,
    /// The other paper.
    pub b: PaperId,
    /// The type.
    pub kind: EdgeKind,
    /// 0–1.
    pub confidence: f64,
    /// What each channel found.
    #[serde(default)]
    pub channels: Vec<ChannelScore>,
    /// The one sentence shown on hover, when it passed its check.
    #[serde(default)]
    pub explanation: Option<String>,
    /// The quotes on both sides.
    #[serde(default)]
    pub evidence: Vec<Evidence>,
}

/// `connections.status` input.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct StatusQuery {
    /// Only these papers (all when missing).
    #[serde(default)]
    pub papers: Option<Vec<PaperId>>,
}

/// How far the engine is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Status {
    /// Papers with a profile.
    pub profiled: usize,
    /// Edges (touching the papers asked about).
    pub edges: usize,
    /// Method nodes in the registry.
    pub nodes: usize,
    /// Installed knowledge packs.
    pub packs: usize,
}

/// `connections.graph` input.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct GraphQuery {
    /// Only edges between these papers (all when missing).
    #[serde(default)]
    pub papers: Option<Vec<PaperId>>,
    /// Only these types (all when missing).
    #[serde(default)]
    pub kinds: Option<Vec<EdgeKind>>,
    /// Leave out edges below this confidence (0–1).
    #[serde(default)]
    pub min_confidence: Option<f64>,
}

/// Papers and the edges between them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Graph {
    /// Every paper with an edge kept, in id order.
    pub papers: Vec<PaperId>,
    /// The edges, strongest first.
    pub edges: Vec<Edge>,
}

/// `connections.related` input.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RelatedQuery {
    /// The paper.
    pub paper: PaperId,
    /// At most this many edges (10 by default, at most 100).
    #[serde(default)]
    pub limit: Option<usize>,
}

/// `connections.edge` input.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct EdgeQuery {
    /// The edge id.
    pub id: String,
}

/// `connections.methods` input.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct MethodsQuery {
    /// The paper.
    pub paper: PaperId,
}

/// A method a paper uses or names.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MethodUse {
    /// The method node.
    pub node: String,
    /// What this paper calls it.
    pub name_here: String,
    /// The page where it is named (1-based).
    pub page: u32,
    /// The words that name it.
    pub quote: String,
}

/// `connections.method` input.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct MethodQuery {
    /// The node id.
    pub node: String,
}

/// One name of a method.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NodeName {
    /// The name.
    pub name: String,
    /// The field it is used in.
    #[serde(default)]
    pub field: Option<String>,
    /// Where the name was seen (a paper, a pack page, a source).
    #[serde(default)]
    pub seen_in: Option<String>,
}

/// A relation of one node to another.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NodeRelation {
    /// How this node stands to `node`.
    pub relation: Relation,
    /// The other node.
    pub node: String,
}

/// One method in the registry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MethodNode {
    /// Stable id.
    pub id: String,
    /// The canonical name.
    pub name: String,
    /// All its names.
    #[serde(default)]
    pub names: Vec<NodeName>,
    /// Its relations to other nodes.
    #[serde(default)]
    pub relations: Vec<NodeRelation>,
    /// Papers that use it.
    #[serde(default)]
    pub papers: Vec<PaperId>,
}

/// An installed knowledge pack (design §9).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PackInfo {
    /// Pack id, as in its manifest.
    pub id: String,
    /// Name shown.
    pub name: String,
    /// Version.
    pub version: String,
    /// Pages.
    pub pages: u64,
    /// Paragraphs.
    pub paragraphs: u64,
    /// Size on disk.
    pub bytes: u64,
}
