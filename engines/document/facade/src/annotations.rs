//! Annotation commands (P1.M3.MOD.2–4, P1.M3.PDF.1–3; ADR-006).
//!
//! The Document engine keeps annotations in its own database, `document.sqlite`, inside the open
//! library or project folder (ADR-010, amendment 1). Every edit is stored with its inverse, so
//! undo and redo survive restarts. "Save into PDF" writes a new file (incremental update) into
//! the library's blob store; the host then points the paper at it (`workspace.set_paper_file`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use ep_bus::{CommandError, Cx};
use ep_document_contract::{
    Annotated, Annotation, AnnotationHistory, AnnotationSet, AnnotationsOf, ApplyAnnotations,
    GoToStep, HistoryStep, MarkStep, PaperFile, StepAction, StepMark, annotation_errors as aerr,
    annotation_events, errors,
};
use ep_document_core::annotations::{self as core, Change, EditError};
use ep_store::rusqlite::{self, OptionalExtension, params};
use ep_store::{Migration, Store};
use ep_types::{MediaType, PaperId};
use serde_json::json;

use crate::{Document, blocking};

/// File name of the engine's database inside the project folder.
pub const DATABASE: &str = "document.sqlite";

/// Steps followed up to the first opened state before a broken chain is given up.
const DEEPEST: usize = 1_000_000;

/// Characters of an annotation's words shown for a step.
const STEP_TEXT: usize = 160;

const MIGRATIONS: &[Migration] = &[Migration {
    version: 1,
    name: "annotations",
    sql: "
CREATE TABLE annotation (
    paper TEXT NOT NULL, id TEXT NOT NULL, page INTEGER NOT NULL,
    data TEXT NOT NULL, PRIMARY KEY (paper, id)) WITHOUT ROWID;
-- One row per change; an edit (step) is undone or redone as a whole.
CREATE TABLE annotation_edit (
    paper TEXT NOT NULL, step INTEGER NOT NULL, seq INTEGER NOT NULL, id TEXT NOT NULL,
    before TEXT, after TEXT, undone INTEGER NOT NULL DEFAULT 0, at_ms INTEGER NOT NULL,
    PRIMARY KEY (paper, step, seq)) WITHOUT ROWID;
-- Every id ever used for the paper: on save, file objects with these ids are ours to replace.
CREATE TABLE annotation_seen (paper TEXT NOT NULL, id TEXT NOT NULL,
    PRIMARY KEY (paper, id)) WITHOUT ROWID;
-- Files whose annotations are already in the model (imported, or written by a save).
CREATE TABLE annotation_file (paper TEXT NOT NULL, hash TEXT NOT NULL, at_ms INTEGER NOT NULL,
    PRIMARY KEY (paper, hash)) WITHOUT ROWID;
CREATE TABLE annotation_paper (paper TEXT PRIMARY KEY, unsaved INTEGER NOT NULL DEFAULT 0)
    WITHOUT ROWID;
",
}, Migration {
    version: 2,
    name: "annotation history as a tree",
    // Steps already made become one line; the head is the last step not undone, and the undone
    // ones stay after it, to be redone (design history-2026-12-14).
    sql: "
CREATE TABLE annotation_step (paper TEXT NOT NULL, step INTEGER NOT NULL, parent INTEGER NOT NULL,
    at_ms INTEGER NOT NULL, PRIMARY KEY (paper, step)) WITHOUT ROWID;
CREATE TABLE annotation_head (paper TEXT PRIMARY KEY, step INTEGER NOT NULL) WITHOUT ROWID;
-- The child a step was last left by (Undo), so that Redo goes back along the same branch.
CREATE TABLE annotation_left (paper TEXT NOT NULL, step INTEGER NOT NULL, child INTEGER NOT NULL,
    PRIMARY KEY (paper, step)) WITHOUT ROWID;
CREATE TABLE annotation_mark (paper TEXT NOT NULL, step INTEGER NOT NULL, name TEXT NOT NULL,
    at_ms INTEGER NOT NULL, PRIMARY KEY (paper, step)) WITHOUT ROWID;
INSERT INTO annotation_step (paper, step, parent, at_ms)
    SELECT e.paper, e.step,
        coalesce((SELECT max(p.step) FROM annotation_edit p WHERE p.paper = e.paper AND p.step < e.step), 0),
        min(e.at_ms)
    FROM annotation_edit e GROUP BY e.paper, e.step;
INSERT INTO annotation_head (paper, step)
    SELECT paper, coalesce(max(CASE WHEN undone = 0 THEN step END), 0) FROM annotation_edit GROUP BY paper;
",
}, Migration {
    version: 3,
    name: "corrections made with the language model",
    // One list per file and kind (`corrections.rs`).
    sql: "
CREATE TABLE correction (file TEXT NOT NULL, kind TEXT NOT NULL, data TEXT NOT NULL,
    PRIMARY KEY (file, kind)) WITHOUT ROWID;
",
}];

