//! Knowledge engine facade: digests of papers, made in the background and kept with them, and asking
//! the library (`engines/knowledge/CONTRACT.md`). It calls Document, Inference and Workspace over the
//! bus only.

mod chat;
mod cost;
mod digest;
mod find;
mod judges;
mod matrix;
mod meanings;
mod passages;
mod provenance;
mod reading;
mod references;
mod settle;
mod tables;
mod terms;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use ep_bus::{Bus, CommandError, Cx, Permission, RegisterError, Spec, Stability};
use ep_inference_client::{Ask, Model, PromptAsset};
pub use ep_knowledge_contract as contract;
use ep_knowledge_contract::{
    AiOutline, AtWork, ChatRef, ChatRequest, DIGEST_VERSION, Digest, DigestAnswer, DigestInfo,
    DigestLibrary, DigestRequest, DigestStatus, FetchFulltext, FindRequest, FindWork, IndexRequest,
    JudgeRequest, KeptOutlineRequest, Level, LocateRequest, MatrixCellRequest, MatrixKeptRequest,
    MayRead, MeaningsRequest, NetworkLogRequest, NetworkSetting, OutlineRequest, PaperId,
    PaperRequest, Papers, PassageSearch, QuickReadRequest, RenameChat, ResolveReference,
    ScholarSearch, ScopeRequest, SensitivityRequest, SetMeaning, TermRequest, Waiting, WorkRequest,
    commands as cmd, events,
};
use ep_workspace_contract::{Paper, PaperDigest};
use parking_lot::{Mutex, RwLock};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use cost::{Left, left_of};
use digest::{GAVE_WAY, Item};

/// How often the battery is looked at again.
const BATTERY_LOOK: std::time::Duration = std::time::Duration::from_secs(5);
/// How often is looked whether a paper was opened while others are read.
const NAMED_LOOK: std::time::Duration = std::time::Duration::from_millis(300);

/// The engine.
#[derive(Default)]
pub struct Knowledge {
    /// The bus, and the language models on it.
    model: Model,
    status: Mutex<DigestStatus>,
    /// What waits for a yes before a service reads it.
    cost: Mutex<cost::Cost>,
    stop: Mutex<Option<CancellationToken>>,
    /// Papers whose digest is made anew when their turn comes.
    anew: Mutex<HashSet<String>>,
    /// The paper that a model on this computer reads; there is only one.
    here: Mutex<Option<String>>,
    /// Papers a person asked for (the others were put in the row by themselves).
    asked: Mutex<HashSet<String>>,
    /// How often papers were named; a paper at work gives way to one named after it was begun.
    named: AtomicU64,
    /// Papers that could not be understood since the app started, and why.
    problems: Mutex<HashMap<String, String>>,
    machine: RwLock<Option<Arc<dyn ep_os::Machine>>>,
    /// The index of the library that is open.
    store: Mutex<Option<Arc<passages::Store>>>,
    /// Where vectors come from, when anywhere.
    embedder: RwLock<Option<Arc<dyn ep_knowledge_core::index::Embedder>>>,
    /// When Inference was last asked which embedding model it has, and its answer.
    embed_seen: Mutex<Option<(i64, Option<String>)>>,
    /// AI outlines made since the app started, by paper file.
    outlines: Mutex<HashMap<String, AiOutline>>,
    /// One cell of the matrix is added to those kept at a time.
    keeping_cells: tokio::sync::Mutex<()>,
    /// Scholarly sources: the client, the person's choice, the log.
    net: Mutex<references::Net>,
    /// Itself, for callbacks that must not keep it alive.
    me: RwLock<Weak<Knowledge>>,
    /// Events kept as provenance, subscribed at `register`; listened to once a runtime runs.
    waiting: Mutex<Vec<ep_bus::Subscription>>,
}

/// Is a digest finished, and of the file as it is now?
fn is_ready(d: &Digest, item: &Item) -> bool {
    d.level == Level::Full && d.complete && of_file(d, item)
}

/// Is a digest of the file as it is now? (Old digests do not name their file.)
fn of_file(d: &Digest, item: &Item) -> bool {
    d.file
        .as_ref()
        .is_none_or(|f| *f == item.file.hash.to_string())
}

/// What the models are told.
pub(crate) static PROMPTS: PromptAsset = PromptAsset::new(include_str!("../assets/prompts.toml"));

/// A question to a model with the prompt named after its `task`, for JSON of this schema.
pub(crate) fn ask(
    task: &str,
    question: impl Into<String>,
    schema: Value,
) -> Result<Ask, CommandError> {
    Ok(Ask::prompt(task, PROMPTS.get(task)?, question).schema(schema))
}

