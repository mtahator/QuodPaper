//! Reference files: BibTeX, RIS, CSL-JSON and `EndNote` XML.

use std::collections::HashMap;
use std::fmt::Write as _;

use ep_publishing_contract::{Exported, Format, Item, Kind};
use serde_json::{Map, Value, json};
use unicode_normalization::UnicodeNormalization;

use crate::names::{Name, parse};

const STOP_WORDS: &[&str] = &[
    "a", "an", "the", "on", "of", "in", "for", "to", "and", "or", "with", "from", "by", "at", "as",
    "is", "are", "its", "into", "towards", "toward",
];

/// Plain lower-case Latin letters of `s` (marks taken off: "Núñez" → "nunez").
///
/// Not `ep_text::fold`, on purpose: that also spells out letters such as "ø", and the keys name
/// the files of an exported library, so they stay as they were.
fn fold(s: &str) -> String {
    s.nfd()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase()
}

/// `surnameYEARfirstword`: Better BibTeX's default key.
fn key(item: &Item) -> String {
    let surname = item
        .authors
        .iter()
        .find_map(|a| parse(a))
        .map(|n| {
            if n.literal {
                n.family
                    .split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .to_string()
            } else {
                n.family
            }
        })
        .map(|f| fold(&f.replace(' ', "")))
        .filter(|f| !f.is_empty() && f.chars().any(|c| c.is_ascii_alphabetic()))
        .unwrap_or_else(|| "ref".into());
    let year: String = item
        .year
        .as_deref()
        .unwrap_or_default()
        .chars()
        .filter(char::is_ascii_digit)
        .take(4)
        .collect();
    let word = item
        .title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !STOP_WORDS.contains(&w.to_lowercase().as_str()))
        .map(fold)
        .find(|w| !w.is_empty())
        .unwrap_or_default();
    format!("{surname}{year}{word}")
}

/// Keys of all items; a key met again gets `a`, `b`, ….
fn keys(items: &[Item]) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    items
        .iter()
        .map(|i| {
            let k = key(i);
            let n = seen.entry(k.clone()).or_insert(0);
            *n += 1;
            if *n == 1 {
                k
            } else {
                let letter = char::from(b'a' + u8::try_from((*n - 2) % 26).unwrap_or(0));
                format!("{k}{letter}")
            }
        })
        .collect()
}

fn names(item: &Item) -> Vec<Name> {
    item.authors.iter().filter_map(|a| parse(a)).collect()
}

fn pages(item: &Item, dash: &str) -> Option<String> {
    item.pages.as_ref().map(|p| {
        p.split(['-', '–', '—'])
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(dash)
    })
}

/// The DOI as it is written into a reference file. Not `ep_text::ids::doi`, on purpose: that is
/// the spelling to compare records by (lower case); a file keeps the DOI as given.
fn doi(item: &Item) -> Option<String> {
    item.doi.as_ref().map(|d| {
        d.trim()
            .trim_start_matches("https://doi.org/")
            .trim_start_matches("doi:")
            .to_string()
    })
}

