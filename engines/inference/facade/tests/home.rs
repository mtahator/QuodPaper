//! Servers on another computer at home (docs/design/home-server.md), with a stand-in for each
//! program, reached through a private address of this computer.
//!
//! On a developer's computer the address comes from `EP_TEST_HOME_IP` (one that no other computer
//! reaches, such as Hyper-V's own switch); on a CI runner it is the runner's own. Without one the
//! tests that need it say so and pass.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex};

use ep_bus::{Bus, CommandError, Envelope};
use ep_inference::Inference;
use ep_inference::contract::{LookedAt, PortSeen, PortState, Server, ServerKind, ServerModels};
use ep_os::KeyStore;
use ep_os::fake::MemoryKeyStore;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const KEY: &str = "home-key-1";

async fn call<T: serde::de::DeserializeOwned>(
    bus: &Bus,
    name: &str,
    input: Value,
) -> Result<T, CommandError> {
    Ok(serde_json::from_value(bus.call(Envelope::new(name, input)).await?).expect("contract"))
}

fn kind_of<T: std::fmt::Debug>(r: Result<T, CommandError>) -> String {
    match r {
        Err(CommandError::Failed { kind, .. }) => kind,
        other => panic!("{other:?}"),
    }
}

fn home_ip() -> Option<IpAddr> {
    if let Ok(ip) = std::env::var("EP_TEST_HOME_IP") {
        return Some(ip.parse().unwrap());
    }
    std::env::var("CI").ok()?;
    // Nothing is sent: the system only says which of its addresses it would use.
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    let ip = s.local_addr().ok()?.ip();
    matches!(ip, IpAddr::V4(v4) if v4.is_private()).then_some(ip)
}

macro_rules! home {
    () => {
        if let Some(ip) = home_ip() {
            ip
        } else {
            eprintln!("skipped: set EP_TEST_HOME_IP to a private address of this computer");
            return;
        }
    };
}

/// The programs a stand-in can be.
#[derive(Clone, Copy, PartialEq)]
enum Is {
    Ollama,
    LmStudio,
    Llama,
    Vllm,
    /// Something else that speaks HTTP.
    Printer,
    /// Sends every request on to this address.
    Moved(SocketAddr),
}

/// What each program answers, as its documentation says.
fn answer(is: Is, key: Option<&str>, head: &str) -> (u16, String, String) {
    let path = head.split_whitespace().nth(1).unwrap_or_default();
    let ok = |v: Value| (200, String::new(), v.to_string());
    let lower = head.to_ascii_lowercase();
    let keyed = key.is_none_or(|k| lower.contains(&format!("authorization: bearer {k}\r\n")));
    let public = match is {
        Is::Llama => ["/health", "/v1/models", "/models"].contains(&path),
        Is::Vllm => !path.starts_with("/v1"),
        _ => false,
    };
    if !keyed && !public {
        return (
            401,
            String::new(),
            r#"{"error":{"message":"Invalid API Key"}}"#.into(),
        );
    }
    let list = |owner: &str, id: &str| {
        ok(
            json!({ "object": "list", "data": [{ "id": id, "object": "model", "owned_by": owner,
                   "max_model_len": 16384 }] }),
        )
    };
    match (is, path) {
        (Is::Moved(to), p) => (307, format!("location: http://{to}{p}\r\n"), String::new()),
        (Is::Ollama, "/v1/models") => list("library", "qwen3:4b"),
        (Is::Ollama, "/api/version") => ok(json!({ "version": "0.30.0" })),
        (Is::Ollama, "/api/tags") => ok(json!({ "models": [{ "name": "qwen3:4b" }] })),
        (Is::Ollama, "/api/ps") => {
            ok(json!({ "models": [{ "name": "qwen3:4b", "context_length": 4096 }] }))
        }
        (Is::LmStudio, "/v1/models") => list("organization_owner", "qwen3-4b"),
        (Is::LmStudio, "/api/v0/models") => {
            ok(json!({ "data": [{ "id": "qwen3-4b", "loaded_context_length": 8192 }] }))
        }
        (Is::Llama, "/v1/models") => list("llamacpp", "C:\\models\\small.gguf"),
        (Is::Llama, "/health") => ok(json!({ "status": "ok" })),
        (Is::Llama, "/props") => ok(json!({ "default_generation_settings": { "n_ctx": 2048 } })),
        (Is::Vllm, "/v1/models") => list("vllm", "org/model"),
        (Is::Vllm, "/version") => ok(json!({ "version": "0.12.0" })),
        (Is::Printer, _) => (200, String::new(), "<html>printer</html>".into()),
        (_, p) if p.ends_with("/chat/completions") => (
            200,
            String::new(),
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hello\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n".into(),
        ),
        _ => (404, String::new(), "{}".into()),
    }
}

