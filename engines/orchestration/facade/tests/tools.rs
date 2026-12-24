//! The tools through the bus: a library with a real PDF, whose table is given by the test (the
//! layout model is not on every machine), and a model that is a recording.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

#[path = "../../../knowledge/facade/tests/common/mod.rs"]
mod common;

use std::sync::Arc;

use common::{Instead, Lib, MANUAL, REPORT, lib_with, no_model};
use ep_bus::CommandError;
use ep_inference::{Inference, Replay};
use ep_knowledge::contract::{ChatTurn, TurnStatus};
use ep_orchestration::contract::{ChosenBy, Fact, Gathered, ToolInfo, ToolResult, ToolStatus};
use ep_orchestration::{Ask, Finding, Orchestration, Tool};
use serde_json::{Value, json};

fn rect(page: u64) -> Value {
    json!({ "page": page, "x0": 0.0, "y0": 0.0, "x1": 2000.0, "y1": 2000.0 })
}

fn object() -> Value {
    json!({
        "id": "p1-table-1", "kind": "table", "rect": rect(1),
        "label": "Table 2", "number": "2", "score": 1.0, "order": 0,
        "text": "Table 2: Comparison of MAEs for room temperature (Tr) and hidden state (Tm)",
    })
}

fn contents(_: Value) -> Value {
    json!({ "sections": [], "figures": [], "equations": [], "tables": [object()] })
}

#[allow(clippy::needless_pass_by_value)] // the shape of `Instead`
fn on_page(i: Value, detected: bool) -> Value {
    let objects = if i["page"] == 1 {
        vec![object()]
    } else {
        vec![]
    };
    json!({ "page": i["page"], "objects": objects, "detected": detected })
}

fn table(_: Value) -> Value {
    let rows: Vec<Vec<Value>> = [
        ["", "MLP", "PhysReg MLP", "PhysNet"],
        ["Tr", "0.209", "0.197", "0.226"],
        ["Tm", "1.413", "0.385", "0.436"],
    ]
    .iter()
    .map(|r| {
        r.iter()
            .map(|t| json!({ "text": t, "rect": rect(1), "span": 1 }))
            .collect()
    })
    .collect();
    json!({
        "object": object(), "page": 1, "rows": rows, "header_rows": 1,
        "units": [null, null, null, null], "csv": "",
    })
}

/// Table 2 on page 1 of whatever file is asked.
fn faked() -> Instead {
    vec![
        ("document.contents", contents),
        ("document.objects", |i| on_page(i, true)),
        ("document.table", table),
    ]
}

async fn library(
    files: &[&str],
    model: Arc<Inference>,
    instead: &Instead,
) -> Option<(Lib, Arc<Orchestration>)> {
    let l = lib_with(files, model, instead).await?;
    ep_understanding::Understanding::new()
        .register(&l.bus)
        .unwrap();
    let o = Orchestration::new();
    o.register(&l.bus).unwrap();
    Some((l, o))
}

fn replay(r: Replay) -> Arc<Inference> {
    Inference::with_backend(Arc::new(r))
}

async fn tool(l: &Lib, tool: &str, query: &str) -> ToolResult {
    let i = json!({ "tool": tool, "query": query, "papers": [l.ids[0]] });
    serde_json::from_value(l.ok("orchestration.use_tool", i).await).unwrap()
}

async fn gather(l: &Lib, question: &str) -> Gathered {
    let i = json!({ "question": question, "papers": [l.ids[0]] });
    serde_json::from_value(l.ok("orchestration.gather", i).await).unwrap()
}

const LOWER: &str = "How much lower is the MAE of PhysNet than of MLP for the hidden state?";

