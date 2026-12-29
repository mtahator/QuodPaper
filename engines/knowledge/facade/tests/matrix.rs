//! The cross-paper matrix (plan C9): a cell is filled only from its paper's own passages, with a
//! quote that stands in the passage it names; an answer whose quote is not the paper's words is
//! not proven, and only what the paper does not name is *Not stated*.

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

        // A quote that is not the paper's words proves nothing, and the paper may say it all the same.
        let made_up: MatrixCell = serde_json::from_value(
            l.ok(
                "knowledge.matrix_cell",
                json!({ "paper": paper, "column": { "kind": "baselines" } }),
            )
            .await,
        )
        .unwrap();
        assert_eq!(made_up.status, CellStatus::Unproven, "{made_up:?}");
        assert_eq!((made_up.value, made_up.quote), (None, None));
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

/// A model that answers with the sentence of the passages that holds `finds`, and says so when no
/// passage does. `proof`: the quote it gives in its place.
struct Finding {
    finds: &'static str,
    proof: Option<&'static str>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl ep_inference::InferenceBackend for Finding {
    fn name(&self) -> String {
        "finding".into()
    }
    fn is_local(&self) -> bool {
        true
    }
    fn model(&self) -> Option<String> {
        Some("finding".into())
    }
    fn complete<'a>(
        &'a self,
        req: &'a ep_inference::Prepared,
        _: ep_inference::OnToken<'a>,
        _: ep_inference::IsCancelled<'a>,
    ) -> Answer<'a> {
        let of = &req.messages.last().expect("a message").content;
        let all = of[of.find("[1] (page ").expect("passages")..].to_owned();
        self.asked.lock().push(all.clone());
        let holds = |text: &str| {
            all.split("\n\n")
                .position(|p| p.contains(text))
                .map_or(0, |n| n + 1)
        };
        let quote = self.proof.unwrap_or(self.finds);
        let there = holds(self.finds) > 0 && holds(quote) > 0;
        let text = json!({ "stated": there, "value": if there { "only mentioned" } else { "" },
            "passage": if there { holds(quote) } else { 0 }, "quote": if there { quote } else { "" } });
        Box::pin(async move {
            Ok(ep_inference::Completion {
                text: text.to_string(),
                ..Default::default()
            })
        })
    }
}

/// Nine pages about how samples were measured, all alike, and what is said on the seventh.
fn long_paper(said: &str) -> Vec<Vec<String>> {
    let filler = |page: usize, n: usize| {
        format!(
            "Samples of batch {page}{n} were measured with the usual method of the study. The study \
             used the samples of this batch to measure how the method behaves, and each measured \
             sample was stored for later use. Which samples were measured first was drawn by lot, \
             and the method used for the samples stayed the same for the whole batch {page}{n}."
        )
    };
    (0..9)
        .map(|page| {
            let mut p: Vec<String> = (0..7).map(|n| filler(page, n)).collect();
            if page == 6 {
                p.insert(3, said.to_owned());
            }
            p
        })
        .collect()
}

const MENTIONED: &str = "Residual binder was once compared by XRD in the work of another group.";
const BY_XRD: &str = "Did the study use XRD to measure the samples?";

async fn one_cell(model: Finding, said: &str, question: &str) -> Option<(MatrixCell, Vec<String>)> {
    let asked = Arc::clone(&model.asked);
    let mut l = lib(&[], Inference::with_backend(Arc::new(model))).await?;
    l.add_made_up("long.pdf", &long_paper(said)).await;
    let input = json!({ "paper": l.ids[0], "column": column(question) });
    let cell = serde_json::from_value(l.ok("knowledge.matrix_cell", input).await).unwrap();
    let asked = asked.lock().clone();
    Some((cell, asked))
}

fn finding(finds: &'static str, proof: Option<&'static str>) -> Finding {
    Finding {
        finds,
        proof,
        asked: Arc::default(),
    }
}

#[tokio::test]
async fn what_the_paper_names_once_is_shown_to_the_model() {
    let Some((cell, asked)) = one_cell(finding(MENTIONED, None), MENTIONED, BY_XRD).await else {
        return;
    };
    assert_eq!(cell.status, CellStatus::Stated, "{cell:?}");
    assert_eq!(
        (cell.quote.as_deref(), cell.page),
        (Some(MENTIONED), Some(7))
    );
    assert_eq!((asked.len(), cell.names), (1, None), "at the first look");
    // Plain words too: together they stand in one place only.
    let blanks = "Contamination was controlled with a blank in every run.";
    let q = "How was contamination of the measured samples controlled in the study?";
    let (cell, _) = one_cell(finding(blanks, None), blanks, q).await.unwrap();
    assert_eq!(cell.quote.as_deref(), Some(blanks), "{cell:?}");
}

#[tokio::test]
async fn a_quote_that_does_not_name_the_thing_is_no_proof_alone() {
    const OTHER: &str = "and each measured sample was stored for later use";
    // The words beside it do not name it either: not proven, and where it is named is told.
    let Some((cell, _)) = one_cell(finding("batch", Some(OTHER)), MENTIONED, BY_XRD).await else {
        return;
    };
    assert_eq!(cell.status, CellStatus::Unproven, "{cell:?}");
    assert_eq!(cell.value.as_deref(), Some("only mentioned"));
    assert_eq!(cell.names.unwrap().page, 7);
    // A quote whose passage names it is proven with that sentence.
    let two =
        "Residual binder was once compared by XRD. No new data were made for this comparison.";
    let model = finding("XRD", Some("No new data were made for this comparison."));
    let (cell, _) = one_cell(model, two, BY_XRD).await.unwrap();
    assert_eq!(cell.status, CellStatus::Stated, "{cell:?}");
    assert_eq!(
        cell.names.unwrap().quote,
        "Residual binder was once compared by XRD."
    );
}

#[tokio::test]
async fn not_stated_is_said_only_of_what_the_paper_does_not_name() {
    let none = || finding("nothing of this kind", None);
    let Some((cell, asked)) = one_cell(none(), MENTIONED, BY_XRD).await else {
        return;
    };
    assert_eq!(
        (cell.status, asked.len()),
        (CellStatus::Unproven, 2),
        "{cell:?}"
    );
    assert_eq!((cell.value, cell.quote), (None, None));
    assert_eq!(cell.names.unwrap().quote, MENTIONED);
    let (cell, asked) = one_cell(none(), "Nothing else was done.", BY_XRD)
        .await
        .unwrap();
    assert_eq!(
        (cell.status, asked.len()),
        (CellStatus::NotStated, 2),
        "{cell:?}"
    );
    assert_eq!(cell.names, None);
}