fn bib_escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if "&%$#_{}".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn bibtex(items: &[Item], keys: &[String]) -> String {
    let mut out = String::new();
    for (item, k) in items.iter().zip(keys) {
        let (kind, container_field, publisher_field) = match item.kind {
            Kind::Article => ("article", "journal", "publisher"),
            Kind::Book => ("book", "series", "publisher"),
            Kind::Chapter => ("incollection", "booktitle", "publisher"),
            Kind::Conference => ("inproceedings", "booktitle", "publisher"),
            Kind::Thesis => ("phdthesis", "note", "school"),
            Kind::Report => ("techreport", "note", "institution"),
            Kind::Web => ("misc", "howpublished", "publisher"),
        };
        let authors = names(item)
            .iter()
            .map(|n| {
                if n.literal {
                    format!("{{{}}}", bib_escape(&n.family))
                } else {
                    bib_escape(&n.family_given())
                }
            })
            .collect::<Vec<_>>()
            .join(" and ");
        let mut fields: Vec<(&str, String)> = vec![];
        if !authors.is_empty() {
            fields.push(("author", authors));
        }
        fields.push(("title", bib_escape(item.title.trim())));
        let mut add = |name: &'static str, v: Option<String>| {
            if let Some(v) = v.filter(|v| !v.trim().is_empty()) {
                fields.push((name, v));
            }
        };
        add(container_field, item.container.as_deref().map(bib_escape));
        add("year", item.year.clone());
        add("volume", item.volume.clone());
        add("number", item.issue.clone());
        add("pages", pages(item, "--"));
        add(publisher_field, item.publisher.as_deref().map(bib_escape));
        add("doi", doi(item));
        add("url", item.url.clone());
        let _ = writeln!(out, "@{kind}{{{k},");
        let last = fields.len() - 1;
        for (i, (name, v)) in fields.iter().enumerate() {
            let _ = writeln!(
                out,
                "  {name} = {{{v}}}{}",
                if i == last { "" } else { "," }
            );
        }
        out.push_str("}\n\n");
    }
    out.trim_end().to_string() + "\n"
}

fn ris(items: &[Item], keys: &[String]) -> String {
    fn line(out: &mut String, tag: &str, v: &str) {
        let v = ep_text::squash(v);
        if !v.is_empty() {
            let _ = write!(out, "{tag}  - {v}\r\n");
        }
    }
    let mut out = String::new();
    for (item, k) in items.iter().zip(keys) {
        let ty = match item.kind {
            Kind::Article => "JOUR",
            Kind::Book => "BOOK",
            Kind::Chapter => "CHAP",
            Kind::Conference => "CPAPER",
            Kind::Thesis => "THES",
            Kind::Report => "RPRT",
            Kind::Web => "ELEC",
        };
        line(&mut out, "TY", ty);
        line(&mut out, "ID", k);
        for n in names(item) {
            line(&mut out, "AU", &n.family_given());
        }
        line(&mut out, "TI", &item.title);
        line(
            &mut out,
            "T2",
            item.container.as_deref().unwrap_or_default(),
        );
        line(&mut out, "PY", item.year.as_deref().unwrap_or_default());
        line(&mut out, "VL", item.volume.as_deref().unwrap_or_default());
        line(&mut out, "IS", item.issue.as_deref().unwrap_or_default());
        if let Some(p) = pages(item, "-") {
            let (sp, ep) = p.split_once('-').unwrap_or((&p, ""));
            line(&mut out, "SP", sp);
            line(&mut out, "EP", ep);
        }
        line(
            &mut out,
            "PB",
            item.publisher.as_deref().unwrap_or_default(),
        );
        line(&mut out, "DO", &doi(item).unwrap_or_default());
        line(&mut out, "UR", item.url.as_deref().unwrap_or_default());
        out.push_str("ER  - \r\n\r\n");
    }
    out.trim_end().to_string() + "\r\n"
}

