//! Workspace engine facade: the `workspace.*` commands, composed with the blob store, database,
//! event log and OS ports.
//!
//! One library or project is open at a time. Its folder (ADR-010):
//! `electropaper-project.toml`, `blobs/`, `workspace.sqlite`, `events/`.
#![deny(missing_docs)]

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

use ep_blob::BlobStore;
use ep_bus::{Bus, CommandError, Cx, Permission, RegisterError, Spec, Stability};
use ep_events::{Event, EventLog};
use ep_os::AppDirs;
use ep_store::rusqlite::{self, OptionalExtension, params};
use ep_store::{Migration, Store};
use ep_types::{BlobRef, CollectionId, Hash, MediaType, PaperId, ProjectId};
use ep_workspace_contract::{
    Added, Classification, CreateProject, FileKind, FilePath, GetPaper, OpenProject, Paper,
    PaperIds, ProjectInfo, ProjectKind, SetPaperFile, SetPaperMetadata, commands as cmd, errors,
    events,
};
use ep_workspace_core::{
    BLOBS_DIR, DATABASE, EVENTS_DIR, MANIFEST, Manifest, classify, clean_name,
};
use parking_lot::RwLock;

mod airgap;
mod attachments;
mod digests;
mod folders;
mod holders;
mod library;
mod notes;
mod projects;
mod provenance;
mod zotero;
use serde_json::json;

/// An open library or project.
#[derive(Debug)]
pub struct Opened {
    root: PathBuf,
    manifest: Manifest,
    /// Managed copies of papers.
    pub blobs: BlobStore,
    db: Store,
    /// The project's event log (provenance and domain events). None when the library was opened
    /// to be read only.
    pub events: Option<Arc<EventLog>>,
    /// Keeps others from deleting removed papers while this is open.
    #[allow(dead_code)] // held only to be let go of when this is dropped
    held: Option<holders::Held>,
    /// Old keys may still be in the event log.
    keys_in_log: bool,
}

impl Opened {
    /// Titles and authors saved before broken signs were repaired on the way in. What a person typed
    /// stays as it is.
    fn repair_details(&self) -> Result<(), CommandError> {
        self.db
            .write(|t| {
                let kept: Vec<(String, Option<String>, Option<String>)> = t
                    .prepare(
                        "SELECT id, title, authors FROM paper WHERE coalesce(metadata_source, '') <> 'user'",
                    )?
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                    .collect::<Result<_, _>>()?;
                for (id, title, authors) in kept {
                    if let Some(title) = title {
                        let right = ep_text::repaired(&title);
                        if right != title {
                            t.execute("UPDATE paper SET title = ?2 WHERE id = ?1", [&id, &right])?;
                        }
                    }
                    let names: Vec<String> = authors
                        .and_then(|a| serde_json::from_str(&a).ok())
                        .unwrap_or_default();
                    let right: Vec<String> = names.iter().map(|n| ep_text::repaired(n)).collect();
                    if right != names
                        && let Ok(right) = serde_json::to_string(&right)
                    {
                        t.execute("UPDATE paper SET authors = ?2 WHERE id = ?1", [&id, &right])?;
                    }
                }
                Ok(())
            })
            .map_err(sql_err)
    }

    /// Delete papers that were removed, their rows (the other tables follow by cascade) and the
    /// files of their managed copies (every version) that no remaining paper uses.
    fn purge_removed(&self) -> Result<usize, CommandError> {
        let (gone, keep): (Vec<String>, std::collections::HashSet<String>) = self
            .db
            .write(|t| {
                let mut gone = Vec::new();
                {
                    let mut s = t.prepare(
                        "SELECT hash FROM paper WHERE removed_ms IS NOT NULL
                         UNION SELECT v.hash FROM paper_version v JOIN paper p ON p.id = v.paper WHERE p.removed_ms IS NOT NULL
                         UNION SELECT a.hash FROM attachment a JOIN paper p ON p.id = a.paper WHERE p.removed_ms IS NOT NULL",
                    )?;
                    for h in s.query_map([], |r| r.get::<_, String>(0))? {
                        gone.push(h?);
                    }
                }
                // The attachment rows do not follow by cascade. Those of a removed paper go with
                // it; one of a paper that stays keeps its file, which is no longer a paper.
                t.execute(
                    "DELETE FROM attachment WHERE paper IN (SELECT id FROM paper WHERE removed_ms IS NOT NULL)",
                    [],
                )?;
                t.execute(
                    "UPDATE attachment SET as_paper = NULL WHERE as_paper IN (SELECT id FROM paper WHERE removed_ms IS NOT NULL)",
                    [],
                )?;
                t.execute("DELETE FROM paper WHERE removed_ms IS NOT NULL", [])?;
                let mut keep = std::collections::HashSet::new();
                {
                    let mut s = t.prepare(
                        "SELECT hash FROM paper UNION SELECT hash FROM paper_version UNION SELECT hash FROM attachment",
                    )?;
                    for h in s.query_map([], |r| r.get::<_, String>(0))? {
                        keep.insert(h?);
                    }
                }
                Ok((gone, keep))
            })
            .map_err(sql_err)?;
        // What other engines kept with them goes too.
        let known: std::collections::HashSet<String> = self
            .db
            .read(|c| {
                c.prepare("SELECT id FROM paper")?
                    .query_map([], |r| r.get(0))?
                    .collect()
            })
            .map_err(sql_err)?;
        for e in digests::Kept::ALL
            .into_iter()
            .filter_map(|k| std::fs::read_dir(self.root.join(k.folder())).ok())
            .flatten()
            .flatten()
        {
            let path = e.path();
            let gone = path
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|id| !known.contains(id));
            if gone {
                let _ = std::fs::remove_file(path);
            }
        }
        let mut n = 0;
        for h in gone.iter().filter(|h| !keep.contains(*h)) {
            if let Ok(hash) = h.parse() {
                let path = self.blobs.path_of(&hash);
                if std::fs::remove_file(&path).is_ok() {
                    n += 1;
                }
            }
        }
        Ok(n)
    }
}