#[tokio::test]
async fn every_tool_is_listed_and_a_wrong_call_is_refused() {
    let Some((l, _)) = library(&[REPORT], no_model(), &faked()).await else {
        return;
    };
    let all: Vec<ToolInfo> =
        serde_json::from_value(l.ok("orchestration.tools", Value::Null).await).unwrap();
    let names: Vec<&str> = all.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["search", "exact", "table", "compute", "define"]);
    assert!(all.iter().all(|t| !t.summary.is_empty()));
    for (tool, query, kind) in [
        ("format_disk", "x", "no_tool"),
        ("table", " ", "empty_query"),
    ] {
        let e = l
            .call(
                "orchestration.use_tool",
                json!({ "tool": tool, "query": query }),
            )
            .await;
        assert!(
            matches!(&e, Err(CommandError::Failed { kind: k, .. }) if k == kind),
            "{e:?}"
        );
    }
}

#[tokio::test]
async fn a_table_is_found_by_the_names_asked_for() {
    let Some((l, _)) = library(&[REPORT], no_model(), &faked()).await else {
        return;
    };
    let r = tool(
        &l,
        "table",
        "What MAE does PhysNet reach for the hidden state?",
    )
    .await;
    assert_eq!((r.status, r.facts.len()), (ToolStatus::Found, 1), "{r:?}");
    let f = &r.facts[0];
    assert_eq!((f.page, f.quads.len()), (1, 1));
    assert!(f.quote.starts_with("Table 2: Comparison"), "{f:?}");
    let said = f.said.as_deref().unwrap();
    assert!(
        said.contains("Tm: MLP = 1.413; PhysReg MLP = 0.385; PhysNet = 0.436."),
        "{said}"
    );
    let r = tool(&l, "table", "Who paid for the office chairs?").await;
    assert_eq!(r.status, ToolStatus::Nothing, "{r:?}");
}

#[tokio::test]
async fn what_cannot_be_looked_at_is_not_called_absent() {
    let mut blind = faked();
    blind[1].1 = |i| on_page(i, false);
    let Some((l, _)) = library(&[REPORT], no_model(), &blind).await else {
        return;
    };
    let r = tool(&l, "table", "What does Table 2 say?").await;
    assert_eq!(r.status, ToolStatus::Unavailable, "{r:?}");
    assert!(r.reason.unwrap().contains("page models"));
    // Without a language model the cells are still there; only computing is not.
    let (l, _) = library(&[REPORT], no_model(), &faked()).await.unwrap();
    assert_eq!(tool(&l, "table", LOWER).await.status, ToolStatus::Found);
    assert_eq!(
        tool(&l, "compute", LOWER).await.status,
        ToolStatus::Unavailable
    );
}

/// A plan for the difference of two cells, as the model gives it.
const PLAN: &str = r#"{"operation":"difference","columns":["c2: MLP","c4: PhysNet"],"rows":["r2: Tm"],"conditions":[]}"#;

#[tokio::test]
async fn a_difference_is_computed_by_code() {
    let Some((l, _)) = library(
        &[REPORT],
        replay(Replay::new().on("table.plan", PLAN)),
        &faked(),
    )
    .await
    else {
        return;
    };
    let g = gather(&l, LOWER).await;
    let used: Vec<(&str, ChosenBy)> = g
        .trace
        .iter()
        .map(|c| (c.tool.as_str(), c.chosen_by))
        .collect();
    assert_eq!(
        used,
        [("table", ChosenBy::Rules), ("compute", ChosenBy::Rules)],
        "{g:?}"
    );
    let said = g.facts[1].said.as_deref().unwrap();
    assert!(
        said.starts_with("Computed from Table 2 (difference)") && said.contains("0.977"),
        "{said}"
    );
}

