//! Three modes, each with its own choices (contract 0.19.0): several models in the chat, one for
//! each other kind of work, *Local* that never leaves for a service, and the files of older versions.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::path::Path;
use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope};
use ep_inference::contract::{LlmResponse, Models, Runs, Server};
use ep_inference::{Inference, InferenceBackend, Replay};
use ep_os::{ChildProcess, ProcessSpawner, ProcessSpec};
use serde_json::{Value, json};

/// No program is started here.
struct Nothing;
impl ProcessSpawner for Nothing {
    fn spawn(&self, _: &ProcessSpec) -> ep_os::Result<Box<dyn ChildProcess>> {
        Err(std::io::Error::other("nothing is started").into())
    }
}

/// An engine that keeps its choices in `file`; each server model says its name.
fn engine(file: &Path) -> (Arc<Bus>, Arc<Inference>) {
    let engine = Inference::new(
        vec![],
        vec![],
        Arc::new(Nothing),
        None,
        Some(file.to_path_buf()),
    );
    engine.use_server_backends(Arc::new(|s: &Server, model: &str| {
        let says = format!("{} {model}", s.name);
        let kinds = ["chat.answer", "digest.section"];
        let all = kinds.iter().fold(Replay::new(), |r, k| r.on(k, &says));
        Arc::new(all) as Arc<dyn InferenceBackend>
    }));
    let bus = Arc::new(Bus::default());
    engine.register(&bus).unwrap();
    (bus, engine)
}

async fn call<T: serde::de::DeserializeOwned>(
    bus: &Bus,
    name: &str,
    input: Value,
) -> Result<T, CommandError> {
    Ok(serde_json::from_value(bus.call(Envelope::new(name, input)).await?).expect("contract"))
}

async fn choose(bus: &Bus, v: Value) -> Models {
    call(bus, "inference.choose", v).await.unwrap()
}

async fn ask(bus: &Bus, task: &str) -> Result<String, String> {
    let q = json!({ "task": task, "sensitivity": "any",
                    "messages": [{ "role": "user", "content": "q" }] });
    match call::<LlmResponse>(bus, "inference.complete", q).await {
        Ok(r) => Ok(r.content),
        Err(CommandError::Failed { kind, .. }) => Err(kind),
        Err(e) => Err(e.to_string()),
    }
}

/// A server as a file of an older version has it.
fn server(id: &str, address: &str) -> Value {
    json!({ "id": id, "kind": "openai", "name": id, "address": address, "models": ["a", "b"],
            "checks": {}, "has_key": false, "key_until_closed": false,
            "on_this_computer": false, "at_home": false })
}

fn servers() -> Value {
    json!([
        server("cloud", "https://api.example.com"),
        server("ollama", "http://localhost:11434"),
        server("home", "http://192.168.1.20:8080")
    ])
}

const KINDS: [&str; 9] = [
    "chat",
    "reading",
    "explain",
    "digest",
    "links",
    "notes",
    "sorting",
    "translate",
    "equations",
];

fn all_to(to: &str) -> Value {
    KINDS.iter().map(|k| ((*k).to_owned(), json!(to))).collect()
}

fn written(dir: &tempfile::TempDir, choices: &Value) -> std::path::PathBuf {
    let file = dir.path().join("llm.json");
    std::fs::write(&file, choices.to_string()).unwrap();
    file
}

#[tokio::test]
async fn each_mode_keeps_its_own_choices_and_uses_only_its_own_models() {
    let dir = tempfile::tempdir().unwrap();
    let file = written(&dir, &json!({ "servers": servers() }));
    let (bus, _engine) = engine(&file);

    let m = choose(
        &bus,
        json!({ "runs": "api", "chat": ["cloud/b", "cloud/a"], "chat_model": "cloud/b",
                "routes": { "digest": "cloud/a" } }),
    )
    .await;
    assert_eq!(m.chat, ["cloud/a", "cloud/b"], "as the cards are");
    assert_eq!(m.now["chat"], "cloud/b");
    assert_eq!(ask(&bus, "chat.answer").await.unwrap(), "cloud b");
    assert_eq!(ask(&bus, "digest.section").await.unwrap(), "cloud a");

    // *Local* begins with no choice. Models near are used, those of a service never are, not even
    // when they are written there.
    let m = choose(
        &bus,
        json!({ "runs": "local", "chat": ["ollama/a", "home/b"], "routes": { "digest": "home/a" } }),
    )
    .await;
    assert_eq!(m.runs, Runs::Local);
    assert_eq!(ask(&bus, "chat.answer").await.unwrap(), "ollama a");
    assert_eq!(ask(&bus, "digest.section").await.unwrap(), "home a");
    for kind in KINDS {
        choose(
            &bus,
            json!({ "chat": ["cloud/a"], "routes": { kind: "cloud/a" } }),
        )
        .await;
        assert_eq!(ask(&bus, kind).await.unwrap_err(), "no_model", "{kind}");
    }
    let m = choose(
        &bus,
        json!({ "chat": ["ollama/a", "home/b"], "routes": { "digest": "home/a" } }),
    )
    .await;
    assert!(!m.now.values().any(|to| to.starts_with("cloud/")), "{m:?}");

    // The other modes are as they were left, also after the app was closed.
    for bus in [bus, engine(&file).0] {
        let m = choose(&bus, json!({ "runs": "api" })).await;
        assert_eq!(m.chat, ["cloud/a", "cloud/b"]);
        assert_eq!(m.now["chat"], "cloud/b", "chosen last in this mode");
        assert_eq!(m.now["digest"], "cloud/a");
        let m = choose(&bus, json!({ "runs": "local" })).await;
        assert_eq!(m.chat, ["ollama/a", "home/b"]);
        assert_eq!(m.now["digest"], "home/a");
    }
}