/// The Workspace engine.
pub struct Workspace {
    dirs: Arc<dyn AppDirs>,
    open: RwLock<Option<Arc<Opened>>>,
    bus: RwLock<Weak<Bus>>,
    /// Where Zotero's local API answers (its own port unless a test says otherwise).
    zotero_port: RwLock<u16>,
    /// Libraries are opened to be read: see [`Workspace::read_only`].
    read_only: AtomicBool,
}

impl std::fmt::Debug for Workspace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Workspace")
            .field("open", &self.open.read().as_ref().map(|o| o.root.clone()))
            .finish_non_exhaustive()
    }
}

fn io_err(e: impl std::fmt::Display) -> CommandError {
    CommandError::failed(errors::IO, e)
}

fn sql_err(e: rusqlite::Error) -> CommandError {
    io_err(e)
}

fn migrations() -> Vec<Migration> {
    ep_workspace_core::MIGRATIONS
        .iter()
        .map(|&(version, name, sql)| Migration { version, name, sql })
        .collect()
}

/// Columns of a paper row: the table plus its tags (joined with the unit separator U+001F).
const PAPER_SELECT: &str = "SELECT p.*, (SELECT group_concat(t.tag, char(31)) FROM paper_tag t WHERE t.paper = p.id) AS tags FROM paper p";

fn row_to_paper(r: &rusqlite::Row<'_>) -> rusqlite::Result<Paper> {
    let id: String = r.get("id")?;
    let hash: String = r.get("hash")?;
    let authors: String = r.get("authors")?;
    let bad = |i: usize, e: String| {
        rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, e.into())
    };
    Ok(Paper {
        id: id
            .parse()
            .map_err(|e: ep_types::IdParseError| bad(0, e.to_string()))?,
        file: BlobRef {
            hash: hash
                .parse()
                .map_err(|e: ep_types::HashParseError| bad(1, e.to_string()))?,
            size: u64::try_from(r.get::<_, i64>("size")?).unwrap_or(0),
            media_type: MediaType(r.get("media_type")?),
        },
        original_name: r.get("original_name")?,
        original_path: r.get("original_path")?,
        source_url: r.get("source_url")?,
        title: r.get("title")?,
        authors: serde_json::from_str(&authors).unwrap_or_default(),
        doi: r.get("doi")?,
        year: r
            .get::<_, Option<i64>>("year")?
            .and_then(|y| u32::try_from(y).ok()),
        venue: r.get("venue")?,
        pages: r
            .get::<_, Option<i64>>("pages")?
            .and_then(|p| u32::try_from(p).ok()),
        metadata_source: r.get("metadata_source")?,
        looked_up_ms: r.get("looked_up_ms")?,
        tags: r
            .get::<_, Option<String>>("tags")?
            .map(|t| t.split('\u{1f}').map(str::to_string).collect())
            .unwrap_or_default(),
        external: r
            .get::<_, Option<String>>("external")?
            .and_then(|e| serde_json::from_str(&e).ok())
            .unwrap_or_default(),
        air_gapped: r.get::<_, Option<bool>>("air_gapped")?.unwrap_or(false),
        added_ms: r.get("added_ms")?,
        opened_ms: r.get("opened_ms")?,
    })
}

impl Opened {
    fn info(&self) -> Result<ProjectInfo, CommandError> {
        let papers: i64 = self
            .db
            .read(|c| {
                c.query_row(
                    "SELECT count(*) FROM paper WHERE removed_ms IS NULL",
                    [],
                    |r| r.get(0),
                )
            })
            .map_err(sql_err)?;
        Ok(ProjectInfo {
            id: self.manifest.id,
            name: self.manifest.name.clone(),
            kind: self.manifest.kind,
            folder: self.root.display().to_string(),
            format: self.manifest.format,
            created_ms: self.manifest.created_ms,
            papers: u64::try_from(papers).unwrap_or(0),
            keys_in_log: self.keys_in_log,
        })
    }

    fn paper(&self, id: PaperId) -> Result<Option<Paper>, CommandError> {
        self.db
            .read(|c| {
                c.query_row(
                    &format!("{PAPER_SELECT} WHERE p.id = ?1"),
                    [id.to_string()],
                    row_to_paper,
                )
                .optional()
            })
            .map_err(sql_err)
    }

    fn paper_by_hash(&self, hash: &Hash) -> Result<Option<Paper>, CommandError> {
        self.db
            .read(|c| {
                c.query_row(
                    &format!("{PAPER_SELECT} WHERE p.hash = ?1"),
                    [hash.to_hex()],
                    row_to_paper,
                )
                .optional()
            })
            .map_err(sql_err)
    }

