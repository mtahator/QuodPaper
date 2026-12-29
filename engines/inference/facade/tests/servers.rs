//! Where models run (plan C3): the switch and the routes send work to a server or keep it here;
//! text that must stay here never reaches a server; keys live only in the key store.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use ep_bus::{Bus, CommandError, Envelope};
use ep_inference::contract::{LlmResponse, Models, Server, ServerModels};
use ep_inference::{Inference, Replay};
use ep_os::KeyStore;
use ep_os::fake::MemoryKeyStore;
use serde_json::{Value, json};

async fn call<T: serde::de::DeserializeOwned>(
    bus: &Bus,
    name: &str,
    input: Value,
) -> Result<T, CommandError> {
    Ok(serde_json::from_value(bus.call(Envelope::new(name, input)).await?).expect("contract"))
}

/// A model on another computer: it answers, and counts how often it was asked.
struct Served(Arc<AtomicUsize>);
impl ep_inference::InferenceBackend for Served {
    fn name(&self) -> String {
        "openai/University".into()
    }
    fn is_local(&self) -> bool {
        false
    }
    fn model(&self) -> Option<String> {
        Some("big-model".into())
    }
    fn complete<'a>(
        &'a self,
        _: &'a ep_inference::Prepared,
        _: ep_inference::OnToken<'a>,
        _: ep_inference::IsCancelled<'a>,
    ) -> futures::future::BoxFuture<'a, Result<ep_inference::Completion, ep_inference::BackendError>>
    {
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(async {
            Ok(ep_inference::Completion {
                text: "from the server".into(),
                ..Default::default()
            })
        })
    }
}

