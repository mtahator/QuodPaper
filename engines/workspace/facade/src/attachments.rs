//! Supplementary files of a paper (plan 2026-12-12 C7): an SI PDF is kept as a paper of the
//! library; CSV and TSV sheets are kept in the store as they are.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ep_bus::{CommandError, Cx};
use ep_store::rusqlite::{self, params};
use ep_types::{BlobRef, MediaType, PaperId};
use ep_workspace_contract::{
    Attach, Attachment, AttachmentKind, AttachmentsQuery, Detach, FileKind, Paper, errors, events,
};
use ep_workspace_core::classify;
use serde_json::json;

use super::{Opened, Workspace, blocking, io_err, read_head, sql_err, store_file};

const COLUMNS: &str = "paper, hash, size, media_type, name, kind, as_paper, added_ms";

fn kind_name(k: AttachmentKind) -> &'static str {
    match k {
        AttachmentKind::Pdf => "pdf",
        AttachmentKind::Csv => "csv",
        AttachmentKind::Tsv => "tsv",
    }
}

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Attachment> {
    let bad = |i: usize, e: String| {
        rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, e.into())
    };
    let paper: String = r.get(0)?;
    let hash: String = r.get(1)?;
    let kind: String = r.get(5)?;
    let as_paper: Option<String> = r.get(6)?;
    Ok(Attachment {
        paper: paper
            .parse()
            .map_err(|e: ep_types::IdParseError| bad(0, e.to_string()))?,
        file: BlobRef {
            hash: hash
                .parse()
                .map_err(|e: ep_types::HashParseError| bad(1, e.to_string()))?,
            size: u64::try_from(r.get::<_, i64>(2)?).unwrap_or(0),
            media_type: MediaType(r.get(3)?),
        },
        name: r.get(4)?,
        kind: match kind.as_str() {
            "pdf" => AttachmentKind::Pdf,
            "tsv" => AttachmentKind::Tsv,
            _ => AttachmentKind::Csv,
        },
        as_paper: as_paper.and_then(|p| p.parse().ok()),
        added_ms: r.get(7)?,
    })
}

/// What a file is, by its first bytes and its name; `None` for a file that cannot be attached.
fn kind_of(path: &Path, head: &[u8]) -> Option<AttachmentKind> {
    if classify(head) == FileKind::Pdf {
        return Some(AttachmentKind::Pdf);
    }
    // Text only: no NUL byte in the first bytes.
    if head.contains(&0) {
        return None;
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "csv" => Some(AttachmentKind::Csv),
        "tsv" | "tab" => Some(AttachmentKind::Tsv),
        "txt" if head.contains(&b'\t') => Some(AttachmentKind::Tsv),
        _ => None,
    }
}

fn attach_file(
    o: &Opened,
    paper: PaperId,
    path: &Path,
    new_id: PaperId,
    now: i64,
) -> Result<(Attachment, Option<Paper>, Option<Paper>), CommandError> {
    if o.paper(paper)?.is_none() {
        return Err(CommandError::failed(
            errors::NOT_FOUND,
            format!("paper {paper}"),
        ));
    }
    let (head, _) = read_head(path)?;
    let name = path
        .file_name()
        .map_or_else(|| "file".to_string(), |n| n.to_string_lossy().into_owned());
    let Some(kind) = kind_of(path, &head) else {
        return Err(CommandError::failed(
            errors::UNSUPPORTED_FILE,
            format!("{name}: only PDF, CSV and TSV files can be attached for now"),
        ));
    };
    let (file, as_paper, added, back) = if kind == AttachmentKind::Pdf {
        let (added, came_back) = store_file(o, path, new_id, now, None)?;
        let p = added.paper;
        (
            p.file.clone(),
            Some(p.id),
            (!added.already_present).then(|| p.clone()),
            came_back.then_some(p),
        )
    } else {
        let media = if kind == AttachmentKind::Tsv {
            "text/tab-separated-values"
        } else {
            "text/csv"
        };
        let blob = o
            .blobs
            .put_file(path, MediaType(media.into()))
            .map_err(io_err)?;
        (blob, None, None, None)
    };
    if as_paper == Some(paper) {
        return Err(CommandError::failed(
            errors::UNSUPPORTED_FILE,
            "a paper cannot be attached to itself",
        ));
    }
    o.db.write(|t| {
        t.execute(
            "INSERT OR IGNORE INTO attachment (paper, hash, size, media_type, name, kind, as_paper, added_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                paper.to_string(),
                file.hash.to_string(),
                i64::try_from(file.size).unwrap_or(i64::MAX),
                file.media_type.0,
                name,
                kind_name(kind),
                as_paper.map(|p| p.to_string()),
                now
            ],
        )
    })
    .map_err(sql_err)?;
    let a =
        o.db.read(|c| {
            c.query_row(
                &format!("SELECT {COLUMNS} FROM attachment WHERE paper = ?1 AND hash = ?2"),
                params![paper.to_string(), file.hash.to_string()],
                row,
            )
        })
        .map_err(sql_err)?;
    Ok((a, added, back))
}

