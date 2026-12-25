//! `publishing.cite` and `publishing.export` on a bus with the Workspace engine and a stand-in
//! for `document.metadata`.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines
)] // a scenario test reads top to bottom

use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope, FakeClock, Permission, SeqIds, Spec, Stability};
use ep_document_contract::{FileOnly, MetadataRequest, PageRect, PdfMetadata, Reference};
use ep_os::fake::FakeDirs;
use ep_publishing::Publishing;
use ep_publishing_contract::{Cited, Exported};
use ep_workspace::Workspace;
use ep_workspace_contract::{Added, Paper};
use serde_json::{Value, json};

async fn call<T: serde::de::DeserializeOwned>(
    bus: &Bus,
    name: &str,
    input: Value,
) -> Result<T, CommandError> {
    Ok(serde_json::from_value(bus.call(Envelope::new(name, input)).await?).expect("contract"))
}

fn kind(e: CommandError) -> String {
    match e {
        CommandError::Failed { kind, .. } => kind,
        other => format!("{other:?}"),
    }
}

/// A paper whose details a scholarly source gave: whole in every style, and what a paper without
/// them lacks is said.
#[tokio::test]
async fn all_styles_have_authors_and_year() {
    let dir = tempfile::tempdir().unwrap();
    let bus = Arc::new(Bus::new(
        Arc::new(FakeClock::at(1_000_000)),
        Arc::new(SeqIds::default()),
    ));
    let ws = Workspace::new(Arc::new(FakeDirs(dir.path().join("app"))));
    ws.register(&bus).unwrap();
    Publishing::new().register(&bus).unwrap();
    let _: Value = call(&bus, "workspace.open_default_library", json!(null))
        .await
        .unwrap();
    let f = dir.path().join("a.pdf");
    std::fs::write(&f, "%PDF-1.4 a").unwrap();
    let a: Added = call(&bus, "workspace.add_file", json!({ "path": f }))
        .await
        .unwrap();
    let set = async |more: Value| {
        let mut i = json!({ "id": a.paper.id, "source": "scholar" });
        i.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        let _: Paper = call(&bus, "workspace.set_paper_metadata", i).await.unwrap();
    };
    let cite = async |style: &str| {
        let i = json!({ "sources": [{ "paper": a.paper.id }], "style": style });
        let c: Cited = call(&bus, "publishing.cite", i).await.unwrap();
        c.entries.into_iter().next().unwrap()
    };
    set(json!({ "title": "Attention Is All You Need" })).await;
    let bare = cite("apa").await;
    assert_eq!(
        json!(bare.missing),
        json!(["authors", "year", "container"]),
        "{}",
        bare.text
    );

    let authors = [
        "Ashish Vaswani",
        "Noam Shazeer",
        "Niki Parmar",
        "Jakob Uszkoreit",
        "Llion Jones",
        "Aidan N. Gomez",
        "Lukasz Kaiser",
        "Illia Polosukhin",
    ];
    set(json!({ "authors": authors, "year": 2017, "venue": "arXiv", "doi": "10.48550/arxiv.1706.03762", "looked_up": true }))
        .await;
    for style in [
        "apa",
        "ieee",
        "chicago",
        "acs",
        "vancouver",
        "harvard",
        "mla",
    ] {
        let e = cite(style).await;
        assert!(e.missing.is_empty(), "{style}: {:?}", e.missing);
        for has in ["Vaswani", "2017", "arXiv"] {
            assert!(e.text.contains(has), "{style}: {}", e.text);
        }
        assert!(!e.text.contains("n.d."), "{style}: {}", e.text);
    }
    let x: Exported = call(
        &bus,
        "publishing.export",
        json!({ "sources": [{ "paper": a.paper.id }], "format": "bibtex" }),
    )
    .await
    .unwrap();
    assert_eq!(x.text.matches(" and ").count(), 7, "{}", x.text);
    assert!(x.text.contains("2017") && x.text.contains("Polosukhin"));
}

