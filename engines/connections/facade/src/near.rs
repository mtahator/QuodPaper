//! Pack pages near a paper, by meaning (design §16.5). Searching a pack looks at every vector of
//! it, so what was found is kept with everything it was made from: the paper's profile and the
//! pack, to the byte. When one of those is another now, that pack is searched again.

use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

use ep_bus::{CommandError, Cx};
use ep_connections_contract::profile::{ParagraphRole, Profile};
use ep_connections_contract::work::{PackNear, PackNearQuery};
use ep_connections_contract::{PackInfo, PaperId, errors};
use ep_connections_core::ports::{PackShelf, PortResult, Tables};
use ep_connections_core::profile::same_embedder;
use serde::{Deserialize, Serialize};

use crate::kept::heavy;
use crate::{Connections, store_failed};

/// Memo kind of the pages found near a paper.
const NEAR: &str = "near";
/// Raised when the search itself changes.
const NEAR_VERSION: u32 = 1;
/// Most pages of one pack, and most asked for.
const MOST: usize = 50;
/// Paragraphs of the paper that are looked for, and the pack's nearest for each.
const PARAGRAPHS: usize = 30;
const EACH: usize = 3;

/// The pages of one pack near a paper.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Found {
    pack: PackInfo,
    /// The pack's content ([`PackShelf::content`]).
    content: String,
    near: Vec<PackNear>,
}

/// What was found near one paper.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Kept {
    version: u32,
    /// The profile's version and when it was made.
    profile: (u32, i64),
    packs: Vec<Found>,
}

fn best_first(v: &mut [PackNear]) {
    v.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.title.cmp(&b.title))
    });
}

/// The pages of `pack` near the telling paragraphs of `p`, best first.
fn search(packs: &dyn PackShelf, pack: &str, p: &Profile) -> PortResult<Vec<PackNear>> {
    let Some(model) = p.embedder.as_deref() else {
        return Ok(Vec::new());
    };
    if !packs
        .embedder(pack)?
        .is_some_and(|e| same_embedder(&e, model))
    {
        return Ok(Vec::new());
    }
    let telling: Vec<usize> = p
        .paragraphs
        .iter()
        .enumerate()
        .filter(|(i, x)| {
            p.vectors.get(*i).is_some_and(|v| !v.is_empty())
                && matches!(x.role, ParagraphRole::Method | ParagraphRole::Abstract)
        })
        .map(|(i, _)| i)
        .take(PARAGRAPHS)
        .collect();
    let queries: Vec<&[f32]> = telling.iter().map(|&i| p.vectors[i].as_slice()).collect();
    let pages = packs.pages(pack)?;
    let mut best: BTreeMap<u32, PackNear> = BTreeMap::new();
    for (&i, near) in telling.iter().zip(packs.nearest_all(pack, &queries, EACH)?) {
        for (n, score) in near {
            let Some(par) = packs.paragraph(pack, n)? else {
                continue;
            };
            let Some(page) = pages.get(par.page as usize) else {
                continue;
            };
            if best.get(&par.page).is_none_or(|b| score > b.score) {
                best.insert(
                    par.page,
                    PackNear {
                        pack: pack.to_owned(),
                        title: page.title.clone(),
                        url: page.url.clone(),
                        paragraph: par.text,
                        score,
                        from: p.paragraphs[i].n,
                        page: p.paragraphs[i].pages[0],
                    },
                );
            }
        }
    }
    let mut v: Vec<PackNear> = best.into_values().collect();
    best_first(&mut v);
    v.truncate(MOST);
    Ok(v)
}

/// The pages near a paper, and how many packs were searched for them.
fn near(
    t: &dyn Tables,
    packs: &dyn PackShelf,
    paper: PaperId,
) -> Result<(Vec<PackNear>, usize), CommandError> {
    let none = || CommandError::failed(errors::NO_PROFILE, "profile the paper first");
    let profile = t
        .profile_made(paper)
        .map_err(store_failed)?
        .ok_or_else(none)?;
    let key = paper.to_string();
    // What cannot be read (an older form) is made anew.
    let mut kept: Kept = t
        .memo(NEAR, &key)
        .map_err(store_failed)?
        .and_then(|k| serde_json::from_str(&k).ok())
        .filter(|k: &Kept| k.version == NEAR_VERSION && k.profile == profile)
        .unwrap_or_default();
    let (mut found, mut searched) = (Vec::new(), 0);
    let mut data: Option<Profile> = None;
    for pack in packs.packs().map_err(store_failed)? {
        let content = packs.content(&pack.id).map_err(store_failed)?;
        let at = kept
            .packs
            .iter()
            .position(|f| f.pack == pack && f.content == content);
        if let Some(at) = at {
            found.push(kept.packs.swap_remove(at));
            continue;
        }
        let p = match &data {
            Some(p) => p,
            None => data.insert(
                t.profile_data(paper)
                    .map_err(store_failed)?
                    .ok_or_else(none)?,
            ),
        };
        let near = search(packs, &pack.id, p).map_err(store_failed)?;
        searched += 1;
        found.push(Found {
            pack,
            content,
            near,
        });
    }
    let all = found.iter().flat_map(|f| f.near.clone()).collect();
    // A pack that is gone goes from what is kept, too. A profile made meanwhile is another one.
    let same = data
        .as_ref()
        .is_none_or(|p| (p.version, p.made_ms) == profile);
    if (searched > 0 || !kept.packs.is_empty()) && same {
        let now = Kept {
            version: NEAR_VERSION,
            profile,
            packs: found,
        };
        // What cannot be written is found again the next time; it is right all the same.
        if let Ok(text) = serde_json::to_string(&now) {
            let _ = t.put_memo(NEAR, &key, &text);
        }
    }
    Ok((all, searched))
}

impl Connections {
    /// Pack pages near a paper's method and abstract paragraphs, by meaning (design §16.5).
    pub(crate) async fn pack_near(
        &self,
        cx: &Cx,
        q: &PackNearQuery,
    ) -> Result<Vec<PackNear>, CommandError> {
        let limit = q.limit.unwrap_or(5).clamp(1, 50);
        let t = self.tables(cx).await?;
        // One at a time: who asks for what is being looked for gets that.
        let _one = self.nearing.lock().await;
        let (packs, paper) = (std::sync::Arc::clone(&self.packs), q.paper);
        let (mut v, searched) = heavy(move || near(t.as_ref(), packs.as_ref(), paper)).await?;
        self.packs_searched.fetch_add(searched, Ordering::Relaxed);
        best_first(&mut v);
        v.truncate(limit);
        Ok(v)
    }

    /// How many packs were searched, not read from what is kept (for tests).
    #[doc(hidden)]
    #[must_use]
    pub fn packs_searched(&self) -> usize {
        self.packs_searched.load(Ordering::Relaxed)
    }
}
