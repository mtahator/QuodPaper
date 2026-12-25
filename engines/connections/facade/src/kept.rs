//! Maps that were made are kept (docs/design/faster-map-2026-12-24.md, problem 2): opened again,
//! a map is read, not made. Each is kept with everything it was made from; when one of those is
//! another now, the map is made anew.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use ep_bus::{CommandError, Cx};
use ep_connections_contract::profile::PROFILE_VERSION;
use ep_connections_contract::work::{LibraryMap, MapQuery};
use ep_connections_contract::{PackInfo, PaperId};
use ep_connections_core::ports::{PortResult, Tables};
use ep_connections_core::{fuse, map};
use serde::{Deserialize, Serialize};

use crate::{Connections, store_failed};

/// Memo kind of the kept maps and of the change count.
const MAPS: &str = "map";
/// Maps kept for one library: the whole of it, and the folders seen last.
const MOST: usize = 4;

/// Everything a map is made from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct MadeFrom {
    /// The papers asked for.
    asked: Option<Vec<PaperId>>,
    /// The papers in the library: one may be new, removed or restored.
    library: Vec<PaperId>,
    /// The versions of the profiles, of the links and of the map.
    versions: [u32; 3],
    /// The installed packs.
    packs: Vec<PackInfo>,
    /// How often a profile or a link changed ([`Connections::changing`]).
    changes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Kept {
    from: MadeFrom,
    map: LibraryMap,
}

/// The kept maps of the tables they were read from: another library has its own.
pub(crate) type KeptMaps = Option<(Arc<dyn Tables>, Vec<Kept>)>;

fn changes(t: &dyn Tables) -> PortResult<u64> {
    let n = t.memo(MAPS, "changes")?;
    Ok(n.and_then(|n| n.parse().ok()).unwrap_or(0))
}

/// Work that keeps a processor busy, away from the tasks that answer others.
pub(crate) async fn heavy<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, CommandError> + Send + 'static,
) -> Result<T, CommandError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| CommandError::failed("internal", e))?
}

impl Connections {
    /// Write something a map is made from. Counted before, so that a kept map never outlives a
    /// write that was cut off, and after, so that a map made meanwhile is not taken for a new one.
    pub(crate) fn changing(
        &self,
        t: &dyn Tables,
        write: impl FnOnce() -> PortResult<()>,
    ) -> Result<(), CommandError> {
        let count = || {
            let _one = self.counting.lock();
            t.put_memo(MAPS, "changes", &(changes(t)? + 1).to_string())
        };
        count().map_err(store_failed)?;
        let written = write();
        count().map_err(store_failed)?;
        written.map_err(store_failed)
    }

    async fn made_from(
        &self,
        cx: &Cx,
        t: &dyn Tables,
        i: &MapQuery,
    ) -> Result<MadeFrom, CommandError> {
        Ok(MadeFrom {
            changes: changes(t).map_err(store_failed)?,
            asked: i.papers.clone(),
            library: self.in_library(cx).await?.into_iter().collect(),
            versions: [PROFILE_VERSION, fuse::FUSE_VERSION, map::MAP_VERSION],
            packs: self.packs.packs().map_err(store_failed)?,
        })
    }

    /// The map of the papers asked for, or of every profiled paper (design §17.2): the kept one
    /// when nothing it was made from changed.
    pub(crate) async fn library_map(
        &self,
        cx: &Cx,
        i: &MapQuery,
    ) -> Result<LibraryMap, CommandError> {
        // One at a time: who asks for the map that is being made gets that one.
        let _one = self.mapping.lock().await;
        self.fresh_edges(cx).await?;
        let t = self.tables(cx).await?;
        let from = self.made_from(cx, t.as_ref(), i).await?;
        let kept = {
            let (t, slot) = (Arc::clone(&t), Arc::clone(&self.maps));
            let from = from.clone();
            heavy(move || {
                let mut slot = slot.lock();
                if !slot.as_ref().is_some_and(|(of, _)| Arc::ptr_eq(of, &t)) {
                    // What cannot be read (an older form) is made anew.
                    let all = t.memo(MAPS, "kept").map_err(store_failed)?;
                    let all = all.and_then(|all| serde_json::from_str(&all).ok());
                    *slot = Some((t, all.unwrap_or_default()));
                }
                let all = slot.iter().flat_map(|(_, all)| all);
                Ok(all
                    .into_iter()
                    .find(|k| k.from == from)
                    .map(|k| k.map.clone()))
            })
            .await?
        };
        if let Some(map) = kept {
            return Ok(map);
        }
        self.maps_made.fetch_add(1, Ordering::Relaxed);
        let map = self.make_map(cx, i).await?;
        // Overtaken by a change: right for now, but not to be kept.
        if self.made_from(cx, t.as_ref(), i).await? != from {
            return Ok(map);
        }
        let new = Kept {
            from,
            map: map.clone(),
        };
        let slot = Arc::clone(&self.maps);
        heavy(move || {
            let mut slot = slot.lock();
            let Some((of, all)) = slot.as_mut().filter(|(of, _)| Arc::ptr_eq(of, &t)) else {
                return Ok(());
            };
            // The newest first; one made of what is no more is never asked for again.
            all.retain(|k| {
                k.from.asked != new.from.asked
                    && k.from.changes == new.from.changes
                    && k.from.library == new.from.library
            });
            all.insert(0, new);
            all.truncate(MOST);
            // A map that cannot be written is made again after a restart; it is right all the same.
            if let Ok(text) = serde_json::to_string(&all) {
                let _ = of.put_memo(MAPS, "kept", &text);
            }
            Ok(())
        })
        .await?;
        Ok(map)
    }

    /// How many maps were made, not read (for tests).
    #[doc(hidden)]
    #[must_use]
    pub fn maps_made(&self) -> usize {
        self.maps_made.load(Ordering::Relaxed)
    }
}
