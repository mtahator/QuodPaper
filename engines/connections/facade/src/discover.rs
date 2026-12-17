//! Discover from one paper (design §18): its references and the works citing it, as many levels
//! as the person chose, read through the Knowledge engine, embedded, and laid out in 3D.

use std::collections::{BTreeSet, HashMap};

use ep_bus::{CommandError, Cx};
use ep_connections_contract::work::{
    CiteLink, DiscoverRequest, DiscoveredWork, Discovery, Reached,
};
use ep_connections_contract::{PaperId, errors, events};
use ep_connections_core::discover::{self, Walked, work_key};
use ep_connections_core::map::meaning_vector;
use ep_knowledge_contract::{NetworkSetting, Work, WorkIds};
use ep_workspace_contract::Paper;
use serde_json::json;

use crate::{Connections, failed, store_failed};

/// Most works in one walk.
pub const MAX_WORKS: usize = 200;
/// Characters of "title. abstract" embedded.
const EMBED_CHARS: usize = 900;
const MEMO: &str = "discovery";

fn key_of(w: &Work) -> String {
    work_key(
        w.ids.doi.as_deref(),
        w.ids.arxiv.as_deref(),
        w.ids.openalex.as_deref(),
        &w.title,
    )
}

fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// The works found so far, one record per work.
struct Walk {
    works: Vec<DiscoveredWork>,
    keys: HashMap<String, usize>,
    links: BTreeSet<(usize, usize)>,
    capped: bool,
}

impl Walk {
    /// The index of a work, added when it is new and there is room.
    fn add(&mut self, w: Work, level: u8, reached: Reached, via: usize) -> Option<usize> {
        let k = key_of(&w);
        if let Some(i) = self.keys.get(&k) {
            return Some(*i);
        }
        if self.works.len() >= MAX_WORKS {
            self.capped = true;
            return None;
        }
        let i = self.works.len();
        self.keys.insert(k, i);
        self.works.push(DiscoveredWork {
            work: w,
            level,
            reached,
            via: Some(via),
            at: [0.0; 3],
            cluster: None,
            in_library: None,
            embedded: false,
        });
        Some(i)
    }
}

impl Connections {
    /// Walk the references and citations of one paper (design §18).
    #[allow(clippy::too_many_lines)] // the walk's steps in the order of the design
    pub(crate) async fn discover(
        &self,
        cx: &Cx,
        i: &DiscoverRequest,
    ) -> Result<Discovery, CommandError> {
        if !(1..=3).contains(&i.levels) || !(5..=20).contains(&i.per_work) {
            return Err(failed(
                errors::BAD_INPUT,
                "levels are 1 to 3 and works per work 5 to 20",
            ));
        }
        let t = self.tables(cx).await?;
        if i.kept_only {
            let mut newest: Option<Discovery> = None;
            for levels in 1..=3u8 {
                for per in [5u32, 10, 20] {
                    let k = format!("{}:{levels}:{per}", i.paper);
                    if let Some(d) = t
                        .memo(MEMO, &k)
                        .map_err(store_failed)?
                        .and_then(|s| serde_json::from_str::<Discovery>(&s).ok())
                        && newest.as_ref().is_none_or(|n| d.made_ms > n.made_ms)
                    {
                        newest = Some(d);
                    }
                }
            }
            return newest
                .ok_or_else(|| failed(errors::NOT_FOUND, "no walk is kept for this paper"));
        }
        let memo_key = format!("{}:{}:{}", i.paper, i.levels, i.per_work);
        if !i.again
            && let Some(kept) = t.memo(MEMO, &memo_key).map_err(store_failed)?
            && let Ok(d) = serde_json::from_str::<Discovery>(&kept)
        {
            return Ok(d);
        }
        let net: NetworkSetting = self
            .call(cx, "knowledge.network_setting", json!(null))
            .await?;
        if !net.allowed || net.air_gapped {
            return Err(failed(
                errors::NETWORK_OFF,
                "scholarly sources are off: allow them in Settings → Sources",
            ));
        }
        let paper: Paper = self
            .call(cx, "workspace.get_paper", json!({ "id": i.paper }))
            .await?;
        let start = self.start_work(cx, &paper).await?;

        let mut walk = Walk {
            works: Vec::new(),
            keys: HashMap::new(),
            links: BTreeSet::new(),
            capped: false,
        };
        walk.keys.insert(key_of(&start), 0);
        walk.works.push(DiscoveredWork {
            work: start,
            level: 0,
            reached: Reached::Start,
            via: None,
            at: [0.0; 3],
            cluster: None,
            in_library: Some(i.paper),
            embedded: false,
        });
        let mut frontier = vec![0usize];
        let mut asked = 0usize;
        for level in 1..=i.levels {
            let mut ahead = Vec::new();
            for &from in &frontier {
                if walk.capped {
                    break;
                }
                self.publish(
                    cx,
                    events::DISCOVERING,
                    json!({ "paper": i.paper, "level": level, "read": asked, "works": walk.works.len() }),
                );
                asked += 1;
                let work = walk.works[from].work.clone();
                let ask = json!({ "work": work, "limit": i.per_work });
                let refs = self
                    .call::<Vec<Work>>(cx, "knowledge.work_references", ask.clone())
                    .await;
                let cites = self.call::<Vec<Work>>(cx, "knowledge.citing", ask).await;
                for r in [&refs, &cites] {
                    match r {
                        Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
                        // The paper's own lists are the walk: without them there is nothing.
                        Err(e) if from == 0 && refs.is_err() && cites.is_err() => {
                            return Err(failed(errors::SOURCE_FAILED, e));
                        }
                        _ => {}
                    }
                }
                for w in refs.unwrap_or_default() {
                    if let Some(j) = walk.add(w, level, Reached::Reference, from)
                        && j != from
                    {
                        walk.links.insert((from, j));
                        if walk.works[j].level == level {
                            ahead.push(j);
                        }
                    }
                }
                for w in cites.unwrap_or_default() {
                    if let Some(j) = walk.add(w, level, Reached::Citing, from)
                        && j != from
                    {
                        walk.links.insert((j, from));
                        if walk.works[j].level == level {
                            ahead.push(j);
                        }
                    }
                }
            }
            ahead.sort_unstable();
            ahead.dedup();
            frontier = ahead;
        }

        self.mark_library(cx, &mut walk).await?;
        let vectors = self.work_vectors(cx, &walk, i.paper).await?;
        let walked: Vec<Walked> = walk
            .works
            .iter()
            .zip(&vectors)
            .map(|(w, v)| Walked {
                title: w.work.title.clone(),
                vector: v.clone(),
            })
            .collect();
        let links: Vec<CiteLink> = walk
            .links
            .iter()
            .map(|&(from, to)| CiteLink { from, to })
            .collect();
        let l = discover::layout(&walked, &links);
        for (k, w) in walk.works.iter_mut().enumerate() {
            w.at = l.at[k];
            w.cluster = l.cluster[k];
            w.embedded = vectors[k].is_some();
        }
        let d = Discovery {
            paper: i.paper,
            levels: i.levels,
            per_work: i.per_work,
            works: walk.works,
            links,
            clusters: l.clusters,
            made_ms: cx.clock.now_ms(),
            capped: walk.capped,
        };
        self.publish(
            cx,
            events::DISCOVERING,
            json!({ "paper": i.paper, "level": i.levels, "read": asked, "works": d.works.len(), "done": true }),
        );
        if let Ok(s) = serde_json::to_string(&d) {
            t.put_memo(MEMO, &memo_key, &s).map_err(store_failed)?;
        }
        Ok(d)
    }

