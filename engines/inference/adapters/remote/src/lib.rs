//! Models on a server (plan 2026-12-12 C3): one adapter for chat completions in the `OpenAI` way
//! (`OpenAI`, `vLLM`, LM Studio, university servers, `Ollama`'s `/v1`) and Anthropic's Messages API, both
//! streamed. A trailing assistant message (prefill) is continued by Anthropic; an OpenAI-style
//! server is asked to begin with it. Pictures go along only when the engine puts them in: for
//! equations, to the server the person chose for them.

pub mod http;
pub mod look;
pub mod place;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use ep_inference_contract::{LlmRequest, Message, Role, ServerKind};
use ep_inference_core::{
    BackendError, Completion, Image, InferenceBackend, IsCancelled, OnToken, PICTURE, Prepared,
    prepare,
};
use futures::future::BoxFuture;
use serde_json::{Value, json};

use crate::http::{Ask, Client, Trust};
use crate::place::{Place, parts, place};

/// A server that stops sending for this long has stopped answering.
const STALL: Duration = Duration::from_secs(120);
/// The same for a model nearby, which may read a long question or load before its first word.
const STALL_NEAR: Duration = Duration::from_mins(5);
/// How often a waiting request looks whether it was stopped.
const LOOK: Duration = Duration::from_millis(100);
/// Waits before a busy server is asked again.
const AGAIN: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(4)];
/// The least room for an answer. A model that thinks first spends its thinking from the same number.
const LEAST: u32 = 2000;
/// How long a model thinks before it answers (`OpenAI`'s name; others took it over).
const EFFORT: &str = "reasoning_effort";
/// Settings an answer can do without. Which of them a model takes is found once, when it is set up.
const OPTIONAL: [&str; 5] = [
    EFFORT,
    "temperature",
    "response_format",
    "stream_options",
    "max_tokens",
];
/// The task of [`Remote::check`].
const CHECK: &str = "check";
/// Anthropic's API version this adapter speaks.
const ANTHROPIC_VERSION: &str = "2023-06-01";

/// Where a server is and how to speak to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// What it speaks.
    pub kind: ServerKind,
    /// Its address, checked (`https://…` or `http://…`, no trailing `/`).
    pub address: String,
    /// Its key.
    pub key: Option<String>,
    /// The networks in which a server at home may be asked ([`http::NetworkMark`]).
    pub trusted: Vec<String>,
}

impl Target {
    fn ask<'a>(
        &'a self,
        method: &'a str,
        url: &'a str,
        headers: &'a [(&'a str, String)],
    ) -> Ask<'a> {
        Ask {
            method,
            url,
            headers,
            body: None,
            trust: Trust::Known(&self.trusted),
        }
    }
}

/// The address as kept: `http(s)://host[:port][/path]` without a trailing `/`.
///
/// # Errors
/// Not an HTTP address.
pub fn check_address(address: &str) -> Result<String, String> {
    Ok(parts(address)?.address())
}

/// The server runs on this computer.
#[must_use]
pub fn on_this_computer(address: &str) -> bool {
    place(address) == Place::Here
}

/// The server runs on another computer at home.
#[must_use]
pub fn at_home(address: &str) -> bool {
    matches!(place(address), Place::Home | Place::Overlay)
}

/// Why plain HTTP is refused.
pub(crate) const NOT_SECURE: &str = "a server on the internet is reached with https://";

/// Plain HTTP is only for this computer and the home network: a key or a paper never crosses the
/// internet unencrypted.
///
/// # Errors
/// Plain HTTP to the internet.
pub fn check_secure(address: &str) -> Result<(), String> {
    if place(address) == Place::Internet && !address.trim().starts_with("https://") {
        return Err(NOT_SECURE.into());
    }
    Ok(())
}

fn openai_base(address: &str) -> String {
    if address.ends_with("/v1") {
        address.to_string()
    } else {
        format!("{address}/v1")
    }
}

/// The address without the `/v1` of its OpenAI-style part.
fn root(address: &str) -> &str {
    address.strip_suffix("/v1").unwrap_or(address)
}

fn anthropic_base(address: &str) -> String {
    address.trim_end_matches("/v1").to_string()
}

