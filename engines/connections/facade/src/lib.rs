//! The Connections engine on the bus (`engines/connections/CONTRACT.md`): read commands over the
//! engine's tables and the pack shelf. The commands that fill them come with the later steps of
//! Stage E (profile E3, packs E6, sources E7, edges E8).

use std::sync::Arc;

use ep_bus::{Bus, CommandError, Permission, RegisterError, Spec, Stability};
pub use ep_connections_contract as contract;
use ep_connections_contract::{
    Edge, EdgeQuery, GraphQuery, MethodNode, MethodQuery, MethodsQuery, RelatedQuery, Status,
    StatusQuery, commands as cmd, errors,
};
use ep_connections_core::graph::{self, BadInput};
use ep_connections_core::ports::{PackShelf, PortError, Tables};

/// The engine: its tables and the installed packs.
pub struct Connections {
    tables: Arc<dyn Tables>,
    packs: Arc<dyn PackShelf>,
}

fn store_failed(e: PortError) -> CommandError {
    CommandError::failed(errors::STORE, e)
}

fn bad_input(e: BadInput) -> CommandError {
    CommandError::failed(errors::BAD_INPUT, e)
}

fn spec(name: &'static str, summary: &'static str) -> Spec {
    Spec {
        name,
        summary,
        stability: Stability::Experimental,
        permission: Permission::read(),
    }
}

impl Connections {
    /// The engine over these ports.
    #[must_use]
    pub fn new(tables: Arc<dyn Tables>, packs: Arc<dyn PackShelf>) -> Arc<Self> {
        Arc::new(Self { tables, packs })
    }

    /// Put the engine's commands on the bus.
    ///
    /// # Errors
    /// A command is there already.
    pub fn register(self: &Arc<Self>, bus: &Arc<Bus>) -> Result<(), RegisterError> {
        let me = Arc::clone(self);
        bus.register(
            spec(
                cmd::STATUS,
                "How far the connections are: papers profiled, edges, method nodes, packs",
            ),
            move |_cx, i: StatusQuery| {
                let me = Arc::clone(&me);
                async move { me.status(&i) }
            },
        )?;
        let me = Arc::clone(self);
        bus.register(
            spec(
                cmd::GRAPH,
                "Papers and the typed edges between them, strongest first",
            ),
            move |_cx, i: GraphQuery| {
                let me = Arc::clone(&me);
                async move {
                    graph::graph(me.tables.edges().map_err(store_failed)?, &i).map_err(bad_input)
                }
            },
        )?;
        let me = Arc::clone(self);
        bus.register(
            spec(cmd::RELATED, "The strongest connections of one paper"),
            move |_cx, i: RelatedQuery| {
                let me = Arc::clone(&me);
                async move {
                    graph::related(
                        me.tables.edges_of(i.paper).map_err(store_failed)?,
                        i.paper,
                        i.limit,
                    )
                    .map_err(bad_input)
                }
            },
        )?;
        let me = Arc::clone(self);
        bus.register(
            spec(cmd::EDGE, "One connection with its evidence"),
            move |_cx, i: EdgeQuery| {
                let me = Arc::clone(&me);
                async move { me.edge(&i.id) }
            },
        )?;
        let me = Arc::clone(self);
        bus.register(
            spec(cmd::METHODS, "The methods a paper uses or names"),
            move |_cx, i: MethodsQuery| {
                let me = Arc::clone(&me);
                async move { me.tables.method_uses(i.paper).map_err(store_failed) }
            },
        )?;
        let me = Arc::clone(self);
        bus.register(
            spec(
                cmd::METHOD,
                "One method: its names in every field, relations and papers",
            ),
            move |_cx, i: MethodQuery| {
                let me = Arc::clone(&me);
                async move { me.method(&i.node) }
            },
        )?;
        let me = Arc::clone(self);
        bus.register(
            spec(cmd::PACKS, "The installed knowledge packs"),
            move |_cx, (): ()| {
                let me = Arc::clone(&me);
                async move { me.packs.packs().map_err(store_failed) }
            },
        )
    }

    fn status(&self, q: &StatusQuery) -> Result<Status, CommandError> {
        let profiled = self.tables.profiled().map_err(store_failed)?;
        let edges = self.tables.edges().map_err(store_failed)?;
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
            nodes: self.tables.node_count().map_err(store_failed)?,
            packs: self.packs.packs().map_err(store_failed)?.len(),
        })
    }

    fn edge(&self, id: &str) -> Result<Edge, CommandError> {
        self.tables
            .edge(id)
            .map_err(store_failed)?
            .ok_or_else(|| CommandError::failed(errors::NOT_FOUND, format!("no connection {id}")))
    }

    fn method(&self, id: &str) -> Result<MethodNode, CommandError> {
        self.tables
            .node(id)
            .map_err(store_failed)?
            .ok_or_else(|| CommandError::failed(errors::NOT_FOUND, format!("no method {id}")))
    }
}
