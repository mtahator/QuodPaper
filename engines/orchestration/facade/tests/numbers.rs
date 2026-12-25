//! Questions on numbers in tables (`fixtures/golden/chat/numbers.toml`,
//! docs/design/harness-2026-12-22.md §6), with the layout model and the language model.
//! `reading` measures the tools alone; `answers` the chat, before the table check, with it and
//! with the tools.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::cast_precision_loss
)]

#[path = "../../../knowledge/facade/tests/common/mod.rs"]
mod common;

use std::sync::Arc;
use std::time::Instant;

use common::{Instead, Lib, lib_with, no_model, root};
use ep_inference::Inference;
use ep_knowledge::contract::{ChatTurn, TurnStatus};
use ep_orchestration::Orchestration;
use ep_orchestration::contract::{ChosenBy, Gathered, ToolResult};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize, Clone)]
struct Case {
    paper: String,
    q: String,
    #[serde(default)]
    page: u32,
    #[serde(default)]
    expect: Vec<String>,
    #[serde(default = "yes")]
    answerable: bool,
    #[serde(default)]
    computed: bool,
    /// Other pages that answer it too.
    #[serde(default)]
    also: Vec<u32>,
    #[serde(default)]
    mode: Option<String>,
    /// Asked as Facts and as Understanding.
    #[serde(default)]
    both: bool,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
struct Set {
    case: Vec<Case>,
}

/// The cases; `EP_NUMBERS_PAPER=2111` keeps those of papers whose file names hold it.
fn cases() -> Vec<Case> {
    cases_of("numbers.toml")
}

fn cases_of(set: &str) -> Vec<Case> {
    let t = std::fs::read_to_string(root().join("fixtures/golden/chat").join(set)).unwrap();
    let only = std::env::var("EP_NUMBERS_PAPER").unwrap_or_default();
    let s: Set = toml::from_str(&t).unwrap();
    s.case
        .into_iter()
        .filter(|c| c.paper.contains(&only))
        .collect()
}

/// The rules send each of them to the tables (no model, no paper needed).
#[test]
fn every_question_on_numbers_looks_at_the_tables() {
    for c in cases() {
        let tools = ep_orchestration_core::route::route(&c.q);
        assert!(tools.iter().any(|t| t.tool == "table"), "{}", c.q);
    }
}

/// Whether a word or number stands in a text by itself: "4" is not in "0.436".
fn stands_in(text: &str, w: &str) -> bool {
    let t = text.to_lowercase();
    let w = w.to_lowercase();
    let part = |c: Option<char>, d: Option<char>| match c {
        Some(c) if c.is_alphanumeric() => true,
        Some('.' | ',') => d.is_some_and(|d| d.is_ascii_digit()),
        _ => false,
    };
    t.match_indices(&w).any(|(i, _)| {
        let (mut before, mut after) = (t[..i].chars().rev(), t[i + w.len()..].chars());
        let letters = w.chars().all(char::is_alphabetic);
        let (b, bb) = (before.next(), before.next());
        let (a, aa) = (after.next(), after.next());
        // A unit may follow a number at once: "20309.8s".
        let unit = !letters && a.is_some_and(char::is_alphabetic);
        !part(b, bb) && (unit || letters && w.len() > 3 || !part(a, aa))
    })
}

fn holds(text: &str, expect: &[String]) -> bool {
    // The numbers of the cites are no answer.
    let mut plain = String::new();
    let mut inside = false;
    for c in text.chars() {
        match c {
            '[' => inside = true,
            ']' => inside = false,
            c if !inside => plain.push(c),
            _ => {}
        }
    }
    let said = |text: &str, e: &String| e.split('|').any(|w| stands_in(text, w));
    // An answer that ends in another value is wrong, also when the right one stands before it.
    let last = plain
        .to_lowercase()
        .rfind("answer:")
        .and_then(|at| plain.get(at..));
    expect.iter().all(|e| said(&plain, e)) && last.is_none_or(|l| expect.iter().any(|e| said(l, e)))
}

#[test]
fn a_number_is_only_found_by_itself() {
    assert!(stands_in("It takes 4 minutes.", "4") && !stands_in("It is 0.436.", "4"));
    assert!(!stands_in("It is 14.", "4") && !stands_in("It is 4.5.", "4"));
    assert!(stands_in("It is 4.", "4") && stands_in("the 30,000 epochs", "30,000"));
    assert!(stands_in("It took 20309.8s.", "20309.8") && !stands_in("It is 0.0043.", "0.004"));
    assert!(!holds("The error is small [4].", &["4".into()]));
    assert!(!holds(
        "It is 6.0 in 2055. Final answer: 5.0",
        &["6.0".into()]
    ));
    assert!(holds("Answer: 6.0 [1]", &["6.0".into()]));
}

#[test]
fn the_set_is_big_enough_and_well_formed() {
    let all = cases();
    assert!(std::env::var_os("EP_NUMBERS_PAPER").is_some() || all.len() >= 20);
    for c in all.iter().filter(|c| c.answerable) {
        assert!(c.page > 0 && !c.expect.is_empty(), "{}", c.q);
    }
}

/// The questions both ways of answering are measured with.
fn asked_both_ways() -> Vec<Case> {
    let all = [cases_of("numbers.toml"), cases_of("questions.toml")].concat();
    all.into_iter().filter(|c| c.both).collect()
}

#[test]
fn the_questions_for_both_ways_are_nineteen_and_five() {
    let all = asked_both_ways();
    let answered = all.iter().filter(|c| c.answerable).count();
    let some = std::env::var_os("EP_NUMBERS_PAPER").is_some();
    assert!(some || (answered, all.len() - answered) == (19, 5));
}

/// The model that answers. With `EP_API_BASE`, `EP_API_KEY` and `EP_API_MODEL` set it is *Hybrid*, as
/// in the app: chat and reading go to that server, the rest stays here. Only published papers.
async fn model() -> Option<Arc<Inference>> {
    let m = common::real_model()?;
    let set = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    let (Some(address), Some(key), Some(model)) =
        (set("EP_API_BASE"), set("EP_API_KEY"), set("EP_API_MODEL"))
    else {
        return Some(m);
    };
    m.use_keys(Arc::new(ep_os::fake::MemoryKeyStore::default()));
    let bus = Arc::new(ep_bus::Bus::default());
    m.register(&bus).unwrap();
    let call =
        async |c: &str, i: serde_json::Value| bus.call(ep_bus::Envelope::new(c, i)).await.unwrap();
    let s = call(
        "inference.add_server",
        json!({ "kind": "openai", "name": "api", "address": address, "key": key }),
    )
    .await;
    call(
        "inference.set_server_models",
        json!({ "id": s["id"], "models": [model] }),
    )
    .await;
    let c = call(
        "inference.check_server_model",
        json!({ "id": s["id"], "model": model }),
    )
    .await;
    println!("check: {}", c["checks"]);
    call("inference.choose", json!({ "runs": "hybrid" })).await;
    Some(m)
}

async fn library(
    all: &[Case],
    model: Arc<Inference>,
    instead: &Instead,
) -> Option<(Lib, Vec<String>)> {
    if std::env::var_os("EP_MODELS_DIR").is_none() {
        eprintln!("skipped: EP_MODELS_DIR (the layout model) is not set");
        return None;
    }
    let mut files: Vec<String> = all.iter().map(|c| c.paper.clone()).collect();
    files.sort();
    files.dedup();
    let paths: Vec<String> = files
        .iter()
        .map(|f| format!(".fixtures/papers/{f}"))
        .collect();
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    let l = lib_with(&refs, model, instead).await?;
    ep_understanding::Understanding::new()
        .register(&l.bus)
        .unwrap();
    Orchestration::new().register(&l.bus).unwrap();
    // The papers are prepared, as after they are opened in the Reader.
    for p in l
        .ok(
            "workspace.list_papers",
            json!({ "limit": 100, "offset": 0, "sort": "added" }),
        )
        .await
        .as_array()
        .unwrap()
    {
        l.ok("document.contents", json!({ "file": p["file"] }))
            .await;
    }
    Some((l, files))
}

fn id<'a>(l: &'a Lib, files: &[String], c: &Case) -> &'a str {
    &l.ids[files.iter().position(|f| *f == c.paper).unwrap()]
}