#[tokio::test]
async fn a_server_that_is_removed_leaves_no_choice_behind() {
    let dir = tempfile::tempdir().unwrap();
    let mut two = servers();
    two.as_array_mut()
        .unwrap()
        .push(server("other", "https://other.example.com"));
    let file = written(&dir, &json!({ "servers": two }));
    let (bus, engine) = engine(&file);
    choose(&bus, json!({ "runs": "hybrid", "chat": ["cloud/a", "home/a"], "routes": { "notes": "cloud/a", "links": "home/b", "equations": "cloud/a" } })).await;
    choose(&bus, json!({ "runs": "api", "chat": ["cloud/a", "other/b"], "routes": { "notes": "cloud/b", "equations": "cloud/a" } })).await;
    assert!(engine.equation_model().is_some());

    let _: Value = call(&bus, "inference.remove_server", json!({ "id": "cloud" }))
        .await
        .unwrap();
    let m: Models = call(&bus, "inference.models", Value::Null).await.unwrap();
    // The first of the cards that is left answers now; equations go to nobody by themselves.
    assert_eq!(m.chat, ["other/b"]);
    assert_eq!(ask(&bus, "chat.answer").await.unwrap(), "other b");
    assert!(m.routes.keys().eq(["chat"]) && !m.now.contains_key("equations"));
    assert!(engine.equation_model().is_none());
    let m = choose(&bus, json!({ "runs": "hybrid" })).await;
    assert_eq!(m.chat, ["home/a"]);
    assert_eq!(m.routes["links"], "home/b", "another server's work stays");
    assert!(!json!(m).to_string().contains("cloud"));

    // A model that is no longer offered leaves the lists the same way.
    let _: Server = call(
        &bus,
        "inference.set_server_models",
        json!({ "id": "home", "models": ["b"] }),
    )
    .await
    .unwrap();
    let m: Models = call(&bus, "inference.models", Value::Null).await.unwrap();
    assert_eq!(m.chat, Vec::<String>::new());
    assert_eq!(m.routes["links"], "home/b");
}

async fn chat(bus: &Bus, model: Option<&str>) -> Result<String, String> {
    let q = json!({ "task": "chat.answer", "sensitivity": "any", "model": model,
                    "messages": [{ "role": "user", "content": "q" }] });
    match call::<LlmResponse>(bus, "inference.complete", q).await {
        Ok(r) => Ok(r.content),
        Err(CommandError::Failed { kind, .. }) => Err(kind),
        Err(e) => Err(e.to_string()),
    }
}

#[tokio::test]
async fn the_chat_is_answered_only_by_a_model_that_is_ticked() {
    let dir = tempfile::tempdir().unwrap();
    let file = written(&dir, &json!({ "servers": servers() }));
    let (bus, _engine) = engine(&file);
    let two = json!({ "runs": "hybrid", "chat": ["home/a", "cloud/b"] });
    let m = choose(&bus, two).await;
    assert_eq!(m.chat, ["cloud/b", "home/a"]);
    assert_eq!(chat(&bus, None).await.unwrap(), "cloud b");
    assert_eq!(chat(&bus, Some("home/a")).await.unwrap(), "home a");
    for other in ["cloud/a", "ollama/a", "local/x", "gone/a"] {
        assert_eq!(chat(&bus, Some(other)).await.unwrap_err(), "not_offered");
    }
    // The one chosen last is there for new chats, also after a restart.
    choose(&bus, json!({ "chat_model": "home/a" })).await;
    assert_eq!(chat(&engine_again(&file), None).await.unwrap(), "home a");
    // Another mode has its own, and the model of this one is not asked there.
    choose(&bus, json!({ "runs": "api", "chat": ["cloud/a"] })).await;
    assert_eq!(chat(&bus, None).await.unwrap(), "cloud a");
    assert_eq!(chat(&bus, Some("home/a")).await.unwrap_err(), "not_offered");
    // Unticked: the first of the cards. None ticked: nobody is asked.
    choose(&bus, json!({ "runs": "hybrid", "chat": ["cloud/b"] })).await;
    assert_eq!(chat(&bus, None).await.unwrap(), "cloud b");
    let m = choose(&bus, json!({ "chat": [] })).await;
    assert!(m.chat.is_empty() && !m.now.contains_key("chat"));
    assert_eq!(chat(&bus, None).await.unwrap_err(), "no_model");
    assert_eq!(
        chat(&bus, Some("cloud/b")).await.unwrap_err(),
        "not_offered"
    );
}

