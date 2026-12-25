//! The cross-paper matrix (plan C9): a cell is filled only from its paper's own passages, with a
//! quote that stands in the passage it names; an answer whose quote is not the paper's words is
//! *Not stated*.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use std::sync::Arc;

use common::{MANUAL, REPORT, lib};
use ep_bus::CommandError;
use ep_inference::Inference;
use ep_knowledge_contract::{CellStatus, MatrixCell, MatrixKept};
use parking_lot::Mutex;
use serde_json::{Value, json};

type Answer<'a> = std::pin::Pin<
    Box<
        dyn std::future::Future<
                Output = Result<ep_inference::Completion, ep_inference::BackendError>,
            > + Send
            + 'a,
    >,
>;

/// A model that quotes the first passage it is shown, or, asked about baselines, makes one up.
struct Quoting;
impl ep_inference::InferenceBackend for Quoting {
    fn name(&self) -> String {
        "quoting".into()
    }
    fn is_local(&self) -> bool {
        true
    }
    fn model(&self) -> Option<String> {
        Some("quoting".into())
    }
    fn complete<'a>(
        &'a self,
        req: &'a ep_inference::Prepared,
        _: ep_inference::OnToken<'a>,
        _: ep_inference::IsCancelled<'a>,
    ) -> Answer<'a> {
        let all: String = req
            .messages
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let text = if all.contains("baselines") {
            json!({ "stated": true, "value": "Model X", "passage": 1, "quote": "We compare against Model X and Model Y." })
        } else {
            let start = all.find("[1] (page ").expect("passages");
            let after = &all[start..];
            let body = &after[after.find(") ").unwrap() + 2..];
            let words: Vec<&str> = body.split_whitespace().take(9).collect();
            json!({ "stated": true, "value": words[..3].join(" "), "passage": 1, "quote": words.join(" ") })
        };
        Box::pin(async move {
            Ok(ep_inference::Completion {
                text: text.to_string(),
                ..Default::default()
            })
        })
    }
}

#[tokio::test]
async fn cells_come_from_their_paper_with_quotes_that_stand() {
    let inference = Inference::with_backend(Arc::new(Quoting));
    let Some(l) = lib(&[MANUAL, REPORT], inference).await else {
        return;
    };
    let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    for paper in &l.ids {
        let cell: MatrixCell = serde_json::from_value(
            l.ok(
                "knowledge.matrix_cell",
                json!({ "paper": paper, "column": { "kind": "custom", "question": "How is it cleaned and looked after?" } }),
            )
            .await,
        )
        .unwrap();
        assert_eq!(cell.status, CellStatus::Stated, "{cell:?}");
        // The quote is the paper's own words, on the page given.
        let p = l.ok("workspace.get_paper", json!({ "id": paper })).await;
        let page = cell.page.unwrap();
        let text = l
            .ok("document.text", json!({ "file": p["file"], "page": page }))
            .await;
        let quote = cell.quote.clone().unwrap();
        let page_text = squash(text["text"].as_str().unwrap()).replace('\u{ad}', "");
        assert!(
            page_text.contains(&squash(&quote)) || cell.quads.iter().any(|q| q.page != page),
            "{quote:?} not on page {page}"
        );
        assert!(quote.contains(cell.value.as_deref().unwrap()));

        // A quote that is not the paper's words: not stated.
        let made_up: MatrixCell = serde_json::from_value(
            l.ok(
                "knowledge.matrix_cell",
                json!({ "paper": paper, "column": { "kind": "baselines" } }),
            )
            .await,
        )
        .unwrap();
        assert_eq!(made_up.status, CellStatus::NotStated, "{made_up:?}");
        assert_eq!(made_up.quote, None);
    }
    let empty = l
        .call(
            "knowledge.matrix_cell",
            json!({ "paper": l.ids[0], "column": { "kind": "custom", "question": "  " } }),
        )
        .await
        .unwrap_err();
    assert!(
        format!("{empty:?}").contains("nothing_to_find"),
        "{empty:?}"
    );
}

/// A model that says yes to every question, counts them, and fails when told to.
struct Counting {
    name: &'static str,
    asked: Arc<Mutex<Vec<String>>>,
    fails: Arc<Mutex<Option<String>>>,
    says: bool,
}