async fn ask(bus: &Bus, task: &str, sensitivity: &str) -> String {
    let r: LlmResponse = call(
        bus,
        "inference.complete",
        json!({ "task": task, "sensitivity": sensitivity,
                "messages": [{ "role": "user", "content": "q" }] }),
    )
    .await
    .unwrap();
    r.content
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one scenario
async fn the_switch_and_routes_decide_where_work_runs() {
    let bus = Arc::new(Bus::default());
    let replay = Replay::new()
        .on("chat.answer", "from here")
        .on("explain.draft", "from here");
    let engine = Inference::with_backend(Arc::new(replay));
    let keys = Arc::new(MemoryKeyStore::default());
    engine.use_keys(keys.clone());
    let asked = Arc::new(AtomicUsize::new(0));
    let a = asked.clone();
    engine.use_server_backends(Arc::new(move |s: &Server, model: &str| {
        assert_eq!((s.name.as_str(), model), ("University", "big-model"));
        Arc::new(Served(a.clone())) as Arc<dyn ep_inference::InferenceBackend>
    }));
    engine.register(&bus).unwrap();

    // Plain HTTP only to this computer; a key goes to the key store and nowhere else.
    let e = call::<Server>(
        &bus,
        "inference.add_server",
        json!({ "kind": "openai", "name": "U", "address": "http://api.example.com" }),
    )
    .await
    .unwrap_err();
    assert!(
        matches!(&e, CommandError::Failed { kind, .. } if kind == "bad_address"),
        "{e:?}"
    );
    let s: Server = call(
        &bus,
        "inference.add_server",
        json!({ "kind": "openai", "name": "University", "address": "https://api.example.com/",
                "key": "secret-key-1" }),
    )
    .await
    .unwrap();
    assert!(s.has_key && !s.on_this_computer);
    assert_eq!(s.address, "https://api.example.com");
    assert_eq!(
        keys.get(&format!("server:{}", s.id)).unwrap().as_deref(),
        Some("secret-key-1")
    );
    let _: Server = call(
        &bus,
        "inference.set_server_models",
        json!({ "id": s.id, "models": ["big-model", "big-model", " "] }),
    )
    .await
    .unwrap();
    let models: Value = call(&bus, "inference.models", json!(null)).await.unwrap();
    assert!(
        !models.to_string().contains("secret-key-1"),
        "the key is never shown"
    );
    let m: Models = serde_json::from_value(models).unwrap();
    assert_eq!(m.servers[0].models, ["big-model"]);

    // Local only (the default): nothing goes to the server.
    assert_eq!(ask(&bus, "chat.answer", "any").await, "from here");
    assert_eq!(asked.load(Ordering::SeqCst), 0);

    // API only: everything goes there, except text that must stay here.
    let choose = |v: Value| {
        let bus = bus.clone();
        async move { call::<Models>(&bus, "inference.choose", v).await.unwrap() }
    };
    choose(json!({ "runs": "api" })).await;
    assert_eq!(ask(&bus, "chat.answer", "any").await, "from the server");
    assert_eq!(ask(&bus, "explain.draft", "any").await, "from the server");
    assert_eq!(ask(&bus, "chat.answer", "local_only").await, "from here");
    assert_eq!(asked.load(Ordering::SeqCst), 2);

    // Hybrid: chat goes out, explaining stays; the person can change each row.
    choose(json!({ "runs": "hybrid" })).await;
    assert_eq!(ask(&bus, "chat.answer", "any").await, "from the server");
    assert_eq!(ask(&bus, "explain.draft", "any").await, "from here");
    let route = format!("{}/big-model", s.id);
    let m = choose(json!({ "routes": { "explain": route, "chat": "local" } })).await;
    assert_eq!(m.runs, ep_inference::contract::Runs::Hybrid);
    assert_eq!(ask(&bus, "chat.answer", "any").await, "from here");
    assert_eq!(ask(&bus, "explain.draft", "any").await, "from the server");
    assert_eq!(ask(&bus, "explain.draft", "local_only").await, "from here");
    assert_eq!(asked.load(Ordering::SeqCst), 4);

    // Asking a server for its list needs the server: a missing one is said plainly.
    let e = call::<ServerModels>(&bus, "inference.server_models", json!({ "id": "nope" }))
        .await
        .unwrap_err();
    assert!(
        matches!(&e, CommandError::Failed { kind, .. } if kind == "no_server"),
        "{e:?}"
    );

    // Forgetting the server deletes its key and its routes, in every mode. *API* then has no model,
    // and says so; nothing else answers in its place.
    let _: Value = call(&bus, "inference.remove_server", json!({ "id": s.id }))
        .await
        .unwrap();
    assert_eq!(keys.get(&format!("server:{}", s.id)).unwrap(), None);
    let m = choose(json!({ "runs": "api" })).await;
    assert!(m.servers.is_empty() && !m.routes.contains_key("explain"));
    let question = json!({ "task": "explain.draft", "sensitivity": "any",
                    "messages": [{ "role": "user", "content": "q" }] });
    let e = call::<LlmResponse>(&bus, "inference.complete", question)
        .await
        .unwrap_err();
    assert!(
        matches!(&e, CommandError::Failed { kind, .. } if kind == "no_model"),
        "{e:?}"
    );
    assert_eq!(ask(&bus, "explain.draft", "local_only").await, "from here");
    choose(json!({ "runs": "local" })).await;
    assert_eq!(ask(&bus, "explain.draft", "any").await, "from here");
    assert_eq!(asked.load(Ordering::SeqCst), 4);
}

#[tokio::test]
async fn a_model_is_checked_when_it_is_set_up_and_one_that_failed_is_not_chosen() {
    let bus = Arc::new(Bus::default());
    let engine = Inference::with_backend(Arc::new(Replay::new().on("chat.answer", "from here")));
    // "good" answers; "bad" fails as a replay without a reply does.
    engine.use_server_backends(Arc::new(|_: &Server, model: &str| {
        let r = if model == "good" {
            Replay::new()
                .on("check", "yes")
                .on("chat.answer", "from good")
        } else {
            Replay::new()
        };
        Arc::new(r) as Arc<dyn ep_inference::InferenceBackend>
    }));
    engine.register(&bus).unwrap();
    let add = json!({ "kind": "openai", "name": "U", "address": "https://api.example.com" });
    let s: Server = call(&bus, "inference.add_server", add).await.unwrap();
    let offer = json!({ "id": s.id, "models": ["bad", "good"] });
    let before: Server = call(&bus, "inference.set_server_models", offer)
        .await
        .unwrap();
    assert!(before.checks.is_empty(), "not checked yet");
    let check = async |m: &str| {
        let i = json!({ "id": s.id, "model": m });
        call::<Server>(&bus, "inference.check_server_model", i).await
    };
    assert!(check("good").await.unwrap().checks["good"].ok);
    let bad = check("bad").await.unwrap().checks["bad"].clone();
    assert!(!bad.ok && bad.error.is_some(), "{bad:?}");
    assert!(check("other").await.is_err(), "not offered");
    // The first model that passed answers; what was found goes with the model.
    let _: Models = call(&bus, "inference.choose", json!({ "runs": "hybrid" }))
        .await
        .unwrap();
    assert_eq!(ask(&bus, "chat.answer", "any").await, "from good");
    let offer = json!({ "id": s.id, "models": ["good"] });
    let after: Server = call(&bus, "inference.set_server_models", offer)
        .await
        .unwrap();
    assert_eq!(after.checks.keys().collect::<Vec<_>>(), ["good"]);
}

/// What real work says of a model is its state; nothing moves to another model by itself.
#[tokio::test]
async fn an_answer_or_a_failure_of_real_work_is_the_state_of_the_model() {
    struct Says(Arc<Mutex<Option<ep_inference::BackendError>>>);
    impl ep_inference::InferenceBackend for Says {
        fn name(&self) -> String {
            "remote/U".into()
        }
        fn is_local(&self) -> bool {
            false
        }
        fn model(&self) -> Option<String> {
            Some("m".into())
        }
        fn complete<'a>(
            &'a self,
            _: &'a ep_inference::Prepared,
            _: ep_inference::OnToken<'a>,
            _: ep_inference::IsCancelled<'a>,
        ) -> futures::future::BoxFuture<
            'a,
            Result<ep_inference::Completion, ep_inference::BackendError>,
        > {
            let r = self.0.lock().unwrap().clone().map_or_else(
                || {
                    Ok(ep_inference::Completion {
                        text: "yes".into(),
                        ..Default::default()
                    })
                },
                Err,
            );
            Box::pin(async { r })
        }
    }
    use ep_inference::BackendError::{Busy, Cancelled, Failed};
    let bus = Arc::new(Bus::default());
    let engine = Inference::with_backend(Arc::new(Replay::new().on("chat.answer", "from here")));
    let now = Arc::new(Mutex::new(None));
    let says = now.clone();
    engine.use_server_backends(Arc::new(move |_: &Server, _: &str| {
        Arc::new(Says(says.clone())) as Arc<dyn ep_inference::InferenceBackend>
    }));
    engine.register(&bus).unwrap();
    let add = json!({ "kind": "openai", "name": "U", "address": "https://api.example.com" });
    let s: Server = call(&bus, "inference.add_server", add).await.unwrap();
    let offer = json!({ "id": s.id, "models": ["a", "b"] });
    let _: Server = call(&bus, "inference.set_server_models", offer)
        .await
        .unwrap();
    let _: Models = call(&bus, "inference.choose", json!({ "runs": "hybrid" }))
        .await
        .unwrap();
    let mut events = bus.events().subscribe("inference.models_changed");
    let mut ask = async |says: Option<ep_inference::BackendError>| {
        *now.lock().unwrap() = says;
        let q = json!({ "task": "chat.answer", "sensitivity": "any",
                        "messages": [{ "role": "user", "content": "q" }] });
        let r = call::<LlmResponse>(&bus, "inference.complete", q).await;
        let told = tokio::time::timeout(std::time::Duration::from_millis(50), events.recv()).await;
        let m: Models = call(&bus, "inference.models", json!(null)).await.unwrap();
        assert_eq!(m.now["chat"], format!("{}/a", s.id), "nothing moves");
        (
            r.is_ok(),
            told.is_ok(),
            m.servers[0].checks.get("a").cloned(),
        )
    };
    let (ok, told, check) = ask(None).await;
    assert!(ok && told && check.unwrap().ok, "it was never tested");
    assert!(!ask(None).await.1, "no news");
    let (ok, told, check) = ask(Some(Failed("HTTP 401: invalid key".into()))).await;
    let check = check.unwrap();
    assert!(!ok && told && !check.ok && check.worked);
    assert_eq!(check.error.as_deref(), Some("HTTP 401: invalid key"));
    assert!(!ask(Some(Failed("HTTP 401: invalid key".into()))).await.1);
    let check = ask(Some(Busy("HTTP 429: slow (asks to wait 60 s)".into())))
        .await
        .2;
    assert!(check.unwrap().again_at.is_some());
    assert!(!ask(Some(Cancelled)).await.1, "stopped by the person");
    assert!(!ask(Some(Failed("HTTP 400: too long".into()))).await.1);
    assert!(ask(None).await.2.unwrap().ok, "it works again");
    // A test of the person's is told as well: every list of models shows what it found.
    let mut told = bus.events().subscribe("inference.models_changed");
    let test = json!({ "id": s.id, "model": "a" });
    let _: Server = call(&bus, "inference.check_server_model", test)
        .await
        .unwrap();
    let wait = std::time::Duration::from_secs(1);
    assert!(tokio::time::timeout(wait, told.recv()).await.is_ok());
}

