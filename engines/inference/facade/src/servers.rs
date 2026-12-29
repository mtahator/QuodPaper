//! Servers that run models and where each kind of work runs (plan 2026-12-12 C3).
//!
//! Servers and routes are kept with the other choices; keys only in the key store, under
//! `server:<id>`. The router sends a request to a server only when the switch says so and its text
//! may leave this computer: a `local_only` request stays on the local model.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::sync::Arc;

use crate::network::{RequestPurpose, report_request};
use ep_bus::{CommandError, Cx};
use ep_inference_contract::{
    AddServer, ChangeServer, CheckServerModel, EQUATIONS_CHECK, LlmRequest, LookForServers,
    LookedAt, Message, ModelCheck, ModelKind, PortSeen, PortState, Runs, Sensitivity, Server,
    ServerKind, ServerModels, ServerRef, SetServerModels, errors, events,
};
use ep_inference_core::{InferenceBackend, prepare};
use ep_inference_remote::http::{Client, OTHER_NETWORK, Sent};
use ep_inference_remote::{
    Remote, Target, at_home, check_address, check_secure, list_models, look, on_this_computer,
    place::{self, Place},
};

use serde_json::json;

use super::Inference;
use crate::faults;
use crate::modes::{self, Files, Goes};

/// Builds the backend of a server model (tests put a stand-in here).
pub type ServerBackends = Arc<dyn Fn(&Server, &str) -> Arc<dyn InferenceBackend> + Send + Sync>;

/// Correcting equations: pictures of a paper go to a model that sees. It has no default, so it runs
/// only where the person sent it, and it is no work for the local model.
pub(crate) const EQUATIONS: &str = "equations";

/// Every kind of work with a default, as Settings shows them.
pub(crate) const KINDS: [&str; 8] = [
    "chat",
    "reading",
    "explain",
    "digest",
    "links",
    "notes",
    "sorting",
    "translate",
];

/// The kind of work of a task, the key of its route: from its first part (`chat.answer` →
/// `chat`). The kinds are those Settings shows (see CONTRACT.md).
#[must_use]
pub fn kind_of(task: &str) -> &str {
    match task.split('.').next().unwrap_or(task) {
        "find" | "judge" | "judges" | "connections" => "digest",
        "tool" => "chat",
        "refs" => "links",
        "sort" => "sorting",
        "outline" | "quick_read" | "matrix" | "methods" | "table" => "reading",
        k => k,
    }
}

/// The servers as Settings shows them: a check for equations of an older version counts as none.
pub(crate) fn shown(servers: &[Server]) -> Vec<Server> {
    let mut all = servers.to_vec();
    for c in all.iter_mut().flat_map(|s| s.checks.values_mut()) {
        c.equations = c.equations.take().filter(|e| e.version == EQUATIONS_CHECK);
    }
    all
}

/// A network known only until the app closes begins with this.
const UNTIL_CLOSED: &str = "run:";
/// Most networks kept for one server: a laptop between home and office needs two.
const NETWORKS: usize = 8;

/// A failure of a server, or that it was not asked because this is another network.
pub(crate) fn refused(kind: &str, why: String) -> CommandError {
    let kind = if why == OTHER_NETWORK {
        errors::OTHER_NETWORK
    } else {
        kind
    };
    CommandError::failed(kind, why)
}

fn bad_address(why: String) -> CommandError {
    CommandError::failed(errors::BAD_ADDRESS, why)
}

/// Scheme, host and port: where a key goes.
fn goes(address: &str) -> Option<(bool, String, u16)> {
    let p = place::parts(address).ok()?;
    Some((p.secure, p.host.clone(), p.port_used()))
}

fn key_name(id: &str) -> String {
    format!("server:{id}")
}

impl Inference {
    /// Use the operating system's key store for the servers' keys.
    pub fn use_keys(&self, keys: Arc<dyn ep_os::KeyStore>) {
        *self.keys.write() = Some(keys);
    }

    /// Build server backends with `f` (tests: a stand-in that must not be asked).
    pub fn use_server_backends(&self, f: ServerBackends) {
        *self.server_backends.write() = Some(f);
    }