// Bus handlers are async even when their work is synchronous.
#[allow(clippy::unused_async, clippy::unused_async_trait_impl)]
impl Workspace {
    pub(crate) async fn attach(
        self: Arc<Self>,
        cx: Cx,
        i: Attach,
    ) -> Result<Attachment, CommandError> {
        let o = self.require()?;
        let id = PaperId::from_uuid(cx.ids.next());
        let now = cx.clock.now_ms();
        let o2 = o.clone();
        let (a, added, back) =
            blocking(move || attach_file(&o2, i.paper, &PathBuf::from(&i.path), id, now)).await?;
        if let Some(p) = back {
            self.came_back(&o, &cx, std::slice::from_ref(&p));
        }
        if let Some(p) = added {
            o.record(
                &cx,
                events::PAPER_ADDED,
                json!({ "paper": p.id, "hash": p.file.hash, "size": p.file.size }),
            );
            self.publish(&cx, events::PAPER_ADDED, &p);
        }
        o.record(
            &cx,
            events::ATTACHMENTS_CHANGED,
            json!({ "paper": a.paper, "hash": a.file.hash }),
        );
        self.changed(&cx, a.paper);
        Ok(a)
    }

    pub(crate) async fn attachments(
        self: Arc<Self>,
        _cx: Cx,
        i: AttachmentsQuery,
    ) -> Result<Vec<Attachment>, CommandError> {
        let o = self.require()?;
        o.db.read(|c| {
            let mut s = c.prepare(&format!(
                "SELECT {COLUMNS} FROM attachment WHERE ?1 IS NULL OR paper = ?1 ORDER BY added_ms, name"
            ))?;
            s.query_map(params![i.paper.map(|p| p.to_string())], row)?
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(sql_err)
    }

    pub(crate) async fn detach(self: Arc<Self>, cx: Cx, i: Detach) -> Result<(), CommandError> {
        let o = self.require()?;
        let gone =
            o.db.write(|t| {
                t.execute(
                    "DELETE FROM attachment WHERE paper = ?1 AND hash = ?2",
                    params![i.paper.to_string(), i.file.hash.to_string()],
                )
            })
            .map_err(sql_err)?;
        if gone == 0 {
            return Err(CommandError::failed(
                errors::NOT_FOUND,
                "no such attachment",
            ));
        }
        o.record(
            &cx,
            events::ATTACHMENTS_CHANGED,
            json!({ "paper": i.paper, "hash": i.file.hash }),
        );
        self.changed(&cx, i.paper);
        Ok(())
    }

    fn changed(&self, cx: &Cx, paper: PaperId) {
        if let Some(bus) = self.bus.read().upgrade() {
            bus.events().publish(
                events::ATTACHMENTS_CHANGED,
                json!({ "paper": paper }),
                cx.clock.now_ms(),
            );
        }
    }
}
