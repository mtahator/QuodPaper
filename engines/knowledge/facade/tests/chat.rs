//! Chatting with papers through the bus (KNO.5): real documents, recorded model replies.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{MANUAL, REPORT, lib, no_model};
use ep_inference::{Inference, Prepared, Replay};
use ep_knowledge::contract::{Chat, ChatInfo, ChatTurn, Passage, Tool, TurnStatus};
use serde_json::{Value, json};

/// The evidence lines the model was shown: `(n, text)`.
fn shown(p: &Prepared) -> Vec<(u32, String)> {
    p.messages
        .iter()
        .flat_map(|m| m.content.lines())
        .filter_map(|l| {
            let l = l.strip_prefix('[')?;
            let (n, rest) = l.split_once(']')?;
            Some((n.parse().ok()?, rest.to_string()))
        })
        .collect()
}

fn turn(v: Value) -> ChatTurn {
    serde_json::from_value(v).unwrap()
}

#[tokio::test]
async fn an_answer_cites_what_it_was_shown_and_wrong_numbers_are_taken_out() {
    let replay = Replay::new()
        .on("chat.step", common::ENOUGH)
        .on_with("chat.answer", None, |p| {
            let n = shown(p)[0].0;
            format!("The manual explains this [{n}]. It costs 987654 euros [{n}]. Also [99].")
        });
    let Some(l) = lib(&[MANUAL], Inference::with_backend(Arc::new(replay))).await else {
        return;
    };
    let t = turn(
        l.ok(
            "knowledge.paper_chat",
            json!({ "question": "How do I clean the grinder?", "scope": { "papers": [l.ids[0]] } }),
        )
        .await,
    );
    assert_eq!(t.status, TurnStatus::Partly, "{t:?}");
    assert!(!t.answer.contains("987654"), "{}", t.answer);
    assert_eq!(t.cites.len(), 1, "[99] was never shown");
    assert!(!t.cites[0].numbers_ok);
    assert_ne!(t.cites[0].quads.len(), 0);
    assert!(t.cites[0].page >= 1);
}

#[tokio::test]
async fn the_model_can_look_for_exact_words_before_it_answers() {
    let steps = Arc::new(AtomicUsize::new(0));
    let s = steps.clone();
    let Some(probe) = lib(&[MANUAL], no_model()).await else {
        return;
    };
    let ps: Vec<Passage> = serde_json::from_value(
        probe
            .ok("knowledge.passages", json!({ "paper": probe.ids[0] }))
            .await,
    )
    .unwrap();
    let word = ps
        .last()
        .unwrap()
        .text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 6)
        .max_by_key(|w| w.len())
        .unwrap()
        .to_string();
    let w = word.clone();
    let replay = Replay::new()
        .on_with("chat.step", None, move |_| {
            if s.fetch_add(1, Ordering::SeqCst) == 0 {
                json!({ "enough": false, "missing": "the exact words", "queries": [], "exact": [w], "sections": [] }).to_string()
            } else {
                common::ENOUGH.into()
            }
        })
        .on_with("chat.answer", None, |p| {
            let last = shown(p).last().unwrap().0;
            format!("It is said there [{last}].")
        });
    let Some(l) = lib(&[MANUAL], Inference::with_backend(Arc::new(replay))).await else {
        return;
    };
    let t = turn(
        l.ok(
            "knowledge.paper_chat",
            json!({ "question": "How do I clean the grinder?", "scope": { "papers": [l.ids[0]] } }),
        )
        .await,
    );
    assert_eq!(t.steps.len(), 1, "{t:?}");
    assert_eq!(t.steps[0].tool, Tool::FindInPaper);
    assert!(t.steps[0].hits > 0, "{word}");
    assert_eq!(t.status, TurnStatus::Supported);
    assert!(t.cites[0].passage.is_none(), "an exact hit, not a passage");
    assert!(
        t.cites[0]
            .quote
            .to_lowercase()
            .contains(&word.to_lowercase())
    );
}