    fn record(&self, cx: &Cx, kind: &str, data: serde_json::Value) {
        let Some(log) = &self.events else {
            return;
        };
        let e = Event {
            at_ms: cx.clock.now_ms(),
            actor: cx.actor.clone(),
            kind: kind.into(),
            data,
        };
        if let Err(err) = log.append(e) {
            tracing::error!(%err, kind, "workspace event could not be written");
        }
    }
}

fn open_folder(root: &Path, read_only: bool) -> Result<Opened, CommandError> {
    let text = fs::read_to_string(root.join(MANIFEST)).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            CommandError::failed(
                errors::NOT_FOUND,
                format!("{} is not a QuodPaper library or project", root.display()),
            )
        } else {
            io_err(e)
        }
    })?;
    let manifest =
        Manifest::parse(&text).map_err(|e| CommandError::failed(errors::BAD_FORMAT, e))?;
    let blobs = BlobStore::open(root.join(BLOBS_DIR)).map_err(io_err)?;
    let db = Store::open(root.join(DATABASE), &migrations()).map_err(|e| match e {
        ep_store::StoreError::TooNew { .. } => CommandError::failed(errors::BAD_FORMAT, e),
        other => io_err(other),
    })?;
    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
    )
    .unwrap_or(i64::MAX);
    // Before the log is used: keys that older versions wrote into it are taken out.
    let held = if read_only {
        None
    } else {
        clean_log(root, now)
    };
    let keys_in_log =
        !read_only && ep_events::may_hold_secrets(&root.join(EVENTS_DIR)).unwrap_or(true);
    // Opening a log repairs its end, so a reader leaves it alone: another program may be writing.
    let events = if read_only {
        None
    } else {
        let (events, aside) =
            EventLog::open_or_restart(root.join(EVENTS_DIR), now).map_err(io_err)?;
        if let Some(aside) = aside {
            tracing::error!(kept = %aside.display(), "the event log was damaged; a new one was begun");
        }
        Some(Arc::new(events))
    };
    Ok(Opened {
        root: root.to_path_buf(),
        manifest,
        blobs,
        db,
        events,
        held,
        keys_in_log,
    })
}

/// Commands whose input held a key, and its field. Until 0.3.0 it went into the log as it was.
const KEYS: &[(&str, &str)] = &[
    ("inference.add_server", "key"),
    ("inference.change_server", "key"),
];

/// Take old keys out of the log, once and only when no program has the library open. When it cannot
/// be done the library opens as usual, and the next start tries again.
fn clean_log(root: &Path, now: i64) -> Option<holders::Held> {
    if holders::held_here(root) {
        return None;
    }
    holders::hold(root, |sure| {
        if !sure {
            return;
        }
        match ep_events::clean(&root.join(EVENTS_DIR), KEYS, now) {
            Ok(0) => {}
            Ok(n) => tracing::info!(keys = n, "old keys were taken out of the event log"),
            Err(e) => tracing::error!(%e, "old keys could not be taken out of the event log"),
        }
    })
}

fn create_folder(root: &Path, manifest: &Manifest) -> Result<(), CommandError> {
    if root.join(MANIFEST).exists() {
        return Err(CommandError::failed(
            errors::FOLDER_IN_USE,
            format!("{} is already a library or project", root.display()),
        ));
    }
    if root.exists() && fs::read_dir(root).map_err(io_err)?.next().is_some() {
        return Err(CommandError::failed(
            errors::FOLDER_IN_USE,
            format!("{} is not empty", root.display()),
        ));
    }
    fs::create_dir_all(root).map_err(io_err)?;
    // Manifest last-but-atomic: written to a temporary name, then renamed.
    let tmp = root.join(format!("{MANIFEST}.tmp"));
    fs::write(&tmp, manifest.to_toml()).map_err(io_err)?;
    fs::rename(&tmp, root.join(MANIFEST)).map_err(io_err)
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, CommandError> + Send + 'static,
) -> Result<T, CommandError> {
    tokio::task::spawn_blocking(f).await.map_err(io_err)?
}

// Handlers are `async` because the bus calls them as futures; quick ones (single SQLite reads)
// do not need to await anything.
#[allow(clippy::unused_async, clippy::unused_async_trait_impl)]
impl Workspace {
    /// A workspace with nothing open.
    #[must_use]
    pub fn new(dirs: Arc<dyn AppDirs>) -> Arc<Self> {
        Arc::new(Self {
            dirs,
            open: RwLock::new(None),
            bus: RwLock::new(Weak::new()),
            zotero_port: RwLock::new(ep_workspace_zotero::PORT),
            read_only: AtomicBool::new(false),
        })
    }

    /// Open libraries only to read them, from now on: removed papers are not deleted and nothing
    /// is written to the library's event log. For a host that only reads (the MCP server), so that
    /// it never disturbs a program that has the same library open.
    pub fn read_only(&self) {
        self.read_only.store(true, Ordering::Relaxed);
    }

    /// Ask Zotero's local API on another port (tests serve recorded answers there).
    pub fn use_zotero_port(&self, port: u16) {
        *self.zotero_port.write() = port;
    }

    /// The open library or project, if any.
    #[must_use]
    pub fn opened(&self) -> Option<Arc<Opened>> {
        self.open.read().clone()
    }

    /// Path of a stored file in the open project (for the `ep://blob` protocol and the
    /// Document engine). `None` if nothing is open or the blob is absent.
    #[must_use]
    pub fn blob_path(&self, hash: &Hash) -> Option<PathBuf> {
        let o = self.opened()?;
        let p = o.blobs.path_of(hash);
        p.exists().then_some(p)
    }

