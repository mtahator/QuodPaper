//! The Wikipedia and Wikidata APIs as a [`Source`]: one request at a time, paced, every
//! `continue` followed, 429 and `maxlag` answers waited out, every answer cached by its URL.
//! Without the network flag only the cache answers (design §9.8).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::source::{BATCH, Head, Item, Members, RawPage, Source};

pub const WIKIPEDIA: &str = "https://en.wikipedia.org/w/api.php";
pub const WIKIDATA: &str = "https://www.wikidata.org/w/api.php";
/// A generic client name (no personal details).
pub const AGENT: &str = "electropaper-wiki-pack/0.1 (knowledge pack builder)";
/// Tries for one request before giving up.
const TRIES: u32 = 8;
/// First wait after a 429 without `Retry-After`; doubled up to [`LONGEST_WAIT`].
const FIRST_WAIT: Duration = Duration::from_secs(30);
const LONGEST_WAIT: Duration = Duration::from_secs(300);

/// An HTTP answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub retry_after: Option<u64>,
    pub body: String,
}

/// Sends one GET.
pub trait Transport {
    fn get(&mut self, url: &str) -> anyhow::Result<Reply>;
}

/// The system `curl`, HTTPS only, as the other downloads of this tool.
pub struct Curl {
    headers: PathBuf,
}

impl Curl {
    pub fn new(work: &Path) -> Self {
        Self {
            headers: work.join("last-headers.txt"),
        }
    }
}

impl Transport for Curl {
    fn get(&mut self, url: &str) -> anyhow::Result<Reply> {
        anyhow::ensure!(url.starts_with("https://"), "only https: {url}");
        let out = Command::new("curl")
            .args([
                "--silent",
                "--show-error",
                "--proto",
                "=https",
                "--compressed",
            ])
            .args(["--max-time", "120", "--user-agent", AGENT, "--dump-header"])
            .arg(&self.headers)
            .arg(url)
            .output()
            .context("running curl")?;
        if !out.status.success() {
            bail!("curl: {}", String::from_utf8_lossy(&out.stderr).trim());
        }
        let head = std::fs::read_to_string(&self.headers).unwrap_or_default();
        Ok(Reply {
            status: status_of(&head).context("no HTTP status in the answer")?,
            retry_after: retry_after_of(&head),
            body: String::from_utf8_lossy(&out.stdout).into_owned(),
        })
    }
}

/// The status of the last response in a header dump.
pub fn status_of(head: &str) -> Option<u16> {
    head.lines()
        .rfind(|l| l.starts_with("HTTP/"))?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}

/// `Retry-After` in seconds, when given as seconds.
pub fn retry_after_of(head: &str) -> Option<u64> {
    head.lines().rev().find_map(|l| {
        let (name, value) = l.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case("retry-after")
            .then(|| value.trim().parse().ok())?
    })
}

/// Percent-encoding of a query value.
pub fn enc(s: &str) -> String {
    use std::fmt::Write as _;
    s.bytes()
        .fold(String::with_capacity(s.len()), |mut out, b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                out.push(char::from(b));
            } else {
                let _ = write!(out, "%{b:02X}");
            }
            out
        })
}

fn url(base: &str, params: &[(&str, String)]) -> String {
    let query: Vec<String> = params
        .iter()
        .map(|(k, v)| format!("{k}={}", enc(v)))
        .collect();
    format!("{base}?{}", query.join("&"))
}

pub struct Api {
    transport: Box<dyn Transport>,
    cache: PathBuf,
    network: bool,
    pace: Duration,
    last: Option<Instant>,
    sleep: Box<dyn FnMut(Duration)>,
    requests: u64,
    labels: BTreeMap<String, String>,
}

impl Api {
    pub fn new(transport: Box<dyn Transport>, cache: &Path, network: bool, pace: Duration) -> Self {
        Self {
            transport,
            cache: cache.to_path_buf(),
            network,
            pace,
            last: None,
            sleep: Box::new(std::thread::sleep),
            requests: 0,
            labels: BTreeMap::new(),
        }
    }

    /// Waits go through `sleep` (tests record them instead).
    #[cfg(test)]
    pub fn with_sleep(mut self, sleep: Box<dyn FnMut(Duration)>) -> Self {
        self.sleep = sleep;
        self
    }

    fn cache_path(&self, url: &str) -> PathBuf {
        let h = Sha256::digest(url.as_bytes());
        let name = h.iter().take(10).fold(String::new(), |mut s, b| {
            use std::fmt::Write as _;
            let _ = write!(s, "{b:02x}");
            s
        });
        self.cache.join(format!("{name}.json"))
    }

    /// The cached answers.
    pub fn cached(&self) -> usize {
        std::fs::read_dir(&self.cache).map_or(0, |d| d.flatten().count())
    }

