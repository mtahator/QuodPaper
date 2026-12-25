//! `LlamaCppSidecar`: the local model runtime (ADR-005). A pinned `llama-server` build runs as
//! a child process bound to 127.0.0.1 on a free port with a per-launch key; the engine talks to
//! its OpenAI-compatible API (streamed chat, prefill by a trailing assistant message, JSON
//! Schema). The sidecar is treated as hostile-until-proven: its output is parsed defensively
//! and size-limited, and it is restarted once when it stops answering.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use base64::Engine as _;
use ep_inference_contract::Role;
use ep_inference_core::{
    BackendError, Completion, Image, InferenceBackend, IsCancelled, OnToken, Prepared,
};
use futures::future::BoxFuture;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ep_os::{ChildProcess, ProcessSpawner, ProcessSpec};
use tokio::sync::Mutex;

pub mod devices;
pub mod http;

/// How long a model may take to load.
const START_LIMIT: Duration = Duration::from_secs(75);
/// How long the server may write nothing before it counts as stuck (reading a long text on a slow
/// processor takes a while; a stuck graphics driver never ends).
const STALL: Duration = Duration::from_secs(150);
/// Memory for texts read before (the server's own limit is 8 GB).
const PROMPT_CACHE_MIB: &str = "512";

/// What to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// `llama-server` executable.
    pub exe: PathBuf,
    /// GGUF model file.
    pub model: PathBuf,
    /// The part that looks at pictures (GGUF), when pictures are to be read.
    pub mmproj: Option<PathBuf>,
    /// That part runs on the processor (the graphics memory is too small).
    pub mmproj_on_cpu: bool,
    /// Model id reported in answers.
    pub model_id: String,
    /// Context length.
    pub context: u32,
    /// Layers on the GPU (0 for the CPU build); llama.cpp chooses when missing (large models).
    pub gpu_layers: Option<u32>,
    /// Graphics card (`-dev`), when more than one is there.
    pub device: Option<String>,
    /// 8-bit cache: half the memory, as good (a model that cannot do it is started without).
    pub compact: bool,
    /// Backend name for route reasons (`cuda`, `vulkan`, `cpu`).
    pub backend: String,
    /// The server's own log (otherwise discarded).
    pub log_file: Option<PathBuf>,
    /// An embedding model: started with `--embeddings --pooling mean`, asked through
    /// [`LlamaCppSidecar::embed`] only.
    pub embedding: bool,
}

struct Running {
    child: Box<dyn ChildProcess>,
    port: u16,
    key: String,
}

/// The sidecar. Started on first use (or by [`LlamaCppSidecar::start`]).
pub struct LlamaCppSidecar {
    config: Config,
    spawner: Arc<dyn ProcessSpawner>,
    running: Mutex<Option<Running>>,
    /// Ended on purpose: only [`LlamaCppSidecar::start`] starts it again. Changed while `running` is
    /// locked.
    stopped: AtomicBool,
}

impl LlamaCppSidecar {
    /// A sidecar for `config` (not started). `spawner` ties the child to the app's lifetime
    /// (a kill-on-close Job Object on Windows, ADR-009).
    #[must_use]
    pub fn new(config: Config, spawner: Arc<dyn ProcessSpawner>) -> Self {
        Self {
            config,
            spawner,
            running: Mutex::new(None),
            stopped: AtomicBool::new(false),
        }
    }

    /// The configuration.
    #[must_use]
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Start it (if not running) and wait until it answers. Returns the time taken.
    ///
    /// # Errors
    /// The build or model is missing, or it did not become ready.
    pub async fn start(&self) -> Result<Duration, BackendError> {
        let mut g = self.running.lock().await;
        self.stopped.store(false, Ordering::SeqCst);
        self.ensure(&mut g).await
    }

    /// Stop it. A question that comes later fails; it does not start the model again, which would
    /// take the memory of the one that came in its place.
    pub async fn stop(&self) {
        let mut g = self.running.lock().await;
        self.stopped.store(true, Ordering::SeqCst);
        if let Some(mut r) = g.take() {
            let _ = r.child.kill();
        }
    }

