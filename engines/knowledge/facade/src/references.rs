//! References and scholarly sources (KNO.7–8, CONTRACT.md *References*): a paper's reference list
//! with what is known of each entry, looked up in scholarly sources only when the person allows the
//! network; papers citing or related to a work; an open-access copy added on request; the log.

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;

use ep_bus::{CommandError, Cx};
use ep_document_contract::Reference;
use ep_inference_client::Reach;
use ep_inference_contract::Sensitivity;
use ep_knowledge_adapter_scholar::matching::{self, Printed};
use ep_knowledge_adapter_scholar::{Fetch, Lookup, OnEntry, Scholar, asks_to_wait, parse};
use ep_knowledge_contract::{
    FetchFulltext, Fetched, FindWork, FoundWork, LookedUp, NetworkEntry, NetworkSetting, Notice,
    PaperId, ReferenceEntry, ResolveReference, ScholarName, ScholarSearch, SensitivityAnswer,
    SensitivityRequest, Work, WorkIds, WorkLinks, WorkRequest, errors, events,
};
use ep_text::{ids, pmc, webpage};
use ep_workspace_contract::{Added, Paper, PaperDigest};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Knowledge;

/// Most entries kept in the network log.
const LOG: usize = 1000;
/// Version of what is kept with a paper.
const KEPT: u32 = 2;
/// After this long, an entry no source knew is looked up again.
const ASK_AGAIN_MS: u64 = 30 * 24 * 3600 * 1000;

/// What the network side holds.
#[derive(Default)]
pub(crate) struct Net {
    fetch: Option<Arc<dyn Fetch>>,
    file: Option<PathBuf>,
    setting: NetworkSetting,
    /// The client of the library open (its cache is under the library's `index/scholar`).
    scholar: Option<(PathBuf, Arc<Scholar>)>,
    log: VecDeque<NetworkEntry>,
    /// Held from reading what is kept with a paper until it is saved: entries are looked up side
    /// by side, and none may write over what another found.
    saving: Arc<tokio::sync::Mutex<()>>,
}

/// Kept with a paper: the entries looked up, by index.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Kept {
    version: u32,
    /// What was found, by the entry's text: a list read anew may number its entries otherwise.
    works: BTreeMap<String, Work>,
    /// Entries no source knew, and when they were asked for.
    #[serde(default)]
    unknown: BTreeMap<String, u64>,
    /// When the whole list was matched, and what the paper was known by then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    matched: Option<(String, u64)>,
}

impl Kept {
    /// No source knew this entry when it was asked for, not long ago.
    fn is_unknown(&self, key: &str) -> bool {
        !self.works.contains_key(key) && self.unknown.get(key).is_some_and(|t| recent(*t))
    }
}

fn recent(ms: u64) -> bool {
    now_ms().saturating_sub(ms) < ASK_AGAIN_MS
}

/// A work from the entry alone (no network).
/// A title as the PDF's text layer gives it, tidied: an accent set apart from its letter is put
/// back on it ("Castell ´ o" → "Castelló") or dropped when it belongs to nothing, and a word broken
/// at the end of a line is joined ("predic- tive" → "predictive").
fn tidy_title(s: &str) -> String {
    const MARKS: [(char, &str, &str); 6] = [
        ('\u{b4}', "aeiouyncszAEIOUY", "áéíóúýńćśźÁÉÍÓÚÝ"),
        ('\u{2c7}', "cszrneCSZRNE", "čšžřňěČŠŽŘŇĚ"),
        ('\u{a8}', "aeiouyAEIOU", "äëïöüÿÄËÏÖÜ"),
        ('\u{2dc}', "anoANO", "ãñõÃÑÕ"),
        ('\u{2c6}', "aeiouAEIOU", "âêîôûÂÊÎÔÛ"),
        ('`', "aeiouAEIOU", "àèìòùÀÈÌÒÙ"),
    ];
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let Some((_, from, to)) = MARKS.iter().find(|(m, _, _)| *m == chars[i]) else {
            out.push(chars[i]);
            i += 1;
            continue;
        };
        let mut j = i + 1;
        while chars.get(j) == Some(&' ') {
            j += 1;
        }
        let after_letter = out
            .trim_end()
            .chars()
            .last()
            .is_some_and(char::is_alphabetic);
        let fragment = j == i + 1 || chars.get(j + 1).is_none_or(|x| !x.is_alphabetic());
        let k = chars
            .get(j)
            .and_then(|n| from.chars().position(|f| f == *n));
        match k {
            // The accent's letter: put together again.
            Some(k) if after_letter && fragment => {
                let kept = out.trim_end().len();
                out.truncate(kept);
                out.extend(to.chars().nth(k));
                i = j + 1;
            }
            // An accent that belongs to nothing is left out.
            _ => i += 1,
        }
    }
    // A word broken at the end of a line: "predic- tive".
    let words: Vec<&str> = out.split_whitespace().collect();
    let mut joined = String::new();
    for (n, w) in words.iter().enumerate() {
        joined.push_str(w);
        let broken = w.chars().count() > 1
            && w.ends_with('-')
            && words
                .get(n + 1)
                .is_some_and(|x| x.starts_with(char::is_lowercase));
        if broken {
            joined.pop();
        } else if n + 1 < words.len() {
            joined.push(' ');
        }
    }
    joined
}