    /// Id and folder of the open library or project (other engines keep their own files there,
    /// ADR-010 amendment 1).
    #[must_use]
    pub fn project_folder(&self) -> Option<(ProjectId, PathBuf)> {
        let o = self.opened()?;
        Some((o.manifest.id, o.root.clone()))
    }

    /// Store new content in the open project's blob store (for example a PDF saved with
    /// annotations; `workspace.set_paper_file` then points a paper at it).
    ///
    /// # Errors
    /// Nothing is open, or writing fails.
    pub fn store_blob(&self, bytes: &[u8], media_type: MediaType) -> std::io::Result<BlobRef> {
        let o = self
            .opened()
            .ok_or_else(|| std::io::Error::other("no library or project is open"))?;
        o.blobs
            .put(bytes, media_type)
            .map_err(std::io::Error::other)
    }

    fn require(&self) -> Result<Arc<Opened>, CommandError> {
        self.opened().ok_or_else(|| {
            CommandError::failed(errors::NO_PROJECT, "no library or project is open")
        })
    }

    fn activate(&self, cx: &Cx, mut opened: Opened) -> Result<ProjectInfo, CommandError> {
        // Papers removed in an earlier session are deleted for good now, with their managed
        // copies (design language 17.10: undo lasts until the library is next opened). Not while
        // another program has the library open: it may still be offering the undo.
        if !self.read_only.load(Ordering::Relaxed) {
            opened.held = holders::hold(&opened.root, |_| {
                if let Err(e) = opened.purge_removed() {
                    tracing::warn!(error = %e, "removed papers could not be deleted");
                }
                if let Err(e) = opened.repair_details() {
                    tracing::warn!(error = %e, "titles and authors could not be repaired");
                }
            });
        }
        let opened = Arc::new(opened);
        let info = opened.info()?;
        opened.record(
            cx,
            events::OPENED,
            json!({ "id": info.id, "format": info.format }),
        );
        let log = opened.events.clone();
        // Open before it is told: whoever hears of it asks at once.
        *self.open.write() = Some(opened);
        if let Some(bus) = self.bus.read().upgrade() {
            bus.set_provenance_log(log);
            bus.events().publish(
                events::OPENED,
                serde_json::to_value(&info).unwrap_or_default(),
                cx.clock.now_ms(),
            );
        }
        Ok(info)
    }

    fn publish(&self, cx: &Cx, kind: &str, paper: &Paper) {
        if let Some(bus) = self.bus.read().upgrade() {
            bus.events().publish(
                kind,
                serde_json::to_value(paper).unwrap_or_default(),
                cx.clock.now_ms(),
            );
        }
    }

    /// Folders changed, or what is in them.
    fn say_folders(&self, cx: &Cx, collections: &[CollectionId], papers: &[PaperId]) {
        if let Some(bus) = self.bus.read().upgrade() {
            bus.events().publish(
                events::FOLDERS_CHANGED,
                json!({ "collections": collections, "papers": papers }),
                cx.clock.now_ms(),
            );
        }
    }

