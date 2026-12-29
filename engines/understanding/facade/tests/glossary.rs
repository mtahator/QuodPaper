//! `understanding.glossary` through the bus (P1.M7.UND.2): a small written paper behind the
//! Document engine's command names. Each entry is the paper's own words, at the place it is
//! defined; nothing is asked of a model.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope, Permission, Spec, Stability};
use ep_inference::{Inference, Replay};
use ep_types::{BlobRef, Hash, MediaType};
use ep_understanding::Understanding;
use ep_understanding::contract::{Glossary, GlossaryFrom, GlossaryKind};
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
    glossary_with(pages, None).await
}

/// The same, with what Knowledge knows of its abbreviations.
async fn glossary_with(pages: [&'static str; 2], known: Option<Value>) -> Glossary {
    let bus = Arc::new(Bus::default());
    if let Some(known) = known {
        on(&bus, "knowledge.meanings", move |i| {
            assert_eq!(i["indexed_only"], json!(true));
            known.clone()
        });
    }
    on(&bus, "document.paper_text", move |_| {
        let page = |n| {
            let mut p = text(pages, n);
            p["source"] = json!("pdf");
            p["furniture"] = json!([]);
            p
        };
        json!({ "text_version": "1", "pages": [page(1), page(2)], "headings": [] })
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

#[tokio::test]
async fn a_word_broken_at_the_end_of_a_line_is_whole_in_the_glossary() {
    let pages = [
        "The optimal fluc\u{ad}tuation method (OFM) is old. We want a transforma-\ntive kiln (TK) here.",
        "Nothing more.",
    ];
    let meaning = |g: &Glossary, term: &str| {
        let e = g.entries.iter().find(|e| e.term == term);
        e.map(|e| e.meaning.clone()).unwrap_or_default()
    };
    let g = glossary(pages).await;
    assert_eq!(meaning(&g, "OFM"), "optimal fluctuation method");
    let known = json!([{ "short": "TK", "long": "transformative kiln", "from": "paper", "page": 1 }]);
    let g = glossary_with(pages, Some(known)).await;
    assert_eq!(meaning(&g, "TK"), "transformative kiln");
}

#[tokio::test]
async fn the_glossary_says_where_a_meaning_is_from_and_a_person_s_counts_first() {
    let pages = [
        "The precessing vortex core (PVC) shapes the flame. We solve it with LES on a mesh.",
        "Results\n\nThe PVC is strong and MPC is not used.",
    ];
    let known = json!([
        { "short": "LES", "long": "large eddy simulation", "from": "cues", "page": 1 },
        { "short": "MPC", "long": "model predictive control", "from": "person", "page": 2 },
        { "short": "PVC", "long": "polyvinyl chloride", "from": "cues", "page": 1 },
    ]);
    let g = glossary_with(pages, Some(known)).await;
    let got: Vec<(&str, &str, GlossaryFrom, u32)> = g
        .entries
        .iter()
        .map(|e| (e.term.as_str(), e.meaning.as_str(), e.from, e.page))
        .collect();
    assert_eq!(
        got,
        [
            ("LES", "large eddy simulation", GlossaryFrom::Cues, 1),
            ("MPC", "model predictive control", GlossaryFrom::Person, 2),
            ("PVC", "precessing vortex core", GlossaryFrom::Paper, 1),
        ]
    );
    // What a person said takes the place of the paper's own words.
    let known = json!([{ "short": "PVC", "long": "vortex core", "from": "person" }]);
    let g = glossary_with(pages, Some(known)).await;
    let pvc: Vec<&str> = g.entries.iter().map(|e| e.meaning.as_str()).collect();
    assert_eq!(pvc, ["vortex core"]);
}