impl ep_inference::InferenceBackend for Counting {
    fn name(&self) -> String {
        self.name.into()
    }
    fn is_local(&self) -> bool {
        true
    }
    fn model(&self) -> Option<String> {
        Some(self.name.into())
    }
    fn complete<'a>(
        &'a self,
        req: &'a ep_inference::Prepared,
        _: ep_inference::OnToken<'a>,
        _: ep_inference::IsCancelled<'a>,
    ) -> Answer<'a> {
        let all: String = req
            .messages
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let fail = self.fails.lock().as_ref().is_some_and(|f| all.contains(f));
        self.asked.lock().push(all.clone());
        let after = &all[all.find("[1] (page ").expect("passages")..];
        let body = &after[after.find(") ").unwrap() + 2..];
        let words: Vec<&str> = body.split_whitespace().take(9).collect();
        let text = json!({ "stated": self.says, "value": words[..3].join(" "), "passage": 1,
            "quote": words.join(" ") });
        Box::pin(async move {
            if fail {
                return Err(ep_inference::BackendError::Failed(
                    "the server is busy".into(),
                ));
            }
            Ok(ep_inference::Completion {
                text: text.to_string(),
                ..Default::default()
            })
        })
    }
}

/// A model named so, what it was asked, and the question it fails at.
#[derive(Clone)]
struct Counted {
    inference: Arc<Inference>,
    asked: Arc<Mutex<Vec<String>>>,
    fails: Arc<Mutex<Option<String>>>,
}

fn counting(name: &'static str, says: bool) -> Counted {
    let (asked, fails) = (Arc::default(), Arc::default());
    let model = Counting {
        name,
        asked: Arc::clone(&asked),
        fails: Arc::clone(&fails),
        says,
    };
    Counted {
        inference: Inference::with_backend(Arc::new(model)),
        asked,
        fails,
    }
}

impl Counted {
    /// Questions asked since the last time.
    fn asked_since(&self) -> usize {
        std::mem::take(&mut *self.asked.lock()).len()
    }
}

const ROWS: [&str; 4] = [
    MANUAL,
    REPORT,
    "fixtures/documents/brochure.pdf",
    "fixtures/documents/slides.pdf",
];

/// Questions in words that every document has.
const WHAT: &str = "What is this for, and who is it made for?";
const PARTS: &str = "What are the parts of it, and how is the first of them used in this?";

fn column(q: &str) -> Value {
    json!({ "kind": "custom", "question": q })
}

/// Every cell of a matrix, as the Reader fills it.
async fn fill(l: &common::Lib, columns: &[Value]) -> Vec<Result<Value, CommandError>> {
    let mut all = vec![];
    for paper in &l.ids {
        for c in columns {
            let input = json!({ "paper": paper, "column": c });
            all.push(l.call("knowledge.matrix_cell", input).await);
        }
    }
    all
}

async fn kept(l: &common::Lib, columns: &[Value]) -> MatrixKept {
    let input = json!({ "papers": l.ids, "columns": columns });
    serde_json::from_value(l.ok("knowledge.matrix_kept", input).await).unwrap()
}

#[tokio::test]
async fn a_matrix_opened_again_asks_nothing() {
    let m = counting("one", true);
    let Some(l) = lib(&[MANUAL, REPORT], m.inference.clone()).await else {
        return;
    };
    let columns = [column(WHAT), column(PARTS)];
    assert_eq!(kept(&l, &columns).await.cells.len(), 0);
    let first: Vec<Value> = fill(&l, &columns)
        .await
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(m.asked_since(), 4);
    let again: Vec<Value> = fill(&l, &columns)
        .await
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(first, again);
    // After the app was closed, too.
    let l = l.again(&m.inference);
    let there = kept(&l, &columns).await;
    let columns_there: Vec<u32> = there.cells.iter().map(|c| c.column).collect();
    assert_eq!((columns_there, there.at_once), (vec![0, 1, 0, 1], 1));
    let cells: Vec<Value> = there.cells.iter().map(|c| json!(c.cell)).collect();
    assert_eq!(cells, first);
    assert_eq!(m.asked_since(), 0, "nothing was asked again");
    // "Make again" is for one cell.
    let input = json!({ "paper": l.ids[0], "column": columns[0], "again": true });
    l.ok("knowledge.matrix_cell", input).await;
    assert_eq!(m.asked_since(), 1);
    // A cell of another file is no cell of this paper.
    let paper = &l.ids[0];
    let was = l
        .ok("workspace.get_matrices", json!({ "papers": [paper] }))
        .await;
    let mut data = was[0]["data"].clone();
    data["file"] = json!("another");
    l.ok(
        "workspace.save_matrix",
        json!({ "paper": paper, "data": data }),
    )
    .await;
    assert_eq!(kept(&l, &columns).await.cells.len(), 2);
}

