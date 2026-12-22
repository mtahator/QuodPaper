//! Answers about tables (docs/design/table-numbers-2026-12-22.md): the two questions whose wrong
//! answers stood in the README of 0.1.0-alpha, with the answers the model gave then.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

mod common;

use std::sync::Arc;

use common::{Instead, Lib, REPORT, lib, lib_with};
use ep_inference::{Inference, Prepared, Replay};
use ep_knowledge::contract::{ChatTurn, TurnStatus};
use serde_json::{Value, json};

const PAPER: &str = ".fixtures/papers/arxiv-2111.12066v2.pdf";
const COMPARE: &str = "How do PhysReg MLP and PhysNet compare with the plain MLP on the error for room temperature and the hidden state?";
const MISSING: &str = "What errors do MLP, PhysReg MLP and PhysNet reach in Table 2?";

/// The number of the evidence that shows the cells.
fn table_at(p: &Prepared) -> u32 {
    p.messages
        .iter()
        .flat_map(|m| m.content.lines())
        .find(|l| l.contains("Table 2, cell by cell:"))
        .and_then(|l| l.strip_prefix('[')?.split_once(']')?.0.parse().ok())
        .expect("the table is shown to the model")
}

fn compare(n: u32, mlp: &str, all: &str) -> String {
    format!(
        "- PhysReg MLP has a lower MAE for room temperature (0.197°C) and hidden state (0.385°C) compared to plain MLP ({mlp}°C and 1.413°C), respectively [{n}].\n- PhysNet has a higher MAE for room temperature (0.226°C) and hidden state (0.436°C) than PhysReg MLP [{n}].\n- {all} [{n}]."
    )
}

const FALSE_ALL: &str =
    "The error for room temperature and hidden state is consistently below 0.5°C for all models";
const TRUE_ALL: &str = "The error for room temperature is at most 0.226°C for all models";

fn missing(n: u32, mlp: &str) -> String {
    format!(
        "- For room temperature (Tr):\n  - MLP: 0.209°C [{n}]\n  - PhysReg MLP: 0.197°C [{n}]\n  - PhysNet: 0.226°C [{n}]\n- For hidden state (Tm):\n  - MLP: {mlp} [{n}]\n  - PhysReg MLP: 0.385°C [{n}]\n  - PhysNet: 0.436°C [{n}]"
    )
}

const NOT_PROVIDED: &str =
    "The mean error is not provided, as conventional MLPs cannot estimate this state";

/// A model that gives the wrong answers and, told what the cells say, `corrects` them or not.
fn model(corrects: bool) -> Arc<Inference> {
    let answer = move |p: &Prepared, right: bool| {
        let n = table_at(p);
        let compares = p.messages.iter().any(|m| m.content.contains(COMPARE));
        match (compares, right) {
            (true, false) => compare(n, "0.226", FALSE_ALL),
            (true, true) => compare(n, "0.209", TRUE_ALL),
            (false, false) => missing(n, NOT_PROVIDED),
            (false, true) => missing(n, "1.413°C"),
        }
    };
    Inference::with_backend(Arc::new(
        Replay::new()
            .on("chat.step", common::ENOUGH)
            .on_with("chat.answer", None, move |p| answer(p, false))
            .on_with("chat.correct", None, move |p| {
                let last = &p.messages.last().unwrap().content;
                assert!(last.contains("Table 2 says:"), "{last}");
                answer(p, corrects)
            }),
    ))
}

async fn ask(l: &Lib, question: &str) -> ChatTurn {
    serde_json::from_value(
        l.ok(
            "knowledge.paper_chat",
            json!({ "question": question, "scope": { "papers": [l.ids[0]] } }),
        )
        .await,
    )
    .unwrap()
}

fn rect(page: u64) -> Value {
    json!({ "page": page, "x0": 0.0, "y0": 0.0, "x1": 2000.0, "y1": 2000.0 })
}

fn object(page: u64) -> Value {
    json!({
        "id": format!("p{page}-table-1"), "kind": "table", "rect": rect(page),
        "label": "Table 2", "number": "2", "score": 1.0, "order": 0,
        "text": "Table 2: Comparison of MAEs for room temperature (Tr) and hidden state (Tm) for proposed architectures",
    })
}