type Seen = Arc<Mutex<Vec<String>>>;

/// A program at `ip`; its port and what it was sent.
async fn program(ip: IpAddr, is: Is, key: Option<&'static str>) -> (u16, Seen) {
    let l = TcpListener::bind((ip, 0)).await.unwrap();
    let port = l.local_addr().unwrap().port();
    let seen = Seen::default();
    let s = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut c, _)) = l.accept().await {
            let s = s.clone();
            tokio::spawn(async move {
                let (mut all, mut chunk) = (vec![], [0u8; 4096]);
                let end = loop {
                    let n = c.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    all.extend_from_slice(&chunk[..n]);
                    if let Some(i) = all.windows(4).position(|w| w == b"\r\n\r\n") {
                        break i + 4;
                    }
                };
                let head = String::from_utf8_lossy(&all[..end]).to_string();
                let long: usize = head
                    .to_ascii_lowercase()
                    .split("content-length: ")
                    .nth(1)
                    .and_then(|r| r.split("\r\n").next()?.parse().ok())
                    .unwrap_or(0);
                while all.len() < end + long {
                    let n = c.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    all.extend_from_slice(&chunk[..n]);
                }
                s.lock().unwrap().push(head.clone());
                let (status, more, body) = answer(is, key, &head);
                let head = format!(
                    "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n{more}\r\n",
                    body.len()
                );
                let _ = c.write_all(head.as_bytes()).await;
                let _ = c.write_all(body.as_bytes()).await;
            });
        }
    });
    (port, seen)
}

struct App {
    bus: Arc<Bus>,
    keys: Arc<MemoryKeyStore>,
    file: std::path::PathBuf,
    _dir: tempfile::TempDir,
}

fn engine(file: &std::path::Path, keys: Arc<MemoryKeyStore>) -> Arc<Bus> {
    let bus = Arc::new(Bus::default());
    let e = Inference::new(
        vec![],
        vec![],
        Arc::new(ep_os::fake::FakeSpawner::default()),
        None,
        Some(file.to_path_buf()),
    );
    e.use_keys(keys);
    e.register(&bus).unwrap();
    bus
}

fn app() -> App {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("llm.json");
    let keys = Arc::new(MemoryKeyStore::default());
    App {
        bus: engine(&file, keys.clone()),
        keys,
        file,
        _dir: dir,
    }
}

async fn look(app: &App, address: &str, ports: &[u16]) -> Vec<PortSeen> {
    let i = json!({ "address": address, "ports": ports, "trusted": true });
    let r: LookedAt = call(&app.bus, "inference.look_for_servers", i)
        .await
        .unwrap();
    r.ports
}

async fn add(app: &App, address: &str, key: Option<&str>) -> Result<Server, CommandError> {
    let i =
        json!({ "kind": "openai", "name": "Box", "address": address, "key": key, "trusted": true });
    call(&app.bus, "inference.add_server", i).await
}

fn sent_a_key(seen: &Seen) -> bool {
    seen.lock()
        .unwrap()
        .iter()
        .any(|h| h.to_ascii_lowercase().contains("authorization"))
}