fn sql(e: rusqlite::Error) -> CommandError {
    CommandError::failed(errors::UNREADABLE, e)
}

/// A command error that SQLite errors convert into (for `Store::write` closures).
struct Fail(CommandError);

impl From<rusqlite::Error> for Fail {
    fn from(e: rusqlite::Error) -> Self {
        Self(sql(e))
    }
}

impl From<CommandError> for Fail {
    fn from(e: CommandError) -> Self {
        Self(e)
    }
}

fn edit_err(e: EditError) -> CommandError {
    match e {
        EditError::Invalid(m) => CommandError::failed(aerr::INVALID, m),
        EditError::Conflict(m) => CommandError::failed(aerr::CONFLICT, m),
    }
}

fn to_json(a: &Annotation) -> String {
    serde_json::to_string(a).unwrap_or_default()
}

fn from_json(s: &str) -> Option<Annotation> {
    serde_json::from_str(s).ok()
}

/// Open the database of a project folder.
///
/// # Errors
/// The file cannot be opened or was written by a newer app.
pub fn open_store(folder: &Path) -> Result<Store, CommandError> {
    Store::open(folder.join(DATABASE), MIGRATIONS)
        .map_err(|e| CommandError::failed(aerr::NO_PROJECT_OPEN, e))
}

fn load(c: &rusqlite::Connection, paper: &str) -> rusqlite::Result<BTreeMap<String, Annotation>> {
    let mut st = c.prepare_cached("SELECT data FROM annotation WHERE paper = ?1")?;
    let rows = st.query_map([paper], |r| r.get::<_, String>(0))?;
    let mut out = BTreeMap::new();
    for r in rows {
        if let Some(a) = from_json(&r?) {
            out.insert(a.id.clone(), a);
        }
    }
    Ok(out)
}

fn put(
    c: &rusqlite::Connection,
    paper: &str,
    id: &str,
    a: Option<&Annotation>,
) -> rusqlite::Result<()> {
    match a {
        Some(a) => {
            c.execute(
                "INSERT INTO annotation (paper, id, page, data) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (paper, id) DO UPDATE SET page = excluded.page, data = excluded.data",
                params![paper, id, a.page, to_json(a)],
            )?;
            c.execute(
                "INSERT OR IGNORE INTO annotation_seen (paper, id) VALUES (?1, ?2)",
                params![paper, id],
            )?;
        }
        None => {
            c.execute(
                "DELETE FROM annotation WHERE paper = ?1 AND id = ?2",
                params![paper, id],
            )?;
        }
    }
    Ok(())
}

fn set_unsaved(c: &rusqlite::Connection, paper: &str, unsaved: bool) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO annotation_paper (paper, unsaved) VALUES (?1, ?2)
         ON CONFLICT (paper) DO UPDATE SET unsaved = excluded.unsaved",
        params![paper, i64::from(unsaved)],
    )?;
    Ok(())
}