fn entry_work(r: &Reference) -> Work {
    let doi = r.doi.as_deref().and_then(ids::doi);
    let arxiv = r.arxiv.as_deref().and_then(ids::arxiv);
    Work {
        links: WorkLinks {
            pdf: arxiv.as_ref().map(|a| format!("https://arxiv.org/pdf/{a}")),
            doi: doi.as_ref().map(|d| format!("https://doi.org/{d}")),
            page: r
                .url
                .clone()
                .or_else(|| arxiv.as_ref().map(|a| format!("https://arxiv.org/abs/{a}"))),
            copies: vec![],
        },
        open_access: arxiv.is_some(),
        ids: WorkIds {
            doi,
            arxiv,
            ..WorkIds::default()
        },
        title: tidy_title(r.title.as_deref().unwrap_or(&r.text)),
        authors: r.authors.clone(),
        year: r.year.as_deref().and_then(|y| y.get(..4)?.parse().ok()),
        sources: vec![ScholarName::Entry],
        ..Work::default()
    }
}

/// What to look an entry up by.
fn lookup(r: &Reference) -> Lookup {
    Lookup {
        entry: Some(r.text.clone()),
        doi: r.doi.clone(),
        arxiv: r.arxiv.clone(),
        title: r
            .title
            .clone()
            .filter(|t| t.split_whitespace().count() >= 3),
        author: r.authors.first().map(|a| family(a)),
        year: r.year.as_deref().and_then(|y| y.get(..4)?.parse().ok()),
    }
}

/// The family name in "Raissi, M.", "M. Raissi" or "Raissi M".
fn family(author: &str) -> String {
    let a = author.trim();
    if let Some((f, _)) = a.split_once(',') {
        return f.trim().to_string();
    }
    let initials =
        |w: &str| w.chars().count() <= 3 && w.chars().all(|c| c.is_uppercase() || c == '.');
    let words: Vec<&str> = a.split_whitespace().collect();
    let names: Vec<&str> = words.iter().copied().filter(|w| !initials(w)).collect();
    if words.last().is_some_and(|w| initials(w)) && !names.is_empty() {
        return names.join(" ");
    }
    words.last().copied().unwrap_or(a).to_string()
}