/// A file that cannot be read for a moment (a folder in its place stands for it).
#[tokio::test]
async fn cells_that_cannot_be_read_are_not_written_over() {
    let m = counting("one", true);
    let Some(l) = lib(&[MANUAL], m.inference.clone()).await else {
        return;
    };
    let columns = [column(WHAT), column(PARTS)];
    fill(&l, &columns[..1]).await;
    let name = format!("{}.json", l.ids[0]);
    let file = find_file(l.dir.path(), &name).expect("the cells are kept in a file");
    let away = file.with_extension("away");
    std::fs::rename(&file, &away).unwrap();
    std::fs::create_dir(&file).unwrap();
    // The cell is made all the same, and nothing is written.
    assert!(fill(&l, &columns[1..]).await[0].is_ok());
    assert!(!file.with_extension("part").exists(), "it was written");
    std::fs::remove_dir(&file).unwrap();
    std::fs::rename(&away, &file).unwrap();
    assert_eq!(kept(&l, &columns).await.cells.len(), 1);
}

/// The file of this name in the folder `matrices`, wherever the library is.
fn find_file(dir: &std::path::Path, name: &str) -> Option<std::path::PathBuf> {
    let inside: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().collect();
    inside.iter().map(std::fs::DirEntry::path).find_map(|p| {
        if p.is_dir() {
            return find_file(&p, name);
        }
        (p.parent()?.ends_with("matrices") && p.ends_with(name)).then_some(p)
    })
}

#[tokio::test]
async fn a_new_column_asks_only_for_itself() {
    let m = counting("one", true);
    let Some(l) = lib(&ROWS, m.inference.clone()).await else {
        return;
    };
    let mut columns = vec![column(WHAT)];
    fill(&l, &columns).await;
    m.asked_since();
    columns.push(column(PARTS));
    assert_eq!(kept(&l, &columns).await.cells.len(), 4);
    assert!(fill(&l, &columns).await.iter().all(Result::is_ok));
    assert_eq!(m.asked_since(), 4);
}

#[tokio::test]
async fn another_model_or_prompt_makes_a_new_cell() {
    let (one, two) = (counting("one", true), counting("two", true));
    let Some(l) = lib(&[MANUAL], one.inference.clone()).await else {
        return;
    };
    let columns = [column(WHAT)];
    fill(&l, &columns).await;
    assert_eq!(one.asked_since(), 1);
    let other = l.again(&two.inference);
    assert_eq!(kept(&other, &columns).await.cells.len(), 0);
    fill(&other, &columns).await;
    fill(&other, &columns).await;
    assert_eq!(two.asked_since(), 1);
    // The first model's cell is still there.
    let l = l.again(&one.inference);
    fill(&l, &columns).await;
    assert_eq!(one.asked_since(), 0);
    // Kept from an older prompt.
    let paper = &l.ids[0];
    let was = l
        .ok("workspace.get_matrices", json!({ "papers": [paper] }))
        .await;
    let mut data = was[0]["data"].clone();
    for c in data["cells"].as_array_mut().unwrap() {
        c["prompt"] = json!("matrix.cell@0");
    }
    l.ok(
        "workspace.save_matrix",
        json!({ "paper": paper, "data": data }),
    )
    .await;
    fill(&l, &columns).await;
    assert_eq!(one.asked_since(), 1);
}

#[tokio::test]
async fn one_failed_cell_does_not_lose_the_rest() {
    let m = counting("one", true);
    let Some(l) = lib(&ROWS, m.inference.clone()).await else {
        return;
    };
    let columns = [column(WHAT), column(PARTS)];
    // The second question fails for the first paper only.
    let first = json!({ "paper": l.ids[0], "column": columns[1] });
    *m.fails.lock() = Some(PARTS.into());
    l.call("knowledge.matrix_cell", first.clone())
        .await
        .unwrap_err();
    *m.fails.lock() = None;
    let mut done = 0;
    for paper in &l.ids {
        for c in &columns {
            let input = json!({ "paper": paper, "column": c });
            if input != first {
                l.ok("knowledge.matrix_cell", input).await;
                done += 1;
            }
        }
    }
    assert_eq!((done, kept(&l, &columns).await.cells.len()), (7, 7));
    m.asked_since();
    // "Try again" asks for the one that failed, and nothing else.
    assert!(fill(&l, &columns).await.iter().all(Result::is_ok));
    assert_eq!(m.asked_since(), 1);
    assert_eq!(kept(&l, &columns).await.cells.len(), 8);
}

#[tokio::test]
async fn the_next_passages_are_looked_at_before_a_cell_is_not_stated() {
    let m = counting("one", false);
    let Some(l) = lib(&[MANUAL], m.inference.clone()).await else {
        return;
    };
    let columns = [column(WHAT)];
    let cell = fill(&l, &columns).await.remove(0).unwrap();
    assert_eq!(cell["status"], "not_stated");
    let asked = m.asked.lock().clone();
    assert_eq!(asked.len(), 2);
    assert_ne!(asked[0], asked[1], "other passages");
    // That it is not stated is kept, too.
    fill(&l, &columns).await;
    assert_eq!(m.asked_since(), 2);
}
