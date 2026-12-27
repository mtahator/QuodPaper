//! Servers that run models and where each kind of work runs (plan 2026-12-12 C3).
//!
//! Servers and routes are kept with the other choices; keys only in the key store, under
//! `server:<id>`. The router sends a request to a server only when the switch says so and its text
//! may leave this computer: a `local_only` request stays on the local model.

use std::sync::Arc;

use crate::network::{RequestPurpose, report_request};
use ep_bus::{CommandError, Cx};
use ep_inference_contract::{
    AddServer, CheckServerModel, EQUATIONS_CHECK, LlmRequest, Message, ModelCheck, Runs,
    Sensitivity, Server, ServerModels, ServerRef, SetServerModels, errors,
};
use ep_inference_core::{InferenceBackend, prepare};
use ep_inference_remote::http::{Client, Sent};
use ep_inference_remote::{
    Remote, Target, check_address, check_secure, list_models, on_this_computer,
};

use super::Inference;

/// Builds the backend of a server model (tests put a stand-in here).
pub type ServerBackends = Arc<dyn Fn(&Server, &str) -> Arc<dyn InferenceBackend> + Send + Sync>;

/// Kinds of work that go to a server in *Hybrid* unless the person chose otherwise.
const SERVED_IN_HYBRID: [&str; 2] = ["chat", "reading"];

/// Correcting equations: pictures of a paper go to a model that sees. It has no default, so it runs
/// only where the person sent it, and it is no work for the local model.
pub(crate) const EQUATIONS: &str = "equations";

/// Every kind of work with a default, as Settings shows them.
const KINDS: [&str; 8] = [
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
        }
    }

    fn client(&self) -> Arc<Client> {
        self.client
            .get_or_init(|| {
                let bus = self.bus.read().clone();
                Arc::new(Client::reporting(Arc::new(move |s: &Sent| {
                    if let Some(b) = bus.upgrade() {
                        report_request(&b, RequestPurpose::Model, &s.url, s.status, s.ms);
                    }
                })))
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
            ok: found.is_ok(),
            leaves_out,
            error: found.err(),
            ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
            context,
            equations: s.checks.get(&i.model).and_then(|c| c.equations.clone()),
        };
        self.change(|c| {
            if let Some(s) = c.servers.iter_mut().find(|s| s.id == i.id)
                && s.models.contains(&i.model)
            {
                s.checks.insert(i.model.clone(), check);
            }
        })?;
        self.server(&i.id)
    }

    /// The server model this kind of work goes to now, `<server id>/<model>`; `None`: the local one.
    pub(crate) fn route(&self, kind: &str) -> Option<String> {
        let c = self.choices.read();
        let first = || {
            // A model that failed its check is not chosen by itself.
            let good = |s: &Server, m: &String| s.checks.get(m).is_none_or(|c| c.ok);
            c.servers.iter().find_map(|s| {
                let m = s.models.iter().find(|m| good(s, m))?;
                Some(format!("{}/{m}", s.id))
            })
        };
        let route = c.routes.get(kind).cloned();
        let chosen = |r: Option<String>| r.filter(|r| r != "local");
        match c.runs {
            Runs::Local => None,
            _ if kind == EQUATIONS => chosen(route),
            Runs::Api => chosen(route).or_else(first),
            Runs::Hybrid => {
                route.or_else(|| SERVED_IN_HYBRID.contains(&kind).then(first).flatten())
            }
        }
        .filter(|to| {
            to.split_once('/')
                .is_some_and(|(id, _)| c.servers.iter().any(|s| s.id == id))
        })
    }

    /// Where a request goes now, as [`Self::route`]; text that must stay here has no server.
    pub(crate) fn goes_to(&self, req: &LlmRequest) -> Option<String> {
        let to = self.route(kind_of(&req.task))?;
        let here = || {
            let c = self.choices.read();
            c.servers
                .iter()
                .any(|s| s.on_this_computer && to.starts_with(&format!("{}/", s.id)))
        };
        (req.sensitivity != Sensitivity::LocalOnly || here()).then_some(to)
    }

    /// Does any kind of work go to the local model? If none does, it is not kept loaded; text that
    /// must stay here starts it when it is needed.
    pub(crate) fn local_has_work(&self) -> bool {
        KINDS.iter().any(|k| self.route(k).is_none())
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
            Runs::Api => "API only",
            _ => "hybrid",
        };
        Some((
            backend,
            format!("models run: {runs}; {kind} goes to {}", server.name),
        ))
    }

    pub(crate) fn add_server(&self, cx: &Cx, i: &AddServer) -> Result<Server, CommandError> {
        let address =
            check_address(&i.address).map_err(|e| CommandError::failed(errors::BAD_ADDRESS, e))?;
        check_secure(&address).map_err(|e| CommandError::failed(errors::BAD_ADDRESS, e))?;
        let name = i.name.trim();
        if name.is_empty() {
            return Err(CommandError::InvalidInput {
                message: "give the server a name".into(),
            });
        }
        let id = cx.ids.next().simple().to_string()[..12].to_string();
        let key = i.key.as_deref().map(str::trim).filter(|k| !k.is_empty());
        let mut key_until_closed = false;
        if let Some(k) = key {
            let keys = self.keys.read().clone().ok_or_else(|| {
                CommandError::failed(
                    errors::IO,
                    "there is no key store here; the key is not kept",
                )
            })?;
            keys.set(&key_name(&id), k)
                .map_err(|e| CommandError::failed(errors::IO, e.to_string()))?;
            key_until_closed = !keys.lasts(&key_name(&id));
        }
        let server = Server {
            id,
            kind: i.kind,
            name: name.to_string(),
            on_this_computer: on_this_computer(&address),
            address,
            models: vec![],
            checks: std::collections::BTreeMap::new(),
            has_key: key.is_some(),
            key_until_closed,
        };
        let s = server.clone();
        self.change(|c| c.servers.push(s))?;
        Ok(server)
    }

    pub(crate) fn remove_server(&self, i: &ServerRef) -> Result<(), CommandError> {
        let prefix = format!("{}/", i.id);
        let mut found = false;
        self.change(|c| {
            let before = c.servers.len();
            c.servers.retain(|s| s.id != i.id);
            found = c.servers.len() != before;
            c.routes.retain(|_, r| !r.starts_with(&prefix));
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
            .map_err(|e| CommandError::failed(errors::SERVER_FAILED, e))?;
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
            // A route to a model no longer offered goes back to its default.
            c.routes.retain(|_, r| {
                r.strip_prefix(&prefix)
                    .is_none_or(|m| models.iter().any(|x| x == m))
            });
        })?;
        self.server(&i.id)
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