    /// The paper as scholarly sources know it: its DOI, else the work found by its title.
    async fn start_work(&self, cx: &Cx, p: &Paper) -> Result<Work, CommandError> {
        let title = p.title.clone().unwrap_or_else(|| p.original_name.clone());
        let doi = p
            .doi
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(str::to_string);
        if doi.is_some() {
            return Ok(Work {
                ids: WorkIds {
                    doi,
                    ..WorkIds::default()
                },
                title,
                authors: p.authors.clone(),
                ..Work::default()
            });
        }
        let found: Vec<Work> = self
            .call(
                cx,
                "knowledge.scholar_search",
                json!({ "query": title, "limit": 3 }),
            )
            .await
            .map_err(|e| match e {
                CommandError::Cancelled => CommandError::Cancelled,
                e => failed(errors::SOURCE_FAILED, e),
            })?;
        let want = work_key(None, None, None, &title);
        found
            .into_iter()
            .find(|w| work_key(None, None, None, &w.title) == want)
            .ok_or_else(|| {
                failed(
                    errors::NOT_FOUND,
                    "the paper has no DOI and no source knows its title",
                )
            })
    }

    /// Mark the works that are papers of the library.
    async fn mark_library(&self, cx: &Cx, walk: &mut Walk) -> Result<(), CommandError> {
        let all: Vec<Paper> = self
            .call(
                cx,
                "workspace.list_papers",
                json!({ "offset": 0, "sort": "added" }),
            )
            .await?;
        let mut by: HashMap<String, PaperId> = HashMap::new();
        for p in &all {
            if let Some(d) = p.doi.as_deref() {
                by.insert(work_key(Some(d), None, None, ""), p.id);
            }
            if let Some(t) = p.title.as_deref() {
                by.insert(work_key(None, None, None, t), p.id);
            }
        }
        for w in walk.works.iter_mut().skip(1) {
            let doi = w
                .work
                .ids
                .doi
                .as_deref()
                .map(|d| work_key(Some(d), None, None, ""));
            let title = work_key(None, None, None, &w.work.title);
            w.in_library = doi
                .and_then(|k| by.get(&k).copied())
                .or_else(|| by.get(&title).copied());
        }
        Ok(())
    }

    /// The meaning of each work: "title. abstract" embedded; the paper by its own profile when it
    /// has one of the same model.
    async fn work_vectors(
        &self,
        cx: &Cx,
        walk: &Walk,
        paper: PaperId,
    ) -> Result<Vec<Option<Vec<f32>>>, CommandError> {
        let texts: Vec<String> = walk
            .works
            .iter()
            .map(|w| {
                let a = w.work.r#abstract.as_deref().unwrap_or("");
                cut(&format!("{}. {a}", w.work.title), EMBED_CHARS)
            })
            .collect();
        let Some((model, vs)) = self.embed(cx, &texts, "passage").await? else {
            return Ok(vec![None; walk.works.len()]);
        };
        let mut out: Vec<Option<Vec<f32>>> = vs.into_iter().map(Some).collect();
        out.resize(walk.works.len(), None);
        let t = self.tables(cx).await?;
        let own = t
            .profiles()
            .map_err(store_failed)?
            .into_iter()
            .find(|p| p.paper == paper && p.embedder.as_deref() == Some(model.as_str()));
        if let Some(v) = own.as_ref().and_then(meaning_vector) {
            #[allow(clippy::cast_possible_truncation)] // a unit vector fits f32
            let v: Vec<f32> = v.into_iter().map(|x| x as f32).collect();
            if out
                .first()
                .and_then(Option::as_ref)
                .is_some_and(|f| f.len() == v.len())
            {
                out[0] = Some(v);
            }
        }
        Ok(out)
    }
}