#[tokio::test]
async fn passages_and_words_are_found_with_their_place() {
    let Some((l, _)) = library(&[MANUAL], no_model(), &faked()).await else {
        return;
    };
    let r = tool(&l, "search", "How is the product cleaned?").await;
    assert_eq!(r.status, ToolStatus::Found, "{r:?}");
    let f = &r.facts[0];
    assert!(f.page > 0 && !f.quads.is_empty() && !f.title.is_empty());
    let word = f
        .quote
        .split_whitespace()
        .find(|w| w.len() > 5 && w.chars().all(char::is_alphabetic))
        .unwrap();
    let r = tool(&l, "exact", word).await;
    assert_eq!(r.status, ToolStatus::Found, "{r:?}");
    assert!(
        r.facts
            .iter()
            .all(|f| f.quote.to_lowercase().contains(&word.to_lowercase()))
    );
    let r = tool(&l, "exact", "zzyzxq").await;
    assert_eq!(r.status, ToolStatus::Nothing);
}

#[tokio::test]
async fn the_model_chooses_only_when_the_rules_found_nothing_and_only_from_the_list() {
    let model = || {
        Replay::new().on_with("tool.choose", None, |p| {
            let all: String = p.messages.iter().map(|m| m.content.as_str()).collect();
            assert!(
                !all.contains("- define:"),
                "a tool used already is not offered: {all}"
            );
            r#"{"tool":"exact","query":"zzyzxq"}"#.to_string()
        })
    };
    let Some((l, _)) = library(&[REPORT], replay(model()), &faked()).await else {
        return;
    };
    let g = gather(&l, "What does ZQX stand for?").await;
    let used: Vec<(&str, ChosenBy)> = g
        .trace
        .iter()
        .map(|c| (c.tool.as_str(), c.chosen_by))
        .collect();
    // The second choice names a tool that is used up: refused, and the search ends.
    assert_eq!(
        used,
        [("define", ChosenBy::Rules), ("exact", ChosenBy::Model)],
        "{g:?}"
    );
    // No model: what the rules found is all.
    let (l, _) = library(&[REPORT], no_model(), &faked()).await.unwrap();
    let g = gather(&l, "What does ZQX stand for?").await;
    assert_eq!((g.trace.len(), g.facts.len()), (1, 0));
}

/// "Size" may ask for a number or not: the tables are looked at, and no model is asked for more.
#[tokio::test]
async fn an_unsure_question_costs_no_model() {
    let model = Replay::new().on_with("tool.choose", None, |_| panic!("the model was asked"));
    let Some((l, _)) = library(&[REPORT], replay(model), &faked()).await else {
        return;
    };
    let g = gather(&l, "Does the office have the right size for visitors?").await;
    let used: Vec<&str> = g.trace.iter().map(|c| c.tool.as_str()).collect();
    assert_eq!(used, ["table", "search"], "{g:?}");
}

