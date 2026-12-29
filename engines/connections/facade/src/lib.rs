//! The Connections engine on the bus (`engines/connections/CONTRACT.md`, design §16): profiles
//! (E3), cards (E4), the registry (E5), packs (E6), sources (E7), edges (E8) and explanations
//! (E9), over the engine's tables and the pack shelf.

mod ahead;
mod discover;
mod ear;
mod enhance;
mod gate;
mod gather;
mod kept;
mod link;
mod model;
mod near;
mod prepare;
mod sources;
mod topic;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use ep_bus::{Bus, CommandError, Cx, Permission, RegisterError, Spec, Stability};
pub use ep_connections_contract as contract;
use ep_connections_contract::profile::{ProfileInfo, ProfileLibrary, ProfileRequest};
use ep_connections_contract::work::{
    CardRequest, DiscoverLinksQuery, DiscoverMore, DiscoverRequest, ExplainRequest, MapQuery,
    PackInstall, PackNearQuery, PackRemove, SourcesQuery, TraceRequest,
};
use ep_connections_contract::{
    Edge, EdgeQuery, GraphQuery, MethodNode, MethodQuery, MethodsQuery, PaperId, RelatedQuery,
    Status, StatusQuery, commands as cmd, errors,
};
use ep_connections_core::graph::{self, BadInput};
use ep_connections_core::ports::{PackShelf, PortError, Tables};
use ep_connections_core::registry::Registry;
use ep_inference_client::Model;
use ep_workspace_contract::{Paper, ProjectInfo};
use parking_lot::Mutex;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// Papers asked of the workspace at once (its most).
const PAGE: usize = 10_000;

/// The folder of the engine's tables inside a project folder.
pub const FOLDER: &str = "connections";

/// Where the tables come from.
enum TablesFrom {
    /// Given (tests, a host with one store).
    Fixed(Arc<dyn Tables>),
    /// The open project's `connections/` folder, opened when needed.
    Project(Mutex<Option<(PathBuf, Arc<dyn Tables>)>>),
}

/// The engine: its tables, the installed packs and the last registry.
pub struct Connections {
    tables: TablesFrom,
    packs: Arc<dyn PackShelf>,
    /// The bus, and the language models on it.
    model: Model,
    registry: Mutex<Option<Arc<Registry>>>,
    /// The maps made last.
    maps: Arc<Mutex<kept::KeptMaps>>,
    /// Maps are made by one task at a time.
    mapping: tokio::sync::Mutex<()>,
    maps_made: std::sync::atomic::AtomicUsize,
    /// Packs are searched by one task at a time.
    nearing: tokio::sync::Mutex<()>,
    packs_searched: std::sync::atomic::AtomicUsize,
    /// Changes are counted one at a time.
    counting: Mutex<()>,
    /// The links are made, or one of them changed, by one task at a time.
    work: tokio::sync::Mutex<()>,
    /// Links are explained ahead by one task at a time.
    explaining: tokio::sync::Mutex<()>,
    /// Groups of a map are named by one task at a time.
    naming: tokio::sync::Mutex<()>,
    /// Each paper is profiled by one task at a time.
    profiling: Mutex<BTreeMap<PaperId, Arc<tokio::sync::Mutex<()>>>>,
    /// What this computer does itself while many papers are profiled.
    pub(crate) turns: Turns,
    /// Who walks from which paper (Discover).
    pub(crate) walks: ahead::Walks,
    /// How far correcting equations by itself is.
    pub(crate) enhancing: Mutex<ep_connections_contract::work::Enhancing>,
}

/// Turns of the work done on this computer (design §21).
pub(crate) struct Turns {
    /// Papers whose questions are answered on this computer.
    pub(crate) here: tokio::sync::Semaphore,
    /// Papers whose text is read.
    pub(crate) reading: tokio::sync::Semaphore,
    /// Papers whose vectors are made.
    pub(crate) vectors: tokio::sync::Semaphore,
}

impl Default for Turns {
    fn default() -> Self {
        Self {
            here: tokio::sync::Semaphore::new(1),
            reading: tokio::sync::Semaphore::new(2),
            vectors: tokio::sync::Semaphore::new(1),
        }
    }
}

impl Turns {
    /// No paper is being profiled here.
    pub(crate) fn idle(&self) -> bool {
        self.here.available_permits() == 1
            && self.reading.available_permits() == 2
            && self.vectors.available_permits() == 1
    }
}

pub(crate) fn store_failed(e: PortError) -> CommandError {
    CommandError::failed(errors::STORE, e)
}

fn bad_input(e: BadInput) -> CommandError {
    CommandError::failed(errors::BAD_INPUT, e)
}

fn spec(name: &'static str, summary: &'static str, permission: Permission) -> Spec {
    Spec {
        name,
        summary,
        stability: Stability::Experimental,
        permission,
    }
}