impl Knowledge {
    /// A new engine.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Ask `machine` whether it is low on power.
    pub fn use_machine(&self, machine: Arc<dyn ep_os::Machine>) {
        *self.machine.write() = Some(machine);
    }

    fn low_on_power(&self) -> bool {
        let m = self.machine.read().clone();
        m.and_then(|m| m.low_on_power()).unwrap_or(false)
    }

    pub(crate) fn bus(&self) -> Result<Arc<Bus>, CommandError> {
        self.model.link().bus()
    }

    /// Call another engine's command; cancelling `cx` cancels it too.
    pub(crate) async fn call<T: DeserializeOwned>(
        &self,
        cx: &Cx,
        command: &str,
        input: Value,
    ) -> Result<T, CommandError> {
        self.model.link().call(cx, command, input).await
    }

    /// Papers of the library.
    pub(crate) async fn library(
        &self,
        cx: &Cx,
        only: Option<&[PaperId]>,
    ) -> Result<Vec<Item>, CommandError> {
        let all: Vec<Paper> = self
            .call(
                cx,
                "workspace.list_papers",
                json!({ "limit": 10_000, "offset": 0, "sort": "opened" }),
            )
            .await?;
        Ok(all
            .into_iter()
            .filter(|p| only.is_none_or(|o| o.contains(&p.id)))
            .map(|p| Item {
                id: p.id.to_string(),
                title: p.title.unwrap_or(p.original_name),
                file: p.file,
            })
            .collect())
    }

    /// Digests kept in the library (old formats are left out).
    pub(crate) async fn stored(
        &self,
        cx: &Cx,
        only: Option<&str>,
    ) -> Result<Vec<Digest>, CommandError> {
        let papers = only.map(|p| vec![p]);
        let v: Vec<PaperDigest> = self
            .call(cx, "workspace.get_digests", json!({ "papers": papers }))
            .await?;
        Ok(v.into_iter()
            .filter_map(|d| serde_json::from_value::<Digest>(d.data).ok())
            .filter(|d| d.version == DIGEST_VERSION)
            .collect())
    }

    pub(crate) async fn item(&self, cx: &Cx, id: PaperId) -> Result<Item, CommandError> {
        let p: Paper = self
            .call(cx, "workspace.get_paper", json!({ "id": id }))
            .await?;
        Ok(Item {
            id: p.id.to_string(),
            title: p.title.unwrap_or(p.original_name),
            file: p.file,
        })
    }