#[tokio::test]
async fn nothing_is_asked_before_the_person_says_yes() {
    let app = app();
    let at =
        |address: &str, trusted| json!({ "address": address, "ports": [9], "trusted": trusted });
    let look = |v| call::<LookedAt>(&app.bus, "inference.look_for_servers", v);
    assert_eq!(
        kind_of(look(at("192.168.1.20", false)).await),
        "other_network"
    );
    // An overlay network needs a yes of its own.
    assert_eq!(
        kind_of(look(at("100.100.1.2", true)).await),
        "overlay_network"
    );
    for not_home in [
        "8.8.8.8",
        "127.example.com",
        "192.168.1.5.example.com",
        "a@192.168.1.5",
    ] {
        assert_eq!(
            kind_of(look(at(not_home, true)).await),
            "bad_address",
            "{not_home}"
        );
    }
    let e = call::<Server>(
        &app.bus,
        "inference.add_server",
        json!({ "kind": "openai", "name": "Box", "address": "http://192.168.1.20:8080" }),
    )
    .await;
    assert_eq!(kind_of(e), "other_network");
    for not_here in ["http://127.example.com", "http://localhost@example.com"] {
        assert_eq!(
            kind_of(add(&app, not_here, Some(KEY)).await),
            "bad_address",
            "{not_here}"
        );
    }
    let many = json!({ "address": "127.0.0.1", "ports": (1..=11).collect::<Vec<u16>>() });
    assert!(
        call::<LookedAt>(&app.bus, "inference.look_for_servers", many)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn each_program_is_known_by_what_it_answers_and_gets_no_key() {
    let ip: IpAddr = "127.0.0.1".parse().unwrap();
    let app = app();
    let mut ports = vec![];
    let mut seen = vec![];
    for (is, key) in [
        (Is::Ollama, None),
        (Is::LmStudio, None),
        (Is::Llama, None),
        (Is::Llama, Some(KEY)),
        (Is::Vllm, None),
        (Is::Vllm, Some(KEY)),
        (Is::Printer, None),
    ] {
        let (port, s) = program(ip, is, key).await;
        ports.push(port);
        seen.push(s);
    }
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    ports.push(free.local_addr().unwrap().port());
    drop(free);
    let found = look(&app, "127.0.0.1", &ports).await;
    let said: Vec<_> = found
        .iter()
        .map(|p| (p.program.as_deref(), p.state, p.kind, p.models.len()))
        .collect();
    let (open, key, api) = (PortState::Open, PortState::Key, ServerKind::Openai);
    assert_eq!(
        said,
        [
            (Some("Ollama"), open, ServerKind::Ollama, 1),
            (Some("LM Studio"), open, api, 1),
            (Some("llama.cpp"), open, api, 1),
            (Some("llama.cpp"), key, api, 1),
            (Some("vLLM"), open, api, 1),
            (Some("vLLM"), key, api, 0),
            (None, PortState::Other, api, 0),
            (None, PortState::Nothing, api, 0),
        ]
    );
    assert_eq!(
        found.iter().map(|p| p.port).collect::<Vec<_>>(),
        ports,
        "in the order asked"
    );
    assert!(!seen.iter().any(sent_a_key));
}

#[tokio::test]
async fn the_port_written_in_the_address_is_the_only_one_tried() {
    let (port, _) = program("127.0.0.1".parse().unwrap(), Is::Llama, None).await;
    let app = app();
    let found = look(&app, &format!("http://127.0.0.1:{port}/v1"), &[]).await;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].address, format!("http://127.0.0.1:{port}/v1"));
    assert_eq!(found[0].state, PortState::Open);
}

#[tokio::test]
async fn a_server_at_home_works_with_its_key_and_keeps_to_its_network() {
    let ip = home!();
    let (port, seen) = program(ip, Is::Llama, Some(KEY)).await;
    let app = app();
    let address = format!("http://{ip}:{port}");
    let s = add(&app, &address, Some(KEY)).await.unwrap();
    assert!(s.at_home && !s.on_this_computer && s.has_key);
    assert!(!sent_a_key(&seen), "adding it only connects");
    let id = s.id.clone();
    let models: ServerModels = call(&app.bus, "inference.server_models", json!({ "id": id }))
        .await
        .unwrap();
    let offered = json!({ "id": id, "models": models.models });
    let _: Server = call(&app.bus, "inference.set_server_models", offered)
        .await
        .unwrap();
    let check = json!({ "id": id, "model": models.models[0] });
    let s: Server = call(&app.bus, "inference.check_server_model", check.clone())
        .await
        .unwrap();
    let c = &s.checks[&models.models[0]];
    assert!(c.ok, "{c:?}");
    assert_eq!(c.context, Some(2048), "what it was started with, not 16384");
    let kept = std::fs::read_to_string(&app.file).unwrap();
    assert!(!kept.contains(KEY));

    // The same address in another network: what was trusted is not what is there now.
    let mut v: Value = serde_json::from_str(&kept).unwrap();
    v["networks"][&id] = json!(["aa:bb:cc:dd:ee:ff"]);
    std::fs::write(&app.file, v.to_string()).unwrap();
    let elsewhere = App {
        bus: engine(&app.file, app.keys.clone()),
        ..app
    };
    seen.lock().unwrap().clear();
    let list = || {
        call::<ServerModels>(
            &elsewhere.bus,
            "inference.server_models",
            json!({ "id": id }),
        )
    };
    assert_eq!(kind_of(list().await), "other_network");
    assert!(seen.lock().unwrap().is_empty(), "nothing was sent");
    let trust = json!({ "id": id, "trusted": true });
    let _: Server = call(&elsewhere.bus, "inference.change_server", trust)
        .await
        .unwrap();
    list().await.unwrap();
}