/// `EP_MODELS_DIR=… cargo test -p ep-orchestration --release --test numbers reading -- --ignored --nocapture`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the layout model (EP_MODELS_DIR)"]
async fn reading_the_right_table() {
    let all = cases();
    let Some((l, files)) = library(&all, no_model(), &vec![]).await else {
        return;
    };
    let (mut first, mut cells, mut n, mut asked) = (0, 0, 0, 0);
    for c in all.iter().filter(|c| c.answerable) {
        let i = json!({ "tool": "table", "query": c.q, "papers": [id(&l, &files, c)] });
        let r: ToolResult =
            serde_json::from_value(l.ok("orchestration.use_tool", i).await).unwrap();
        let on = r.facts.iter().take(2).any(|f| f.page == c.page);
        let said: String = r
            .facts
            .iter()
            .take(2)
            .filter_map(|f| f.said.clone())
            .collect::<Vec<_>>()
            .join(" ");
        let has = holds(&said, &c.expect);
        n += 1;
        first += usize::from(on);
        if !c.computed {
            asked += 1;
            cells += usize::from(has);
        }
        println!(
            "{} {} {} ms {:?} p{:?} - {}",
            if on { "page" } else { "MISS" },
            if c.computed {
                "computed"
            } else if has {
                "cells"
            } else {
                "-----"
            },
            r.ms,
            r.status,
            r.facts.iter().map(|f| f.page).collect::<Vec<_>>(),
            c.q
        );
    }
    println!("tables: right page {first}/{n}, all cells asked for {cells}/{asked}");
}