    /// The same; `None` when the paper is no longer in the library.
    pub(crate) async fn item_there(
        &self,
        cx: &Cx,
        id: PaperId,
    ) -> Result<Option<Item>, CommandError> {
        match self.item(cx, id).await {
            Ok(i) => Ok(Some(i)),
            Err(CommandError::Failed { kind, .. }) if kind == "not_found" => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Make (or finish) the digest of a paper.
    ///
    /// # Errors
    /// The paper has no text, or an engine failed.
    pub async fn digest_paper(&self, cx: &Cx, i: DigestRequest) -> Result<Digest, CommandError> {
        let item = self.item(cx, i.paper).await?;
        let old = self
            .stored(cx, Some(&item.id))
            .await?
            .pop()
            .filter(|_| !i.force);
        if let Some(d) = &old
            && is_ready(d, &item)
        {
            return Ok(d.clone());
        }
        let d = self.full(cx, &item, old, &|_, _, _| true).await?;
        self.say_digested(cx, &d);
        Ok(d)
    }

    pub(crate) fn say_digested(&self, cx: &Cx, d: &Digest) {
        if let Ok(bus) = self.bus() {
            bus.events().publish(
                events::DIGESTED,
                json!({ "paper": d.paper, "level": d.level, "complete": d.complete }),
                cx.clock.now_ms(),
            );
        }
    }

    fn set(&self, cx: &Cx, f: impl FnOnce(&mut DigestStatus)) {
        let s = {
            let mut s = self.status.lock();
            f(&mut s);
            s.clone()
        };
        if let Ok(bus) = self.bus() {
            bus.events()
                .publish(events::DIGESTING, json!(s), cx.clock.now_ms());
        }
    }

    /// Start making digests in the background; papers that are named come next.
    fn start(self: &Arc<Self>, cx: &Cx, i: &DigestLibrary) -> DigestStatus {
        let named: Vec<String> = i.papers.iter().flatten().map(ToString::to_string).collect();
        {
            let mut stop = self.stop.lock();
            let mut status = self.status.lock();
            if i.auto && status.stopped {
                return status.clone();
            }
            if i.full && !i.auto {
                self.ask_again();
            }
            if !named.is_empty() {
                self.named.fetch_add(1, Ordering::SeqCst);
            }
            for (n, id) in named.iter().enumerate() {
                if i.force {
                    self.anew.lock().insert(id.clone());
                }
                self.problems.lock().remove(id);
                let at_work = status.at_work.iter().any(|w| w.paper == *id) && !i.force;
                if i.auto {
                    // The paper opened last goes first.
                    if !at_work {
                        status.next.retain(|x| x != id);
                        let n = n.min(status.next.len());
                        status.next.insert(n, id.clone());
                    }
                } else {
                    self.asked.lock().insert(id.clone());
                    if !status.next.contains(id) && !at_work {
                        status.next.push(id.clone());
                    }
                }
            }
            if status.running {
                status.full |= i.full;
                return status.clone();
            }
            *stop = Some(CancellationToken::new());
            *status = DigestStatus {
                running: true,
                full: i.full,
                next: std::mem::take(&mut status.next),
                cost: status.cost.take(),
                ..DigestStatus::default()
            };
        }
        let me = self.clone();
        let mut own = Cx::new(
            cx.actor.clone(),
            cx.correlation,
            cx.clock.clone(),
            cx.ids.clone(),
        );
        own.cancel = self.stop.lock().clone().unwrap_or_default();
        tokio::spawn(async move {
            let r = me.make_all(&own).await;
            me.asked.lock().clear();
            me.set(&own, |s| {
                s.running = false;
                s.full = false;
                s.paper = None;
                s.at_work.clear();
                s.next.clear();
                s.current = None;
                s.step = None;
                s.waiting = None;
                s.error = match r {
                    Ok(()) | Err(CommandError::Cancelled) => None,
                    Err(CommandError::Failed { kind, .. })
                        if kind == "no_model" || kind == "no_runtime" =>
                    {
                        Some(kind)
                    }
                    Err(e) => Some(e.to_string()),
                };
            });
        });
        self.status.lock().clone()
    }

    /// Wait while the computer is low on power and nobody asked for this paper.
    async fn wait_for_power(&self, cx: &Cx, id: &str) -> Result<(), CommandError> {
        while self.low_on_power() && !self.asked.lock().contains(id) {
            if self.status.lock().waiting.is_none() {
                self.set(cx, |s| s.waiting = Some(Waiting::Battery));
            }
            tokio::select! {
                () = tokio::time::sleep(BATTERY_LOOK) => {}
                () = cx.cancel.cancelled() => return Err(CommandError::Cancelled),
            }
            // Something a person asked for goes first.
            let asked = self.asked.lock().clone();
            if self.status.lock().next.iter().any(|n| asked.contains(n)) {
                return Err(CommandError::failed(GAVE_WAY, "another paper goes first"));
            }
        }
        if self.status.lock().waiting.is_some() {
            self.set(cx, |s| s.waiting = None);
        }
        Ok(())
    }

    /// The quick digests, of every paper that has none (or a changed file).
    /// `indexed` holds the file of each paper whose passages were made in this run.
    async fn quick_ones(
        &self,
        cx: &Cx,
        items: &[Item],
        indexed: &mut HashMap<String, String>,
    ) -> Result<(), CommandError> {
        let have: HashMap<String, Digest> = self
            .stored(cx, None)
            .await?
            .into_iter()
            .map(|d| (d.paper.clone(), d))
            .collect();
        for p in items
            .iter()
            .filter(|p| have.get(&p.id).is_none_or(|d| !of_file(d, p)))
        {
            if cx.is_cancelled() {
                return Err(CommandError::Cancelled);
            }
            if self.problems.lock().contains_key(&p.id) {
                continue;
            }
            self.set(cx, |s| s.current = Some(p.title.clone()));
            match self.basic(cx, p).await {
                Ok((d, _)) => {
                    self.keep(cx, &d).await?;
                    self.say_digested(cx, &d);
                }
                Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
                // A scanned or damaged paper does not hold up the others.
                Err(e) => self.problem(p, &e),
            }
            tokio::task::yield_now().await;
        }
        // Passages come with the quick digests: no model, a moment per paper.
        for p in items {
            let file = p.file.hash.to_string();
            if self.problems.lock().contains_key(&p.id) || indexed.get(&p.id) == Some(&file) {
                continue;
            }
            let Ok(paper) = p.id.parse::<PaperId>() else {
                continue;
            };
            match self
                .index_paper(
                    cx,
                    IndexRequest {
                        paper,
                        force: false,
                    },
                )
                .await
            {
                Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
                Err(e) => tracing::info!(paper = %p.title, %e, "not indexed"),
                Ok(_) => {}
            }
            indexed.insert(p.id.clone(), file);
            tokio::task::yield_now().await;
        }
        Ok(())
    }

    fn problem(&self, p: &Item, e: &CommandError) {
        tracing::info!(paper = %p.title, %e, "not understood");
        let kind = match e {
            CommandError::Failed { kind, .. } => kind.clone(),
            e => e.to_string(),
        };
        self.problems.lock().insert(p.id.clone(), kind);
    }

    /// Papers at work changed: what is shown of them.
    fn show(s: &mut DigestStatus) {
        let first = s.at_work.first();
        s.paper = first.map(|w| w.paper.clone());
        s.current = first.map(|w| w.title.clone());
        let known = || s.at_work.iter().filter(|w| w.section > 0);
        let sum = |f: fn(&AtWork) -> u32| known().map(f).sum::<u32>();
        // One paper: the section it is at. Several: those that are done, and one more.
        let papers = u32::try_from(known().count()).unwrap_or(0);
        s.step = (papers > 0).then(|| {
            let at = sum(|w| w.section) - (papers - 1);
            format!("{at} / {}", sum(|w| w.sections))
        });
    }

    /// Read one paper; it is at work already.
    async fn one(
        self: Arc<Self>,
        cx: Cx,
        p: Item,
        old: Option<Digest>,
        was_named: bool,
        begun: u64,
    ) -> (Item, bool, Result<Digest, CommandError>) {
        let mine = self.asked.lock().contains(&p.id);
        let step = |n: usize, of: usize, most: Option<usize>| {
            let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
            self.set(&cx, |s| {
                if let Some(w) = s.at_work.iter_mut().find(|w| w.paper == p.id) {
                    (w.section, w.sections) = (count(n), count(of));
                }
                Self::show(s);
            });
            let Some(most) = most else {
                return true;
            };
            {
                // On this computer one paper is read at a time: of several that were sent to a
                // server and now come back here, one goes on.
                let mut here = self.here.lock();
                if most > 1 {
                    here.take_if(|id| *id == p.id);
                } else if here.get_or_insert_with(|| p.id.clone()) != &p.id {
                    return false;
                }
            }
            let s = self.status.lock();
            // There, a paper nobody asked for gives way to one that was opened or asked for.
            let later =
                most == 1 && self.named.load(Ordering::SeqCst) != begun && !s.next.is_empty();
            mine || (!later && (was_named || s.full))
        };
        let made = match self.wait_for_power(&cx, &p.id).await {
            Ok(()) => self.full(&cx, &p, old, &step).await,
            Err(e) => Err(e),
        };
        (p, was_named, made)
    }

    /// Begin the papers that can be read now: those named first, then (when all are wanted) the one
    /// opened last. One at a time on this computer, all of them when a server reads them.
    async fn begin(
        self: &Arc<Self>,
        cx: &Cx,
        indexed: &mut HashMap<String, String>,
        work: &mut JoinSet<(Item, bool, Result<Digest, CommandError>)>,
    ) -> Result<(), CommandError> {
        // Looked at anew every time: papers are added, opened and removed meanwhile.
        let items = self.library(cx, None).await?;
        self.quick_ones(cx, &items, indexed).await?;
        let stored = self.stored(cx, None).await?;
        let ready = |p: &Item| stored.iter().any(|d| d.paper == p.id && is_ready(d, p));
        let possible = |p: &Item| !self.problems.lock().contains_key(&p.id);
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        self.set(cx, |s| {
            s.total = count(items.iter().filter(|p| possible(p)).count());
            s.done = count(items.iter().filter(|p| ready(p)).count());
        });
        let begun = self.named.load(Ordering::SeqCst);
        let (named, all) = {
            let s = self.status.lock();
            (s.next.clone(), s.full)
        };
        let rest = items
            .iter()
            .filter(|p| all && !named.contains(&p.id) && !ready(p) && possible(p));
        let rest: Vec<&Item> = rest.collect();
        let of = |id: &str| stored.iter().find(|d| d.paper == id);
        let at_work: HashSet<String> = {
            let s = self.status.lock();
            s.at_work.iter().map(|w| w.paper.clone()).collect()
        };
        let left = |id: &str, named: bool| Left {
            id: id.to_owned(),
            tokens: left_of(of(id)),
            named,
        };
        let left = named
            .iter()
            .map(|id| left(id, true))
            .chain(rest.iter().map(|p| left(&p.id, false)))
            .filter(|l| !at_work.contains(&l.id))
            .collect();
        let held = self.held_back(cx, left, all).await?;
        // They are read with all the others, after a yes.
        self.status.lock().next.retain(|id| !held.contains(id));
        let row = named
            .iter()
            .map(|id| (true, id.as_str()))
            .chain(rest.iter().map(|p| (false, p.id.as_str())))
            .filter(|(_, id)| !held.contains(*id));
        for (was_named, id) in row {
            if self.status.lock().at_work.iter().any(|w| w.paper == id) {
                continue; // made anew when it is done
            }
            let p = items.iter().find(|p| p.id == id);
            let wanted = p.filter(|p| !ready(p) || self.anew.lock().contains(id));
            let Some(p) = wanted else {
                self.status.lock().next.retain(|x| x != id);
                continue;
            };
            let most = self.at_once(cx, id).await;
            if most > 1 && work.len() >= most {
                continue; // begun when one of them is done
            }
            if most == 1 {
                let mut here = self.here.lock();
                if here.is_some() {
                    continue;
                }
                *here = Some(p.id.clone());
            }
            let anew = self.anew.lock().remove(id);
            let old = stored.iter().find(|d| d.paper == id && !anew).cloned();
            self.set(cx, |s| {
                s.next.retain(|x| x != id);
                s.at_work.push(AtWork {
                    paper: p.id.clone(),
                    title: p.title.clone(),
                    section: 0,
                    sections: 0,
                });
                Self::show(s);
            });
            let mut own = Cx::new(
                cx.actor.clone(),
                cx.ids.next(),
                cx.clock.clone(),
                cx.ids.clone(),
            );
            own.cancel = cx.cancel.clone();
            work.spawn(self.clone().one(own, p.clone(), old, was_named, begun));
        }
        Ok(())
    }

    async fn make_all(self: &Arc<Self>, cx: &Cx) -> Result<(), CommandError> {
        // Ends what is at work when it ends early.
        let mut own = Cx::new(
            cx.actor.clone(),
            cx.correlation,
            cx.clock.clone(),
            cx.ids.clone(),
        );
        own.cancel = cx.cancel.child_token();
        let mut work = JoinSet::new();
        let r = self.make_each(&own, &mut work).await;
        own.cancel.cancel();
        // What each has read so far is kept before it ends.
        while work.join_next().await.is_some() {}
        *self.here.lock() = None;
        r
    }

    async fn make_each(
        self: &Arc<Self>,
        cx: &Cx,
        work: &mut JoinSet<(Item, bool, Result<Digest, CommandError>)>,
    ) -> Result<(), CommandError> {
        let mut wrong = 0;
        let mut indexed = HashMap::new();
        loop {
            if cx.is_cancelled() {
                return Err(CommandError::Cancelled);
            }
            let named = self.named.load(Ordering::SeqCst);
            self.begin(cx, &mut indexed, work).await?;
            let here = self.here.lock().is_some();
            let ended = loop {
                tokio::select! {
                    e = work.join_next() => break e,
                    // A paper that was opened meanwhile is begun without waiting, and all of them
                    // when the person sends the work from this computer to a server.
                    () = tokio::time::sleep(NAMED_LOOK) => {
                        let left = here && self.here.lock().is_none();
                        if left || self.named.load(Ordering::SeqCst) != named {
                            break None;
                        }
                    }
                }
            };
            let Some(ended) = ended else {
                let more = !self.status.lock().next.is_empty();
                if work.is_empty() && !more {
                    return Ok(());
                }
                continue;
            };
            let Ok((p, was_named, made)) = ended else {
                return Err(CommandError::failed(
                    "internal",
                    "reading a paper broke off",
                ));
            };
            self.here.lock().take_if(|id| *id == p.id);
            self.set(cx, |s| {
                s.at_work.retain(|w| w.paper != p.id);
                Self::show(s);
            });
            match made {
                Ok(d) => {
                    wrong = 0;
                    self.asked.lock().remove(&p.id);
                    self.say_digested(cx, &d);
                }
                Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
                Err(CommandError::Failed { kind, .. }) if kind == GAVE_WAY => {
                    // A paper that was opened is gone on with afterwards.
                    if was_named {
                        let mut s = self.status.lock();
                        if !s.next.contains(&p.id) {
                            s.next.push(p.id.clone());
                        }
                    }
                }
                Err(e) => {
                    let hopeless = matches!(&e, CommandError::Failed { kind, .. } if ["no_model", "no_runtime", "start_failed"].contains(&kind.as_str()));
                    self.problem(&p, &e);
                    let no_text = matches!(&e, CommandError::Failed { kind, .. } if kind == ep_knowledge_contract::errors::NO_TEXT);
                    wrong += u32::from(!no_text);
                    if hopeless {
                        self.problems.lock().remove(&p.id);
                    }
                    if hopeless || wrong >= 3 {
                        return Err(e);
                    }
                }
            }
        }
    }

    async fn infos(&self, cx: &Cx, i: Papers) -> Result<Vec<DigestInfo>, CommandError> {
        let items = self.library(cx, i.papers.as_deref()).await?;
        let have = self.stored(cx, None).await?;
        Ok(items
            .into_iter()
            .map(|p| {
                let d = have.iter().find(|d| d.paper == p.id);
                DigestInfo {
                    level: d.map(|d| d.level),
                    complete: d.is_some_and(|d| d.complete),
                    ready: d.is_some_and(|d| is_ready(d, &p)),
                    problem: self.problems.lock().get(&p.id).cloned(),
                    summary: d.map(|d| d.summary.clone()).unwrap_or_default(),
                    topics: d.map(|d| d.topics.clone()).unwrap_or_default(),
                    kind: d.map(|d| d.kind.clone()).unwrap_or_default(),
                    sections: d.map_or(0, |d| u32::try_from(d.sections.len()).unwrap_or(0)),
                    model: d.and_then(|d| d.model.clone()),
                    made_ms: d.map_or(0, |d| d.made_ms),
                    paper: p.id,
                }
            })
            .collect())
    }

    /// Register the commands on `bus`.
    ///
    /// # Errors
    /// Duplicate names.
    #[allow(clippy::too_many_lines)] // one entry per command
    pub fn register(self: &Arc<Self>, bus: &Arc<Bus>) -> Result<(), RegisterError> {
        self.model.link().set(bus);
        *self.me.write() = Arc::downgrade(self);
        macro_rules! reg {
            ($name:expr, $summary:expr, $perm:expr, |$me:ident, $cx:ident, $i:ident: $t:ty| $body:expr) => {{
                let me = self.clone();
                bus.register(
                    Spec {
                        name: $name,
                        summary: $summary,
                        stability: Stability::Experimental,
                        permission: $perm,
                    },
                    move |$cx, $i: $t| {
                        let $me = me.clone();
                        async move { $body }
                    },
                )?;
            }};
        }
        reg!(
            cmd::DIGEST_PAPER,
            "Make the digest of a paper: summaries, tags and terms of every section",
            Permission::create(),
            |me, cx, i: DigestRequest| {
                let _mark = me.mark(&cx, Some(vec![i.paper]), vec![]).await;
                me.digest_paper(&cx, i).await
            }
        );
        reg!(
            cmd::DIGESTS,
            "What digests there are",
            Permission::read(),
            |me, cx, i: Papers| me.infos(&cx, i).await
        );
        reg!(
            cmd::GET_DIGEST,
            "The digest of a paper",
            Permission::read(),
            |me, cx, i: DigestRequest| {
                Ok(me.stored(&cx, Some(&i.paper.to_string())).await?.pop())
            }
        );
        reg!(
            cmd::DIGEST_LIBRARY,
            "Make digests of the library in the background",
            Permission::create(),
            |me, cx, i: DigestLibrary| Ok(me.start(&cx, &i))
        );
        reg!(
            cmd::DIGEST_STOP,
            "Stop making digests",
            Permission::read(),
            |me, _cx, _i: ()| {
                if let Some(t) = me.stop.lock().as_ref() {
                    t.cancel();
                }
                let mut s = me.status.lock();
                s.stopped = true;
                Ok(s.clone())
            }
        );
        reg!(
            cmd::DIGEST_STATUS,
            "State of making digests",
            Permission::read(),
            |me, _cx, _i: ()| Ok(me.status.lock().clone())
        );
        reg!(
            cmd::DIGEST_ANSWER,
            "Read the papers that wait for a yes because a service would read many, or later",
            Permission::create(),
            |me, cx, i: DigestAnswer| me.answer_cost(&cx, i)
        );
        reg!(
            cmd::MAY_READ,
            "Whether questions about these papers that nobody waits for may go to a service",
            Permission::read(),
            |me, cx, i: MayRead| Ok(me.may_read_now(&cx, &i).await)
        );
        reg!(
            cmd::FIND,
            "Ask the library: papers it can be in, and the nearest places",
            Permission::read(),
            |me, cx, i: FindRequest| {
                let _mark = me.mark(&cx, i.papers.clone(), vec![]).await;
                me.find(&cx, i).await
            }
        );
        reg!(
            cmd::MATRIX_CELL,
            "One cell of the cross-paper matrix, from its paper, with a located quote",
            Permission::read(),
            |me, cx, i: MatrixCellRequest| {
                let _mark = me.mark(&cx, Some(vec![i.paper]), vec![]).await;
                me.matrix_cell(&cx, i).await
            }
        );
        reg!(
            cmd::MATRIX_KEPT,
            "The cells of a matrix that are there already; none is made",
            Permission::read(),
            |me, cx, i: MatrixKeptRequest| me.matrix_kept(&cx, i).await
        );
        reg!(
            cmd::OUTLINE,
            "The AI outline of a paper: bullets per key section, each with a located quote",
            Permission::read(),
            |me, cx, i: OutlineRequest| {
                let _mark = me.mark(&cx, Some(vec![i.paper]), vec![]).await;
                me.outline(&cx, i).await
            }
        );
        reg!(
            cmd::KEPT_OUTLINE,
            "The AI outline kept with a paper, if there is one; nothing is made",
            Permission::read(),
            |me, cx, i: KeptOutlineRequest| me.kept_outline(&cx, i).await
        );
        reg!(
            cmd::QUICK_READ,
            "Quick Read: for a question, what the paper answers, how, and its caveats, with quotes",
            Permission::read(),
            |me, cx, i: QuickReadRequest| {
                let _mark = me.mark(&cx, Some(vec![i.paper]), vec![]).await;
                me.quick_read(&cx, i).await
            }
        );
        reg!(
            cmd::INDEX_PAPER,
            "Make the passages of a paper and index them",
            Permission::create(),
            |me, cx, i: IndexRequest| me.index_paper(&cx, i).await
        );
        reg!(
            cmd::INDEX_STATUS,
            "What is indexed",
            Permission::read(),
            |me, cx, i: Papers| me.index_infos(&cx, i.papers).await
        );
        reg!(
            cmd::PASSAGES,
            "The passages of a paper, with their place on the page",
            Permission::read(),
            |me, cx, i: PaperRequest| me.passages_of(&cx, i.paper).await
        );
        reg!(
            cmd::PASSAGE_VECTORS,
            "The vectors a paper's passages have, and their model; none is made",
            Permission::read(),
            |me, cx, i: PaperRequest| me.passage_vectors(&cx, i.paper).await
        );
        reg!(
            cmd::SEARCH,
            "Search passages by words and meaning",
            Permission::read(),
            |me, cx, i: PassageSearch| me.search(&cx, i).await
        );
        reg!(
            cmd::LOCATE,
            "The exact place of a quote on the page",
            Permission::read(),
            |me, cx, i: LocateRequest| me.locate(&cx, i).await
        );
        reg!(
            cmd::PAPER_CHAT,
            "Ask a chat with papers; the answer cites the passages it stands on",
            Permission::create(),
            |me, cx, i: ChatRequest| {
                // In a task of its own: the bus drops the handler of a cancelled call, and a stopped
                // answer is kept.
                tokio::spawn(async move { me.paper_chat(&cx, i).await })
                    .await
                    .map_err(|e| CommandError::failed("io", e))?
            }
        );
        reg!(
            cmd::CHATS,
            "The chats with papers",
            Permission::read(),
            |me, cx, i: ScopeRequest| me.chats(&cx, i.scope).await
        );
        reg!(
            cmd::CHAT,
            "One chat with its questions and answers",
            Permission::read(),
            |me, cx, i: ChatRef| me.chat(&cx, i.id).await
        );
        reg!(
            cmd::RENAME_CHAT,
            "Rename a chat",
            Permission::create(),
            |me, cx, i: RenameChat| me.rename_chat(&cx, i.id, i.title).await
        );
        reg!(
            cmd::REMOVE_CHAT,
            "Remove a chat",
            Permission::create(),
            |me, cx, i: ChatRef| me.remove_chat(&cx, i.id).await
        );
        reg!(
            cmd::TERM_USAGE,
            "Where a term is defined and used in a paper",
            Permission::read(),
            |me, cx, i: TermRequest| {
                let _mark = me.mark(&cx, Some(vec![i.paper]), vec![]).await;
                me.term_usage(&cx, i).await
            }
        );
        reg!(
            cmd::MEANINGS,
            "What the abbreviations of a paper stand for in it",
            Permission::read(),
            |me, cx, i: MeaningsRequest| me.meanings(&cx, i).await
        );
        reg!(
            cmd::SET_MEANING,
            "Say what an abbreviation stands for in a paper",
            Permission::create(),
            |me, cx, i: SetMeaning| me.set_meaning(&cx, i).await
        );
        reg!(
            cmd::JUDGE,
            "Ask a narrow yes/no judge (answers the question, supports the claim, defines the term)",
            Permission::read(),
            |me, cx, i: JudgeRequest| {
                // The text judged may come from any paper: the library decides.
                let _mark = me.mark(&cx, None, vec![]).await;
                me.judge(&cx, i).await
            }
        );
        reg!(
            cmd::REFERENCES,
            "A paper's reference list, with what is known of each entry",
            Permission::read(),
            |me, cx, i: PaperRequest| me.references(&cx, i.paper).await
        );
        reg!(
            cmd::RESOLVE_REFERENCE,
            "A reference as a work: from the entry, or looked up in scholarly sources",
            Permission::scholarly(),
            |me, cx, i: ResolveReference| me.resolve_reference(&cx, i).await
        );
        reg!(
            cmd::MATCH_REFERENCES,
            "Match a paper's whole reference list with the works the sources say it cites",
            Permission::scholarly(),
            |me, cx, i: PaperRequest| me.match_references(&cx, i.paper).await
        );
        reg!(
            cmd::SCHOLAR_SEARCH,
            "Search scholarly sources",
            Permission::scholarly(),
            |me, cx, i: ScholarSearch| me.scholar_search(&cx, i).await
        );
        reg!(
            cmd::CITING,
            "Papers citing a work",
            Permission::scholarly(),
            |me, cx, i: WorkRequest| me.citing(&cx, i).await
        );
        reg!(
            cmd::NOTICES,
            "Comments on a work, replies, corrections and retractions",
            Permission::scholarly(),
            |me, cx, i: WorkRequest| me.notices(&cx, i).await
        );
        reg!(
            cmd::WORK_REFERENCES,
            "The works a work cites (its references)",
            Permission::scholarly(),
            |me, cx, i: WorkRequest| me.work_references(&cx, i).await
        );
        reg!(
            cmd::RELATED,
            "Papers related to a work",
            Permission::scholarly(),
            |me, cx, i: WorkRequest| me.related(&cx, i).await
        );
        reg!(
            cmd::FIND_WORK,
            "Look a work up by its DOI in scholarly sources",
            Permission::scholarly(),
            |me, cx, i: FindWork| me.find_work(&cx, i).await
        );
        reg!(
            cmd::LOOK_UP_PAPER,
            "Look the details of a paper up by its DOI, once, and keep them with it",
            Permission::scholarly(),
            |me, cx, i: PaperRequest| me.look_up_paper(&cx, i.paper).await
        );
        reg!(
            cmd::FETCH_FULLTEXT,
            "Add the open-access copy of a work to the library",
            Permission::scholarly(),
            |me, cx, i: FetchFulltext| me.fetch_fulltext(&cx, i).await
        );
        reg!(
            cmd::NETWORK_LOG,
            "What was asked of scholarly sources",
            Permission::read(),
            |me, _cx, i: NetworkLogRequest| Ok(me.network_log(i.limit.unwrap_or(200) as usize))
        );
        reg!(
            cmd::NETWORK_SETTING,
            "Whether scholarly sources may be asked",
            Permission::read(),
            |me, _cx, _i: ()| Ok(me.network_setting())
        );
        reg!(
            cmd::SENSITIVITY,
            "Whether the text of some papers must stay on this computer (air-gapped)",
            Permission::read(),
            |me, cx, i: SensitivityRequest| me.sensitivity_answer(&cx, i).await
        );
        reg!(
            cmd::SET_NETWORK,
            "Allow or stop asking scholarly sources",
            Permission::create(),
            |me, cx, i: NetworkSetting| {
                let set = me.set_network(i)?;
                me.bus()?
                    .events()
                    .publish(events::NETWORK_CHANGED, json!(set), cx.clock.now_ms());
                Ok::<_, CommandError>(set)
            }
        );
        reg!(
            cmd::HISTORY,
            "What AI said and what changed about a paper, newest first",
            Permission::read(),
            |me, cx, i: ep_workspace_contract::GetProvenance| me.history(&cx, i).await
        );
        reg!(
            cmd::EDIT_MEMORY,
            "Keep the person's correction beside what AI said",
            Permission::create(),
            |me, cx, i: ep_workspace_contract::EditProvenance| me.edit_memory(&cx, i).await
        );
        reg!(
            cmd::FORGET,
            "Delete entries of what AI said or what changed",
            Permission::destructive(),
            |me, cx, i: ep_workspace_contract::ForgetProvenance| me.forget(&cx, i).await
        );
        self.listen_for_provenance(bus);
        Ok(())
    }
}

#[cfg(test)]
mod prompt_tests {
    use super::PROMPTS;

    /// Every prompt named in the code of this engine is in the asset, and no other.
    #[test]
    fn every_prompt_asked_for_is_there() {
        let code = [
            include_str!("chat.rs"),
            include_str!("digest.rs"),
            include_str!("find.rs"),
            include_str!("matrix.rs"),
            include_str!("reading.rs"),
            include_str!("settle.rs"),
            include_str!("tables.rs"),
        ]
        .concat();
        let prompts = PROMPTS.all().unwrap();
        for name in prompts.names() {
            assert!(code.contains(&format!("\"{name}\"")), "{name} is not used");
        }
        let asked = ["get(\"", "ask(\"", "ask(\n"].iter().flat_map(|start| {
            code.split(start)
                .skip(1)
                .filter_map(|rest| rest.trim_start_matches([' ', '"']).split('"').next())
        });
        let mut n = 0;
        for name in asked.filter(|n| n.contains('.') && !n.contains(' ')) {
            assert!(prompts.get(name).is_ok(), "{name} is missing");
            n += 1;
        }
        assert!(n >= 10, "{n}");
    }
}
