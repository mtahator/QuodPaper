//! Asking a model through the bus, with the command answered by the test.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use ep_bus::{Bus, CommandError, Cx, Permission, Spec, Stability};
use ep_inference_client::{Ask, Correction, Model, Sensitivity, unreadable};
use ep_inference_contract::{LlmRequest, LlmResponse, Usage};
use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::json;

/// A bus whose model says `content` and tells the tokens, and what it was asked.
fn answering(content: &'static str) -> (Arc<Bus>, Model, Arc<Mutex<Vec<LlmRequest>>>) {
    let bus = Arc::new(Bus::default());
    let asked = Arc::new(Mutex::new(vec![]));
    let (seen, hub) = (asked.clone(), Arc::downgrade(&bus));
    bus.register(
        Spec {
            name: "inference.complete",
            summary: "test",
            stability: Stability::Experimental,
            permission: Permission::read(),
        },
        move |_cx: Cx, r: LlmRequest| {
            let (seen, hub) = (seen.clone(), hub.clone());
            async move {
                if let (Some(s), Some(bus)) = (&r.stream, hub.upgrade()) {
                    for text in ["one ", "two"] {
                        for id in [s.id.as_str(), "other"] {
                            bus.events().publish(
                                "inference.token",
                                json!({ "id": id, "text": text }),
                                0,
                            );
                        }
                    }
                }
                seen.lock().push(r);
                Ok::<_, CommandError>(LlmResponse {
                    content: content.into(),
                    model: "m".into(),
                    route_reason: String::new(),
                    usage: Usage::default(),
                })
            }
        },
    )
    .unwrap();
    let model = Model::default();
    model.link().set(&bus);
    (bus, model, asked)
}

#[derive(Debug, PartialEq, Deserialize)]
struct Grade {
    grade: u32,
}

#[tokio::test]
async fn a_request_takes_the_mark_of_its_call() {
    let (_bus, model, asked) = answering(r#"{"grade":3}"#);
    let (cx, other) = (Cx::test(), Cx::test().detached());
    let ask = || Ask::new("t", "s", "q").data("d").tokens(16);
    {
        let _mark = model.mark(&cx, Sensitivity::Any);
        let said = model.json::<Grade>(&cx, ask()).await.unwrap();
        assert_eq!((said.value, said.model.as_str()), (Grade { grade: 3 }, "m"));
        model.text(&other, ask()).await.unwrap();
    }
    model.text(&cx, ask()).await.unwrap();
    let went: Vec<Sensitivity> = asked.lock().iter().map(|r| r.sensitivity).collect();
    assert_eq!(
        went,
        [
            Sensitivity::Any,
            Sensitivity::LocalOnly,
            Sensitivity::LocalOnly
        ]
    );
    let first = asked.lock()[0].clone();
    assert_eq!(
        (first.data.as_deref(), first.limits.max_tokens),
        (Some("d"), 16)
    );
}

#[tokio::test]
async fn an_answer_that_is_not_what_was_asked_is_unreadable() {
    let (_bus, model, _) = answering("no json");
    let e = model
        .json::<Grade>(&Cx::test(), Ask::new("t", "s", "q"))
        .await
        .unwrap_err();
    assert!(unreadable(&e));
    assert!(!unreadable(&CommandError::Cancelled));
}

#[tokio::test]
async fn only_the_tokens_of_its_own_answer_are_forwarded() {
    let (_bus, model, _) = answering("one two");
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let _task = model
        .tokens("mine", move |t| {
            let _ = tx.send(t.to_owned());
        })
        .unwrap();
    let ask = Ask::new("t", "s", "q").stream(Some("mine".into()));
    model.text(&Cx::test(), ask).await.unwrap();
    assert_eq!(rx.recv().await.as_deref(), Some("one "));
    assert_eq!(rx.recv().await.as_deref(), Some("two"));
    assert!(rx.try_recv().is_err());
}

#[tokio::test]
async fn an_answer_is_corrected_once_and_the_better_one_stands() {
    let (_bus, model, asked) = answering("good bad");
    let correct = |first: &'static str| {
        let model = model.clone();
        async move {
            model
                .corrected(
                    &Cx::test(),
                    Ask::new("t", "s", "q").stream(Some("x".into())),
                    Correction {
                        task: "t.correct",
                        words: "Wrong:",
                        first: first.into(),
                    },
                    |a| (!a.is_empty()).then(|| a.to_owned()),
                    |a| vec!["bad"; a.matches("bad").count()],
                    |f| format!("{f} is wrong"),
                )
                .await
                .unwrap()
        }
    };
    // Nothing wrong: not asked.
    assert_eq!(correct("good").await, ("good".into(), vec![]));
    assert!(asked.lock().is_empty());
    // Fewer faults: the new answer, with what is still wrong in it.
    assert_eq!(correct("bad bad").await, ("good bad".into(), vec!["bad"]));
    // As many: the first one stays.
    assert_eq!(correct("bad").await, ("bad".into(), vec!["bad"]));
    let asked = asked.lock();
    assert_eq!(asked.len(), 2, "once each");
    let last = &asked[0];
    assert_eq!(
        (last.task.as_str(), last.stream.is_none()),
        ("t.correct", true)
    );
    assert_eq!(last.messages.len(), 4);
    assert_eq!(
        last.messages[3].content,
        "Wrong:\n- bad is wrong\n- bad is wrong"
    );
}
