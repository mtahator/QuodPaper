//! Discover from one paper (design §18): its references and the works citing it, as many levels
//! as the person chose, read through the Knowledge engine, embedded, and laid out in 3D.

use std::collections::{BTreeSet, HashMap};

use ep_bus::{CommandError, Cx};
use ep_connections_contract::work::{
    CiteLink, DiscoverLinksQuery, DiscoverMore, DiscoverRequest, DiscoveredWork, Discovery,
    LinkTopic, LinkTopics, NearLink, Reached, TopicCount, TopicKind, WorkKind,
};
use ep_connections_contract::{PaperId, errors, events};
use ep_connections_core::discover::{self, Shelf, Walked, work_key};
use ep_connections_core::map::{meaning_vector, opening_text};
use ep_connections_core::profile::same_embedder;
use ep_knowledge_contract::errors::SOURCES_WAIT;
use ep_knowledge_contract::{NetworkSetting, Notice, ReferenceEntry, Work, WorkIds};
use ep_text::head;
use ep_workspace_contract::Paper;
use futures::StreamExt as _;
use serde_json::{Value, json};

use crate::gate::{Gate, SIDE_BY_SIDE};
use crate::{Connections, store_failed};

/// Most works in one walk.
pub const MAX_WORKS: usize = 200;
/// Characters of "title. abstract" embedded.
const EMBED_CHARS: usize = 900;
const MEMO: &str = "discovery-2";
/// What the links of a walk are about, with the walk they were read from.
const LINKS_MEMO: &str = "discovery-links-1";
/// Works kept with the paper: the most alike to it (design §18.7).
pub const KEEP: usize = 60;
/// Bibliography entries read.
const MAX_BIBLIOGRAPHY: usize = 60;
/// A bibliography read with fewer entries than this is made up from the sources' list.
const SHORT_BIBLIOGRAPHY: usize = 10;

fn dot(a: &[f32], b: &[f32]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| f64::from(*x) * f64::from(*y))
        .sum()
}

fn key_of(w: &Work) -> String {
    work_key(
        w.ids.doi.as_deref(),
        w.ids.arxiv.as_deref(),
        w.ids.openalex.as_deref(),
        &w.title,
    )
}

/// Tells how far a walk is: the level, the works asked about, those found, and the new ones.
struct Told<'a> {
    me: &'a Connections,
    cx: &'a Cx,
    paper: PaperId,
}

impl Told<'_> {
    fn say(&self, level: u8, read: usize, works: usize, found: &[&Work]) {
        let found: Vec<_> = found
            .iter()
            .map(|w| json!({ "title": w.title, "authors": w.authors, "year": w.year }))
            .collect();
        self.me.publish(
            self.cx,
            events::DISCOVERING,
            json!({ "paper": self.paper, "level": level, "read": read, "works": works, "found": found }),
        );
    }
}

/// The works found so far, one record per work.
struct Walk {
    works: Vec<DiscoveredWork>,
    keys: HashMap<String, usize>,
    links: BTreeSet<(usize, usize)>,
    capped: bool,
    /// The sources were asked for comments and corrections of the paper.
    noticed: bool,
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
            flat: [0.0; 2],
            cluster: None,
            in_library: None,
            embedded: false,
            kind: WorkKind::Other,
            similarity: 0.0,
            phrases: Vec::new(),
            expanded: false,
            notice: None,
        });
        Some(i)
    }

    /// Comments, corrections and retractions of the paper, each citing it.
    fn add_notices(&mut self, found: Option<Vec<Notice>>) {
        self.noticed |= found.is_some();
        for n in found.unwrap_or_default() {
            if let Some(i) = self.add(n.work, 1, Reached::Citing, 0).filter(|i| *i > 0) {
                self.works[i].notice = Some(n.kind);
                self.links.insert((i, 0));
            }
        }
    }
}

/// One stretch of a walk: from a work, so many levels, so many works from each.
#[derive(Clone, Copy)]
struct Step<'a> {
    /// The work to walk from (an index into the walk).
    from: usize,
    /// Its level: the first level walked is one more.
    base: u8,
    levels: u8,
    per_work: u32,
    /// The paper's own bibliography, read with its references, and whether sources know the
    /// paper (else only its bibliography is read); only when walking from the paper.
    own: Option<(&'a [Work], bool)>,
}

