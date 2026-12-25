//! Zotero, read only (plan 2026-12-12 C2): whether it can be read, its library, and bringing its
//! items with PDFs into the library. Zotero itself is never written; PDFs are copied like any
//! added file.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ep_bus::{CommandError, Cx};
use ep_store::rusqlite::{self, OptionalExtension, params};
use ep_types::{CollectionId, PaperId};
use ep_workspace_contract::{
    ExternalId, ZoteroApi, ZoteroImport, ZoteroImported, ZoteroItem, ZoteroLibrary, ZoteroSource,
    ZoteroStatus, errors, events,
};
use ep_workspace_core::{clean_name, clean_tags};
use ep_workspace_zotero::{api::Api, sqlite};
use serde_json::json;

use super::{Opened, Workspace, blocking, sql_err, store_file};

fn unavailable(m: impl Into<String>) -> CommandError {
    CommandError::failed(errors::ZOTERO_UNAVAILABLE, m.into())
}

/// Zotero's data folder in the usual place (`~/Zotero`, or `EP_ZOTERO_DIR` for tests), when it
/// holds a database.
fn usual_data_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("EP_ZOTERO_DIR").map(PathBuf::from) {
        return d.join("zotero.sqlite").is_file().then_some(d);
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    let d = PathBuf::from(home).join("Zotero");
    d.join("zotero.sqlite").is_file().then_some(d)
}