#[tokio::test]
async fn a_library_paper_and_a_reference_are_cited_and_exported() {
    let dir = tempfile::tempdir().unwrap();
    let bus = Arc::new(Bus::new(
        Arc::new(FakeClock::at(1_000_000)),
        Arc::new(SeqIds::default()),
    ));
    let ws = Workspace::new(Arc::new(FakeDirs(dir.path().join("app"))));
    ws.register(&bus).unwrap();
    bus.register(
        Spec {
            name: "document.metadata",
            summary: "stand-in",
            stability: Stability::Experimental,
            permission: Permission::read(),
        },
        |_cx, _i: MetadataRequest| async {
            Ok(PdfMetadata {
                subject: Some("Journal of Power Sources, 512 (2021) 230494".into()),
                ..PdfMetadata::default()
            })
        },
    )
    .unwrap();
    bus.register(
        Spec {
            name: "document.references",
            summary: "stand-in",
            stability: Stability::Experimental,
            permission: Permission::read(),
        },
        |_cx, _i: FileOnly| async {
            Ok(vec![Reference {
                index: 0,
                label: Some("1".into()),
                text: "Lovelace A. Notes on the Analytical Engine. Sci Mem. 1843;3:666-731.".into(),
                authors: vec!["Lovelace A".into()],
                year: Some("1843".into()),
                year_suffix: None,
                aliases: vec![],
                title: Some("Notes on the Analytical Engine".into()),
                doi: None,
                arxiv: None,
                url: None,
                page: 9,
                rect: PageRect {
                    page: 9,
                    x0: 0.0,
                    y0: 0.0,
                    x1: 1.0,
                    y1: 1.0,
                },
            }])
        },
    )
    .unwrap();
    Publishing::new().register(&bus).unwrap();

    let _: Value = call(&bus, "workspace.open_default_library", json!(null))
        .await
        .unwrap();
    let f = dir.path().join("a.pdf");
    std::fs::write(&f, "%PDF-1.4 a").unwrap();
    let a: Added = call(&bus, "workspace.add_file", json!({ "path": f }))
        .await
        .unwrap();
    let _: Paper = call(
        &bus,
        "workspace.set_paper_metadata",
        json!({ "id": a.paper.id, "title": "Fast lithium transport", "authors": ["John Smith"], "doi": "10.1/x", "source": "test" }),
    )
    .await
    .unwrap();

    let c: Cited = call(
        &bus,
        "publishing.cite",
        json!({ "sources": [{ "paper": a.paper.id }], "style": "apa" }),
    )
    .await
    .unwrap();
    assert_eq!(
        c.entries[0].text,
        "Smith, J. (2021). Fast lithium transport. Journal of Power Sources, 512, 230494. https://doi.org/10.1/x"
    );

    // A reference given whole: what is missing is read from the printed entry.
    let entry = json!({ "item": {
        "title": "Attention is all you need",
        "authors": ["Ashish Vaswani", "Noam Shazeer"],
        "text": "Vaswani A, Shazeer N. Attention is all you need. Adv Neural Inf Process Syst. 2017;30:5998-6008."
    }});
    let c: Cited = call(
        &bus,
        "publishing.cite",
        json!({ "sources": [entry], "style": "vancouver" }),
    )
    .await
    .unwrap();
    assert_eq!(
        c.entries[0].text,
        "1. Vaswani A, Shazeer N. Attention is all you need. Adv Neural Inf Process Syst. 2017;30:5998-6008."
    );

    // An entry of the paper's own reference list.
    let c: Cited = call(
        &bus,
        "publishing.cite",
        json!({ "sources": [{ "paper": a.paper.id, "index": 0 }], "style": "ieee" }),
    )
    .await
    .unwrap();
    assert_eq!(
        c.entries[0].text,
        "[1] A. Lovelace, “Notes on the Analytical Engine,” Sci Mem, vol. 3, pp. 666–731, 1843."
    );
    let gone = call::<Cited>(
        &bus,
        "publishing.cite",
        json!({ "sources": [{ "paper": a.paper.id, "index": 7 }], "style": "ieee" }),
    )
    .await
    .unwrap_err();
    assert_eq!(kind(gone), "not_found");

    let e: Exported = call(
        &bus,
        "publishing.export",
        json!({ "sources": [{ "paper": a.paper.id }, entry], "format": "bibtex" }),
    )
    .await
    .unwrap();
    assert_eq!(e.extension, "bib");
    assert_eq!(e.keys, ["smith2021fast", "vaswani2017attention"]);
    assert!(e.text.contains("journal = {Journal of Power Sources}"));

    let none = call::<Cited>(
        &bus,
        "publishing.cite",
        json!({ "sources": [], "style": "mla" }),
    )
    .await
    .unwrap_err();
    assert_eq!(kind(none), "empty");
    let missing = call::<Cited>(
        &bus,
        "publishing.cite",
        json!({ "sources": [{ "paper": "00000000-0000-0000-0000-000000000000" }], "style": "mla" }),
    )
    .await
    .unwrap_err();
    assert_eq!(kind(missing), "not_found");
}