    /// Register every `workspace.*` command on `bus`.
    ///
    /// # Errors
    /// A name is already registered.
    #[allow(clippy::too_many_lines)] // a table of command registrations
    pub fn register(self: &Arc<Self>, bus: &Arc<Bus>) -> Result<(), RegisterError> {
        *self.bus.write() = Arc::downgrade(bus);
        macro_rules! reg {
            ($name:expr, $summary:expr, $perm:expr, $method:ident) => {{
                let w = self.clone();
                let spec = Spec {
                    name: $name,
                    summary: $summary,
                    stability: Stability::Experimental,
                    permission: $perm,
                };
                bus.register(spec, move |cx, i| {
                    let w = w.clone();
                    async move { w.$method(cx, i).await }
                })?;
            }};
        }
        reg!(
            cmd::CREATE_PROJECT,
            "Create a library or project folder and open it",
            Permission::create(),
            create_project
        );
        reg!(
            cmd::OPEN_PROJECT,
            "Open a library or project folder",
            Permission::read(),
            open_project
        );
        reg!(
            cmd::OPEN_DEFAULT_LIBRARY,
            "Open the default library, creating it on first run",
            Permission::create(),
            open_default_library
        );
        reg!(
            cmd::CURRENT,
            "The open library or project, if any",
            Permission::read(),
            current
        );
        reg!(
            cmd::CLASSIFY,
            "Tell what kind of file this is (by content)",
            Permission::read(),
            classify_file
        );
        reg!(
            cmd::ADD_FILE,
            "Add a PDF as a managed copy (the original is never changed)",
            Permission::create(),
            add_file
        );
        reg!(cmd::GET_PAPER, "One paper", Permission::read(), get_paper);
        reg!(
            cmd::SET_AIR_GAP,
            "Keep a paper or a folder offline (its text stays on this computer), or stop",
            Permission::create(),
            set_air_gap
        );
        reg!(
            cmd::AIR_GAP,
            "Whether any of some papers is kept offline, itself or by a folder",
            Permission::read(),
            air_gap
        );
        reg!(
            cmd::ATTACH,
            "Attach a supplementary file (PDF, CSV, TSV) to a paper",
            Permission::create(),
            attach
        );
        reg!(
            cmd::ATTACHMENTS,
            "The files attached to a paper, or to every paper",
            Permission::read(),
            attachments
        );
        reg!(
            cmd::DETACH,
            "Take an attached file off a paper",
            Permission::create(),
            detach
        );
        reg!(
            cmd::ZOTERO_STATUS,
            "Whether Zotero can be read: its local API, Better BibTeX, its data folder",
            Permission::read(),
            zotero_status
        );
        reg!(
            cmd::ZOTERO_LIBRARY,
            "Zotero's collections and items, read from the running Zotero or a copy of its database",
            Permission::read(),
            zotero_library
        );
        reg!(
            cmd::ZOTERO_IMPORT,
            "Bring Zotero items with PDFs into the library (copies; Zotero is never written)",
            Permission::create(),
            zotero_import
        );
        reg!(
            cmd::ADD_TO_PROJECT,
            "Copy papers, with their details and tags, into another project or library folder",
            Permission::create(),
            add_to_project
        );
        reg!(
            cmd::LIST_PAPERS,
            "Papers: filter by collection, tag or words; sort by added, opened or title",
            Permission::read(),
            list_papers
        );
        reg!(
            cmd::REMOVE_PAPER,
            "Take a paper out of the library (undo with restore_paper until the library is next opened)",
            Permission::create(),
            remove_paper
        );
        reg!(
            cmd::RESTORE_PAPER,
            "Bring back a paper taken out of the library",
            Permission::create(),
            restore_paper
        );
        reg!(
            cmd::SET_PAPER_METADATA,
            "Record title, authors, DOI or page count for a paper",
            Permission::create(),
            set_paper_metadata
        );
        reg!(
            cmd::GET_NOTES,
            "The notebook of a paper",
            Permission::read(),
            get_notes
        );
        reg!(
            cmd::SAVE_NOTES,
            "Save the notebook of a paper (a new version; earlier ones stay in the history)",
            Permission::create(),
            save_notes
        );
        reg!(
            cmd::NOTES_HISTORY,
            "Earlier versions of a paper's notebook",
            Permission::read(),
            notes_history
        );
        reg!(
            cmd::NOTES_VERSION,
            "Read one earlier version of a paper's notebook",
            Permission::read(),
            notes_version
        );
        reg!(
            cmd::RESTORE_NOTES,
            "Bring back an earlier version of a paper's notebook",
            Permission::create(),
            restore_notes
        );
        reg!(
            cmd::SET_PAPER_FILE,
            "Point a paper at a new version of its managed copy (the previous one is kept)",
            Permission::create(),
            set_paper_file
        );
        reg!(
            cmd::CREATE_COLLECTION,
            "Make a collection",
            Permission::create(),
            create_collection
        );
        reg!(
            cmd::SAVE_DIGEST,
            "Keep the digest of a paper with it",
            Permission::create(),
            save_digest
        );
        reg!(
            cmd::GET_DIGESTS,
            "Digests kept with the papers",
            Permission::read(),
            get_digests
        );
        reg!(
            cmd::SAVE_FIGURES,
            "Keep what was seen in a paper's figures with it",
            Permission::create(),
            save_figures
        );
        reg!(
            cmd::GET_FIGURES,
            "What was seen in the figures of papers",
            Permission::read(),
            get_figures
        );
        reg!(
            cmd::SAVE_OUTLINE,
            "Keep a paper's AI outline with it",
            Permission::create(),
            save_outline
        );
        reg!(
            cmd::GET_OUTLINES,
            "The AI outlines kept with papers",
            Permission::read(),
            get_outlines
        );
        reg!(
            cmd::SAVE_MATRIX,
            "Keep a paper's cells of the matrix with it",
            Permission::create(),
            save_matrix
        );
        reg!(
            cmd::GET_MATRICES,
            "The cells of the matrix kept with papers",
            Permission::read(),
            get_matrices
        );
        reg!(
            cmd::SAVE_MEANINGS,
            "Keep the meanings a person gave to a paper's abbreviations with it",
            Permission::create(),
            save_meanings
        );
        reg!(
            cmd::GET_MEANINGS,
            "The meanings persons gave to the abbreviations of papers",
            Permission::read(),
            get_meanings
        );
        reg!(
            cmd::SAVE_REFERENCES,
            "Keep what is known of a paper's reference list with it",
            Permission::create(),
            save_references
        );
        reg!(
            cmd::GET_REFERENCES,
            "What is known of the reference lists of papers",
            Permission::read(),
            get_references
        );
        reg!(
            cmd::SAVE_CHAT,
            "Keep a chat with papers",
            Permission::create(),
            save_chat
        );
        reg!(
            cmd::GET_CHATS,
            "Chats with papers",
            Permission::read(),
            get_chats
        );
        reg!(
            cmd::REMOVE_CHAT,
            "Remove a chat",
            Permission::create(),
            remove_chat
        );
        reg!(
            cmd::ADD_PROVENANCE,
            "Keep one AI output or annotation change in the library",
            Permission::create(),
            add_provenance
        );
        reg!(
            cmd::PROVENANCE,
            "What AI said and what changed about the papers, newest first",
            Permission::read(),
            provenance
        );
        reg!(
            cmd::EDIT_PROVENANCE,
            "Keep the person's correction beside an entry",
            Permission::create(),
            edit_provenance
        );
        reg!(
            cmd::FORGET_PROVENANCE,
            "Delete entries of what AI said or what changed",
            Permission::destructive(),
            forget_provenance
        );
        reg!(
            cmd::MOVE_COLLECTION,
            "Move a folder into another one",
            Permission::create(),
            move_collection
        );
        reg!(
            cmd::APPLY_FOLDERS,
            "Put groups of papers into folders, all of it or nothing",
            Permission::create(),
            apply_folders
        );
        reg!(
            cmd::UNDO_FOLDERS,
            "Take apply_folders back",
            Permission::create(),
            undo_folders
        );
        reg!(
            cmd::REMOVE_PAPERS,
            "Take several papers out of the library (undo with restore_papers)",
            Permission::create(),
            remove_papers
        );
        reg!(
            cmd::RESTORE_PAPERS,
            "Bring back several papers",
            Permission::create(),
            restore_papers
        );
        reg!(
            cmd::RENAME_COLLECTION,
            "Rename a collection",
            Permission::create(),
            rename_collection
        );
        reg!(
            cmd::DELETE_COLLECTION,
            "Delete a collection (its papers stay in the library)",
            Permission::destructive(),
            delete_collection
        );
        reg!(
            cmd::LIST_COLLECTIONS,
            "Collections, by name",
            Permission::read(),
            list_collections
        );
        reg!(
            cmd::ADD_TO_COLLECTION,
            "Put papers in a collection",
            Permission::create(),
            add_to_collection
        );
        reg!(
            cmd::REMOVE_FROM_COLLECTION,
            "Take papers out of a collection (they stay in the library)",
            Permission::create(),
            remove_from_collection
        );
        reg!(
            cmd::SET_TAGS,
            "Replace a paper's tags",
            Permission::create(),
            set_tags
        );
        reg!(
            cmd::LIST_TAGS,
            "Every tag in use, with counts",
            Permission::read(),
            list_tags
        );
        reg!(
            cmd::GET_READING_STATE,
            "Where the reader was in a paper, its zoom, layout and bookmarks",
            Permission::read(),
            get_reading_state
        );
        reg!(
            cmd::SAVE_READING_STATE,
            "Remember where the reader is in a paper",
            Permission::create(),
            save_reading_state
        );
        reg!(
            cmd::ADD_BOOKMARK,
            "Add a named place in a paper",
            Permission::create(),
            add_bookmark
        );
        reg!(
            cmd::REMOVE_BOOKMARK,
            "Remove a named place",
            Permission::create(),
            remove_bookmark
        );
        reg!(
            cmd::RECORD_READING,
            "Count active reading time on a visible page",
            Permission::create(),
            record_reading
        );
        reg!(
            cmd::READING_STATS,
            "Reading time and pages read for a paper",
            Permission::read(),
            reading_stats
        );
        Ok(())
    }