/// A model on another computer that thinks: it says these texts one after the other, and an empty
/// one was cut off.
struct Thinks {
    says: Vec<&'static str>,
    rooms: Arc<Mutex<Vec<u32>>>,
}
impl ep_inference::InferenceBackend for Thinks {
    fn name(&self) -> String {
        "openai/University".into()
    }
    fn is_local(&self) -> bool {
        false
    }
    fn model(&self) -> Option<String> {
        Some("big-model".into())
    }
    fn least_room(&self) -> u32 {
        2000
    }
    fn complete<'a>(
        &'a self,
        p: &'a ep_inference::Prepared,
        on_token: ep_inference::OnToken<'a>,
        _: ep_inference::IsCancelled<'a>,
    ) -> futures::future::BoxFuture<'a, Result<ep_inference::Completion, ep_inference::BackendError>>
    {
        let mut rooms = self.rooms.lock().unwrap();
        let text = self.says.get(rooms.len()).copied().unwrap_or_default();
        rooms.push(p.max_tokens);
        if !text.is_empty() {
            on_token(text);
        }
        Box::pin(async move {
            Ok(ep_inference::Completion {
                text: text.into(),
                cut: text.is_empty(),
                ..Default::default()
            })
        })
    }
}

/// What a person's *Suggest* gets of a server model that says `says`, and the room of each call.
async fn suggested(says: Vec<&'static str>) -> (Result<LlmResponse, CommandError>, Vec<u32>) {
    let bus = Arc::new(Bus::default());
    let engine = Inference::with_backend(Arc::new(Replay::new()));
    let rooms = Arc::new(Mutex::new(vec![]));
    let r = rooms.clone();
    engine.use_server_backends(Arc::new(move |_: &Server, _: &str| {
        Arc::new(Thinks {
            says: says.clone(),
            rooms: r.clone(),
        }) as Arc<dyn ep_inference::InferenceBackend>
    }));
    engine.register(&bus).unwrap();
    let add = json!({ "kind": "openai", "name": "U", "address": "https://api.example.com" });
    let s: Server = call(&bus, "inference.add_server", add).await.unwrap();
    let offer = json!({ "id": s.id, "models": ["big-model"] });
    let _: Server = call(&bus, "inference.set_server_models", offer)
        .await
        .unwrap();
    let _: Models = call(&bus, "inference.choose", json!({ "runs": "api" }))
        .await
        .unwrap();
    let ask = json!({ "task": "notes.continue", "sensitivity": "any", "prefill": "The heat",
                      "limits": { "max_tokens": 80, "temperature": 0.0 },
                      "messages": [{ "role": "user", "content": "q" }] });
    let said = call(&bus, "inference.complete", ask).await;
    let rooms = rooms.lock().unwrap().clone();
    (said, rooms)
}

