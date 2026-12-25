//! One client for every source: a rate limit per source, a cache with expiry, retries with
//! back-off and jitter, a timeout, and a log of every request.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ep_knowledge_contract::{NetworkEntry, NetworkPurpose, ScholarName};
use futures::future::BoxFuture;
use tokio::time::Instant;

/// A reply of the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    /// HTTP status.
    pub status: u16,
    /// The body.
    pub body: Vec<u8>,
    /// How long the source asks to be left alone (`Retry-After`).
    pub retry_after: Option<Duration>,
}

impl Reply {
    /// The body as text.
    #[must_use]
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).to_string()
    }
}

/// The network (`Http`) or recorded answers (`Recorded`).
pub trait Fetch: Send + Sync {
    /// GET a URL.
    fn get<'a>(&'a self, url: &'a str) -> BoxFuture<'a, Result<Reply, String>>;
}

/// Answers kept in files (tests; CI never calls a live service): every `*.json` in a folder holds
/// `{ "url", "status", "body", "retry_after" }` (`body` a string, or JSON kept as it is;
/// `retry_after` in seconds; `ms`: how long the answer takes). A `url` that ends in `*` stands for
/// every address beginning so; the longest one counts. A URL without a file answers 404.
pub struct Recorded {
    replies: HashMap<String, (Reply, Duration)>,
    asked: Mutex<Vec<String>>,
}

impl Recorded {
    /// Answers from the files in `dir`.
    #[must_use]
    pub fn new(dir: impl AsRef<std::path::Path>) -> Self {
        let mut replies = HashMap::new();
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(raw) = std::fs::read_to_string(e.path()) else {
                continue;
            };
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
                continue;
            };
            let Some(url) = v["url"].as_str() else {
                continue;
            };
            let body = match &v["body"] {
                serde_json::Value::String(s) => s.clone(),
                b => b.to_string(),
            };
            let status = u16::try_from(v["status"].as_u64().unwrap_or(200)).unwrap_or(200);
            replies.insert(
                url.to_string(),
                (
                    Reply {
                        status,
                        body: body.into_bytes(),
                        retry_after: v["retry_after"].as_u64().map(Duration::from_secs),
                    },
                    Duration::from_millis(v["ms"].as_u64().unwrap_or(0)),
                ),
            );
        }
        Self {
            replies,
            asked: Mutex::new(vec![]),
        }
    }

    /// The file name a cache gives a URL's answer.
    #[must_use]
    pub fn file_of(url: &str) -> String {
        format!("{}.json", &blake3::hash(url.as_bytes()).to_hex()[..16])
    }

    fn answer(&self, url: &str) -> Option<&(Reply, Duration)> {
        self.replies.get(url).or_else(|| {
            self.replies
                .iter()
                .filter(|(k, _)| k.strip_suffix('*').is_some_and(|k| url.starts_with(k)))
                .max_by_key(|(k, _)| k.len())
                .map(|(_, r)| r)
        })
    }

    /// The URLs asked so far.
    #[must_use]
    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().map(|a| a.clone()).unwrap_or_default()
    }

    /// How many answers it holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.replies.len()
    }

    /// Whether it holds none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.replies.is_empty()
    }
}

impl Fetch for Recorded {
    fn get<'a>(&'a self, url: &'a str) -> BoxFuture<'a, Result<Reply, String>> {
        Box::pin(async move {
            if let Ok(mut a) = self.asked.lock() {
                a.push(url.to_string());
            }
            let Some((reply, takes)) = self.answer(url) else {
                return Ok(Reply {
                    status: 404,
                    body: vec![],
                    retry_after: None,
                });
            };
            if !takes.is_zero() {
                tokio::time::sleep(*takes).await;
            }
            Ok(reply.clone())
        })
    }
}

/// Fewest milliseconds between two requests to a source (their published limits, kept under).
#[must_use]
pub fn spacing(s: ScholarName) -> u64 {
    match s {
        ScholarName::Arxiv => 3000,
        ScholarName::SemanticScholar => 1100,
        // Crossref lets a caller without a key ask once a second.
        ScholarName::Crossref => 1050,
        ScholarName::OpenAlex | ScholarName::EuropePmc => 120,
        ScholarName::Wikipedia => 200,
        ScholarName::Entry => 0,
    }
}

/// How long a cached answer is used.
pub const CACHE_FOR: Duration = Duration::from_hours(7 * 24);
/// Tries of one request.
pub const TRIES: u32 = 3;
/// How long a source that said "too many requests" is left alone when it does not say itself.
pub const REST: Duration = Duration::from_mins(5);
/// A source that asks to wait no longer than this is waited for; a longer wait is said.
const SHORT_WAIT: Duration = Duration::from_secs(3);
/// Longest wait a source is given, whatever it asks for.
const LONGEST_REST: Duration = Duration::from_hours(24);
/// Longest wait for one answer.
pub const TIMEOUT: Duration = Duration::from_secs(10);

