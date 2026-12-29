//! What the person chose for each mode, and where a kind of work goes by it (contract: *Three
//! modes*). Each mode keeps its own choices. Pure: it reads the choices, the facade asks.

use std::collections::BTreeMap;

use ep_inference_contract::{Runs, Server};
use serde::{Deserialize, Serialize};

use crate::catalog::Choices;
use crate::servers::{EQUATIONS, KINDS};

pub(crate) const CHAT: &str = "chat";
/// The model on this computer that the order gives.
const HERE: &str = "local";
/// The person switched this work off.
const OFF: &str = "off";

/// Kinds of work that go to a server in *Hybrid* unless the person chose otherwise.
const SERVED_IN_HYBRID: [&str; 2] = [CHAT, "reading"];

/// The choices of one mode.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mode {
    /// The models ticked for the chat; none while the person ticked nothing: then it is the one
    /// that this mode begins with. An empty list is a choice: the chat asks nobody.
    #[serde(default)]
    pub chat: Option<Vec<String>>,
    /// The one chosen last in the chat: new chats begin with it.
    #[serde(default)]
    pub chosen: Option<String>,
    /// One model for each other kind of work.
    #[serde(default)]
    pub work: BTreeMap<String, String>,
}

impl Mode {
    /// As one table, the chat with the model chosen last.
    pub fn routes(&self) -> BTreeMap<String, String> {
        let ticked = self.chat.iter().flatten();
        let one = self.chosen.iter().chain(ticked).next();
        let chat = one.map(|m| (CHAT.to_owned(), m.clone()));
        self.work.clone().into_iter().chain(chat).collect()
    }

    /// One table: the model it gives the chat is ticked there, and is the one chosen last.
    pub fn set_routes(&mut self, mut routes: BTreeMap<String, String>) {
        if let Some(to) = routes.remove(CHAT) {
            let ticked = self.chat.get_or_insert_default();
            if !ticked.contains(&to) {
                ticked.push(to.clone());
            }
            self.chosen = Some(to);
        }
        self.work = routes;
    }

    /// Forget what is not kept by `f`.
    pub fn retain(&mut self, f: impl Fn(&str) -> bool) {
        if let Some(ticked) = &mut self.chat {
            ticked.retain(|m| f(m));
        }
        self.chosen = self.chosen.take().filter(|m| f(m));
        self.work.retain(|_, m| f(m));
    }
}

/// The models on this computer that write answers, when the folders were searched.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Files {
    /// Their ids, as they are listed.
    pub ids: Vec<String>,
    /// The first of the order.
    pub first: Option<String>,
}

impl Files {
    /// `local` by the name of the model it stands for, when that is known.
    fn plain(files: Option<&Self>, to: &str) -> String {
        match files.and_then(|f| f.first.as_ref()) {
            Some(first) if to == HERE => format!("{HERE}/{first}"),
            _ => to.to_owned(),
        }
    }
}

/// Where a kind of work goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Goes {
    /// To a model on this computer: this one, or the first of the order that can be used.
    Here(Option<String>),
    /// To `<server id>/<model>`.
    Server(String),
    /// The person switched it off.
    Off,
    /// No model was chosen, or the chosen one does not belong to this mode.
    Nowhere,
}

impl Goes {
    /// The model on this computer that was named.
    pub fn here(&self) -> Option<&str> {
        match self {
            Self::Here(model) => model.as_deref(),
            _ => None,
        }
    }

    pub fn server(&self) -> Option<&str> {
        match self {
            Self::Server(to) => Some(to),
            _ => None,
        }
    }

    /// What is written in a table; the server is not looked for.
    pub fn read(to: &str) -> Self {
        match to {
            OFF => Self::Off,
            HERE => Self::Here(None),
            _ => match to.strip_prefix("local/") {
                Some(id) => Self::Here(Some(id.to_owned())),
                None => Self::Server(to.to_owned()),
            },
        }
    }

    /// As it is written in a table; nothing when there is no model.
    pub fn written(&self) -> Option<String> {
        match self {
            Self::Here(None) => Some(HERE.into()),
            Self::Here(Some(id)) => Some(format!("{HERE}/{id}")),
            Self::Server(to) => Some(to.clone()),
            Self::Off => Some(OFF.into()),
            Self::Nowhere => None,
        }
    }
}