    fn key(&self, id: &str) -> Option<String> {
        let keys = self.keys.read().clone()?;
        keys.get(&key_name(id)).ok().flatten()
    }

    fn target(&self, s: &Server) -> Target {
        Target {
            kind: s.kind,
            address: s.address.clone(),
            key: self.key(&s.id),
            trusted: self
                .choices
                .read()
                .networks
                .get(&s.id)
                .cloned()
                .unwrap_or_default(),
        }
    }

    fn client(&self) -> Arc<Client> {
        self.client
            .get_or_init(|| {
                let bus = self.bus.read().clone();
                let machine = self.machine.read().clone();
                let run = self.this_run.clone();
                let client = Client::reporting(Arc::new(move |s: &Sent| {
                    if let Some(b) = bus.upgrade() {
                        report_request(&b, RequestPurpose::Model, &s.url, s.status, s.ms);
                    }
                }));
                // Where the system does not say who is next on the way (a tunnel, IPv6 on some
                // systems), the yes holds for this address of ours and until the app closes.
                let mark = move |server: IpAddr, own: IpAddr| {
                    let hop = machine.as_ref().and_then(|m| m.next_hop(server));
                    hop.unwrap_or_else(|| format!("{UNTIL_CLOSED}{run}:{own}"))
                };
                Arc::new(client.telling_networks(Arc::new(mark)))
            })
            .clone()
    }

    fn server_backend(&self, s: &Server, model: &str) -> Arc<dyn InferenceBackend> {
        if let Some(f) = self.server_backends.read().clone() {
            return f(s, model);
        }
        Arc::new(self.remote(s, model))
    }

    fn remote(&self, s: &Server, model: &str) -> Remote {
        Remote {
            server: s.name.clone(),
            target: self.target(s),
            model: model.to_string(),
            leaves_out: s
                .checks
                .get(model)
                .map(|c| c.leaves_out.clone())
                .unwrap_or_default(),
            client: self.client(),
        }
    }

    /// Ask a model one short question, once, when it is set up: whether it answers and which
    /// settings it takes. What was found is kept and used for every request.
    pub(crate) async fn check_server_model(
        &self,
        cx: &Cx,
        i: &CheckServerModel,
    ) -> Result<Server, CommandError> {
        let s = self.server(&i.id)?;
        if !s.models.contains(&i.model) {
            return Err(CommandError::InvalidInput {
                message: format!("{} does not offer {}", s.name, i.model),
            });
        }
        let started = std::time::Instant::now();
        let stand_in = self.server_backends.read().clone();
        let (found, leaves_out, context) = if let Some(f) = stand_in {
            let req = prepare(&LlmRequest::new("check", vec![Message::user("Hello")]));
            let answer = f(&s, &i.model).complete(&req, &|_| {}, &|| false).await;
            (answer.map(|_| ()).map_err(|e| e.to_string()), vec![], None)
        } else {
            let mut r = self.remote(&s, &i.model);
            let found = r.check().await;
            let context = match &found {
                Ok(()) => r.context().await,
                Err(_) => None,
            };
            (found, r.leaves_out, context)
        };
        let check = ModelCheck {
            leaves_out,
            ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
            context,
            ..faults::found(s.checks.get(&i.model), found.err(), cx.clock.now_ms())
        };
        self.change(|c| {
            if let Some(s) = c.servers.iter_mut().find(|s| s.id == i.id)
                && s.models.contains(&i.model)
            {
                s.checks.insert(i.model.clone(), check);
            }
        })?;
        self.publish(events::MODELS_CHANGED, json!({}), cx);
        self.server(&i.id)
    }

    /// Where this kind of work goes now.
    pub(crate) fn route(&self, kind: &str) -> Goes {
        let files = self.files();
        modes::goes(&self.choices.read(), kind, files.as_ref())
    }

