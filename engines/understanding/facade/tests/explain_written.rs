//! `understanding.explain_span` on a small written paper behind the Document engine's command
//! names (no `PDFium`, no fetched paper): the draft streams, and the check decides the status.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope, Permission, Recv, Spec, Stability};
use ep_inference::{Inference, Replay};
use ep_types::{BlobRef, Hash, MediaType};
use ep_understanding::Understanding;
use ep_understanding::contract::{ExplainStatus, Explanation};
use serde_json::{Value, json};

const PAGE: &str = "The agent acts in a Markov Decision Process (MDP) of the building.";

fn on(bus: &Arc<Bus>, name: &'static str, f: impl Fn() -> Value + Send + Sync + 'static) {
    let f = Arc::new(f);
    bus.register(
        Spec {
            name,
            summary: "",
            stability: Stability::Experimental,
            permission: Permission::read(),
        },
        move |_cx, _i: Value| {
            let f = f.clone();
            async move { Ok::<Value, CommandError>(f()) }
        },
    )
    .unwrap();
}

fn world(replay: Replay) -> Arc<Bus> {
    let bus = Arc::new(Bus::default());
    on(
        &bus,
        "document.text",
        || json!({ "page": 1, "text": PAGE, "boxes": [], "words": [], "lines": [], "unknown": 0 }),
    );
    on(&bus, "document.search", || {
        let (before, after) = PAGE.split_once("MDP").unwrap();
        json!({ "counts": [], "truncated": false, "elapsed_us": 0, "hits": [{
            "term": 0, "label": null, "paper": Hash::of(b"paper").to_string(), "page": 1,
            "matched": "MDP", "before": before, "after": after, "kind": "exact",
            "similarity": 1.0, "rects": [], "section": null,
            "char_range": [before.len(), before.len() + 3], "merged": 0
        }] })
    });
    Inference::with_backend(Arc::new(replay))
        .register(&bus)
        .unwrap();
    Understanding::new().register(&bus).unwrap();
    bus
}

async fn explain(bus: &Bus) -> Explanation {
    let file = BlobRef {
        hash: Hash::of(b"paper"),
        size: 5,
        media_type: MediaType::pdf(),
    };
    let v = bus
        .call(Envelope::new(
            "understanding.explain_span",
            json!({ "file": file, "page": 1, "selection": "agent", "stream": { "id": "e1" } }),
        ))
        .await
        .unwrap_or_else(|e| panic!("{e:?}"));
    serde_json::from_value(v).unwrap()
}

#[tokio::test]
async fn the_draft_streams_and_an_agreeing_check_marks_it_checked() {
    let replay = Replay::new()
        .on("explain.draft", "is the one who acts.")
        .on("explain.check", "OK. It agrees with the passages.");
    let bus = world(replay.clone());
    let mut sub = bus.events().subscribe("understanding.explaining");
    let r = explain(&bus).await;
    assert_eq!(r.status, ExplainStatus::Checked, "{r:?}");
    assert_eq!(r.text, "agent is the one who acts.");
    let mut shown = vec![];
    while let Ok(Recv::Event(e)) =
        tokio::time::timeout(std::time::Duration::from_millis(50), sub.recv()).await
    {
        shown.push((
            e.data["phase"].as_str().unwrap().to_string(),
            e.data["text"].as_str().unwrap().to_string(),
        ));
    }
    assert!(shown.len() > 2, "{shown:?}");
    assert_eq!(shown[0].0, "draft");
    assert_eq!(shown.last().unwrap().0, "checking");
    let check = replay.seen().pop().unwrap();
    assert!(check.messages[1].content.contains("--- DATA"));
}

/// "OK, but …" is no agreement: the draft is not reported as checked, and the remark does not
/// replace it.
#[tokio::test]
async fn an_ok_with_a_reservation_is_not_checked() {
    let replay = Replay::new()
        .on("explain.draft", "is the one who acts.")
        .on(
            "explain.check",
            "OK, but the passages say the agent is a controller of the building.",
        );
    let r = explain(&world(replay)).await;
    assert_eq!(r.status, ExplainStatus::Unchecked, "{r:?}");
    assert_eq!(r.text, "agent is the one who acts.");
}