/// What an entry's findings are kept under: its letters and digits.
fn key(r: &Reference) -> String {
    let letters: String = r.text.chars().filter(|c| c.is_alphanumeric()).collect();
    blake3::hash(letters.to_lowercase().as_bytes()).to_hex()[..16].to_string()
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// The paper in the library that is this work, by DOI or title.
fn in_library(w: &Work, papers: &[Paper]) -> Option<PaperId> {
    papers
        .iter()
        .find(|p| {
            (w.ids.doi.is_some() && p.doi.as_deref().and_then(ids::doi) == w.ids.doi)
                || p.title.as_deref().is_some_and(|t| {
                    t.split_whitespace().count() >= 3 && parse::same_work(t, None, w)
                })
        })
        .map(|p| p.id)
}

fn network_failed(e: &str) -> CommandError {
    let kind = if asks_to_wait(e) {
        errors::SOURCES_WAIT
    } else {
        errors::SOURCE_FAILED
    };
    CommandError::failed(kind, e.to_string())
}

impl Knowledge {
    /// Ask scholarly sources through `fetch` (the network, or recorded answers in tests); the
    /// person's choice is kept in `setting` (off until they turn it on).
    pub fn use_scholar(&self, fetch: Arc<dyn Fetch>, setting: Option<PathBuf>) {
        let mut n = self.net.lock();
        n.setting = setting
            .as_ref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        n.fetch = Some(fetch);
        n.file = setting;
        n.scholar = None;
    }

    pub(crate) fn network_setting(&self) -> NetworkSetting {
        let mut s = self.net.lock().setting.clone();
        // Air-gapped: nothing is asked, whatever was allowed before.
        s.allowed &= !s.air_gapped;
        s
    }

    /// Mark this call with the papers whose text it sends to a model.
    pub(crate) async fn mark(
        &self,
        cx: &Cx,
        papers: Option<Vec<PaperId>>,
        files: Vec<String>,
    ) -> ep_inference_client::Marked {
        let said = self
            .sensitivity_answer(cx, SensitivityRequest { papers, files })
            .await
            .unwrap_or(SensitivityAnswer {
                local_only: true,
                papers: vec![],
            });
        let reach = Reach {
            sensitivity: if said.local_only {
                Sensitivity::LocalOnly
            } else {
                Sensitivity::Any
            },
            papers: said.papers,
        };
        self.model.mark(cx, reach)
    }

    /// The text of these papers must stay here: the app is air-gapped, or one of them is kept
    /// offline (itself or by a folder). Unknown counts as offline.
    pub(crate) async fn sensitivity_answer(
        &self,
        cx: &Cx,
        i: SensitivityRequest,
    ) -> Result<SensitivityAnswer, CommandError> {
        if self.net.lock().setting.air_gapped {
            return Ok(SensitivityAnswer {
                local_only: true,
                papers: vec![],
            });
        }
        let library = i.papers.is_none();
        let gap: Result<Value, CommandError> = self
            .call(
                cx,
                "workspace.air_gap",
                json!({ "papers": i.papers.unwrap_or_default(), "files": i.files, "library": library }),
            )
            .await;
        let gap = gap.unwrap_or_default();
        Ok(SensitivityAnswer {
            local_only: gap["air_gapped"].as_bool().unwrap_or(true),
            papers: serde_json::from_value(gap["papers"].clone()).unwrap_or_default(),
        })
    }

    /// This call may send text off this computer (web, scholarly sources).
    pub(crate) fn may_go_out(&self, cx: &Cx) -> bool {
        self.network_setting().allowed && self.model.sensitivity(cx) == Sensitivity::Any
    }

    pub(crate) fn set_network(&self, s: NetworkSetting) -> Result<NetworkSetting, CommandError> {
        let mut n = self.net.lock();
        if let Some(f) = &n.file {
            if let Some(d) = f.parent() {
                std::fs::create_dir_all(d)
                    .map_err(|e| CommandError::failed("io", e.to_string()))?;
            }
            let text = serde_json::to_string_pretty(&s).unwrap_or_default();
            std::fs::write(f, text).map_err(|e| CommandError::failed("io", e.to_string()))?;
        }
        n.setting = s;
        drop(n);
        Ok(self.network_setting())
    }

    pub(crate) fn network_log(&self, limit: usize) -> Vec<NetworkEntry> {
        self.net
            .lock()
            .log
            .iter()
            .rev()
            .take(limit)
            .cloned()
            .collect()
    }

    /// Keep a request in the log and say so.
    fn log_request(&self, e: &NetworkEntry) {
        {
            let mut n = self.net.lock();
            n.log.push_back(e.clone());
            while n.log.len() > LOG {
                n.log.pop_front();
            }
        }
        if let Ok(b) = self.model.link().bus() {
            b.events().publish(events::NETWORK, json!(e), e.at_ms);
        }
    }

    /// A request made elsewhere in the app: a model on another computer, a download.
    pub(crate) fn other_request(&self, data: &serde_json::Value, at_ms: i64) {
        let number = |k: &str| data[k].as_u64().unwrap_or(0);
        self.log_request(&NetworkEntry {
            at_ms,
            purpose: serde_json::from_value(data["purpose"].clone()).unwrap_or_default(),
            source: ScholarName::Entry,
            name: data["name"].as_str().map(str::to_string),
            url: data["url"].as_str().unwrap_or_default().to_string(),
            status: u16::try_from(number("status")).unwrap_or(0),
            ms: u32::try_from(number("ms")).unwrap_or(u32::MAX),
            cached: false,
        });
    }

    /// The client, when the person allows the network.
    async fn scholar(&self, cx: &Cx) -> Result<Arc<Scholar>, CommandError> {
        let st = self.store(cx).await?;
        let cache = st.dir.join("scholar");
        let mut n = self.net.lock();
        if !n.setting.allowed || n.setting.air_gapped {
            return Err(CommandError::failed(
                errors::NETWORK_OFF,
                "looking up references needs the network; allow it in Settings",
            ));
        }
        if let Some((d, s)) = &n.scholar
            && *d == cache
        {
            return Ok(s.clone());
        }
        let fetch = n
            .fetch
            .clone()
            .ok_or_else(|| CommandError::failed(errors::NETWORK_OFF, "no network here"))?;
        let me = self.me.read().clone();
        let on: OnEntry = Arc::new(move |e: &NetworkEntry| {
            if let Some(k) = me.upgrade() {
                k.log_request(e);
            }
        });
        let s = Arc::new(Scholar::new(fetch, Some(cache.clone())).on_entry(on));
        n.scholar = Some((cache, s.clone()));
        Ok(s)
    }

    async fn reference_list(
        &self,
        cx: &Cx,
        paper: PaperId,
    ) -> Result<Vec<Reference>, CommandError> {
        let item = self.item(cx, paper).await?;
        self.call(cx, "document.references", json!({ "file": item.file }))
            .await
    }

    async fn kept_works(&self, cx: &Cx, paper: PaperId) -> Result<Kept, CommandError> {
        let v: Vec<PaperDigest> = self
            .call(cx, "workspace.get_references", json!({ "papers": [paper] }))
            .await?;
        Ok(v.into_iter()
            .next()
            .and_then(|d| serde_json::from_value::<Kept>(d.data).ok())
            .filter(|k| k.version == KEPT)
            .unwrap_or_default())
    }

    async fn all_papers(&self, cx: &Cx) -> Vec<Paper> {
        self.call(
            cx,
            "workspace.list_papers",
            json!({ "limit": 10_000, "offset": 0, "sort": "added" }),
        )
        .await
        .unwrap_or_default()
    }

    /// A paper's reference list, with what is known of each entry.
    ///
    /// # Errors
    /// The paper or its text could not be read.
    pub async fn references(
        &self,
        cx: &Cx,
        paper: PaperId,
    ) -> Result<Vec<ReferenceEntry>, CommandError> {
        let refs = self.reference_list(cx, paper).await?;
        let kept = self.kept_works(cx, paper).await?;
        let papers = self.all_papers(cx).await;
        Ok(refs
            .iter()
            .map(|r| {
                let k = key(r);
                let looked = kept.works.get(&k).cloned();
                let unknown = kept.is_unknown(&k);
                let resolved = looked.is_some();
                let work = looked.unwrap_or_else(|| entry_work(r));
                ReferenceEntry {
                    index: r.index,
                    label: r.label.clone(),
                    text: r.text.clone(),
                    page: r.page,
                    rect: r.rect,
                    in_library: in_library(&work, &papers).filter(|p| *p != paper),
                    work: Some(work),
                    resolved,
                    unknown,
                }
            })
            .collect())
    }

    /// One entry as a work: from the entry alone, or looked up in scholarly sources.
    ///
    /// # Errors
    /// No such entry; the network is not allowed; every source failed.
    pub async fn resolve_reference(
        &self,
        cx: &Cx,
        i: ResolveReference,
    ) -> Result<Work, CommandError> {
        let refs = self.reference_list(cx, i.paper).await?;
        let r = refs.iter().find(|r| r.index == i.index).ok_or_else(|| {
            CommandError::failed(
                "not_found",
                format!("the paper has no reference {}", i.index),
            )
        })?;
        let k = key(r);
        let kept = self.kept_works(cx, i.paper).await?;
        if let Some(w) = kept.works.get(&k) {
            return Ok(w.clone());
        }
        let offline = entry_work(r);
        if !i.network || kept.is_unknown(&k) {
            return Ok(offline);
        }
        let _mark = self.mark(cx, Some(vec![i.paper]), vec![]).await;
        if self.model.sensitivity(cx) != Sensitivity::Any {
            return Err(CommandError::failed(
                errors::NETWORK_OFF,
                "this paper is kept offline: its references are not looked up",
            ));
        }
        let scholar = self.scholar(cx).await?;
        let found = scholar
            .resolve(&lookup(r))
            .await
            .map_err(|e| network_failed(&e))?;
        let saving = self.net.lock().saving.clone();
        let _one = saving.lock().await;
        // Read again: another entry may have been kept while this one was looked up.
        let mut kept = self.kept_works(cx, i.paper).await?;
        kept.version = KEPT;
        let w = if let Some(found) = found {
            let mut w = parse::merge(found, offline);
            w.sources.retain(|s| *s != ScholarName::Entry);
            kept.unknown.remove(&k);
            kept.works.insert(k, w.clone());
            w
        } else {
            kept.unknown.insert(k, now_ms());
            offline
        };
        let _: Option<()> = self
            .call(
                cx,
                "workspace.save_references",
                json!({ "paper": i.paper, "data": kept }),
            )
            .await?;
        Ok(w)
    }

    /// The whole reference list matched with the works the sources say the paper cites: a request
    /// or two for all of it, where looking entries up takes some for each. How many were found;
    /// the others are left to `resolve_reference`.
    ///
    /// # Errors
    /// The network is not allowed; every source failed.
    pub async fn match_references(&self, cx: &Cx, paper: PaperId) -> Result<u32, CommandError> {
        let refs = self.reference_list(cx, paper).await?;
        let kept = self.kept_works(cx, paper).await?;
        let open: Vec<&Reference> = refs
            .iter()
            .filter(|r| !kept.works.contains_key(&key(r)))
            .collect();
        if open.is_empty() {
            return Ok(0);
        }
        let p: Paper = self
            .call(cx, "workspace.get_paper", json!({ "id": paper }))
            .await?;
        // What the sources say it cites was read not long ago: the rest is not in there.
        let known_by = format!(
            "{}|{}",
            p.doi.as_deref().unwrap_or_default(),
            p.title.as_deref().unwrap_or_default()
        );
        if kept
            .matched
            .is_some_and(|(by, at)| by == known_by && recent(at))
        {
            return Ok(0);
        }
        let _mark = self.mark(cx, Some(vec![paper]), vec![]).await;
        if self.model.sensitivity(cx) != Sensitivity::Any {
            return Err(CommandError::failed(
                errors::NETWORK_OFF,
                "this paper is kept offline: its references are not looked up",
            ));
        }
        let scholar = self.scholar(cx).await?;
        let doi = p.doi.as_deref().and_then(ids::doi);
        let this = if doi.is_some() {
            Some(Work {
                ids: WorkIds {
                    doi,
                    ..WorkIds::default()
                },
                ..Work::default()
            })
        } else {
            let l = Lookup {
                title: p.title.filter(|t| t.split_whitespace().count() >= 3),
                author: p.authors.first().map(|a| family(a)),
                ..Lookup::default()
            };
            scholar.find(&l).await.map_err(|e| network_failed(&e))?
        };
        let cited = match this {
            Some(this) => scholar
                .references(&this, 200)
                .await
                .map_err(|e| network_failed(&e))?,
            None => vec![],
        };
        let mut found = BTreeMap::new();
        for r in open {
            let l = lookup(r);
            let by_id = cited.iter().find(|w| {
                let doi = l.doi.as_deref().and_then(ids::doi);
                doi.is_some() && doi == w.ids.doi
            });
            let work = by_id.cloned().or_else(|| {
                let printed = Printed {
                    entry: &r.text,
                    title: l.title.as_deref(),
                    year: l.year,
                };
                matching::best(printed, cited.iter().cloned().map(Into::into).collect())
            });
            if let Some(w) = work {
                let mut w = parse::merge(w, entry_work(r));
                w.sources.retain(|s| *s != ScholarName::Entry);
                found.insert(key(r), w);
            }
        }
        let n = u32::try_from(found.len()).unwrap_or(u32::MAX);
        let saving = self.net.lock().saving.clone();
        let _one = saving.lock().await;
        let mut kept = self.kept_works(cx, paper).await?;
        kept.version = KEPT;
        kept.unknown.retain(|k, _| !found.contains_key(k));
        kept.works.extend(found);
        kept.matched = Some((known_by, now_ms()));
        let _: Option<()> = self
            .call(
                cx,
                "workspace.save_references",
                json!({ "paper": paper, "data": kept }),
            )
            .await?;
        Ok(n)
    }

    /// Works matching words.
    ///
    /// # Errors
    /// The network is not allowed; every source failed.
    pub async fn scholar_search(
        &self,
        cx: &Cx,
        i: ScholarSearch,
    ) -> Result<Vec<Work>, CommandError> {
        let s = self.scholar(cx).await?;
        s.search(
            &i.query,
            &i.sources.unwrap_or_default(),
            i.limit.unwrap_or(10).clamp(1, 50),
        )
        .await
        .map_err(|e| network_failed(&e))
    }

    /// Papers citing a work.
    ///
    /// # Errors
    /// The network is not allowed; every source failed.
    pub async fn citing(&self, cx: &Cx, i: WorkRequest) -> Result<Vec<Work>, CommandError> {
        let s = self.scholar(cx).await?;
        s.citing(&i.work, i.limit.unwrap_or(10).clamp(1, 50))
            .await
            .map_err(|e| network_failed(&e))
    }

    /// The comments on a work, the replies, corrections and retractions.
    ///
    /// # Errors
    /// The network is not allowed; every source failed.
    pub async fn notices(&self, cx: &Cx, i: WorkRequest) -> Result<Vec<Notice>, CommandError> {
        let s = self.scholar(cx).await?;
        s.notices(&i.work).await.map_err(|e| network_failed(&e))
    }

    /// The works a work cites.
    ///
    /// # Errors
    /// The network is not allowed; every source failed.
    pub async fn work_references(
        &self,
        cx: &Cx,
        i: WorkRequest,
    ) -> Result<Vec<Work>, CommandError> {
        let s = self.scholar(cx).await?;
        s.references(&i.work, i.limit.unwrap_or(10).clamp(1, 50))
            .await
            .map_err(|e| network_failed(&e))
    }

    /// Papers related to a work.
    ///
    /// # Errors
    /// The network is not allowed; every source failed.
    pub async fn related(&self, cx: &Cx, i: WorkRequest) -> Result<Vec<Work>, CommandError> {
        let s = self.scholar(cx).await?;
        s.related(&i.work, i.limit.unwrap_or(10).clamp(1, 50))
            .await
            .map_err(|e| network_failed(&e))
    }

    /// A work by its DOI, with the paper of the library that has it.
    ///
    /// # Errors
    /// The network is not allowed; no source knows it; one could not be asked.
    pub async fn find_work(&self, cx: &Cx, i: FindWork) -> Result<FoundWork, CommandError> {
        let unknown = |why: String| CommandError::failed(errors::UNKNOWN_WORK, why);
        let doi =
            ids::doi(&i.doi).ok_or_else(|| unknown(format!("{} is not a DOI", i.doi.trim())))?;
        let s = self.scholar(cx).await?;
        // The DOI arXiv gives a preprint holds its id: Crossref does not know these.
        let arxiv = doi.strip_prefix("10.48550/arxiv.").and_then(ids::arxiv);
        let l = Lookup {
            doi: Some(doi.clone()),
            arxiv,
            ..Lookup::default()
        };
        let mut work = s
            .resolve(&l)
            .await
            .map_err(|e| network_failed(&e))?
            .ok_or_else(|| unknown(format!("no source knows {doi}")))?;
        // arXiv gives every paper it has to everyone.
        if let Some(a) = &work.ids.arxiv {
            let copy = format!("https://arxiv.org/pdf/{a}");
            let links = &mut work.links;
            if links.pdf.is_none() {
                links.pdf = Some(copy);
            } else if links.pdf.as_ref() != Some(&copy) && !links.copies.contains(&copy) {
                links.copies.push(copy);
            }
            work.open_access = true;
        }
        let in_library = self
            .all_papers(cx)
            .await
            .iter()
            .find(|p| p.doi.as_deref().and_then(ids::doi).as_ref() == Some(&doi))
            .map(|p| p.id);
        Ok(FoundWork { work, in_library })
    }

    /// The details of a paper from scholarly sources, by its DOI or arXiv id: asked once, kept with
    /// the paper. Nothing is asked for a paper that is kept offline.
    ///
    /// # Errors
    /// There is no such paper; a source could not be asked (it is asked again another time).
    pub async fn look_up_paper(&self, cx: &Cx, id: PaperId) -> Result<LookedUp, CommandError> {
        let p: Paper = self
            .call(cx, "workspace.get_paper", json!({ "id": id }))
            .await?;
        let Some(doi) = known_as(&p).filter(|_| p.looked_up_ms.is_none()) else {
            return Ok(LookedUp::default());
        };
        let one = SensitivityRequest {
            papers: Some(vec![id]),
            files: vec![],
        };
        if !self.network_setting().allowed || self.sensitivity_answer(cx, one).await?.local_only {
            return Ok(LookedUp::default());
        }
        let work = match self.find_work(cx, FindWork { doi: doi.clone() }).await {
            Ok(f) => Some(f.work),
            Err(CommandError::Failed { kind, .. }) if kind == errors::UNKNOWN_WORK => None,
            Err(e) => return Err(e),
        };
        // The first DOI of a page may be that of another work.
        let work = match work {
            Some(w) if self.is_this(cx, &p, &w).await => Some(w),
            _ => None,
        };
        let mut said = json!({
            "id": id,
            "source": p.metadata_source.clone().unwrap_or_default(),
            "looked_up": true,
        });
        if let Some(w) = &work {
            said["source"] = json!("scholar");
            said["doi"] = json!(doi);
            said["title"] = json!(Some(&w.title).filter(|t| !t.trim().is_empty()));
            said["authors"] = json!(Some(&w.authors).filter(|a| !a.is_empty()));
            said["year"] = json!(w.year);
            said["venue"] = json!(w.venue);
        }
        let _: Paper = self.call(cx, "workspace.set_paper_metadata", said).await?;
        Ok(LookedUp {
            asked: true,
            found: work.is_some(),
        })
    }

    /// Whether a work is this paper: its title is the paper's, or stands on its first page.
    async fn is_this(&self, cx: &Cx, p: &Paper, w: &Work) -> bool {
        if p.title.as_deref().is_some_and(|t| holds_title(t, &w.title)) {
            return true;
        }
        let page: Result<Value, _> = self
            .call(
                cx,
                "document.text",
                json!({ "file": p.file, "page": 1, "background": true }),
            )
            .await;
        page.is_ok_and(|v| holds_title(v["text"].as_str().unwrap_or_default(), &w.title))
    }

    /// The open-access copy of a work, added to the library (a person's action) with what the
    /// sources know of it. The copies known are tried in turn.
    ///
    /// # Errors
    /// No free copy; the network is not allowed; none could be had or is a PDF.
    pub async fn fetch_fulltext(&self, cx: &Cx, i: FetchFulltext) -> Result<Fetched, CommandError> {
        let w = &i.work;
        let places = places_of(w);
        if places.is_empty() {
            return Err(CommandError::failed(
                errors::NOT_OPEN_ACCESS,
                "no open-access copy is known",
            ));
        }
        let s = self.scholar(cx).await?;
        let mut missed = vec![];
        for place in places {
            let had = match &place {
                Place::Web(url) => download_pdf(&s, w, url).await.map(|b| (url.clone(), b)),
                Place::Pmc(id) => from_pmc(&s, id).await,
            };
            match had {
                Ok((url, bytes)) => {
                    let paper = self.add_copy(cx, w, &url, &bytes).await?;
                    return Ok(Fetched { paper });
                }
                Err(miss) => missed.push((place.site(), miss)),
            }
        }
        Err(no_copy(&missed))
    }

    /// Put a downloaded copy into the library with the details of its work.
    async fn add_copy(
        &self,
        cx: &Cx,
        w: &Work,
        url: &str,
        bytes: &[u8],
    ) -> Result<PaperId, CommandError> {
        let dir = std::env::temp_dir().join("quodpaper-fetched");
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|e| CommandError::failed("io", e.to_string()))?;
        let name: String = w
            .title
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == ' ' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .take(80)
            .collect();
        let path = dir.join(format!("{}.pdf", name.trim()));
        tokio::fs::write(&path, bytes)
            .await
            .map_err(|e| CommandError::failed("io", e.to_string()))?;
        let added: Result<Added, _> = self
            .call(
                cx,
                "workspace.add_file",
                json!({ "path": path.to_string_lossy(), "source_url": url }),
            )
            .await;
        let _ = tokio::fs::remove_file(&path).await;
        let added = added?;
        let paper = added.paper.id;
        // A paper that was here keeps its details: the person may have corrected them.
        if !(added.already_present && added.paper.metadata_source.is_some()) {
            // The number of pages, and what the sources left out, from the file itself.
            let file: Value = self
                .call(cx, "document.metadata", json!({ "file": added.paper.file }))
                .await
                .unwrap_or_default();
            let title = (!w.title.trim().is_empty()).then(|| json!(w.title));
            let authors = (!w.authors.is_empty()).then(|| json!(w.authors));
            let doi = w.ids.doi.as_ref().map(|d| json!(d));
            let or_file = |known: Option<Value>, key: &str| known.unwrap_or(file[key].clone());
            let _: Paper = self
                .call(
                    cx,
                    "workspace.set_paper_metadata",
                    json!({
                        "id": paper,
                        "title": or_file(title, "title"),
                        "authors": or_file(authors, "authors"),
                        "doi": or_file(doi, "doi"),
                        "pages": file["pages"],
                        "year": w.year,
                        "venue": w.venue,
                        "source": "scholar",
                        "looked_up": true,
                    }),
                )
                .await?;
        }
        Ok(paper)
    }
}

