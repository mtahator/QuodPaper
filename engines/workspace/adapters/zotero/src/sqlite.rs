//! A copy of Zotero's database, for when Zotero is not running. The live `zotero.sqlite` is only
//! ever copied (never opened); the copy is opened read only and deleted afterwards. Only the
//! personal library is read.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use ep_workspace_contract::{ZoteroCollection, ZoteroFrom, ZoteroItem, ZoteroLibrary};
use rusqlite::{Connection, OpenFlags};

use crate::{author, is_work, item};

/// A copy of a file in `scratch`, deleted when dropped.
struct Copy(PathBuf);

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn copy_of(file: &Path, scratch: &Path) -> Result<Copy, String> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let to = scratch.join(format!(
        "zotero-copy-{}-{nanos}-{}",
        std::process::id(),
        file.file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    ));
    std::fs::create_dir_all(scratch).map_err(|e| e.to_string())?;
    std::fs::copy(file, &to).map_err(|e| {
        format!(
            "{} could not be copied (Zotero may be running; then use the connection instead): {e}",
            file.display()
        )
    })?;
    Ok(Copy(to))
}

fn open(path: &Path) -> Result<Connection, String> {
    Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| e.to_string())
}

fn err(e: &rusqlite::Error) -> String {
    format!("zotero.sqlite could not be read: {e}")
}