/// Does this server belong to the mode? *Local* has those on this computer and at home, *API* the
/// services elsewhere, *Hybrid* all.
fn belongs(runs: Runs, s: &Server) -> bool {
    let near = s.on_this_computer || s.at_home;
    match runs {
        Runs::Local => near,
        Runs::Api => !near,
        Runs::Hybrid => true,
    }
}

/// The first model that is offered and did not fail when it was set up. One that answered before
/// keeps its work through a fault: the person is told, and nothing moves by itself.
fn first(servers: &[Server], runs: Runs) -> Option<String> {
    servers.iter().filter(|s| belongs(runs, s)).find_map(|s| {
        let good = |m: &&String| {
            s.checks
                .get(*m)
                .is_none_or(|c| c.ok || c.worked || c.error.is_none())
        };
        Some(format!("{}/{}", s.id, s.models.iter().find(good)?))
    })
}

fn server_of<'a>(servers: &'a [Server], to: &str) -> Option<&'a Server> {
    let (id, _) = to.split_once('/')?;
    servers.iter().find(|s| s.id == id)
}

/// The models ticked for the chat that belong to the mode, in the order of the cards: services,
/// this computer, servers near.
pub fn ticked(c: &Choices, files: Option<&Files>) -> Vec<String> {
    let Some(chat) = c.mode().chat else {
        return goes_by(c, CHAT, None, files)
            .written()
            .into_iter()
            .collect();
    };
    let place = |to: &str| -> Option<(usize, usize, usize)> {
        if to == HERE || to.starts_with("local/") {
            let plain = Files::plain(files, to);
            let at = match (files, plain.strip_prefix("local/")) {
                (Some(f), Some(id)) => f.ids.iter().position(|x| x == id)?,
                _ => 0,
            };
            return (c.runs != Runs::Api).then_some((1, 0, at));
        }
        let (id, model) = to.split_once('/')?;
        let n = c.servers.iter().position(|s| s.id == id)?;
        let s = &c.servers[n];
        let at = s.models.iter().position(|m| m == model)?;
        let near = s.on_this_computer || s.at_home;
        belongs(c.runs, s).then_some((if near { 2 } else { 0 }, n, at))
    };
    let mut all: Vec<_> = chat
        .into_iter()
        .filter_map(|m| Some((place(&m)?, m)))
        .collect();
    all.sort();
    all.dedup_by(|a, b| a.0.0 == b.0.0 && Files::plain(files, &a.1) == Files::plain(files, &b.1));
    all.into_iter().map(|(_, m)| m).collect()
}

/// The model of the chat: the one asked for, or none when it is not ticked; without one, the one
/// chosen last, else the first that is ticked.
pub fn chat_model(c: &Choices, asked: Option<&str>, files: Option<&Files>) -> Option<String> {
    let all = ticked(c, files);
    let find = |to: &str| {
        let to = Files::plain(files, to);
        all.iter().find(|m| Files::plain(files, m) == to).cloned()
    };
    match asked {
        Some(to) => find(to),
        None => c
            .mode()
            .chosen
            .and_then(|m| find(&m))
            .or_else(|| all.first().cloned()),
    }
}

/// Where this kind of work goes now. Before the folders were searched (`files`: none), a model is
/// taken to be there.
pub fn goes(c: &Choices, kind: &str, files: Option<&Files>) -> Goes {
    if kind == CHAT {
        return chat_model(c, None, files).map_or(Goes::Nowhere, |to| Goes::read(&to));
    }
    goes_by(c, kind, c.mode().work.get(kind).map(String::as_str), files)
}