#[tokio::test]
async fn the_port_and_the_key_are_changed_without_connecting_again() {
    let here: IpAddr = "127.0.0.1".parse().unwrap();
    let (old, _) = program(here, Is::Vllm, Some(KEY)).await;
    let (new, seen) = program(here, Is::Vllm, Some(KEY)).await;
    let app = app();
    let s = add(&app, &format!("http://127.0.0.1:{old}"), Some("wrong"))
        .await
        .unwrap();
    let id = s.id.clone();
    let list = || call::<ServerModels>(&app.bus, "inference.server_models", json!({ "id": id }));
    let e = format!("{:?}", list().await.unwrap_err());
    assert!(e.contains("401") && !e.contains("wrong"), "{e}");
    let change = |v| call::<Server>(&app.bus, "inference.change_server", v);
    change(json!({ "id": id, "key": KEY })).await.unwrap();
    assert_eq!(list().await.unwrap().models, ["org/model"]);
    let offered = json!({ "id": id, "models": ["org/model"] });
    let _: Server = call(&app.bus, "inference.set_server_models", offered)
        .await
        .unwrap();

    let to = format!("http://127.0.0.1:{new}");
    let e = change(json!({ "id": id, "address": to })).await;
    assert_eq!(kind_of(e), "key_moves");
    assert!(seen.lock().unwrap().is_empty());
    // Typed again it goes there; a wrong one, and everything stays as it was.
    let e = change(json!({ "id": id, "address": to, "key": "wrong" })).await;
    assert_eq!(kind_of(e), "server_failed");
    let kept = app.keys.get(&format!("server:{id}")).unwrap();
    assert_eq!(kept.as_deref(), Some(KEY));
    assert!(!seen.lock().unwrap().iter().any(|r| r.contains(KEY)));
    list().await.unwrap();
    let s = change(json!({ "id": id, "address": to, "key": KEY, "name": "New" }))
        .await
        .unwrap();
    assert_eq!(s.name, "New");
    assert!(s.checks["org/model"].ok, "tried with the model itself");
    assert_eq!(
        (s.address.as_str(), &s.models[..]),
        (to.as_str(), &["org/model".to_string()][..])
    );
    list().await.unwrap();
    let s = change(json!({ "id": id, "key": "" })).await.unwrap();
    assert!(!s.has_key);
    assert_eq!(app.keys.get(&format!("server:{id}")).unwrap(), None);
}

#[tokio::test]
async fn a_redirect_takes_the_key_nowhere() {
    let here: IpAddr = "127.0.0.1".parse().unwrap();
    let (to, seen) = program(here, Is::Vllm, None).await;
    let (port, _) = program(here, Is::Moved(SocketAddr::new(here, to)), None).await;
    let app = app();
    let s = add(&app, &format!("http://127.0.0.1:{port}"), Some(KEY))
        .await
        .unwrap();
    let r = call::<ServerModels>(&app.bus, "inference.server_models", json!({ "id": s.id })).await;
    assert_eq!(kind_of(r), "server_failed");
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_server_kept_as_this_computer_by_mistake_is_judged_anew() {
    let app = app();
    let wrong = json!({ "servers": [{ "id": "a", "kind": "openai", "name": "X", "models": ["m"],
        "address": "http://127.example.com", "on_this_computer": true }] });
    std::fs::write(&app.file, wrong.to_string()).unwrap();
    let bus = engine(&app.file, app.keys.clone());
    let m: Value = call(&bus, "inference.models", json!(null)).await.unwrap();
    assert_eq!(m["servers"][0]["on_this_computer"], false);
    let r = call::<ServerModels>(&bus, "inference.server_models", json!({ "id": "a" })).await;
    assert_eq!(kind_of(r), "server_failed");
}