/// Rows of a query as tuples.
fn rows<T>(
    c: &Connection,
    sql: &str,
    lib: i64,
    f: impl Fn(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>, String> {
    let mut s = c.prepare(sql).map_err(|e| err(&e))?;
    let out = s
        .query_map([lib], f)
        .map_err(|e| err(&e))?
        .collect::<rusqlite::Result<Vec<T>>>()
        .map_err(|e| err(&e))?;
    Ok(out)
}

/// Where an attachment's file is: `storage:name.pdf` is in the attachment's own folder.
fn attachment_path(data_dir: &Path, key: &str, path: &str) -> Option<PathBuf> {
    if let Some(name) = path.strip_prefix("storage:") {
        return Some(data_dir.join("storage").join(key).join(name));
    }
    let p = PathBuf::from(path);
    p.is_absolute().then_some(p)
}

/// Better BibTeX's citation keys, from a copy of `better-bibtex.sqlite` (empty when it is not
/// there or cannot be read).
fn citekeys(data_dir: &Path, scratch: &Path) -> HashMap<String, String> {
    let file = data_dir.join("better-bibtex.sqlite");
    let Ok(copy) = copy_of(&file, scratch).map_err(|_| ()) else {
        return HashMap::new();
    };
    let Ok(c) = open(&copy.0) else {
        return HashMap::new();
    };
    let Ok(mut s) = c.prepare("SELECT itemKey, citationKey FROM citationkey") else {
        return HashMap::new();
    };
    s.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map(|m| m.flatten().collect())
        .unwrap_or_default()
}

/// The personal library from a copy of `<data_dir>/zotero.sqlite`, made in `scratch`.
///
/// # Errors
/// No `zotero.sqlite` there, the copy failed, or the database is not Zotero's.
#[allow(clippy::too_many_lines)] // one query per table, read top to bottom
pub fn library(data_dir: &Path, scratch: &Path) -> Result<ZoteroLibrary, String> {
    let file = data_dir.join("zotero.sqlite");
    if !file.is_file() {
        return Err(format!(
            "there is no zotero.sqlite in {}",
            data_dir.display()
        ));
    }
    let copy = copy_of(&file, scratch)?;
    let c = open(&copy.0)?;
    let lib: i64 = c
        .query_row(
            "SELECT libraryID FROM libraries WHERE type = 'user' LIMIT 1",
            [],
            |r| r.get(0),
        )
        .map_err(|e| err(&e))?;

    let deleted = "SELECT itemID FROM deletedItems";
    let works: Vec<(i64, String, String)> = rows(
        &c,
        &format!(
            "SELECT i.itemID, i.key, t.typeName FROM items i JOIN itemTypes t ON t.itemTypeID = i.itemTypeID
             WHERE i.libraryID = ?1 AND i.itemID NOT IN ({deleted}) ORDER BY i.itemID"
        ),
        lib,
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        },
    )?
    .into_iter()
    .filter(|(_, _, t)| is_work(t))
    .collect();

    let mut fields: HashMap<i64, HashMap<String, String>> = HashMap::new();
    for (id, name, value) in rows(
        &c,
        "SELECT d.itemID, f.fieldName, v.value FROM itemData d
         JOIN fields f ON f.fieldID = d.fieldID JOIN itemDataValues v ON v.valueID = d.valueID
         JOIN items i ON i.itemID = d.itemID WHERE i.libraryID = ?1",
        lib,
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, rusqlite::types::Value>(2)?,
            ))
        },
    )? {
        let value = match value {
            rusqlite::types::Value::Text(s) => s,
            rusqlite::types::Value::Integer(n) => n.to_string(),
            rusqlite::types::Value::Real(x) => x.to_string(),
            _ => continue,
        };
        fields.entry(id).or_default().insert(name, value);
    }

    // Authors in order; other creators (editors…) only when there are no authors.
    let mut creators: HashMap<i64, Vec<(bool, String)>> = HashMap::new();
    for (id, first, last, kind) in rows(
        &c,
        "SELECT ic.itemID, c.firstName, c.lastName, t.creatorType FROM itemCreators ic
         JOIN creators c ON c.creatorID = ic.creatorID JOIN creatorTypes t ON t.creatorTypeID = ic.creatorTypeID
         JOIN items i ON i.itemID = ic.itemID WHERE i.libraryID = ?1 ORDER BY ic.itemID, ic.orderIndex",
        lib,
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                r.get::<_, String>(3)?,
            ))
        },
    )? {
        creators
            .entry(id)
            .or_default()
            .push((kind == "author", author(&first, &last)));
    }

    let mut tags: HashMap<i64, Vec<String>> = HashMap::new();
    for (id, name) in rows(
        &c,
        "SELECT it.itemID, t.name FROM itemTags it JOIN tags t ON t.tagID = it.tagID
         JOIN items i ON i.itemID = it.itemID WHERE i.libraryID = ?1 ORDER BY t.name",
        lib,
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
    )? {
        tags.entry(id).or_default().push(name);
    }

    let colls: Vec<(i64, String, String, Option<i64>)> = rows(
        &c,
        "SELECT collectionID, key, collectionName, parentCollectionID FROM collections
         WHERE libraryID = ?1 ORDER BY collectionName",
        lib,
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let key_of: HashMap<i64, String> = colls.iter().map(|(id, k, ..)| (*id, k.clone())).collect();
    let mut in_collection: HashMap<i64, Vec<String>> = HashMap::new();
    let mut counts: HashMap<i64, u32> = HashMap::new();
    for (coll, id) in rows(
        &c,
        "SELECT ci.collectionID, ci.itemID FROM collectionItems ci
         JOIN collections c ON c.collectionID = ci.collectionID WHERE c.libraryID = ?1",
        lib,
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
    )? {
        if let Some(k) = key_of.get(&coll) {
            in_collection.entry(id).or_default().push(k.clone());
            *counts.entry(coll).or_default() += 1;
        }
    }

    let mut pdfs: HashMap<i64, PathBuf> = HashMap::new();
    for (parent, key, path) in rows(
        &c,
        &format!(
            "SELECT a.parentItemID, i.key, a.path FROM itemAttachments a JOIN items i ON i.itemID = a.itemID
             WHERE i.libraryID = ?1 AND a.contentType = 'application/pdf' AND a.parentItemID IS NOT NULL
             AND a.path IS NOT NULL AND a.itemID NOT IN ({deleted}) ORDER BY a.itemID"
        ),
        lib,
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
    )? {
        if pdfs.contains_key(&parent) {
            continue;
        }
        if let Some(p) = attachment_path(data_dir, &key, &path) {
            pdfs.insert(parent, p);
        }
    }
    drop(c);
    drop(copy);

    let citekeys = citekeys(data_dir, scratch);
    let items: Vec<ZoteroItem> = works
        .into_iter()
        .map(|(id, key, kind)| {
            let people = creators.remove(&id).unwrap_or_default();
            let authors_only: Vec<String> = people
                .iter()
                .filter(|(a, _)| *a)
                .map(|(_, n)| n.clone())
                .collect();
            let authors = if authors_only.is_empty() {
                people.into_iter().map(|(_, n)| n).collect()
            } else {
                authors_only
            };
            let mut z = item(
                &key,
                &kind,
                &fields.remove(&id).unwrap_or_default(),
                authors,
                tags.remove(&id).unwrap_or_default(),
                in_collection.remove(&id).unwrap_or_default(),
            );
            z.pdf = pdfs.remove(&id).map(|p| p.display().to_string());
            if let Some(c) = citekeys.get(&key) {
                z.citekey = Some(c.clone());
            }
            z
        })
        .collect();
    let collections = colls
        .iter()
        .map(|(id, key, name, parent)| ZoteroCollection {
            key: key.clone(),
            name: name.clone(),
            parent: parent.and_then(|p| key_of.get(&p).cloned()),
            items: counts.get(id).copied().unwrap_or(0),
        })
        .collect();
    Ok(ZoteroLibrary {
        from: ZoteroFrom::Copy,
        collections,
        items,
    })
}
