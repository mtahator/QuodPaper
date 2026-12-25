//! The golden chat set (P0.C.3, `fixtures/golden/chat/questions.toml`).
//! Always: every golden passage is located on its page, and the answering page is among the first
//! ten passages found for the question (recall@10, words only). With the real model
//! (`EP_LLM_DIR`, `--ignored`): answers cite the answering page; unanswerable questions say so.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::cast_precision_loss,
    clippy::missing_panics_doc
)]

mod common;

use std::collections::BTreeMap;

use common::{lib, no_model, root};
use ep_knowledge::contract::{Located, PassageResults};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
pub struct Least {
    pub located: f32,
    pub recall10: f32,
    pub cites_page: f32,
    pub cannot_answer: f32,
}

#[derive(Deserialize, Clone)]
pub struct Case {
    pub paper: String,
    pub q: String,
    #[serde(default)]
    pub page: u32,
    #[serde(default)]
    pub passage: String,
    #[serde(default)]
    pub expect: Vec<String>,
    #[serde(default = "yes")]
    pub answerable: bool,
    /// Other pages that answer it too.
    #[serde(default)]
    pub also: Vec<u32>,
    /// "facts" or "understanding".
    #[serde(default)]
    pub mode: Option<String>,
}

impl Case {
    fn answered_on(&self, page: u32) -> bool {
        page == self.page || self.also.contains(&page)
    }
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
pub struct Golden {
    pub least: Least,
    pub case: Vec<Case>,
    /// Questions that ask two things.
    #[serde(default)]
    pub two: Vec<Two>,
}

/// A question of two halves, with words of the answer to each.
#[derive(Deserialize, Clone)]
pub struct Two {
    pub paper: String,
    pub q: String,
    pub expect: Vec<String>,
}

#[must_use]
pub fn golden() -> Golden {
    let t = std::fs::read_to_string(root().join("fixtures/golden/chat/questions.toml")).unwrap();
    toml::from_str(&t).unwrap()
}

#[test]
fn the_set_is_big_enough_and_well_formed() {
    let g = golden();
    assert!(g.case.len() >= 50, "{}", g.case.len());
    let unanswerable = g.case.iter().filter(|c| !c.answerable).count();
    assert!(unanswerable >= 5);
    assert_eq!(g.two.len(), 6);
    for t in &g.two {
        assert_eq!(ep_knowledge_core::plan::parts(&t.q).len(), 2, "{}", t.q);
        assert_eq!(t.expect.len(), 2);
    }
    for c in g.case.iter().filter(|c| c.answerable) {
        assert!(
            c.page > 0 && !c.passage.is_empty() && !c.expect.is_empty(),
            "{}",
            c.q
        );
    }
}

/// Ten questions to a library of ten papers (`fixtures/golden/find.toml`), by words alone.
#[tokio::test]
async fn the_right_paper_first() {
    #[derive(Deserialize)]
    struct Asked {
        paper: String,
        q: String,
    }
    #[derive(Deserialize)]
    struct Set {
        least: usize,
        case: Vec<Asked>,
    }
    let t = std::fs::read_to_string(root().join("fixtures/golden/find.toml")).unwrap();
    let set: Set = toml::from_str(&t).unwrap();
    assert_eq!(set.case.len(), 10);
    let paths: Vec<String> = set
        .case
        .iter()
        .map(|c| format!(".fixtures/papers/{}", c.paper))
        .collect();
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    let Some(l) = lib(&refs, no_model()).await else {
        return;
    };
    common::digested(&l).await;
    let mut right = 0;
    for (c, id) in set.case.iter().zip(&l.ids) {
        let r = l.ok("knowledge.find", json!({ "question": c.q })).await;
        let first = r["related"][0]["paper"].as_str().unwrap_or_default();
        if first == id {
            right += 1;
        } else {
            let n = l.ids.iter().position(|i| i == first);
            eprintln!(
                "{}: {:?} came first — {}",
                c.paper,
                n.map(|n| &set.case[n].paper),
                c.q
            );
        }
    }
    assert!(right >= set.least, "{right} of 10 right first");
}

#[tokio::test]
async fn golden_passages_are_located_and_found() {
    let g = golden();
    let files: Vec<String> = {
        let mut f: Vec<String> = g.case.iter().map(|c| c.paper.clone()).collect();
        f.sort();
        f.dedup();
        f
    };
    let paths: Vec<String> = files
        .iter()
        .map(|f| format!(".fixtures/papers/{f}"))
        .collect();
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    let Some(l) = lib(&refs, no_model()).await else {
        return;
    };
    let id: BTreeMap<&str, &str> = files
        .iter()
        .map(String::as_str)
        .zip(l.ids.iter().map(String::as_str))
        .collect();
    let (mut located, mut found, mut n) = (0usize, 0usize, 0usize);
    for c in g.case.iter().filter(|c| c.answerable) {
        n += 1;
        let paper = id[c.paper.as_str()];
        let at: Option<Located> = serde_json::from_value(
            l.ok(
                "knowledge.locate",
                json!({ "paper": paper, "quote": c.passage, "page": c.page }),
            )
            .await,
        )
        .unwrap();
        match at {
            Some(a) if a.page == c.page => located += 1,
            other => eprintln!(
                "not located on p{}: {:?} — {}",
                c.page,
                other.map(|a| a.page),
                c.passage
            ),
        }
        let r: PassageResults = serde_json::from_value(
            l.ok(
                "knowledge.search",
                json!({ "query": c.q, "scope": { "papers": [paper] }, "limit": 10 }),
            )
            .await,
        )
        .unwrap();
        if r.hits
            .iter()
            .any(|h| (h.passage.pages[0]..=h.passage.pages[1]).any(|p| c.answered_on(p)))
        {
            found += 1;
        } else {
            eprintln!("not in the first 10: {}", c.q);
        }
    }
    let located = located as f32 / n as f32;
    let recall = found as f32 / n as f32;
    eprintln!("golden chat: located {located:.2}, recall@10 {recall:.2} ({n} questions)");
    assert!(located >= g.least.located, "located {located:.2}");
    assert!(recall >= g.least.recall10, "recall@10 {recall:.2}");
}

/// `EP_LLM_DIR=… cargo test -p ep-knowledge --release --test golden_chat -- --ignored --nocapture`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the real model (EP_LLM_DIR)"]
async fn golden_answers_with_the_real_model() {
    use ep_knowledge::contract::{ChatTurn, TurnStatus};
    let g = golden();
    let Some(model) = common::real_model() else {
        return;
    };
    let mut files: Vec<String> = g.case.iter().map(|c| c.paper.clone()).collect();
    files.sort();
    files.dedup();
    let paths: Vec<String> = files
        .iter()
        .map(|f| format!(".fixtures/papers/{f}"))
        .collect();
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    let Some(l) = lib(&refs, model).await else {
        return;
    };
    let id: BTreeMap<&str, &str> = files
        .iter()
        .map(String::as_str)
        .zip(l.ids.iter().map(String::as_str))
        .collect();
    let (mut cited, mut words, mut answerable, mut refused, mut not) = (0, 0, 0, 0, 0);
    // `EP_GOLDEN_PAPER=gcbb` asks only the questions of papers whose file names hold it.
    let only = std::env::var("EP_GOLDEN_PAPER").unwrap_or_default();
    for c in g.case.iter().filter(|c| c.paper.contains(&only)) {
        let t0 = std::time::Instant::now();
        let t: ChatTurn = serde_json::from_value(
            l.ok(
                "knowledge.paper_chat",
                json!({ "question": c.q, "scope": { "papers": [id[c.paper.as_str()]] }, "mode": c.mode.as_deref().unwrap_or("facts") }),
            )
            .await,
        )
        .unwrap();
        let ms = t0.elapsed().as_millis();
        if c.answerable {
            answerable += 1;
            let on_page = t.cites.iter().any(|x| c.answered_on(x.page));
            let low = t.answer.to_lowercase();
            let has = c
                .expect
                .iter()
                .all(|e| e.split('|').any(|a| low.contains(&a.to_lowercase())));
            cited += usize::from(on_page);
            words += usize::from(has);
            println!(
                "{} {} {ms} ms {:?} p{:?} — {} → {}",
                if on_page { "ok " } else { "MISS" },
                if has { "words" } else { "-----" },
                t.status,
                t.cites.iter().map(|x| x.page).collect::<Vec<_>>(),
                c.q,
                t.answer
            );
        } else {
            not += 1;
            let ok = t.status == TurnStatus::CannotAnswer;
            refused += usize::from(ok);
            println!(
                "{} {ms} ms {:?} — {} → {}",
                if ok { "ok  " } else { "MISS" },
                t.status,
                c.q,
                t.answer
            );
        }
    }
    let cites_page = cited as f32 / answerable as f32;
    let has_words = words as f32 / answerable as f32;
    let cannot = refused as f32 / not as f32;
    println!(
        "golden chat with the model: cites the page {cites_page:.2}, expected words {has_words:.2}, cannot answer {cannot:.2}"
    );
    assert!(
        cites_page >= g.least.cites_page,
        "cites the page {cites_page:.2}"
    );
    assert!(cannot >= g.least.cannot_answer, "cannot answer {cannot:.2}");
}

/// Six questions that ask two things: both halves are answered in at least five.
/// `EP_LLM_DIR=… cargo test -p ep-knowledge --release --test golden_chat two_part -- --ignored --nocapture`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the real model (EP_LLM_DIR)"]
async fn two_part_questions() {
    use ep_knowledge::contract::ChatTurn;
    let g = golden();
    let Some(model) = common::real_model() else {
        return;
    };
    let mut files: Vec<String> = g
        .two
        .iter()
        .map(|c| format!(".fixtures/papers/{}", c.paper))
        .collect();
    files.sort();
    files.dedup();
    let refs: Vec<&str> = files.iter().map(String::as_str).collect();
    let Some(l) = lib(&refs, model).await else {
        return;
    };
    let mut both = 0;
    for c in &g.two {
        let at = files.iter().position(|f| f.ends_with(&c.paper)).unwrap();
        let i = json!({ "question": c.q, "scope": { "papers": [l.ids[at]] } });
        let t: ChatTurn = serde_json::from_value(l.ok("knowledge.paper_chat", i).await).unwrap();
        let low = t.answer.to_lowercase();
        let has = |e: &String| e.split('|').any(|a| low.contains(a));
        let halves = c.expect.iter().filter(|e| has(e)).count();
        both += usize::from(halves == c.expect.len());
        println!("{halves}/2 {:?} — {} → {}", t.status, c.q, t.answer);
    }
    println!(
        "two-part questions: both halves in {both} of {}",
        g.two.len()
    );
    assert!(both + 1 >= g.two.len(), "{both}");
}

/// Recall@10 of the golden questions by words alone and by words and meaning (the embedding model
/// of `EP_LLM_DIR`), printed side by side (plan 2026-12-12 B1).
/// `EP_LLM_DIR=… cargo test -p ep-knowledge --release --test golden_chat golden_recall -- --ignored --nocapture`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the real embedding model (EP_LLM_DIR)"]
async fn golden_recall_by_words_and_by_meaning() {
    let g = golden();
    let Some(model) = common::real_model() else {
        return;
    };
    let mut files: Vec<String> = g.case.iter().map(|c| c.paper.clone()).collect();
    files.sort();
    files.dedup();
    let paths: Vec<String> = files
        .iter()
        .map(|f| format!(".fixtures/papers/{f}"))
        .collect();
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    let mut recalls = vec![];
    for inference in [no_model(), model] {
        let Some(l) = lib(&refs, inference).await else {
            return;
        };
        let id: BTreeMap<&str, &str> = files
            .iter()
            .map(String::as_str)
            .zip(l.ids.iter().map(String::as_str))
            .collect();
        let t0 = std::time::Instant::now();
        let (mut found, mut n, mut vectors) = (0usize, 0usize, false);
        for c in g.case.iter().filter(|c| c.answerable) {
            n += 1;
            let r: PassageResults = serde_json::from_value(
                l.ok(
                    "knowledge.search",
                    json!({ "query": c.q, "scope": { "papers": [id[c.paper.as_str()]] }, "limit": 10 }),
                )
                .await,
            )
            .unwrap();
            vectors |= r.used_vectors;
            if r.hits
                .iter()
                .any(|h| (h.passage.pages[0]..=h.passage.pages[1]).any(|p| c.answered_on(p)))
            {
                found += 1;
            }
        }
        let recall = found as f32 / n as f32;
        eprintln!(
            "golden recall@10 {}: {recall:.2} ({n} questions, {:?} with indexing)",
            if vectors {
                "words and meaning"
            } else {
                "words"
            },
            t0.elapsed()
        );
        recalls.push((vectors, recall));
    }
    assert!(recalls[1].0, "the embedding model was used");
    assert!(
        recalls[1].1 >= recalls[0].1 - 0.02,
        "meaning did not lower recall: {recalls:?}"
    );
}

/// Cells whose answer is in the paper: *Not stated* in at most one of ten.
/// `EP_LLM_DIR=… cargo test -p ep-knowledge --release --test golden_chat not_stated -- --ignored --nocapture`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the real model (EP_LLM_DIR)"]
async fn not_stated_is_looked_at_once_more() {
    let g = golden();
    let Some(model) = common::real_model() else {
        return;
    };
    let cases: Vec<&Case> = g
        .case
        .iter()
        .filter(|c| c.answerable && c.mode.as_deref() != Some("understanding"))
        .collect();
    let mut files: Vec<&str> = cases.iter().map(|c| c.paper.as_str()).collect();
    files.sort_unstable();
    files.dedup();
    let paths: Vec<String> = files
        .iter()
        .map(|f| format!(".fixtures/papers/{f}"))
        .collect();
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    let Some(l) = lib(&refs, model).await else {
        return;
    };
    let mut missed = 0;
    for c in &cases {
        let at = files.iter().position(|f| *f == c.paper).unwrap();
        let column = json!({ "kind": "custom", "question": c.q });
        let input = json!({ "paper": l.ids[at], "column": column });
        let cell = l.ok("knowledge.matrix_cell", input).await;
        if cell["status"] == "not_stated" {
            missed += 1;
            println!("not stated: {} — {}", c.paper, c.q);
        }
    }
    println!("golden matrix: {missed} of {} not stated", cases.len());
    assert!(missed * 10 <= cases.len(), "{missed} of {}", cases.len());
}