fn headers(t: &Target) -> Vec<(&'static str, String)> {
    let Some(k) = t.key.as_deref().filter(|k| !k.is_empty()) else {
        return match t.kind {
            ServerKind::Anthropic => vec![("anthropic-version", ANTHROPIC_VERSION.into())],
            _ => vec![],
        };
    };
    match t.kind {
        ServerKind::Anthropic => vec![
            ("x-api-key", k.to_string()),
            ("anthropic-version", ANTHROPIC_VERSION.into()),
        ],
        _ => vec![("authorization", format!("Bearer {k}"))],
    }
}

fn said(status: u16, text: &str) -> String {
    let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let message = v
        .pointer("/error/message")
        .or_else(|| v.get("error"))
        .or_else(|| v.get("message"))
        .and_then(Value::as_str)
        .map_or_else(|| text.chars().take(200).collect(), str::to_string);
    format!("HTTP {status}: {message}")
}

const WAIT: &str = " (asks to wait ";

/// The seconds a service asked to wait, in the words of its refusal.
#[must_use]
pub fn asked_to_wait(why: &str) -> Option<u64> {
    let (_, n) = why.rsplit_once(WAIT)?;
    n.strip_suffix(" s)")?.parse().ok()
}

/// The setting an error is about, when the answer can do without it.
fn refused_setting(said: &str, sent: &Value) -> Option<&'static str> {
    let said = said
        .to_lowercase()
        .replace("json_schema", "response_format");
    OPTIONAL
        .into_iter()
        .find(|s| said.contains(s) && sent.get(s).is_some())
}

/// The server did not accept the request as it was written.
fn bad_request(said: &str) -> bool {
    said.starts_with("HTTP 400") || said.starts_with("HTTP 422")
}

/// The request without the settings a model does not take. The length of the answer keeps its
/// limit, by its newer name.
fn without(mut body: Value, leaves_out: &[String]) -> Value {
    if let Some(o) = body.as_object_mut() {
        for s in leaves_out {
            let was = o.remove(s);
            if s == "max_tokens"
                && let Some(n) = was
            {
                o.insert("max_completion_tokens".into(), n);
            }
        }
    }
    body
}

/// What a server says of its models: each with its name.
async fn models_said(client: &Client, t: &Target) -> Result<Vec<(String, Value)>, String> {
    check_secure(&t.address)?;
    let (url, list, field) = match t.kind {
        ServerKind::Ollama => (format!("{}/api/tags", t.address), "models", "name"),
        ServerKind::Openai => (format!("{}/models", openai_base(&t.address)), "data", "id"),
        ServerKind::Anthropic => (
            format!("{}/v1/models?limit=100", anthropic_base(&t.address)),
            "data",
            "id",
        ),
    };
    let res = client.send(t.ask("GET", &url, &headers(t))).await?;
    let status = res.status;
    let text = res.text().await;
    if status != 200 {
        return Err(said(status, &text));
    }
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("not a list of models: {e}"))?;
    let models = v.get(list).and_then(Value::as_array);
    Ok(models
        .into_iter()
        .flatten()
        .filter_map(|m| Some((m.get(field)?.as_str()?.to_string(), m.clone())))
        .collect())
}

/// The models a server has.
///
/// # Errors
/// The server cannot be reached or refused.
pub async fn list_models(client: &Client, t: &Target) -> Result<Vec<String>, String> {
    let mut models: Vec<String> = models_said(client, t)
        .await?
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    models.sort();
    models.dedup();
    Ok(models)
}

/// A model on a server.
#[derive(Clone)]
pub struct Remote {
    /// Name of the server, for route reasons.
    pub server: String,
    /// Where it is.
    pub target: Target,
    /// The model.
    pub model: String,
    /// Settings this model does not take (found by [`Remote::check`]).
    pub leaves_out: Vec<String>,
    /// Shared client.
    pub client: Arc<Client>,
}

impl InferenceBackend for Remote {
    fn name(&self) -> String {
        let kind = match self.target.kind {
            ServerKind::Openai => "openai",
            ServerKind::Anthropic => "anthropic",
            ServerKind::Ollama => "ollama",
        };
        format!("{kind}/{}", self.server)
    }

    fn is_local(&self) -> bool {
        on_this_computer(&self.target.address)
    }

    fn is_free(&self) -> bool {
        place(&self.target.address) != Place::Internet
    }

    fn model(&self) -> Option<String> {
        Some(self.model.clone())
    }

    fn least_room(&self) -> u32 {
        LEAST
    }