    /// One answer, from the cache or (with the network allowed) from the server.
    pub fn get(&mut self, url: &str) -> anyhow::Result<Value> {
        let path = self.cache_path(url);
        if let Ok(text) = std::fs::read_to_string(&path) {
            return serde_json::from_str(&text).with_context(|| path.display().to_string());
        }
        if !self.network {
            bail!(
                "not in the cache: {url}\nA download needs --network, given after the founder's yes."
            );
        }
        let mut wait = FIRST_WAIT;
        for _ in 0..TRIES {
            if let Some(last) = self.last {
                let since = last.elapsed();
                if let Some(left) = self.pace.checked_sub(since).filter(|d| !d.is_zero()) {
                    (self.sleep)(left);
                }
            }
            self.last = Some(Instant::now());
            let reply = self.transport.get(url)?;
            self.requests += 1;
            let asked = match reply.status {
                200 => {
                    let v: Value = serde_json::from_str(&reply.body)
                        .with_context(|| format!("not JSON: {url}"))?;
                    match v["error"]["code"].as_str() {
                        Some("maxlag") => None,
                        Some(code) => bail!("the API answered {code}: {}", v["error"]["info"]),
                        None => {
                            std::fs::create_dir_all(&self.cache)?;
                            let tmp = path.with_extension("partial");
                            std::fs::write(&tmp, &reply.body)?;
                            std::fs::rename(&tmp, &path)?;
                            return Ok(v);
                        }
                    }
                }
                429 | 503 => reply.retry_after,
                s => bail!("HTTP {s}: {url}"),
            };
            (self.sleep)(asked.map_or(wait, Duration::from_secs));
            wait = (wait * 2).min(LONGEST_WAIT);
        }
        bail!("gave up after {TRIES} tries: {url}")
    }