    /// Whether the child has ended. A broken connection can be seen a moment before the end of
    /// the process, so it is given a moment.
    async fn has_ended(&self) -> bool {
        for _ in 0..10 {
            if !self.is_running().await {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        false
    }

    /// Whether the child is alive.
    pub async fn is_running(&self) -> bool {
        let mut g = self.running.lock().await;
        match g.as_mut() {
            Some(r) => matches!(r.child.try_wait(), Ok(None)),
            None => false,
        }
    }

    async fn ensure(&self, g: &mut Option<Running>) -> Result<Duration, BackendError> {
        if self.stopped.load(Ordering::SeqCst) {
            return Err(BackendError::Failed("the model was stopped".into()));
        }
        if let Some(r) = g.as_mut() {
            if matches!(r.child.try_wait(), Ok(None)) {
                return Ok(Duration::ZERO);
            }
            *g = None;
        }
        let c = &self.config;
        if !c.exe.is_file() {
            return Err(BackendError::NoRuntime(c.exe.display().to_string()));
        }
        if !c.model.is_file() {
            return Err(BackendError::NoModel(c.model.display().to_string()));
        }
        let started = Instant::now();
        let port = free_port().map_err(|e| BackendError::StartFailed(e.to_string()))?;
        let key = uuid::Uuid::new_v4().simple().to_string();
        let spec = self.spec(port, &key);
        let mut child = self
            .spawner
            .spawn(&spec)
            .map_err(|e| BackendError::StartFailed(e.to_string()))?;
        loop {
            if let Ok(Some(code)) = child.try_wait() {
                return Err(BackendError::StartFailed(format!(
                    "llama-server exited (code {code})"
                )));
            }
            if started.elapsed() > START_LIMIT {
                let _ = child.kill();
                return Err(BackendError::StartFailed(
                    "the model took too long to load".into(),
                ));
            }
            if let Ok(r) = http::request(port, "GET", "/health", &key, None).await
                && r.status == 200
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        *g = Some(Running { child, port, key });
        Ok(started.elapsed())
    }

    /// How the server is started: this machine only, its own key (contract: sidecar rule 1).
    fn spec(&self, port: u16, key: &str) -> ProcessSpec {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        self.spec_on(port, key, cores)
    }

    /// [`Self::spec`] on a computer with this many threads.
    fn spec_on(&self, port: u16, key: &str, cores: usize) -> ProcessSpec {
        let c = &self.config;
        let slots = if c.embedding { slots(cores) } else { 1 };
        // The server shares its context among the slots: each reads a text as long as before.
        let context = c.context.saturating_mul(slots);
        ProcessSpec {
            program: c.exe.clone(),
            args: [
                "-m".into(),
                c.model.clone().into_os_string(),
                "--host".into(),
                "127.0.0.1".into(),
                "--port".into(),
                port.to_string().into(),
                "--api-key".into(),
                key.into(),
                "-c".into(),
                context.to_string().into(),
                "-np".into(),
                slots.to_string().into(),
                "--no-webui".into(),
            ]
            .into_iter()
            .chain(
                ["-cram", PROMPT_CACHE_MIB]
                    .into_iter()
                    .filter(|_| !c.embedding)
                    .map(Into::into),
            )
            .chain(
                // A text for every slot whole in one pass (`-ub` ≥ the longest text of each).
                [
                    "--embeddings".to_string(),
                    "--pooling".into(),
                    "mean".into(),
                    "-b".into(),
                    context.to_string(),
                    "-ub".into(),
                    context.to_string(),
                ]
                .into_iter()
                .filter(|_| c.embedding)
                .map(Into::into),
            )
            .chain(
                c.gpu_layers
                    .into_iter()
                    .flat_map(|n| ["-ngl".into(), n.to_string().into()]),
            )
            .chain(
                c.device
                    .iter()
                    .flat_map(|d| ["-dev".into(), d.clone().into()]),
            )
            .chain(
                c.mmproj
                    .iter()
                    .flat_map(|p| ["--mmproj".into(), p.clone().into_os_string()]),
            )
            .chain(
                ["--no-mmproj-offload"]
                    .into_iter()
                    .filter(|_| c.mmproj.is_some() && c.mmproj_on_cpu)
                    .map(Into::into),
            )
            .chain(
                ["-fa", "on", "-ctk", "q8_0", "-ctv", "q8_0"]
                    .into_iter()
                    .filter(|_| c.compact)
                    .map(Into::into),
            )
            .collect(),
            cwd: c.exe.parent().map(Path::to_path_buf),
            env: vec![],
            log_file: c.log_file.clone(),
        }
    }

    /// Unit vectors of `texts` from an embedding model (started on first use). A text longer than
    /// the model reads is read as far as it reads; the others are as if it were not there.
    ///
    /// # Errors
    /// The server could not be started or did not answer.
    pub async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, BackendError> {
        let (port, key) = {
            let mut g = self.running.lock().await;
            self.ensure(&mut g).await?;
            let r = g
                .as_ref()
                .ok_or_else(|| BackendError::Failed("not running".into()))?;
            (r.port, r.key.clone())
        };
        let ask = |input: Value| {
            let body = json!({ "model": self.config.model_id, "input": input });
            post(port, &key, "/v1/embeddings", body)
        };
        let answer = match ask(json!(texts)).await {
            // One text that is too long and the server refuses them all.
            Err(refused) => match self.fitted(port, &key, texts).await? {
                Some(fitted) => ask(json!(fitted)).await?,
                None => return Err(refused),
            },
            answer => answer?,
        };
        vectors_of(&answer, texts.len()).map_err(BackendError::Failed)
    }

    /// `texts` with those longer than the model reads as their first tokens, or `None` when all fit.
    async fn fitted(
        &self,
        port: u16,
        key: &str,
        texts: &[String],
    ) -> Result<Option<Vec<Value>>, BackendError> {
        let most = usize::try_from(self.config.context).unwrap_or(usize::MAX);
        let mut cut = false;
        let mut out = Vec::with_capacity(texts.len());
        for text in texts {
            let body = json!({ "content": text, "add_special": true });
            let answer = post(port, key, "/tokenize", body).await?;
            let mut tokens: Vec<i64> = serde_json::from_str::<Value>(&answer)
                .and_then(|mut v| serde_json::from_value(v["tokens"].take()))
                .map_err(|e| BackendError::Failed(e.to_string()))?;
            if tokens.len() > most && most > 1 {
                // The last token closes the text and stays.
                tokens.drain(most - 1..tokens.len() - 1);
                cut = true;
                out.push(json!(tokens));
            } else {
                out.push(json!(text));
            }
        }
        Ok(cut.then_some(out))
    }

    fn body(&self, req: &Prepared) -> Value {
        let question = req.messages.iter().rposition(|m| m.role == Role::User);
        let messages: Vec<Value> = req
            .messages
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let role = match m.role {
                    Role::System => "system",
                    Role::User => "user",
                    Role::Assistant => "assistant",
                };
                if question == Some(i) && !req.images.is_empty() {
                    let mut content: Vec<Value> = req.images.iter().map(picture).collect();
                    content.push(json!({ "type": "text", "text": m.content }));
                    return json!({ "role": role, "content": content });
                }
                json!({ "role": role, "content": m.content })
            })
            .collect();
        let mut body = json!({
            "model": self.config.model_id,
            "messages": messages,
            "max_tokens": req.max_tokens,
            "temperature": req.temperature,
            "stream": true,
            "stream_options": { "include_usage": true },
        });
        if let Some(schema) = &req.schema {
            // The answer starts at once: without this a model may "think" first, which the schema
            // does not hold and which uses up the limit (founder report, 2026-11-24).
            body["reasoning_format"] = json!("none");
            body["response_format"] = json!({
                "type": "json_schema",
                "json_schema": { "name": "answer", "schema": schema, "strict": true }
            });
        }
        body
    }

    async fn generate(
        &self,
        req: &Prepared,
        on_token: OnToken<'_>,
        cancelled: IsCancelled<'_>,
    ) -> Result<Completion, BackendError> {
        let (port, key) = {
            let mut g = self.running.lock().await;
            self.ensure(&mut g).await?;
            let r = g
                .as_ref()
                .ok_or_else(|| BackendError::Failed("not running".into()))?;
            (r.port, r.key.clone())
        };
        let body =
            serde_json::to_vec(&self.body(req)).map_err(|e| BackendError::Failed(e.to_string()))?;
        // The server answers only once it has read the question, which takes long without a graphics
        // card: the answer can be given up while it reads, too.
        let asked = http::request(port, "POST", "/v1/chat/completions", &key, Some(&body));
        tokio::pin!(asked);
        let mut resp = loop {
            if cancelled() {
                return Err(BackendError::Cancelled);
            }
            if let Ok(r) = tokio::time::timeout(Duration::from_millis(100), &mut asked).await {
                break r.map_err(|e| BackendError::Failed(e.to_string()))?;
            }
        };
        if resp.status != 200 {
            let status = resp.status;
            let text = resp.text().await.unwrap_or_default();
            return Err(BackendError::Failed(format!(
                "HTTP {status}: {}",
                text.chars().take(300).collect::<String>()
            )));
        }
        let mut out = Answer::default();
        // Bytes, not text: a letter may be split between two reads.
        let mut pending: Vec<u8> = Vec::new();
        let mut heard = Instant::now();
        loop {
            if cancelled() {
                // Dropping the connection stops the slot in llama-server.
                return Err(BackendError::Cancelled);
            }
            let next = tokio::time::timeout(Duration::from_millis(100), resp.next()).await;
            let bytes = match next {
                Err(_) if heard.elapsed() > STALL => {
                    // A stuck server is ended, so that it can be started again.
                    if let Some(r) = self.running.lock().await.as_mut() {
                        let _ = r.child.kill();
                    }
                    return Err(BackendError::Failed("the model stopped answering".into()));
                }
                Err(_) => continue,
                Ok(Err(e)) => return Err(BackendError::Failed(e.to_string())),
                Ok(Ok(None)) => break,
                Ok(Ok(Some(b))) => b,
            };
            heard = Instant::now();
            pending.extend(bytes);
            if take_lines(&mut pending, &mut out, on_token) {
                break;
            }
        }
        sse_line(String::from_utf8_lossy(&pending).trim(), &mut out, on_token);
        match out.error.take() {
            Some(e) => Err(BackendError::Failed(e)),
            None => Ok(out.done),
        }
    }
}

/// A picture as the server takes it: inside the request, never an address.
fn picture(i: &Image) -> Value {
    let data = base64::engine::general_purpose::STANDARD.encode(i.bytes.as_slice());
    json!({
        "type": "image_url",
        "image_url": { "url": format!("data:{};base64,{data}", i.media_type) }
    })
}

/// What was read of an answer.
#[derive(Debug, Default)]
struct Answer {
    done: Completion,
    /// The server said what went wrong (after it had begun to answer).
    error: Option<String>,
}

/// Read the whole lines of `pending`, keeping the rest; true at `[DONE]`.
fn take_lines(pending: &mut Vec<u8>, out: &mut Answer, on_token: OnToken<'_>) -> bool {
    while let Some(i) = pending.iter().position(|b| *b == b'\n') {
        let line: Vec<u8> = pending.drain(..=i).collect();
        if sse_line(String::from_utf8_lossy(&line).trim(), out, on_token) {
            return true;
        }
    }
    false
}

/// Read one server-sent-events line; true at `[DONE]`. Broken lines are skipped.
fn sse_line(line: &str, out: &mut Answer, on_token: OnToken<'_>) -> bool {
    let Some(data) = line.strip_prefix("data:") else {
        return false;
    };
    let data = data.trim();
    if data == "[DONE]" {
        return true;
    }
    let Ok(ev) = serde_json::from_str::<Value>(data) else {
        return false;
    };
    if let Some(e) = ev.get("error").filter(|e| !e.is_null()) {
        let said = e.get("message").and_then(Value::as_str).unwrap_or("error");
        out.error = Some(said.chars().take(300).collect());
        return true;
    }
    let out = &mut out.done;
    if ev
        .pointer("/choices/0/finish_reason")
        .and_then(Value::as_str)
        == Some("length")
    {
        out.cut = true;
    }
    if let Some(piece) = ev
        .pointer("/choices/0/delta/content")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
    {
        on_token(piece);
        out.text.push_str(piece);
    }
    if let Some(u) = ev.get("usage").filter(|u| u.is_object()) {
        let n = |k: &str| {
            u.get(k)
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(0)
        };
        out.prompt_tokens = n("prompt_tokens");
        out.completion_tokens = n("completion_tokens");
    }
    false
}

fn free_port() -> std::io::Result<u16> {
    let l = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    Ok(l.local_addr()?.port())
}

impl InferenceBackend for LlamaCppSidecar {
    fn name(&self) -> String {
        format!("llama.cpp/{}", self.config.backend)
    }
    fn is_local(&self) -> bool {
        true
    }
    fn model(&self) -> Option<String> {
        Some(self.config.model_id.clone())
    }
    fn complete<'a>(
        &'a self,
        req: &'a Prepared,
        on_token: OnToken<'a>,
        cancelled: IsCancelled<'a>,
    ) -> BoxFuture<'a, Result<Completion, BackendError>> {
        Box::pin(async move {
            match self.generate(req, on_token, cancelled).await {
                // Restart once when it stopped answering (contract: sidecar rule 3).
                Err(BackendError::Failed(e)) if self.has_ended().await => {
                    tracing::warn!(%e, "llama-server stopped; restarting once");
                    self.generate(req, on_token, cancelled).await
                }
                r => r,
            }
        })
    }
}