/// The DOI of a paper, or the one arXiv gives the paper it was downloaded as.
fn known_as(p: &Paper) -> Option<String> {
    let from_arxiv = || {
        let url = p.source_url.as_deref()?;
        let rest = url.split_once("://")?.1;
        let host = rest.split('/').next()?;
        let id = (host == "arxiv.org" || host.ends_with(".arxiv.org"))
            .then(|| ids::arxiv(rest.split(['?', '#']).next()?))
            .flatten()?;
        Some(format!("10.48550/arxiv.{id}"))
    };
    p.doi.as_deref().and_then(ids::doi).or_else(from_arxiv)
}

/// Whether nearly all words of `title` stand in `text`.
fn holds_title(text: &str, title: &str) -> bool {
    let there: std::collections::HashSet<String> =
        ep_knowledge_core::content(&text.to_lowercase()).collect();
    let words: Vec<String> = ep_knowledge_core::content(&title.to_lowercase()).collect();
    let held = words.iter().filter(|w| there.contains(*w)).count();
    !words.is_empty() && held * 4 >= words.len() * 3
}

/// Where a free copy of a work can be asked for.
#[derive(Debug, PartialEq, Eq)]
enum Place {
    /// An address on the web.
    Web(String),
    /// The open data store of PubMed Central, by the paper's number there.
    Pmc(String),
}