#[tokio::test]
async fn what_the_papers_do_not_say_is_said_and_never_filled_in() {
    // The passages are enough to tell; the answer model, reading the passages again, says so too.
    let replay = Replay::new()
        .on("chat.step", common::ENOUGH)
        .on("chat.answer", "The paper does not say.");
    let Some(l) = lib(&[MANUAL], Inference::with_backend(Arc::new(replay))).await else {
        return;
    };
    let t = turn(
        l.ok(
            "knowledge.paper_chat",
            json!({ "question": "Which grinder setting suits Turkish coffee?", "scope": { "papers": [l.ids[0]] } }),
        )
        .await,
    );
    assert_eq!(t.status, TurnStatus::CannotAnswer);
    assert_eq!(t.answer, "The paper does not say.");
    assert_eq!(t.cites.len(), 0);
    // Nothing in the papers names it: no model is asked at all.
    let t = turn(
        l.ok(
            "knowledge.paper_chat",
            json!({ "question": "zygomorphic xylophones", "scope": { "papers": [l.ids[0]] } }),
        )
        .await,
    );
    assert_eq!(t.status, TurnStatus::CannotAnswer);
    assert!(t.model.is_none());
}

#[tokio::test]
async fn an_answer_to_something_else_is_a_refusal() {
    let asked = Arc::new(AtomicUsize::new(0));
    let ask = async |question: &str, answers: bool| {
        let n = asked.clone();
        let replay = Replay::new()
            .on("chat.step", common::ENOUGH)
            .on_with("chat.answer", None, |p| {
                format!("The manual explains the cleaning [{}].", shown(p)[0].0)
            })
            .on_with("chat.on_question", None, move |_| {
                n.fetch_add(1, Ordering::SeqCst);
                json!({ "answers": answers }).to_string()
            });
        let l = lib(&[MANUAL], Inference::with_backend(Arc::new(replay))).await?;
        let i = json!({ "question": question, "scope": { "papers": [l.ids[0]] } });
        Some(turn(l.ok("knowledge.paper_chat", i).await))
    };
    // Most of what it names stands nowhere in the manual, and the model says it is not answered.
    let elsewhere = "How many patients joined the clinical study of the grinder?";
    let Some(t) = ask(elsewhere, false).await else {
        return;
    };
    assert_eq!(t.status, TurnStatus::CannotAnswer, "{t:?}");
    assert_eq!(t.answer, "The paper does not say.");
    assert_eq!(t.cites.len(), 0);
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    // In other words it may be answered all the same.
    let t = ask(elsewhere, true).await.unwrap();
    assert_eq!(t.status, TurnStatus::Supported, "{t:?}");
    assert_eq!(asked.load(Ordering::SeqCst), 2);
    // A question on what the manual names is not looked at again.
    let t = ask("How do I clean the grinder?", false).await.unwrap();
    assert_eq!(t.status, TurnStatus::Supported, "{t:?}");
    assert_eq!(asked.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn an_answer_about_another_thing_that_says_so_is_a_refusal() {
    let ask = async |value: &'static str| {
        let replay = Replay::new()
            .on("chat.step", common::ENOUGH)
            .on_with("chat.answer", None, |p| {
                let n = shown(p)[0].0;
                format!(
                    "The weight of the grinder is not specified [{n}]. The manual explains the cleaning \
                     of the grinder in several steps and tells how often each of them is done [{n}]."
                )
            })
            .on_with("chat.answered", None, move |_| {
                json!({ "gives": value, "is_given": !value.is_empty() }).to_string()
            });
        let l = lib(&[MANUAL], Inference::with_backend(Arc::new(replay))).await?;
        let i =
            json!({ "question": "How do I clean the grinder?", "scope": { "papers": [l.ids[0]] } });
        Some(turn(l.ok("knowledge.paper_chat", i).await))
    };
    let Some(t) = ask("").await else {
        return;
    };
    assert_eq!(t.status, TurnStatus::CannotAnswer, "{t:?}");
    assert_eq!(t.answer, "The paper does not say.");
    let t = ask("The weight is not specified").await.unwrap();
    assert_eq!(t.status, TurnStatus::CannotAnswer, "{t:?}");
    // What is lacking is only a detail.
    let t = ask("explains the cleaning").await.unwrap();
    assert_ne!(t.status, TurnStatus::CannotAnswer, "{t:?}");
}

#[tokio::test]
async fn a_name_the_paper_never_uses_is_told_to_the_check_of_the_answer() {
    let replay = Replay::new()
        .on("chat.step", common::ENOUGH)
        .on_with("chat.answer", None, |p| {
            format!("The grinder is cleaned in steps [{}].", shown(p)[0].0)
        })
        .on_with("chat.answered", None, |p| {
            let told = p.messages.iter().any(|m| {
                m.content
                    .contains("the source never uses the name Swin Transformer")
            });
            json!({ "gives": if told { "" } else { "steps" }, "is_given": !told }).to_string()
        });
    let Some(l) = lib(&[MANUAL], Inference::with_backend(Arc::new(replay))).await else {
        return;
    };
    let q = "How do I clean the grinder with a Swin Transformer?";
    let i = json!({ "question": q, "scope": { "papers": [l.ids[0]] } });
    let t = turn(l.ok("knowledge.paper_chat", i).await);
    assert_eq!(t.status, TurnStatus::CannotAnswer, "{t:?}");
}

/// A summary of the manual, so long that it alone would fill the room of a small model.
async fn with_summary(l: &common::Lib) {
    let words = "The manual tells how the appliance is used and kept in order at home. ".repeat(13);
    let section = |n: u32| {
        json!({ "id": format!("s{n}"), "title": format!("Part {n}"), "level": 1, "pages": [n, n],
            "role": "other", "summary": words, "tags": [], "terms": [], "support": [], "source": "written" })
    };
    let digest = json!({ "version": ep_knowledge::contract::DIGEST_VERSION, "paper": l.ids[0], "pages": 6,
        "level": "full", "complete": true, "title": "User Manual", "summary": words,
        "sections": (1..=6).map(section).collect::<Vec<_>>(), "objects": [], "made_ms": 1 });
    // It is read back as a digest.
    serde_json::from_value::<ep_knowledge::contract::Digest>(digest.clone()).unwrap();
    let kept = json!({ "paper": l.ids[0], "data": digest });
    l.ok("workspace.save_digest", kept).await;
}

fn is_summary(text: &str) -> bool {
    text.contains("(summary of")
}

#[tokio::test]
async fn passages_are_not_pushed_out_by_the_summary() {
    let replay = Replay::new()
        .on("chat.step", common::ENOUGH)
        .on_with("chat.answer", None, |p| {
            let said = shown(p);
            let n = said.iter().find(|(_, t)| t.contains("every two weeks"));
            match n {
                Some((n, _)) => format!("Clean the burrs every two weeks [{n}]."),
                None => "The paper does not say.".into(),
            }
        });
    let r = replay.clone();
    let Some(l) = lib(&[MANUAL], Inference::with_backend(Arc::new(replay))).await else {
        return;
    };
    with_summary(&l).await;
    let i = json!({ "question": "How often are the burrs cleaned?", "mode": "understanding", "scope": { "papers": [l.ids[0]] } });
    let t = turn(l.ok("knowledge.paper_chat", i).await);
    assert_eq!(t.status, TurnStatus::Supported, "{t:?}");
    assert!(t.cites[0].quote.contains("every two weeks"));
    let seen = r.seen();
    let asked: Vec<_> = seen.iter().filter(|p| p.task == "chat.answer").collect();
    assert_eq!(asked.len(), 1, "the first try had the passage");
    let said = shown(asked[0]);
    let first = said.iter().position(|(_, t)| is_summary(t)).unwrap();
    assert!(first > 0 && said[..first].iter().all(|(_, t)| !is_summary(t)));
    let (sums, passages): (Vec<_>, Vec<_>) = said.iter().partition(|(_, t)| is_summary(t));
    // All of the manual was found: the summaries have only what is left of the room.
    assert!(sums.len() < 7, "{}", sums.len());
    assert!(passages.len() >= 3, "{}", passages.len());
}

#[tokio::test]
async fn passages_alone_before_giving_up() {
    let ask = async |second: &'static str| {
        let replay =
            Replay::new()
                .on("chat.step", common::ENOUGH)
                .on_with("chat.answer", None, move |p| {
                    let said = shown(p);
                    if said.iter().any(|(_, t)| is_summary(t)) {
                        return "The provided passages do not state how often [1].".into();
                    }
                    let n = said.iter().find(|(_, t)| t.contains("every two weeks"));
                    second.replace("{n}", &n.unwrap().0.to_string())
                });
        let r = replay.clone();
        let l = lib(&[MANUAL], Inference::with_backend(Arc::new(replay))).await?;
        with_summary(&l).await;
        let mut said = l.bus.events().subscribe("knowledge.chatting");
        let i = json!({ "question": "How often are the burrs cleaned?", "mode": "understanding",
            "scope": { "papers": [l.ids[0]] }, "stream": { "id": "s1" } });
        let t = turn(l.ok("knowledge.paper_chat", i).await);
        let mut texts = vec![];
        while let Ok(ep_bus::Recv::Event(e)) =
            tokio::time::timeout(std::time::Duration::from_millis(200), said.recv()).await
        {
            texts.extend(e.data["text"].as_str().map(str::to_string));
            if e.data["step"] == "done" {
                break;
            }
        }
        let asked = r.seen().iter().filter(|p| p.task == "chat.answer").count();
        Some((t, asked, texts))
    };
    let Some((t, asked, texts)) = ask("Clean the burrs every two weeks [{n}].").await else {
        return;
    };
    assert_eq!((t.status, asked), (TurnStatus::Supported, 2), "{t:?}");
    assert!(t.answer.contains("every two weeks"));
    // What is shown while it is made is one answer or the other, never both after each other.
    assert!(
        texts
            .iter()
            .all(|t| !(t.contains("do not state") && t.contains("Clean the")))
    );
    // Still nothing: said once, and never as "supported".
    let (t, asked, _) = ask("The passages do not mention this [{n}].")
        .await
        .unwrap();
    assert_eq!((t.status, asked), (TurnStatus::CannotAnswer, 2), "{t:?}");
    assert_eq!(t.answer, "The paper does not say.");
}