    async fn create_project(
        self: Arc<Self>,
        cx: Cx,
        i: CreateProject,
    ) -> Result<ProjectInfo, CommandError> {
        let name = clean_name(&i.name).ok_or_else(|| CommandError::InvalidInput {
            message: "name is empty or too long".into(),
        })?;
        let manifest = Manifest::new(
            ProjectId::from_uuid(cx.ids.next()),
            i.kind,
            &name,
            cx.clock.now_ms(),
        );
        let root = PathBuf::from(&i.folder);
        let read_only = self.read_only.load(Ordering::Relaxed);
        let opened = blocking(move || {
            create_folder(&root, &manifest)?;
            open_folder(&root, read_only)
        })
        .await?;
        self.activate(&cx, opened)
    }

    async fn open_project(
        self: Arc<Self>,
        cx: Cx,
        i: OpenProject,
    ) -> Result<ProjectInfo, CommandError> {
        let root = PathBuf::from(&i.folder);
        let read_only = self.read_only.load(Ordering::Relaxed);
        let opened = blocking(move || open_folder(&root, read_only)).await?;
        self.activate(&cx, opened)
    }

    async fn open_default_library(
        self: Arc<Self>,
        cx: Cx,
        (): (),
    ) -> Result<ProjectInfo, CommandError> {
        let root = self.dirs.data().join("Library");
        let manifest = Manifest::new(
            ProjectId::from_uuid(cx.ids.next()),
            ProjectKind::Library,
            "My Library",
            cx.clock.now_ms(),
        );
        let read_only = self.read_only.load(Ordering::Relaxed);
        let opened = blocking(move || {
            if !root.join(MANIFEST).exists() {
                create_folder(&root, &manifest)?;
            }
            open_folder(&root, read_only)
        })
        .await?;
        self.activate(&cx, opened)
    }

    async fn current(
        self: Arc<Self>,
        _cx: Cx,
        (): (),
    ) -> Result<Option<ProjectInfo>, CommandError> {
        self.opened().map(|o| o.info()).transpose()
    }

    async fn classify_file(
        self: Arc<Self>,
        _cx: Cx,
        i: FilePath,
    ) -> Result<Classification, CommandError> {
        blocking(move || {
            let (head, size) = read_head(Path::new(&i.path))?;
            Ok(Classification {
                kind: classify(&head),
                size,
            })
        })
        .await
    }

    async fn add_file(self: Arc<Self>, cx: Cx, i: FilePath) -> Result<Added, CommandError> {
        let o = self.require()?;
        let id = PaperId::from_uuid(cx.ids.next());
        let now = cx.clock.now_ms();
        let o2 = o.clone();
        let source_url = i.source_url.clone().filter(|u| ep_os::is_safe_url(u));
        let (added, came_back) =
            blocking(move || store_file(&o2, &PathBuf::from(&i.path), id, now, source_url)).await?;
        if came_back {
            self.came_back(&o, &cx, std::slice::from_ref(&added.paper));
        }
        if !added.already_present {
            o.record(&cx, events::PAPER_ADDED, json!({ "paper": added.paper.id, "hash": added.paper.file.hash, "size": added.paper.file.size }));
            self.publish(&cx, events::PAPER_ADDED, &added.paper);
        }
        Ok(added)
    }