    fn complete<'a>(
        &'a self,
        req: &'a Prepared,
        on_token: OnToken<'a>,
        cancelled: IsCancelled<'a>,
    ) -> BoxFuture<'a, Result<Completion, BackendError>> {
        Box::pin(self.generate(req, on_token, cancelled))
    }
}

/// What the answer must look like, said in words (every server understands this).
fn schema_note(schema: &Value) -> String {
    format!(
        "Reply with one JSON value only, no other text and no code fence, matching this JSON Schema: {schema}"
    )
}

/// How long the answer may be. A model that thinks first spends its thinking from the same number,
/// and a server does not hold a structured answer to the lengths in its schema while it writes:
/// cut short, the answer is lost. Only what is written costs anything.
fn room(req: &Prepared) -> u32 {
    req.max_tokens.max(LEAST)
}

/// A piece of a question with pictures.
enum Piece<'a> {
    Words(&'a str),
    Picture(&'a Image),
}

/// A question cut at its pictures.
fn pieces<'a>(text: &'a str, images: &'a [Image]) -> Vec<Piece<'a>> {
    let mut left = images.iter();
    let mut out = Vec::new();
    if !text.contains(PICTURE) {
        out.extend(left.by_ref().map(Piece::Picture));
    }
    for (i, words) in text.split(PICTURE).enumerate() {
        if i > 0
            && let Some(p) = left.next()
        {
            out.push(Piece::Picture(p));
        }
        let words = words.trim();
        if !words.is_empty() {
            out.push(Piece::Words(words));
        }
    }
    out
}

fn base64(p: &Image) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(p.bytes.as_slice())
}

/// The last question of the person, where the pictures belong.
fn question(req: &Prepared) -> Option<usize> {
    let last = req.messages.iter().rposition(|m| m.role == Role::User);
    last.filter(|_| !req.images.is_empty())
}

/// The request body for an OpenAI-style server, and a beginning the answer was asked to have.
#[must_use]
pub fn openai_body(model: &str, req: &Prepared) -> (Value, Option<String>) {
    let mut messages: Vec<Value> = vec![];
    let mut begin = None;
    let last = req.messages.len().saturating_sub(1);
    for (i, m) in req.messages.iter().enumerate() {
        let role = match m.role {
            Role::System => "system",
            Role::User => "user",
            Role::Assistant if i == last => {
                begin = Some(m.content.clone());
                continue;
            }
            Role::Assistant => "assistant",
        };
        if question(req) == Some(i) {
            let content: Vec<Value> = pieces(&m.content, &req.images)
                .iter()
                .map(|p| match p {
                    Piece::Words(t) => json!({ "type": "text", "text": t }),
                    Piece::Picture(p) => json!({ "type": "image_url", "image_url": {
                        "url": format!("data:{};base64,{}", p.media_type, base64(p)),
                        "detail": "high",
                    } }),
                })
                .collect();
            messages.push(json!({ "role": role, "content": content }));
            continue;
        }
        messages.push(json!({ "role": role, "content": m.content }));
    }
    if let Some(b) = begin.as_deref().filter(|b| !b.trim().is_empty())
        && let Some(user) = messages.iter_mut().rev().find(|m| m["role"] == "user")
    {
        let text = user["content"].as_str().unwrap_or_default().to_string();
        user["content"] = json!(format!("{text}\n\nBegin your answer with exactly: {b}"));
    }
    if let Some(s) = &req.schema {
        messages.insert(0, json!({ "role": "system", "content": schema_note(s) }));
    }
    let mut body = json!({
        "model": model,
        "messages": messages,
        "max_tokens": room(req),
        "temperature": req.temperature,
        "stream": true,
        "stream_options": { "include_usage": true },
    });
    if req.quick {
        body[EFFORT] = json!("none");
    } else if !req.images.is_empty() {
        // Comparing pictures needs a little thought and the model's own temperature (spike S8).
        body[EFFORT] = json!("low");
        if let Some(b) = body.as_object_mut() {
            b.remove("temperature");
        }
    }
    if let Some(s) = &req.schema {
        body["response_format"] = json!({
            "type": "json_schema",
            "json_schema": { "name": "answer", "schema": s, "strict": false }
        });
    }
    (body, begin)
}