impl Place {
    /// Its name for people.
    fn site(&self) -> String {
        match self {
            Self::Web(url) => url.split('/').nth(2).unwrap_or(url).to_string(),
            Self::Pmc(_) => "PubMed Central".into(),
        }
    }
}

/// Where the free copies of a work are, in the order they are tried: the one the sources name
/// first, PubMed Central (the published version), then the others. The websites of PubMed Central
/// and Europe PMC give papers to browsers alone, so its store for programs is asked in their place.
fn places_of(w: &Work) -> Vec<Place> {
    if !w.open_access {
        return vec![];
    }
    let links = || w.links.pdf.iter().chain(&w.links.copies);
    let stored = w.ids.pmcid.as_deref().and_then(pmc::id);
    let stored = stored.or_else(|| links().find_map(|u| pmc::id_of(u)));
    let mut out: Vec<Place> = vec![];
    for url in links() {
        let web = url.starts_with("https://") || url.starts_with("http://");
        let place = Place::Web(url.clone());
        if web && pmc::id_of(url).is_none() && !out.contains(&place) {
            out.push(place);
        }
    }
    if let Some(id) = stored {
        let first = out.first() == w.links.pdf.clone().map(Place::Web).as_ref();
        out.insert(usize::from(first && !out.is_empty()), Place::Pmc(id));
    }
    out
}

