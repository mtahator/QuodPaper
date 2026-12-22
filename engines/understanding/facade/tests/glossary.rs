//! `understanding.glossary` through the bus (P1.M7.UND.2): a small written paper behind the
//! Document engine's command names. Each entry is the paper's own words, at the place it is
//! defined; nothing is asked of a model.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope, Permission, Spec, Stability};
use ep_inference::{Inference, Replay};
use ep_types::{BlobRef, Hash, MediaType};
use ep_understanding::Understanding;
use ep_understanding::contract::{Glossary, GlossaryKind};
use serde_json::{Value, json};

const PAGES: [&str; 2] = [
    "Swirl flames\n\nThe precessing vortex core (PVC) shapes the flame. We measured it with PIV (particle image velocimetry).",
    "Results\n\nThe PVC is strong. In this work the swirl number is defined as the ratio of axial fluxes of momentum.",
];

/// Many letters of two bytes before the pages where the words are defined.
const GREEK: [&str; 2] = [
    "αβγδεζηθικλμνξοπρστυφχψω αβγδεζηθικλμνξοπρστυφχψω αβγδεζηθικλμνξοπρστυφχψω αβγδεζηθικλμνξοπρστυφχψω",
    "The precessing vortex core (PVC) is strong.",
];

fn text(pages: [&str; 2], page: usize) -> Value {
    let t = pages.get(page.wrapping_sub(1)).copied().unwrap_or("");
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

async fn glossary(pages: [&'static str; 2]) -> Glossary {
    let bus = Arc::new(Bus::default());
    on(
        &bus,
        "document.info",
        |_| json!({ "pages": 2, "sizes": [{ "width": 600.0, "height": 800.0 }, { "width": 600.0, "height": 800.0 }], "encrypted": false }),
    );
    on(&bus, "document.text", move |i| {
        text(pages, usize::try_from(i["page"].as_u64().unwrap()).unwrap())
    });
    // No model answers: the glossary never asks one.
    Inference::with_backend(Arc::new(Replay::new()))
        .register(&bus)
        .unwrap();
    Understanding::new().register(&bus).unwrap();
    let file = BlobRef {
        hash: Hash::of(b"paper"),
        size: 5,
        media_type: MediaType::pdf(),
    };
    serde_json::from_value(
        bus.call(Envelope::new(
            "understanding.glossary",
            json!({ "file": file }),
        ))
        .await
        .unwrap(),
    )
    .unwrap()
}

#[tokio::test]
async fn an_entry_after_non_ascii_text_has_its_own_page() {
    let g = glossary(GREEK).await;
    let got: Vec<(&str, u32)> = g
        .entries
        .iter()
        .map(|e| (e.term.as_str(), e.page))
        .collect();
    assert_eq!(got, [("PVC", 2)]);
    assert!((g.entries[0].y - 100.0).abs() < 0.5, "{}", g.entries[0].y);
}

#[tokio::test]
async fn the_glossary_is_the_paper_s_own_words_where_it_defines_them() {
    let g = glossary(PAGES).await;
    let got: Vec<(&str, &str, GlossaryKind, u32)> = g
        .entries
        .iter()
        .map(|e| (e.term.as_str(), e.meaning.as_str(), e.kind, e.page))
        .collect();
    assert_eq!(
        got,
        [
            (
                "PIV",
                "particle image velocimetry",
                GlossaryKind::Abbreviation,
                1
            ),
            (
                "PVC",
                "precessing vortex core",
                GlossaryKind::Abbreviation,
                1
            ),
            (
                "swirl number",
                "the ratio of axial fluxes of momentum",
                GlossaryKind::Term,
                2
            ),
        ]
    );
    assert!(g.entries.iter().all(|e| e.y >= 100.0));
}
