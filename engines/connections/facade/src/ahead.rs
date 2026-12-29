//! What Discover shows, made before it is opened (docs/design/faster-map-2026-12-24.md §7): the
//! walk of each paper that was read, one paper after the other, and what its links are about.
//! Only where the person allowed scholarly sources, never for a paper kept offline.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use ep_bus::{CommandError, Cx, Recv};
use ep_connections_contract::work::{DiscoverLinksQuery, DiscoverRequest};
use ep_connections_contract::{PaperId, errors, events};
use ep_inference_contract::Sensitivity;
use ep_knowledge_contract::{DigestStatus, events as knowledge};
use parking_lot::Mutex;
use serde_json::json;

use crate::ear::Ear;
use crate::{Connections, prepare::apart};

/// The walk Discover opens with.
const LEVELS: u8 = 1;
const PER_WORK: u32 = 10;
/// Walks in a row that failed, after which none is made until the app starts again.
const FAILURES: usize = 3;
/// When no source knew a paper and its bibliography could not be read, and for how long that holds.
const NONE_MEMO: &str = "discovery-none";
const NONE_MS: i64 = 30 * 24 * 60 * 60 * 1000;
/// How long a library that was just opened is left to the person.
pub(crate) const SETTLE: Duration = Duration::from_secs(10);
/// How often a walk that is under way looks whether the person still waits for another one.
const LOOK: Duration = Duration::from_millis(500);
/// How often the battery, and whether anyone is busy, are looked at before a walk begins.
const PAUSE: Duration = Duration::from_secs(3);

/// Who walks from which paper.
#[derive(Default)]
pub(crate) struct Walks {
    /// Each paper is walked from by one task at a time.
    turns: Mutex<BTreeMap<PaperId, Arc<tokio::sync::Mutex<()>>>>,
    /// The papers whose walk a person waits for.
    asked: Mutex<Vec<PaperId>>,
    pub(crate) machine: Mutex<Option<Arc<dyn ep_os::Machine>>>,
}

/// A person waits for the walk of a paper until this is dropped.
pub(crate) struct Asked<'a>(&'a Walks, PaperId);

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        let mut asked = self.0.asked.lock();
        if let Some(n) = asked.iter().position(|p| *p == self.1) {
            asked.swap_remove(n);
        }
    }
}

impl Walks {
    pub(crate) fn turn_of(&self, paper: PaperId) -> Arc<tokio::sync::Mutex<()>> {
        Arc::clone(self.turns.lock().entry(paper).or_default())
    }

    pub(crate) fn asked(&self, paper: PaperId) -> Asked<'_> {
        self.asked.lock().push(paper);
        Asked(self, paper)
    }

    /// Wait while a person waits for the walk of another paper only.
    pub(crate) async fn give_way(&self, mine: PaperId) {
        loop {
            {
                let asked = self.asked.lock();
                if asked.is_empty() || asked.contains(&mine) {
                    return;
                }
            }
            tokio::time::sleep(LOOK).await;
        }
    }

    fn low_on_power(&self) -> bool {
        let machine = self.machine.lock().clone();
        machine.and_then(|m| m.low_on_power()).unwrap_or(false)
    }
}

impl Connections {
    /// Make the walks of the papers read, now and whenever there may be more to do, until the bus
    /// is gone or the sources keep failing.
    pub(crate) async fn walk_ahead(self: Arc<Self>, cx: Cx) {
        let Ok(bus) = self.model.link().bus() else {
            return;
        };
        let hear = |kind: &str| Ear::on(bus.events(), kind);
        let mut opened = hear(ep_workspace_contract::events::OPENED);
        let mut linked = hear(events::CHANGED);
        let mut reading = hear(knowledge::DIGESTING);
        let mut allowed = hear(knowledge::NETWORK_CHANGED);
        drop(bus);
        let mut tried = BTreeSet::new();
        let mut failed = 0;
        loop {
            while failed < FAILURES
                && let Some(paper) = self.next_to_walk(&cx, &tried).await
            {
                tried.insert(paper);
                if self.walk_one(&apart(&cx), paper).await {
                    failed = 0;
                } else {
                    failed += 1;
                }
            }
            if failed >= FAILURES {
                return;
            }
            let go_on = tokio::select! {
                there = opened.recv() => {
                    tokio::time::sleep(SETTLE).await;
                    !matches!(there, Recv::Closed)
                }
                there = linked.recv() => !matches!(there, Recv::Closed),
                there = ended(&mut reading) => there,
                there = allowed.recv() => !matches!(there, Recv::Closed),
            };
            if !go_on {
                return;
            }
        }
    }

