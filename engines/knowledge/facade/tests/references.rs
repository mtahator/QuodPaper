//! A paper's references: known from the entry alone without the network, looked up in recorded
//! scholarly sources only when the person allows it, kept with the paper, and logged (KNO.7–8).

mod common;

use std::sync::Arc;

use common::{lib, no_model, root};
use ep_knowledge_adapter_scholar::{Recorded, url};
use ep_knowledge_contract::{NetworkEntry, NetworkPurpose, ReferenceEntry, ScholarName, Work};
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
async fn a_whole_list_is_matched_with_what_the_paper_is_known_to_cite() {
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
        .use_scholar(recorded, Some(l.dir.path().join("knowledge.json")));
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
}