#[tokio::test]
async fn an_empty_cut_answer_is_tried_once_more() {
    let (said, rooms) = suggested(vec!["", " moves on."]).await;
    assert_eq!(said.unwrap().content, "The heat moves on.");
    assert_eq!(rooms, [2000, 4000], "once more, with more room");
    // One that answers at once is asked once.
    let (said, rooms) = suggested(vec![" stays."]).await;
    assert_eq!(said.unwrap().content, "The heat stays.");
    assert_eq!(rooms, [2000]);
}

#[tokio::test]
async fn an_answer_that_stays_empty_is_an_error() {
    let (said, rooms) = suggested(vec![]).await;
    assert!(
        matches!(&said, Err(CommandError::Failed { kind, .. }) if kind == "empty_answer"),
        "{said:?}"
    );
    assert_eq!(rooms.len(), 2, "two calls and no more");
}

/// What a caller may show a model goes by what the model reads.
#[tokio::test]
async fn what_the_model_reads_is_known() {
    let bus = Arc::new(Bus::default());
    let engine = Inference::with_backend(Arc::new(Replay::new()));
    engine.register(&bus).unwrap();
    let reads = async |sensitivity: &str| {
        let i = json!({ "task": "chat.answer", "sensitivity": sensitivity });
        let a: Value = call(&bus, "inference.at_once", i).await.unwrap();
        let who = a["model"].as_str().unwrap().to_owned();
        (a["context"].as_u64().unwrap(), who)
    };
    let here = || (8192, "replay".to_owned());
    assert_eq!(reads("any").await, here());
    let add = json!({ "kind": "openai", "name": "U", "address": "https://api.example.com" });
    let s: Server = call(&bus, "inference.add_server", add).await.unwrap();
    let offer = json!({ "id": s.id, "models": ["big-model"] });
    let _: Server = call(&bus, "inference.set_server_models", offer)
        .await
        .unwrap();
    let _: Models = call(&bus, "inference.choose", json!({ "runs": "api" }))
        .await
        .unwrap();
    assert_eq!(reads("any").await, (32_000, "big-model".to_owned()));
    assert_eq!(reads("local_only").await, here());
}