    /// The models on this computer; none when the folders were not searched yet.
    pub(crate) fn files(&self) -> Option<Files> {
        if self.fixed.is_some() {
            return None;
        }
        let c = self.catalog.read().clone()?;
        // As they are shown: those of the order, then the others.
        let mut ids: Vec<String> = self.order(&c).into_iter().map(|m| m.id).collect();
        let first = ids.first().cloned();
        let hidden = self.choices.read().hidden.clone();
        for m in c.models.iter().filter(|m| m.kind == ModelKind::Chat) {
            if !ids.contains(&m.id) && !hidden.contains(&m.id) {
                ids.push(m.id.clone());
            }
        }
        Some(Files { ids, first })
    }

    /// Where every kind of work goes now, as Settings shows it.
    pub(crate) fn routes_now(&self) -> BTreeMap<String, String> {
        KINDS
            .iter()
            .chain([&EQUATIONS])
            .filter_map(|k| Some(((*k).to_owned(), self.route(k).written()?)))
            .collect()
    }

    /// Where a request goes now, as [`Self::route`]; text that must stay here goes to no other
    /// computer.
    pub(crate) fn goes_to(&self, req: &LlmRequest) -> Goes {
        let kind = kind_of(&req.task);
        let to = match &req.model {
            Some(to) => Goes::read(to),
            None => self.route(kind),
        };
        if req.sensitivity != Sensitivity::LocalOnly {
            return to;
        }
        let here = |to: &str| {
            let c = self.choices.read();
            c.servers
                .iter()
                .any(|s| s.on_this_computer && to.starts_with(&format!("{}/", s.id)))
        };
        match to {
            Goes::Server(to) if here(&to) => Goes::Server(to),
            Goes::Server(_) if req.model.is_some() => {
                self.chat_here(here).unwrap_or(Goes::Here(None))
            }
            // No model is ticked: the chat asks nobody.
            Goes::Nowhere if kind == modes::CHAT => Goes::Nowhere,
            Goes::Server(_) | Goes::Nowhere => Goes::Here(None),
            to => to,
        }
    }

    /// The model on this computer to keep loaded: the chat's, else that of the first kind of work
    /// that has one. Nothing when no kind of work goes to a local model; text that must stay here
    /// starts one when it is needed.
    pub(crate) fn local_wanted(&self) -> Option<Goes> {
        let mut routes = KINDS.iter().map(|k| self.route(k));
        routes.find(|to| matches!(to, Goes::Here(_)))
    }

    pub(crate) fn local_has_work(&self) -> bool {
        self.local_wanted().is_some()
    }

    /// The server model that answers this request, when `to` (see [`Self::goes_to`]) names one;
    /// with why.
    pub(crate) fn served(
        &self,
        req: &LlmRequest,
        to: Option<&str>,
    ) -> Option<(Arc<dyn InferenceBackend>, String)> {
        let c = self.choices.read().clone();
        let kind = kind_of(&req.task);
        let (id, model) = to?.split_once('/')?;
        let server = c.servers.iter().find(|s| s.id == id)?;
        let backend = self.server_backend(server, model);
        // Guarantee 4: text that must stay here is answered here, whatever the switch says.
        if req.sensitivity == Sensitivity::LocalOnly && !backend.is_local() {
            return None;
        }
        let runs = match c.runs {
            Runs::Api => "API",
            Runs::Hybrid => "hybrid",
            Runs::Local => "local",
        };
        Some((
            backend,
            format!("models run: {runs}; {kind} goes to {}", server.name),
        ))
    }

    pub(crate) async fn add_server(&self, cx: &Cx, i: &AddServer) -> Result<Server, CommandError> {
        let address = check_address(&i.address).map_err(bad_address)?;
        check_secure(&address).map_err(bad_address)?;
        let name = i.name.trim();
        if name.is_empty() {
            return Err(CommandError::InvalidInput {
                message: "give the server a name".into(),
            });
        }
        let network = self.network(&address, i.trusted, i.overlay).await?;
        let id = cx.ids.next().simple().to_string()[..12].to_string();
        let key = i.key.as_deref().map(str::trim).filter(|k| !k.is_empty());
        let mut key_until_closed = false;
        if let Some(k) = key {
            key_until_closed = self.keep_key(&id, k)?;
        }
        let server = Server {
            id,
            kind: i.kind,
            name: name.to_string(),
            on_this_computer: on_this_computer(&address),
            at_home: at_home(&address),
            address,
            models: vec![],
            checks: std::collections::BTreeMap::new(),
            has_key: key.is_some(),
            key_until_closed,
        };
        let s = server.clone();
        self.change(|c| {
            if let Some(n) = network {
                c.networks.insert(s.id.clone(), vec![n]);
            }
            c.servers.push(s);
        })?;
        Ok(server)
    }