/// What a finished walk says of itself.
struct Done {
    paper: PaperId,
    levels: u8,
    per_work: u32,
    pool: usize,
    bibliography: usize,
    /// Works kept besides the paper, the most alike to it.
    keep: usize,
}

/// The pairs of works a walk joins, each once, and whether one cites the other.
fn pairs_of(d: &Discovery) -> Vec<(usize, usize, bool)> {
    let mut seen: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut pairs: Vec<(usize, usize, bool)> = Vec::new();
    for l in &d.links {
        if seen.insert((l.from.min(l.to), l.from.max(l.to))) {
            pairs.push((l.from, l.to, true));
        }
    }
    for l in &d.near {
        if seen.insert((l.a.min(l.b), l.a.max(l.b))) {
            pairs.push((l.a, l.b, false));
        }
    }
    pairs
}

impl Connections {
    /// The walk kept for a paper's choices, else `not_found`.
    async fn kept(
        &self,
        cx: &Cx,
        paper: PaperId,
        levels: u8,
        per_work: u32,
    ) -> Result<(String, Discovery), CommandError> {
        let key = format!("{paper}:{levels}:{per_work}");
        let t = self.tables(cx).await?;
        let d = t
            .memo(MEMO, &key)
            .map_err(store_failed)?
            .and_then(|s| serde_json::from_str::<Discovery>(&s).ok())
            .ok_or_else(|| {
                CommandError::failed(errors::NOT_FOUND, "no walk is kept for these choices")
            })?;
        Ok((key, d))
    }

    /// Walk on from one work of a kept walk and add what is found to it (design §18.8). Every
    /// work it held stays, and every work found is kept, however unlike the paper.
    pub(crate) async fn discover_more(
        &self,
        cx: &Cx,
        i: &DiscoverMore,
    ) -> Result<Discovery, CommandError> {
        if !(1..=3).contains(&i.more_levels) || !(5..=20).contains(&i.more_per_work) {
            return Err(CommandError::failed(
                errors::BAD_INPUT,
                "levels are 1 to 3 and works per work 5 to 20",
            ));
        }
        let _asked = self.walks.asked(i.paper);
        let turn = self.walks.turn_of(i.paper);
        let _one = turn.lock().await;
        let (key, kept) = self.kept(cx, i.paper, i.levels, i.per_work).await?;
        if i.from >= kept.works.len() {
            return Err(CommandError::failed(
                errors::BAD_INPUT,
                "no such work in the walk",
            ));
        }
        self.network_on(cx).await?;
        let told = Told {
            me: self,
            cx,
            paper: i.paper,
        };
        let mut walk = Walk {
            keys: kept
                .works
                .iter()
                .enumerate()
                .map(|(k, w)| (key_of(&w.work), k))
                .collect(),
            links: kept.links.iter().map(|l| (l.from, l.to)).collect(),
            works: kept.works,
            capped: false,
            noticed: kept.noticed,
        };
        let before = walk.works.len();
        walk.works[i.from].expanded = true;
        let base = walk.works[i.from].level;
        let asked = self
            .walk_on(
                cx,
                &mut walk,
                Step {
                    from: i.from,
                    base,
                    levels: i.more_levels,
                    per_work: i.more_per_work,
                    own: None,
                },
                &told,
                &Gate::new(None),
            )
            .await?;
        let added = walk.works.len() - before;
        let all = walk.works.len();
        let d = self
            .finish(
                cx,
                walk,
                Done {
                    paper: i.paper,
                    levels: i.levels,
                    per_work: i.per_work,
                    pool: kept.pool + added,
                    bibliography: kept.bibliography,
                    keep: all,
                },
            )
            .await?;
        self.publish(
            cx,
            events::DISCOVERING,
            json!({ "paper": i.paper, "level": base.saturating_add(i.more_levels), "read": asked, "works": all, "done": true }),
        );
        if let Ok(s) = serde_json::to_string(&d) {
            let t = self.tables(cx).await?;
            t.put_memo(MEMO, &key, &s).map_err(store_failed)?;
        }
        Ok(d)
    }