impl Connections {
    /// The engine over these ports (tests, or a host with one store).
    #[must_use]
    pub fn new(tables: Arc<dyn Tables>, packs: Arc<dyn PackShelf>) -> Arc<Self> {
        Self::over(TablesFrom::Fixed(tables), packs)
    }

    /// The engine for the hosts: its tables in the open project's `connections/` folder, the
    /// packs under `packs` (in the app's data folder, shared by all projects).
    #[must_use]
    pub fn for_projects(packs: impl Into<PathBuf>) -> Arc<Self> {
        Self::over(
            TablesFrom::Project(Mutex::new(None)),
            Arc::new(ep_connections_adapter_pack::Library::new(packs.into())),
        )
    }

    fn over(tables: TablesFrom, packs: Arc<dyn PackShelf>) -> Arc<Self> {
        Arc::new(Self {
            tables,
            packs,
            model: Model::default(),
            registry: Mutex::new(None),
            maps: Arc::default(),
            mapping: tokio::sync::Mutex::new(()),
            maps_made: std::sync::atomic::AtomicUsize::new(0),
            nearing: tokio::sync::Mutex::new(()),
            packs_searched: std::sync::atomic::AtomicUsize::new(0),
            counting: Mutex::new(()),
            work: tokio::sync::Mutex::new(()),
            explaining: tokio::sync::Mutex::new(()),
            naming: tokio::sync::Mutex::new(()),
            profiling: Mutex::default(),
            turns: Turns::default(),
            walks: ahead::Walks::default(),
            enhancing: Mutex::default(),
        })
    }

    /// Ask `machine` whether it is low on power.
    pub fn use_machine(&self, machine: Arc<dyn ep_os::Machine>) {
        *self.walks.machine.lock() = Some(machine);
    }

    /// The turn of this paper: whoever profiles it keeps others from doing so.
    pub(crate) fn turn_of(&self, paper: PaperId) -> Arc<tokio::sync::Mutex<()>> {
        Arc::clone(self.profiling.lock().entry(paper).or_default())
    }

    /// Call another engine's command; cancelling `cx` cancels it too.
    pub(crate) async fn call<T: DeserializeOwned>(
        &self,
        cx: &Cx,
        command: &str,
        input: Value,
    ) -> Result<T, CommandError> {
        self.model.link().call(cx, command, input).await
    }

    pub(crate) fn publish(&self, cx: &Cx, kind: &str, data: Value) {
        self.model.link().publish(cx, kind, data);
    }

    /// Every paper of the open library, in the order added: page after page, as the workspace
    /// gives at most [`PAGE`] at once (and 200 when not asked for more).
    pub(crate) async fn library_papers(&self, cx: &Cx) -> Result<Vec<Paper>, CommandError> {
        let mut all: Vec<Paper> = Vec::new();
        loop {
            let page: Vec<Paper> = self
                .call(
                    cx,
                    "workspace.list_papers",
                    json!({ "limit": PAGE, "offset": all.len(), "sort": "added" }),
                )
                .await?;
            let full = page.len() == PAGE;
            all.extend(page);
            if !full {
                return Ok(all);
            }
        }
    }

    /// Which papers are in the library. What is made of a removed paper is kept, for it can be
    /// restored, but nothing that leaves the engine names it.
    pub(crate) async fn in_library(&self, cx: &Cx) -> Result<BTreeSet<PaperId>, CommandError> {
        let all = self.library_papers(cx).await?;
        Ok(all.into_iter().map(|p| p.id).collect())
    }

    /// The tables of the open project.
    pub(crate) async fn tables(&self, cx: &Cx) -> Result<Arc<dyn Tables>, CommandError> {
        match &self.tables {
            TablesFrom::Fixed(t) => Ok(Arc::clone(t)),
            TablesFrom::Project(slot) => {
                let p: Option<ProjectInfo> =
                    self.call(cx, "workspace.current", json!(null)).await?;
                let p = p.ok_or_else(|| {
                    CommandError::failed(errors::NO_PROJECT, "open a library first")
                })?;
                let dir = PathBuf::from(&p.folder).join(FOLDER);
                let mut s = slot.lock();
                if let Some((d, t)) = s.as_ref()
                    && *d == dir
                {
                    return Ok(Arc::clone(t));
                }
                std::fs::create_dir_all(&dir)
                    .map_err(|e| CommandError::failed(errors::STORE, e))?;
                let t: Arc<dyn Tables> = Arc::new(
                    ep_connections_adapter_store::StoreTables::open(&dir).map_err(store_failed)?,
                );
                *s = Some((dir, Arc::clone(&t)));
                // Another project: its own registry.
                *self.registry.lock() = None;
                Ok(t)
            }
        }
    }