#[tokio::test]
async fn a_search_is_not_made_twice() {
    let rounds = Arc::new(AtomicUsize::new(0));
    let r = rounds.clone();
    let replay = Replay::new()
        .on_with("chat.step", None, move |_| {
            r.fetch_add(1, Ordering::SeqCst);
            // The question in another order, then the same new words again.
            json!({ "enough": false, "missing": "how", "exact": [], "sections": [],
                "queries": ["grinder clean", "motor cool", "cool motor"] })
            .to_string()
        })
        .on_with("chat.answer", None, |p| format!("So [{}].", shown(p)[0].0));
    let Some(l) = lib(&[MANUAL], Inference::with_backend(Arc::new(replay))).await else {
        return;
    };
    let i = json!({ "question": "How do I clean the grinder?", "scope": { "papers": [l.ids[0]] } });
    let t = turn(l.ok("knowledge.paper_chat", i).await);
    let searches: Vec<&str> = t.steps.iter().map(|s| s.input.as_str()).collect();
    assert_eq!(
        searches.iter().filter(|q| q.contains("motor")).count(),
        1,
        "{searches:?}"
    );
    assert!(!searches.contains(&"grinder clean"), "{searches:?}");
    assert!(rounds.load(Ordering::SeqCst) <= 2);
}

