//! The adapter against a stand-in server with recorded answers (CI never calls a live service):
//! OpenAI-style and Anthropic streams, model lists, keys sent the right way, errors said plainly.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use ep_inference_contract::{LlmRequest, Message, ServerKind};
use ep_inference_core::{InferenceBackend, prepare};
use ep_inference_remote::http::{Ask, Client, Sent, Trust};
use ep_inference_remote::{
    Answer, Remote, Target, anthropic_body, anthropic_event, list_models, openai_body, openai_event,
};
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
        let body = r#"{"data":[{"id":"model-b"},{"id":"model-a","context_length":64000}]}"#;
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
        if head.contains("model-no-effort") && head.contains("reasoning_effort") {
            let e = r#"{"error":{"message":"extra inputs are not permitted"}}"#;
            return (400, "application/json", e.into());
        }
        if head.contains("model-strict") {
            for s in ["temperature", "response_format", "max_tokens"] {
                if head.contains(&format!("\"{s}\":")) {
                    let e = format!(r#"{{"error":{{"message":"Unsupported parameter: '{s}'"}}}}"#);
                    return (400, "application/json", e);
                }
            }
        }
        if head.contains("model-thinks") {
            let room = head
                .split_once("\"max_tokens\":")
                .and_then(|(_, r)| r.split([',', '}']).next()?.parse::<u32>().ok())
                .unwrap_or(0);
            let said = if room < 210 {
                r#"{"choices":[{"delta":{"content":""},"finish_reason":"length"}]}"#
            } else {
                r#"{"choices":[{"delta":{"content":"A thought through text."},"finish_reason":"stop"}]}"#
            };
            return (200, "text/event-stream", sse(&[said, "[DONE]"]));
        }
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

/// What a server that fails while it answers has said by then.
fn breaks(asked: &str, time: usize) -> Option<String> {
    let failed = r#"{"error":{"message":"upstream stream failed"}}"#;
    if asked.contains("model-fails-late") {
        let piece = r#"{"choices":[{"delta":{"content":"Hel"}}]}"#;
        return Some(sse(&[piece, failed]));
    }
    let once = asked.contains("model-fails-once") && time == 1;
    if once || asked.contains("model-fails-always") {
        return Some(sse(&[failed]));
    }
    (asked.contains("model-hangs-up") && time == 1).then(String::new)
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
                let whole = format!("{head}\n\n{body}");
                let before = {
                    let mut s = s.lock().unwrap();
                    s.push(whole.clone());
                    s.len()
                };
                let (status, kind, text) = if whole.contains("model-busy") && before == 1 {
                    (
                        429,
                        "application/json",
                        r#"{"error":{"message":"busy"}}"#.into(),
                    )
                } else if let Some(broken) = breaks(&whole, before) {
                    (200, "text/event-stream", broken)
                } else {
                    answer(&whole)
                };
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
            trusted: vec![],
        },
        model: "model-a".into(),
        leaves_out: vec![],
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
async fn the_check_finds_what_a_model_takes_and_requests_then_send_only_that() {
    let (address, seen) = server().await;
    let mut r = remote(ServerKind::Openai, &address, Some(KEY));
    r.model = "model-strict".into();
    r.check().await.unwrap();
    assert_eq!(
        r.leaves_out,
        ["temperature", "response_format", "max_tokens"]
    );
    // Once for each of the three settings, then the answer.
    assert_eq!(seen.lock().unwrap().len(), 4);
    let mut req = LlmRequest::new("chat.answered", vec![Message::user("Say hello")]);
    req.schema = Some(serde_json::json!({ "type": "object" }));
    let c = r.complete(&prepare(&req), &|_| {}, &|| false).await;
    assert_eq!(c.unwrap().text, "Hello");
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 5, "asked once: nothing is tried out any more");
    assert!(
        seen[4].contains("\"max_completion_tokens\":"),
        "the limit stays"
    );
    assert!(
        seen[4].contains("JSON Schema"),
        "the form is still said in words"
    );
}