/// Table 2 of the paper, on page 1 of whatever file is asked.
fn faked() -> Instead {
    fn contents(_: Value) -> Value {
        json!({ "sections": [], "figures": [], "equations": [], "tables": [object(1)] })
    }
    #[allow(clippy::needless_pass_by_value)] // the shape of `Instead`
    fn objects(i: Value) -> Value {
        let page = i["page"].as_u64().unwrap();
        let objects = if page == 1 { vec![object(1)] } else { vec![] };
        json!({ "page": page, "objects": objects, "detected": true })
    }
    fn table(_: Value) -> Value {
        let rows: Vec<Vec<Value>> = [
            ["", "MLP", "PhysReg MLP", "PhysNet"],
            ["Tr", "0.209◦C", "0.197◦C", "0.226◦C"],
            ["Tm", "1.413◦C", "0.385◦C", "0.436◦C"],
        ]
        .iter()
        .map(|r| {
            r.iter()
                .map(|t| json!({ "text": t, "rect": rect(1), "span": 1 }))
                .collect()
        })
        .collect();
        json!({
            "object": object(1), "page": 1, "rows": rows, "header_rows": 1,
            "units": [null, null, null, null], "csv": "",
        })
    }
    vec![
        ("document.contents", contents),
        ("document.objects", objects),
        ("document.table", table),
    ]
}

/// The corrected answers, and what is left when the model does not correct them.
async fn check(right: &Lib, stubborn: &Lib, compared: &str) {
    let t = ask(right, compared).await;
    assert!(
        t.answer.contains("plain MLP (0.209°C and 1.413°C)"),
        "{t:?}"
    );
    assert!(t.answer.contains(TRUE_ALL), "{t:?}");
    assert_eq!(t.status, TurnStatus::Supported, "{t:?}");
    let t = ask(right, MISSING).await;
    assert!(t.answer.contains("MLP: 1.413°C"), "{t:?}");
    assert_eq!(t.status, TurnStatus::Supported, "{t:?}");

    let t = ask(stubborn, compared).await;
    assert!(!t.answer.contains("0.226°C and 1.413°C"), "{t:?}");
    assert!(!t.answer.contains("for all models"), "{t:?}");
    assert!(t.answer.contains("PhysNet has a higher MAE"), "{t:?}");
    assert_eq!(t.status, TurnStatus::Partly, "{t:?}");
    let t = ask(stubborn, MISSING).await;
    assert!(!t.answer.contains("not provided"), "{t:?}");
    assert!(t.answer.contains("PhysNet: 0.436°C"), "{t:?}");
}

#[tokio::test]
async fn an_answer_about_a_table_agrees_with_its_cells() {
    // Without the layout model: the table is given by the test, the question names it.
    let Some(right) = lib_with(&[REPORT], model(true), &faked()).await else {
        return;
    };
    let stubborn = lib_with(&[REPORT], model(false), &faked()).await.unwrap();
    check(&right, &stubborn, &format!("Table 2: {COMPARE}")).await;
}

#[tokio::test]
async fn the_answers_of_the_first_readme_are_corrected_on_the_paper_itself() {
    if std::env::var_os("EP_MODELS_DIR").is_none() {
        eprintln!("skipped: EP_MODELS_DIR (the layout model) is not set");
        return;
    }
    let Some(right) = lib(&[PAPER], model(true)).await else {
        return;
    };
    let stubborn = lib(&[PAPER], model(false)).await.unwrap();
    check(&right, &stubborn, COMPARE).await;
}

/// The list of all tables can take long (every page is looked at): the answer does not wait for it.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_does_not_wait_for_the_list_of_all_tables() {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    static ANSWERED: AtomicBool = AtomicBool::new(false);
    static ASKED: AtomicU32 = AtomicU32::new(0);
    fn slow(i: Value) -> Value {
        // The first time it is asked for the headings, when the paper is cut into passages.
        let first = ASKED.fetch_add(1, Ordering::Relaxed) == 0;
        for _ in 0..600 {
            if first || ANSWERED.load(Ordering::Relaxed) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        faked()[0].1(i)
    }
    let mut instead = faked();
    instead[0].1 = slow;
    let plain = Inference::with_backend(Arc::new(
        Replay::new()
            .on("chat.step", common::ENOUGH)
            .on("chat.answer", "The report gives its results [1]."),
    ));
    let Some(l) = lib_with(&[REPORT], plain, &instead).await else {
        return;
    };
    let started = std::time::Instant::now();
    let t = ask(&l, "What does Table 2 of the report say?").await;
    ANSWERED.store(true, Ordering::Relaxed);
    assert!(ASKED.load(Ordering::Relaxed) > 1, "it was asked for");
    assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
    assert_eq!(t.answer, "The report gives its results [1].", "{t:?}");
}