fn goes_by(c: &Choices, kind: &str, chosen: Option<&str>, files: Option<&Files>) -> Goes {
    let runs = c.runs;
    let has_model = files.is_none_or(|f| !f.ids.is_empty());
    let served = |to: Option<String>| to.map(Goes::Server);
    match chosen {
        Some(OFF) => Goes::Off,
        // Pictures of equations are shown to a server only, and only to the one that was chosen.
        Some(HERE) if kind == EQUATIONS => Goes::Off,
        None if kind == EQUATIONS => Goes::Nowhere,
        Some(HERE) if runs != Runs::Api => Goes::Here(None),
        None | Some(HERE) => match runs {
            Runs::Local if has_model => Goes::Here(None),
            Runs::Local => served(first(&c.servers, runs)).unwrap_or(Goes::Here(None)),
            Runs::Api => served(first(&c.servers, runs)).unwrap_or(Goes::Nowhere),
            Runs::Hybrid => SERVED_IN_HYBRID
                .contains(&kind)
                .then(|| served(first(&c.servers, runs)))
                .flatten()
                .unwrap_or(Goes::Here(None)),
        },
        Some(to) => match to.strip_prefix("local/") {
            Some(_) if runs == Runs::Api || kind == EQUATIONS => Goes::Nowhere,
            Some(id) => Goes::Here(Some(id.to_owned())),
            None if server_of(&c.servers, to).is_some_and(|s| belongs(runs, s)) => {
                Goes::Server(to.to_owned())
            }
            // Never another model in its place: the person is told.
            None => Goes::Nowhere,
        },
    }
}

/// Where 0.3.0 sent a kind of work; nothing: to this computer.
fn went(c: &Choices, kind: &str) -> Option<String> {
    let route = c.routes.get(kind).cloned();
    let chosen = |r: Option<String>| r.filter(|r| r != HERE);
    let any = || first(&c.servers, Runs::Hybrid);
    match c.runs {
        Runs::Local => None,
        _ if kind == EQUATIONS => chosen(route),
        Runs::Api => chosen(route).or_else(any),
        Runs::Hybrid => route.or_else(|| SERVED_IN_HYBRID.contains(&kind).then(any).flatten()),
    }
    .filter(|to| server_of(&c.servers, to).is_some())
}

