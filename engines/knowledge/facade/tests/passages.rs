//! Passages, locating quotes and hybrid search over real documents (KNO.2–4), without a model.
//! `EP_UPDATE_SNAPSHOT=1` rewrites `tests/passages-snapshot.json`.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

mod common;

use std::sync::Arc;

use common::{MANUAL, REPORT, lib, no_model};
use ep_knowledge::contract::{IndexInfo, Located, Passage, PassageKind, PassageResults};
use ep_knowledge_core::index::HashEmbedder;
use serde_json::{Value, json};

fn passages(v: Value) -> Vec<Passage> {
    serde_json::from_value(v).unwrap()
}

#[tokio::test]
async fn every_passage_is_located_and_snapshotted() {
    let Some(l) = lib(&[MANUAL, REPORT], no_model()).await else {
        return;
    };
    let mut snapshot = serde_json::Map::new();
    for (n, name) in ["manual", "report"].iter().enumerate() {
        let ps = passages(
            l.ok("knowledge.passages", json!({ "paper": l.ids[n] }))
                .await,
        );
        assert!(ps.len() >= 2, "{name}: {}", ps.len());
        for p in &ps {
            assert!(!p.quads.is_empty(), "{name}: passage {} has no place", p.n);
            assert!(
                p.quads
                    .iter()
                    .all(|q| q.page >= p.pages[0] && q.page <= p.pages[1])
            );
            assert!(p.text.chars().count() <= 1400, "{name}: {}", p.text.len());
        }
        // Each passage's own words lead back to its first page.
        for p in ps.iter().step_by(3) {
            let quote: String = p
                .text
                .split_whitespace()
                .take(14)
                .collect::<Vec<_>>()
                .join(" ");
            let at: Option<Located> = serde_json::from_value(
                l.ok(
                    "knowledge.locate",
                    json!({ "paper": l.ids[n], "quote": quote, "page": p.pages[0] }),
                )
                .await,
            )
            .unwrap();
            let at = at.unwrap_or_else(|| panic!("{name}: not located: {quote}"));
            assert!(at.exact, "{name}: {quote}");
            assert_eq!(at.page, p.pages[0], "{name}: {quote}");
        }
        snapshot.insert(
            (*name).to_string(),
            json!(
                ps.iter()
                    .map(|p| json!({
                        "section": p.section_title,
                        "kind": p.kind,
                        "pages": p.pages,
                        "start": p.text.split_whitespace().take(8).collect::<Vec<_>>().join(" "),
                        "lines": p.quads.len(),
                    }))
                    .collect::<Vec<_>>()
            ),
        );
    }
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/passages-snapshot.json");
    let got = Value::Object(snapshot);
    if std::env::var_os("EP_UPDATE_SNAPSHOT").is_some() || !path.exists() {
        std::fs::write(&path, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
        return;
    }
    let want: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        got, want,
        "passages changed: look, then EP_UPDATE_SNAPSHOT=1"
    );
}

#[tokio::test]
async fn a_quote_changed_by_a_line_break_or_a_word_is_still_found() {
    let Some(l) = lib(&[MANUAL], no_model()).await else {
        return;
    };
    let ps = passages(
        l.ok("knowledge.passages", json!({ "paper": l.ids[0] }))
            .await,
    );
    let p = ps
        .iter()
        .find(|p| p.text.split_whitespace().count() > 30)
        .unwrap();
    let words: Vec<&str> = p.text.split_whitespace().take(25).collect();
    // Upper case, a word hyphenated across a line, one word changed.
    let mut changed: Vec<String> = words.iter().map(|w| w.to_uppercase()).collect();
    let long = changed.iter().position(|w| w.len() > 7).unwrap_or(3);
    let w = changed[long].clone();
    changed[long] = format!("{}-\n{}", &w[..3], &w[3..]);
    changed[20] = "zebra".into();
    let at: Located = serde_json::from_value(
        l.ok(
            "knowledge.locate",
            json!({ "paper": l.ids[0], "quote": changed.join(" ") }),
        )
        .await,
    )
    .unwrap();
    assert!(!at.exact && at.score >= 0.85, "{at:?}");
    assert_eq!(at.page, p.pages[0]);
    let none = l
        .ok("knowledge.locate", json!({ "paper": l.ids[0], "quote": "penguins migrate across frozen oceans every winter" }))
        .await;
    assert!(none.is_null());
}

