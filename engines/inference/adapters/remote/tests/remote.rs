//! The adapter against a stand-in server with recorded answers (CI never calls a live service):
//! OpenAI-style and Anthropic streams, model lists, keys sent the right way, errors said plainly.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use ep_inference_contract::{LlmRequest, Message, ServerKind};
use ep_inference_core::{InferenceBackend, prepare};
use ep_inference_remote::http::{Client, Sent};
use ep_inference_remote::{Remote, Target, list_models};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const KEY: &str = "test-key-123";

fn sse(events: &[&str]) -> String {
    events.iter().fold(String::new(), |mut all, e| {
        all.push_str("data: ");
        all.push_str(e);
        all.push_str("\n\n");
        all
    })
}

/// The recorded answer to a request.
fn answer(head: &str) -> (u16, &'static str, String) {
    let line = head.lines().next().unwrap_or_default().to_string();
    let lower = head.to_ascii_lowercase();
    let keyed = lower.contains(&format!("authorization: bearer {KEY}"))
        || lower.contains(&format!("x-api-key: {KEY}"));
    if !keyed && !line.contains("/api/tags") {
        return (
            401,
            "application/json",
            r#"{"error":{"message":"invalid key"}}"#.into(),
        );
    }
    if line.starts_with("GET /v1/models") {
        let body = r#"{"data":[{"id":"model-b"},{"id":"model-a"}]}"#;
        return (200, "application/json", body.into());
    }
    if line.starts_with("GET /api/tags") {
        return (
            200,
            "application/json",
            r#"{"models":[{"name":"qwen3:4b"}]}"#.into(),
        );
    }
    if line.starts_with("POST /v1/chat/completions") {
        let body = sse(&[
            r#"{"choices":[{"delta":{"content":"Hel"}}]}"#,
            r#"{"choices":[{"delta":{"content":"lo"},"finish_reason":"length"}]}"#,
            r#"{"choices":[],"usage":{"prompt_tokens":12,"completion_tokens":2}}"#,
            "[DONE]",
        ]);
        return (200, "text/event-stream", body);
    }
    if line.starts_with("POST /v1/messages") {
        let body = [
            "event: message_start",
            r#"data: {"type":"message_start","message":{"usage":{"input_tokens":20}}}"#,
            "",
            "event: content_block_delta",
            r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Bon"}}"#,
            "",
            r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"jour"}}"#,
            "",
            r#"data: {"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":3}}"#,
            "",
            r#"data: {"type":"message_stop"}"#,
            "",
        ]
        .join("\n");
        return (200, "text/event-stream", body);
    }
    (404, "application/json", "{}".into())
}

/// A stand-in server on this computer; returns its address and what it was sent.
async fn server() -> (String, Arc<Mutex<Vec<String>>>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(vec![]));
    let s = seen.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut c, _)) = l.accept().await else {
                return;
            };
            let s = s.clone();
            tokio::spawn(async move {
                let mut buf = vec![];
                let mut chunk = [0u8; 4096];
                // Read the head, then the body by its length.
                let (head, want) = loop {
                    let n = c.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&buf[..i]).to_string();
                        let len = head
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        break (head, i + 4 + len);
                    }
                };
                while buf.len() < want {
                    let n = c.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                let body = String::from_utf8_lossy(&buf[head.len() + 4..]).to_string();
                s.lock().unwrap().push(format!("{head}\n\n{body}"));
                let (status, kind, text) = answer(&head);
                let reply = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
                    text.len()
                );
                let _ = c.write_all(reply.as_bytes()).await;
                let _ = c.shutdown().await;
            });
        }
    });
    (format!("http://127.0.0.1:{port}"), seen)
}

fn remote(kind: ServerKind, address: &str, key: Option<&str>) -> Remote {
    Remote {
        server: "Stand-in".into(),
        target: Target {
            kind,
            address: address.into(),
            key: key.map(str::to_string),
        },
        model: "model-a".into(),
        client: Arc::new(Client::default()),
    }
}