/// The choices of 0.3.0 and of the first builds of 0.3.1 had one table for all modes. Every kind of
/// work goes on to the model it had; the mode is the one these models belong to.
pub fn migrate(c: &mut Choices) {
    if c.modes.is_some() {
        return;
    }
    let mut modes = BTreeMap::new();
    let table = |routes: BTreeMap<String, String>| {
        let mut m = Mode::default();
        m.set_routes(routes);
        if let Some(e) = m.work.get_mut(EQUATIONS)
            && e == HERE
        {
            *e = OFF.into();
        }
        m
    };
    let near = |to: &str| server_of(&c.servers, to).map(|s| belongs(Runs::Local, s));
    let runs = match c.runs {
        Runs::Hybrid => {
            modes.insert(Runs::Hybrid, table(c.routes.clone()));
            Runs::Hybrid
        }
        // Nothing left this computer; what was chosen before that is there when it is wanted.
        Runs::Local => {
            if !c.routes.is_empty() {
                let mut online = c.routes.clone();
                online.retain(|_, to| near(to) == Some(false));
                modes.insert(Runs::Api, table(online));
                modes.insert(Runs::Hybrid, table(c.routes.clone()));
            }
            Runs::Local
        }
        // *Everything on one service*: that service may have been Ollama or a computer at home.
        Runs::Api => {
            let mut to: BTreeMap<String, String> = KINDS
                .iter()
                .chain([&EQUATIONS])
                .filter_map(|k| Some(((*k).to_owned(), went(c, k)?)))
                .collect();
            let (mut here, mut away) = (false, false);
            for t in to.values() {
                if near(t) == Some(true) {
                    here = true;
                } else {
                    away = true;
                }
            }
            if away && !here {
                to.clone_from(&c.routes);
                to.retain(|k, t| near(t).is_some() || (k == EQUATIONS && t == HERE));
            } else if c.routes.get(EQUATIONS).is_some_and(|e| e == HERE) {
                to.insert(EQUATIONS.into(), HERE.into());
            }
            let runs = match (here, away) {
                (_, false) => Runs::Local,
                (false, true) => Runs::Api,
                (true, true) => Runs::Hybrid,
            };
            modes.insert(runs, table(to));
            runs
        }
    };
    c.runs = runs;
    c.modes = Some(modes);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// What a file of 0.3.0 says, with a service (`s`), Ollama (`o`) and a computer at home (`h`).
    fn old(runs: &str, routes: &Value) -> Choices {
        let server = |id: &str, address: &str| {
            json!({ "id": id, "kind": "openai", "name": id, "address": address, "models": ["a", "b"],
                    "has_key": false, "on_this_computer": false })
        };
        serde_json::from_value(json!({
            "runs": runs, "routes": routes, "order": ["first", "second"],
            "servers": [server("s", "https://api.example.com"), server("o", "http://localhost:11434"),
                        server("h", "http://192.168.1.20:8080")],
        }))
        .unwrap()
    }

    fn near(mut c: Choices) -> Choices {
        for s in &mut c.servers {
            s.on_this_computer = s.id == "o";
            s.at_home = s.id == "h";
        }
        c
    }

    fn table(c: &Choices) -> BTreeMap<String, Option<String>> {
        let all = KINDS.iter().chain([&EQUATIONS]);
        all.map(|k| ((*k).to_owned(), goes(c, k, None).written()))
            .collect()
    }

    fn everything(to: &str) -> Value {
        let all = KINDS.iter().chain([&EQUATIONS]);
        json!(all.map(|k| (*k, to)).collect::<BTreeMap<_, _>>())
    }

    #[test]
    fn every_kind_of_work_keeps_its_model_in_the_mode_it_belongs_to() {
        let cases = [
            ("local", json!({}), Runs::Local),
            ("local", everything("s/a"), Runs::Local),
            ("api", everything("s/a"), Runs::Api),
            ("api", everything("s/b"), Runs::Api),
            ("api", everything("o/a"), Runs::Local),
            ("api", everything("h/a"), Runs::Local),
            ("api", json!({}), Runs::Api),
            ("api", json!({ "chat": "o/b" }), Runs::Hybrid),
            (
                "api",
                json!({ "notes": "local", "equations": "local" }),
                Runs::Api,
            ),
            ("hybrid", json!({}), Runs::Hybrid),
            ("hybrid", everything("s/a"), Runs::Hybrid),
            (
                "hybrid",
                json!({ "chat": "s/b", "reading": "local", "digest": "h/a", "equations": "s/a" }),
                Runs::Hybrid,
            ),
            (
                "hybrid",
                json!({ "chat": "local", "equations": "local" }),
                Runs::Hybrid,
            ),
        ];
        for (runs, routes, mode) in cases {
            let before = near(old(runs, &routes));
            let mut c = before.clone();
            migrate(&mut c);
            assert_eq!(c.runs, mode, "{runs} {routes}");
            for k in KINDS {
                let was = went(&before, k).unwrap_or_else(|| HERE.into());
                let now = goes(&c, k, None).written();
                assert_eq!(now, Some(was), "{k}: {runs} {routes}");
            }
            // Equations: the same model, a *no* stays a *no*, and what was never asked stays so.
            let e = goes(&c, EQUATIONS, None);
            match (runs, routes[EQUATIONS].as_str()) {
                ("local", _) | (_, None) => assert_eq!(e, Goes::Nowhere, "{runs} {routes}"),
                (_, Some(HERE)) => assert_eq!(e, Goes::Off, "{runs} {routes}"),
                (_, Some(to)) => assert_eq!(e, Goes::Server(to.into()), "{runs} {routes}"),
            }
            assert_eq!(c.order, before.order);
            // Read again, it is the same.
            let mut again = c.clone();
            migrate(&mut again);
            assert_eq!(again, c);
        }
    }

    #[test]
    fn what_was_chosen_before_only_this_computer_is_still_there() {
        let mut c = near(old("local", &everything("s/b")));
        migrate(&mut c);
        for runs in [Runs::Api, Runs::Hybrid] {
            c.runs = runs;
            assert!(table(&c).values().all(|t| t.as_deref() == Some("s/b")));
        }
    }

    #[test]
    fn everything_on_a_service_that_was_removed_is_this_computer() {
        let mut c = old("api", &json!({}));
        c.servers.clear();
        migrate(&mut c);
        assert_eq!(c.runs, Runs::Local);
        assert_eq!(goes(&c, CHAT, None), Goes::Here(None));
    }

    #[test]
    fn a_mode_uses_only_its_own_models() {
        let mut c = near(old("local", &json!({})));
        migrate(&mut c);
        let chosen = |c: &mut Choices, runs, to: &str| {
            c.runs = runs;
            c.change_mode(|m| m.set_routes([("notes".to_owned(), to.to_owned())].into()));
            goes(c, "notes", None)
        };
        // Whatever is written there, *Local* never leaves for a service, nor *API* comes here.
        let c = &mut c;
        assert_eq!(chosen(c, Runs::Local, "s/a"), Goes::Nowhere);
        assert_eq!(chosen(c, Runs::Local, "o/a"), Goes::Server("o/a".into()));
        assert_eq!(chosen(c, Runs::Local, "h/a"), Goes::Server("h/a".into()));
        assert_eq!(
            chosen(c, Runs::Local, "local/x"),
            Goes::Here(Some("x".into()))
        );
        for to in ["o/a", "h/a", "local/x", "gone/a"] {
            assert_eq!(chosen(c, Runs::Api, to), Goes::Nowhere, "{to}");
        }
        assert_eq!(chosen(c, Runs::Api, "s/b"), Goes::Server("s/b".into()));
        for to in ["s/a", "o/a", "h/a", "local/x"] {
            assert_eq!(chosen(c, Runs::Hybrid, to).written().unwrap(), to);
        }
        assert_eq!(chosen(c, Runs::Hybrid, "off"), Goes::Off);
        // Nothing chosen: without a model here, *Local* takes the first one near.
        c.runs = Runs::Local;
        assert_eq!(goes(c, "digest", None), Goes::Here(None));
        assert_eq!(
            goes(c, "digest", Some(&Files::default())),
            Goes::Server("o/a".into())
        );
        c.servers.retain(|s| s.id == "s");
        assert_eq!(goes(c, "digest", Some(&Files::default())), Goes::Here(None));
        c.servers.clear();
        c.runs = Runs::Api;
        assert_eq!(goes(c, "digest", None), Goes::Nowhere);
    }

    #[test]
    fn the_chat_goes_to_the_model_chosen_last_among_the_ticked_ones() {
        let mut c = near(old("hybrid", &json!({})));
        migrate(&mut c);
        let files = Files {
            ids: vec!["x".into(), "y".into()],
            first: Some("y".into()),
        };
        let files = Some(&files);
        let chat = |c: &Choices| chat_model(c, None, files);
        // Nothing ticked yet: what the mode begins with.
        assert_eq!(ticked(&c, files), ["s/a"]);
        assert_eq!(chat(&c).as_deref(), Some("s/a"));
        // In the order of the cards, whatever the order of the ticks; what is gone is left out.
        c.change_mode(|m| {
            m.chat = Some(
                [
                    "h/b", "local/y", "local", "gone/a", "o/a", "s/b", "local/x", "local/z",
                ]
                .map(str::to_owned)
                .to_vec(),
            );
        });
        let all = ticked(&c, files);
        assert_eq!(all.len(), 5, "{all:?}");
        assert_eq!((all[0].as_str(), all[1].as_str()), ("s/b", "local/x"));
        assert_eq!(all[3..], ["o/a", "h/b"]);
        assert_eq!(chat(&c).as_deref(), Some("s/b"), "the first of the cards");
        c.change_mode(|m| m.chosen = Some("local/y".into()));
        assert!(matches!(chat(&c).as_deref(), Some("local/y" | "local")));
        // A fault moves nothing.
        c.change_mode(|m| m.chosen = Some("h/b".into()));
        c.servers[2]
            .checks
            .insert("b".into(), ep_inference_contract::ModelCheck::default());
        assert_eq!(chat(&c).as_deref(), Some("h/b"));
        assert_eq!(chat_model(&c, Some("s/a"), files), None, "not ticked");
        assert_eq!(chat_model(&c, Some("o/a"), files).as_deref(), Some("o/a"));
        // Unticked: the first of the cards again. All unticked: nobody.
        c.change_mode(|m| m.retain(|to| to != "h/b"));
        assert_eq!(chat(&c).as_deref(), Some("s/b"));
        c.change_mode(|m| m.retain(|_| false));
        assert_eq!(
            (goes(&c, CHAT, files), ticked(&c, files).len()),
            (Goes::Nowhere, 0)
        );
        // Another mode was not touched.
        c.runs = Runs::Local;
        assert_eq!(goes(&c, CHAT, files), Goes::Here(None));
    }
}