    /// Keep the key of a server; says whether it is lost when the app closes.
    fn keep_key(&self, id: &str, key: &str) -> Result<bool, CommandError> {
        let keys = self.keys.read().clone().ok_or_else(|| {
            CommandError::failed(
                errors::IO,
                "there is no key store here; the key is not kept",
            )
        })?;
        keys.set(&key_name(id), key)
            .map_err(|e| CommandError::failed(errors::IO, e.to_string()))?;
        Ok(!keys.lasts(&key_name(id)))
    }

    /// The network in which a server at home is reached now, after the person's yes to it; `None`
    /// for this computer and for what is reached with https. Nothing is sent, only connected.
    async fn network(
        &self,
        address: &str,
        trusted: bool,
        overlay: bool,
    ) -> Result<Option<String>, CommandError> {
        let parts = place::parts(address).map_err(bad_address)?;
        if parts.secure || !at_home(address) {
            return Ok(None);
        }
        self.may_ask(&parts, trusted, overlay).await?;
        self.client()
            .network_of(address)
            .await
            .map_err(|e| refused(errors::SERVER_FAILED, e))
    }

    /// The yes a computer at home needs before the first connection to it.
    async fn may_ask(
        &self,
        parts: &place::Parts,
        trusted: bool,
        overlay: bool,
    ) -> Result<(), CommandError> {
        if !trusted {
            return Err(CommandError::failed(
                errors::OTHER_NETWORK,
                "a server at home is asked only in a network the person trusts",
            ));
        }
        let is_overlay = Client::is_overlay(parts)
            .await
            .map_err(|e| CommandError::failed(errors::SERVER_FAILED, e))?;
        if is_overlay && !overlay {
            return Err(CommandError::failed(
                errors::OVERLAY_NETWORK,
                "this address belongs to an overlay network such as Tailscale, or to the network of a provider",
            ));
        }
        Ok(())
    }

    /// Which programs that run models answer at the ports of one computer at home.
    pub(crate) async fn look_for_servers(
        &self,
        i: &LookForServers,
    ) -> Result<LookedAt, CommandError> {
        let home = place::home_address(&i.address).map_err(bad_address)?;
        if i.ports.len() > look::MOST_PORTS || i.ports.contains(&0) {
            return Err(CommandError::InvalidInput {
                message: format!("at most {} ports, from 1 to 65535", look::MOST_PORTS),
            });
        }
        if home.place() != Place::Here && !home.secure {
            self.may_ask(&home, i.trusted, i.overlay).await?;
        }
        let ports = match (&i.ports[..], home.port) {
            ([], Some(p)) => vec![p],
            ([], None) if home.secure => vec![443],
            ([], None) => look::USUAL.to_vec(),
            (written, _) => written.to_vec(),
        };
        let seen = look::look(&self.client(), &home, &ports).await;
        Ok(LookedAt {
            ports: seen
                .into_iter()
                .map(|(at, found)| port_seen(&at, found))
                .collect(),
        })
    }

    /// The model of the server that a new key is tried with, and what came of it: nothing is kept
    /// of a key that the server does not take.
    async fn try_key(
        &self,
        cx: &Cx,
        s: &Server,
        key: &str,
        networks: Vec<String>,
    ) -> Result<Option<(String, ModelCheck)>, CommandError> {
        let failed = |why| refused(errors::SERVER_FAILED, why);
        let good = |m: &&String| s.checks.get(*m).is_some_and(|c| c.ok || c.worked);
        let model = s.models.iter().find(good).or(s.models.first());
        let mut target = self.target(s);
        target.key = Some(key.to_owned());
        target.trusted.extend(networks);
        let Some(model) = model else {
            let list = list_models(&self.client(), &target).await;
            return list.map(|_| None).map_err(failed);
        };
        let mut r = self.remote(s, model);
        r.target = target;
        r.check().await.map_err(failed)?;
        let was = s.checks.get(model);
        let check = ModelCheck {
            leaves_out: r.leaves_out,
            ..faults::found(was, None, cx.clock.now_ms())
        };
        Ok(Some((model.clone(), check)))
    }

