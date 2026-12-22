//! `understanding.methods` through the bus (plan 2026-12-12 C8): a small written paper behind the
//! Document engine's command names, and a recorded model. Every line's quote stands in the paper
//! word for word; a line the model makes up is dropped.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope, Permission, Spec, Stability};
use ep_inference::{Inference, Replay};
use ep_types::{BlobRef, Hash, MediaType};
use ep_understanding::Understanding;
use ep_understanding::contract::{MethodField, MethodsCard};
use serde_json::{Value, json};

const PAGES: [&str; 2] = [
    "Wood and carbon\n\nAbstract. We ask how much carbon wood stores.",
    "Methods\n\nWe ran a prospective cohort study of 312 households in Uppsala. Survey answers came from the Swedish Housing Panel 2019 wave. Analyses used R 4.3.0 with a linear mixed-effects model; p values were Bonferroni-corrected.",
];

const GREEK: &str = "αβγδεζηθικλμνξοπρστυφχψω αβγδεζηθικλμνξοπρστυφχψω αβγδεζηθικλμνξοπρστυφχψω";

fn text(pages: [&str; 2], page: usize) -> Value {
    let t = pages[page - 1];
    let boxes: Vec<Value> = (0..t.chars().count())
        .map(|i| {
            let x = f32::from(u16::try_from(i % 100).unwrap()) * 5.0;
            let y = 100.0 + f32::from(u16::try_from(i / 100).unwrap()) * 12.0;
            json!([x, y, x + 5.0, y + 10.0])
        })
        .collect();
    json!({ "page": page, "text": t, "boxes": boxes, "words": [], "lines": [], "unknown": 0 })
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

fn world(replay: Replay) -> Arc<Bus> {
    world_of(PAGES, replay)
}

fn world_of(pages: [&'static str; 2], replay: Replay) -> Arc<Bus> {
    let bus = Arc::new(Bus::default());
    on(
        &bus,
        "document.info",
        |_| json!({ "pages": 2, "sizes": [{ "width": 600.0, "height": 800.0 }, { "width": 600.0, "height": 800.0 }], "encrypted": false }),
    );
    on(&bus, "document.text", move |i| {
        text(pages, usize::try_from(i["page"].as_u64().unwrap()).unwrap())
    });
    Inference::with_backend(Arc::new(replay))
        .register(&bus)
        .unwrap();
    Understanding::new().register(&bus).unwrap();
    bus
}

async fn card(bus: &Bus, ask_model: bool) -> MethodsCard {
    let file = BlobRef {
        hash: Hash::of(b"paper"),
        size: 5,
        media_type: MediaType::pdf(),
    };
    let v = bus
        .call(Envelope::new(
            "understanding.methods",
            json!({ "file": file, "ask_model": ask_model }),
        ))
        .await
        .unwrap();
    serde_json::from_value(v).unwrap()
}

#[tokio::test]
async fn every_line_has_a_quote_from_the_paper() {
    let replay = Replay::new().on(
        "methods.card",
        r#"{"lines":[
            {"field":"data","value":"Swedish Housing Panel 2019 wave","quote":"Survey answers came from the Swedish Housing Panel 2019 wave."},
            {"field":"hardware","value":"a laptop","quote":"All models ran on a laptop with 16 GB of memory."}
        ]}"#,
    );
    let bus = world(replay);
    let all = PAGES.join("\n");
    let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");

    let code = card(&bus, false).await;
    assert!(!code.asked);
    let fields: Vec<(MethodField, &str)> = code
        .lines
        .iter()
        .map(|l| (l.field, l.value.as_str()))
        .collect();
    assert_eq!(
        fields,
        [
            (MethodField::SampleSize, "312 households"),
            (MethodField::Design, "prospective cohort study"),
            (MethodField::Software, "R 4.3.0"),
            (MethodField::StatisticalModel, "linear mixed-effects model"),
            (MethodField::Correction, "Bonferroni-corrected"),
        ]
    );
    assert!(code.lines.iter().all(|l| l.page == 2 && !l.by_model));

    let asked = card(&bus, true).await;
    assert!(asked.asked);
    // The data line is kept; a made-up quote is dropped. (Fields code found are not even asked:
    // the schema allows only the empty ones.)
    let by_model: Vec<&str> = asked
        .lines
        .iter()
        .filter(|l| l.by_model)
        .map(|l| l.value.as_str())
        .collect();
    assert_eq!(by_model, ["Swedish Housing Panel 2019 wave"]);
    assert_eq!(asked.lines.len(), 6);
    for l in &asked.lines {
        assert!(squash(&all).contains(&squash(&l.quote)), "{l:?}");
        assert!(l.quote.contains(&l.value), "{l:?}");
    }
}

/// The part shown to the model begins at the methods, also after letters of more than one byte.
#[tokio::test]
async fn the_model_is_shown_the_methods_first() {
    let replay = Replay::new().on("methods.card", r#"{"lines":[]}"#);
    let bus = world_of([GREEK, PAGES[1]], replay.clone());
    card(&bus, true).await;
    let asked = replay.seen().pop().unwrap();
    let said: String = asked.messages.iter().map(|m| m.content.as_str()).collect();
    assert!(
        said.contains("Methods\n\nWe ran a prospective cohort study"),
        "{said}"
    );
}