#[tokio::test]
async fn the_check_of_a_model_that_takes_all_leaves_nothing_out_and_a_wrong_key_is_said() {
    let (address, seen) = server().await;
    let mut r = remote(ServerKind::Openai, &address, Some(KEY));
    r.check().await.unwrap();
    assert!(r.leaves_out.is_empty() && seen.lock().unwrap().len() == 1);
    let mut r = remote(ServerKind::Openai, &address, Some("wrong"));
    assert_eq!(r.check().await.unwrap_err(), "HTTP 401: invalid key");
}

#[test]
fn every_answer_has_room_on_a_server() {
    let mut req = LlmRequest::new("chat.step", vec![Message::user("Hi")]);
    req.limits.max_tokens = 200;
    let sent = |req: &LlmRequest| {
        let p = prepare(req);
        [openai_body("m", &p).0, anthropic_body("m", &p)].map(|b| b["max_tokens"].as_u64())
    };
    assert_eq!(sent(&req), [Some(2000); 2]);
    req.schema = Some(serde_json::json!({ "type": "object" }));
    assert_eq!(sent(&req), [Some(2000); 2]);
    req.limits.max_tokens = 3000;
    assert_eq!(sent(&req), [Some(3000); 2]);
}

/// A draft is wanted at once: the model is asked not to think first. A server that does not take
/// the setting is asked without it, also when it was set up before the setting was sent.
#[tokio::test]
async fn a_quick_answer_is_asked_without_thinking() {
    let (address, seen) = server().await;
    let mut r = remote(ServerKind::Openai, &address, Some(KEY));
    let mut req = LlmRequest::new("explain.table", vec![Message::user("Explain")]);
    let ask = async |r: &Remote, req: &LlmRequest| {
        r.complete(&prepare(req), &|_| {}, &|| false).await.unwrap()
    };
    ask(&r, &req).await;
    req.quick = true;
    ask(&r, &req).await;
    let sent = seen.lock().unwrap().clone();
    assert!(!sent[0].contains("reasoning_effort"));
    assert!(sent[1].contains("\"reasoning_effort\":\"none\""));

    r.model = "model-no-effort".into();
    assert_eq!(ask(&r, &req).await.text, "Hello");
    assert_eq!(seen.lock().unwrap().len(), 4, "refused, then answered");
    r.check().await.unwrap();
    assert_eq!(r.leaves_out, ["reasoning_effort"]);
    ask(&r, &req).await;
    assert_eq!(seen.lock().unwrap().len(), 7, "not tried any more");
}

/// The model thinks for 200 tokens before its first word: a limit of 80 would leave it nothing.
#[tokio::test]
async fn thinking_does_not_eat_the_answer() {
    let (address, _) = server().await;
    let mut r = remote(ServerKind::Openai, &address, Some(KEY));
    r.model = "model-thinks".into();
    let mut req = LlmRequest::new("notes.continue", vec![Message::user("Go on")]);
    req.limits.max_tokens = 80;
    let c = r
        .complete(&prepare(&req), &|_| {}, &|| false)
        .await
        .unwrap();
    assert_eq!((c.text.as_str(), c.cut), ("A thought through text.", false));
}

/// A server cuts its answer where it likes: before a space, after it, or at a space alone.
#[test]
fn pieces_are_joined_with_their_spaces() {
    let whole = "The strike price is fixed.\n\n- One  two";
    for pieces in [
        vec![
            "The",
            " strike",
            " price is",
            " ",
            "fixed.",
            "\n\n",
            "- One ",
            " two",
        ],
        vec![
            "The ",
            "strike ",
            "price ",
            "is fixed.\n",
            "\n- ",
            "One  two",
        ],
        whole.split_inclusive(' ').collect(),
    ] {
        for openai in [true, false] {
            let (mut out, seen) = (Answer::default(), Mutex::new(String::new()));
            let on_token = |t: &str| seen.lock().unwrap().push_str(t);
            for p in &pieces {
                if openai {
                    let data = serde_json::json!({ "choices": [{ "delta": { "content": p } }] });
                    openai_event(&data.to_string(), &mut out, &on_token);
                } else {
                    let data = serde_json::json!({ "type": "content_block_delta", "delta": { "text": p } });
                    anthropic_event(&data.to_string(), &mut out, &on_token);
                }
            }
            assert_eq!(out.done.text, whole, "{openai}: {pieces:?}");
            assert_eq!(*seen.lock().unwrap(), whole, "{openai}: {pieces:?}");
        }
    }
}