const TWO: &str = "How often are the burrs cleaned, and what is the rated voltage of the grinder?";

#[tokio::test]
async fn both_halves_are_searched() {
    let replay = Replay::new()
        .on("chat.step", common::ENOUGH)
        .on_with("chat.answer", None, |p| {
            let said = shown(p);
            let of = |w: &str| said.iter().find(|(_, t)| t.contains(w)).unwrap().0;
            format!(
                "The burrs are cleaned every two weeks [{}]. The rated voltage is 220-240 V [{}].",
                of("every two weeks"),
                of("Rated voltage")
            )
        })
        .on("chat.parts", r#"{"parts":[{"gives":"every two weeks","is_given":true},{"gives":"220-240 V","is_given":true}]}"#);
    let r = replay.clone();
    let Some(l) = lib(&[MANUAL], Inference::with_backend(Arc::new(replay))).await else {
        return;
    };
    let t = turn(
        l.ok(
            "knowledge.paper_chat",
            json!({ "question": TWO, "scope": { "papers": [l.ids[0]] } }),
        )
        .await,
    );
    let searched: Vec<&str> = t.steps.iter().map(|s| s.input.as_str()).collect();
    assert!(
        searched.contains(&"How often are the burrs cleaned?"),
        "{searched:?}"
    );
    assert!(
        searched.contains(&"What is the rated voltage of the grinder?"),
        "{searched:?}"
    );
    assert_eq!(t.cites.len(), 2, "{t:?}");
    assert!(!t.answer.contains("Not in the paper"), "{}", t.answer);
    let seen = r.seen();
    let asked = seen.iter().filter(|p| p.task == "chat.answer").count();
    assert_eq!(asked, 1, "both were answered at once");
}

#[tokio::test]
async fn a_missing_half_is_said() {
    // The first answer drops the second half; asked alone it is there, or it is not.
    let ask = async |alone: &'static str| {
        let replay = Replay::new()
            .on("chat.step", common::ENOUGH)
            .on_with("chat.answer", None, move |p| {
                let said = shown(p);
                let of = |w: &str| said.iter().find(|(_, t)| t.contains(w)).map(|(n, _)| *n);
                if p.messages.iter().any(|m| m.content.contains("Answer only this part")) {
                    let n = of("Rated voltage").unwrap_or(said[0].0);
                    return alone.replace("{n}", &n.to_string());
                }
                let n = of("every two weeks").unwrap();
                format!("The burrs are cleaned every two weeks [{n}].")
            })
            .on("chat.parts", r#"{"parts":[{"gives":"every two weeks","is_given":true},{"gives":"","is_given":false}]}"#);
        let l = lib(&[MANUAL], Inference::with_backend(Arc::new(replay))).await?;
        let i = json!({ "question": TWO, "scope": { "papers": [l.ids[0]] } });
        Some(turn(l.ok("knowledge.paper_chat", i).await))
    };
    let Some(t) = ask("The passages do not state this [{n}].").await else {
        return;
    };
    assert_eq!(t.status, TurnStatus::Partly, "{t:?}");
    assert!(
        t.answer
            .starts_with("The burrs are cleaned every two weeks")
    );
    assert!(
        t.answer
            .ends_with("Not in the paper: What is the rated voltage of the grinder?"),
        "{}",
        t.answer
    );
    let t = ask("The rated voltage is 220-240 V [{n}].").await.unwrap();
    assert_eq!(
        (t.status, t.cites.len()),
        (TurnStatus::Supported, 2),
        "{t:?}"
    );
    assert!(t.answer.contains("220-240 V") && !t.answer.contains("Not in the paper"));
}

#[tokio::test]
async fn a_half_taken_out_by_the_check_is_said() {
    // The second half gets a number that stands nowhere: its sentence goes, and the half is named.
    let replay = Replay::new()
        .on("chat.step", common::ENOUGH)
        .on_with("chat.answer", None, |p| {
            let said = shown(p);
            let n = said.iter().find(|(_, t)| t.contains("every two weeks"));
            let n = n.unwrap().0;
            format!("The burrs are cleaned every two weeks [{n}]. The rated voltage is 987 V [{n}].")
        })
        .on_with("chat.parts", None, |p| {
            let second = p.messages.iter().any(|m| m.content.contains("987"));
            let gives = if second { "987 V" } else { "" };
            format!(r#"{{"parts":[{{"gives":"every two weeks","is_given":true}},{{"gives":"{gives}","is_given":{second}}}]}}"#)
        });
    let Some(l) = lib(&[MANUAL], Inference::with_backend(Arc::new(replay))).await else {
        return;
    };
    let i = json!({ "question": TWO, "scope": { "papers": [l.ids[0]] } });
    let t = turn(l.ok("knowledge.paper_chat", i).await);
    assert_eq!(t.status, TurnStatus::Partly, "{t:?}");
    assert!(!t.answer.contains("987"), "{}", t.answer);
    assert!(
        t.answer.ends_with(
            "No answer that could be checked: What is the rated voltage of the grinder?"
        ),
        "{}",
        t.answer
    );
}

#[tokio::test]
async fn a_half_that_could_not_be_asked_is_said() {
    // The model answers the whole question without its second half, and fails when that is asked alone.
    let replay = Replay::new()
        .on("chat.step", common::ENOUGH)
        .on_with("chat.answer", Some("Its parts:"), |p| {
            let said = shown(p);
            let n = said.iter().find(|(_, t)| t.contains("every two weeks"));
            format!("The burrs are cleaned every two weeks [{}].", n.unwrap().0)
        })
        .on("chat.parts", r#"{"parts":[{"gives":"every two weeks","is_given":true},{"gives":"","is_given":false}]}"#);
    let Some(l) = lib(&[MANUAL], Inference::with_backend(Arc::new(replay))).await else {
        return;
    };
    let i = json!({ "question": TWO, "scope": { "papers": [l.ids[0]] } });
    let t = turn(l.ok("knowledge.paper_chat", i).await);
    assert_eq!(t.status, TurnStatus::Partly, "{t:?}");
    assert!(
        t.answer
            .ends_with("Not answered, the model failed: What is the rated voltage of the grinder?"),
        "{}",
        t.answer
    );
}

#[tokio::test]
async fn chats_are_kept_go_on_with_their_history_and_can_be_renamed_and_removed() {
    let replay = Replay::new()
        .on("chat.step", common::ENOUGH)
        .on_with("chat.answer", None, |p| format!("Yes [{}].", shown(p)[0].0));
    let r = replay.clone();
    let Some(l) = lib(&[MANUAL, REPORT], Inference::with_backend(Arc::new(replay))).await else {
        return;
    };
    let scope = json!({ "papers": [l.ids[0], l.ids[1]] });
    l.ok(
        "knowledge.paper_chat",
        json!({ "question": "What is the grinder for?", "scope": scope }),
    )
    .await;
    let list: Vec<ChatInfo> =
        serde_json::from_value(l.ok("knowledge.chats", json!({})).await).unwrap();
    assert_eq!(list.len(), 1);
    let id = list[0].id.clone();
    assert_eq!(list[0].title, "What is the grinder for?");
    l.ok(
        "knowledge.paper_chat",
        json!({ "chat": id, "question": "And how is it cleaned?" }),
    )
    .await;
    let requests = r.seen();
    let answer_req = requests
        .iter()
        .rev()
        .find(|p| p.task == "chat.answer")
        .unwrap();
    assert!(
        answer_req
            .messages
            .iter()
            .any(|m| m.content.contains("What is the grinder for?")),
        "the history goes with the question"
    );
    let c: Chat =
        serde_json::from_value(l.ok("knowledge.chat", json!({ "id": id })).await).unwrap();
    assert_eq!(c.turns.len(), 2);
    assert_eq!(
        c.scope.papers.as_ref().unwrap().len(),
        2,
        "the scope is fixed"
    );
    // Papers of both are shown with their titles.
    assert!(
        answer_req
            .messages
            .iter()
            .any(|m| m.content.contains(", p. "))
    );
    l.ok(
        "knowledge.rename_chat",
        json!({ "id": id, "title": "Grinder" }),
    )
    .await;
    let about: Vec<ChatInfo> = serde_json::from_value(
        l.ok(
            "knowledge.chats",
            json!({ "scope": { "papers": [l.ids[1]] } }),
        )
        .await,
    )
    .unwrap();
    assert_eq!(about[0].title, "Grinder");
    l.ok("knowledge.remove_chat", json!({ "id": id })).await;
    assert_eq!(l.ok("knowledge.chats", json!({})).await, json!([]));
    let gone = l
        .call(
            "knowledge.paper_chat",
            json!({ "chat": id, "question": "x" }),
        )
        .await;
    assert!(gone.is_err());
}

#[tokio::test]
async fn without_a_model_the_passages_found_are_given_as_unsupported() {
    let Some(l) = lib(&[MANUAL], no_model()).await else {
        return;
    };
    let t = turn(
        l.ok(
            "knowledge.paper_chat",
            json!({ "question": "How do I clean the burrs?", "scope": { "papers": [l.ids[0]] } }),
        )
        .await,
    );
    assert_eq!(t.status, TurnStatus::Unsupported);
    assert!(!t.cites.is_empty() && t.cites.len() <= 3);
    assert!(t.model.is_none());
    assert!(t.fault.is_some(), "what was asked says why: {t:?}");
    // A question naming a section reads it and goes straight to the answer: still no failure.
    let t = turn(
        l.ok(
            "knowledge.paper_chat",
            json!({ "question": "Which methods are described in the introduction?", "scope": { "papers": [l.ids[0]] } }),
        )
        .await,
    );
    assert!(
        t.plan.as_ref().is_some_and(|p| !p.roles.is_empty()),
        "{t:?}"
    );
    assert_eq!(t.status, TurnStatus::Unsupported, "{t:?}");
    assert!(!t.cites.is_empty(), "the passages read are given");
}

#[tokio::test]
async fn an_unusable_look_for_more_does_not_cost_the_answer() {
    let replay = Replay::new()
        .on("chat.step", "{\"enough\": false, \"missing\": \"the")
        .on_with("chat.answer", None, |p| {
            format!("The manual explains this [{}].", shown(p)[0].0)
        });
    let Some(l) = lib(&[MANUAL], Inference::with_backend(Arc::new(replay))).await else {
        return;
    };
    let ask =
        json!({ "question": "How do I clean the grinder?", "scope": { "papers": [l.ids[0]] } });
    let t = turn(l.ok("knowledge.paper_chat", ask).await);
    assert!(t.answer.contains("explains this"), "{t:?}");
    assert!(
        !t.cites.is_empty() && t.status != TurnStatus::Unsupported,
        "{t:?}"
    );
}

#[tokio::test]
async fn an_answer_is_seen_while_it_is_made() {
    let replay = Replay::new()
        .on("chat.step", common::ENOUGH)
        .on_with("chat.answer", None, |p| {
            format!("It grinds coffee beans evenly [{}].", shown(p)[0].0)
        });
    let Some(l) = lib(&[MANUAL], Inference::with_backend(Arc::new(replay))).await else {
        return;
    };
    let mut sub = l.bus.events().subscribe("knowledge.chatting");
    let t = turn(
        l.ok(
            "knowledge.paper_chat",
            json!({ "question": "What is the grinder for?", "scope": { "papers": [l.ids[0]] }, "stream": { "id": "s1" } }),
        )
        .await,
    );
    let mut steps = vec![];
    while let Ok(Some(e)) = tokio::time::timeout(std::time::Duration::from_millis(200), async {
        match sub.recv().await {
            ep_bus::Recv::Event(e) => Some(e),
            _ => None,
        }
    })
    .await
    {
        assert_eq!(e.data["id"], "s1");
        steps.push(e.data["step"].as_str().unwrap().to_string());
        if e.data["step"] == "done" {
            assert_eq!(e.data["turn"]["answer"], json!(t.answer));
            break;
        }
    }
    assert_eq!(steps.first().map(String::as_str), Some("planning"));
    assert!(steps.contains(&"searching".to_string()));
    assert!(steps.contains(&"answering".to_string()));
    assert_eq!(steps.last().map(String::as_str), Some("done"));
}

/// When the passages are not enough the model says what is missing and where to look: the
/// sections it names are read, and its searches made, before it answers (B4).
#[tokio::test]
async fn the_model_reads_the_sections_it_asks_for_before_it_answers() {
    let rounds = Arc::new(AtomicUsize::new(0));
    let r = rounds.clone();
    let replay = Replay::new()
        .on_with("chat.step", None, move |_| {
            if r.fetch_add(1, Ordering::SeqCst) == 0 {
                json!({ "enough": false, "missing": "what they conclude", "queries": ["prediction error"], "exact": [], "sections": ["conclusion"] }).to_string()
            } else {
                json!({ "enough": true, "missing": "", "queries": [], "exact": [], "sections": [] }).to_string()
            }
        })
        .on_with("chat.answer", None, |p| {
            let last = shown(p).last().unwrap().0;
            format!("They say so [{last}].")
        });
    let Some(l) = lib(
        &[".fixtures/papers/arxiv-2111.12066v2.pdf"],
        Inference::with_backend(Arc::new(replay)),
    )
    .await
    else {
        return;
    };
    let t = turn(
        l.ok(
            "knowledge.paper_chat",
            json!({ "question": "How large is the prediction error?", "scope": { "papers": [l.ids[0]] } }),
        )
        .await,
    );
    assert_eq!(
        rounds.load(Ordering::SeqCst),
        2,
        "asked again after looking"
    );
    let read = t
        .steps
        .iter()
        .find(|s| s.tool == Tool::ReadSection && s.input == "Conclusion")
        .expect("the conclusion was read");
    assert!(read.hits > 0, "{t:?}");
    assert!(
        t.steps
            .iter()
            .any(|s| s.tool == Tool::Search && s.input == "prediction error")
    );
    assert!(t.plan.is_some());
}

/// Stop keeps the question, and what was said, wherever it lands: in a new chat and in a kept one.
#[tokio::test]
async fn a_stopped_question_is_kept() {
    let long = "The manual explains this [1]. ".repeat(2000);
    let model = Replay::new()
        .on("chat.step", common::ENOUGH)
        .on("chat.answer", &long);
    let Some(l) = lib(&[MANUAL], Inference::with_backend(Arc::new(model))).await else {
        return;
    };
    let q = "How do I clean the grinder?";
    let new = json!({ "question": q, "scope": { "papers": [l.ids[0]] } });
    let c = common::stopped(&l, "knowledge.paper_chat", new, true).await;
    assert_eq!(c["turns"][0]["question"], q);
    assert_eq!(c["turns"][0]["status"], "stopped");
    let next = json!({ "question": "And then?", "chat": c["id"] });
    let c = common::stopped(&l, "knowledge.paper_chat", next, false).await;
    assert_eq!(c["turns"][1]["status"], "stopped");
    let said = c["turns"][1]["answer"].as_str().unwrap();
    assert!(said.starts_with("The"), "{said}");
}

#[tokio::test]
async fn the_library_chat_goes_on_without_a_removed_paper() {
    let told = Arc::new(std::sync::Mutex::new(String::new()));
    let seen = told.clone();
    let replay =
        Replay::new()
            .on("chat.step", common::ENOUGH)
            .on_with("chat.answer", None, move |p| {
                let all: Vec<&str> = p.messages.iter().map(|m| m.content.as_str()).collect();
                seen.lock().unwrap().push_str(&all.join("\n"));
                format!("It is explained here [{}].", shown(p)[0].0)
            });
    let inference = Inference::with_backend(Arc::new(replay));
    let Some(l) = lib(&[MANUAL, REPORT], inference.clone()).await else {
        return;
    };
    for id in &l.ids {
        l.ok("knowledge.index_paper", json!({ "paper": id })).await;
    }
    l.ok("workspace.remove_papers", json!({ "ids": [l.ids[1]] }))
        .await;
    // At once, and opened again, when the workspace has deleted it for good; the index still has its
    // passages.
    for (again, scope) in [
        (false, json!({})),
        (false, json!({ "papers": l.ids })),
        (true, json!({})),
        (true, json!({ "papers": l.ids })),
    ] {
        if again {
            l.ok("workspace.open_default_library", Value::Null).await;
        }
        told.lock().unwrap().clear();
        let t = turn(
            l.ok(
                "knowledge.paper_chat",
                json!({ "question": "How do I clean the grinder, and what was the revenue?", "scope": scope }),
            )
            .await,
        );
        assert!(!t.cites.is_empty(), "{scope}: {t:?}");
        assert!(
            t.cites.iter().all(|c| c.paper.to_string() == l.ids[0]),
            "{scope}: {t:?}"
        );
        // Not one passage of it goes to the model either.
        let told = told.lock().unwrap().clone();
        assert!(told.contains("grinder"), "{told}");
        assert!(!told.contains("Northwind"), "{again} {scope}: {told}");
    }
}
