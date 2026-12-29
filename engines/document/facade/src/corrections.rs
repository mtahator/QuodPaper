//! What a person had corrected (links, reference fields, the LaTeX of equations): kept in the
//! project's database, `document.sqlite`, and changed in one transaction.
//!
//! Versions before 0.9.0 kept these in the result cache, which is disposable. What is found there
//! is taken over into the database once; outside a project it is still read, and nothing can be
//! written (as with annotations).

use ep_bus::CommandError;
use ep_bus::cache::cache_key;
use ep_document_contract::errors;
use ep_store::Store;
use ep_store::rusqlite::{Connection, OptionalExtension, params};
use ep_types::BlobRef;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;

use crate::Document;

/// Which corrections of a file.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    /// Corrections of citation markers and mentions.
    Links,
    /// Fields of reference entries.
    References,
    /// What a model has looked at, corrected or not.
    Checked,
    /// LaTeX of equations that the person wrote.
    Equations,
    /// LaTeX of equations that the person confirmed.
    Confirmed,
}

impl Kind {
    /// The name in the database, and (with `document.` before it) in the old cache key.
    fn name(self) -> &'static str {
        match self {
            Self::Links => "link_overrides",
            Self::References => "reference_fixes",
            Self::Checked => "links_checked",
            Self::Equations => "equation_edits",
            Self::Confirmed => "equation_confirms",
        }
    }
}

fn failed(e: impl std::fmt::Display) -> CommandError {
    CommandError::failed(errors::UNREADABLE, e)
}

/// A store or command error inside a transaction.
struct Fail(CommandError);

impl From<ep_store::rusqlite::Error> for Fail {
    fn from(e: ep_store::rusqlite::Error) -> Self {
        Self(failed(e))
    }
}

fn row(c: &Connection, file: &str, kind: Kind) -> ep_store::rusqlite::Result<Option<String>> {
    c.query_row(
        "SELECT data FROM correction WHERE file = ?1 AND kind = ?2",
        params![file, kind.name()],
        |r| r.get(0),
    )
    .optional()
}

fn parse<T: DeserializeOwned>(data: &str) -> Result<Vec<T>, CommandError> {
    serde_json::from_str(data).map_err(failed)
}

impl Document {
    /// What an older version left in the result cache.
    fn cached_corrections<T: DeserializeOwned>(&self, file: &BlobRef, kind: Kind) -> Vec<T> {
        let key = cache_key(
            &format!("document.{}", kind.name()),
            "1",
            &json!({ "file": file.hash }),
        );
        self.renders
            .as_ref()
            .and_then(|(_, index)| index.get(&key))
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default()
    }

    /// The corrections of a file.
    pub(crate) fn corrections<T: Serialize + DeserializeOwned>(
        &self,
        file: &BlobRef,
        kind: Kind,
    ) -> Result<Vec<T>, CommandError> {
        if self.blobs.project().is_none() {
            return Ok(self.cached_corrections(file, kind));
        }
        let store = self.annotation_store()?;
        let hash = file.hash.to_string();
        let kept = store.read(|c| row(c, &hash, kind)).map_err(failed)?;
        match kept {
            Some(data) => parse(&data),
            None if self.cached_corrections::<T>(file, kind).is_empty() => Ok(Vec::new()),
            None => self.change_in(&store, file, kind, |_| {}),
        }
    }

    /// Change the corrections of a file as one transaction, and return them.
    pub(crate) fn change_corrections<T: Serialize + DeserializeOwned>(
        &self,
        file: &BlobRef,
        kind: Kind,
        change: impl FnOnce(&mut Vec<T>),
    ) -> Result<Vec<T>, CommandError> {
        let store = self.annotation_store()?;
        self.change_in(&store, file, kind, change)
    }

    fn change_in<T: Serialize + DeserializeOwned>(
        &self,
        store: &Store,
        file: &BlobRef,
        kind: Kind,
        change: impl FnOnce(&mut Vec<T>),
    ) -> Result<Vec<T>, CommandError> {
        let hash = file.hash.to_string();
        store
            .write(|tx| {
                let mut all = match row(tx, &hash, kind)? {
                    Some(data) => parse(&data).map_err(Fail)?,
                    None => self.cached_corrections(file, kind),
                };
                change(&mut all);
                let data = serde_json::to_string(&all).map_err(|e| Fail(failed(e)))?;
                tx.execute(
                    "INSERT INTO correction (file, kind, data) VALUES (?1, ?2, ?3)
                     ON CONFLICT (file, kind) DO UPDATE SET data = excluded.data",
                    params![hash, kind.name(), data],
                )?;
                Ok(all)
            })
            .map_err(|e: Fail| e.0)
    }
}