/// Why a place gave no PDF; the one that helps the person most comes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Miss {
    /// It did not let the app have it.
    Refused,
    /// It did not answer, or is out of order.
    NoAnswer,
    /// There is a page, without a PDF.
    NoPdf,
    /// There is nothing any more.
    Missing,
}

impl Miss {
    /// From what the client says of a download.
    fn of(why: &str) -> Self {
        match why.strip_prefix("HTTP ").and_then(|s| s.parse().ok()) {
            Some(404 | 410) => Self::Missing,
            Some(400..=499) => Self::Refused,
            _ => Self::NoAnswer,
        }
    }

    const fn kind(self) -> &'static str {
        match self {
            Self::Refused => errors::COPY_REFUSED,
            Self::NoAnswer => errors::COPY_NO_ANSWER,
            Self::NoPdf => errors::COPY_NO_PDF,
            Self::Missing => errors::COPY_MISSING,
        }
    }

    const fn words(self) -> &'static str {
        match self {
            Self::Refused => "did not let the app download it",
            Self::NoAnswer => "did not answer",
            Self::NoPdf => "has a page without a PDF",
            Self::Missing => "has nothing there any more",
        }
    }
}

/// What every place said, under the kind that helps most.
fn no_copy(missed: &[(String, Miss)]) -> CommandError {
    let kind = missed.iter().map(|(_, m)| *m).min();
    let said: Vec<String> = missed
        .iter()
        .map(|(site, m)| format!("{site} {}", m.words()))
        .collect();
    CommandError::failed(
        kind.map_or(errors::NOT_OPEN_ACCESS, Miss::kind),
        said.join("; "),
    )
}