/// A system without a key store: what is set is there, and gone with the app.
#[derive(Default)]
struct NoKeyring(MemoryKeyStore);

impl KeyStore for NoKeyring {
    fn get(&self, name: &str) -> ep_os::Result<Option<String>> {
        self.0.get(name)
    }
    fn set(&self, name: &str, secret: &str) -> ep_os::Result<()> {
        self.0.set(name, secret)
    }
    fn delete(&self, name: &str) -> ep_os::Result<()> {
        self.0.delete(name)
    }
    fn lasts(&self, _name: &str) -> bool {
        false
    }
}

#[tokio::test]
async fn a_key_that_will_not_last_is_said_so() {
    let bus = Arc::new(Bus::default());
    let engine = Inference::with_backend(Arc::new(Replay::new()));
    engine.use_keys(Arc::new(NoKeyring::default()));
    engine.register(&bus).unwrap();
    let add = |key: Value| {
        let bus = bus.clone();
        async move {
            let server = json!({ "kind": "openai", "name": "U", "address": "https://api.example.com",
                                 "key": key });
            call::<Server>(&bus, "inference.add_server", server)
                .await
                .unwrap()
        }
    };
    let with = add(json!("secret-key-1")).await;
    assert!(with.has_key && with.key_until_closed);
    let without = add(json!(null)).await;
    assert!(!without.has_key && !without.key_until_closed);
}