    /// Every answer of a query, following `continue`.
    fn query_all(&mut self, base: &str, params: &[(&str, String)]) -> anyhow::Result<Vec<Value>> {
        let mut out = Vec::new();
        let mut cont: Vec<(String, String)> = Vec::new();
        loop {
            let mut p: Vec<(&str, String)> = params.to_vec();
            p.extend(cont.iter().map(|(k, v)| (k.as_str(), v.clone())));
            let v = self.get(&url(base, &p))?;
            cont = v["continue"]
                .as_object()
                .map(|o| {
                    o.iter()
                        .map(|(k, v)| {
                            (
                                k.clone(),
                                v.as_str().map_or_else(|| v.to_string(), str::to_owned),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            out.push(v);
            if cont.is_empty() {
                return Ok(out);
            }
        }
    }

    fn entities(&mut self, ids: &[String], props: &str) -> anyhow::Result<Value> {
        self.get(&url(
            WIKIDATA,
            &[
                ("action", "wbgetentities".into()),
                ("format", "json".into()),
                ("ids", ids.join("|")),
                ("props", props.into()),
                ("languages", "en".into()),
                ("maxlag", "5".into()),
            ],
        ))
    }
}

fn base(p: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    let mut out = vec![
        ("action", "query".to_owned()),
        ("format", "json".to_owned()),
        ("formatversion", "2".to_owned()),
        ("maxlag", "5".to_owned()),
    ];
    out.extend(p.iter().map(|(k, v)| (*k, (*v).to_owned())));
    out
}

impl Source for Api {
    fn members(&mut self, category: &str) -> anyhow::Result<Members> {
        let title = format!("Category:{category}");
        let answers = self.query_all(
            WIKIPEDIA,
            &base(&[
                ("list", "categorymembers"),
                ("cmtitle", &title),
                ("cmtype", "page|subcat"),
                ("cmnamespace", "0|14"),
                ("cmlimit", "500"),
            ]),
        )?;
        let mut m = Members::default();
        for a in &answers {
            for item in a["query"]["categorymembers"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let Some(t) = item["title"].as_str() else {
                    continue;
                };
                match item["ns"].as_u64() {
                    Some(0) => m.pages.push(t.to_owned()),
                    Some(14) => m.subcats.push(t.trim_start_matches("Category:").to_owned()),
                    _ => {}
                }
            }
        }
        Ok(m)
    }

    fn heads(&mut self, titles: &[String]) -> anyhow::Result<Vec<Head>> {
        anyhow::ensure!(titles.len() <= BATCH, "at most {BATCH} titles at once");
        if titles.is_empty() {
            return Ok(Vec::new());
        }
        let joined = titles.join("|");
        let answers = self.query_all(
            WIKIPEDIA,
            &base(&[
                ("prop", "pageprops|redirects"),
                ("ppprop", "wikibase_item|wikibase-shortdesc"),
                ("rdlimit", "max"),
                ("redirects", "1"),
                ("titles", &joined),
            ]),
        )?;
        let mut by_id: BTreeMap<u64, Head> = BTreeMap::new();
        for a in &answers {
            for p in a["query"]["pages"].as_array().into_iter().flatten() {
                let (Some(id), Some(title)) = (p["pageid"].as_u64(), p["title"].as_str()) else {
                    continue;
                };
                let h = by_id.entry(id).or_insert_with(|| Head {
                    title: title.to_owned(),
                    page_id: id,
                    ..Head::default()
                });
                if let Some(q) = p["pageprops"]["wikibase_item"].as_str() {
                    h.wikidata = Some(q.to_owned());
                }
                if let Some(d) = p["pageprops"]["wikibase-shortdesc"].as_str() {
                    h.description = Some(d.to_owned());
                }
                for r in p["redirects"].as_array().into_iter().flatten() {
                    if let Some(t) = r["title"].as_str() {
                        h.redirects.push(t.to_owned());
                    }
                }
            }
        }
        Ok(by_id.into_values().collect())
    }

    fn pages(&mut self, titles: &[String]) -> anyhow::Result<Vec<RawPage>> {
        anyhow::ensure!(titles.len() <= BATCH, "at most {BATCH} titles at once");
        if titles.is_empty() {
            return Ok(Vec::new());
        }
        let joined = titles.join("|");
        let answers = self.query_all(
            WIKIPEDIA,
            &base(&[
                ("prop", "revisions|pageprops|redirects"),
                ("rvprop", "ids|content"),
                ("rvslots", "main"),
                ("ppprop", "wikibase_item"),
                ("rdlimit", "max"),
                ("redirects", "1"),
                ("titles", &joined),
            ]),
        )?;
        let mut by_id: BTreeMap<u64, RawPage> = BTreeMap::new();
        for a in &answers {
            for p in a["query"]["pages"].as_array().into_iter().flatten() {
                let (Some(id), Some(title)) = (p["pageid"].as_u64(), p["title"].as_str()) else {
                    continue; // missing or invalid
                };
                let page = by_id.entry(id).or_insert_with(|| RawPage {
                    title: title.to_owned(),
                    page_id: id,
                    revision: 0,
                    wikitext: String::new(),
                    wikidata: None,
                    redirects: Vec::new(),
                });
                if let Some(r) = p["revisions"].get(0) {
                    page.revision = r["revid"].as_u64().unwrap_or(0);
                    r["slots"]["main"]["content"]
                        .as_str()
                        .unwrap_or("")
                        .clone_into(&mut page.wikitext);
                }
                if let Some(q) = p["pageprops"]["wikibase_item"].as_str() {
                    page.wikidata = Some(q.to_owned());
                }
                for r in p["redirects"].as_array().into_iter().flatten() {
                    if let Some(t) = r["title"].as_str() {
                        page.redirects.push(t.to_owned());
                    }
                }
            }
        }
        Ok(by_id
            .into_values()
            .filter(|p| !p.wikitext.is_empty())
            .collect())
    }

    fn items(&mut self, ids: &[String]) -> anyhow::Result<BTreeMap<String, Item>> {
        anyhow::ensure!(ids.len() <= BATCH, "at most {BATCH} items at once");
        if ids.is_empty() {
            return Ok(BTreeMap::new());
        }
        let v = self.entities(ids, "claims|aliases")?;
        let mut classes: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut out = BTreeMap::new();
        for (id, e) in v["entities"].as_object().into_iter().flatten() {
            let of: Vec<String> = e["claims"]["P31"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| {
                    c["mainsnak"]["datavalue"]["value"]["id"]
                        .as_str()
                        .map(str::to_owned)
                })
                .collect();
            let aliases = e["aliases"]["en"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| a["value"].as_str().map(str::to_owned))
                .collect();
            classes.insert(id.clone(), of);
            out.insert(
                id.clone(),
                Item {
                    classes: Vec::new(),
                    aliases,
                },
            );
        }
        let unknown: Vec<String> = classes
            .values()
            .flatten()
            .filter(|c| !self.labels.contains_key(*c))
            .cloned()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        for chunk in unknown.chunks(BATCH) {
            let v = self.entities(chunk, "labels")?;
            for (id, e) in v["entities"].as_object().into_iter().flatten() {
                let label = e["labels"]["en"]["value"].as_str().unwrap_or(id);
                self.labels.insert(id.clone(), label.to_owned());
            }
        }
        for (id, of) in classes {
            if let Some(item) = out.get_mut(&id) {
                item.classes = of
                    .iter()
                    .filter_map(|c| self.labels.get(c).cloned())
                    .collect();
            }
        }
        Ok(out)
    }

    fn requests(&self) -> u64 {
        self.requests
    }
}
