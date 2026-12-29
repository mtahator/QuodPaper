//! Passages, locating quotes and hybrid search over real documents (KNO.2–4), without a model.
//! `EP_UPDATE_SNAPSHOT=1` rewrites `tests/passages-snapshot.json`.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{MANUAL, REPORT, lib, lib_with, no_model};
use ep_knowledge::contract::{
    IndexInfo, Located, Passage, PassageKind, PassageResults, PassageVectors,
};
use ep_knowledge_core::index::{HashEmbedder, hash_vector};
use serde_json::{Value, json};

/// Searches of a paper under way, and the most there were at once.
static OPEN: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);
const SLOW: Duration = Duration::from_secs(1);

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

/// Every paper takes a second to look through; three take little more than one.
#[tokio::test]
async fn places_are_looked_for_side_by_side() {
    #[allow(clippy::needless_pass_by_value)] // the shape of `Instead`
    fn slow(i: Value) -> Value {
        assert_eq!(i["papers"].as_array().unwrap().len(), 1);
        let now = OPEN.fetch_add(1, Ordering::SeqCst) + 1;
        MOST.fetch_max(now, Ordering::SeqCst);
        std::thread::sleep(SLOW);
        OPEN.fetch_sub(1, Ordering::SeqCst);
        json!({ "hits": [], "counts": [], "truncated": false, "elapsed_us": 0 })
    }
    let files = [MANUAL, REPORT, "fixtures/documents/brochure.pdf"];
    let instead = vec![("document.search", slow as fn(Value) -> Value)];
    let Some(l) = lib_with(&files, no_model(), &instead).await else {
        return;
    };
    common::digested(&l).await;
    let mut sub = l.bus.events().subscribe("knowledge.finding");
    let started = std::time::Instant::now();
    let ask = json!({ "question": "garden, coffee grinder or bakery", "stream": { "id": "f" } });
    let r = l.ok("knowledge.find", ask).await;
    let took = started.elapsed();
    assert_eq!(r["related"].as_array().unwrap().len(), 3, "{r}");
    assert_eq!(MOST.load(Ordering::SeqCst), 3);
    assert!(took < SLOW * 2, "{took:?}");
    // The papers are sent before any of them is looked through.
    let ep_bus::Recv::Event(first) = sub.recv().await else {
        panic!("nothing was sent");
    };
    assert_eq!(first.data["result"]["related"].as_array().unwrap().len(), 3);
    assert_eq!(first.data["result"]["places"], json!([]));
}

