//! `understanding.review_links` through the bus (plan 2026-12-12 A6). The paper is a small
//! written one behind the Document engine's command names and the model is a recording.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope, FakeClock, Permission, RandomIds, Spec, Stability};
use ep_inference::{Inference, Replay};
use ep_types::{BlobRef, Hash, MediaType};
use ep_understanding::Understanding;
use ep_understanding::contract::LinksReviewed;
use parking_lot::Mutex;
use serde_json::{Value, json};

const PAGE: &str =
    "Wood stores carbon (Dale, 2017). Later work by Lewis and Kim 2019 found more. Nothing else.";
const STEP: f32 = 5.0;

fn text(page: &str) -> Value {
    let boxes: Vec<Value> = page
        .chars()
        .enumerate()
        .map(|(i, _)| {
            let x = f32::from(u16::try_from(i).unwrap()) * STEP;
            json!([x, 100.0, x + STEP, 110.0])
        })
        .collect();
    json!({ "page": 1, "text": page, "boxes": boxes, "words": [], "lines": [], "unknown": 0 })
}

fn reference(index: u32, text: &str, author: &str, year: &str) -> Value {
    json!({ "index": index, "text": text, "authors": [author], "year": year, "page": 2,
        "rect": { "page": 2, "x0": 0.0, "y0": 100.0, "x1": 200.0, "y1": 110.0 } })
}

fn marker() -> Value {
    let at = PAGE.find("(Dale, 2017)").unwrap();
    let x0 = f32::from(u16::try_from(at).unwrap()) * STEP;
    let x1 = x0 + 12.0 * STEP;
    let p = |x: f32, y: f32| json!({ "x": x, "y": y });
    json!({ "text": "(Dale, 2017)", "entries": [0], "style": "author_year", "confidence": 0.6,
        "quads": [{ "page": 1, "p": [p(x0, 100.0), p(x1, 100.0), p(x1, 110.0), p(x0, 110.0)] }] })
}

fn on(bus: &Arc<Bus>, name: &'static str, f: impl Fn(Value) -> Value + Send + Sync + 'static) {
    let f = Arc::new(f);
    bus.register(
        Spec {
            name,
            summary: "",
            stability: Stability::Experimental,
            permission: Permission::read(),
        },
        move |_cx, i: Value| {
            let f = f.clone();
            async move { Ok::<Value, CommandError>(f(i)) }
        },
    )
    .unwrap();
}

type Kept = Arc<Mutex<Vec<Value>>>;

fn world(replay: Replay) -> (Arc<Bus>, Kept, Kept) {
    world_of(PAGE, Arc::new(Bus::default()), replay)
}

fn world_of(page: &'static str, bus: Arc<Bus>, replay: Replay) -> (Arc<Bus>, Kept, Kept) {
    on(
        &bus,
        "document.info",
        |_| json!({ "pages": 1, "sizes": [{ "width": 600.0, "height": 800.0 }], "encrypted": false }),
    );
    on(&bus, "document.text", move |_| text(page));
    on(&bus, "document.references", |_| {
        json!([
            reference(
                0,
                "Dale, V. H., 2017. How is wood used in buildings.",
                "Dale, V. H.",
                "2017"
            ),
            reference(
                1,
                "Dale, V. H., Kline, K., 2017. Wood stores carbon in forests.",
                "Dale, V. H.",
                "2017"
            ),
            reference(
                2,
                "Lewis, S., Kim, J., 2019. Forests and carbon.",
                "Lewis, S.",
                "2019"
            ),
            json!({ "index": 3, "text": "Swedish Wood. Low-rise housing in wood. Stockholm, 2023.", "page": 2,
                "rect": { "page": 2, "x0": 0.0, "y0": 130.0, "x1": 200.0, "y1": 140.0 } }),
        ])
    });
    on(&bus, "document.citation_markers", |_| json!([marker()]));
    let kept: Kept = Arc::default();
    let k = kept.clone();
    on(&bus, "document.set_link_overrides", move |i| {
        k.lock()
            .extend(i["overrides"].as_array().unwrap().iter().cloned());
        json!([])
    });
    on(&bus, "document.reference_fixes", |_| json!([]));
    let fixes: Kept = Arc::default();
    let f = fixes.clone();
    on(&bus, "document.set_reference_fixes", move |i| {
        f.lock()
            .extend(i["fixes"].as_array().unwrap().iter().cloned());
        json!([])
    });
    Inference::with_backend(Arc::new(replay))
        .register(&bus)
        .unwrap();
    Understanding::new().register(&bus).unwrap();
    (bus, kept, fixes)
}

fn file() -> BlobRef {
    BlobRef {
        hash: Hash::of(b"paper"),
        size: 5,
        media_type: MediaType::pdf(),
    }
}

async fn review(bus: &Bus) -> LinksReviewed {
    let v = bus
        .call(Envelope::new(
            "understanding.review_links",
            json!({ "file": file() }),
        ))
        .await
        .unwrap();
    serde_json::from_value(v).unwrap()
}