/// The request body for Anthropic's Messages API (a trailing assistant message is continued).
#[must_use]
pub fn anthropic_body(model: &str, req: &Prepared) -> Value {
    let mut system: Vec<String> = req
        .messages
        .iter()
        .filter(|m| m.role == Role::System)
        .map(|m| m.content.clone())
        .collect();
    if let Some(s) = &req.schema {
        system.push(schema_note(s));
    }
    let messages: Vec<Value> = req
        .messages
        .iter()
        .enumerate()
        .filter(|(_, m)| m.role != Role::System)
        .map(|(i, m)| {
            let role = if m.role == Role::User {
                "user"
            } else {
                "assistant"
            };
            if question(req) == Some(i) {
                let content: Vec<Value> = pieces(&m.content, &req.images)
                    .iter()
                    .map(|p| match p {
                        Piece::Words(t) => json!({ "type": "text", "text": t }),
                        Piece::Picture(p) => json!({ "type": "image", "source": {
                            "type": "base64", "media_type": p.media_type, "data": base64(p),
                        } }),
                    })
                    .collect();
                return json!({ "role": role, "content": content });
            }
            // The API refuses a final assistant message that ends with white space.
            json!({ "role": role, "content": m.content.trim_end() })
        })
        .collect();
    let mut body = json!({
        "model": model,
        "messages": messages,
        "max_tokens": room(req),
        "temperature": req.temperature.clamp(0.0, 1.0),
        "stream": true,
    });
    if !system.is_empty() {
        body["system"] = json!(system.join("\n\n"));
    }
    body
}

/// What was read of an answer.
#[derive(Debug, Default)]
pub struct Answer {
    /// So far.
    pub done: Completion,
    /// The server said what went wrong after it had begun to answer.
    pub error: Option<String>,
}

fn count(v: Option<&Value>) -> u32 {
    v.and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(0)
}

/// One event of an OpenAI-style stream; true at its end.
pub fn openai_event(data: &str, out: &mut Answer, on_token: OnToken<'_>) -> bool {
    if data == "[DONE]" {
        return true;
    }
    let Ok(ev) = serde_json::from_str::<Value>(data) else {
        return false;
    };
    if let Some(e) = ev.get("error").filter(|e| !e.is_null()) {
        let m = e.get("message").and_then(Value::as_str).unwrap_or("error");
        out.error = Some(m.chars().take(300).collect());
        return true;
    }
    let d = &mut out.done;
    if ev
        .pointer("/choices/0/finish_reason")
        .and_then(Value::as_str)
        == Some("length")
    {
        d.cut = true;
    }
    if let Some(piece) = ev
        .pointer("/choices/0/delta/content")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
    {
        on_token(piece);
        d.text.push_str(piece);
    }
    if let Some(u) = ev.get("usage").filter(|u| u.is_object()) {
        d.prompt_tokens = count(u.get("prompt_tokens"));
        d.completion_tokens = count(u.get("completion_tokens"));
    }
    false
}

/// One event of an Anthropic stream; true at its end.
pub fn anthropic_event(data: &str, out: &mut Answer, on_token: OnToken<'_>) -> bool {
    let Ok(ev) = serde_json::from_str::<Value>(data) else {
        return false;
    };
    let d = &mut out.done;
    match ev.get("type").and_then(Value::as_str) {
        Some("message_start") => {
            d.prompt_tokens = count(ev.pointer("/message/usage/input_tokens"));
        }
        Some("content_block_delta") => {
            if let Some(piece) = ev
                .pointer("/delta/text")
                .and_then(Value::as_str)
                .filter(|p| !p.is_empty())
            {
                on_token(piece);
                d.text.push_str(piece);
            }
        }
        Some("message_delta") => {
            if ev.pointer("/delta/stop_reason").and_then(Value::as_str) == Some("max_tokens") {
                d.cut = true;
            }
            d.completion_tokens = count(ev.pointer("/usage/output_tokens"));
        }
        Some("message_stop") => return true,
        Some("error") => {
            let m = ev
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("error");
            out.error = Some(m.chars().take(300).collect());
            return true;
        }
        _ => {}
    }
    false
}

/// A JSON answer without a code fence around it.
#[must_use]
pub fn unfenced(text: &str) -> String {
    let t = text.trim();
    let Some(rest) = t.strip_prefix("```") else {
        return text.to_string();
    };
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    rest.trim_end().trim_end_matches("```").trim().to_string()
}

/// The answer without the beginning it was asked to have; nothing when it did not get past it.
fn after_begin<'t>(text: &'t str, begin: &str) -> Option<&'t str> {
    let t = text.trim_start();
    if begin.starts_with(t.trim_end()) {
        return Some("");
    }
    t.strip_prefix(begin)
}

