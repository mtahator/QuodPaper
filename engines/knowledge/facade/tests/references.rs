//! A paper's references: known from the entry alone without the network, looked up in recorded
//! scholarly sources only when the person allows it, kept with the paper, and logged (KNO.7–8).

mod common;

use std::sync::Arc;

use common::{lib, no_model, root};
use ep_knowledge_adapter_scholar::{Fetch, Recorded, Reply, url};
use ep_knowledge_contract::{
    FoundWork, NetworkEntry, NetworkPurpose, ReferenceEntry, ScholarName, Work,
};
use ep_text::pmc;
use futures::future::BoxFuture;
use serde_json::{Value, json};

const PAPER: &str = ".fixtures/papers/arxiv-2111.12066v2.pdf";

fn entries(v: Value) -> Vec<ReferenceEntry> {
    serde_json::from_value(v).unwrap_or_default()
}

#[tokio::test]
async fn references_are_known_offline_and_looked_up_only_when_allowed() {
    let Some(l) = lib(&[PAPER], no_model()).await else {
        return;
    };
    let recorded = Arc::new(Recorded::new(root().join("fixtures/replay/scholar")));
    let setting = l.dir.path().join("knowledge.json");
    l.knowledge
        .use_scholar(recorded.clone(), Some(setting.clone()));
    let paper = &l.ids[0];

    // The list, from the paper alone.
    let refs = entries(
        l.ok("knowledge.references", json!({ "paper": paper }))
            .await,
    );
    assert!(refs.len() >= 15, "{}", refs.len());
    assert!(refs.iter().all(|r| {
        !r.resolved
            && r.work
                .as_ref()
                .is_some_and(|w| w.sources == [ScholarName::Entry])
    }));
    let raissi = refs
        .iter()
        .find(|r| r.text.contains("Raissi") && r.text.to_lowercase().contains("physics-informed"))
        .unwrap_or_else(|| panic!("{:#?}", refs.iter().map(|r| &r.text).collect::<Vec<_>>()));

    // Without the network: what the entry says; with it but not allowed: refused, nothing asked.
    let w: Work = serde_json::from_value(
        l.ok(
            "knowledge.resolve_reference",
            json!({ "paper": paper, "index": raissi.index }),
        )
        .await,
    )
    .unwrap();
    assert_eq!(w.sources, vec![ScholarName::Entry]);
    let e = l
        .call(
            "knowledge.resolve_reference",
            json!({ "paper": paper, "index": raissi.index, "network": true }),
        )
        .await
        .unwrap_err();
    assert!(format!("{e:?}").contains("network_off"), "{e:?}");
    assert_eq!(recorded.asked().len(), 0);

    // Allowed (and kept): looked up, enriched, kept with the paper.
    l.ok("knowledge.set_network", json!({ "allowed": true }))
        .await;
    assert!(std::fs::read_to_string(&setting).unwrap().contains("true"));
    let w: Work = serde_json::from_value(
        l.ok(
            "knowledge.resolve_reference",
            json!({ "paper": paper, "index": raissi.index, "network": true }),
        )
        .await,
    )
    .unwrap();
    assert_eq!(w.ids.doi.as_deref(), Some("10.1016/j.jcp.2018.10.045"));
    assert!(
        w.r#abstract.is_some() && w.sources.contains(&ScholarName::OpenAlex),
        "{w:?}"
    );
    assert!(!w.sources.contains(&ScholarName::Entry));
    let asked = recorded.asked().len();
    let refs = entries(
        l.ok("knowledge.references", json!({ "paper": paper }))
            .await,
    );
    let kept = refs.iter().find(|r| r.index == raissi.index).unwrap();
    assert!(kept.resolved && kept.work.as_ref().unwrap().r#abstract.is_some());
    // Asked again: from what is kept, not the network.
    l.ok(
        "knowledge.resolve_reference",
        json!({ "paper": paper, "index": raissi.index, "network": true }),
    )
    .await;
    assert_eq!(recorded.asked().len(), asked);

    // Citing and related papers.
    let citing: Vec<Work> = serde_json::from_value(
        l.ok("knowledge.citing", json!({ "work": w, "limit": 10 }))
            .await,
    )
    .unwrap();
    assert_eq!(citing[0].ids.arxiv.as_deref(), Some("2111.12066"));
    let related: Vec<Work> = serde_json::from_value(
        l.ok("knowledge.related", json!({ "work": w, "limit": 2 }))
            .await,
    )
    .unwrap();
    assert_eq!(related.len(), 2);

    // Every request is in the log; the person can see what was asked of whom.
    let log: Vec<NetworkEntry> =
        serde_json::from_value(l.ok("knowledge.network_log", json!({})).await).unwrap();
    assert!(log.len() >= asked, "{log:?}");
    assert!(
        log.iter()
            .any(|e| e.source == ScholarName::Crossref
                && e.url.contains("10.1016/j.jcp.2018.10.045"))
    );

    // Turned off again: refused.
    l.ok("knowledge.set_network", json!({ "allowed": false }))
        .await;
    assert!(
        l.call("knowledge.citing", json!({ "work": w }))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_copy_is_fetched_only_when_it_is_open_access() {
    let Some(l) = lib(&[PAPER], no_model()).await else {
        return;
    };
    l.knowledge.use_scholar(
        Arc::new(Recorded::new(root().join("fixtures/replay/scholar"))),
        None,
    );
    l.ok("knowledge.set_network", json!({ "allowed": true }))
        .await;
    let closed = json!({ "work": { "title": "Closed", "links": { "pdf": "https://example.org/a.pdf" }, "open_access": false } });
    let e = l
        .call("knowledge.fetch_fulltext", closed)
        .await
        .unwrap_err();
    assert!(format!("{e:?}").contains("not_open_access"), "{e:?}");
    let missing = json!({ "work": { "title": "Gone", "links": { "pdf": "https://example.org/missing.pdf" }, "open_access": true } });
    assert!(l.call("knowledge.fetch_fulltext", missing).await.is_err());
}

/// A stand-in network: addresses and what they answer; anything else is not there.
struct Web(Vec<(String, u16, Vec<u8>)>);
impl Fetch for Web {
    fn get<'a>(&'a self, url: &'a str) -> BoxFuture<'a, Result<Reply, String>> {
        let (status, body) = self
            .0
            .iter()
            .find(|(u, ..)| u == url)
            .map_or((404, vec![]), |(_, s, b)| (*s, b.clone()));
        Box::pin(async move {
            Ok(Reply {
                status,
                body,
                retry_after: None,
            })
        })
    }
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one library, each way to a copy
async fn a_doi_is_found_and_its_open_copy_added_with_its_details() {
    let Some(l) = lib(&[], no_model()).await else {
        return;
    };
    let json = |url: String, v: Value| (url, 200, v.to_string().into_bytes());
    let open = "10.1000/open.1";
    let closed = "10.1000/closed.1";
    let arxiv = "10.48550/arxiv.1706.03762";
    let pdf = std::fs::read(root().join(common::REPORT)).unwrap();
    let stored = "10.1000/stored.1";
    let another = std::fs::read(root().join("fixtures/documents/brochure.pdf")).unwrap();
    let page = r#"<html><meta name="citation_pdf_url" content="/paper.pdf"></html>"#;
    l.knowledge.use_scholar(
        Arc::new(Web(vec![
            json(
                url::openalex_doi(open),
                json!({
                    "id": "https://openalex.org/W1", "title": "An open paper", "doi": open,
                    "publication_year": 2020,
                    "authorships": [{ "author": { "display_name": "Ada Writer" } }],
                    "open_access": { "is_oa": true },
                    "best_oa_location": { "pdf_url": "https://closed.example/a.pdf" },
                    "locations": [
                        { "is_oa": true, "pdf_url": "https://closed.example/a.pdf" },
                        { "is_oa": false, "pdf_url": "https://paid.example/a.pdf" },
                        { "is_oa": true, "pdf_url": "https://archive.example/paper" },
                    ],
                }),
            ),
            json(
                url::openalex_doi(closed),
                json!({ "id": "https://openalex.org/W2", "title": "A closed paper", "doi": closed, "open_access": { "is_oa": false } }),
            ),
            json(
                url::openalex_doi(arxiv),
                json!({ "id": "https://openalex.org/W3", "title": "Attention Is All You Need", "doi": arxiv,
                    "locations": [{ "is_oa": true, "landing_page_url": "https://arxiv.org/abs/1706.03762" }] }),
            ),
            json(
                url::openalex_doi(stored),
                json!({ "id": "https://openalex.org/W4", "title": "A paper in the store", "doi": stored,
                    "ids": { "pmcid": "https://www.ncbi.nlm.nih.gov/pmc/articles/1234567" },
                    "open_access": { "is_oa": true },
                    "best_oa_location": { "pdf_url": "https://closed.example/a.pdf" } }),
            ),
            (
                pmc::list("PMC1234567"),
                200,
                "<R><Key>PMC1234567.1/PMC1234567.1.pdf</Key></R>".into(),
            ),
            (
                format!("{}PMC1234567.1/PMC1234567.1.pdf", pmc::STORE),
                200,
                another,
            ),
            (pmc::list("PMC7654321"), 200, "<R></R>".into()),
            (url::crossref_doi("10.1000/down"), 500, vec![]),
            // The publisher refuses programs; the archive's address is a page that names the PDF.
            ("https://closed.example/a.pdf".into(), 403, vec![]),
            ("https://archive.example/paper".into(), 200, page.into()),
            ("https://archive.example/paper.pdf".into(), 200, pdf),
        ])),
        None,
    );
    let find = |doi: &str| {
        let doi = doi.to_string();
        l.call("knowledge.find_work", json!({ "doi": doi }))
    };
    let refused = format!("{:?}", find(open).await.unwrap_err());
    assert!(refused.contains("network_off"), "{refused}");
    l.ok("knowledge.set_network", json!({ "allowed": true }))
        .await;

    for spelled in [
        "10.1000/OPEN.1",
        "doi:10.1000/open.1",
        "https://doi.org/10.1000/open.1",
    ] {
        let found: FoundWork = serde_json::from_value(find(spelled).await.unwrap()).unwrap();
        assert_eq!(found.work.ids.doi.as_deref(), Some(open), "{spelled}");
        assert_eq!(found.work.links.copies, ["https://archive.example/paper"]);
        assert_eq!(found.in_library, None);
    }
    let found = find(open).await.unwrap();
    let paper = l
        .ok("knowledge.fetch_fulltext", json!({ "work": found["work"] }))
        .await["paper"]
        .clone();
    let kept = l.ok("workspace.get_paper", json!({ "id": paper })).await;
    assert_eq!(kept["title"], "An open paper");
    assert_eq!(kept["authors"], json!(["Ada Writer"]));
    assert_eq!(kept["doi"], open);
    assert!(kept["pages"].as_u64().is_some_and(|n| n > 0), "{kept}");
    // Now it is known to be here.
    assert_eq!(find(open).await.unwrap()["in_library"], paper);

    // Closed: found, without a copy.
    let found = find(closed).await.unwrap();
    assert_eq!(found["work"]["title"], "A closed paper");
    assert!(found["work"]["links"].get("pdf").is_none());
    let e = l
        .call("knowledge.fetch_fulltext", json!({ "work": found["work"] }))
        .await;
    assert!(format!("{e:?}").contains("not_open_access"), "{e:?}");

    // The publisher refuses programs and names no other copy: PubMed Central's store has it.
    let found = find(stored).await.unwrap();
    let added = l
        .ok("knowledge.fetch_fulltext", json!({ "work": found["work"] }))
        .await;
    assert!(added["paper"].is_string(), "{added}");
    // Neither has the store: why is said, with who was asked.
    let e = l
        .call("knowledge.fetch_fulltext", json!({ "work": { "title": "Shown only", "open_access": true,
            "links": { "pdf": "https://closed.example/a.pdf" }, "ids": { "pmcid": "PMC7654321" } } }))
        .await;
    let e = format!("{e:?}");
    assert!(
        e.contains("copy_refused") && e.contains("closed.example"),
        "{e}"
    );
    assert!(e.contains("PubMed Central"), "{e}");

    // A preprint: arXiv's own copy.
    let found = find(arxiv).await.unwrap();
    assert_eq!(
        found["work"]["links"]["pdf"],
        "https://arxiv.org/pdf/1706.03762"
    );
    assert_eq!(found["work"]["open_access"], true);

    for (doi, kind) in [
        ("10.1000/nobody", "unknown_work"),
        ("no doi", "unknown_work"),
        // A source that did not answer may know it.
        ("10.1000/down", "source_failed"),
    ] {
        let e = format!("{:?}", find(doi).await.unwrap_err());
        assert!(e.contains(kind), "{doi}: {e}");
    }
}

/// KNO.8: how many references of the fixture papers are known from the entry alone (offline), with
/// an id (DOI or arXiv) or a title that the sources can be asked for (`--ignored`: every paper).
#[tokio::test]
#[ignore = "reads every fixture paper (slow)"]
async fn resolution_rate_on_the_fixture_papers() {
    let dir = root().join(".fixtures/papers");
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "pdf"))
        .map(|e| format!(".fixtures/papers/{}", e.file_name().to_string_lossy()))
        .collect();
    files.sort();
    let names: Vec<&str> = files.iter().map(String::as_str).collect();
    let Some(l) = lib(&names, no_model()).await else {
        return;
    };
    let (mut all, mut with_id, mut with_title) = (0usize, 0usize, 0usize);
    for (f, paper) in files.iter().zip(&l.ids) {
        let refs = entries(
            l.ok("knowledge.references", json!({ "paper": paper }))
                .await,
        );
        let id = refs
            .iter()
            .filter(|r| {
                r.work
                    .as_ref()
                    .is_some_and(|w| w.ids.doi.is_some() || w.ids.arxiv.is_some())
            })
            .count();
        let title = refs
            .iter()
            .filter(|r| {
                r.work
                    .as_ref()
                    .is_some_and(|w| w.title.split_whitespace().count() >= 3)
            })
            .count();
        println!(
            "{f}: {} references, {id} with an id, {title} with a title",
            refs.len()
        );
        all += refs.len();
        with_id += id;
        with_title += title;
    }
    #[allow(clippy::cast_precision_loss)]
    let share = |n: usize| n as f32 / all.max(1) as f32;
    println!(
        "all: {all} references; with an id {:.2}; with a title {:.2}",
        share(with_id),
        share(with_title)
    );
    assert!(all > 200 && share(with_title) > 0.6);
}

#[tokio::test]
async fn requests_made_elsewhere_are_in_the_log_newest_first() {
    let Some(l) = lib(&[], no_model()).await else {
        return;
    };
    let sent = |purpose: &str, url: &str, status: u16, at: i64| {
        l.bus.events().publish(
            "network.request",
            json!({ "purpose": purpose, "name": "example.org", "url": url, "status": status, "ms": 7 }),
            at,
        );
    };
    sent("model", "https://example.org/v1/chat/completions", 200, 1);
    sent("download", "https://example.org/a.pdf", 0, 2);
    let mut log: Vec<NetworkEntry> = vec![];
    for _ in 0..200 {
        log = serde_json::from_value(l.ok("knowledge.network_log", json!({})).await).unwrap();
        if log.len() == 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let seen: Vec<_> = log
        .iter()
        .map(|e| (e.purpose, e.status, e.name.as_deref()))
        .collect();
    assert_eq!(
        seen,
        [
            (NetworkPurpose::Download, 0, Some("example.org")),
            (NetworkPurpose::Model, 200, Some("example.org")),
        ]
    );
    // An entry written before there were purposes is one of a source.
    let old: NetworkEntry = serde_json::from_value(
        json!({ "at_ms": 1, "source": "arxiv", "url": "u", "status": 200, "ms": 1, "cached": false }),
    )
    .unwrap();
    assert_eq!(old.purpose, NetworkPurpose::Source);
}

/// The works a source says the paper cites are matched with the printed list in one go: the right
/// one is linked, one of the same authors and year is not.
#[tokio::test]
async fn the_list_goes_first() {
    let Some(l) = lib(&[PAPER], no_model()).await else {
        return;
    };
    let paper = &l.ids[0];
    let title =
        "Physics Informed Neural Networks for Control Oriented Thermal Modeling of Buildings";
    let family = "Gokhale";
    l.ok(
        "workspace.set_paper_metadata",
        json!({ "id": paper, "title": title, "authors": ["Gargya Gokhale"], "source": "test" }),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let doi = "10.1016/j.apenergy.2022.118852";
    let raissi = |id: &str, title: &str| {
        json!({
            "id": format!("https://openalex.org/{id}"),
            "title": title,
            "doi": format!("https://doi.org/10.1000/{id}"),
            "publication_year": 2019,
            "authorships": [
                { "author": { "display_name": "Maziar Raissi" } },
                { "author": { "display_name": "Paris Perdikaris" } },
            ],
        })
    };
    let answers = [
        (
            url::crossref_search(format!("{family} {title}").trim(), 5),
            json!({ "message": { "items": [{ "title": [title], "DOI": doi, "author": [{ "family": family }] }] } }),
        ),
        (
            url::openalex_doi(doi),
            json!({ "id": "https://openalex.org/W9", "title": title }),
        ),
        (
            url::openalex_cited_by("W9", 200),
            json!({ "results": [
                raissi("W1", "Hidden physics models: machine learning of nonlinear partial differential equations of another kind"),
                raissi("W2", "Physics-informed neural networks: A deep learning framework for solving forward and inverse problems involving nonlinear partial differential equations"),
            ] }),
        ),
    ];
    for (i, (url, body)) in answers.iter().enumerate() {
        std::fs::write(
            dir.path().join(format!("{i}.json")),
            json!({ "url": url, "body": body }).to_string(),
        )
        .unwrap();
    }
    let recorded = Arc::new(Recorded::new(dir.path()));
    l.knowledge
        .use_scholar(recorded.clone(), Some(l.dir.path().join("knowledge.json")));
    let refused = l
        .call("knowledge.match_references", json!({ "paper": paper }))
        .await;
    assert!(
        format!("{refused:?}").contains("network_off"),
        "{refused:?}"
    );
    l.ok("knowledge.set_network", json!({ "allowed": true }))
        .await;
    let n = l
        .ok("knowledge.match_references", json!({ "paper": paper }))
        .await;
    assert_eq!(n, 1);
    let refs = entries(
        l.ok("knowledge.references", json!({ "paper": paper }))
            .await,
    );
    let linked: Vec<_> = refs.iter().filter(|r| r.resolved).collect();
    assert_eq!(linked.len(), 1);
    assert!(linked[0].text.contains("Raissi"), "{}", linked[0].text);
    assert_eq!(
        linked[0].work.as_ref().unwrap().ids.openalex.as_deref(),
        Some("W2")
    );

    // One no source knows is remembered as such.
    let other = refs.iter().find(|r| !r.resolved).unwrap();
    l.ok(
        "knowledge.resolve_reference",
        json!({ "paper": paper, "index": other.index, "network": true }),
    )
    .await;
    let refs = entries(
        l.ok("knowledge.references", json!({ "paper": paper }))
            .await,
    );
    assert!(refs[other.index as usize].unknown && !refs[other.index as usize].resolved);

    // The list was matched: neither it nor the entry found in it is asked for again.
    let asked = recorded.asked().len();
    let again = l
        .ok("knowledge.match_references", json!({ "paper": paper }))
        .await;
    assert_eq!(again, 0);
    l.ok(
        "knowledge.resolve_reference",
        json!({ "paper": paper, "index": linked[0].index, "network": true }),
    )
    .await;
    assert_eq!(recorded.asked().len(), asked);
}

#[tokio::test]
async fn what_was_not_found_is_not_asked_again() {
    let Some(l) = lib(&[PAPER], no_model()).await else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let nothing = Arc::new(Recorded::new(dir.path()));
    l.knowledge
        .use_scholar(nothing.clone(), Some(l.dir.path().join("knowledge.json")));
    l.ok("knowledge.set_network", json!({ "allowed": true }))
        .await;
    let ask = json!({ "paper": l.ids[0], "index": 0, "network": true });
    l.ok("knowledge.resolve_reference", ask.clone()).await;
    let asked = nothing.asked().len();
    assert!(asked > 0);
    let w: Work = serde_json::from_value(l.ok("knowledge.resolve_reference", ask).await).unwrap();
    assert_eq!(w.sources, [ScholarName::Entry], "what the entry says");
    assert_eq!(nothing.asked().len(), asked);
}

/// Entries looked up at the same time are all kept: none writes over what another found.
#[tokio::test]
async fn entries_looked_up_side_by_side_are_all_kept() {
    let Some(l) = lib(&[PAPER], no_model()).await else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    l.knowledge.use_scholar(
        Arc::new(Recorded::new(dir.path())),
        Some(l.dir.path().join("knowledge.json")),
    );
    let mut told = l.bus.events().subscribe("knowledge.network_changed");
    l.ok("knowledge.set_network", json!({ "allowed": true }))
        .await;
    let ep_bus::Recv::Event(e) = told.recv().await else {
        panic!("said that sources are allowed");
    };
    assert_eq!(e.data["allowed"], json!(true));
    futures::future::join_all((0..8).map(|n| {
        l.ok(
            "knowledge.resolve_reference",
            json!({ "paper": l.ids[0], "index": n, "network": true }),
        )
    }))
    .await;
    let refs: Vec<ReferenceEntry> = serde_json::from_value(
        l.ok("knowledge.references", json!({ "paper": l.ids[0] }))
            .await,
    )
    .unwrap();
    let kept = refs.iter().take(8).filter(|r| r.unknown).count();
    assert_eq!(kept, 8, "{refs:?}");
}

/// A source that asks to wait is told as such, and the entry is not taken for unknown.
#[tokio::test]
async fn a_source_that_asks_to_wait_is_said() {
    struct Busy;
    impl Fetch for Busy {
        fn get<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<Reply, String>> {
            Box::pin(async {
                Ok(Reply {
                    status: 429,
                    body: vec![],
                    retry_after: Some(std::time::Duration::from_mins(1)),
                })
            })
        }
    }
    let Some(l) = lib(&[PAPER], no_model()).await else {
        return;
    };
    l.knowledge
        .use_scholar(Arc::new(Busy), Some(l.dir.path().join("knowledge.json")));
    l.ok("knowledge.set_network", json!({ "allowed": true }))
        .await;
    let ask = json!({ "paper": l.ids[0], "index": 0, "network": true });
    let e = l
        .call("knowledge.resolve_reference", ask)
        .await
        .unwrap_err();
    assert!(format!("{e:?}").contains("sources_wait"), "{e:?}");
    let refs = entries(
        l.ok("knowledge.references", json!({ "paper": l.ids[0] }))
            .await,
    );
    assert!(!refs[0].unknown && !refs[0].resolved);
}