    /// What each link of a kept walk is about (design §18.8): the phrase both works use and few
    /// others do. Asks nothing of the network or of a model.
    pub(crate) async fn discover_links(
        &self,
        cx: &Cx,
        q: &DiscoverLinksQuery,
    ) -> Result<LinkTopics, CommandError> {
        let (key, mut d) = self.kept(cx, q.paper, q.levels, q.per_work).await?;
        self.mark_library(cx, q.paper, &mut d.works).await?;
        let tables = self.tables(cx).await?;
        // Made again when the walk is another, or was walked on.
        let of = json!([d.made_ms, d.works.len(), d.links.len(), d.near.len()]);
        if let Some(kept) = tables.memo(LINKS_MEMO, &key).map_err(store_failed)?
            && let Ok((was, topics)) = serde_json::from_str::<(Value, LinkTopics)>(&kept)
            && was == of
        {
            return Ok(topics);
        }
        let mut works: Vec<Walked> = d
            .works
            .iter()
            .map(|w| {
                Walked::of(
                    &w.work.title,
                    w.work.r#abstract.as_deref(),
                    w.work.venue.as_deref(),
                    None,
                )
            })
            .collect();
        // A paper of the library tells its abbreviations better than its abstract does.
        for (n, (w, walked)) in d.works.iter().zip(&mut works).enumerate() {
            let mine = if n == 0 { Some(d.paper) } else { w.in_library };
            if let Some(paper) = mine {
                walked.meanings = self.meanings(cx, paper).await.unwrap_or_default();
            }
        }
        let pairs = pairs_of(&d);
        let ab: Vec<(usize, usize)> = pairs.iter().map(|&(a, b, _)| (a, b)).collect();
        let topics = discover::link_topics(&works, &ab);
        let mut count: Vec<TopicCount> = Vec::new();
        for t in topics.iter().flatten() {
            let name = discover::topic_key(&t.name);
            match count
                .iter_mut()
                .find(|c| discover::topic_key(&c.name) == name)
            {
                Some(c) => c.links += 1,
                None => count.push(TopicCount {
                    name: t.name.clone(),
                    links: 1,
                    kind: Some(t.kind),
                }),
            }
        }
        // Methods and equations before phrases; among each, the most links first.
        count.sort_by(|a, b| {
            let phrase = |c: &TopicCount| c.kind == Some(TopicKind::Phrase);
            phrase(a)
                .cmp(&phrase(b))
                .then(b.links.cmp(&a.links))
                .then(a.name.cmp(&b.name))
        });
        // The works of the walk each work cites, to tell the references two works share.
        let mut cited: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); d.works.len()];
        for l in &d.links {
            if let Some(c) = cited.get_mut(l.from) {
                c.insert(l.to);
            }
        }
        let told = LinkTopics {
            links: pairs
                .into_iter()
                .zip(topics)
                .map(|((a, b, cites), about)| {
                    let both = cited
                        .get(a)
                        .zip(cited.get(b))
                        .map_or(0, |(x, y)| x.intersection(y).count());
                    LinkTopic {
                        a,
                        b,
                        cites,
                        shared_refs: u32::try_from(both).unwrap_or(u32::MAX),
                        kind: about.as_ref().map(|t| t.kind),
                        a_name: about.as_ref().and_then(|t| t.a.clone()),
                        b_name: about.as_ref().and_then(|t| t.b.clone()),
                        relation: about.as_ref().and_then(|t| t.relation),
                        topic: about.map(|t| t.name),
                    }
                })
                .collect(),
            topics: count,
        };
        if let Ok(s) = serde_json::to_string(&(of, &told)) {
            tables
                .put_memo(LINKS_MEMO, &key, &s)
                .map_err(store_failed)?;
        }
        Ok(told)
    }

    /// The walk of a paper made last, whatever its choices.
    pub(crate) async fn newest_walk(
        &self,
        cx: &Cx,
        paper: PaperId,
    ) -> Result<Option<Discovery>, CommandError> {
        let mut newest: Option<Discovery> = None;
        for levels in 1..=3u8 {
            for per in [5u32, 10, 20] {
                let d = match self.kept(cx, paper, levels, per).await {
                    Ok((_, d)) => d,
                    Err(CommandError::Failed { kind, .. }) if kind == errors::NOT_FOUND => continue,
                    Err(e) => return Err(e),
                };
                if newest.as_ref().is_none_or(|n| d.made_ms > n.made_ms) {
                    newest = Some(d);
                }
            }
        }
        Ok(newest)
    }

    /// Walk the references and citations of one paper and keep the works most alike to it
    /// (design §18, §18.7).
    pub(crate) async fn discover(
        &self,
        cx: &Cx,
        i: &DiscoverRequest,
    ) -> Result<Discovery, CommandError> {
        // Reading what is kept waits for nobody.
        let _asked = (!i.kept_only).then(|| self.walks.asked(i.paper));
        self.walk_of(cx, i, false).await
    }

    /// The walk of a paper, kept or made; one made `ahead`, unasked, is kept only when the sources
    /// answered.
    #[allow(clippy::too_many_lines)] // the walk's steps in the order of the design
    pub(crate) async fn walk_of(
        &self,
        cx: &Cx,
        i: &DiscoverRequest,
        ahead: bool,
    ) -> Result<Discovery, CommandError> {
        if !(1..=3).contains(&i.levels) || !(5..=20).contains(&i.per_work) {
            return Err(CommandError::failed(
                errors::BAD_INPUT,
                "levels are 1 to 3 and works per work 5 to 20",
            ));
        }
        let t = self.tables(cx).await?;
        if i.kept_only {
            let d = self.newest_walk(cx, i.paper).await?.ok_or_else(|| {
                CommandError::failed(errors::NOT_FOUND, "no walk is kept for this paper")
            })?;
            return self.shown(cx, d).await;
        }
        let memo_key = format!("{}:{}:{}", i.paper, i.levels, i.per_work);
        // Whoever comes while this paper is walked from waits for that walk, and finds it kept.
        let turn = self.walks.turn_of(i.paper);
        let _one = turn.lock().await;
        if !i.again
            && let Some(kept) = t.memo(MEMO, &memo_key).map_err(store_failed)?
            && let Ok(d) = serde_json::from_str::<Discovery>(&kept)
        {
            if d.noticed || self.network_on(cx).await.is_err() {
                return self.shown(cx, d).await;
            }
            return self.with_notices(cx, d, &memo_key, ahead).await;
        }
        self.network_on(cx).await?;
        let paper: Paper = self
            .call(cx, "workspace.get_paper", json!({ "id": i.paper }))
            .await?;
        let told = Told {
            me: self,
            cx,
            paper: i.paper,
        };
        let gate = Gate::new(ahead.then_some(i.paper));
        // The paper's own bibliography first (design §18.7), while the paper itself is looked up.
        let ((start, known), bibliography) = futures::try_join!(
            self.start_work(cx, &paper, &gate),
            self.bibliography(cx, i.paper, &told, &gate)
        )?;

        let mut walk = Walk {
            works: Vec::new(),
            keys: HashMap::new(),
            links: BTreeSet::new(),
            capped: false,
            noticed: false,
        };
        walk.keys.insert(key_of(&start), 0);
        walk.works.push(DiscoveredWork {
            work: start,
            level: 0,
            reached: Reached::Start,
            via: None,
            at: [0.0; 3],
            flat: [0.0; 2],
            cluster: None,
            in_library: Some(i.paper),
            embedded: false,
            kind: WorkKind::Other,
            similarity: 1.0,
            phrases: Vec::new(),
            expanded: false,
            notice: None,
        });
        if known {
            // First, so that the limit of works never leaves them out.
            let start = walk.works[0].work.clone();
            walk.add_notices(self.notices(cx, &gate, &start).await?);
        } else {
            walk.noticed = true;
        }
        let read_from_bibliography = bibliography.len();
        let walked = self
            .walk_on(
                cx,
                &mut walk,
                Step {
                    from: 0,
                    base: 0,
                    levels: i.levels,
                    per_work: i.per_work,
                    own: Some((&bibliography, known)),
                },
                &told,
                &gate,
            )
            .await;
        if ahead && gate.gave_little() {
            return Err(CommandError::failed(
                SOURCES_WAIT,
                "the sources did not answer",
            ));
        }
        let asked = walked?;
        let pool = walk.works.len();
        let d = self
            .finish(
                cx,
                walk,
                Done {
                    paper: i.paper,
                    levels: i.levels,
                    per_work: i.per_work,
                    pool,
                    bibliography: read_from_bibliography,
                    keep: KEEP,
                },
            )
            .await?;
        self.publish(
            cx,
            events::DISCOVERING,
            json!({ "paper": i.paper, "level": i.levels, "read": asked, "works": pool, "done": true }),
        );
        if let Ok(s) = serde_json::to_string(&d) {
            t.put_memo(MEMO, &memo_key, &s).map_err(store_failed)?;
        }
        Ok(d)
    }

    /// A walk as it was kept, brought up to date with the app and the library.
    async fn shown(&self, cx: &Cx, mut d: Discovery) -> Result<Discovery, CommandError> {
        discover::refresh(&mut d);
        self.mark_library(cx, d.paper, &mut d.works).await?;
        Ok(d)
    }

    /// A walk kept from before comments and corrections were asked for, with them: nothing it
    /// holds is lost.
    async fn with_notices(
        &self,
        cx: &Cx,
        kept: Discovery,
        key: &str,
        ahead: bool,
    ) -> Result<Discovery, CommandError> {
        let gate = Gate::new(ahead.then_some(kept.paper));
        let found = match kept.works.first() {
            Some(start) => self.notices(cx, &gate, &start.work).await?,
            None => None,
        };
        let Some(found) = found else {
            return self.shown(cx, kept).await;
        };
        let mut walk = Walk {
            keys: (kept.works.iter().enumerate())
                .map(|(k, w)| (key_of(&w.work), k))
                .collect(),
            links: kept.links.iter().map(|l| (l.from, l.to)).collect(),
            works: kept.works,
            capped: kept.capped,
            noticed: false,
        };
        let before = walk.works.len();
        walk.add_notices(Some(found));
        let done = Done {
            paper: kept.paper,
            levels: kept.levels,
            per_work: kept.per_work,
            pool: kept.pool + walk.works.len() - before,
            bibliography: kept.bibliography,
            keep: walk.works.len(),
        };
        let d = self.finish(cx, walk, done).await?;
        if let Ok(s) = serde_json::to_string(&d) {
            let t = self.tables(cx).await?;
            t.put_memo(MEMO, key, &s).map_err(store_failed)?;
        }
        Ok(d)
    }

    /// Scholarly sources may be asked: else `network_off`.
    pub(crate) async fn network_on(&self, cx: &Cx) -> Result<(), CommandError> {
        let net: NetworkSetting = self
            .call(cx, "knowledge.network_setting", json!(null))
            .await?;
        if !net.allowed || net.air_gapped {
            return Err(CommandError::failed(
                errors::NETWORK_OFF,
                "scholarly sources are off: allow them in Settings → Sources",
            ));
        }
        Ok(())
    }

    /// Walk `levels` levels out from one work of the walk, `per_work` references and citing works
    /// from each; the number of works asked about. The works of a level are asked about side by
    /// side and taken in in their order, so the walk is the same whoever answers first.
    async fn walk_on(
        &self,
        cx: &Cx,
        walk: &mut Walk,
        step: Step<'_>,
        told: &Told<'_>,
        gate: &Gate,
    ) -> Result<usize, CommandError> {
        let mut frontier = vec![step.from];
        let mut asked = 0usize;
        for l in 1..=step.levels {
            let level = step.base.saturating_add(l);
            let mut ahead = Vec::new();
            if walk.capped {
                break;
            }
            told.say(level, asked, walk.works.len(), &[]);
            let mut of = Vec::with_capacity(frontier.len());
            for &from in &frontier {
                let work = walk.works[from].work.clone();
                of.push(async move { (from, self.around(cx, gate, step, from, &work).await) });
            }
            let mut answers = futures::stream::iter(of).buffered(SIDE_BY_SIDE);
            while let Some((from, around)) = answers.next().await {
                let (mut refs, cites) = around?;
                if walk.capped {
                    break;
                }
                asked += 1;
                let own = step.own.filter(|_| from == 0);
                if let Some((bibliography, _)) = own {
                    let mut mine = bibliography.to_vec();
                    mine.append(&mut refs);
                    refs = mine;
                }
                let before = walk.works.len();
                for (w, reached) in refs
                    .into_iter()
                    .map(|w| (w, Reached::Reference))
                    .chain(cites.into_iter().map(|w| (w, Reached::Citing)))
                {
                    if let Some(j) = walk.add(w, level, reached, from)
                        && j != from
                    {
                        let cites = reached == Reached::Citing;
                        walk.links.insert(if cites { (j, from) } else { (from, j) });
                        if walk.works[j].level == level {
                            ahead.push(j);
                        }
                    }
                }
                if own.is_some() && walk.works.len() == 1 {
                    return Err(CommandError::failed(
                        errors::SOURCE_FAILED,
                        "nothing to walk: the paper has no bibliography that could be read and no source knows it",
                    ));
                }
                let new: Vec<&Work> = walk.works[before..].iter().map(|w| &w.work).collect();
                told.say(level, asked, walk.works.len(), &new);
            }
            drop(answers);
            ahead.sort_unstable();
            ahead.dedup();
            frontier = ahead;
        }
        Ok(asked)
    }

    /// The works one work cites and those citing it; what a source did not give is left out.
    async fn around(
        &self,
        cx: &Cx,
        gate: &Gate,
        step: Step<'_>,
        from: usize,
        work: &Work,
    ) -> Result<(Vec<Work>, Vec<Work>), CommandError> {
        let own = step.own.filter(|_| from == 0);
        if own.is_some_and(|(_, known)| !known) {
            return Ok((Vec::new(), Vec::new()));
        }
        // A bibliography that read short (two-column pages, an odd style) is made up from the
        // sources' list of the paper's references (design §20.8).
        let short = own.is_some_and(|(b, _)| b.len() < SHORT_BIBLIOGRAPHY);
        let most = if short { 50 } else { step.per_work };
        let (refs, cites) = futures::join!(
            gate.ask(
                self,
                cx,
                "knowledge.work_references",
                json!({ "work": work, "limit": most })
            ),
            gate.ask(
                self,
                cx,
                "knowledge.citing",
                json!({ "work": work, "limit": step.per_work })
            )
        );
        let or_none = |r: Result<Vec<Work>, CommandError>| match r {
            Err(CommandError::Cancelled) => Err(CommandError::Cancelled),
            r => Ok(r.unwrap_or_default()),
        };
        Ok((or_none(refs)?, or_none(cites)?))
    }

    /// Keep the works most alike to the paper (`keep`), place them, and tell each one's kind and
    /// phrases.
    async fn finish(&self, cx: &Cx, mut walk: Walk, done: Done) -> Result<Discovery, CommandError> {
        self.mark_library(cx, done.paper, &mut walk.works).await?;
        let vectors = self.work_vectors(cx, &walk, done.paper).await?;
        let kinds = self.kind_vectors(cx, &vectors).await?;
        // A paper of the library is read for its kind by its own opening: the sources often
        // have no abstract of it (design §20.8).
        let openings: HashMap<PaperId, String> = self
            .tables(cx)
            .await?
            .profiles()
            .map_err(store_failed)?
            .iter()
            .map(|p| (p.paper, opening_text(p)))
            .collect();
        let walked: Vec<Walked> = walk
            .works
            .iter()
            .zip(&vectors)
            .map(|(w, v)| {
                Walked::of(
                    &w.work.title,
                    w.work.r#abstract.as_deref(),
                    w.work.venue.as_deref(),
                    v.clone(),
                )
            })
            .collect();
        let always: BTreeSet<usize> = (0..walk.works.len())
            .filter(|i| walk.works[*i].notice.is_some())
            .collect();
        let links: Vec<CiteLink> = walk
            .links
            .iter()
            .map(|&(from, to)| CiteLink { from, to })
            .collect();
        let arranged = discover::arrange(&walked, &links, done.keep, &always);
        let kept_at: HashMap<usize, usize> = arranged
            .kept
            .iter()
            .enumerate()
            .map(|(k, w)| (*w, k))
            .collect();
        let mut works = Vec::with_capacity(arranged.kept.len());
        for (k, &w) in arranged.kept.iter().enumerate() {
            let mut d = walk.works[w].clone();
            let meaning = vectors[w].as_ref().and_then(|v| {
                kinds
                    .as_ref()
                    .map(|ks| ks.iter().map(|q| dot(v, q)).collect::<Vec<f64>>())
            });
            let mine = if w == 0 {
                Some(done.paper)
            } else {
                d.in_library
            };
            let opening = mine.and_then(|p| openings.get(&p)).map(String::as_str);
            let text = match (d.work.r#abstract.as_deref(), opening) {
                (Some(a), _) if !a.trim().is_empty() => a,
                (_, Some(o)) => o,
                (a, None) => a.unwrap_or(""),
            };
            d.kind = discover::work_kind(&d.work.title, text, meaning.as_deref());
            d.via = d.via.and_then(|v| kept_at.get(&v).copied());
            d.at = arranged.layout.at[k];
            d.flat = arranged.layout.flat[k];
            d.cluster = arranged.layout.cluster[k];
            d.embedded = vectors[w].is_some();
            #[allow(clippy::cast_possible_truncation)] // 0–1
            {
                d.similarity = arranged.to_paper[k] as f32;
            }
            works.push(d);
        }
        #[allow(clippy::cast_possible_truncation)] // 0–1
        let near: Vec<NearLink> = arranged
            .near
            .iter()
            .map(|&(a, b, s)| NearLink {
                a,
                b,
                similarity: s as f32,
            })
            .collect();
        let kept_walked: Vec<Walked> = arranged.kept.iter().map(|&w| walked[w].clone()).collect();
        for (d, p) in works.iter_mut().zip(discover::work_phrases(&kept_walked)) {
            d.phrases = p;
        }
        Ok(Discovery {
            paper: done.paper,
            levels: done.levels,
            per_work: done.per_work,
            works,
            links: arranged.links,
            near,
            pool: done.pool,
            bibliography: done.bibliography,
            clusters: arranged.layout.clusters,
            made_ms: cx.clock.now_ms(),
            capped: walk.capped,
            noticed: walk.noticed,
        })
    }

    /// The paper's bibliography (at most 60 entries): matched as a whole with what the sources say
    /// the paper cites, a request or two, and only what that leaves open looked up by itself.
    async fn bibliography(
        &self,
        cx: &Cx,
        paper: PaperId,
        told: &Told<'_>,
        gate: &Gate,
    ) -> Result<Vec<Work>, CommandError> {
        told.say(1, 0, 0, &[]);
        let list = gate
            .ask::<u32>(
                self,
                cx,
                "knowledge.match_references",
                json!({ "paper": paper }),
            )
            .await;
        if let Err(CommandError::Cancelled) = list {
            return Err(CommandError::Cancelled);
        }
        let entries = match self
            .call::<Vec<ReferenceEntry>>(cx, "knowledge.references", json!({ "paper": paper }))
            .await
        {
            Ok(e) => e,
            Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
            Err(_) => return Ok(Vec::new()),
        };
        let titled = |w: &Work| !w.title.trim().is_empty();
        let known: Vec<&Work> = entries
            .iter()
            .take(MAX_BIBLIOGRAPHY)
            .filter(|e| e.resolved)
            .filter_map(|e| e.work.as_ref())
            .filter(|w| titled(w))
            .collect();
        let mut works = known.len();
        told.say(1, works, works, &known);
        let mut each = Vec::new();
        for e in entries.into_iter().take(MAX_BIBLIOGRAPHY) {
            each.push(async move {
                if e.resolved || e.unknown {
                    return Ok((e.resolved, e.work));
                }
                let one = json!({ "paper": paper, "index": e.index, "network": true });
                match gate
                    .ask::<Work>(self, cx, "knowledge.resolve_reference", one)
                    .await
                {
                    Ok(w) => Ok((false, Some(w))),
                    Err(CommandError::Cancelled) => Err(CommandError::Cancelled),
                    Err(_) => Ok((false, e.work)),
                }
            });
        }
        let mut answers = futures::stream::iter(each).buffered(SIDE_BY_SIDE);
        let mut out = Vec::new();
        while let Some(w) = answers.next().await {
            let (matched, w) = w?;
            let Some(w) = w.filter(|w| titled(w)) else {
                continue;
            };
            if !matched {
                works += 1;
                told.say(1, works, works, &[&w]);
            }
            out.push(w);
        }
        Ok(out)
    }

    /// The paper as scholarly sources know it: its DOI, else the work found by its title.
    /// `false` when no source knows it (it is then walked from its bibliography alone).
    async fn start_work(
        &self,
        cx: &Cx,
        p: &Paper,
        gate: &Gate,
    ) -> Result<(Work, bool), CommandError> {
        // What the library lacks, from the file's first page (design §20.6).
        let page_one = self.page_one(cx, p).await;
        let title = p
            .title
            .clone()
            .or_else(|| page_one.as_ref().and_then(|m| m.title.clone()));
        let arxiv = page_one.as_ref().and_then(|m| m.arxiv.clone());
        let doi = p
            .doi
            .clone()
            .or_else(|| page_one.as_ref().and_then(|m| m.doi.clone()))
            .map(|d| d.trim().to_owned())
            .filter(|d| !d.is_empty());
        // arXiv's own DOI names the preprint; the published work, found by its title, has more
        // of the citations.
        let arxiv_doi = doi
            .as_deref()
            .is_some_and(|d| d.to_lowercase().starts_with("10.48550/"));
        let mine = Work {
            ids: WorkIds {
                doi: doi.clone(),
                arxiv: arxiv.clone(),
                ..WorkIds::default()
            },
            title: title.clone().unwrap_or_else(|| p.original_name.clone()),
            authors: p.authors.clone(),
            ..Work::default()
        };
        if doi.is_some() && !arxiv_doi {
            return Ok((mine, true));
        }
        if let Some(title) = &title {
            let found: Vec<Work> = match gate
                .ask(
                    self,
                    cx,
                    "knowledge.scholar_search",
                    json!({ "query": title, "limit": 3 }),
                )
                .await
            {
                Ok(f) => f,
                Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
                Err(_) => Vec::new(),
            };
            let want = work_key(None, None, None, title);
            if let Some(w) = found
                .into_iter()
                .find(|w| work_key(None, None, None, &w.title) == want)
            {
                return Ok((w, true));
            }
        }
        // Known by its arXiv id (or arXiv's DOI) alone.
        let known = arxiv.is_some() || doi.is_some();
        Ok((mine, known))
    }

    /// `document.metadata` of a paper's file when the library lacks its title or DOI.
    pub(crate) async fn page_one(
        &self,
        cx: &Cx,
        p: &Paper,
    ) -> Option<ep_document_contract::PdfMetadata> {
        if p.title.is_some() && p.doi.is_some() {
            return None;
        }
        self.call(cx, "document.metadata", json!({ "file": p.file }))
            .await
            .ok()
    }

    /// The meaning of each kind's sentence, to tell the kind of a work (design §18.7).
    async fn kind_vectors(
        &self,
        cx: &Cx,
        works: &[Option<Vec<f32>>],
    ) -> Result<Option<Vec<Vec<f32>>>, CommandError> {
        let Some(dims) = works.iter().flatten().map(Vec::len).next() else {
            return Ok(None);
        };
        let texts: Vec<String> = discover::KIND_SENTENCES
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        Ok(self
            .embed(cx, &texts, "passage")
            .await?
            .map(|(_, v)| v)
            .filter(|v| v.len() == texts.len() && v.iter().all(|x| x.len() == dims)))
    }

    /// Mark the works that are papers of the library as it is now: a walk is kept, and papers
    /// come, go and get their DOI later.
    async fn mark_library(
        &self,
        cx: &Cx,
        paper: PaperId,
        works: &mut [DiscoveredWork],
    ) -> Result<(), CommandError> {
        let t = self.tables(cx).await?;
        let mut known = Shelf::default();
        for p in self.library_papers(cx).await? {
            if p.id == paper {
                continue;
            }
            // What the library lacks, as it was read from the file.
            let own = match (&p.doi, &p.title) {
                (Some(_), Some(_)) => None,
                _ => t.profile_data(p.id).map_err(store_failed)?,
            };
            let own = own.map(|o| o.own_keys).unwrap_or_default();
            known.put(p.id, p.doi.as_deref(), p.title.as_deref(), &own);
        }
        for w in works.iter_mut().skip(1) {
            let ids = &w.work.ids;
            w.in_library = known.find(ids.doi.as_deref(), ids.arxiv.as_deref(), &w.work.title);
        }
        Ok(())
    }

    /// What was said back about the paper; `None` when the sources did not answer.
    async fn notices(
        &self,
        cx: &Cx,
        gate: &Gate,
        work: &Work,
    ) -> Result<Option<Vec<Notice>>, CommandError> {
        let asked = json!({ "work": work });
        match gate.ask(self, cx, "knowledge.notices", asked).await {
            Ok(found) => Ok(Some(found)),
            Err(CommandError::Cancelled) => Err(CommandError::Cancelled),
            Err(_) => Ok(None),
        }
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
                head(&format!("{}. {a}", w.work.title), EMBED_CHARS).to_owned()
            })
            .collect();
        let Some((model, vs)) = self.embed(cx, &texts, "passage").await? else {
            return Ok(vec![None; walk.works.len()]);
        };
        let mut out: Vec<Option<Vec<f32>>> = vs.into_iter().map(Some).collect();
        out.resize(walk.works.len(), None);
        let t = self.tables(cx).await?;
        let own = t.profiles().map_err(store_failed)?.into_iter().find(|p| {
            p.paper == paper
                && p.embedder
                    .as_deref()
                    .is_some_and(|e| same_embedder(e, &model))
        });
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