/// Longest wait for a source: a search in Crossref may take its time.
fn patience(s: ScholarName) -> Duration {
    if s == ScholarName::Crossref {
        TIMEOUT * 3
    } else {
        TIMEOUT
    }
}

/// What a source that asks to be left alone is told as; [`asks_to_wait`] knows it again.
fn wait_error(source: ScholarName, wait: Duration) -> String {
    format!(
        "HTTP 429: {source:?} asks to wait {} s",
        wait.as_secs().max(1)
    )
}

/// Whether this failure of a request means that the source asks to be left alone for a while.
#[must_use]
pub fn asks_to_wait(error: &str) -> bool {
    error.starts_with("HTTP 429")
}

/// The service an address belongs to (`https://api.crossref.org`).
fn origin(url: &str) -> String {
    url.splitn(4, '/').take(3).collect::<Vec<_>>().join("/")
}

/// The kind of question an address asks: without its query and without the id of the work, so that
/// a refusal of one work holds for the next one too.
fn place(url: &str) -> String {
    let path = url.split('?').next().unwrap_or(url);
    for of in ["/works/", "/paper/"] {
        if let Some((before, id)) = path.split_once(of)
            && id != "search"
        {
            let last = id.rsplit('/').next().unwrap_or_default();
            let kind = match last {
                "citations" | "references" => last,
                _ => "",
            };
            return format!("{before}{of}*{kind}");
        }
    }
    path.to_string()
}

/// Told of each request.
pub type OnEntry = Arc<dyn Fn(&NetworkEntry) + Send + Sync>;

/// The client.
pub struct Scholar {
    fetch: Arc<dyn Fetch>,
    cache: Option<PathBuf>,
    last: Mutex<HashMap<ScholarName, Instant>>,
    /// Services and kinds of question that are left alone, and until when.
    resting: Mutex<HashMap<String, Instant>>,
    log: Mutex<Vec<NetworkEntry>>,
    on_entry: Option<OnEntry>,
    /// Base wait between tries (tests make it short).
    backoff: Duration,
}

impl Scholar {
    /// A client over `fetch`, caching under `cache` when given.
    #[must_use]
    pub fn new(fetch: Arc<dyn Fetch>, cache: Option<PathBuf>) -> Self {
        Self {
            fetch,
            cache,
            last: Mutex::new(HashMap::new()),
            resting: Mutex::new(HashMap::new()),
            log: Mutex::new(vec![]),
            on_entry: None,
            backoff: Duration::from_millis(500),
        }
    }

    /// Called with each log entry (the engine publishes them).
    #[must_use]
    pub fn on_entry(mut self, f: OnEntry) -> Self {
        self.on_entry = Some(f);
        self
    }

    /// Base wait between tries.
    #[must_use]
    pub fn backoff(mut self, d: Duration) -> Self {
        self.backoff = d;
        self
    }

    /// The log, newest first.
    #[must_use]
    pub fn log(&self, limit: usize) -> Vec<NetworkEntry> {
        self.log
            .lock()
            .map(|l| l.iter().rev().take(limit).cloned().collect())
            .unwrap_or_default()
    }

    fn write_log(&self, e: NetworkEntry) {
        if let Some(f) = &self.on_entry {
            f(&e);
        }
        if let Ok(mut l) = self.log.lock() {
            l.push(e);
            let n = l.len();
            if n > 2000 {
                l.drain(..n - 2000);
            }
        }
    }

    fn cache_file(&self, url: &str) -> Option<PathBuf> {
        self.cache.as_ref().map(|d| d.join(Recorded::file_of(url)))
    }

    fn cached(&self, url: &str) -> Option<String> {
        let f = self.cache_file(url)?;
        let age = std::fs::metadata(&f)
            .ok()?
            .modified()
            .ok()?
            .elapsed()
            .ok()?;
        if age > CACHE_FOR {
            return None;
        }
        std::fs::read_to_string(f).ok()
    }