    /// Put the engine's commands on the bus.
    ///
    /// # Errors
    /// A command is there already.
    #[allow(clippy::too_many_lines)] // one entry per command
    pub fn register(self: &Arc<Self>, bus: &Arc<Bus>) -> Result<(), RegisterError> {
        self.model.link().set(bus);
        macro_rules! reg {
            ($name:expr, $summary:expr, $perm:expr, |$me:ident, $cx:ident, $i:ident: $t:ty| $body:expr) => {{
                let me = Arc::clone(self);
                bus.register(spec($name, $summary, $perm), move |cx: Cx, i: $t| {
                    let $me = Arc::clone(&me);
                    async move {
                        let $cx = &cx;
                        let $i = i;
                        $body
                    }
                })?;
            }};
        }
        reg!(
            cmd::STATUS,
            "How far the connections are: papers profiled, edges, method nodes, packs",
            Permission::read(),
            |me, cx, i: StatusQuery| me.status(cx, &i).await
        );
        reg!(
            cmd::GRAPH,
            "Papers and the typed edges between them, strongest first",
            Permission::read(),
            |me, cx, i: GraphQuery| {
                me.fresh_edges(cx).await?;
                let mut edges = me.tables(cx).await?.edges().map_err(store_failed)?;
                let there = me.in_library(cx).await?;
                edges.retain(|e| there.contains(&e.a) && there.contains(&e.b));
                graph::graph(edges, &i).map_err(bad_input)
            }
        );
        reg!(
            cmd::RELATED,
            "The strongest connections of one paper",
            Permission::read(),
            |me, cx, i: RelatedQuery| {
                me.fresh_edges(cx).await?;
                let t = me.tables(cx).await?;
                let mut edges = t.edges_of(i.paper).map_err(store_failed)?;
                if !edges.is_empty() {
                    let there = me.in_library(cx).await?;
                    edges.retain(|e| there.contains(&e.a) && there.contains(&e.b));
                }
                graph::related(edges, i.paper, i.limit).map_err(bad_input)
            }
        );
        reg!(
            cmd::EDGE,
            "One connection with its evidence",
            Permission::read(),
            |me, cx, i: EdgeQuery| me.edge(cx, &i.id).await
        );
        reg!(
            cmd::METHODS,
            "The methods a paper uses or names",
            Permission::read(),
            |me, cx, i: MethodsQuery| {
                let t = me.tables(cx).await?;
                let uses = t.method_uses(i.paper).map_err(store_failed)?;
                // The paper's own methods first (design §20.4).
                Ok(match t.profile_data(i.paper).map_err(store_failed)? {
                    Some(p) => ep_connections_core::fuse::ranked_uses(&p, uses),
                    None => uses,
                })
            }
        );
        reg!(
            cmd::METHOD,
            "One method: its names in every field, relations and papers",
            Permission::read(),
            |me, cx, i: MethodQuery| me.method(cx, &i.node).await
        );
        reg!(
            cmd::PACKS,
            "The installed knowledge packs",
            Permission::read(),
            |me, _cx, _i: ()| me.packs.packs().map_err(store_failed)
        );
        reg!(
            cmd::PROFILE_PAPER,
            "Profile one paper (paragraphs, equations, methods, sources) and make the connections again",
            Permission::create(),
            |me, cx, i: ProfileRequest| me.profile_paper(cx, &i).await
        );
        reg!(
            cmd::PROFILE_LIBRARY,
            "Profile every paper of the open library, then make the connections again",
            Permission::create(),
            |me, cx, i: ProfileLibrary| me.profile_library(cx, &i).await
        );
        reg!(
            cmd::PACK_NEAR,
            "Wikipedia pages near a paper's method paragraphs, by meaning",
            Permission::read(),
            |me, cx, i: PackNearQuery| me.pack_near(cx, &i).await
        );
        reg!(
            cmd::PACK_INSTALL,
            "Install a built knowledge pack from a folder",
            Permission::create(),
            |me, cx, i: PackInstall| {
                let info = me
                    .packs
                    .install(&i.folder)
                    .map_err(|e| CommandError::failed(errors::NO_PACK, e))?;
                me.relink_if_open(cx).await;
                Ok::<_, CommandError>(info)
            }
        );
        reg!(
            cmd::PACK_REMOVE,
            "Remove an installed knowledge pack",
            Permission::destructive(),
            |me, cx, i: PackRemove| {
                me.packs
                    .remove(&i.id)
                    .map_err(|e| CommandError::failed(errors::NO_PACK, e))?;
                me.relink_if_open(cx).await;
                Ok::<_, CommandError>(())
            }
        );
        reg!(
            cmd::TRACE,
            "Read the sources cited where a paper names a method (network)",
            Permission::scholarly(),
            |me, cx, i: TraceRequest| me.trace(cx, &i).await
        );
        reg!(
            cmd::SOURCES,
            "The sources read for a paper's methods",
            Permission::read(),
            |me, cx, i: SourcesQuery| me.sources_of(cx, i.paper).await
        );
        reg!(
            cmd::CARD,
            "A method card of a paper's method sections or a Wikipedia page, made when needed",
            Permission::create(),
            |me, cx, i: CardRequest| me.card(cx, &i).await
        );
        reg!(
            cmd::EXPLAIN,
            "Check a connection against its quotes and explain it in one sentence",
            Permission::create(),
            |me, cx, i: ExplainRequest| me.explain(cx, &i).await
        );
        reg!(
            cmd::MAP,
            "The 3D map of a folder or of papers selected: places, fields, shared methods and equations",
            Permission::read(),
            |me, cx, i: MapQuery| me.named_map(cx, &i).await
        );
        reg!(
            cmd::ENHANCING,
            "How far correcting equations by itself is, or what the person is to be asked first",
            Permission::read(),
            |me, _cx, _i: ()| Ok::<_, CommandError>(me.enhancing())
        );
        reg!(
            cmd::DISCOVER,
            "Walk the references and citations of one paper, levels deep, and lay them out in 3D",
            Permission::scholarly(),
            |me, cx, i: DiscoverRequest| me.discover(cx, &i).await
        );
        reg!(
            cmd::DISCOVER_MORE,
            "Walk on from one work of a kept walk, levels deep, and add what is found to it",
            Permission::scholarly(),
            |me, cx, i: DiscoverMore| me.discover_more(cx, &i).await
        );
        reg!(
            cmd::DISCOVER_LINKS,
            "What each link of a kept walk is about: the phrase both works share",
            Permission::read(),
            |me, cx, i: DiscoverLinksQuery| me.discover_links(cx, &i).await
        );
        Ok(())
    }