    async fn get_paper(self: Arc<Self>, _cx: Cx, i: GetPaper) -> Result<Paper, CommandError> {
        self.require()?
            .paper(i.id)?
            .ok_or_else(|| CommandError::failed(errors::NOT_FOUND, format!("paper {}", i.id)))
    }

    async fn remove_paper(self: Arc<Self>, cx: Cx, i: GetPaper) -> Result<(), CommandError> {
        let id = i.id;
        match self.remove_papers(cx, PaperIds { ids: vec![id] }).await {
            Err(CommandError::Failed { kind, .. }) if kind == errors::NOT_FOUND => Err(
                CommandError::failed(errors::NOT_FOUND, format!("paper {id}")),
            ),
            other => other,
        }
    }

    async fn restore_paper(self: Arc<Self>, cx: Cx, i: GetPaper) -> Result<Paper, CommandError> {
        let o = self.require()?;
        self.clone()
            .restore_papers(cx, PaperIds { ids: vec![i.id] })
            .await?;
        o.paper(i.id)?
            .ok_or_else(|| CommandError::failed(errors::NOT_FOUND, format!("paper {}", i.id)))
    }

    /// Removed papers are in the library again: said and recorded, however they came back.
    fn came_back(&self, o: &Opened, cx: &Cx, papers: &[Paper]) {
        if papers.is_empty() {
            return;
        }
        let ids: Vec<PaperId> = papers.iter().map(|p| p.id).collect();
        o.record(cx, "workspace.papers_restored", json!({ "papers": ids }));
        for p in papers {
            self.publish(cx, events::PAPER_ADDED, p);
        }
        // They are in the folders they were in.
        self.say_folders(cx, &[], &ids);
    }

    async fn set_paper_metadata(
        self: Arc<Self>,
        cx: Cx,
        i: SetPaperMetadata,
    ) -> Result<Paper, CommandError> {
        let o = self.require()?;
        // What a person types is meant so.
        let typed = i.source == "user";
        let right = |s: &str| {
            if typed {
                s.to_string()
            } else {
                ep_text::repaired(s)
            }
        };
        let authors = i.authors.as_ref().map(|a| {
            let names: Vec<String> = a.iter().map(|n| right(n)).collect();
            serde_json::to_string(&names).unwrap_or_else(|_| "[]".into())
        });
        let title = i.title.as_deref().map(right);
        let source = Some(&i.source).filter(|s| !s.is_empty());
        let doi = i.doi.as_ref().map(|d| d.trim().to_lowercase());
        let venue = i.venue.as_deref().map(right);
        let venue = venue.filter(|v| !v.trim().is_empty());
        let looked_up = i.looked_up.then(|| cx.clock.now_ms());
        let changed = o
            .db
            .write(|t| {
                t.execute(
                    // `given.kept`: what is there was typed, or came from Zotero; a source fills
                    // in what is missing.
                    "WITH given AS (SELECT ?9 IS NOT NULL AND coalesce(metadata_source, '') IN ('user', 'zotero') AS kept FROM paper WHERE id = ?1)
                     UPDATE paper SET
                        title = CASE WHEN given.kept AND title IS NOT NULL THEN title ELSE nullif(coalesce(?2, title), '') END,
                        authors = CASE WHEN given.kept AND authors <> '[]' THEN authors ELSE coalesce(?3, authors) END,
                        doi = CASE WHEN given.kept AND doi IS NOT NULL THEN doi ELSE coalesce(?4, doi) END,
                        pages = coalesce(?5, pages),
                        year = CASE WHEN given.kept AND year IS NOT NULL THEN year ELSE coalesce(?7, year) END,
                        venue = CASE WHEN given.kept AND venue IS NOT NULL THEN venue ELSE coalesce(?8, venue) END,
                        metadata_source = CASE WHEN given.kept THEN metadata_source ELSE ?6 END,
                        looked_up_ms = CASE WHEN ?9 IS NOT NULL THEN ?9 WHEN ?4 IS NOT NULL AND ?4 IS NOT doi THEN NULL ELSE looked_up_ms END
                     FROM given WHERE id = ?1",
                    params![i.id.to_string(), title, authors, doi, i.pages, source, i.year, venue, looked_up],
                )
            })
            .map_err(sql_err)?;
        let missing = || CommandError::failed(errors::NOT_FOUND, format!("paper {}", i.id));
        if changed == 0 {
            return Err(missing());
        }
        let paper = o.paper(i.id)?.ok_or_else(missing)?;
        o.record(
            &cx,
            events::PAPER_CHANGED,
            json!({ "paper": i.id, "source": i.source }),
        );
        self.publish(&cx, events::PAPER_CHANGED, &paper);
        Ok(paper)
    }
}