/// The PDF of a paper in the store of PubMed Central, with its address there. A paper it does not
/// hold is one its publisher lets it show in the browser alone.
async fn from_pmc(s: &Scholar, id: &str) -> Result<(String, Vec<u8>), Miss> {
    let ask = |url: String| async move {
        let had = s.download(ScholarName::EuropePmc, &url).await;
        had.map_err(|e| Miss::of(&e)).map(|b| (url, b))
    };
    let (_, list) = ask(pmc::list(id)).await?;
    let url = pmc::pdf(&String::from_utf8_lossy(&list), id).ok_or(Miss::Refused)?;
    let (url, bytes) = ask(url).await?;
    if webpage::is_pdf(&bytes) {
        Ok((url, bytes))
    } else {
        Err(Miss::NoPdf)
    }
}

/// The PDF at `url`, or the one a paper's page there names.
async fn download_pdf(s: &Scholar, w: &Work, url: &str) -> Result<Vec<u8>, Miss> {
    let source = if url.contains("arxiv.org") {
        ScholarName::Arxiv
    } else {
        *w.sources.first().unwrap_or(&ScholarName::OpenAlex)
    };
    let bytes = s.download(source, url).await.map_err(|e| Miss::of(&e))?;
    if webpage::is_pdf(&bytes) {
        return Ok(bytes);
    }
    let named = webpage::pdf_of(&String::from_utf8_lossy(&bytes), url).ok_or(Miss::NoPdf)?;
    let bytes = s.download(source, &named).await.map_err(|e| Miss::of(&e))?;
    if webpage::is_pdf(&bytes) {
        Ok(bytes)
    } else {
        Err(Miss::NoPdf)
    }
}