/// What the tools did is kept with the answer: also that a tool could not look, and why.
#[tokio::test]
async fn an_answer_says_what_was_looked_at() {
    let mut blind = faked();
    blind[1].1 = |i| on_page(i, false);
    let model = Replay::new()
        .on("tool.choose", r#"{"tool":"exact","query":"zzyzxq"}"#)
        .on("chat.step", common::ENOUGH)
        .on("chat.answer", "The report does not say.");
    let Some((l, _)) = library(&[REPORT], replay(model), &blind).await else {
        return;
    };
    let i = json!({ "question": "What does Table 2 say?", "scope": { "papers": [l.ids[0]] } });
    let t: ChatTurn = serde_json::from_value(l.ok("orchestration.chat", i).await).unwrap();
    let table = &t.looked[0];
    assert_eq!((table.tool.as_str(), table.facts), ("table", 0), "{t:?}");
    assert!(table.reason.as_deref().unwrap().contains("page models"));
    assert_eq!(
        (t.looked[1].tool.as_str(), t.looked[1].asked.as_deref()),
        ("exact", Some("tool.choose@1"))
    );
    // Provenance names the prompt that chose.
    let all = l
        .ok("knowledge.history", json!({ "paper": l.ids[0] }))
        .await;
    assert!(all.to_string().contains("tool.choose@1"), "{all}");
}

/// "At the same time" is no question on a number: the chat need not say that no table was read.
#[tokio::test]
async fn a_table_perhaps_needed_is_kept_as_unsure() {
    let mut blind = faked();
    blind[1].1 = |i| on_page(i, false);
    let model = Replay::new()
        .on("tool.choose", r#"{"tool":"none","query":""}"#)
        .on("chat.step", common::ENOUGH)
        .on("chat.answer", "The report does not say.");
    let Some((l, _)) = library(&[REPORT], replay(model), &blind).await else {
        return;
    };
    for (question, unsure) in [
        ("Do the visitors come at the same time?", true),
        ("What does Table 2 say?", false),
    ] {
        let i = json!({ "question": question, "scope": { "papers": [l.ids[0]] } });
        let t: ChatTurn = serde_json::from_value(l.ok("orchestration.chat", i).await).unwrap();
        let table = &t.looked[0];
        assert!(table.tool == "table" && table.reason.is_some(), "{t:?}");
        assert_eq!(table.unsure, unsure, "{question}");
    }
}

/// It keeps the chat in the library, so it is no plain read (an agent is not offered it).
#[tokio::test]
async fn asking_a_chat_is_not_a_read() {
    let Some((l, _)) = library(&[REPORT], no_model(), &faked()).await else {
        return;
    };
    for c in l.bus.commands() {
        if c.name.starts_with("orchestration.") {
            let read = c.permission == ep_bus::Permission::read();
            assert_eq!(read, c.name != "orchestration.chat", "{}", c.name);
        }
    }
}

#[tokio::test]
async fn the_chat_answers_from_the_facts() {
    let answer = |p: &ep_inference::Prepared| {
        let all: String = p
            .messages
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(all.contains("Computed from Table 2 (difference)"), "{all}");
        assert!(all.contains("Table 2, cell by cell:"), "{all}");
        let n = all
            .lines()
            .find(|l| l.contains("Computed from Table 2"))
            .and_then(|l| {
                l.strip_prefix('[')?
                    .split_once(']')
                    .map(|x| x.0.to_string())
            })
            .unwrap();
        format!("The error of PhysNet is 0.977 lower [{n}].")
    };
    let model = replay(
        Replay::new()
            .on("table.plan", PLAN)
            .on("chat.step", common::ENOUGH)
            .on_with("chat.answer", None, answer),
    );
    let Some((l, _)) = library(&[REPORT, MANUAL], model, &faked()).await else {
        return;
    };
    let mut said = l.bus.events().subscribe("orchestration.looking");
    let i =
        json!({ "question": LOWER, "scope": { "papers": [l.ids[0]] }, "stream": { "id": "s" } });
    let t: ChatTurn = serde_json::from_value(l.ok("orchestration.chat", i).await).unwrap();
    // What the tools do is said, for this question.
    for want in [
        "Looking for tables that fit the question",
        "Working out the value from Table 2",
    ] {
        // Each tool looks for the table itself, so a line may come again.
        loop {
            let next = tokio::time::timeout(std::time::Duration::from_secs(5), said.recv()).await;
            let Ok(ep_bus::Recv::Event(e)) = next else {
                panic!("{want}: {next:?}");
            };
            assert_eq!(e.data["id"], "s");
            if e.data["detail"] == want {
                break;
            }
        }
    }
    assert_eq!(t.status, TurnStatus::Supported, "{t:?}");
    assert_eq!(
        (t.cites[0].page, t.cites[0].paper.to_string()),
        (1, l.ids[0].clone())
    );
}

/// The commands behind a question asked in a mode.
async fn commands_behind(mode: &str) -> Option<Vec<String>> {
    let model = replay(Replay::new().on("table.plan", PLAN));
    let (l, _) = library(&[REPORT, MANUAL], model, &faked()).await?;
    let mut sub = l.bus.events().subscribe("command.finished");
    let i = json!({ "question": LOWER, "scope": { "papers": [l.ids[0]] }, "mode": mode });
    // Whatever the answer: there is no recorded one.
    let _ = l
        .bus
        .call(ep_bus::Envelope::new("orchestration.chat", i))
        .await;
    let mut seen = vec![];
    while let Ok(ep_bus::Recv::Event(e)) =
        tokio::time::timeout(std::time::Duration::from_millis(200), sub.recv()).await
    {
        seen.push(e.data["command"].as_str().unwrap_or_default().to_string());
    }
    Some(seen)
}

#[tokio::test]
async fn quick_read_gathers_nothing() {
    let looks = |all: &[String]| all.iter().any(|c| c == "understanding.table_answer");
    let (Some(facts), Some(quick)) = (
        commands_behind("facts").await,
        commands_behind("quick_read").await,
    ) else {
        return;
    };
    assert!(looks(&facts), "{facts:?}");
    assert!(!looks(&quick), "{quick:?}");
}

#[tokio::test]
async fn a_fact_of_another_paper_stays_out_of_the_chat() {
    let model = replay(Replay::new().on("chat.step", common::ENOUGH).on_with(
        "chat.answer",
        None,
        |p| {
            assert!(p.messages.iter().all(|m| !m.content.contains("SECRET")));
            "The report gives results [1].".to_string()
        },
    ));
    let Some((l, _)) = library(&[REPORT, MANUAL], model, &faked()).await else {
        return;
    };
    let fact = json!({ "paper": l.ids[1], "page": 1, "quads": [], "quote": "SECRET" });
    let i = json!({ "question": "What results are given?", "scope": { "papers": [l.ids[0]] }, "facts": [fact] });
    l.ok("knowledge.paper_chat", i).await;
}

/// A tool of the Lab.
struct Fixed;
impl Tool for Fixed {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            name: "lab_runs".into(),
            summary: "Runs of the Lab.".into(),
            needs_model: false,
        }
    }
    fn find<'a>(&'a self, ask: Ask<'a>) -> Finding<'a> {
        Box::pin(async move {
            Ok(ask
                .papers
                .iter()
                .map(|p| Fact {
                    tool: "lab_runs".into(),
                    paper: p.id,
                    title: p.title.clone(),
                    page: 1,
                    quads: vec![],
                    quote: ask.query.to_string(),
                    said: None,
                })
                .collect())
        })
    }
}