    /// The next paper to walk from: read, in the library, not kept offline, without a walk. None
    /// while papers are read, and where sources are not allowed.
    async fn next_to_walk(&self, cx: &Cx, tried: &BTreeSet<PaperId>) -> Option<PaperId> {
        loop {
            // The map goes first, and so does the person; nothing starts on a low battery. No
            // engine is asked anything meanwhile.
            while self.not_now() {
                tokio::time::sleep(PAUSE).await;
            }
            if self.network_on(cx).await.is_err() {
                return None;
            }
            let reads: Result<DigestStatus, _> =
                self.call(cx, "knowledge.digest_status", json!(null)).await;
            if reads.is_ok_and(|s| s.running) || self.embedder(cx).await.is_none() {
                return None;
            }
            let next = self.without_walk(cx, tried).await?;
            if !self.not_now() {
                return Some(next);
            }
        }
    }

    /// A paper is being profiled, a person waits for a walk, or the battery is low.
    fn not_now(&self) -> bool {
        !self.turns.idle() || !self.walks.asked.lock().is_empty() || self.walks.low_on_power()
    }

    async fn without_walk(&self, cx: &Cx, tried: &BTreeSet<PaperId>) -> Option<PaperId> {
        let there = self.in_library(cx).await.ok()?;
        let t = self.tables(cx).await.ok()?;
        for paper in t.profiled().ok()? {
            if tried.contains(&paper) || !there.contains(&paper) {
                continue;
            }
            let none = t.memo(NONE_MEMO, &paper.to_string()).ok()?;
            let none = none.and_then(|s| s.parse::<i64>().ok());
            if none.is_some_and(|at| cx.clock.now_ms() - at < NONE_MS) {
                continue;
            }
            if self
                .newest_walk(cx, paper)
                .await
                .ok()?
                .is_some_and(|d| d.noticed)
            {
                continue;
            }
            let own = apart(cx);
            let reach = self.model.of_papers(&own, &[paper], &[], None).await;
            if reach.sensitivity == Sensitivity::Any {
                return Some(paper);
            }
        }
        None
    }

    /// Walk from a paper and keep what its links are about; whether that went well.
    async fn walk_one(&self, cx: &Cx, paper: PaperId) -> bool {
        // One kept from before comments and corrections were asked for gets them, as it is.
        let kept = self.newest_walk(cx, paper).await.ok().flatten();
        let (levels, per_work) = kept.map_or((LEVELS, PER_WORK), |d| (d.levels, d.per_work));
        let i = DiscoverRequest {
            paper,
            levels,
            per_work,
            again: false,
            kept_only: false,
        };
        match self.walk_of(cx, &i, true).await {
            Ok(_) => {}
            // The sources answered, and none knows the paper: not asked again for a while.
            Err(CommandError::Failed { kind, .. }) if kind == errors::SOURCE_FAILED => {
                if let Ok(t) = self.tables(cx).await {
                    let now = cx.clock.now_ms().to_string();
                    let _ = t.put_memo(NONE_MEMO, &paper.to_string(), &now);
                }
                return true;
            }
            Err(_) => return false,
        }
        let q = DiscoverLinksQuery {
            paper,
            levels,
            per_work,
        };
        self.discover_links(cx, &q).await.is_ok()
    }
}

/// Wait until a round of reading is over; `false` when the bus is gone.
async fn ended(reading: &mut Ear) -> bool {
    loop {
        match reading.recv().await {
            Recv::Closed => return false,
            Recv::Missed(_) => return true,
            Recv::Event(e) if e.data["running"] == json!(false) => return true,
            Recv::Event(_) => {}
        }
    }
}