/// The answer of the server on `port` to `body`; anything but 200 is a failure.
async fn post(port: u16, key: &str, path: &str, body: Value) -> Result<String, BackendError> {
    let failed = |e: std::io::Error| BackendError::Failed(e.to_string());
    let body = body.to_string();
    let resp = http::request(port, "POST", path, key, Some(body.as_bytes()))
        .await
        .map_err(failed)?;
    let status = resp.status;
    let text = resp.text().await.map_err(failed)?;
    if status != 200 {
        return Err(BackendError::Failed(format!(
            "HTTP {status}: {}",
            text.chars().take(300).collect::<String>()
        )));
    }
    Ok(text)
}

/// The vectors of an OpenAI-style `/v1/embeddings` answer, in the order of the texts, each made a
/// unit vector.
///
/// # Errors
/// The answer is not one vector per text, or the vectors differ in length.
pub fn vectors_of(answer: &str, n: usize) -> Result<Vec<Vec<f32>>, String> {
    let v: Value = serde_json::from_str(answer).map_err(|e| e.to_string())?;
    let data = v["data"].as_array().ok_or("no data")?;
    let mut out: Vec<(usize, Vec<f32>)> = data
        .iter()
        .enumerate()
        .map(|(k, d)| {
            let at = d["index"]
                .as_u64()
                .map_or(k, |i| usize::try_from(i).unwrap_or(k));
            #[allow(clippy::cast_possible_truncation)] // f64 from JSON back to the model's f32
            let mut e: Vec<f32> = d["embedding"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_f64().map(|x| x as f32))
                        .collect()
                })
                .unwrap_or_default();
            let norm = e.iter().map(|x| x * x).sum::<f32>().sqrt();
            if norm > 0.0 {
                for x in &mut e {
                    *x /= norm;
                }
            }
            (at, e)
        })
        .collect();
    out.sort_by_key(|(at, _)| *at);
    let dims = out.first().map_or(0, |(_, e)| e.len());
    if out.len() != n || dims == 0 || out.iter().any(|(_, e)| e.len() != dims) {
        return Err(format!("{} vectors of {dims} for {n} texts", out.len()));
    }
    Ok(out.into_iter().map(|(_, e)| e).collect())
}