    pub(crate) async fn change_server(
        &self,
        cx: &Cx,
        i: &ChangeServer,
    ) -> Result<Server, CommandError> {
        let s = self.server(&i.id)?;
        let name = i.name.as_deref().map(str::trim);
        if name == Some("") {
            return Err(CommandError::InvalidInput {
                message: "give the server a name".into(),
            });
        }
        let address = match &i.address {
            Some(a) => check_address(a).map_err(bad_address)?,
            None => s.address.clone(),
        };
        check_secure(&address).map_err(bad_address)?;
        let new_key = i.key.as_deref().map(str::trim);
        let moves = goes(&address) != goes(&s.address);
        if moves && s.has_key && new_key.is_none() {
            return Err(CommandError::failed(
                errors::KEY_MOVES,
                "the key was given for another address; type the key for this one",
            ));
        }
        // Another port of the same computer is in the same network: the yes given holds.
        let same_host = goes(&address).map(|g| g.1) == goes(&s.address).map(|g| g.1);
        let network = if i.trusted || !same_host {
            self.network(&address, i.trusted, i.overlay).await?
        } else {
            None
        };
        let mut tried = None;
        if let Some(k) = new_key.filter(|k| !k.is_empty()) {
            let there = Server {
                on_this_computer: on_this_computer(&address),
                at_home: at_home(&address),
                address: address.clone(),
                ..s.clone()
            };
            let now = network.iter().cloned().collect();
            tried = self.try_key(cx, &there, k, now).await?;
        }
        let mut key_until_closed = s.key_until_closed;
        match new_key {
            Some("") => {
                if let Some(keys) = self.keys.read().clone() {
                    keys.delete(&key_name(&s.id))
                        .map_err(|e| CommandError::failed(errors::IO, e.to_string()))?;
                }
                key_until_closed = false;
            }
            Some(k) => key_until_closed = self.keep_key(&s.id, k)?,
            None => {}
        }
        self.change(|c| {
            if !same_host {
                c.networks.remove(&s.id);
            }
            if let Some(n) = network {
                let known = c.networks.entry(s.id.clone()).or_default();
                known.retain(|k| *k != n && !k.starts_with(UNTIL_CLOSED));
                known.push(n);
                let too_many = known.len().saturating_sub(NETWORKS);
                known.drain(..too_many);
            }
            if let Some(kept) = c.servers.iter_mut().find(|k| k.id == s.id) {
                kept.on_this_computer = on_this_computer(&address);
                kept.at_home = at_home(&address);
                kept.address = address;
                kept.has_key = new_key.map_or(kept.has_key, |k| !k.is_empty());
                kept.key_until_closed = key_until_closed;
                if let Some(n) = name {
                    n.clone_into(&mut kept.name);
                }
                // What was found at the other address, or with the other key, is no longer known.
                if moves || new_key.is_some() {
                    for c in kept.checks.values_mut().filter(|c| moves || !c.ok) {
                        (c.ok, c.error, c.again_at) = (false, None, None);
                    }
                }
                if let Some((model, check)) = tried {
                    kept.checks.insert(model, check);
                }
            }
        })?;
        self.server(&i.id)
    }

    pub(crate) fn remove_server(&self, i: &ServerRef) -> Result<(), CommandError> {
        let prefix = format!("{}/", i.id);
        let mut found = false;
        self.change(|c| {
            let before = c.servers.len();
            c.servers.retain(|s| s.id != i.id);
            found = c.servers.len() != before;
            c.keep_models(|m| !m.starts_with(&prefix));
            c.networks.remove(&i.id);
        })?;
        if !found {
            return Err(CommandError::failed(errors::NO_SERVER, i.id.clone()));
        }
        if let Some(keys) = self.keys.read().clone() {
            keys.delete(&key_name(&i.id))
                .map_err(|e| CommandError::failed(errors::IO, e.to_string()))?;
        }
        Ok(())
    }

