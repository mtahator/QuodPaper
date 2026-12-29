//! E5, E6, E8: the registry from the packs and the profiles, and the edges (design §16.4, §16.5,
//! §16.7).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ep_bus::{CommandError, Cx};
use ep_connections_contract::profile::Profile;
use ep_connections_contract::work::{LibraryMap, MapQuery};
use ep_connections_contract::{Edge, ExplanationDropped, MethodUse, PaperId, events};
use ep_connections_core::profile;
use ep_connections_core::registry::Registry;
use ep_connections_core::{explain, fuse, map};
use serde_json::json;

use crate::kept::heavy;
use crate::{Connections, store_failed};

/// Memo kind of the fusion rules the kept edges were made by.
const FUSED: &str = "fuse";

/// Whether an answer kept from before says that a link does not hold, and the link does not know:
/// asked before such an answer counted. It is then asked again.
fn unheard(kept: &Edge, now: &Edge) -> bool {
    let no = kept.explanation_dropped == Some(ExplanationDropped::NotRelated)
        || kept.explanation.as_deref().is_some_and(explain::denies);
    no && now.refused.is_empty() && fuse::judged(now).is_some()
}

impl Connections {
    /// The registry of the installed packs (kept until a pack or the project changes).
    pub(crate) async fn registry(&self, cx: &Cx) -> Result<Arc<Registry>, CommandError> {
        let _ = self.tables(cx).await?;
        if let Some(r) = self.registry.lock().as_ref() {
            return Ok(Arc::clone(r));
        }
        let mut r = Registry::new();
        for p in self.packs.packs().map_err(store_failed)? {
            let pages = self.packs.pages(&p.id).map_err(store_failed)?;
            r.add_pack(&p.id, &pages);
            for l in self.packs.links(&p.id).map_err(store_failed)? {
                let (Some(rel), Some(sentence), Some(from)) = (
                    l.relation,
                    l.sentence.as_deref(),
                    pages.get(l.from as usize),
                ) else {
                    continue;
                };
                r.add_pack_relation(&from.title, &l.to, rel, sentence);
            }
        }
        r.add_seed();
        let r = Arc::new(r);
        *self.registry.lock() = Some(Arc::clone(&r));
        Ok(r)
    }

    /// The registry with the library's papers in it, and their profiles with mentions made
    /// again with every name now known.
    pub(crate) async fn library_registry(
        &self,
        cx: &Cx,
    ) -> Result<(Registry, Vec<Profile>), CommandError> {
        let t = self.tables(cx).await?;
        let packs = self.registry(cx).await?;
        heavy(move || {
            let mut reg = (*packs).clone();
            let mut profiles = t.profiles().map_err(store_failed)?;
            // Names the papers learn first, so every paper's mentions see them.
            for p in &profiles {
                for m in &p.mentions {
                    reg.add_mention(p.paper, m);
                }
            }
            for p in &profiles {
                reg.learn_from(p);
            }
            let known = reg.known();
            for p in &mut profiles {
                profile::relearn(p, &known);
                for m in &p.mentions {
                    reg.add_mention(p.paper, m);
                }
            }
            Ok((reg, profiles))
        })
        .await
    }

    /// Edges made by older rules are made again, once, before they are read (design §19.4):
    /// the profiles are kept, so nothing is read or embedded again.
    pub(crate) async fn fresh_edges(&self, cx: &Cx) -> Result<(), CommandError> {
        let t = self.tables(cx).await?;
        let now = fuse::FUSE_VERSION.to_string();
        if t.memo(FUSED, "version").map_err(store_failed)?.as_deref() == Some(now.as_str()) {
            return Ok(());
        }
        let _one = self.work.lock().await;
        // Nothing to make them from: the kept edges stay as they are.
        if t.profiles().map_err(store_failed)?.is_empty() {
            return t.put_memo(FUSED, "version", &now).map_err(store_failed);
        }
        self.relink(cx).await.map(|_| ())
    }

