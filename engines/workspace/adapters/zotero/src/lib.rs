//! Reading Zotero, never writing it (plan 2026-12-12 C2): the running Zotero 7 through its local
//! API ([`api`]), or a copy of its `zotero.sqlite` ([`sqlite`]). Both give the same
//! `ZoteroLibrary`.
#![deny(missing_docs)]

pub mod api;
pub mod http;
pub mod sqlite;

use std::collections::HashMap;
use std::hash::BuildHasher;
use std::sync::LazyLock;

use ep_workspace_contract::ZoteroItem;
use regex::Regex;

/// Zotero's port.
pub const PORT: u16 = 23119;

/// Item types that are not works.
const NOT_WORKS: &[&str] = &["attachment", "note", "annotation"];

/// Whether a Zotero item type is a work (not an attachment, note or annotation).
#[must_use]
pub fn is_work(kind: &str) -> bool {
    !NOT_WORKS.contains(&kind)
}

#[allow(clippy::expect_used)] // a constant pattern
static YEAR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(1[5-9]\d{2}|20\d{2})\b").expect("valid pattern"));

/// The year of a Zotero date ("2021-03-04", "March 2021", "2021").
#[must_use]
pub fn year_of(date: &str) -> Option<String> {
    YEAR.captures(date).map(|c| c[1].to_string())
}

/// "Family, Given", or the single name.
#[must_use]
pub fn author(first: &str, last: &str) -> String {
    match (first.trim(), last.trim()) {
        ("", l) => l.to_string(),
        (f, "") => f.to_string(),
        (f, l) => format!("{l}, {f}"),
    }
}

/// A work from Zotero's fields (by Zotero's field names).
#[must_use]
pub fn item<S: BuildHasher>(
    key: &str,
    kind: &str,
    fields: &HashMap<String, String, S>,
    authors: Vec<String>,
    tags: Vec<String>,
    collections: Vec<String>,
) -> ZoteroItem {
    let get = |names: &[&str]| {
        names
            .iter()
            .find_map(|n| fields.get(*n))
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    ZoteroItem {
        key: key.to_string(),
        kind: kind.to_string(),
        title: get(&["title", "caseName", "subject", "nameOfAct"]).unwrap_or_default(),
        authors,
        year: get(&["date"]).as_deref().and_then(year_of),
        container: get(&[
            "publicationTitle",
            "proceedingsTitle",
            "bookTitle",
            "conferenceName",
            "websiteTitle",
            "university",
            "institution",
            "repository",
        ]),
        volume: get(&["volume"]),
        issue: get(&["issue"]),
        pages: get(&["pages"]),
        doi: get(&["DOI"]).map(|d| d.to_lowercase()),
        url: get(&["url"]),
        tags,
        collections,
        pdf: None,
        citekey: get(&["citationKey"]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_names_and_fields_are_read() {
        assert_eq!(year_of("2021-03-04").as_deref(), Some("2021"));
        assert_eq!(year_of("March 1998").as_deref(), Some("1998"));
        assert_eq!(year_of("n.d."), None);
        assert_eq!(author("Ada", "Lovelace"), "Lovelace, Ada");
        assert_eq!(
            author("", "World Health Organization"),
            "World Health Organization"
        );
        let f: HashMap<String, String> = [
            ("title", "T"),
            ("proceedingsTitle", "Proc"),
            ("DOI", "10.1/ABC"),
            ("date", "2020-01-01"),
        ]
        .into_iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        let i = item("K", "conferencePaper", &f, vec![], vec![], vec![]);
        assert_eq!(i.container.as_deref(), Some("Proc"));
        assert_eq!(i.doi.as_deref(), Some("10.1/abc"));
        assert_eq!(i.year.as_deref(), Some("2020"));
        assert!(!is_work("attachment"));
    }
}