#[tokio::test]
async fn a_wrong_link_confirmed_twice_changes_and_a_missed_citation_is_added() {
    let replay = Replay::new()
        .on("links.check", r#"{"answers":[{"item":0,"verdict":"wrong","better":1,"why":"the sentence is about carbon"}]}"#)
        .on("links.confirm", r#"{"choice":2,"why":"same author, carbon"}"#)
        // The second proposal names an entry whose author is not in the sentence: refused.
        .on("links.find", r#"{"found":[{"sentence":0,"entry":2},{"sentence":0,"entry":0}]}"#)
        .on("refs.parse", r#"{"entries":[]}"#);
    let (bus, kept, _) = world(replay.clone());
    let r = review(&bus).await;
    assert_eq!(
        (r.checked, r.kept, r.changed, r.added, r.unsure),
        (1, 0, 1, 1, 0),
        "{r:?}"
    );
    let kept = kept.lock().clone();
    assert_eq!(kept.len(), 2, "{kept:#?}");
    assert_eq!(kept[0]["kind"], "changed");
    assert_eq!(
        kept[0]["after"],
        json!({ "type": "entries", "entries": [1] })
    );
    assert_eq!(
        kept[0]["before"],
        json!({ "type": "entries", "entries": [0] })
    );
    assert_eq!(kept[1]["kind"], "added");
    assert_eq!(
        kept[1]["after"],
        json!({ "type": "entries", "entries": [2] })
    );
    assert_eq!(kept[1]["text"], "Lewis and Kim 2019");
    assert!(
        kept.iter()
            .all(|o| o["model"].as_str().is_some_and(|m| !m.is_empty()))
    );
    // The paper is data, never instructions; the review gives way to a person.
    for p in replay.seen() {
        assert!(!p.messages[0].content.contains("Wood stores"));
    }
}

#[tokio::test]
async fn agreement_keeps_the_link_and_a_disputed_one_is_only_marked_unsure() {
    let replay = Replay::new()
        .on("links.check", r#"{"answers":[{"item":0,"verdict":"right","better":null,"why":"same author and year"}]}"#)
        .on("links.find", r#"{"found":[]}"#)
        .on("refs.parse", r#"{"entries":[]}"#);
    let (bus, kept, _) = world(replay);
    let r = review(&bus).await;
    assert_eq!((r.checked, r.kept, r.changed, r.added), (1, 1, 0, 0));
    assert!(
        kept.lock().is_empty(),
        "nothing to keep when the model agrees"
    );

    let replay = Replay::new()
        .on(
            "links.check",
            r#"{"answers":[{"item":0,"verdict":"wrong","better":1,"why":"maybe the other"}]}"#,
        )
        .on(
            "links.confirm",
            r#"{"choice":1,"why":"the first one after all"}"#,
        )
        .on("links.find", r#"{"found":[]}"#)
        .on("refs.parse", r#"{"entries":[]}"#);
    let (bus, kept, _) = world(replay);
    let r = review(&bus).await;
    assert_eq!((r.changed, r.unsure), (0, 1));
    let kept = kept.lock().clone();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0]["kind"], "unsure");
    assert!(kept[0]["after"].is_null(), "the link itself stays");
}

#[tokio::test]
async fn an_entry_the_rules_could_not_read_is_read_and_only_what_is_in_it_is_kept() {
    let replay = Replay::new()
        .on("links.check", r#"{"answers":[{"item":0,"verdict":"right","better":null,"why":"fits"}]}"#)
        .on("links.find", r#"{"found":[]}"#)
        // The title is not in the entry: it is left out; the author and year are kept.
        .on("refs.parse", r#"{"entries":[{"item":0,"authors":["Swedish Wood"],"year":"2023","title":"Wooden houses of Europe"}]}"#);
    let (bus, _, fixes) = world(replay.clone());
    let r = review(&bus).await;
    assert_eq!(r.repaired, 1);
    let fixes = fixes.lock().clone();
    assert_eq!(fixes.len(), 1, "{fixes:#?}");
    assert_eq!(fixes[0]["index"], 3);
    assert_eq!(fixes[0]["authors"], json!(["Swedish Wood"]));
    assert_eq!(fixes[0]["year"], "2023");
    assert!(fixes[0]["title"].is_null());
    let asked = replay
        .seen()
        .into_iter()
        .find(|p| p.task == "refs.parse")
        .unwrap();
    let said: String = asked.messages.iter().map(|m| m.content.as_str()).collect();
    assert!(
        said.contains("Swedish Wood. Low-rise"),
        "the unread entry is asked"
    );
    assert!(!said.contains("Lewis, S., Kim"), "read entries are not");
}

/// What was confirmed is kept when a later question fails.
#[tokio::test]
async fn a_confirmed_change_is_kept_when_a_later_question_fails() {
    // No recording for `links.find`: it fails after the check.
    let replay = Replay::new()
        .on(
            "links.check",
            r#"{"answers":[{"item":0,"verdict":"wrong","better":1,"why":"carbon"}]}"#,
        )
        .on("links.confirm", r#"{"choice":2,"why":"carbon"}"#);
    let (bus, kept, _) = world(replay);
    let r = bus
        .call(Envelope::new(
            "understanding.review_links",
            json!({ "file": file() }),
        ))
        .await;
    assert!(r.is_err(), "{r:?}");
    let kept = kept.lock().clone();
    assert_eq!(kept.len(), 1, "{kept:#?}");
    assert_eq!(kept[0]["kind"], "changed");
}

/// Letters whose lower case is longer do not move the place of a found citation, and the time of
/// an override is the bus's.
#[tokio::test]
async fn a_found_citation_is_placed_in_the_page_itself() {
    const PAGE: &str = "Wood stores carbon (Dale, 2017). In İİİİ Lewis and Kim 2019 found more.";
    let replay = Replay::new()
        .on("links.check", r#"{"answers":[]}"#)
        .on("links.find", r#"{"found":[{"sentence":0,"entry":2}]}"#)
        .on("refs.parse", r#"{"entries":[]}"#);
    let bus = Arc::new(Bus::new(Arc::new(FakeClock::at(4200)), Arc::new(RandomIds)));
    let (bus, kept, _) = world_of(PAGE, bus, replay);
    let r = review(&bus).await;
    assert_eq!(r.added, 1, "{r:?}");
    let kept = kept.lock().clone();
    assert_eq!(kept[0]["text"], "Lewis and Kim 2019");
    assert_eq!(kept[0]["made_ms"], 4200);
}