/// Why there is no answer.
enum NoAnswer {
    /// The server had accepted the question; then it said it failed, or the connection broke.
    Broke(String),
    /// Anything else: asking again would not help.
    Other(BackendError),
}

impl From<BackendError> for NoAnswer {
    fn from(e: BackendError) -> Self {
        Self::Other(e)
    }
}

impl From<NoAnswer> for BackendError {
    fn from(e: NoAnswer) -> Self {
        match e {
            NoAnswer::Broke(why) => Self::Failed(why),
            NoAnswer::Other(e) => e,
        }
    }
}

impl Remote {
    /// The body to send, a beginning the answer was asked to have, and the address.
    fn request(&self, req: &Prepared) -> (Value, Option<String>, String) {
        let (body, begin, url) = if self.target.kind == ServerKind::Anthropic {
            let url = format!("{}/v1/messages", anthropic_base(&self.target.address));
            (anthropic_body(&self.model, req), None, url)
        } else {
            let (b, begin) = openai_body(&self.model, req);
            let url = format!("{}/chat/completions", openai_base(&self.target.address));
            (b, begin, url)
        };
        (without(body, &self.leaves_out), begin, url)
    }

    /// Whether the request says how long to think.
    fn sends_effort(&self, req: &Prepared) -> bool {
        self.request(req).0.get(EFFORT).is_some()
    }

    /// Ask one short question with every setting the app uses, and leave out those the model says
    /// it does not take, until it answers. `leaves_out` then holds what was found.
    ///
    /// # Errors
    /// It cannot be reached, refused, or did not answer.
    pub async fn check(&mut self) -> Result<(), String> {
        self.leaves_out.clear();
        let mut req = LlmRequest::new(CHECK, vec![Message::user("Is water wet? Reply in JSON.")]);
        req.schema = Some(json!({
            "type": "object",
            "properties": { "yes": { "type": "boolean" } },
            "required": ["yes"]
        }));
        req.limits.temperature = 0.2;
        req.quick = true;
        let req = prepare(&req);
        loop {
            let why = match self.generate(&req, &|_| {}, &|| false).await {
                Ok(_) => return Ok(()),
                Err(BackendError::Failed(why)) => why,
                Err(e) => return Err(e.to_string()),
            };
            // Anthropic's `max_tokens` has no other name.
            let refused = refused_setting(&why, &self.request(&req).0)
                .filter(|s| *s != "max_tokens" || self.target.kind != ServerKind::Anthropic);
            // Some refuse how long to think without naming it: the least needed goes first.
            let refused = refused
                .or_else(|| (bad_request(&why) && self.sends_effort(&req)).then_some(EFFORT));
            match refused {
                Some(s) => self.leaves_out.push(s.into()),
                None => return Err(why),
            }
        }
    }

    /// How many tokens the model reads, when its server says so. A program nearby is asked for what
    /// it loaded the model with, which is often less than the model could read.
    pub async fn context(&self) -> Option<u32> {
        if self.is_free()
            && let Some(n) = self.loaded_context().await
        {
            return Some(n);
        }
        self.listed_context().await
    }