/// `EP_NUMBERS=before|check|tools EP_LLM_DIR=… EP_MODELS_DIR=… cargo test -p ep-orchestration
/// --release --test numbers answers -- --ignored --nocapture`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs both models (EP_LLM_DIR, EP_MODELS_DIR)"]
async fn answers_with_the_real_model() {
    // `EP_ASK="Transformer|largest"` keeps the questions that hold one of these; `EP_TIMES=4` asks each so often.
    let ask = std::env::var("EP_ASK").unwrap_or_default();
    let times = std::env::var("EP_TIMES").map_or(1, |t| t.parse().unwrap());
    let all: Vec<Case> = cases()
        .into_iter()
        .filter(|c| ask.split('|').any(|a| c.q.contains(a)))
        .flat_map(|c| vec![c; times])
        .collect();
    let how = std::env::var("EP_NUMBERS").unwrap_or_else(|_| "tools".into());
    // Before the table check: no table is seen on a page.
    let instead: Instead = if how == "before" {
        vec![(
            "document.objects",
            |i| json!({ "page": i["page"], "objects": [], "detected": true }),
        )]
    } else {
        vec![]
    };
    let Some(model) = model().await else {
        return;
    };
    let Some((l, files)) = library(&all, model, &instead).await else {
        return;
    };
    let command = if how == "tools" {
        "orchestration.chat"
    } else {
        "knowledge.paper_chat"
    };
    let (mut right, mut wrong, mut n, mut refused, mut not, mut ms) = (0, 0, 0, 0, 0, 0);
    for c in &all {
        let t0 = Instant::now();
        let i = json!({ "question": c.q, "scope": { "papers": [id(&l, &files, c)] }, "stream": { "id": "s" } });
        let mut said = l.bus.events().subscribe("");
        let steps = tokio::spawn(async move {
            let mut out = vec![];
            loop {
                match said.recv().await {
                    ep_bus::Recv::Event(e) => {
                        if let Some(d) = e.data["detail"].as_str() {
                            out.push(format!("{:>6} ms  {d}", t0.elapsed().as_millis()));
                        }
                        if e.kind == "knowledge.chatting" && e.data["step"] == "done" {
                            return out;
                        }
                    }
                    ep_bus::Recv::Missed(_) => {}
                    ep_bus::Recv::Closed => return out,
                }
            }
        });
        let t: ChatTurn = serde_json::from_value(l.ok(command, i).await).unwrap();
        let took = t0.elapsed().as_millis();
        ms += took;
        for s in steps.await.unwrap() {
            println!("     {s}");
        }
        let declined = t.status == TurnStatus::CannotAnswer;
        let ok = if c.answerable {
            n += 1;
            let ok = holds(&t.answer, &c.expect);
            right += usize::from(ok);
            wrong += usize::from(!ok && !declined);
            ok
        } else {
            not += 1;
            refused += usize::from(declined);
            declined
        };
        println!(
            "{} {took} ms {:?} p{:?} - {} -> {}",
            if ok { "ok  " } else { "MISS" },
            t.status,
            t.cites.iter().map(|x| x.page).collect::<Vec<_>>(),
            c.q,
            t.answer.replace('\n', " / ")
        );
    }
    println!(
        "{how}: right {right}/{n}, not right and not refused {wrong}, cannot answer {refused}/{not}, {:.1} s each",
        ms as f32 / 1000.0 / all.len() as f32
    );
}