    /// GET with the cache, the source's rate limit, retries and the log. `Ok(None)`: not found.
    ///
    /// # Errors
    /// The source failed after every try.
    pub async fn get(&self, source: ScholarName, url: &str) -> Result<Option<String>, String> {
        let at_ms = now_ms();
        if let Some(body) = self.cached(url) {
            self.write_log(NetworkEntry {
                at_ms,
                purpose: NetworkPurpose::Source,
                source,
                name: None,
                url: url.to_string(),
                status: 200,
                ms: 0,
                cached: true,
            });
            return Ok(Some(body));
        }
        if let Some(left) = self.rests(url) {
            return Err(wait_error(source, left));
        }
        let mut last_err = String::new();
        let mut asked_for = Duration::ZERO;
        for attempt in 0..TRIES {
            if attempt > 0 {
                let base = self.backoff * 2u32.pow(attempt - 1);
                let jitter = base.mul_f32(fastrand::f32() * 0.5);
                // The longer of the usual wait and what the source asked for, not both.
                tokio::time::sleep((base + jitter).max(asked_for)).await;
                asked_for = Duration::ZERO;
            }
            self.wait_turn(source).await;
            // Another request was refused while this one waited for its turn.
            if let Some(left) = self.rests(url) {
                return Err(wait_error(source, left));
            }
            let t0 = Instant::now();
            let reply = tokio::time::timeout(patience(source), self.fetch.get(url)).await;
            let ms = u32::try_from(t0.elapsed().as_millis()).unwrap_or(u32::MAX);
            let (status, result) = match reply {
                Ok(Ok(r)) => (r.status, Ok(r)),
                Ok(Err(e)) => (0, Err(e)),
                Err(_) => (0, Err("timed out".to_string())),
            };
            self.write_log(NetworkEntry {
                at_ms: now_ms(),
                purpose: NetworkPurpose::Source,
                source,
                name: None,
                url: url.to_string(),
                status,
                ms,
                cached: false,
            });
            match result {
                Ok(r) if (200..300).contains(&r.status) => {
                    if let Some(f) = self.cache_file(url) {
                        if let Some(d) = f.parent() {
                            let _ = std::fs::create_dir_all(d);
                        }
                        let _ = std::fs::write(f, &r.body);
                    }
                    return Ok(Some(r.text()));
                }
                Ok(r) if r.status == 404 || r.status == 400 => return Ok(None),
                Ok(r) => {
                    last_err = format!("HTTP {}", r.status);
                    // It says itself how long: nothing more is asked of it before.
                    if let (429 | 503, Some(wait)) = (r.status, r.retry_after) {
                        if wait <= SHORT_WAIT {
                            asked_for = wait;
                        } else {
                            let wait = wait.min(LONGEST_REST);
                            self.rest(origin(url), wait);
                            return Err(wait_error(source, wait));
                        }
                    }
                }
                Err(e) => last_err = e,
            }
        }
        if asks_to_wait(&last_err) {
            self.rest(place(url), REST);
            last_err = wait_error(source, REST);
        }
        Err(last_err)
    }

    /// Leave a service or a kind of question alone.
    fn rest(&self, what: String, wait: Duration) {
        if let Ok(mut r) = self.resting.lock() {
            r.insert(what, Instant::now() + wait);
        }
    }

    /// How long an address is still left alone.
    fn rests(&self, url: &str) -> Option<Duration> {
        let r = self.resting.lock().ok()?;
        let left = |k: String| r.get(&k)?.checked_duration_since(Instant::now());
        left(origin(url))
            .max(left(place(url)))
            .filter(|d| !d.is_zero())
    }

    /// A file (an open-access PDF): rate-limited, tried again and logged, never cached.
    ///
    /// # Errors
    /// It could not be had.
    pub async fn download(&self, source: ScholarName, url: &str) -> Result<Vec<u8>, String> {
        let mut last_err = String::new();
        for attempt in 0..TRIES {
            if attempt > 0 {
                tokio::time::sleep(self.backoff * 2u32.pow(attempt - 1)).await;
            }
            self.wait_turn(source).await;
            let t0 = Instant::now();
            let reply = tokio::time::timeout(TIMEOUT * 6, self.fetch.get(url)).await;
            let ms = u32::try_from(t0.elapsed().as_millis()).unwrap_or(u32::MAX);
            let (status, result) = match reply {
                Ok(Ok(r)) => (r.status, Ok(r)),
                Ok(Err(e)) => (0, Err(e)),
                Err(_) => (0, Err("timed out".to_string())),
            };
            self.write_log(NetworkEntry {
                at_ms: now_ms(),
                purpose: NetworkPurpose::Source,
                source,
                name: None,
                url: url.to_string(),
                status,
                ms,
                cached: false,
            });
            match result {
                Ok(r) if (200..300).contains(&r.status) => return Ok(r.body),
                Ok(r) if (400..500).contains(&r.status) => {
                    return Err(format!("HTTP {}", r.status));
                }
                Ok(r) => last_err = format!("HTTP {}", r.status),
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }

    async fn wait_turn(&self, source: ScholarName) {
        let gap = Duration::from_millis(spacing(source));
        let wait = {
            let Ok(mut last) = self.last.lock() else {
                return;
            };
            let now = Instant::now();
            let next = last.get(&source).map_or(now, |t| (*t + gap).max(now));
            last.insert(source, next);
            next - now
        };
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}