    /// The map of the papers asked for, or of every profiled paper, made anew.
    pub(crate) async fn make_map(&self, cx: &Cx, i: &MapQuery) -> Result<LibraryMap, CommandError> {
        let t = self.tables(cx).await?;
        let (reg, mut profiles) = self.library_registry(cx).await?;
        let mut edges = t.edges().map_err(store_failed)?;
        let there = self.in_library(cx).await?;
        profiles.retain(|p| there.contains(&p.paper));
        edges.retain(|e| there.contains(&e.a) && there.contains(&e.b));
        let (chosen, missing) = match &i.papers {
            None => (profiles.clone(), Vec::new()),
            Some(ids) => {
                let by: BTreeMap<PaperId, &Profile> =
                    profiles.iter().map(|p| (p.paper, p)).collect();
                let mut seen = BTreeSet::new();
                let mut chosen = Vec::new();
                let mut missing = Vec::new();
                for id in ids.iter().filter(|id| seen.insert(**id)) {
                    match by.get(id) {
                        Some(p) => chosen.push((*p).clone()),
                        None if there.contains(id) => missing.push(*id),
                        // Removed: neither on the map nor "not prepared".
                        None => {}
                    }
                }
                (chosen, missing)
            }
        };
        heavy(move || {
            let mut m = map::library_map(&chosen, &profiles, &reg, &edges);
            m.not_profiled = missing;
            Ok(m)
        })
        .await
    }

    /// Make every edge, node and method use again (design §16.7). Explanations of edges whose
    /// evidence did not change are kept.
    pub(crate) async fn relink(&self, cx: &Cx) -> Result<usize, CommandError> {
        let t = self.tables(cx).await?;
        let (reg, profiles) = self.library_registry(cx).await?;
        let refused = crate::model::refusals(t.as_ref())?;
        let (reg, profiles, mut edges) = heavy(move || {
            let edges = fuse::edges_but(&profiles, &reg, &refused);
            Ok((reg, profiles, edges))
        })
        .await?;
        let old: BTreeMap<String, Edge> = t
            .edges()
            .map_err(store_failed)?
            .into_iter()
            .map(|e| (e.id.clone(), e))
            .collect();
        for e in &mut edges {
            if let Some(o) = old.get(&e.id)
                && o.evidence == e.evidence
                && o.kind == e.kind
                && !unheard(o, e)
            {
                e.explanation.clone_from(&o.explanation);
                e.explanation_dropped = o.explanation_dropped;
            }
        }
        // Nodes the papers use, and the nodes they are related to.
        let mut kept_nodes: BTreeSet<usize> = BTreeSet::new();
        let mut uses: Vec<(PaperId, MethodUse)> = Vec::new();
        for p in &profiles {
            for u in reg.uses(p) {
                uses.push((p.paper, u));
            }
            for m in &p.mentions {
                if let Some(i) = reg.find(&m.name) {
                    kept_nodes.insert(i);
                    for r in &reg.node(i).relations {
                        kept_nodes.insert(r.other);
                    }
                }
            }
        }
        let mut nodes: Vec<_> = kept_nodes
            .iter()
            .map(|&i| {
                let n = reg.method_node(i);
                (n.id.clone(), n)
            })
            .collect::<BTreeMap<_, _>>()
            .into_values()
            .collect();
        // A relation names only a node that is kept (one step from what the papers use).
        let ids: BTreeSet<String> = nodes.iter().map(|n| n.id.clone()).collect();
        for n in &mut nodes {
            n.relations.retain(|r| ids.contains(&r.node));
        }
        t.replace_methods(&nodes, &uses).map_err(store_failed)?;
        // The same links again change nothing: a kept map stays.
        if edges.len() != old.len() || edges.iter().any(|e| old.get(&e.id) != Some(e)) {
            self.changing(t.as_ref(), || t.replace_edges(&edges))?;
        }
        t.put_memo(FUSED, "version", &fuse::FUSE_VERSION.to_string())
            .map_err(store_failed)?;
        self.publish(
            cx,
            events::CHANGED,
            json!({ "edges": edges.len(), "papers": profiles.len() }),
        );
        Ok(edges.len())
    }
}