/// *Understanding* finds the plain facts that *Facts* finds (one fewer at most), and says as well
/// when the paper does not have them. `EP_WAYS=understanding` asks one way only.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs both models (EP_LLM_DIR, EP_MODELS_DIR)"]
async fn understanding_finds_what_facts_finds() {
    let all = asked_both_ways();
    let Some(model) = model().await else {
        return;
    };
    let Some((l, files)) = library(&all, model, &vec![]).await else {
        return;
    };
    // One judge for every way and every run: results before and after a change can only be compared when
    // the same one judged both. Numbers are judged by `holds` (a "5" in a cite or in "258" is none).
    let numbers: Vec<String> = cases().into_iter().map(|c| c.q).collect();
    let ways = std::env::var("EP_WAYS").unwrap_or_else(|_| "facts,understanding".into());
    let mut right = vec![];
    for way in ways.split(',') {
        let (mut found, mut refused, mut supported_wrongly) = (0, 0, 0);
        for c in &all {
            let t0 = Instant::now();
            let i =
                json!({ "question": c.q, "scope": { "papers": [id(&l, &files, c)] }, "mode": way });
            let t: ChatTurn = serde_json::from_value(l.ok("orchestration.chat", i).await).unwrap();
            let declined = t.status == TurnStatus::CannotAnswer;
            let low = t.answer.to_lowercase().replace('-', " ");
            let said = |e: &String| {
                e.split('|')
                    .any(|a| low.contains(&a.to_lowercase().replace('-', " ")))
            };
            let ok = if c.answerable {
                let right = if numbers.contains(&c.q) {
                    holds(&t.answer, &c.expect)
                } else {
                    c.expect.iter().all(said)
                };
                let ok = !declined && right;
                found += usize::from(ok);
                ok
            } else {
                refused += usize::from(declined);
                supported_wrongly += usize::from(t.status == TurnStatus::Supported);
                declined
            };
            println!(
                "{way} {} {} ms {:?} - {} -> {}",
                if ok { "ok  " } else { "MISS" },
                t0.elapsed().as_millis(),
                t.status,
                c.q,
                t.answer.replace('\n', " / ")
            );
        }
        println!(
            "{way}: right {found}/19, refused {refused}/5, said to be supported {supported_wrongly}"
        );
        right.push(found);
    }
    if let [facts, understanding] = right[..] {
        assert!(
            understanding + 1 >= facts,
            "{understanding} against {facts}"
        );
    }
}

/// What the tools give the chat for each question, and who chose them.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs both models (EP_LLM_DIR, EP_MODELS_DIR)"]
async fn gathering_the_facts() {
    let all = cases();
    let Some(model) = model().await else {
        return;
    };
    let Some((l, files)) = library(&all, model, &vec![]).await else {
        return;
    };
    let (mut held, mut asked) = (0, 0);
    for c in &all {
        let i = json!({ "question": c.q, "papers": [id(&l, &files, c)] });
        let g: Gathered = serde_json::from_value(l.ok("orchestration.gather", i).await).unwrap();
        let said: Vec<String> = g
            .facts
            .iter()
            .map(|f| f.said.clone().unwrap_or_else(|| f.quote.clone()))
            .collect();
        let has = c.answerable && holds(&said.join(" "), &c.expect);
        asked += usize::from(c.answerable);
        held += usize::from(has);
        println!("{} {}", if has { "held" } else { "----" }, c.q);
        for call in &g.trace {
            println!("    {call:?}");
        }
        for f in &g.facts {
            let s = f.said.as_deref().unwrap_or(&f.quote);
            println!(
                "    p{} {}: {}",
                f.page,
                f.tool,
                s.chars().take(260).collect::<String>().replace('\n', " / ")
            );
        }
    }
    println!("facts hold the answer: {held}/{asked}");
}