fn engine_again(file: &Path) -> Arc<Bus> {
    let (bus, engine) = engine(file);
    // Kept as long as the bus: the test ends before the program does.
    std::mem::forget(engine);
    bus
}

#[tokio::test]
async fn an_answer_ends_with_the_model_it_began_with() {
    let dir = tempfile::tempdir().unwrap();
    let file = written(&dir, &json!({ "servers": servers() }));
    let (bus, _engine) = engine(&file);
    choose(
        &bus,
        json!({ "runs": "hybrid", "chat": ["cloud/a", "cloud/b"], "chat_model": "cloud/b" }),
    )
    .await;
    let first = json!({ "task": "chat.answer", "sensitivity": "any", "call": "one" });
    let begun: Value = call(&bus, "inference.at_once", first).await.unwrap();
    assert_eq!(begun["route"], "cloud/b");
    choose(&bus, json!({ "chat": ["cloud/a"] })).await;
    let ask = json!({ "task": "chat.answer", "sensitivity": "any", "model": "cloud/b",
                      "call": "one", "messages": [{ "role": "user", "content": "q" }] });
    let said: LlmResponse = call(&bus, "inference.complete", ask).await.unwrap();
    assert_eq!(said.content, "cloud b");
    // The next question is asked of a model that is ticked.
    assert_eq!(chat(&bus, None).await.unwrap(), "cloud a");
    assert_eq!(
        chat(&bus, Some("cloud/b")).await.unwrap_err(),
        "not_offered"
    );
}

/// The files that 0.3.0 and the build f8e5c1e wrote: the same fields, the second with the answer to
/// *may it correct equations by itself*.
#[tokio::test]
async fn the_choices_of_older_versions_are_carried_over() {
    let base = |runs: &str, routes: Value| {
        json!({ "folders": ["D:/models"], "order": ["first", "second"], "on_demand": true, "no_gpu": true,
                "runs": runs, "routes": routes, "servers": servers(),
                "networks": { "home": ["aa-bb"] }, "paper_limit": 30_000 })
    };
    let mut mixed = all_to("cloud/b");
    mixed["chat"] = json!("home/a");
    mixed["notes"] = json!("local");
    let mut quiet = all_to("cloud/a");
    quiet["equations"] = json!("local");
    // What was written, the mode it is now, and the model of some kinds of work.
    let cases = [
        ("local", json!({}), Runs::Local, None, None, None),
        (
            "api",
            all_to("cloud/a"),
            Runs::Api,
            Some("cloud/a"),
            Some("cloud/a"),
            Some("cloud/a"),
        ),
        (
            "api",
            all_to("ollama/b"),
            Runs::Local,
            Some("ollama/b"),
            Some("ollama/b"),
            Some("ollama/b"),
        ),
        (
            "api",
            quiet,
            Runs::Api,
            Some("cloud/a"),
            Some("cloud/a"),
            Some("off"),
        ),
        (
            "hybrid",
            mixed,
            Runs::Hybrid,
            Some("home/a"),
            Some("local"),
            Some("cloud/b"),
        ),
    ];
    for (runs, routes, mode, chat, notes, equations) in cases {
        for build in [false, true] {
            let mut old = base(runs, routes.clone());
            if build {
                old["enhance"] = json!(["cloud/b", true]);
            }
            let dir = tempfile::tempdir().unwrap();
            let file = written(&dir, &old);
            let (bus, _engine) = engine(&file);
            let m: Models = call(&bus, "inference.models", Value::Null).await.unwrap();
            assert_eq!(m.runs, mode, "{runs} {routes}");
            // Nothing was chosen and no model is on this computer: the first one near is ticked.
            assert_eq!(m.chat, [chat.unwrap_or("ollama/a")]);
            assert_eq!(
                m.now["chat"], m.chat[0],
                "the present one is the one chosen last"
            );
            if let Some(to) = notes {
                assert_eq!(m.now["notes"], to);
            }
            assert_eq!(m.now.get("equations").map(String::as_str), equations);
            assert!(m.own_order || m.models.is_empty());
            assert!(!m.keep_ready && !m.use_gpu);
            assert_eq!((m.paper_limit, m.servers.len()), (30_000, 3));
            assert_eq!(m.folders.len(), 1);
            if equations == Some("cloud/b") {
                assert_eq!(m.equations.unwrap().enhance, build.then_some(true));
            }
            // Written again by this version, nothing is lost, and an older one still finds a table.
            let again = choose(&bus, json!({ "keep_ready": false })).await;
            assert_eq!((again.now, again.chat), (m.now, m.chat));
            let kept: Value =
                serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
            assert_eq!(kept["order"], old["order"]);
            assert_eq!(kept["networks"], old["networks"]);
            assert_eq!(kept["enhance"], old["enhance"]);
            assert_eq!(kept["routes"].get("chat").and_then(Value::as_str), chat);
        }
    }
}