/// Pictures leave this computer only for the model the person chose for equations.
#[tokio::test]
async fn equations_go_only_where_the_person_sent_them() {
    use ep_bus::Cx;
    use ep_inference::contract::Sensitivity;
    use ep_inference::{Seen, Whose};

    let bus = Arc::new(Bus::default());
    let engine = Inference::with_backend(Arc::new(Replay::new()));
    let asked = Arc::new(AtomicUsize::new(0));
    let a = asked.clone();
    engine.use_server_backends(Arc::new(move |_: &Server, _: &str| {
        Arc::new(Served(a.clone())) as Arc<dyn ep_inference::InferenceBackend>
    }));
    engine.register(&bus).unwrap();
    let add = json!({ "kind": "openai", "name": "U", "address": "https://api.example.com" });
    let s: Server = call(&bus, "inference.add_server", add).await.unwrap();
    let offer = json!({ "id": s.id, "models": ["big-model"] });
    let _: Server = call(&bus, "inference.set_server_models", offer)
        .await
        .unwrap();
    let cx = Cx::test();
    let see = async |s| {
        let q = vec![Seen::Words("Compare".into()), Seen::Png(vec![1, 2, 3])];
        let whose = Whose {
            sensitivity: s,
            ..Whose::default()
        };
        engine.see(&cx, "You compare", q, whose).await
    };
    let choose = async |v: Value| call::<Models>(&bus, "inference.choose", v).await.unwrap();
    let to = format!("{}/big-model", s.id);
    for runs in ["local", "hybrid", "api"] {
        choose(json!({ "runs": runs })).await;
        assert!(engine.equation_model().is_none(), "{runs}: nobody chose it");
        assert!(see(Sensitivity::Any).await.is_err());
    }
    choose(json!({ "runs": "local", "routes": { "equations": to } })).await;
    assert!(see(Sensitivity::Any).await.is_err(), "local only");
    choose(json!({ "runs": "hybrid" })).await;
    assert!(engine.equation_model().is_none(), "said in another mode");
    assert_eq!(asked.load(Ordering::SeqCst), 0);
    choose(json!({ "routes": { "equations": to } })).await;
    assert_eq!(engine.equation_model(), Some(("big-model".into(), false)));
    assert_eq!(see(Sensitivity::Any).await.unwrap(), "from the server");
    let e = see(Sensitivity::LocalOnly).await.unwrap_err();
    assert!(
        matches!(&e, CommandError::Failed { kind, .. } if kind == "remote_not_allowed"),
        "{e:?}"
    );
    assert_eq!(asked.load(Ordering::SeqCst), 1);
}

/// Says what a service would, with or without the number of tokens.
struct Counts(u32, Arc<AtomicUsize>);
impl ep_inference::InferenceBackend for Counts {
    fn name(&self) -> String {
        "openai/University".into()
    }
    fn is_local(&self) -> bool {
        false
    }
    fn model(&self) -> Option<String> {
        Some("big-model".into())
    }
    fn complete<'a>(
        &'a self,
        _: &'a ep_inference::Prepared,
        _: ep_inference::OnToken<'a>,
        _: ep_inference::IsCancelled<'a>,
    ) -> futures::future::BoxFuture<'a, Result<ep_inference::Completion, ep_inference::BackendError>>
    {
        self.1.fetch_add(1, Ordering::SeqCst);
        Box::pin(async {
            Ok(ep_inference::Completion {
                text: "four".into(),
                prompt_tokens: self.0,
                completion_tokens: u32::from(self.0 > 0),
                cut: false,
            })
        })
    }
}

/// A bus whose every work goes to a service that says it read `tokens` for each question.
async fn counting(tokens: u32) -> (Arc<Bus>, Arc<AtomicUsize>, Arc<Inference>) {
    let bus = Arc::new(Bus::default());
    let engine = Inference::with_backend(Arc::new(Replay::new()));
    let asked = Arc::new(AtomicUsize::new(0));
    let a = asked.clone();
    engine.use_server_backends(Arc::new(move |_: &Server, _: &str| {
        Arc::new(Counts(tokens, a.clone())) as Arc<dyn ep_inference::InferenceBackend>
    }));
    engine.register(&bus).unwrap();
    let add = json!({ "kind": "openai", "name": "U", "address": "https://api.example.com" });
    let s: Server = call(&bus, "inference.add_server", add).await.unwrap();
    let offer = json!({ "id": s.id, "models": ["big-model"] });
    let _: Server = call(&bus, "inference.set_server_models", offer)
        .await
        .unwrap();
    let all: Models = call(&bus, "inference.choose", json!({ "runs": "api" }))
        .await
        .unwrap();
    assert_eq!(all.paper_limit, 100_000, "the usual limit");
    (bus, asked, engine)
}