#[tokio::test]
async fn an_openai_style_server_answers_in_pieces() {
    let (address, seen) = server().await;
    let r = remote(ServerKind::Openai, &address, Some(KEY));
    assert!(r.is_local(), "a server on this computer is local");
    let mut req = LlmRequest::new(
        "chat.answer",
        vec![Message::system("Be short."), Message::user("Say hello")],
    );
    req.prefill = Some("Answer:".into());
    let p = prepare(&req);
    let pieces = Mutex::new(vec![]);
    let c = r
        .complete(&p, &|t| pieces.lock().unwrap().push(t.to_string()), &|| {
            false
        })
        .await
        .unwrap();
    assert_eq!(c.text, "Hello");
    assert_eq!(*pieces.lock().unwrap(), ["Hel", "lo"]);
    assert_eq!((c.prompt_tokens, c.completion_tokens, c.cut), (12, 2, true));
    let sent = seen.lock().unwrap().join("\n");
    assert!(sent.contains("POST /v1/chat/completions"));
    assert!(
        sent.to_ascii_lowercase()
            .contains("authorization: bearer test-key-123")
    );
    assert!(sent.contains("\"model\":\"model-a\""));
    assert!(sent.contains("Begin your answer with exactly: Answer:"));
}

#[tokio::test]
async fn anthropic_answers_in_pieces_and_continues_a_prefill() {
    let (address, seen) = server().await;
    let r = remote(ServerKind::Anthropic, &address, Some(KEY));
    let mut req = LlmRequest::new(
        "chat.answer",
        vec![
            Message::system("Be short."),
            Message::user("Greet in French"),
        ],
    );
    req.prefill = Some("Le mot: ".into());
    let c = r
        .complete(&prepare(&req), &|_| {}, &|| false)
        .await
        .unwrap();
    assert_eq!(c.text, "Bonjour");
    assert_eq!(
        (c.prompt_tokens, c.completion_tokens, c.cut),
        (20, 3, false)
    );
    let sent = seen.lock().unwrap().join("\n");
    let lower = sent.to_ascii_lowercase();
    assert!(lower.contains("x-api-key: test-key-123"));
    assert!(lower.contains("anthropic-version: 2023-06-01"));
    assert!(
        sent.contains("\"system\":"),
        "system text goes in its own field"
    );
    assert!(
        sent.contains("\"content\":\"Le mot:\""),
        "the prefill is continued, without its trailing space"
    );
}

#[tokio::test]
async fn model_lists_and_a_wrong_key() {
    let (address, _) = server().await;
    let client = Client::default();
    let t = |kind, key: Option<&str>| Target {
        kind,
        address: address.clone(),
        key: key.map(str::to_string),
    };
    assert_eq!(
        list_models(&client, &t(ServerKind::Openai, Some(KEY)))
            .await
            .unwrap(),
        ["model-a", "model-b"]
    );
    assert_eq!(
        list_models(&client, &t(ServerKind::Anthropic, Some(KEY)))
            .await
            .unwrap(),
        ["model-a", "model-b"]
    );
    assert_eq!(
        list_models(&client, &t(ServerKind::Ollama, None))
            .await
            .unwrap(),
        ["qwen3:4b"]
    );
    let e = list_models(&client, &t(ServerKind::Openai, Some("wrong")))
        .await
        .unwrap_err();
    assert_eq!(e, "HTTP 401: invalid key");
    let e = list_models(
        &client,
        &Target {
            kind: ServerKind::Openai,
            address: "http://gpu.university.example".into(),
            key: None,
        },
    )
    .await
    .unwrap_err();
    assert!(e.contains("https://"), "{e}");
}

#[tokio::test]
async fn only_requests_to_other_computers_are_reported_also_when_they_fail() {
    let (address, _) = server().await;
    let sent = Arc::new(Mutex::new(vec![]));
    let s = sent.clone();
    let client = Client::reporting(Arc::new(move |e: &Sent| s.lock().unwrap().push(e.clone())));
    client
        .send("GET", &format!("{address}/api/tags"), &[], None)
        .await
        .unwrap();
    assert_eq!(*sent.lock().unwrap(), vec![], "this computer");
    // An address that is not known as this computer; nothing listens there.
    let far = "https://[::ffff:127.0.0.1]:9/v1/models";
    assert!(client.send("GET", far, &[], None).await.is_err());
    let sent = sent.lock().unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].url.as_str(), sent[0].status), (far, 0));
}
