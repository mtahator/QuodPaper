//! What an abbreviation stands for in each paper (docs/design/meanings-2026-12-23.md), on papers
//! given as text behind the Document engine's command names.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

mod common;

use std::sync::{Arc, Mutex};

use common::{Instead, Lib, MANUAL, REPORT, lib_with, no_model};
use ep_inference::{Inference, Replay};
use ep_knowledge_contract::{Meaning, MeaningFrom, PassageResults};
use serde_json::{Value, json};

const WIND: &str = "Support for offshore wind\n\nA contract for difference (CfD) pays the wind farm when the market price is low. Under a CFD the strike price is fixed for fifteen years, and the auction decides the subsidy of each generator.";
const FLOW: &str = "Flow over a turbine blade\n\nWe use CFD with a turbulence model on a fine mesh. The CFD solver gives the pressure and the velocity of the air at a high Reynolds number, and computational fluid dynamics agrees with the measured drag.";

/// The manual reads as the wind paper, any other file as the flow paper.
fn papers() -> Instead {
    #[allow(clippy::needless_pass_by_value)] // the shape of `Instead`
    fn text(i: Value) -> Value {
        let manual = std::fs::read(common::root().join(MANUAL)).unwrap();
        let wind = i["file"]["hash"] == json!(ep_types::Hash::of(&manual));
        let t = if wind { WIND } else { FLOW };
        let boxes: Vec<Value> = (0..t.chars().count())
            .map(|n| {
                let x = f32::from(u16::try_from(n % 100).unwrap()) * 5.0;
                let y = 100.0 + f32::from(u16::try_from(n / 100).unwrap()) * 12.0;
                json!([x, y, x + 5.0, y + 10.0])
            })
            .collect();
        json!({ "text_version": "1", "headings": [], "pages": [{
            "page": 1, "text": t, "boxes": boxes, "words": [], "lines": [], "unknown": 0,
            "source": "pdf", "furniture": [],
        }] })
    }
    vec![
        ("document.paper_text", text),
        ("document.outline", |_| json!([])),
        ("document.contents", |_| json!(null)),
    ]
}

async fn library(inference: Arc<Inference>) -> Option<Lib> {
    let l = lib_with(&[MANUAL, REPORT], inference, &papers()).await?;
    for id in &l.ids {
        l.ok("knowledge.index_paper", json!({ "paper": id })).await;
    }
    Some(l)
}

fn cfd(v: Value) -> Vec<(String, MeaningFrom)> {
    let of: Vec<Meaning> = serde_json::from_value(v).unwrap();
    of.into_iter()
        .filter(|m| m.short.eq_ignore_ascii_case("cfd"))
        .map(|m| (m.long.to_lowercase(), m.from))
        .collect()
}

#[tokio::test]
async fn each_paper_has_its_own_meaning_and_a_person_can_correct_it() {
    let Some(l) = library(no_model()).await else {
        return;
    };
    let of = |n: usize| json!({ "paper": l.ids[n] });
    let wind = ("contract for difference".to_string(), MeaningFrom::Paper);
    let flow = (
        "computational fluid dynamics".to_string(),
        MeaningFrom::Paper,
    );
    assert_eq!(
        cfd(l.ok("knowledge.meanings", of(0)).await),
        std::slice::from_ref(&wind)
    );
    assert_eq!(
        cfd(l.ok("knowledge.meanings", of(1)).await),
        std::slice::from_ref(&flow)
    );

    let set = |long: Value| json!({ "paper": l.ids[0], "short": "CFD", "long": long });
    let said = l
        .ok("knowledge.set_meaning", set(json!("cash flow deficit")))
        .await;
    let person = ("cash flow deficit".to_string(), MeaningFrom::Person);
    assert_eq!(cfd(said), std::slice::from_ref(&person));
    // Kept, and only for that paper.
    assert_eq!(cfd(l.ok("knowledge.meanings", of(0)).await), [person]);
    assert_eq!(cfd(l.ok("knowledge.meanings", of(1)).await), [flow]);
    // Without words the paper counts again.
    let back = l.ok("knowledge.set_meaning", set(Value::Null)).await;
    assert_eq!(cfd(back), [wind]);
    // A word is no abbreviation.
    let bad = json!({ "paper": l.ids[0], "short": "turbine", "long": "x" });
    assert!(l.call("knowledge.set_meaning", bad).await.is_err());
}