/// "Table 3 gives" is shown before the model is asked: it is not streamed again, and alone it is
/// an empty answer.
#[tokio::test]
async fn the_beginning_is_neither_repeated_nor_an_answer() {
    let (address, _) = server().await;
    let mut r = remote(ServerKind::Openai, &address, Some(KEY));
    for (begin, text) in [
        ("Hel", "lo"),
        ("Hello", ""),
        ("Hello there", ""),
        ("X", "Hello"),
    ] {
        let mut req = LlmRequest::new("explain.table", vec![Message::user("Explain")]);
        req.prefill = Some(begin.into());
        let pieces = Mutex::new(String::new());
        let c = r
            .complete(
                &prepare(&req),
                &|t| pieces.lock().unwrap().push_str(t),
                &|| false,
            )
            .await
            .unwrap();
        assert_eq!(c.text, text, "{begin}");
        assert_eq!(*pieces.lock().unwrap(), text, "{begin}");
    }
    assert_eq!(r.context().await, Some(64_000));
    r.model = "model-b".into();
    assert_eq!(r.context().await, None, "its server does not say");
}

#[tokio::test]
async fn a_busy_server_is_asked_again() {
    let (address, seen) = server().await;
    let mut r = remote(ServerKind::Openai, &address, Some(KEY));
    r.model = "model-busy".into();
    let p = prepare(&LlmRequest::new("chat.answer", vec![Message::user("Hi")]));
    let c = r.complete(&p, &|_| {}, &|| false).await.unwrap();
    assert_eq!((c.text.as_str(), seen.lock().unwrap().len()), ("Hello", 2));
}

#[tokio::test]
async fn an_answer_that_breaks_off_before_its_first_word_is_asked_for_once_more() {
    let p = prepare(&LlmRequest::new("chat.answer", vec![Message::user("Hi")]));
    let ask = async |model: &str| {
        let (address, seen) = server().await;
        let mut r = remote(ServerKind::Openai, &address, Some(KEY));
        r.model = model.into();
        let shown = Mutex::new(String::new());
        let said = r
            .complete(&p, &|t| shown.lock().unwrap().push_str(t), &|| false)
            .await
            .map(|c| c.text)
            .map_err(|e| e.to_string());
        let times = seen.lock().unwrap().len();
        (said, shown.into_inner().unwrap(), times)
    };
    for model in ["model-fails-once", "model-hangs-up"] {
        let whole = (Ok("Hello".to_string()), "Hello".to_string(), 2);
        assert_eq!(ask(model).await, whole, "{model}");
    }
    let (said, _, times) = ask("model-fails-always").await;
    assert!(said.unwrap_err().contains("upstream stream failed") && times == 2);
    // Its beginning was shown already: a second answer would not go on from there.
    let (said, shown, times) = ask("model-fails-late").await;
    assert!(said.is_err());
    assert_eq!((shown.as_str(), times), ("Hel", 1));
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
        trusted: vec![],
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
            trusted: vec![],
        },
    )
    .await
    .unwrap_err();
    assert!(e.contains("https://"), "{e}");
}

fn get(url: &str) -> Ask<'_> {
    Ask {
        method: "GET",
        url,
        headers: &[],
        body: None,
        trust: Trust::Known(&[]),
    }
}

#[tokio::test]
async fn only_requests_to_other_computers_are_reported_also_when_they_fail() {
    let (address, _) = server().await;
    let sent = Arc::new(Mutex::new(vec![]));
    let s = sent.clone();
    let client = Client::reporting(Arc::new(move |e: &Sent| s.lock().unwrap().push(e.clone())));
    client
        .send(get(&format!("{address}/api/tags")))
        .await
        .unwrap();
    assert_eq!(*sent.lock().unwrap(), vec![], "this computer");
    // An address that is not known as this computer; nothing listens there.
    let far = "https://127.0.0.1.invalid:9/v1/models";
    assert!(client.send(get(far)).await.is_err());
    let sent = sent.lock().unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].url.as_str(), sent[0].status), (far, 0));
}

