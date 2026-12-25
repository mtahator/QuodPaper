//! In-memory fakes of the ports, for tests and for a host without storage.

use std::collections::BTreeMap;

use ep_connections_contract::profile::Profile;
use ep_connections_contract::{Edge, MethodNode, MethodUse, PackInfo, PaperId};
use parking_lot::Mutex;

use crate::ports::{PackShelf, PortResult, Tables};

#[derive(Default)]
struct Data {
    edges: BTreeMap<String, Edge>,
    nodes: BTreeMap<String, MethodNode>,
    uses: BTreeMap<PaperId, Vec<MethodUse>>,
    profiles: BTreeMap<PaperId, (u32, i64)>,
    profile_json: BTreeMap<PaperId, Profile>,
    memos: BTreeMap<(String, String), String>,
}

/// The engine's tables in memory.
#[derive(Default)]
pub struct MemoryTables(Mutex<Data>);

impl Tables for MemoryTables {
    fn edges(&self) -> PortResult<Vec<Edge>> {
        Ok(self.0.lock().edges.values().cloned().collect())
    }

    fn edges_of(&self, paper: PaperId) -> PortResult<Vec<Edge>> {
        Ok(self
            .0
            .lock()
            .edges
            .values()
            .filter(|e| e.a == paper || e.b == paper)
            .cloned()
            .collect())
    }

    fn edge(&self, id: &str) -> PortResult<Option<Edge>> {
        Ok(self.0.lock().edges.get(id).cloned())
    }

    fn put_edge(&self, edge: &Edge) -> PortResult<()> {
        self.0.lock().edges.insert(edge.id.clone(), edge.clone());
        Ok(())
    }

    fn node(&self, id: &str) -> PortResult<Option<MethodNode>> {
        Ok(self.0.lock().nodes.get(id).cloned())
    }

    fn put_node(&self, node: &MethodNode) -> PortResult<()> {
        self.0.lock().nodes.insert(node.id.clone(), node.clone());
        Ok(())
    }

    fn node_count(&self) -> PortResult<usize> {
        Ok(self.0.lock().nodes.len())
    }

    fn method_uses(&self, paper: PaperId) -> PortResult<Vec<MethodUse>> {
        let mut uses = self.0.lock().uses.get(&paper).cloned().unwrap_or_default();
        uses.sort_by(|x, y| (x.page, &x.name_here, &x.node).cmp(&(y.page, &y.name_here, &y.node)));
        Ok(uses)
    }

    fn put_method_use(&self, paper: PaperId, method_use: &MethodUse) -> PortResult<()> {
        let mut d = self.0.lock();
        let uses = d.uses.entry(paper).or_default();
        uses.retain(|u| {
            (u.page, &u.name_here, &u.node)
                != (method_use.page, &method_use.name_here, &method_use.node)
        });
        uses.push(method_use.clone());
        Ok(())
    }

    fn profiled(&self) -> PortResult<Vec<PaperId>> {
        Ok(self.0.lock().profiles.keys().copied().collect())
    }

    fn put_profile(&self, paper: PaperId, version: u32, made_ms: i64) -> PortResult<()> {
        self.0.lock().profiles.insert(paper, (version, made_ms));
        Ok(())
    }

    fn profile_data(&self, paper: PaperId) -> PortResult<Option<Profile>> {
        Ok(self.0.lock().profile_json.get(&paper).cloned())
    }

    fn profile_made(&self, paper: PaperId) -> PortResult<Option<(u32, i64)>> {
        Ok(self.0.lock().profiles.get(&paper).copied())
    }

    fn put_profile_data(&self, profile: &Profile) -> PortResult<()> {
        let mut d = self.0.lock();
        d.profiles
            .insert(profile.paper, (profile.version, profile.made_ms));
        d.profile_json.insert(profile.paper, profile.clone());
        Ok(())
    }

    fn profiles(&self) -> PortResult<Vec<Profile>> {
        Ok(self.0.lock().profile_json.values().cloned().collect())
    }

    fn replace_edges(&self, edges: &[Edge]) -> PortResult<()> {
        let mut d = self.0.lock();
        d.edges = edges.iter().map(|e| (e.id.clone(), e.clone())).collect();
        Ok(())
    }

    fn replace_methods(
        &self,
        nodes: &[MethodNode],
        uses: &[(PaperId, MethodUse)],
    ) -> PortResult<()> {
        let mut d = self.0.lock();
        d.nodes = nodes.iter().map(|n| (n.id.clone(), n.clone())).collect();
        d.uses.clear();
        for (p, u) in uses {
            let v = d.uses.entry(*p).or_default();
            v.retain(|x| (x.page, &x.name_here, &x.node) != (u.page, &u.name_here, &u.node));
            v.push(u.clone());
        }
        Ok(())
    }

    fn memo(&self, kind: &str, key: &str) -> PortResult<Option<String>> {
        Ok(self
            .0
            .lock()
            .memos
            .get(&(kind.to_owned(), key.to_owned()))
            .cloned())
    }

    fn put_memo(&self, kind: &str, key: &str, value: &str) -> PortResult<()> {
        self.0
            .lock()
            .memos
            .insert((kind.to_owned(), key.to_owned()), value.to_owned());
        Ok(())
    }
}

/// A shelf with the packs it was given.
#[derive(Default)]
pub struct FixedPacks(pub Vec<PackInfo>);

impl PackShelf for FixedPacks {
    fn packs(&self) -> PortResult<Vec<PackInfo>> {
        let mut packs = self.0.clone();
        packs.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(packs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conformance;

    #[test]
    fn memory_tables_keep_the_tables_promises() {
        assert_eq!(conformance::tables(&MemoryTables::default()), Ok(()));
        assert_eq!(conformance::replacing(&MemoryTables::default()), Ok(()));
    }

    #[test]
    fn fixed_packs_keep_the_shelf_promises() {
        let shelf = FixedPacks(conformance::sample_packs());
        assert_eq!(
            conformance::shelf(&shelf, &conformance::sample_packs()),
            Ok(())
        );
        assert_eq!(conformance::shelf(&FixedPacks::default(), &[]), Ok(()));
    }
}