/// The library folder of a Zotero collection: one of that name inside `parent`, made when missing.
fn folder(
    t: &rusqlite::Transaction<'_>,
    name: &str,
    parent: Option<CollectionId>,
    new_id: CollectionId,
    now: i64,
) -> rusqlite::Result<CollectionId> {
    let parent_s = parent.map(|p| p.to_string());
    let found: Option<String> = t
        .query_row(
            "SELECT id FROM collection WHERE coalesce(parent, '') = coalesce(?1, '') AND name = ?2 COLLATE NOCASE",
            params![parent_s, name],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = found.and_then(|s| s.parse().ok()) {
        return Ok(id);
    }
    t.execute(
        "INSERT INTO collection (id, name, parent, created_ms) VALUES (?1, ?2, ?3, ?4)",
        params![new_id.to_string(), name, parent_s, now],
    )?;
    Ok(new_id)
}

/// Bring one item's record up to date on its paper. True when something changed.
fn apply(
    t: &rusqlite::Transaction<'_>,
    paper: PaperId,
    item: &ZoteroItem,
    folders: &[CollectionId],
    now: i64,
) -> rusqlite::Result<bool> {
    let id = paper.to_string();
    let (source, title, authors, doi, external): (
        Option<String>,
        Option<String>,
        String,
        Option<String>,
        String,
    ) = t.query_row(
        "SELECT metadata_source, title, authors, doi, external FROM paper WHERE id = ?1",
        [&id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )?;
    let mut changed = false;
    // Metadata the person did not set comes from Zotero.
    if source.is_none() || source.as_deref() == Some("zotero") {
        let new_title = Some(item.title.clone()).filter(|t| !t.trim().is_empty());
        let new_authors = serde_json::to_string(&item.authors).unwrap_or_else(|_| "[]".into());
        if new_title != title || new_authors != authors || item.doi != doi {
            t.execute(
                "UPDATE paper SET title = coalesce(?2, title), authors = ?3, doi = coalesce(?4, doi), metadata_source = 'zotero' WHERE id = ?1",
                params![id, new_title, new_authors, item.doi],
            )?;
            changed = true;
        }
    }
    let mut ids: Vec<ExternalId> = serde_json::from_str(&external).unwrap_or_default();
    let mine = ExternalId {
        source: "zotero".into(),
        library: "user".into(),
        key: item.key.clone(),
        citekey: item.citekey.clone(),
    };
    match ids
        .iter_mut()
        .find(|e| e.source == "zotero" && e.library == "user" && e.key == item.key)
    {
        Some(e) if *e == mine => {}
        Some(e) => *e = mine,
        None => ids.push(mine),
    }
    let new_external = serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into());
    if new_external != external {
        t.execute(
            "UPDATE paper SET external = ?2 WHERE id = ?1",
            params![id, new_external],
        )?;
        changed = true;
    }
    for tag in clean_tags(&item.tags) {
        changed |= t.execute(
            "INSERT OR IGNORE INTO paper_tag (paper, tag) VALUES (?1, ?2)",
            params![id, tag],
        )? > 0;
    }
    for f in folders {
        changed |= t.execute(
            "INSERT OR IGNORE INTO collection_paper (collection, paper, added_ms) VALUES (?1, ?2, ?3)",
            params![f.to_string(), id, now],
        )? > 0;
    }
    Ok(changed)
}

/// The library folders of the chosen Zotero collections, parents before children.
fn make_folders(
    o: &Opened,
    cx: &Cx,
    lib: &ZoteroLibrary,
    chosen: &HashSet<String>,
) -> Result<HashMap<String, CollectionId>, CommandError> {
    let now = cx.clock.now_ms();
    let mut made: HashMap<String, CollectionId> = HashMap::new();
    let mut left: Vec<_> = lib
        .collections
        .iter()
        .filter(|c| chosen.contains(&c.key))
        .collect();
    while !left.is_empty() {
        let before = left.len();
        let mut later = vec![];
        for c in left {
            let parent_chosen = c.parent.as_ref().filter(|p| chosen.contains(*p));
            // A chosen parent's folder is made first; wait for it.
            if parent_chosen.is_some_and(|p| !made.contains_key(p)) {
                later.push(c);
                continue;
            }
            let parent = parent_chosen.and_then(|p| made.get(p).copied());
            let name = clean_name(&c.name).unwrap_or_else(|| "Zotero".into());
            let new_id = CollectionId::from_uuid(cx.ids.next());
            let id =
                o.db.write(|t| folder(t, &name, parent, new_id, now))
                    .map_err(sql_err)?;
            made.insert(c.key.clone(), id);
        }
        // A loop of parents (never in Zotero) is cut by making the rest top-level folders.
        if later.len() == before {
            for c in &later {
                let name = clean_name(&c.name).unwrap_or_else(|| "Zotero".into());
                let new_id = CollectionId::from_uuid(cx.ids.next());
                let id =
                    o.db.write(|t| folder(t, &name, None, new_id, now))
                        .map_err(sql_err)?;
                made.insert(c.key.clone(), id);
            }
            break;
        }
        left = later;
    }
    Ok(made)
}

impl Workspace {
    fn zotero_api(&self) -> Api {
        Api {
            port: *self.zotero_port.read(),
        }
    }

    async fn read_zotero(&self, data_dir: Option<String>) -> Result<ZoteroLibrary, CommandError> {
        match data_dir.filter(|d| !d.trim().is_empty()) {
            None => self.zotero_api().library().await.map_err(unavailable),
            Some(d) => {
                let scratch = self.dirs.cache().join("zotero");
                blocking(move || sqlite::library(Path::new(&d), &scratch).map_err(unavailable))
                    .await
            }
        }
    }

    pub(crate) async fn zotero_status(
        self: Arc<Self>,
        _cx: Cx,
        (): (),
    ) -> Result<ZoteroStatus, CommandError> {
        let api = self.zotero_api();
        let state = api.status().await;
        let better_bibtex = state != ZoteroApi::NotRunning && api.citekeys(&[]).await.is_some();
        Ok(ZoteroStatus {
            api: state,
            better_bibtex,
            data_dir: usual_data_dir().map(|d| d.display().to_string()),
        })
    }

    pub(crate) async fn zotero_library(
        self: Arc<Self>,
        _cx: Cx,
        i: ZoteroSource,
    ) -> Result<ZoteroLibrary, CommandError> {
        self.read_zotero(i.data_dir).await
    }

    pub(crate) async fn zotero_import(
        self: Arc<Self>,
        cx: Cx,
        i: ZoteroImport,
    ) -> Result<ZoteroImported, CommandError> {
        let o = self.require()?;
        let lib = self.read_zotero(i.data_dir).await?;
        let all = i.collections.is_empty();
        let chosen: HashSet<String> = if all {
            lib.collections.iter().map(|c| c.key.clone()).collect()
        } else {
            i.collections.into_iter().collect()
        };
        let folders = make_folders(&o, &cx, &lib, &chosen)?;
        let made: Vec<CollectionId> = folders.values().copied().collect();
        self.say_folders(&cx, &made, &[]);
        let mut out = ZoteroImported::default();
        for item in &lib.items {
            if !all && !item.collections.iter().any(|c| chosen.contains(c)) {
                continue;
            }
            let Some(pdf) = item.pdf.clone().filter(|p| Path::new(p).is_file()) else {
                out.without_pdf += 1;
                continue;
            };
            if cx.cancel.is_cancelled() {
                return Err(CommandError::Cancelled);
            }
            let id = PaperId::from_uuid(cx.ids.next());
            let now = cx.clock.now_ms();
            let o2 = o.clone();
            let Ok((added, came_back)) =
                blocking(move || store_file(&o2, &PathBuf::from(pdf), id, now, None)).await
            else {
                // Not a PDF after all, or unreadable: as if it had none.
                out.without_pdf += 1;
                continue;
            };
            let paper = added.paper.id;
            let in_folders: Vec<CollectionId> = item
                .collections
                .iter()
                .filter_map(|k| folders.get(k).copied())
                .collect();
            let changed =
                o.db.write(|t| apply(t, paper, item, &in_folders, now))
                    .map_err(sql_err)?;
            let Some(p) = o.paper(paper)? else { continue };
            if came_back {
                // It was out of the library, so to the person it is new there again.
                out.added += 1;
                self.came_back(&o, &cx, std::slice::from_ref(&p));
            } else if added.already_present {
                out.already += 1;
                if changed {
                    out.updated += 1;
                    o.record(
                        &cx,
                        events::PAPER_CHANGED,
                        json!({ "paper": paper, "source": "zotero" }),
                    );
                    self.publish(&cx, events::PAPER_CHANGED, &p);
                }
            } else {
                out.added += 1;
                o.record(&cx, events::PAPER_ADDED, json!({ "paper": paper, "hash": p.file.hash, "size": p.file.size, "from": "zotero" }));
                self.publish(&cx, events::PAPER_ADDED, &p);
            }
            if changed && !in_folders.is_empty() {
                self.say_folders(&cx, &in_folders, &[paper]);
            }
            out.papers.push(paper);
        }
        Ok(out)
    }
}
