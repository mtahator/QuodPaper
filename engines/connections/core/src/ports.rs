//! Ports: what the engine needs from outside, as traits the adapters implement.

use ep_connections_contract::pack::{PackLink, PackPage, PackParagraph};
use ep_connections_contract::profile::Profile;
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

    /// A paper's whole profile (design §16.2), when kept.
    ///
    /// # Errors
    /// The store cannot be read.
    fn profile_data(&self, paper: PaperId) -> PortResult<Option<Profile>>;

    /// The version of a paper's profile and when it was made, without reading the whole of it.
    ///
    /// # Errors
    /// The store cannot be read.
    fn profile_made(&self, paper: PaperId) -> PortResult<Option<(u32, i64)>> {
        Ok(self.profile_data(paper)?.map(|p| (p.version, p.made_ms)))
    }

    /// Keep a paper's whole profile (and its row in `profiled`).
    ///
    /// # Errors
    /// The store cannot be written.
    fn put_profile_data(&self, profile: &Profile) -> PortResult<()>;

    /// Every kept profile, in paper order.
    ///
    /// # Errors
    /// The store cannot be read.
    fn profiles(&self) -> PortResult<Vec<Profile>>;

    /// Replace every edge (and its evidence) with these, in one step.
    ///
    /// # Errors
    /// The store cannot be written.
    fn replace_edges(&self, edges: &[Edge]) -> PortResult<()>;

    /// Replace every method node and every method use, in one step.
    ///
    /// # Errors
    /// The store cannot be written.
    fn replace_methods(
        &self,
        nodes: &[MethodNode],
        uses: &[(PaperId, MethodUse)],
    ) -> PortResult<()>;

    /// A kept value of a kind (`card`, `explanation`, `source`), by its key.
    ///
    /// # Errors
    /// The store cannot be read.
    fn memo(&self, kind: &str, key: &str) -> PortResult<Option<String>>;

    /// Keep a value of a kind by its key (replacing one kept before).
    ///
    /// # Errors
    /// The store cannot be written.
    fn put_memo(&self, kind: &str, key: &str, value: &str) -> PortResult<()>;
}

/// The installed knowledge packs (design §9), read only.
pub trait PackShelf: Send + Sync {
    /// Every installed pack, in id order. A pack whose manifest cannot be read is left out.
    ///
    /// # Errors
    /// The shelf itself cannot be read.
    fn packs(&self) -> PortResult<Vec<PackInfo>>;

    /// A pack's pages, in pack order (empty when the shelf only lists packs).
    ///
    /// # Errors
    /// The pack cannot be opened.
    fn pages(&self, _id: &str) -> PortResult<Vec<PackPage>> {
        Ok(Vec::new())
    }

    /// A pack's links.
    ///
    /// # Errors
    /// The pack cannot be opened.
    fn links(&self, _id: &str) -> PortResult<Vec<PackLink>> {
        Ok(Vec::new())
    }

    /// The embedding model of a pack's vectors.
    ///
    /// # Errors
    /// The pack cannot be opened.
    fn embedder(&self, _id: &str) -> PortResult<Option<String>> {
        Ok(None)
    }

    /// The `k` paragraphs nearest to a unit vector, nearest first: (paragraph index, cosine).
    ///
    /// # Errors
    /// The pack cannot be opened, or the vector has the wrong size.
    fn nearest(&self, _id: &str, _query: &[f32], _k: usize) -> PortResult<Vec<(u32, f32)>> {
        Ok(Vec::new())
    }

    /// [`Self::nearest`] for several vectors, in their order: the same places and scores.
    ///
    /// # Errors
    /// The pack cannot be opened, or a vector has the wrong size.
    fn nearest_all(
        &self,
        id: &str,
        queries: &[&[f32]],
        k: usize,
    ) -> PortResult<Vec<Vec<(u32, f32)>>> {
        queries.iter().map(|q| self.nearest(id, q, k)).collect()
    }

    /// What the pack holds, as a short text that is another one when any byte of it is another:
    /// a pack can be replaced by one of the same version (empty when the shelf only lists packs).
    ///
    /// # Errors
    /// The pack cannot be opened.
    fn content(&self, _id: &str) -> PortResult<String> {
        Ok(String::new())
    }

    /// One paragraph of a pack.
    ///
    /// # Errors
    /// The pack cannot be opened.
    fn paragraph(&self, _id: &str, _n: u32) -> PortResult<Option<PackParagraph>> {
        Ok(None)
    }

    /// Copy a built pack from a folder onto the shelf, after checking it (design §16.5).
    ///
    /// # Errors
    /// The folder is no pack, a hash does not match, or the copy failed.
    fn install(&self, _folder: &str) -> PortResult<PackInfo> {
        Err(PortError("this shelf cannot install packs".into()))
    }

    /// Take a pack off the shelf.
    ///
    /// # Errors
    /// No such pack, or it could not be removed.
    fn remove(&self, _id: &str) -> PortResult<()> {
        Err(PortError("this shelf cannot remove packs".into()))
    }
}