async fn about(bus: &Bus, papers: &[&str], background: bool) -> Result<LlmResponse, CommandError> {
    let q = json!({ "task": "digest", "sensitivity": "any", "papers": papers, "background": background,
                    "messages": [{ "role": "user", "content": "a question of 32 letters, no more" }] });
    call(bus, "inference.complete", q).await
}

async fn used(bus: &Bus, paper: &str) -> (u64, bool) {
    let q = json!({ "papers": [paper] });
    let all: Vec<ep_inference::contract::PaperUse> =
        call(bus, "inference.paper_use", q).await.unwrap();
    (all[0].tokens, all[0].about)
}

fn at_the_limit(r: &Result<LlmResponse, CommandError>) -> bool {
    matches!(r, Err(CommandError::Failed { kind, .. }) if kind == "paper_limit")
}

/// Tokens are those of the service, shared among the papers a question read; estimated, and said
/// so, when the service gives none.
#[tokio::test]
async fn what_a_service_uses_is_counted_for_the_papers() {
    let (bus, _, _) = counting(100).await;
    about(&bus, &["a"], false).await.unwrap();
    about(&bus, &["a", "b"], true).await.unwrap();
    assert_eq!(used(&bus, "a").await, (101 + 51, false));
    assert_eq!(used(&bus, "b").await, (50, false));
    assert_eq!(used(&bus, "c").await, (0, false));
    let (bus, _, _) = counting(0).await;
    about(&bus, &["a"], false).await.unwrap();
    let (tokens, estimated) = used(&bus, "a").await;
    assert!(estimated && (9..=40).contains(&tokens), "{tokens}");
}

/// At the limit work in the background stops; the person is asked, and a yes lasts for as much
/// again.
#[tokio::test]
async fn at_the_limit_own_work_stops_and_the_person_is_asked() {
    let (bus, asked, engine) = counting(99).await;
    let set = |most: u64| call::<Models>(&bus, "inference.choose", json!({ "paper_limit": most }));
    set(150).await.unwrap();
    for _ in 0..2 {
        about(&bus, &["a"], true).await.unwrap();
    }
    assert!(!engine.papers_have_room(&["a".into()]));
    assert!(engine.papers_have_room(&["b".into()]));
    assert!(at_the_limit(&about(&bus, &["a"], true).await));
    assert!(at_the_limit(&about(&bus, &["b", "a"], true).await));
    about(&bus, &["b"], true).await.unwrap();
    assert!(
        at_the_limit(&about(&bus, &["a"], false).await),
        "no window, so nobody can say yes"
    );
    let before = asked.load(Ordering::SeqCst);

    // A window that says no, then one that says yes.
    let answer = |yes: bool| {
        let (bus, mut sub) = (bus.clone(), bus.events().subscribe("inference.paper_limit"));
        tokio::spawn(async move {
            if let ep_bus::Recv::Event(e) = sub.recv().await {
                assert_eq!(e.data["papers"], json!(["a"]));
                let go = json!({ "id": e.data["id"], "yes": yes });
                let _: Value = call(&bus, "inference.paper_go_on", go).await.unwrap();
            }
        })
    };
    let _: Value = call(&bus, "inference.paper_go_on", json!({}))
        .await
        .unwrap();
    let no = answer(false);
    assert!(at_the_limit(&about(&bus, &["a"], false).await));
    no.await.unwrap();
    assert_eq!(asked.load(Ordering::SeqCst), before, "nothing was sent");
    let yes = answer(true);
    about(&bus, &["a"], false).await.unwrap();
    yes.await.unwrap();
    about(&bus, &["a"], false)
        .await
        .expect("not asked again at once");
    assert!(
        at_the_limit(&about(&bus, &["a"], true).await),
        "a yes is for what was asked, not for work in the background"
    );
    set(0).await.unwrap();
    about(&bus, &["a"], true).await.expect("no limit");
}