#[tokio::test]
async fn a_paper_not_read_yet_is_not_read_for_its_meanings() {
    let Some(l) = lib_with(&[MANUAL], no_model(), &papers()).await else {
        return;
    };
    let ask = json!({ "paper": l.ids[0], "indexed_only": true });
    assert_eq!(cfd(l.ok("knowledge.meanings", ask).await), []);
    let status = l.ok("knowledge.index_status", json!({})).await;
    assert_eq!(status.as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn a_search_finds_both_meanings_and_says_which() {
    let Some(l) = library(no_model()).await else {
        return;
    };
    let r: PassageResults =
        serde_json::from_value(l.ok("knowledge.search", json!({ "query": "CFD" })).await).unwrap();
    for (n, long) in [
        (0, "contract for difference"),
        (1, "computational fluid dynamics"),
    ] {
        let hit = r
            .hits
            .iter()
            .find(|h| h.passage.paper.to_string() == l.ids[n])
            .unwrap_or_else(|| panic!("{long} is not found"));
        let said = hit.meaning.as_deref().unwrap_or_default().to_lowercase();
        assert_eq!(said, format!("cfd: {long}"));
    }
}

/// The model writes an abbreviation out in words of its own: the reader sees the paper's.
#[tokio::test]
async fn a_short_form_stands_for_what_the_paper_says() {
    let replay = Replay::new()
        .on("chat.step", common::ENOUGH)
        .on(
            "chat.answer",
            "The computed flow data (CFD) give the pressure [1].",
        )
        .on(
            "find.understand",
            r#"{"looking_for":"text","things":[{"thing":"turbulence model","names":["CFD"]}]}"#,
        )
        .on(
            "find.papers",
            r#"{"papers":[{"n":1,"why":"CFD (cash flow deficit) of a blade","fit":"yes"}]}"#,
        );
    let Some(l) = library(Inference::with_backend(Arc::new(replay))).await else {
        return;
    };
    let ask = json!({ "question": "What gives the pressure?", "scope": { "papers": [l.ids[1]] } });
    let said = l.ok("knowledge.paper_chat", ask).await;
    let answer = said["answer"].as_str().unwrap().to_lowercase();
    assert!(
        answer.contains("the computational fluid dynamics (cfd) give the pressure"),
        "{answer}"
    );

    // The quick summary of so short a text has no topics: the paper is found by its title.
    let titled = json!({ "id": l.ids[1], "title": "A turbulence model", "source": "user" });
    l.ok("workspace.set_paper_metadata", titled).await;
    common::digested(&l).await;
    let ask = json!({ "question": "turbulence model", "papers": [l.ids[1]] });
    let r = l.ok("knowledge.find", ask).await;
    let why = r["related"][0]["why"]
        .as_str()
        .unwrap_or_default()
        .to_lowercase();
    assert_eq!(why, "cfd (computational fluid dynamics) of a blade", "{r}");
}

#[tokio::test]
async fn the_chat_is_told_the_meaning_in_each_paper() {
    let shown = Arc::new(Mutex::new(String::new()));
    let seen = shown.clone();
    let replay =
        Replay::new()
            .on("chat.step", common::ENOUGH)
            .on_with("chat.answer", None, move |p| {
                let all: Vec<&str> = p.messages.iter().map(|m| m.content.as_str()).collect();
                *seen.lock().unwrap() = all.join("\n");
                "It is told [1].".into()
            });
    let Some(l) = library(Inference::with_backend(Arc::new(replay))).await else {
        return;
    };
    l.ok(
        "knowledge.paper_chat",
        json!({ "question": "What does CFD give?", "scope": { "papers": l.ids } }),
    )
    .await;
    let shown = shown.lock().unwrap().to_lowercase();
    for long in ["contract for difference", "computational fluid dynamics"] {
        let line = shown
            .lines()
            .find(|l| l.contains(&format!("cfd means {long}")));
        assert!(line.is_some_and(|l| l.starts_with("in \"")), "{shown}");
    }
}
