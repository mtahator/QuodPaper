//! The running Zotero 7, through its local API (`/api/users/0/…`, the personal library) and
//! Better BibTeX's JSON-RPC. Only GET requests reach Zotero's data; the JSON-RPC call only reads
//! citation keys.

use std::collections::{HashMap, HashSet};

use ep_workspace_contract::{ZoteroApi, ZoteroCollection, ZoteroFrom, ZoteroItem, ZoteroLibrary};
use serde_json::{Value, json};

use crate::http::{Answer, call};
use crate::{author, is_work, item};

const PAGE: usize = 100;

/// The local API at a port (Zotero's is [`crate::PORT`]).
#[derive(Clone, Copy, Debug)]
pub struct Api {
    /// Port on 127.0.0.1.
    pub port: u16,
}

fn text(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string).filter(|s| !s.is_empty())
}

/// A `file://` address as a path (`file:///C:/a%20b.pdf` → `C:/a b.pdf`).
#[must_use]
pub fn path_of_file_url(url: &str) -> Option<String> {
    let rest = url.trim().strip_prefix("file://")?;
    // "/C:/…" on Windows, "/home/…" elsewhere.
    let rest = if rest.len() > 2 && rest.as_bytes()[2] == b':' {
        &rest[1..]
    } else {
        rest
    };
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        // (The two hex digits are read as bytes: what follows a `%` may be any character.)
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Some(b) = std::str::from_utf8(&bytes[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).ok()
}

impl Api {
    async fn get(&self, path: &str) -> Result<Answer, String> {
        call(self.port, "GET", path, None)
            .await
            .map_err(|e| format!("Zotero did not answer: {e}"))
    }

    /// Every page of a list.
    async fn all(&self, path: &str) -> Result<Vec<Value>, String> {
        let mut out = vec![];
        let join = if path.contains('?') { '&' } else { '?' };
        loop {
            let a = self
                .get(&format!("{path}{join}limit={PAGE}&start={}", out.len()))
                .await?;
            if a.status != 200 {
                return Err(format!("Zotero answered {}: {}", a.status, a.body.trim()));
            }
            let page: Vec<Value> =
                serde_json::from_str(&a.body).map_err(|e| format!("Zotero's answer: {e}"))?;
            let total = a
                .header("total-results")
                .and_then(|t| t.parse::<usize>().ok());
            let n = page.len();
            out.extend(page);
            if n < PAGE || total.is_some_and(|t| out.len() >= t) {
                return Ok(out);
            }
        }
    }

    /// Whether the local API answers.
    pub async fn status(&self) -> ZoteroApi {
        match call(self.port, "GET", "/api/users/0/collections?limit=1", None).await {
            Err(_) => ZoteroApi::NotRunning,
            Ok(a) if a.status == 200 => ZoteroApi::On,
            Ok(_) => ZoteroApi::Off,
        }
    }

    /// Citation keys of items, from Better BibTeX (`None` when it does not answer).
    pub async fn citekeys(&self, keys: &[String]) -> Option<HashMap<String, String>> {
        let mut out = HashMap::new();
        for part in keys.chunks(200).chain(keys.is_empty().then_some(&[][..])) {
            let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "item.citationkey", "params": [part] })
                .to_string();
            let a = call(self.port, "POST", "/better-bibtex/json-rpc", Some(&body))
                .await
                .ok()?;
            if a.status != 200 {
                return None;
            }
            let v: Value = serde_json::from_str(&a.body).ok()?;
            let result = v.get("result")?.as_object()?;
            for (k, c) in result {
                if let Some(c) = c.as_str().filter(|c| !c.is_empty()) {
                    // Keys may come back as "1:KEY" (library and key).
                    let k = k.rsplit(':').next().unwrap_or(k);
                    out.insert(k.to_string(), c.to_string());
                }
            }
        }
        Some(out)
    }

    /// Where a PDF attachment is on this computer.
    async fn pdf_path(&self, attachment: &Value) -> Option<String> {
        let data = attachment.get("data")?;
        if data.get("linkMode").and_then(Value::as_str) == Some("linked_file")
            && let Some(p) = data.get("path").and_then(Value::as_str)
            && std::path::Path::new(p).is_absolute()
        {
            return Some(p.to_string());
        }
        let key = data.get("key").and_then(Value::as_str)?;
        let a = self
            .get(&format!("/api/users/0/items/{key}/file/view/url"))
            .await
            .ok()?;
        let url = a
            .header("location")
            .map_or_else(|| a.body.trim().to_string(), str::to_string);
        path_of_file_url(&url)
    }

    /// The personal library: collections, works, the first PDF of each, citation keys.
    #[allow(clippy::too_many_lines)] // one request per kind of record, read top to bottom
    ///
    /// # Errors
    /// Zotero does not answer, or its local API is off.
    pub async fn library(&self) -> Result<ZoteroLibrary, String> {
        let collections: Vec<ZoteroCollection> = self
            .all("/api/users/0/collections")
            .await?
            .iter()
            .filter_map(|c| {
                let d = c.get("data")?;
                Some(ZoteroCollection {
                    key: text(d.get("key")?)?,
                    name: text(d.get("name")?).unwrap_or_default(),
                    parent: d.get("parentCollection").and_then(text),
                    items: c
                        .get("meta")
                        .and_then(|m| m.get("numItems"))
                        .and_then(Value::as_u64)
                        .and_then(|n| u32::try_from(n).ok())
                        .unwrap_or(0),
                })
            })
            .collect();
        let mut items: Vec<ZoteroItem> = self
            .all("/api/users/0/items/top?format=json")
            .await?
            .iter()
            .filter_map(|v| {
                let d = v.get("data")?.as_object()?;
                let kind = d.get("itemType")?.as_str()?;
                if !is_work(kind) {
                    return None;
                }
                let fields: HashMap<String, String> = d
                    .iter()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                    .collect();
                let creators = d.get("creators").and_then(Value::as_array);
                let all: Vec<&Value> = creators.map(|c| c.iter().collect()).unwrap_or_default();
                let authors_only: Vec<&Value> = all
                    .iter()
                    .copied()
                    .filter(|c| c.get("creatorType").and_then(Value::as_str) == Some("author"))
                    .collect();
                let chosen = if authors_only.is_empty() {
                    all
                } else {
                    authors_only
                };
                let authors = chosen
                    .iter()
                    .map(|c| match c.get("name").and_then(Value::as_str) {
                        Some(n) => n.to_string(),
                        None => author(
                            c.get("firstName").and_then(Value::as_str).unwrap_or(""),
                            c.get("lastName").and_then(Value::as_str).unwrap_or(""),
                        ),
                    })
                    .filter(|a| !a.is_empty())
                    .collect();
                let list = |k: &str, inner: Option<&str>| -> Vec<String> {
                    d.get(k)
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| match inner {
                                    Some(f) => x.get(f).and_then(text),
                                    None => text(x),
                                })
                                .collect()
                        })
                        .unwrap_or_default()
                };
                Some(item(
                    &fields.get("key").cloned().unwrap_or_default(),
                    kind,
                    &fields,
                    authors,
                    list("tags", Some("tag")),
                    list("collections", None),
                ))
            })
            .collect();
        // The first PDF of each work.
        let wanted: HashSet<String> = items.iter().map(|i| i.key.clone()).collect();
        let mut pdfs: HashMap<String, String> = HashMap::new();
        for a in self
            .all("/api/users/0/items?itemType=attachment&format=json")
            .await?
        {
            let Some(d) = a.get("data") else { continue };
            let parent = d.get("parentItem").and_then(text);
            let pdf = d.get("contentType").and_then(Value::as_str) == Some("application/pdf");
            let Some(parent) =
                parent.filter(|p| pdf && wanted.contains(p) && !pdfs.contains_key(p))
            else {
                continue;
            };
            if let Some(path) = self.pdf_path(&a).await {
                pdfs.insert(parent, path);
            }
        }
        let keys: Vec<String> = items.iter().map(|i| i.key.clone()).collect();
        let citekeys = self.citekeys(&keys).await.unwrap_or_default();
        for i in &mut items {
            i.pdf = pdfs.remove(&i.key);
            if let Some(c) = citekeys.get(&i.key) {
                i.citekey = Some(c.clone());
            }
        }
        Ok(ZoteroLibrary {
            from: ZoteroFrom::Api,
            collections,
            items,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_addresses_become_paths() {
        assert_eq!(
            path_of_file_url("file:///C:/Users/a/Zotero/storage/AB12/My%20Paper.pdf").as_deref(),
            Some("C:/Users/a/Zotero/storage/AB12/My Paper.pdf")
        );
        assert_eq!(
            path_of_file_url("file:///home/a/x.pdf").as_deref(),
            Some("/home/a/x.pdf")
        );
        assert_eq!(path_of_file_url("https://x"), None);
    }
}