/// How many texts the embedding server reads side by side: half the computer's threads, at most
/// eight (measured in `docs/design/faster-map-2026-12-24.md` §5).
fn slots(cores: usize) -> u32 {
    u32::try_from(cores / 2).unwrap_or(8).clamp(1, 8)
}

#[cfg(test)]
mod tests {
    #[test]
    fn embedding_answers_are_unit_vectors_in_the_order_of_the_texts() {
        let a = r#"{"data":[{"index":1,"embedding":[0,3,4]},{"index":0,"embedding":[2,0,0]}]}"#;
        let v = vectors_of(a, 2).unwrap();
        assert_eq!(v[0], vec![1.0, 0.0, 0.0]);
        assert!((v[1][1] - 0.6).abs() < 1e-6 && (v[1][2] - 0.8).abs() < 1e-6);
        assert!(vectors_of(a, 3).is_err(), "one vector per text");
    }

    use std::io::{Read, Write};
    use std::sync::atomic::AtomicUsize;

    use super::*;
    use ep_inference_contract::Message;

    #[test]
    fn sse_lines_are_read_defensively() {
        let mut c = Answer::default();
        let got = parking_lot::Mutex::new(String::new());
        let on = |t: &str| got.lock().push_str(t);
        let mut feed = |l: &str| sse_line(l, &mut c, &on);
        assert!(!feed(r#"data: {"choices":[{"delta":{"content":"Hel"}}]}"#));
        assert!(!feed("data: {broken"));
        assert!(!feed(": keep-alive"));
        assert!(!feed(
            r#"data: {"choices":[{"delta":{"content":"lo"}}],"usage":{"prompt_tokens":7,"completion_tokens":2}}"#
        ));
        assert!(!feed(
            r#"data: {"choices":[{"delta":{},"finish_reason":"length"}]}"#
        ));
        assert!(feed("data: [DONE]"));
        let e = r#"data: {"error":{"message":"too long"}}"#;
        assert!(feed(e));
        assert_eq!(c.error.as_deref(), Some("too long"));
        let c = c.done;
        assert!(c.cut);
        assert_eq!(c.text, "Hello");
        assert_eq!(*got.lock(), "Hello");
        assert_eq!((c.prompt_tokens, c.completion_tokens), (7, 2));
    }

    #[test]
    fn letters_split_between_reads_stay_whole() {
        let line = "data: {\"choices\":[{\"delta\":{\"content\":\"∇·u = α\"}}]}\n".as_bytes();
        let (mut pending, mut c) = (Vec::new(), Answer::default());
        for b in line {
            pending.push(*b);
            assert!(!take_lines(&mut pending, &mut c, &|_| {}));
        }
        assert_eq!(c.done.text, "∇·u = α");
    }

    /// Starts a tiny server instead of a process: healthy, checks the key, answers one request per
    /// life; `die_first` ends the first life in the middle of its answer.
    struct FakeServer {
        starts: Arc<AtomicUsize>,
        die_first: bool,
        specs: parking_lot::Mutex<Vec<ProcessSpec>>,
    }
    struct FakeChild(Arc<AtomicBool>);
    impl ChildProcess for FakeChild {
        fn id(&self) -> u32 {
            1
        }
        fn try_wait(&mut self) -> ep_os::Result<Option<i32>> {
            Ok(self.0.load(Ordering::SeqCst).then_some(1))
        }
        fn kill(&mut self) -> ep_os::Result<()> {
            self.0.store(true, Ordering::SeqCst);
            Ok(())
        }
    }
    /// A whole request, body included: closing with unread bytes would reset the connection.
    fn read_request(s: &mut std::net::TcpStream) -> String {
        let (mut all, mut buf) = (Vec::new(), [0u8; 4096]);
        loop {
            let n = s.read(&mut buf).unwrap();
            all.extend_from_slice(&buf[..n]);
            let text = String::from_utf8_lossy(&all).into_owned();
            let Some((head, body)) = text.split_once("\r\n\r\n") else {
                assert_ne!(n, 0, "closed before the headers");
                continue;
            };
            let length = head
                .lines()
                .find_map(|l| l.strip_prefix("Content-Length: "))
                .map_or(0, |v| v.parse().unwrap());
            if body.len() >= length || n == 0 {
                return text;
            }
        }
    }
    fn arg(spec: &ProcessSpec, name: &str) -> String {
        let i = spec.args.iter().position(|a| a == name).unwrap();
        spec.args[i + 1].to_string_lossy().into_owned()
    }
    impl ProcessSpawner for FakeServer {
        fn spawn(&self, spec: &ProcessSpec) -> ep_os::Result<Box<dyn ChildProcess>> {
            let life = self.starts.fetch_add(1, Ordering::SeqCst);
            self.specs.lock().push(spec.clone());
            let dead = Arc::new(AtomicBool::new(false));
            let (stop, die) = (dead.clone(), self.die_first && life == 0);
            let key = format!("Bearer {}", arg(spec, "--api-key"));
            let listener = std::net::TcpListener::bind(format!(
                "{}:{}",
                arg(spec, "--host"),
                arg(spec, "--port")
            ))
            .unwrap();
            std::thread::spawn(move || {
                for s in listener.incoming() {
                    let mut s = s.unwrap();
                    let head = read_request(&mut s);
                    if !head.contains(&key) {
                        let _ = s.write_all(b"HTTP/1.1 401 No\r\nContent-Length: 0\r\n\r\n");
                    } else if head.starts_with("GET /health") {
                        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
                    } else if die {
                        drop(s);
                        std::thread::sleep(Duration::from_millis(120));
                        stop.store(true, Ordering::SeqCst);
                        return;
                    } else {
                        let body = "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\ndata: [DONE]\n\n";
                        let _ = write!(
                            s,
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                            body.len()
                        );
                    }
                }
            });
            Ok(Box::new(FakeChild(dead)))
        }
    }

    /// A sidecar on the fake server; the program and model only have to be files.
    fn sidecar(die_first: bool) -> (LlamaCppSidecar, Arc<FakeServer>) {
        let file = std::env::current_exe().unwrap();
        let server = Arc::new(FakeServer {
            starts: Arc::default(),
            die_first,
            specs: parking_lot::Mutex::default(),
        });
        let config = Config {
            exe: file.clone(),
            model: file,
            mmproj: None,
            mmproj_on_cpu: false,
            model_id: "m".into(),
            context: 4096,
            gpu_layers: Some(0),
            device: None,
            compact: true,
            backend: "cpu".into(),
            log_file: None,
            embedding: false,
        };
        (LlamaCppSidecar::new(config, server.clone()), server)
    }

    fn question() -> Prepared {
        Prepared {
            task: "t".into(),
            messages: vec![],
            schema: None,
            max_tokens: 8,
            temperature: 0.0,
            images: vec![],
            quick: false,
        }
    }

    #[tokio::test]
    async fn the_sidecar_is_loopback_only_with_its_own_key() {
        let (s, server) = sidecar(false);
        let c = s.complete(&question(), &|_| {}, &|| false).await.unwrap();
        assert_eq!(c.text, "hi");
        s.stop().await;
        let _ = s.start().await.unwrap();
        let specs = server.specs.lock().clone();
        assert_eq!(specs.len(), 2);
        for spec in &specs {
            assert_eq!(arg(spec, "--host"), "127.0.0.1");
            assert_eq!(arg(spec, "--api-key").len(), 32);
        }
        assert_ne!(
            arg(&specs[0], "--api-key"),
            arg(&specs[1], "--api-key"),
            "a new key every start"
        );
    }

    #[test]
    fn a_picture_travels_inside_the_question() {
        let (mut s, _) = sidecar(false);
        s.config.mmproj = Some(PathBuf::from("eye.gguf"));
        s.config.mmproj_on_cpu = true;
        let spec = s.spec(1, "k");
        assert_eq!(arg(&spec, "--mmproj"), "eye.gguf");
        assert!(spec.args.iter().any(|a| a == "--no-mmproj-offload"));
        let mut q = question();
        q.messages = vec![Message::system("Look."), Message::user("What is it?")];
        q.images = vec![Image {
            media_type: "image/png".into(),
            bytes: Arc::new(b"abc".to_vec()),
        }];
        let b = s.body(&q);
        assert_eq!(b["messages"][0]["content"], "Look.");
        let c = &b["messages"][1]["content"];
        assert_eq!(c[0]["image_url"]["url"], "data:image/png;base64,YWJj");
        assert_eq!(c[1]["text"], "What is it?");
    }

    #[tokio::test]
    async fn a_stopped_model_is_not_started_by_a_late_question() {
        let (s, server) = sidecar(false);
        s.start().await.unwrap();
        s.stop().await;
        // Such as the warm-up, which runs beside everything else.
        let late = s.complete(&question(), &|_| {}, &|| false).await;
        assert!(matches!(late, Err(BackendError::Failed(_))), "{late:?}");
        assert!(s.embed(&["x".into()]).await.is_err());
        assert_eq!(server.starts.load(Ordering::SeqCst), 1);
        assert!(!s.is_running().await);
        // Started again on purpose, it answers.
        s.start().await.unwrap();
        let c = s.complete(&question(), &|_| {}, &|| false).await.unwrap();
        assert_eq!(c.text, "hi");
    }

    #[tokio::test]
    async fn a_dead_sidecar_is_restarted_once() {
        let (s, server) = sidecar(true);
        let c = s.complete(&question(), &|_| {}, &|| false).await.unwrap();
        assert_eq!(c.text, "hi");
        assert_eq!(server.starts.load(Ordering::SeqCst), 2);
    }

    /// An embedding server that reads 512 tokens, one per word and two around them, and refuses a
    /// whole request for one longer text (as llama-server does). Counts the requests for vectors.
    struct FakeEmbedder(Arc<AtomicUsize>);
    impl ProcessSpawner for FakeEmbedder {
        fn spawn(&self, spec: &ProcessSpec) -> ep_os::Result<Box<dyn ChildProcess>> {
            let port = arg(spec, "--port");
            let listener = std::net::TcpListener::bind(format!("127.0.0.1:{port}")).unwrap();
            let asked = self.0.clone();
            let words = |t: &str| t.split_whitespace().count() + 2;
            std::thread::spawn(move || {
                for s in listener.incoming() {
                    let mut s = s.unwrap();
                    let all = read_request(&mut s);
                    let (head, body) = all.split_once("\r\n\r\n").unwrap();
                    let body: Value = serde_json::from_str(body).unwrap_or_default();
                    let (status, out) = if head.starts_with("POST /tokenize") {
                        let n = words(body["content"].as_str().unwrap());
                        let mut ids: Vec<usize> = (1000..1000 + n).collect();
                        (ids[0], ids[n - 1]) = (101, 102);
                        (200, json!({ "tokens": ids }))
                    } else if head.starts_with("POST /v1/embeddings") {
                        asked.fetch_add(1, Ordering::SeqCst);
                        let lengths: Vec<usize> = body["input"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|t| match t.as_array() {
                                Some(ids) => {
                                    assert_eq!(
                                        (&ids[0], ids.last()),
                                        (&json!(101), Some(&json!(102)))
                                    );
                                    ids.len()
                                }
                                None => words(t.as_str().unwrap()),
                            })
                            .collect();
                        if let Some(n) = lengths.iter().find(|n| **n > 512) {
                            let m = format!("input ({n} tokens) is too large to process");
                            (500, json!({ "error": { "message": m } }))
                        } else {
                            let of = |n: &usize| json!({ "embedding": [*n, 1000 - *n] });
                            (
                                200,
                                json!({ "data": lengths.iter().map(of).collect::<Vec<_>>() }),
                            )
                        }
                    } else {
                        (200, json!("ok"))
                    };
                    let out = out.to_string();
                    let _ = write!(
                        s,
                        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\n\r\n{out}",
                        out.len()
                    );
                }
            });
            Ok(Box::new(FakeChild(Arc::default())))
        }
    }

    #[test]
    fn few_cores_get_fewer_slots() {
        assert_eq!([1, 2, 4, 16, 64].map(slots), [1, 1, 2, 8, 8]);
        let (mut s, _) = sidecar(false);
        // A language model answers one question at a time, with the whole context.
        let chat = s.spec_on(1, "k", 16);
        assert_eq!([arg(&chat, "-np"), arg(&chat, "-c")], ["1", "4096"]);
        s.config.embedding = true;
        s.config.context = 512;
        for (cores, np, all) in [(2, "1", "512"), (4, "2", "1024"), (16, "8", "4096")] {
            let spec = s.spec_on(1, "k", cores);
            let args = ["-np", "-c", "-b", "-ub"].map(|a| arg(&spec, a));
            assert_eq!(args, [np, all, all, all], "{cores} threads");
        }
    }

    #[tokio::test]
    async fn a_long_text_is_still_cut_at_512() {
        // The server's context is eight texts long; a text is still read as far as the model reads.
        let mut config = sidecar(false).0.config;
        config.context = 512;
        config.embedding = true;
        let s = LlamaCppSidecar::new(config, Arc::new(FakeEmbedder(Arc::default())));
        assert_eq!(arg(&s.spec_on(1, "k", 16), "-c"), "4096");
        // Two tokens around the words: 510 words fit, 511 and 3000 are cut.
        for (words, read) in [(510, 512.0), (511, 512.0), (3000, 512.0), (20, 22.0)] {
            let v = s.embed(&["x ".repeat(words)]).await.unwrap().remove(0);
            let seen = 1000.0 * v[0] / (v[0] + v[1]);
            assert!((seen - read).abs() < 0.1, "{words} words: {seen} tokens");
        }
    }

    /// A real process, for the tests run by hand.
    struct Plain;
    struct PlainChild(std::process::Child);
    impl ChildProcess for PlainChild {
        fn id(&self) -> u32 {
            self.0.id()
        }
        fn try_wait(&mut self) -> ep_os::Result<Option<i32>> {
            Ok(self.0.try_wait().unwrap().map(|s| s.code().unwrap_or(-1)))
        }
        fn kill(&mut self) -> ep_os::Result<()> {
            let _ = self.0.kill();
            let _ = self.0.wait();
            Ok(())
        }
    }
    impl ProcessSpawner for Plain {
        fn spawn(&self, spec: &ProcessSpec) -> ep_os::Result<Box<dyn ChildProcess>> {
            let child = std::process::Command::new(&spec.program)
                .args(&spec.args)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap();
            Ok(Box::new(PlainChild(child)))
        }
    }

    /// Eight texts at a time give the vectors one at a time gives, and 64 texts take under 0.7 s.
    /// By hand: `EP_LLAMA_SERVER` is the server's file and `EP_EMBED_MODEL` an embedding model.
    #[tokio::test]
    #[ignore = "needs a real embedding model"]
    async fn eight_at_a_time_give_the_same_vectors() {
        let file = |name: &str| PathBuf::from(std::env::var_os(name).unwrap());
        let mut config = sidecar(false).0.config;
        config.exe = file("EP_LLAMA_SERVER");
        config.model = file("EP_EMBED_MODEL");
        config.context = 512;
        config.compact = false;
        config.embedding = true;
        let s = LlamaCppSidecar::new(config, Arc::new(Plain));
        let texts: Vec<String> = (0..64)
            .map(|i| format!("Paragraph {i} tells of heat in a plate. ").repeat(1 + i % 60))
            .collect();
        s.start().await.unwrap();
        let t = Instant::now();
        let all = s.embed(&texts).await.unwrap();
        println!("embedding: {} texts in {:?}", texts.len(), t.elapsed());
        for (text, many) in texts.iter().zip(&all) {
            let one = s.embed(std::slice::from_ref(text)).await.unwrap().remove(0);
            let cosine: f32 = one.iter().zip(many).map(|(a, b)| a * b).sum();
            assert!(cosine >= 0.9999, "{cosine}");
        }
        s.stop().await;
    }

    #[tokio::test]
    async fn a_text_too_long_for_the_model_costs_no_text_its_vector() {
        let asked = Arc::new(AtomicUsize::new(0));
        let mut config = sidecar(false).0.config;
        config.context = 512;
        config.embedding = true;
        let s = LlamaCppSidecar::new(config, Arc::new(FakeEmbedder(asked.clone())));
        let (short, long) = ("a b c".to_string(), "x ".repeat(781));
        let both = s
            .embed(&[short.clone(), long, short.clone()])
            .await
            .unwrap();
        assert_eq!(both.len(), 3);
        // The short ones as if alone; the long one read as far as the model reads.
        let alone = s.embed(std::slice::from_ref(&short)).await.unwrap();
        assert_eq!((&both[0], &both[2]), (&alone[0], &alone[0]));
        let ratio = both[1][0] / both[1][1];
        assert!((ratio - 512.0 / 488.0).abs() < 1e-4, "{ratio}");
        // Refused once, asked once more; a request without a long text is asked once.
        assert_eq!(asked.load(Ordering::SeqCst), 3);
    }
}