fn state(c: &rusqlite::Connection, paper: PaperId) -> rusqlite::Result<AnnotationSet> {
    let p = paper.to_string();
    let set = load(c, &p)?;
    let at = head(c, &p)?;
    let can_undo = at != 0;
    let can_redo = redo_child(c, &p, at)?.is_some();
    let unsaved: bool = c
        .query_row(
            "SELECT unsaved FROM annotation_paper WHERE paper = ?1",
            [&p],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(false);
    Ok(AnnotationSet {
        paper,
        annotations: core::ordered(&set),
        can_undo,
        can_redo,
        unsaved,
    })
}

fn changes_of(c: &rusqlite::Connection, paper: &str, step: i64) -> rusqlite::Result<Vec<Change>> {
    let mut st = c.prepare_cached(
        "SELECT id, before, after FROM annotation_edit WHERE paper = ?1 AND step = ?2 ORDER BY seq",
    )?;
    let rows = st.query_map(params![paper, step], |r| {
        Ok(Change {
            id: r.get(0)?,
            before: r
                .get::<_, Option<String>>(1)?
                .as_deref()
                .and_then(from_json),
            after: r
                .get::<_, Option<String>>(2)?
                .as_deref()
                .and_then(from_json),
        })
    })?;
    rows.collect()
}

/// The step the paper's annotations are at (0: as first opened).
fn head(c: &rusqlite::Connection, paper: &str) -> rusqlite::Result<u32> {
    Ok(c.query_row(
        "SELECT step FROM annotation_head WHERE paper = ?1",
        [paper],
        |r| r.get::<_, i64>(0),
    )
    .optional()?
    .map_or(0, |s| u32::try_from(s).unwrap_or(0)))
}

fn set_head(c: &rusqlite::Connection, paper: &str, step: u32) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO annotation_head (paper, step) VALUES (?1, ?2)
         ON CONFLICT (paper) DO UPDATE SET step = excluded.step",
        params![paper, step],
    )?;
    Ok(())
}

/// The parent of a step; `None` when there is no such step (step 0 has none).
fn parent(c: &rusqlite::Connection, paper: &str, step: u32) -> rusqlite::Result<Option<u32>> {
    Ok(c.query_row(
        "SELECT parent FROM annotation_step WHERE paper = ?1 AND step = ?2",
        params![paper, step],
        |r| r.get::<_, i64>(0),
    )
    .optional()?
    .map(|s| u32::try_from(s).unwrap_or(0)))
}

/// Where Redo goes from a step: the child it was last left by, else its newest child.
fn redo_child(c: &rusqlite::Connection, paper: &str, step: u32) -> rusqlite::Result<Option<u32>> {
    let left: Option<i64> = c
        .query_row(
            "SELECT l.child FROM annotation_left l JOIN annotation_step s
               ON s.paper = l.paper AND s.step = l.child AND s.parent = l.step
             WHERE l.paper = ?1 AND l.step = ?2",
            params![paper, step],
            |r| r.get(0),
        )
        .optional()?;
    let child = match left {
        Some(c) => Some(c),
        None => c.query_row(
            "SELECT max(step) FROM annotation_step WHERE paper = ?1 AND parent = ?2",
            params![paper, step],
            |r| r.get::<_, Option<i64>>(0),
        )?,
    };
    Ok(child.map(|s| u32::try_from(s).unwrap_or(0)))
}

/// A step and its ancestors, up to and with step 0.
fn ancestors(c: &rusqlite::Connection, paper: &str, step: u32) -> rusqlite::Result<Vec<u32>> {
    let mut out = vec![step];
    let mut at = step;
    while at != 0 && out.len() < DEEPEST {
        at = parent(c, paper, at)?.unwrap_or(0);
        out.push(at);
    }
    Ok(out)
}

/// Make `to` the paper's state: undo from the head up to the common ancestor, then redo down to
/// `to`. Undo remembers, for each step left, the child it was left by.
fn move_to(c: &rusqlite::Connection, paper: &str, to: u32) -> Result<(), Fail> {
    let from = head(c, paper)?;
    if from == to {
        return Ok(());
    }
    let up = ancestors(c, paper, from)?;
    let down = ancestors(c, paper, to)?;
    let common = up.iter().copied().find(|s| down.contains(s)).unwrap_or(0);
    let mut set = load(c, paper)?;
    let mut touched = BTreeSet::new();
    for pair in up.windows(2).take_while(|w| w[0] != common) {
        let changes = changes_of(c, paper, i64::from(pair[0]))?;
        core::revert(&mut set, &changes);
        touched.extend(changes.into_iter().map(|ch| ch.id));
        c.execute(
            "INSERT INTO annotation_left (paper, step, child) VALUES (?1, ?2, ?3)
             ON CONFLICT (paper, step) DO UPDATE SET child = excluded.child",
            params![paper, pair[1], pair[0]],
        )?;
    }
    for s in down
        .iter()
        .copied()
        .take_while(|s| *s != common)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        let changes = changes_of(c, paper, i64::from(s))?;
        core::replay(&mut set, &changes);
        touched.extend(changes.into_iter().map(|ch| ch.id));
    }
    for id in &touched {
        put(c, paper, id, set.get(id))?;
    }
    set_head(c, paper, to)?;
    set_unsaved(c, paper, true)?;
    Ok(())
}