    pub(crate) fn server(&self, id: &str) -> Result<Server, CommandError> {
        self.choices
            .read()
            .servers
            .iter()
            .find(|s| s.id == id)
            .cloned()
            .ok_or_else(|| CommandError::failed(errors::NO_SERVER, id.to_string()))
    }

    pub(crate) async fn server_models(&self, i: &ServerRef) -> Result<ServerModels, CommandError> {
        let s = self.server(&i.id)?;
        let models = list_models(&self.client(), &self.target(&s))
            .await
            .map_err(|e| refused(errors::SERVER_FAILED, e))?;
        Ok(ServerModels { models })
    }

    pub(crate) fn set_server_models(&self, i: SetServerModels) -> Result<Server, CommandError> {
        self.server(&i.id)?;
        let mut seen = std::collections::HashSet::new();
        let models: Vec<String> = i
            .models
            .into_iter()
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty() && seen.insert(m.clone()))
            .collect();
        let prefix = format!("{}/", i.id);
        self.change(|c| {
            if let Some(s) = c.servers.iter_mut().find(|s| s.id == i.id) {
                s.models.clone_from(&models);
                s.checks.retain(|m, _| models.contains(m));
            }
            // A model no longer offered does no work, in any mode.
            c.keep_models(|to| {
                to.strip_prefix(&prefix)
                    .is_none_or(|m| models.iter().any(|x| x == m))
            });
        })?;
        self.server(&i.id)
    }
}

/// What was found at a port, as the window is told.
fn port_seen(at: &place::Parts, found: look::Found) -> PortSeen {
    use look::{Found, Program};
    let (state, program, models, error) = match found {
        Found::Open { program, models } => (PortState::Open, Some(program), models, None),
        Found::Key { program, models } => (PortState::Key, Some(program), models, None),
        Found::Stranger => (PortState::Other, None, vec![], None),
        Found::Nothing(why) => (PortState::Nothing, None, vec![], Some(why)),
    };
    let name = match program {
        Some(Program::Ollama) => Some("Ollama"),
        Some(Program::LmStudio) => Some("LM Studio"),
        Some(Program::LlamaCpp) => Some("llama.cpp"),
        Some(Program::Vllm) => Some("vLLM"),
        Some(Program::Other) | None => None,
    };
    // An address with a path was written for the OpenAI way.
    let ollama = program == Some(Program::Ollama) && at.path.is_empty();
    PortSeen {
        port: at.port_used(),
        address: at.address(),
        kind: if ollama {
            ServerKind::Ollama
        } else {
            ServerKind::Openai
        },
        program: name.map(str::to_string),
        state,
        models,
        error,
    }
}

#[cfg(test)]
mod tests {
    use super::kind_of;

    #[test]
    fn kinds_of_work() {
        assert_eq!(kind_of("chat.answer"), "chat");
        assert_eq!(kind_of("explain.draft"), "explain");
        assert_eq!(kind_of("find.quick"), "digest");
        assert_eq!(kind_of("refs.parse"), "links");
        assert_eq!(kind_of("notes"), "notes");
        assert_eq!(kind_of("sort.assign"), "sorting");
        assert_eq!(kind_of("quick_read"), "reading");
        assert_eq!(kind_of("outline.section"), "reading");
        assert_eq!(kind_of("matrix.cell"), "reading");
        assert_eq!(kind_of("methods.card"), "reading");
        assert_eq!(kind_of("table.plan"), "reading");
        assert_eq!(kind_of("translate.selection"), "translate");
        // Every kind has its row in Settings: one without a row could never leave this computer.
        assert_eq!(kind_of("connections"), "digest");
        assert_eq!(kind_of("tool.choose"), "chat");
    }
}