#[tokio::test]
async fn words_find_passages_in_the_scope_asked() {
    let Some(l) = lib(&[MANUAL, REPORT], no_model()).await else {
        return;
    };
    for id in &l.ids {
        let i: IndexInfo =
            serde_json::from_value(l.ok("knowledge.index_paper", json!({ "paper": id })).await)
                .unwrap();
        assert!(i.passages > 0 && i.vectors == 0 && i.embedder.is_none());
    }
    // A word of the manual's second passage.
    let ps = passages(
        l.ok("knowledge.passages", json!({ "paper": l.ids[0] }))
            .await,
    );
    let word = ps[1]
        .text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 7)
        .max_by_key(|w| w.len())
        .unwrap()
        .to_string();
    let r: PassageResults =
        serde_json::from_value(l.ok("knowledge.search", json!({ "query": word })).await).unwrap();
    assert!(!r.used_vectors);
    assert!(!r.hits.is_empty(), "{word}");
    assert!(
        r.hits[0]
            .passage
            .text
            .to_lowercase()
            .contains(&word.to_lowercase())
    );
    assert!(r.hits[0].score > 0.0 && r.hits[0].score <= 1.0);
    assert!(r.hits.iter().all(|h| h.terms.iter().all(|t| !t.is_empty())));
    // Only the report.
    let r: PassageResults = serde_json::from_value(
        l.ok(
            "knowledge.search",
            json!({ "query": word, "scope": { "papers": [l.ids[1]] } }),
        )
        .await,
    )
    .unwrap();
    assert!(
        r.hits
            .iter()
            .all(|h| h.passage.paper.to_string() == l.ids[1])
    );
    // Kinds.
    let r: PassageResults = serde_json::from_value(
        l.ok(
            "knowledge.search",
            json!({ "query": word, "kinds": ["definition"] }),
        )
        .await,
    )
    .unwrap();
    assert!(
        r.hits
            .iter()
            .all(|h| h.passage.kind == PassageKind::Definition)
    );
    let status = l.ok("knowledge.index_status", json!({})).await;
    assert_eq!(status.as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn with_an_embedder_meaning_is_searched_too_and_the_index_is_kept() {
    let Some(l) = lib(&[MANUAL], no_model()).await else {
        return;
    };
    l.knowledge
        .use_embedder(Arc::new(HashEmbedder { dim: 128 }));
    let i: IndexInfo = serde_json::from_value(
        l.ok("knowledge.index_paper", json!({ "paper": l.ids[0] }))
            .await,
    )
    .unwrap();
    assert_eq!(i.vectors, i.passages);
    assert_eq!(i.embedder.as_deref(), Some("hash-128"));
    let ps = passages(
        l.ok("knowledge.passages", json!({ "paper": l.ids[0] }))
            .await,
    );
    let query: String = ps[2]
        .text
        .split_whitespace()
        .take(12)
        .collect::<Vec<_>>()
        .join(" ");
    let r: PassageResults =
        serde_json::from_value(l.ok("knowledge.search", json!({ "query": query })).await).unwrap();
    assert!(r.used_vectors);
    assert!(r.hits.iter().take(3).any(|h| h.passage.n == 2), "{query}");
    assert!(r.hits[0].vector_rank.is_some());
    // Opened again by new engines: nothing is made again.
    let l2 = l.again(&no_model());
    l2.knowledge
        .use_embedder(Arc::new(HashEmbedder { dim: 128 }));
    let again: IndexInfo = serde_json::from_value(
        l2.ok("knowledge.index_paper", json!({ "paper": l.ids[0] }))
            .await,
    )
    .unwrap();
    assert_eq!(again.made_ms, i.made_ms);
    let r2: PassageResults =
        serde_json::from_value(l2.ok("knowledge.search", json!({ "query": query })).await).unwrap();
    assert!(r2.used_vectors && r2.hits[0].passage.id == r.hits[0].passage.id);
}

/// GCB Bioenergy's bookmarks list only "Abstract" and "Acknowledgments"; its numbered headings
/// ("1 | INTRODUCTION", "2 | METHODS"…) are the sections, so a question can go to the right one.
#[tokio::test]
async fn a_paper_with_two_bookmarks_is_split_by_its_printed_headings() {
    let Some(l) = lib(&[".fixtures/papers/gcbb-13013.pdf"], no_model()).await else {
        return;
    };
    let ps = passages(
        l.ok("knowledge.passages", json!({ "paper": l.ids[0] }))
            .await,
    );
    if std::env::var_os("EP_DEBUG").is_some() {
        let item = l.ok("workspace.get_paper", json!({ "id": l.ids[0] })).await;
        let c = l
            .ok("document.contents", json!({ "file": item["file"] }))
            .await;
        for s in c["sections"].as_array().unwrap() {
            eprintln!("contents: {}", s["title"]);
        }
    }
    let mut seen: Vec<(String, String, u32)> = vec![];
    for p in &ps {
        let role = serde_json::to_value(p.role)
            .unwrap()
            .as_str()
            .unwrap_or("")
            .to_string();
        if seen.last().is_none_or(|s| s.0 != p.section_title) {
            seen.push((p.section_title.clone(), role, p.pages[0]));
        }
    }
    let has = |role: &str| seen.iter().any(|s| s.1 == role);
    assert!(
        has("introduction") && has("method") && has("results"),
        "{seen:#?}"
    );
    assert!(seen.len() >= 6, "{seen:#?}");
}

/// With an embedding model in Inference, passages get vectors through `inference.embed` (as
/// passages, a search as a query) and search is by words and meaning; when it fails, search goes
/// on by words alone (plan 2026-12-12 B1).
#[tokio::test]
async fn the_embedding_model_of_inference_gives_vectors_and_its_failure_leaves_words() {
    use ep_knowledge_core::index::Embedder;
    let inference = ep_inference::Inference::with_backend(Arc::new(ep_inference::Replay::new()));
    let hash = HashEmbedder { dim: 64 };
    let kinds = Arc::new(std::sync::Mutex::new(vec![]));
    let seen_kinds = kinds.clone();
    let fail = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let failing = fail.clone();
    inference.use_embeddings(
        "e5-small-v2-q8_0",
        Arc::new(move |texts: &[String]| {
            if failing.load(std::sync::atomic::Ordering::SeqCst) {
                return Err("the model stopped".into());
            }
            seen_kinds.lock().unwrap().extend(
                texts
                    .iter()
                    .map(|s| s.split(':').next().unwrap_or("").to_string()),
            );
            // Without the family words, so a search finds its passage's vector.
            let bare: Vec<String> = texts
                .iter()
                .map(|s| s.split_once(": ").map_or(s.as_str(), |x| x.1).to_string())
                .collect();
            hash.embed(&bare)
        }),
    );
    let Some(l) = lib(&[MANUAL], inference.clone()).await else {
        return;
    };
    let i: IndexInfo = serde_json::from_value(
        l.ok("knowledge.index_paper", json!({ "paper": l.ids[0] }))
            .await,
    )
    .unwrap();
    assert_eq!(i.vectors, i.passages);
    assert_eq!(i.embedder.as_deref(), Some("e5-small-v2-q8_0"));
    let ps = passages(
        l.ok("knowledge.passages", json!({ "paper": l.ids[0] }))
            .await,
    );
    let query: String = ps[2]
        .text
        .split_whitespace()
        .take(12)
        .collect::<Vec<_>>()
        .join(" ");
    let r: PassageResults =
        serde_json::from_value(l.ok("knowledge.search", json!({ "query": query })).await).unwrap();
    assert!(r.used_vectors);
    assert!(r.hits.iter().take(3).any(|h| h.passage.n == 2), "{query}");
    let seen = kinds.lock().unwrap().clone();
    assert!(
        seen.iter().any(|k| k == "passage") && seen.last().map(String::as_str) == Some("query")
    );
    // The model fails: words alone, no error.
    fail.store(true, std::sync::atomic::Ordering::SeqCst);
    let r: PassageResults =
        serde_json::from_value(l.ok("knowledge.search", json!({ "query": query })).await).unwrap();
    assert!(!r.used_vectors);
    assert!(r.hits.iter().take(3).any(|h| h.passage.n == 2));
}

/// Whether a text ends where a sentence can: at a stop, with closing marks or note numbers after it.
fn ends_whole(text: &str) -> bool {
    text.trim_end()
        .trim_end_matches(|c: char| c.is_ascii_digit() || " ,[])\"'”’»".contains(c))
        .ends_with(['.', '?', '!', ':', ';', '。'])
}

/// How many passages stop in the middle of a sentence, a table or code, though their section goes
/// on: counted over the sample papers, so that it cannot grow unseen
/// (`docs/design/smart-passages-2026-12-23.md`). `EP_PASSAGES=<file>` writes what was counted.
#[tokio::test]
async fn few_passages_stop_in_the_middle_of_a_sentence() {
    // Papers and the most bad ends allowed: the six are the ends of tables.
    let papers = [
        ("arxiv-1909.13129v1", 0),
        ("arxiv-2111.12066v2", 0),
        ("natcomm-s41467-020-19578-z", 0),
        ("plos-pone-0232683", 6),
    ];
    let mut all = vec![];
    for (name, most) in papers {
        let file = format!(".fixtures/papers/{name}.pdf");
        let Some(l) = lib(&[&file], no_model()).await else {
            continue;
        };
        let ps = passages(
            l.ok("knowledge.passages", json!({ "paper": l.ids[0] }))
                .await,
        );
        let bad: Vec<String> = ps
            .windows(2)
            .filter(|w| w[0].section == w[1].section && !ends_whole(&w[0].text))
            .map(|w| {
                let end: Vec<char> = w[0].text.chars().rev().take(90).collect();
                let end: String = end.into_iter().rev().collect();
                let next: String = w[1].text.chars().take(90).collect();
                format!("{name} {:?}: …{end} | {next}…", w[0].pages)
            })
            .collect();
        if std::env::var_os("EP_PASSAGES").is_none() {
            assert!(bad.len() <= most, "{} > {most}: {bad:#?}", bad.len());
        }
        all.push(json!({ "paper": name, "bad": bad, "passages": ps }));
    }
    if let Some(to) = std::env::var_os("EP_PASSAGES") {
        std::fs::write(to, json!(all).to_string()).unwrap();
    }
}