    async fn status(&self, cx: &Cx, q: &StatusQuery) -> Result<Status, CommandError> {
        let t = self.tables(cx).await?;
        let mut profiled = t.profiled().map_err(store_failed)?;
        let mut edges = t.edges().map_err(store_failed)?;
        let there = self.in_library(cx).await?;
        profiled.retain(|p| there.contains(p));
        edges.retain(|e| there.contains(&e.a) && there.contains(&e.b));
        let (profiled, edges) = match &q.papers {
            None => (profiled.len(), edges.len()),
            Some(p) => (
                profiled.iter().filter(|x| p.contains(x)).count(),
                edges
                    .iter()
                    .filter(|e| p.contains(&e.a) || p.contains(&e.b))
                    .count(),
            ),
        };
        Ok(Status {
            profiled,
            edges,
            nodes: t.node_count().map_err(store_failed)?,
            packs: self.packs.packs().map_err(store_failed)?.len(),
        })
    }

    async fn edge(&self, cx: &Cx, id: &str) -> Result<Edge, CommandError> {
        self.tables(cx)
            .await?
            .edge(id)
            .map_err(store_failed)?
            .ok_or_else(|| CommandError::failed(errors::NOT_FOUND, format!("no connection {id}")))
    }

    async fn method(&self, cx: &Cx, id: &str) -> Result<MethodNode, CommandError> {
        let mut n = self
            .tables(cx)
            .await?
            .node(id)
            .map_err(store_failed)?
            .ok_or_else(|| CommandError::failed(errors::NOT_FOUND, format!("no method {id}")))?;
        let there = self.in_library(cx).await?;
        n.papers.retain(|p| there.contains(p));
        Ok(n)
    }

    /// Profile one paper and make the edges again.
    async fn profile_paper(
        &self,
        cx: &Cx,
        i: &ProfileRequest,
    ) -> Result<ProfileInfo, CommandError> {
        let (info, _) = self.profile_one(cx, i.paper, i.force).await?;
        let _one = self.work.lock().await;
        self.relink(cx).await?;
        Ok(info)
    }

    /// Profile the library (or some papers) and make the edges again, then explain the strongest
    /// ahead (design §21).
    async fn profile_library(
        self: &Arc<Self>,
        cx: &Cx,
        i: &ProfileLibrary,
    ) -> Result<Vec<ProfileInfo>, CommandError> {
        let papers = if let Some(p) = &i.papers {
            p.clone()
        } else {
            let all = self.library_papers(cx).await?;
            all.into_iter().map(|p| p.id).collect()
        };
        let out = self.profile_many(cx, papers, i.force).await?;
        tokio::spawn(Arc::clone(self).explain_ahead(cx.detached()));
        Ok(out)
    }

    /// Make the edges again when a library is open (after a pack change).
    async fn relink_if_open(&self, cx: &Cx) {
        let _one = self.work.lock().await;
        *self.registry.lock() = None;
        let _ = self.relink(cx).await;
    }
}