#[tokio::test]
async fn the_lab_adds_a_tool() {
    let Some((l, o)) = library(&[REPORT], no_model(), &faked()).await else {
        return;
    };
    o.add_tool(Arc::new(Fixed));
    o.add_tool(Arc::new(Fixed));
    let all = l.ok("orchestration.tools", Value::Null).await;
    assert_eq!(all.as_array().unwrap().len(), 6, "added once");
    let r = tool(&l, "lab_runs", "run 7").await;
    assert_eq!(
        (r.status, r.facts[0].quote.as_str()),
        (ToolStatus::Found, "run 7")
    );
}

/// Stop keeps the question, and what was said, wherever it lands: in a new chat and in a kept one.
#[tokio::test]
async fn a_question_stopped_while_the_tools_look_is_kept() {
    let long = "The manual explains this [1]. ".repeat(2000);
    let model = Replay::new()
        .on("chat.step", common::ENOUGH)
        .on("chat.answer", &long);
    let Some((l, _)) = library(&[MANUAL], replay(model), &faked()).await else {
        return;
    };
    let q = "How much lower is the MAE of PhysNet than of MLP for the hidden state?";
    let new = json!({ "question": q, "scope": { "papers": [l.ids[0]] } });
    let c = common::stopped(&l, "orchestration.chat", new, true).await;
    assert_eq!(c["turns"][0]["question"], q);
    assert_eq!(c["turns"][0]["status"], "stopped");
    let next = json!({ "question": "And then?", "chat": c["id"] });
    let c = common::stopped(&l, "orchestration.chat", next, false).await;
    assert_eq!(c["turns"][1]["status"], "stopped");
    let said = c["turns"][1]["answer"].as_str().unwrap();
    assert!(said.starts_with("The"), "{said}");
}