/// `EP_API_BASE=… EP_API_KEY=… EP_API_MODEL="a|b" cargo test -p ep-inference-remote live -- --ignored --nocapture`
#[tokio::test]
#[ignore = "asks a real server (EP_API_BASE, EP_API_KEY, EP_API_MODEL)"]
async fn live_models_answer_whatever_settings_they_take() {
    let set = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    let (Some(address), Some(key), Some(models)) =
        (set("EP_API_BASE"), set("EP_API_KEY"), set("EP_API_MODEL"))
    else {
        eprintln!("skipped: no server is set");
        return;
    };
    let mut r = remote(ServerKind::Openai, address.trim(), Some(key.trim()));
    let mut req = LlmRequest::new(
        "chat.answered",
        vec![Message::user("Is water made of hydrogen and oxygen?")],
    );
    req.schema = Some(serde_json::json!({
        "type": "object",
        "properties": { "yes": { "type": "boolean" } },
        "required": ["yes"]
    }));
    let p = prepare(&req);
    let mut failed = 0;
    for m in models.split('|') {
        r.model = m.into();
        let t0 = std::time::Instant::now();
        let found = r.check().await;
        println!(
            "{m} check {found:?} {} ms, without {:?}",
            t0.elapsed().as_millis(),
            r.leaves_out
        );
        for _ in 0..2 {
            let t0 = std::time::Instant::now();
            let c = r.complete(&p, &|_| {}, &|| false).await;
            let ok = c.as_ref().is_ok_and(|c| {
                serde_json::from_str::<serde_json::Value>(&c.text).is_ok_and(|v| v["yes"] == true)
            });
            failed += usize::from(!ok);
            println!("{m} {ok} {} ms {c:?}", t0.elapsed().as_millis());
        }
    }
    assert_eq!(failed, 0);
}

/// Pictures stand where the question marks them, in both dialects.
#[tokio::test]
async fn a_question_shows_its_pictures_where_it_marks_them() {
    use ep_inference_core::{Image, PICTURE};
    let png = |b: &[u8]| Image {
        media_type: "image/png".into(),
        bytes: Arc::new(b.to_vec()),
    };
    let text = format!("The print:\n{PICTURE}\nOurs:\n{PICTURE}\nWhich?");
    let mut p = prepare(&LlmRequest::new(
        "equations",
        vec![Message::system("Compare"), Message::user(text)],
    ));
    p.images = vec![png(b"one"), png(b"two")];
    let (body, _) = ep_inference_remote::openai_body("m", &p);
    let parts = &body["messages"][1]["content"];
    assert_eq!(parts.as_array().unwrap().len(), 5);
    assert_eq!(parts[0]["text"], "The print:");
    assert_eq!(parts[1]["image_url"]["url"], "data:image/png;base64,b25l");
    assert_eq!(parts[3]["image_url"]["url"], "data:image/png;base64,dHdv");
    assert_eq!(body["reasoning_effort"], "low");
    assert!(body.get("temperature").is_none());
    let body = ep_inference_remote::anthropic_body("m", &p);
    let parts = &body["messages"][0]["content"];
    assert_eq!(parts[1]["source"]["data"], "b25l");
    assert_eq!(parts[4]["text"], "Which?");

    // One that does not take "how long to think" is asked without it.
    let (address, seen) = server().await;
    let mut r = remote(ServerKind::Openai, &address, Some(KEY));
    r.model = "model-no-effort".into();
    let c = r.complete(&p, &|_| {}, &|| false).await.unwrap();
    assert_eq!(c.text, "Hello");
    let sent = seen.lock().unwrap().clone();
    assert!(sent[0].contains("\"reasoning_effort\":\"low\""));
    assert!(!sent[1].contains("reasoning_effort") && sent[1].contains("b25l"));
}