    /// As llama-server (`/props`), LM Studio (`/api/v1/models`, before `/api/v0/models`) and Ollama
    /// (`/api/ps`) say it.
    async fn loaded_context(&self) -> Option<u32> {
        let root = root(&self.target.address);
        let of_model = |list: &Value, name: &str, field: &str| {
            let models = list.as_array()?;
            let m = models.iter().find(|m| m[name] == self.model.as_str())?;
            m[field].as_u64()
        };
        let n = if self.target.kind == ServerKind::Ollama {
            let v = self.said_at(&format!("{root}/api/ps")).await?;
            of_model(&v["models"], "name", "context_length")
        } else if let Some(v) = self.said_at(&format!("{root}/props")).await
            && let Some(n) = v["default_generation_settings"]["n_ctx"].as_u64()
        {
            Some(n)
        } else {
            if let Some(v) = self.said_at(&format!("{root}/api/v1/models")).await {
                let loaded = v["models"].as_array().into_iter().flatten().find_map(|m| {
                    let one = m["loaded_instances"].as_array()?.iter().find(|i| {
                        m["key"] == self.model.as_str() || i["id"] == self.model.as_str()
                    })?;
                    one["config"]["context_length"].as_u64()
                });
                if let Some(n) = loaded {
                    return u32::try_from(n).ok().filter(|n| *n > 0);
                }
            }
            let v = self.said_at(&format!("{root}/api/v0/models")).await?;
            of_model(&v["data"], "id", "loaded_context_length")
        };
        n.and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0)
    }

    async fn said_at(&self, url: &str) -> Option<Value> {
        let headers = headers(&self.target);
        let ask = self.target.ask("GET", url, &headers);
        let res = self.client.send(ask).await.ok()?;
        if res.status != 200 {
            return None;
        }
        serde_json::from_str(&res.text().await).ok()
    }

    /// As `vLLM`, `OpenRouter` and others say it in their list of models, each by its own name.
    async fn listed_context(&self) -> Option<u32> {
        let models = models_said(&self.client, &self.target).await.ok()?;
        let (_, said) = models.into_iter().find(|(name, _)| *name == self.model)?;
        [
            "max_model_len",
            "loaded_context_length",
            "context_length",
            "context_window",
            "max_input_tokens",
        ]
        .iter()
        .find_map(|k| said.get(k)?.as_u64())
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0)
    }

    /// Ask until the answer begins: a little later when the server is busy.
    async fn begin(
        &self,
        url: &str,
        body: &Value,
        cancelled: IsCancelled<'_>,
    ) -> Result<http::Response, BackendError> {
        let bytes = serde_json::to_vec(body).map_err(|e| BackendError::Failed(e.to_string()))?;
        let mut waits = AGAIN.into_iter();
        loop {
            if cancelled() {
                return Err(BackendError::Cancelled);
            }
            let headers = headers(&self.target);
            let ask = Ask {
                body: Some(bytes.clone()),
                ..self.target.ask("POST", url, &headers)
            };
            let mut asked = std::pin::pin!(self.client.send(ask));
            // A model may be loaded first, which takes minutes: the person can stop it.
            let res = loop {
                match tokio::time::timeout(LOOK, asked.as_mut()).await {
                    Ok(r) => break r.map_err(BackendError::Failed)?,
                    Err(_) if cancelled() => return Err(BackendError::Cancelled),
                    Err(_) => {}
                }
            };
            let (status, wait) = (res.status, res.wait);
            if status == 200 {
                return Ok(res);
            }
            let mut why = said(status, &res.text().await);
            if let Some(n) = wait.filter(|_| matches!(status, 429 | 503 | 529)) {
                why = format!("{why}{WAIT}{n} s)");
            }
            match waits.next() {
                // A gateway may hide a refused setting behind such a status: waiting does not help.
                Some(w)
                    if matches!(status, 429 | 502 | 503 | 504 | 529)
                        && refused_setting(&why, body).is_none() =>
                {
                    tokio::time::sleep(w).await;
                }
                None if matches!(status, 429 | 503 | 529) => return Err(BackendError::Busy(why)),
                _ => return Err(BackendError::Failed(why)),
            }
        }
    }

    /// The answer. An answer that breaks off before its first word is asked for once more; after
    /// that the reader has seen a part of it, and a second answer would not go on from there.
    async fn generate(
        &self,
        req: &Prepared,
        on_token: OnToken<'_>,
        cancelled: IsCancelled<'_>,
    ) -> Result<Completion, BackendError> {
        let begun = AtomicBool::new(false);
        let seen = |piece: &str| {
            begun.store(true, Ordering::Relaxed);
            on_token(piece);
        };
        let mut said = self.once(req, &seen, cancelled).await;
        // A server set up before `quick` was sent was never asked whether it takes it.
        if let Err(NoAnswer::Other(BackendError::Failed(why))) = &said
            && req.task != CHECK
            && bad_request(why)
            && self.sends_effort(req)
        {
            let mut plain = self.clone();
            plain.leaves_out.push(EFFORT.into());
            said = plain.once(req, &seen, cancelled).await;
        }
        match said {
            Err(NoAnswer::Broke(why))
                if !begun.load(Ordering::Relaxed)
                    && refused_setting(&why, &self.request(req).0).is_none() =>
            {
                tokio::time::sleep(AGAIN[0]).await;
                Ok(self.once(req, &seen, cancelled).await?)
            }
            said => Ok(said?),
        }
    }

    async fn once(
        &self,
        req: &Prepared,
        on_token: OnToken<'_>,
        cancelled: IsCancelled<'_>,
    ) -> Result<Completion, NoAnswer> {
        check_secure(&self.target.address).map_err(BackendError::Failed)?;
        let anthropic = self.target.kind == ServerKind::Anthropic;
        let (body, begin, url) = self.request(req);
        let mut res = self.begin(&url, &body, cancelled).await?;
        let begin = begin
            .map(|b| b.trim().to_string())
            .filter(|b| !b.is_empty());
        // The reader has the beginning already: it is not streamed again.
        let held = Mutex::new(begin.as_ref().map(|_| String::new()));
        let fresh = |piece: &str| {
            let mut held = held.lock().unwrap_or_else(PoisonError::into_inner);
            let (Some(so_far), Some(b)) = (held.as_mut(), begin.as_deref()) else {
                return on_token(piece);
            };
            so_far.push_str(piece);
            let rest = match after_begin(so_far, b) {
                Some("") => return,
                Some(rest) => rest.to_string(),
                None => std::mem::take(so_far),
            };
            *held = None;
            on_token(&rest);
        };
        let on_token: OnToken<'_> = &fresh;
        let mut out = Answer::default();
        let mut pending: Vec<u8> = Vec::new();
        let mut heard = Instant::now();
        let event = |line: &str, out: &mut Answer| {
            let Some(data) = line.trim().strip_prefix("data:") else {
                return false;
            };
            if anthropic {
                anthropic_event(data.trim(), out, on_token)
            } else {
                openai_event(data.trim(), out, on_token)
            }
        };
        let stall = if self.is_free() { STALL_NEAR } else { STALL };
        let mut ended = false;
        'read: loop {
            if cancelled() {
                return Err(BackendError::Cancelled.into());
            }
            let next = tokio::time::timeout(LOOK, res.next()).await;
            let piece = match next {
                Err(_) if heard.elapsed() > stall => {
                    return Err(BackendError::Failed("the server stopped answering".into()).into());
                }
                Err(_) => continue,
                Ok(Err(e)) => return Err(NoAnswer::Broke(e)),
                Ok(Ok(None)) => break,
                Ok(Ok(Some(b))) => b,
            };
            heard = Instant::now();
            pending.extend_from_slice(&piece);
            while let Some(i) = pending.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = pending.drain(..=i).collect();
                if event(&String::from_utf8_lossy(&line), &mut out) {
                    ended = true;
                    break 'read;
                }
            }
        }
        ended |= event(&String::from_utf8_lossy(&pending), &mut out);
        if let Some(e) = out.error.take() {
            return Err(NoAnswer::Broke(e));
        }
        if !ended && out.done.text.is_empty() {
            return Err(NoAnswer::Broke(
                "the server broke off before it answered".into(),
            ));
        }
        let mut done = out.done;
        if let Some(b) = begin.as_deref()
            && let Some(rest) = after_begin(&done.text, b)
        {
            done.text = rest.to_string();
        }
        if req.schema.is_some() {
            done.text = unfenced(&done.text);
        }
        Ok(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(
            check_address(" https://api.example.com/ ").unwrap(),
            "https://api.example.com"
        );
        assert!(check_address("api.example.com").is_err());
        assert!(check_address("https://").is_err());
        assert!(on_this_computer("http://localhost:11434"));
        assert!(on_this_computer("http://127.0.0.1:8080/v1"));
        assert!(on_this_computer("http://[::1]:1234"));
        assert!(!on_this_computer("https://localhost.example.org"));
        assert!(!on_this_computer("http://127.example.com"));
        assert!(!on_this_computer("https://api.anthropic.com"));
        assert!(check_secure("http://127.example.com").is_err());
        assert!(check_secure("http://192.168.1.20:11434").is_ok());
        assert!(at_home("http://192.168.1.20:11434") && !at_home("http://localhost"));
        assert!(check_secure("http://gpu.university.example").is_err());
        assert!(check_secure("http://localhost:1234").is_ok());
        assert_eq!(
            openai_base("http://localhost:1234/v1"),
            "http://localhost:1234/v1"
        );
        assert_eq!(
            openai_base("https://api.openai.com"),
            "https://api.openai.com/v1"
        );
    }

    #[test]
    fn a_fenced_json_answer_is_unfenced() {
        assert_eq!(unfenced("```json\n{\"a\": 1}\n```"), "{\"a\": 1}");
        assert_eq!(unfenced("{\"a\": 1}"), "{\"a\": 1}");
    }
}