/// The golden questions of the chat, not on numbers: where the tools add something, the answer with
/// it beside the answer without. Where they add nothing both ask the same.
/// `EP_ONLY="inverse problem|Markov"` keeps the questions that hold one of these, with their
/// answers in full; `EP_TIMES=5` asks each so often.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs both models (EP_LLM_DIR, EP_MODELS_DIR)"]
async fn ordinary_questions_are_answered_as_well() {
    let only = std::env::var("EP_ONLY").unwrap_or_default();
    let mut all = cases_of("questions.toml");
    all.retain(|c| only.split('|').any(|o| c.q.contains(o)));
    let times = std::env::var("EP_TIMES").map_or(1, |t| t.parse().unwrap());
    let Some(model) = model().await else {
        return;
    };
    let Some((l, files)) = library(&all, model, &vec![]).await else {
        return;
    };
    let (mut same, mut asked) = (0, 0);
    // [without, with]: the page is cited, the words are there, or it is refused as it should.
    let (mut pages, mut words, mut refused, mut ms) = ([0; 2], [0; 2], [0; 2], [0; 2]);
    let (mut answerable, mut not) = (0, 0);
    for c in all.iter().flat_map(|c| std::iter::repeat_n(c, times)) {
        let paper = id(&l, &files, c);
        let i = json!({ "question": c.q, "papers": [paper] });
        let g: Gathered = serde_json::from_value(l.ok("orchestration.gather", i).await).unwrap();
        // The chat has the tools the rules choose; not those the model may ask for here.
        let ruled = g.trace.iter().any(|t| t.chosen_by == ChosenBy::Rules);
        if g.facts.is_empty() || !ruled {
            same += 1;
            continue;
        }
        asked += 1;
        answerable += usize::from(c.answerable);
        not += usize::from(!c.answerable);
        let mut line = String::new();
        for (k, command) in ["knowledge.paper_chat", "orchestration.chat"]
            .iter()
            .enumerate()
        {
            let t0 = Instant::now();
            let i = json!({ "question": c.q, "scope": { "papers": [paper] },
                            "mode": c.mode.as_deref().unwrap_or("facts") });
            let t: ChatTurn = serde_json::from_value(l.ok(command, i).await).unwrap();
            ms[k] += t0.elapsed().as_millis();
            // "feature-engineered" is "feature engineered".
            let low = t.answer.to_lowercase().replace('-', " ");
            let page = t
                .cites
                .iter()
                .any(|x| x.page == c.page || c.also.contains(&x.page));
            let said = c.expect.iter().all(|e| {
                e.split('|')
                    .any(|a| low.contains(&a.to_lowercase().replace('-', " ")))
            });
            let no = t.status == TurnStatus::CannotAnswer;
            if c.answerable {
                pages[k] += usize::from(page);
                words[k] += usize::from(said);
                line.push(if page { 'p' } else { '-' });
                line.push_str(if said { "w " } else { "- " });
            } else {
                refused[k] += usize::from(no);
                line += if no { "no " } else { "?? " };
            }
            if !only.is_empty() {
                let steps: Vec<_> = t.steps.iter().map(|s| (&s.input, s.hits)).collect();
                println!(
                    "  {command} {:?} {steps:?}\n    {}",
                    t.status,
                    t.answer.replace('\n', " / ")
                );
                for x in &t.cites {
                    println!("    [{}] p{} {}", x.n, x.page, x.quote.replace('\n', " "));
                }
            }
        }
        let tools: Vec<_> = g.facts.iter().map(|f| f.page).collect();
        println!("{line} p{tools:?} - {}", c.q);
    }
    println!(
        "same request {same}, asked both ways {asked}; without and with the tools: cites the page {pages:?} and expected words {words:?} of {answerable}, refused {refused:?} of {not}, ms {ms:?}"
    );
}