/// What a step did, from its changes.
fn step_of(step: u32, parent: u32, at_ms: i64, changes: &[Change]) -> HistoryStep {
    let action = |ch: &Change| match (&ch.before, &ch.after) {
        (None, Some(_)) => StepAction::Added,
        (Some(_), None) => StepAction::Removed,
        _ => StepAction::Changed,
    };
    let first = changes.first();
    let mut kinds = changes.iter().map(action);
    let one = kinds.next().unwrap_or(StepAction::Changed);
    let action = if kinds.all(|k| k == one) {
        one
    } else {
        StepAction::Several
    };
    let a = first.and_then(|ch| ch.after.as_ref().or(ch.before.as_ref()));
    let text = a
        .map(|a| {
            let t = a
                .text
                .clone()
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| a.body.clone());
            ep_text::head(&ep_text::squash(&t), STEP_TEXT).to_string()
        })
        .unwrap_or_default();
    HistoryStep {
        step,
        parent,
        at_ms,
        changes: u32::try_from(changes.len()).unwrap_or(u32::MAX),
        action,
        kind: a.map(|a| a.kind),
        page: a.map(|a| a.page),
        id: first.map(|ch| ch.id.clone()),
        text,
    }
}

/// The whole history of a paper's annotations.
fn tree(c: &rusqlite::Connection, paper: PaperId) -> rusqlite::Result<AnnotationHistory> {
    let p = paper.to_string();
    let rows: Vec<(u32, u32, i64)> = {
        let mut st = c.prepare_cached(
            "SELECT step, parent, at_ms FROM annotation_step WHERE paper = ?1 ORDER BY step",
        )?;
        st.query_map([&p], |r| {
            Ok((
                u32::try_from(r.get::<_, i64>(0)?).unwrap_or(0),
                u32::try_from(r.get::<_, i64>(1)?).unwrap_or(0),
                r.get(2)?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?
    };
    let mut steps = Vec::with_capacity(rows.len());
    for (step, parent, at_ms) in rows {
        steps.push(step_of(
            step,
            parent,
            at_ms,
            &changes_of(c, &p, i64::from(step))?,
        ));
    }
    let marks = {
        let mut st = c.prepare_cached(
            "SELECT step, name, at_ms FROM annotation_mark WHERE paper = ?1 ORDER BY at_ms, step",
        )?;
        st.query_map([&p], |r| {
            Ok(StepMark {
                step: u32::try_from(r.get::<_, i64>(0)?).unwrap_or(0),
                name: r.get(1)?,
                at_ms: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?
    };
    let at = head(c, &p)?;
    Ok(AnnotationHistory {
        paper,
        head: at,
        redo: redo_child(c, &p, at)?,
        steps,
        marks,
    })
}

impl Document {
    /// The database of the open project (opened on first use, reopened when the project changes).
    pub(crate) fn annotation_store(&self) -> Result<Arc<Store>, CommandError> {
        let (id, folder) = self.blobs.project().ok_or_else(|| {
            CommandError::failed(aerr::NO_PROJECT_OPEN, "no library or project is open")
        })?;
        let mut cur = self.annotation_db.lock();
        if let Some((open_id, store)) = cur.as_ref()
            && *open_id == id
        {
            return Ok(store.clone());
        }
        let store = Arc::new(open_store(&folder)?);
        *cur = Some((id, store.clone()));
        Ok(store)
    }

    fn changed(&self, cx: &Cx, paper: PaperId) {
        self.changed_with(cx, paper, &[]);
    }

    /// `document.annotations_changed`, with what a person's edit changed (for provenance).
    fn changed_with(&self, cx: &Cx, paper: PaperId, changes: &[core::Change]) {
        if let Some(bus) = self.bus.lock().upgrade() {
            let what: Vec<serde_json::Value> = changes
                .iter()
                .filter_map(|c| {
                    let a = c.after.as_ref().or(c.before.as_ref())?;
                    let action = match (&c.before, &c.after) {
                        (None, Some(_)) => "added",
                        (Some(_), None) => "removed",
                        _ => "changed",
                    };
                    Some(json!({
                        "action": action,
                        "kind": a.kind,
                        "page": a.page,
                        "text": ep_text::head(a.text.as_deref().unwrap_or_default(), 300),
                        "body": ep_text::head(&a.body, 300),
                    }))
                })
                .take(20)
                .collect();
            bus.events().publish(
                annotation_events::CHANGED,
                json!({ "paper": paper, "changes": what }),
                cx.clock.now_ms(),
            );
        }
    }

    pub(crate) async fn annotations(
        self: Arc<Self>,
        cx: Cx,
        i: PaperFile,
    ) -> Result<AnnotationSet, CommandError> {
        let path = self.path(&i.file)?;
        let store = self.annotation_store()?;
        let me = self.clone();
        let now = cx.clock.now_ms();
        blocking(move || {
            let p = i.paper.to_string();
            let hash = i.file.hash.to_string();
            let known: bool = store
                .read(|c| {
                    c.query_row(
                        "SELECT EXISTS (SELECT 1 FROM annotation_file WHERE paper = ?1 AND hash = ?2)",
                        params![p, hash],
                        |r| r.get(0),
                    )
                })
                .map_err(sql)?;
            if !known {
                // First time this file is seen for the paper: import what is already in it.
                let found = match ep_document_adapter_lopdf::read_annotations(&path) {
                    // The whole paper's page geometry is read only when there is something to
                    // import (most papers have no annotations), so opening stays fast.
                    Ok(raws) if raws.is_empty() => Vec::new(),
                    Ok(raws) => core::import(&raws, &me.geoms(i.file.hash, &path)?.0, now),
                    Err(e) => {
                        tracing::warn!(%e, "annotations in the PDF could not be read");
                        Vec::new()
                    }
                };
                store
                    .write(|c| {
                        let existing = load(c, &p)?;
                        let seen: BTreeSet<String> = {
                            let mut st = c.prepare_cached(
                                "SELECT id FROM annotation_seen WHERE paper = ?1",
                            )?;
                            st.query_map([&p], |r| r.get(0))?
                                .collect::<rusqlite::Result<_>>()?
                        };
                        for a in &found {
                            // Ids we know (ours, or deleted by the user) are not imported again.
                            if !existing.contains_key(&a.id) && !seen.contains(&a.id) {
                                put(c, &p, &a.id, Some(a))?;
                            }
                        }
                        c.execute(
                            "INSERT OR IGNORE INTO annotation_file (paper, hash, at_ms) VALUES (?1, ?2, ?3)",
                            params![p, hash, now],
                        )?;
                        Ok::<_, rusqlite::Error>(())
                    })
                    .map_err(sql)?;
            }
            store.read(|c| state(c, i.paper)).map_err(sql)
        })
        .await
    }

    pub(crate) async fn annotations_apply(
        self: Arc<Self>,
        cx: Cx,
        i: ApplyAnnotations,
    ) -> Result<AnnotationSet, CommandError> {
        let store = self.annotation_store()?;
        let now = cx.clock.now_ms();
        let out = blocking(move || {
            let p = i.paper.to_string();
            store
                .write(|c| -> Result<(AnnotationSet, Vec<core::Change>), Fail> {
                    let mut set = load(c, &p)?;
                    // Page bounds come from the annotations' own pages: the viewer only offers
                    // existing pages, and the PDF writer refuses pages that do not exist.
                    let changes = core::apply(&mut set, i.ops, u32::MAX, now).map_err(edit_err)?;
                    if changes.is_empty() {
                        return Ok((state(c, i.paper)?, vec![]));
                    }
                    // A new edit is a child of where the paper is: made after going back, it starts
                    // a branch, and the steps that could have been redone stay.
                    let parent = head(c, &p)?;
                    let step: i64 = c.query_row(
                        "SELECT max(coalesce((SELECT max(step) FROM annotation_step WHERE paper = ?1), 0),
                                    coalesce((SELECT max(step) FROM annotation_edit WHERE paper = ?1), 0)) + 1",
                        [&p],
                        |r| r.get(0),
                    )?;
                    c.execute(
                        "INSERT INTO annotation_step (paper, step, parent, at_ms) VALUES (?1, ?2, ?3, ?4)",
                        params![p, step, parent, now],
                    )?;
                    set_head(c, &p, u32::try_from(step).unwrap_or(u32::MAX))?;
                    for (seq, ch) in changes.iter().enumerate() {
                        put(c, &p, &ch.id, ch.after.as_ref())?;
                        c.execute(
                        "INSERT INTO annotation_edit (paper, step, seq, id, before, after, at_ms)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                        params![
                            p,
                            step,
                            i64::try_from(seq).unwrap_or(i64::MAX),
                            ch.id,
                            ch.before.as_ref().map(to_json),
                            ch.after.as_ref().map(to_json),
                            now
                        ],
                    )
                    ?;
                    }
                    set_unsaved(c, &p, true)?;
                    Ok((state(c, i.paper)?, changes))
                })
                .map_err(|f| f.0)
        })
        .await?;
        let (out, changes) = out;
        self.changed_with(&cx, out.paper, &changes);
        Ok(out)
    }

    pub(crate) async fn annotations_undo(
        self: Arc<Self>,
        cx: Cx,
        i: AnnotationsOf,
    ) -> Result<AnnotationSet, CommandError> {
        self.history(cx, i.paper, true).await
    }

    pub(crate) async fn annotations_redo(
        self: Arc<Self>,
        cx: Cx,
        i: AnnotationsOf,
    ) -> Result<AnnotationSet, CommandError> {
        self.history(cx, i.paper, false).await
    }

    async fn history(
        self: Arc<Self>,
        cx: Cx,
        paper: PaperId,
        undo: bool,
    ) -> Result<AnnotationSet, CommandError> {
        let store = self.annotation_store()?;
        let (out, moved) = blocking(move || {
            let p = paper.to_string();
            store
                .write(|c| -> Result<(AnnotationSet, bool), Fail> {
                    let at = head(c, &p)?;
                    let to = if undo {
                        (at != 0).then(|| parent(c, &p, at)).transpose()?.flatten()
                    } else {
                        redo_child(c, &p, at)?
                    };
                    let Some(to) = to else {
                        return Ok((state(c, paper)?, false));
                    };
                    move_to(c, &p, to)?;
                    Ok((state(c, paper)?, true))
                })
                .map_err(|f| f.0)
        })
        .await?;
        if moved {
            self.changed(&cx, paper);
        }
        Ok(out)
    }

    pub(crate) async fn annotations_history(
        self: Arc<Self>,
        _cx: Cx,
        i: AnnotationsOf,
    ) -> Result<AnnotationHistory, CommandError> {
        let store = self.annotation_store()?;
        blocking(move || store.read(|c| tree(c, i.paper)).map_err(sql)).await
    }

    pub(crate) async fn annotations_goto(
        self: Arc<Self>,
        cx: Cx,
        i: GoToStep,
    ) -> Result<AnnotationSet, CommandError> {
        let store = self.annotation_store()?;
        let (out, moved) = blocking(move || {
            let p = i.paper.to_string();
            store
                .write(|c| -> Result<(AnnotationSet, bool), Fail> {
                    if i.step != 0 && parent(c, &p, i.step)?.is_none() {
                        return Err(Fail(CommandError::failed(
                            aerr::INVALID,
                            format!("the paper has no step {}", i.step),
                        )));
                    }
                    let moved = head(c, &p)? != i.step;
                    if moved {
                        move_to(c, &p, i.step)?;
                    }
                    Ok((state(c, i.paper)?, moved))
                })
                .map_err(|f| f.0)
        })
        .await?;
        if moved {
            self.changed(&cx, i.paper);
        }
        Ok(out)
    }

    pub(crate) async fn annotations_mark(
        self: Arc<Self>,
        cx: Cx,
        i: MarkStep,
    ) -> Result<AnnotationHistory, CommandError> {
        let store = self.annotation_store()?;
        let now = cx.clock.now_ms();
        blocking(move || {
            let p = i.paper.to_string();
            let name = ep_text::head(i.name.unwrap_or_default().trim(), 80).to_string();
            store
                .write(|c| -> Result<AnnotationHistory, Fail> {
                    if i.step != 0 && parent(c, &p, i.step)?.is_none() {
                        return Err(Fail(CommandError::failed(
                            aerr::INVALID,
                            format!("the paper has no step {}", i.step),
                        )));
                    }
                    if name.is_empty() {
                        c.execute(
                            "DELETE FROM annotation_mark WHERE paper = ?1 AND step = ?2",
                            params![p, i.step],
                        )?;
                    } else {
                        c.execute(
                            "INSERT INTO annotation_mark (paper, step, name, at_ms) VALUES (?1, ?2, ?3, ?4)
                             ON CONFLICT (paper, step) DO UPDATE SET name = excluded.name",
                            params![p, i.step, name, now],
                        )?;
                    }
                    Ok(tree(c, i.paper)?)
                })
                .map_err(|f| f.0)
        })
        .await
    }

    pub(crate) async fn annotate(
        self: Arc<Self>,
        cx: Cx,
        i: PaperFile,
    ) -> Result<Annotated, CommandError> {
        let path = self.path(&i.file)?;
        let store = self.annotation_store()?;
        let me = self.clone();
        let now = cx.clock.now_ms();
        let author = {
            let a = self.author.read().clone();
            if a.is_empty() {
                "Reader".to_string()
            } else {
                a
            }
        };
        let out = blocking(move || {
            let p = i.paper.to_string();
            let (set, managed) = store
                .read(|c| {
                    let set = load(c, &p)?;
                    let mut st =
                        c.prepare_cached("SELECT id FROM annotation_seen WHERE paper = ?1")?;
                    let seen: BTreeSet<String> = st
                        .query_map([&p], |r| r.get(0))?
                        .collect::<rusqlite::Result<_>>()?;
                    Ok::<_, rusqlite::Error>((set, seen))
                })
                .map_err(sql)?;
            let (g, _) = me.geoms(i.file.hash, &path)?;
            let list = core::ordered(&set);
            if let Some(a) = list.iter().find(|a| a.page as usize > g.len()) {
                return Err(CommandError::failed(
                    aerr::INVALID,
                    format!("annotation {} is on page {}, which the PDF does not have", a.id, a.page),
                ));
            }
            let plan = core::plan(&list, &g, &managed, &author);
            let mut bytes = Vec::new();
            let report = ep_document_adapter_lopdf::write_annotations(&path, &plan, &mut bytes)
                .map_err(|e| CommandError::failed(aerr::WRITE_FAILED, e))?;
            let file = me
                .blobs
                .put(&bytes, MediaType::pdf())
                .map_err(|e| CommandError::failed(aerr::WRITE_FAILED, e))?;
            // The new file holds exactly the model: everything is pristine and saved.
            store
                .write(|c| {
                    for mut a in list {
                        a.pristine = true;
                        put(c, &p, &a.id.clone(), Some(&a))?;
                    }
                    c.execute(
                        "INSERT OR IGNORE INTO annotation_file (paper, hash, at_ms) VALUES (?1, ?2, ?3)",
                        params![p, file.hash.to_string(), now],
                    )?;
                    set_unsaved(c, &p, false)?;
                    Ok::<_, rusqlite::Error>(())
                })
                .map_err(sql)?;
            Ok(Annotated {
                file,
                written: report.written,
                kept: report.kept,
            })
        })
        .await?;
        self.changed(&cx, i.paper);
        Ok(out)
    }
}