// Bus handlers are async even when their work is synchronous.
#[allow(clippy::unused_async, clippy::unused_async_trait_impl)]
impl Workspace {
    async fn set_paper_file(
        self: Arc<Self>,
        cx: Cx,
        i: SetPaperFile,
    ) -> Result<Paper, CommandError> {
        let o = self.require()?;
        let path = o.blobs.path_of(&i.file.hash);
        let (head, size) = read_head(&path).map_err(|_| {
            CommandError::failed(
                errors::NOT_FOUND,
                format!("file {} is not stored", i.file.hash),
            )
        })?;
        if classify(&head) != FileKind::Pdf {
            return Err(CommandError::failed(
                errors::UNSUPPORTED_FILE,
                format!("file {} is not a PDF", i.file.hash),
            ));
        }
        let now = cx.clock.now_ms();
        let id = i.id.to_string();
        let hash = i.file.hash.to_string();
        let previous: Option<String> = o
            .db
            .write(|t| {
                let old: Option<(String, i64)> = t
                    .query_row("SELECT hash, size FROM paper WHERE id = ?1", [&id], |r| {
                        Ok((r.get(0)?, r.get(1)?))
                    })
                    .optional()?;
                let Some((old_hash, old_size)) = old else {
                    return Ok(None);
                };
                if old_hash != hash {
                    t.execute(
                        "INSERT OR REPLACE INTO paper_version (paper, hash, size, replaced_ms) VALUES (?1, ?2, ?3, ?4)",
                        params![id, old_hash, old_size, now],
                    )?;
                    t.execute(
                        "UPDATE paper SET hash = ?2, size = ?3 WHERE id = ?1",
                        params![id, hash, i64::try_from(size).unwrap_or(i64::MAX)],
                    )?;
                }
                Ok::<_, rusqlite::Error>(Some(old_hash))
            })
            .map_err(sql_err)?;
        let missing = || CommandError::failed(errors::NOT_FOUND, format!("paper {}", i.id));
        let previous = previous.ok_or_else(missing)?;
        let paper = o.paper(i.id)?.ok_or_else(missing)?;
        o.record(
            &cx,
            events::PAPER_CHANGED,
            json!({ "paper": i.id, "file": i.file.hash, "previous": previous }),
        );
        self.publish(&cx, events::PAPER_CHANGED, &paper);
        Ok(paper)
    }
}

/// First 1024 bytes and the size of a file.
fn read_head(path: &Path) -> Result<(Vec<u8>, u64), CommandError> {
    let mut f = fs::File::open(path)
        .map_err(|e| CommandError::failed(errors::NOT_FOUND, format!("{}: {e}", path.display())))?;
    let size = f.metadata().map_err(io_err)?.len();
    let mut head = Vec::with_capacity(1024);
    f.by_ref()
        .take(1024)
        .read_to_end(&mut head)
        .map_err(io_err)?;
    Ok((head, size))
}

/// Copy a PDF into the blob store and record it (or return the paper with the same bytes). The
/// flag says that this paper had been removed and is in the library again.
fn store_file(
    o: &Opened,
    path: &Path,
    id: PaperId,
    now: i64,
    source_url: Option<String>,
) -> Result<(Added, bool), CommandError> {
    let (head, _) = read_head(path)?;
    if classify(&head) != FileKind::Pdf {
        return Err(CommandError::failed(
            errors::UNSUPPORTED_FILE,
            format!("{} is not a PDF", path.display()),
        ));
    }
    let blob = o.blobs.put_file(path, MediaType::pdf()).map_err(io_err)?;
    if let Some(existing) = o.paper_by_hash(&blob.hash)? {
        let restored =
            o.db.write(|t| {
                t.execute(
                    "UPDATE paper SET removed_ms = NULL WHERE id = ?1 AND removed_ms IS NOT NULL",
                    params![existing.id.to_string()],
                )
            })
            .map_err(sql_err)?;
        return Ok((
            Added {
                paper: existing,
                already_present: true,
            },
            restored > 0,
        ));
    }
    // A download is named after its address; the temporary download path is not worth keeping.
    let from_url = source_url.as_deref().and_then(|u| {
        u.split(['?', '#'])
            .next()?
            .rsplit('/')
            .find(|s| !s.is_empty())
            .map(str::to_string)
    });
    let name = from_url.unwrap_or_else(|| {
        path.file_name().map_or_else(
            || "paper.pdf".to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    });
    let name = if name.to_lowercase().ends_with(".pdf") {
        name
    } else {
        format!("{name}.pdf")
    };
    let original = (source_url.is_none())
        .then(|| ep_os::paths::canonical(path).unwrap_or_else(|_| path.to_path_buf()));
    let paper = Paper {
        id,
        file: blob,
        original_name: name,
        original_path: original.map(|p| p.display().to_string()),
        source_url,
        title: None,
        authors: vec![],
        doi: None,
        year: None,
        venue: None,
        pages: None,
        metadata_source: None,
        looked_up_ms: None,
        tags: vec![],
        external: vec![],
        air_gapped: false,
        added_ms: now,
        opened_ms: None,
    };
    o.db.write(|t| {
        t.execute(
            "INSERT INTO paper (id, hash, size, media_type, original_name, original_path, source_url, added_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                paper.id.to_string(),
                paper.file.hash.to_hex(),
                i64::try_from(paper.file.size).unwrap_or(i64::MAX),
                paper.file.media_type.0,
                paper.original_name,
                paper.original_path,
                paper.source_url,
                paper.added_ms
            ],
        )?;
        // An attached PDF that was deleted as a paper is one again.
        t.execute(
            "UPDATE attachment SET as_paper = ?1 WHERE hash = ?2 AND kind = 'pdf' AND as_paper IS NULL AND paper <> ?1",
            params![paper.id.to_string(), paper.file.hash.to_hex()],
        )
    })
    .map_err(sql_err)?;
    Ok((
        Added {
            paper,
            already_present: false,
        },
        false,
    ))
}