fn csl_json(items: &[Item], keys: &[String]) -> String {
    let list: Vec<Value> = items
        .iter()
        .zip(keys)
        .map(|(item, k)| {
            let mut m = Map::new();
            m.insert("id".into(), json!(k));
            let ty = match item.kind {
                Kind::Article => "article-journal",
                Kind::Book => "book",
                Kind::Chapter => "chapter",
                Kind::Conference => "paper-conference",
                Kind::Thesis => "thesis",
                Kind::Report => "report",
                Kind::Web => "webpage",
            };
            m.insert("type".into(), json!(ty));
            m.insert("title".into(), json!(item.title.trim()));
            let authors: Vec<Value> = names(item)
                .iter()
                .map(|n| {
                    if n.literal || n.given.is_empty() {
                        json!({ "literal": n.family })
                    } else {
                        json!({ "family": n.family, "given": n.given })
                    }
                })
                .collect();
            if !authors.is_empty() {
                m.insert("author".into(), Value::Array(authors));
            }
            if let Some(y) = item
                .year
                .as_deref()
                .and_then(|y| y.get(..4))
                .and_then(|y| y.parse::<i64>().ok())
            {
                m.insert("issued".into(), json!({ "date-parts": [[y]] }));
            }
            let mut put = |name: &str, v: Option<String>| {
                if let Some(v) = v.filter(|v| !v.trim().is_empty()) {
                    m.insert(name.into(), json!(v));
                }
            };
            put("container-title", item.container.clone());
            put("volume", item.volume.clone());
            put("issue", item.issue.clone());
            put("page", pages(item, "-"));
            put("publisher", item.publisher.clone());
            put("DOI", doi(item));
            put("URL", item.url.clone());
            Value::Object(m)
        })
        .collect();
    serde_json::to_string_pretty(&list).unwrap_or_default() + "\n"
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn endnote(items: &[Item], keys: &[String]) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xml><records>\n");
    for (item, k) in items.iter().zip(keys) {
        let (number, name) = match item.kind {
            Kind::Article => (17, "Journal Article"),
            Kind::Book => (6, "Book"),
            Kind::Chapter => (5, "Book Section"),
            Kind::Conference => (10, "Conference Proceedings"),
            Kind::Thesis => (32, "Thesis"),
            Kind::Report => (27, "Report"),
            Kind::Web => (12, "Web Page"),
        };
        let _ = write!(
            out,
            "<record><ref-type name=\"{name}\">{number}</ref-type><label>{}</label>",
            xml(k)
        );
        let authors = names(item);
        if !authors.is_empty() {
            out.push_str("<contributors><authors>");
            for n in &authors {
                let _ = write!(out, "<author>{}</author>", xml(&n.family_given()));
            }
            out.push_str("</authors></contributors>");
        }
        let _ = write!(out, "<titles><title>{}</title>", xml(item.title.trim()));
        if let Some(c) = &item.container {
            let _ = write!(out, "<secondary-title>{}</secondary-title>", xml(c));
        }
        out.push_str("</titles>");
        if let (Kind::Article, Some(c)) = (item.kind, &item.container) {
            let _ = write!(
                out,
                "<periodical><full-title>{}</full-title></periodical>",
                xml(c)
            );
        }
        let mut tag = |t: &str, v: Option<String>| {
            if let Some(v) = v.filter(|v| !v.trim().is_empty()) {
                let _ = write!(out, "<{t}>{}</{t}>", xml(&v));
            }
        };
        tag("pages", pages(item, "-"));
        tag("volume", item.volume.clone());
        tag("number", item.issue.clone());
        tag("publisher", item.publisher.clone());
        if let Some(y) = &item.year {
            let _ = write!(out, "<dates><year>{}</year></dates>", xml(y));
        }
        if let Some(d) = doi(item) {
            let _ = write!(
                out,
                "<electronic-resource-num>{}</electronic-resource-num>",
                xml(&d)
            );
        }
        if let Some(u) = &item.url {
            let _ = write!(
                out,
                "<urls><related-urls><url>{}</url></related-urls></urls>",
                xml(u)
            );
        }
        out.push_str("</record>\n");
    }
    out.push_str("</records></xml>\n");
    out
}

/// `items` as a reference file in `format`.
#[must_use]
pub fn export(items: &[Item], format: Format) -> Exported {
    let keys = keys(items);
    let (text, extension) = match format {
        Format::Bibtex => (bibtex(items, &keys), "bib"),
        Format::Ris => (ris(items, &keys), "ris"),
        Format::CslJson => (csl_json(items, &keys), "json"),
        Format::EndnoteXml => (endnote(items, &keys), "xml"),
    };
    Exported {
        text,
        extension: extension.into(),
        keys,
    }
}
