//! Where models run (plan C3): the switch and the routes send work to a server or keep it here;
//! text that must stay here never reaches a server; keys live only in the key store.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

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
        json!({ "kind": "openai", "name": "U", "address": "http://gpu.example.org" }),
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
        json!({ "kind": "openai", "name": "University", "address": "https://gpu.example.org/",
                "key": "secret-key-1" }),
    )
    .await
    .unwrap();
    assert!(s.has_key && !s.on_this_computer);
    assert_eq!(s.address, "https://gpu.example.org");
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

    // Forgetting the server deletes its key and its routes; work comes back here.
    let _: Value = call(&bus, "inference.remove_server", json!({ "id": s.id }))
        .await
        .unwrap();
    assert_eq!(keys.get(&format!("server:{}", s.id)).unwrap(), None);
    let m = choose(json!({ "runs": "api" })).await;
    assert!(m.servers.is_empty() && !m.routes.contains_key("explain"));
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
    let add = json!({ "kind": "openai", "name": "U", "address": "https://gpu.example.org" });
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
            let server = json!({ "kind": "openai", "name": "U", "address": "https://gpu.example.org",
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