static MOST_HITS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// In a large library most papers have nothing to do with the question: few passages are read of them.
#[tokio::test]
async fn few_passages_are_read_of_a_paper_nothing_speaks_for() {
    #[allow(clippy::needless_pass_by_value)] // the shape of `Instead`
    fn asked(i: Value) -> Value {
        let most = i["limits"]["max_hits"].as_u64().unwrap();
        MOST_HITS.lock().unwrap().push(most);
        json!({ "hits": [], "counts": [], "truncated": false, "elapsed_us": 0 })
    }
    let instead = vec![("document.search", asked as fn(Value) -> Value)];
    let Some(l) = lib_with(&[MANUAL, REPORT], no_model(), &instead).await else {
        return;
    };
    common::digested(&l).await;
    let r = l
        .ok("knowledge.find", json!({ "question": "bakery" }))
        .await;
    assert_eq!(r["related"].as_array().unwrap().len(), 1, "{r}");
    // The bakery's report in full, the manual with a few.
    assert_eq!(*MOST_HITS.lock().unwrap(), [300, 12]);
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

/// Letters printed as one shape that the font does not name are written out in the passages, and a
/// quote with them is found where it stands (plan 0.3.2, point 21).
#[tokio::test]
async fn letters_printed_as_one_shape_are_read_and_found() {
    let Some(mut l) = lib(&[], no_model()).await else {
        return;
    };
    // \\002 is ffi, \\003 is fi, \\004 is fl.
    let printed = [
        "The e\\002cacy of the pumps was measured in a \\003eld of wheat over two dry summers.",
        "An e\\002cient valve kept the \\004ow steady, and the \\003rst pump used less power.",
        "The di\\002culty was to de\\003ne what a signi\\003cant loss of water is for a farm.",
    ];
    let body = printed.map(str::to_owned).to_vec();
    l.add_made_up("pumps.pdf", &[body]).await;
    let of = json!({ "paper": l.ids[0] });
    l.ok("knowledge.index_paper", of.clone()).await;
    let ps: Vec<Passage> = serde_json::from_value(l.ok("knowledge.passages", of).await).unwrap();
    let text: Vec<&str> = ps.iter().map(|p| p.text.as_str()).collect();
    let text = text.join(" ");
    for said in [
        "The efficacy of the pumps was measured in a field of wheat over two dry summers.",
        "An efficient valve kept the flow steady, and the first pump used less power.",
        "The difficulty was to define what a significant loss of water is for a farm.",
    ] {
        assert!(text.contains(said), "{said}: {text}");
        let ask = json!({ "paper": l.ids[0], "quote": said });
        let at: Located = serde_json::from_value(l.ok("knowledge.locate", ask).await).unwrap();
        assert!(at.exact && !at.quads.is_empty(), "{at:?}");
    }
    let found = l
        .ok("knowledge.search", json!({ "query": "efficacy" }))
        .await;
    assert!(found.to_string().contains("efficacy"), "{found}");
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
    // Another engine gets them with their model and the very text each was made of.
    let there: PassageVectors = serde_json::from_value(
        l.ok("knowledge.passage_vectors", json!({ "paper": l.ids[0] }))
            .await,
    )
    .unwrap();
    assert_eq!(there.model.as_deref(), Some("hash-128"));
    assert_ne!(there.vectors.len(), 0);
    for x in there.vectors.iter().take(5) {
        let made = hash_vector(&x.text, 128);
        let off = made.iter().zip(&x.vector).map(|(a, b)| (a - b).abs());
        assert!(off.fold(0.0_f32, f32::max) < 1e-3, "{}", x.text);
    }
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
    // An equation ends with its number.
    let number = text.trim_end().rsplit_once(" (").map_or("", |x| x.1);
    let equation = number
        .strip_suffix(')')
        .is_some_and(|n| n.len() <= 5 && n.starts_with(|c: char| c.is_ascii_digit()));
    equation
        || text
            .trim_end()
            .trim_end_matches(|c: char| c.is_ascii_digit() || " ,[])\"'”’»".contains(c))
            .ends_with(['.', '?', '!', ':', ';', '。'])
}

/// Whether a text ends with the cells of a table right after its caption, and the next begins anew:
/// the table was not found as one, but no sentence is cut.
fn ends_with_cells(text: &str, next: &str) -> bool {
    let caption = text.rfind("Table ").map_or("", |i| &text[i + 6..]);
    let number = caption.split(' ').next().unwrap_or("");
    number.ends_with(':')
        && number.contains(|c: char| c.is_ascii_digit())
        && !caption.contains(". ")
        && next.starts_with(char::is_uppercase)
}

/// Passages keep their meaning whole, counted over sample papers so that it cannot grow worse unseen
/// (`docs/design/smart-passages-2026-12-23.md`): few stop in the middle of a sentence, each part of a
/// table knows its caption or header, and none is longer than the search model reads.
/// `EP_PASSAGES=<file>` writes the passages of every paper there, or of those
/// named in `EP_ONLY`, and checks nothing; with `EP_MODELS_DIR` they are prepared first.
#[tokio::test]
async fn passages_keep_their_meaning_whole() {
    let write = std::env::var_os("EP_PASSAGES");
    // Papers and the most bad ends allowed.
    let mut papers: Vec<(String, usize)> = [
        "arxiv-1909.13129v1",
        "arxiv-2111.12066v2",
        "natcomm-s41467-020-19578-z",
        "plos-pone-0232683",
    ]
    .map(|n| (n.to_string(), 0))
    .to_vec();
    if write.is_some() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        papers = std::fs::read_dir(root.join(".fixtures/papers"))
            .unwrap()
            .flatten()
            .filter_map(|f| {
                let name = f.file_name().to_string_lossy().into_owned();
                Some((name.strip_suffix(".pdf")?.to_string(), usize::MAX))
            })
            .filter(|(n, _)| {
                std::env::var("EP_ONLY").is_ok_and(|o| n.contains(&o))
                    || std::env::var_os("EP_ONLY").is_none()
            })
            .collect();
        papers.sort();
    }
    let mut all = vec![];
    for (name, most) in papers {
        let file = format!(".fixtures/papers/{name}.pdf");
        let Some(l) = lib(&[&file], no_model()).await else {
            continue;
        };
        if write.is_some() && std::env::var_os("EP_MODELS_DIR").is_some() {
            // Prepared, as after it is opened in the Reader.
            let all = json!({ "limit": 1, "offset": 0, "sort": "added" });
            let p = l.ok("workspace.list_papers", all).await;
            let file = json!({ "file": p[0]["file"] });
            l.ok("document.prepare", file.clone()).await;
            loop {
                let state = l.ok("document.preparation", file.clone()).await;
                let stages = state["stages"].as_array().unwrap();
                if stages
                    .iter()
                    .all(|s| s["status"] != "pending" && s["status"] != "running")
                {
                    println!("{name}: {stages:?}");
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
        }
        let ps = passages(
            l.ok("knowledge.passages", json!({ "paper": l.ids[0] }))
                .await,
        );
        let bad: Vec<String> = ps
            .windows(2)
            .filter(|w| {
                w[0].section == w[1].section
                    && !w[0].table
                    && !ends_whole(&w[0].text)
                    && !ends_with_cells(&w[0].text, &w[1].text)
            })
            .map(|w| {
                let end: Vec<char> = w[0].text.chars().rev().take(90).collect();
                let end: String = end.into_iter().rev().collect();
                let next: String = w[1].text.chars().take(90).collect();
                format!("{name} {:?}: …{end} | {next}…", w[0].pages)
            })
            .collect();
        if write.is_none() {
            assert!(bad.len() <= most, "{} > {most}: {bad:#?}", bad.len());
            for p in &ps {
                let n = ep_knowledge_core::passage::tokens(&p.read());
                assert!(n <= 512, "{name} {:?}: {n} tokens", p.pages);
            }
        }
        all.push(json!({ "paper": name, "bad": bad, "passages": ps }));
    }
    if let Some(to) = write {
        std::fs::write(to, json!(all).to_string()).unwrap();
    }
}

#[tokio::test]
async fn a_removed_paper_is_not_found_and_a_restored_one_is() {
    let Some(l) = lib(&[MANUAL, REPORT], no_model()).await else {
        return;
    };
    for id in &l.ids {
        l.ok("knowledge.index_paper", json!({ "paper": id })).await;
    }
    let found = async |l: &common::Lib| -> Vec<String> {
        let r: PassageResults = serde_json::from_value(
            l.ok(
                "knowledge.search",
                json!({ "query": "clean the grinder burrs", "limit": 50 }),
            )
            .await,
        )
        .unwrap();
        r.hits.iter().map(|h| h.passage.paper.to_string()).collect()
    };
    assert!(found(&l).await.contains(&l.ids[0]));
    l.ok("workspace.remove_papers", json!({ "ids": [l.ids[0]] }))
        .await;
    assert!(!found(&l).await.contains(&l.ids[0]));
    l.ok("workspace.restore_papers", json!({ "ids": [l.ids[0]] }))
        .await;
    assert!(found(&l).await.contains(&l.ids[0]));
}