#[cfg(test)]
mod tests {
    use ep_knowledge_contract::Work;
    use serde_json::json;

    use super::{Miss, Place, no_copy, places_of, tidy_title};

    #[test]
    fn a_work_is_asked_of_every_free_place_that_serves_programs() {
        let work = |v: serde_json::Value| -> Work { serde_json::from_value(v).unwrap() };
        let web = |u: &str| Place::Web(u.into());
        let pmc = || Place::Pmc("PMC1234567".into());
        let w = work(
            json!({ "title": "A", "open_access": true, "ids": { "pmcid": "1234567" },
            "links": { "pdf": "https://a.example/1.pdf", "copies": [
                "https://pmc.ncbi.nlm.nih.gov/articles/PMC1234567/pdf/", "https://b.example/1.pdf" ] } }),
        );
        assert_eq!(
            places_of(&w),
            [
                web("https://a.example/1.pdf"),
                pmc(),
                web("https://b.example/1.pdf")
            ]
        );
        // Its number alone is enough, and an address of the website names it too.
        for v in [
            json!({ "ids": { "pmcid": "PMC1234567" } }),
            json!({ "links": { "pdf": "https://europepmc.org/articles/PMC1234567?pdf=render" } }),
        ] {
            let mut v = v;
            v["title"] = "A".into();
            v["open_access"] = true.into();
            assert_eq!(places_of(&work(v)), [pmc()]);
        }
        let closed =
            json!({ "title": "A", "open_access": false, "ids": { "pmcid": "PMC1234567" } });
        assert_eq!(places_of(&work(closed)).len(), 0);
    }

    #[test]
    fn why_no_copy_came_is_said_for_every_place() {
        let missed = [
            ("old.example".to_string(), Miss::of("HTTP 404")),
            ("a.example".to_string(), Miss::of("HTTP 403")),
            ("b.example".to_string(), Miss::of("timed out")),
        ];
        let e = format!("{:?}", no_copy(&missed));
        assert!(e.contains("copy_refused"), "{e}");
        assert!(
            e.contains("a.example did not let the app download it"),
            "{e}"
        );
        assert!(e.contains("b.example did not answer"), "{e}");
        assert_eq!(no_copy(&missed[..1]), no_copy(&[missed[0].clone()]));
        assert!(format!("{:?}", no_copy(&missed[..1])).contains("copy_missing"));
        assert_eq!(Miss::of("HTTP 503"), Miss::NoAnswer);
    }

    #[test]
    fn a_title_is_tidied_of_what_the_text_layer_breaks() {
        assert_eq!(tidy_title("Costa-Castell \u{b4} o"), "Costa-Castelló");
        assert_eq!(
            tidy_title("\u{b4} All you need to know about model"),
            "All you need to know about model"
        );
        assert_eq!(
            tidy_title("Beyond the- \u{2c7} ory: the challenge"),
            "Beyond theory: the challenge"
        );
        assert_eq!(
            tidy_title("Model predic- \u{b4} tive control"),
            "Model predictive control"
        );
        assert_eq!(tidy_title("State of \u{b4} the art"), "State of the art");
        assert_eq!(
            tidy_title("Data-driven control of non-linear systems"),
            "Data-driven control of non-linear systems"
        );
    }
}
