//! Ports: what the engine needs from outside, as traits the adapters implement.

use ep_connections_contract::{Edge, MethodNode, MethodUse, PackInfo, PaperId};

/// A port failed (the store could not be read or written, a pack folder could not be read).
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct PortError(pub String);

/// Result of a port call.
pub type PortResult<T> = Result<T, PortError>;

/// The engine's tables (design §11.2). Writes replace what has the same id.
pub trait Tables: Send + Sync {
    /// Every edge.
    ///
    /// # Errors
    /// The tables cannot be read.
    fn edges(&self) -> PortResult<Vec<Edge>>;
    /// The edges that touch `paper`.
    ///
    /// # Errors
    /// The tables cannot be read.
    fn edges_of(&self, paper: PaperId) -> PortResult<Vec<Edge>>;
    /// One edge, with its evidence.
    ///
    /// # Errors
    /// The tables cannot be read.
    fn edge(&self, id: &str) -> PortResult<Option<Edge>>;
    /// Keep an edge and its evidence (replacing the edge with the same id).
    ///
    /// # Errors
    /// The tables cannot be written.
    fn put_edge(&self, edge: &Edge) -> PortResult<()>;
    /// One method node.
    ///
    /// # Errors
    /// The tables cannot be read.
    fn node(&self, id: &str) -> PortResult<Option<MethodNode>>;
    /// Keep a method node with its names and relations (replacing the node with the same id).
    ///
    /// # Errors
    /// The tables cannot be written.
    fn put_node(&self, node: &MethodNode) -> PortResult<()>;
    /// How many method nodes there are.
    ///
    /// # Errors
    /// The tables cannot be read.
    fn node_count(&self) -> PortResult<usize>;
    /// The methods a paper uses, in page order.
    ///
    /// # Errors
    /// The tables cannot be read.
    fn method_uses(&self, paper: PaperId) -> PortResult<Vec<MethodUse>>;
    /// Keep a method use of a paper (the same node, page and name is kept once).
    ///
    /// # Errors
    /// The tables cannot be written.
    fn put_method_use(&self, paper: PaperId, method_use: &MethodUse) -> PortResult<()>;
    /// Papers with a profile, in id order.
    ///
    /// # Errors
    /// The tables cannot be read.
    fn profiled(&self) -> PortResult<Vec<PaperId>>;
    /// Record that a paper was profiled (with the profile version and when).
    ///
    /// # Errors
    /// The tables cannot be written.
    fn put_profile(&self, paper: PaperId, version: u32, made_ms: i64) -> PortResult<()>;
}

/// The installed knowledge packs (design §9), read only.
pub trait PackShelf: Send + Sync {
    /// Every installed pack, in id order. A pack whose manifest cannot be read is left out.
    ///
    /// # Errors
    /// The shelf itself cannot be read.
    fn packs(&self) -> PortResult<Vec<PackInfo>>;
}
