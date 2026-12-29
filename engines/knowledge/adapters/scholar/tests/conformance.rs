//! Every source read into one `Work` from recorded replies; the client's cache, retries, rate
//! limits and log (KNO.7). No live service is called.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ep_knowledge_adapter_scholar::{
    Fetch, Lookup, OnEntry, Recorded, Reply, Scholar, asks_to_wait, parse, url,
};
use ep_knowledge_contract::{NetworkEntry, NoticeKind, ScholarName, Work};
use futures::future::BoxFuture;
use serde_json::json;

const RAISSI: &str = "10.1016/j.jcp.2018.10.045";

fn replies() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../fixtures/replay/scholar")
}

fn scholar() -> (Scholar, Arc<Recorded>) {
    let r = Arc::new(Recorded::new(replies()));
    assert!(r.len() >= 9, "recorded replies: {}", r.len());
    (
        Scholar::new(r.clone(), None).backoff(Duration::from_millis(1)),
        r,
    )
}

#[tokio::test(start_paused = true)]
async fn a_doi_is_read_from_crossref_and_openalex_into_one_work() {
    let (s, _) = scholar();
    let w = s
        .by_doi(&format!("https://doi.org/{RAISSI}"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(w.ids.doi.as_deref(), Some(RAISSI));
    assert_eq!(w.ids.openalex.as_deref(), Some("W2899283552"));
    assert!(w.title.starts_with("Physics-informed neural networks"));
    assert_eq!(w.authors[0], "M. Raissi");
    assert_eq!(w.year, Some(2019));
    assert_eq!(w.venue.as_deref(), Some("Journal of Computational Physics"));
    assert!(
        w.r#abstract
            .as_deref()
            .unwrap()
            .starts_with("We introduce physics-informed neural networks")
    );
    assert_eq!(
        w.links.doi.as_deref(),
        Some("https://doi.org/10.1016/j.jcp.2018.10.045")
    );
    // Not open access: no PDF link, and the text-mining link of Crossref is not taken for one.
    assert!(!w.open_access && w.links.pdf.is_none());
    assert_eq!(w.cited_by, Some(11000));
    assert_eq!(
        w.sources,
        vec![ScholarName::Crossref, ScholarName::OpenAlex]
    );
}

#[tokio::test(start_paused = true)]
async fn an_arxiv_id_is_read_from_the_atom_feed() {
    let (s, _) = scholar();
    let w = s.by_arxiv("arXiv:2111.12066v2").await.unwrap().unwrap();
    assert_eq!(w.ids.arxiv.as_deref(), Some("2111.12066"));
    assert_eq!(
        w.title,
        "Physics Informed Neural Networks for Control Oriented Thermal Modeling of Buildings"
    );
    assert_eq!(
        w.authors,
        vec!["Gargya Gokhale", "Bert Claessens", "Chris Develder"]
    );
    assert_eq!(w.year, Some(2021));
    assert_eq!(w.ids.doi.as_deref(), Some("10.1016/j.apenergy.2022.118852"));
    assert_eq!(
        w.links.pdf.as_deref(),
        Some("http://arxiv.org/pdf/2111.12066v2")
    );
    assert!(w.open_access);
    assert!(w.r#abstract.unwrap().contains("buildings & their control"));
    assert_eq!(w.venue.as_deref(), Some("Applied Energy 314 (2022) 118852"));
}

#[tokio::test(start_paused = true)]
async fn a_title_is_taken_only_when_it_matches() {
    let (s, r) = scholar();
    let vaswani = |year| Lookup {
        title: Some("Attention is all you need".into()),
        author: Some("Vaswani".into()),
        year: Some(year),
        ..Lookup::default()
    };
    // Crossref knows none; OpenAlex answers a different paper ("Is attention all you need for vision?"): passed over;
    // Semantic Scholar's is the one.
    let w = s.find(&vaswani(2017)).await.unwrap().unwrap();
    assert_eq!(w.title, "Attention is All you Need");
    assert_eq!(w.ids.arxiv.as_deref(), Some("1706.03762"));
    assert_eq!(w.sources, vec![ScholarName::SemanticScholar]);
    assert_eq!(r.asked().len(), 3);
    // Another year is not the same work.
    let (s, _) = scholar();
    assert!(s.find(&vaswani(2024)).await.unwrap().is_none());
}

/// arXiv answers once in three seconds: twenty entries nobody knows waited a minute for it. It is
/// asked last, for a preprint or when another source could not say.
#[tokio::test(start_paused = true)]
async fn arxiv_is_asked_last_and_only_for_a_preprint() {
    let asked = async |entry: &str| {
        let (s, r) = scholar();
        let l = Lookup {
            title: Some("A work that no source knows at all".into()),
            entry: Some(entry.into()),
            ..Lookup::default()
        };
        assert!(s.find(&l).await.unwrap().is_none());
        r.asked()
    };
    let journal = asked("A. Nobody, A work that no source knows at all, Energy 12 (2020).").await;
    assert_eq!(journal.len(), 4, "{journal:?}");
    assert!(!journal.iter().any(|u| u.contains("arxiv.org")));
    let preprint = asked("A. Nobody, A work that no source knows at all, arXiv preprint.").await;
    assert_eq!(preprint.len(), 5, "{preprint:?}");
    assert!(preprint[4].contains("arxiv.org"));
}

#[tokio::test(start_paused = true)]
async fn a_reference_is_resolved_by_what_it_gives() {
    let (s, _) = scholar();
    let both = Lookup {
        doi: Some(RAISSI.into()),
        ..Lookup::default()
    };
    assert_eq!(
        s.resolve(&both)
            .await
            .unwrap()
            .unwrap()
            .ids
            .openalex
            .as_deref(),
        Some("W2899283552")
    );
    let arxiv = Lookup {
        arxiv: Some("2111.12066".into()),
        title: Some("ignored".into()),
        ..Lookup::default()
    };
    assert_eq!(s.resolve(&arxiv).await.unwrap().unwrap().year, Some(2021));
    let nothing = Lookup {
        title: Some("A paper no source knows about at all".into()),
        ..Lookup::default()
    };
    assert!(s.resolve(&nothing).await.unwrap().is_none());
}

#[tokio::test(start_paused = true)]
async fn citing_and_related_papers_come_from_openalex() {
    let (s, _) = scholar();
    let w = s.by_doi(RAISSI).await.unwrap().unwrap();
    let citing = s.citing(&w, 10).await.unwrap();
    assert_eq!(citing.len(), 1);
    assert_eq!(citing[0].ids.arxiv.as_deref(), Some("2111.12066"));
    assert_eq!(
        citing[0].links.pdf.as_deref(),
        Some("https://arxiv.org/pdf/2111.12066")
    );
    let related = s.related(&w, 5).await.unwrap();
    let titles: Vec<&str> = related.iter().map(|w| w.title.as_str()).collect();
    assert_eq!(
        titles,
        vec![
            "DeepXDE: A Deep Learning Library for Solving Differential Equations",
            "Physics-informed machine learning"
        ]
    );
    assert!(related[0].open_access && !related[1].open_access);
}

/// What was said back is found however little it is cited: by its title, by the authors' own reply
/// that names it, and by what the publisher registered.
#[tokio::test(start_paused = true)]
async fn comments_and_corrections_of_a_paper_are_found() {
    let dir = tempfile::tempdir().unwrap();
    let work = |n: u32, title: &str, by: &str| {
        json!({ "id": format!("https://openalex.org/W{n}"), "title": title,
            "doi": format!("https://doi.org/10.5555/{n}"),
            "authorships": [{ "author": { "display_name": by } }] })
    };
    let title = "Clay tablets that store heat for a whole winter";
    let put = |name: &str, url: String, body: serde_json::Value| {
        let answer = json!({ "url": url, "body": body });
        std::fs::write(dir.path().join(name), answer.to_string()).unwrap();
    };
    let critique = "Limits of measuring heat in clay";
    put(
        "a.json",
        url::openalex_doi("10.5555/1"),
        work(1, title, "Mara Oduya"),
    );
    put(
        "b.json",
        url::openalex_notices("W1"),
        json!({ "results": [
            work(2, &format!("Comment on “{title}”"), "P. Stranger"),
            work(3, "Reply on RC2", "Mara Oduya"),
            work(4, &format!("Reply to: {critique}"), "Mara Oduya"),
            work(5, "Reply to: Bricks that cool a house", "Mara Oduya"),
            work(6, &format!("Correction to: {title}"), "Mara Oduya"),
        ] }),
    );
    put(
        "c.json",
        url::openalex_citing_titled("W1", critique),
        json!({ "results": [work(7, critique, "Q. Else")] }),
    );
    put(
        "d.json",
        url::crossref_updates("10.5555/1"),
        json!({ "message": { "items": [
            { "DOI": "10.5555/6", "title": [format!("Correction to: {title}")],
              "update-to": [{ "DOI": "10.5555/1", "type": "correction" }] },
        ] } }),
    );
    let s =
        Scholar::new(Arc::new(Recorded::new(dir.path())), None).backoff(Duration::from_millis(1));
    let mut paper = Work {
        title: title.into(),
        ..Work::default()
    };
    paper.ids.doi = Some("10.5555/1".into());
    let found = s.notices(&paper).await.unwrap();
    let mut told: Vec<(NoticeKind, &str)> = found
        .iter()
        .map(|n| (n.kind, n.work.ids.doi.as_deref().unwrap()))
        .collect();
    told.sort_by_key(|(_, doi)| *doi);
    assert_eq!(
        told,
        vec![
            (NoticeKind::Comment, "10.5555/2"),
            (NoticeKind::Reply, "10.5555/4"),
            (NoticeKind::Correction, "10.5555/6"),
            (NoticeKind::Comment, "10.5555/7"),
        ]
    );
}

/// A web page is in no source: papers on the subject of its title are given, never itself.
#[tokio::test(start_paused = true)]
async fn a_work_in_no_source_has_papers_on_its_subject() {
    let title = "How data centers may lead to higher electricity bills";
    let q = "data centers may lead higher electricity bills";
    let dir = tempfile::tempdir().unwrap();
    let answer = json!({
        "url": url::openalex_search(q, 6, false),
        "body": { "results": [
            { "id": "https://openalex.org/W1", "title": title },
            { "id": "https://openalex.org/W2", "title": "Do data centers raise your electricity bill?" },
        ] },
    });
    std::fs::write(dir.path().join("a.json"), answer.to_string()).unwrap();
    let r = Arc::new(Recorded::new(dir.path()));
    let s = Scholar::new(r.clone(), None);
    let page = Work {
        title: title.into(),
        ..Work::default()
    };
    let l = s.related(&page, 5).await.unwrap();
    assert_eq!(l.len(), 1, "{l:?}");
    assert!(l[0].title.starts_with("Do data centers"));
    // One word names no subject: nothing is asked.
    let asked = r.asked().len();
    let short = Work {
        title: "Electricity".into(),
        ..Work::default()
    };
    assert_eq!(s.related(&short, 5).await.unwrap(), []);
    assert_eq!(r.asked().len(), asked);
}

#[tokio::test(start_paused = true)]
async fn the_works_a_paper_cites_come_from_openalex() {
    let (s, _) = scholar();
    let w = s.by_doi(RAISSI).await.unwrap().unwrap();
    let refs = s.references(&w, 10).await.unwrap();
    let titles: Vec<&str> = refs.iter().map(|w| w.title.as_str()).collect();
    assert_eq!(
        titles,
        vec![
            "Deep learning",
            "Automatic differentiation in machine learning: a survey"
        ]
    );
    assert_eq!(refs[0].ids.doi.as_deref(), Some("10.1038/nature14539"));
    assert!(
        refs[0]
            .r#abstract
            .as_deref()
            .unwrap_or("")
            .starts_with("Deep learning allows")
    );
}

#[tokio::test(start_paused = true)]
async fn europe_pmc_is_read_with_its_free_copy() {
    let (s, _) = scholar();
    let l = s
        .search(
            "DOI:10.1038/s41586-021-03819-2",
            &[ScholarName::EuropePmc],
            5,
        )
        .await
        .unwrap();
    let w = &l[0];
    assert_eq!(
        w.title,
        "Highly accurate protein structure prediction with AlphaFold"
    );
    assert_eq!(w.ids.pmid.as_deref(), Some("34265844"));
    assert_eq!(w.ids.pmcid.as_deref(), Some("PMC8371605"));
    assert_eq!(w.authors, vec!["Jumper J", "Evans R", "Pritzel A"]);
    assert_eq!(w.venue.as_deref(), Some("Nature"));
    assert_eq!(
        w.links.pdf.as_deref(),
        Some("https://europepmc.org/articles/PMC8371605?pdf=render")
    );
    assert!(w.open_access);
    assert!(
        w.r#abstract
            .as_deref()
            .unwrap()
            .contains("and understanding their"),
        "tags are taken out"
    );
}

#[tokio::test]
async fn recorded_answers_can_be_slow_and_stand_for_many_addresses() {
    let dir = tempfile::tempdir().unwrap();
    let put = |name: &str, v: serde_json::Value| {
        std::fs::write(dir.path().join(name), v.to_string()).unwrap();
    };
    put("a.json", json!({ "url": "https://a.org/*", "status": 404 }));
    put(
        "b.json",
        json!({ "url": "https://a.org/works*", "status": 200, "body": "b", "ms": 60 }),
    );
    put(
        "c.json",
        json!({ "url": "https://a.org/works/1", "body": "c" }),
    );
    let r = Recorded::new(dir.path());
    assert_eq!(r.get("https://a.org/x").await.unwrap().status, 404);
    assert_eq!(r.get("https://a.org/works/1").await.unwrap().body, b"c");
    let begun = std::time::Instant::now();
    assert_eq!(r.get("https://a.org/works/2").await.unwrap().body, b"b");
    assert!(begun.elapsed() >= Duration::from_millis(60));
}

/// "p < 0.05" is written `&lt;` in an abstract with tags: it is no tag.
#[test]
fn a_less_than_sign_in_an_abstract_loses_no_text() {
    let right = "Yield rose (p < 0.05) in dry fields. It fell elsewhere (n > 20).";
    let written = "Yield rose (p &lt; 0.05) in <i>dry</i> fields. It fell elsewhere (n &gt; 20).";
    let crossref = json!({ "message": {
        "DOI": "10.1000/made.up", "title": ["Ã\u{a0} la carte"],
        "abstract": format!("<jats:p>{written}</jats:p>"),
    } });
    let w = parse::crossref(&crossref["message"]).unwrap();
    assert_eq!(w.r#abstract.as_deref(), Some(right));
    // A no-break space is half of a broken letter.
    assert_eq!(w.title, "à la carte");
    let pmc = json!({ "id": "1", "source": "MED", "pmid": "1", "title": "Made up", "abstractText": written });
    let w = parse::europepmc(&pmc).unwrap();
    assert_eq!(w.r#abstract.as_deref(), Some(right));
    // Also when the sign is not written as it should be, and nothing closes it.
    let pmc = json!({ "id": "1", "source": "MED", "pmid": "1", "title": "Made up", "abstractText": "It fell (p < 0.05)." });
    let w = parse::europepmc(&pmc).unwrap();
    assert_eq!(w.r#abstract.as_deref(), Some("It fell (p < 0.05)."));
}

#[test]
fn works_are_merged() {
    let a = Work {
        title: "T".into(),
        year: Some(2020),
        cited_by: Some(3),
        sources: vec![ScholarName::Crossref],
        ..Work::default()
    };
    let mut b = Work {
        title: "Other".into(),
        r#abstract: Some("A".into()),
        cited_by: Some(9),
        sources: vec![ScholarName::OpenAlex],
        ..Work::default()
    };
    b.ids.doi = Some("10.1/x".into());
    let m = parse::merge(a, b);
    assert_eq!(
        (m.title.as_str(), m.year, m.cited_by),
        ("T", Some(2020), Some(9))
    );
    assert_eq!(m.r#abstract.as_deref(), Some("A"));
    assert_eq!(m.links.doi.as_deref(), Some("https://doi.org/10.1/x"));
    assert_eq!(m.sources.len(), 2);
}

#[test]
fn urls_keep_ids_readable() {
    assert_eq!(
        url::crossref_doi(RAISSI),
        "https://api.crossref.org/works/10.1016/j.jcp.2018.10.045"
    );
    assert_eq!(
        url::openalex_search("a b", 5, true),
        "https://api.openalex.org/works?filter=title.search:a%20b&per-page=5"
    );
}

/// Fails a number of times, then answers.
struct Flaky {
    fails: u32,
    status: u16,
    tries: AtomicU32,
}

impl Fetch for Flaky {
    fn get<'a>(&'a self, _url: &'a str) -> BoxFuture<'a, Result<Reply, String>> {
        Box::pin(async move {
            let n = self.tries.fetch_add(1, Ordering::SeqCst);
            if n < self.fails {
                if self.status == 0 {
                    return Err("connection refused".into());
                }
                return Ok(Reply {
                    status: self.status,
                    body: vec![],
                    retry_after: None,
                });
            }
            Ok(Reply {
                status: 200,
                body: b"{}".to_vec(),
                retry_after: None,
            })
        })
    }
}

fn logged() -> (Arc<Mutex<Vec<NetworkEntry>>>, OnEntry) {
    let seen = Arc::new(Mutex::new(vec![]));
    let into = seen.clone();
    let on: OnEntry = Arc::new(move |e: &NetworkEntry| {
        if let Ok(mut l) = into.lock() {
            l.push(e.clone());
        }
    });
    (seen, on)
}

#[tokio::test(start_paused = true)]
async fn a_failing_source_is_tried_again_then_given_up() {
    let f = Arc::new(Flaky {
        fails: 2,
        status: 503,
        tries: AtomicU32::new(0),
    });
    let (seen, on) = logged();
    let s = Scholar::new(f.clone(), None).on_entry(on);
    assert_eq!(
        s.get(ScholarName::OpenAlex, "https://x/1")
            .await
            .unwrap()
            .as_deref(),
        Some("{}")
    );
    let statuses: Vec<u16> = seen.lock().unwrap().iter().map(|e| e.status).collect();
    assert_eq!(statuses, vec![503, 503, 200]);

    let f = Arc::new(Flaky {
        fails: 9,
        status: 0,
        tries: AtomicU32::new(0),
    });
    let s = Scholar::new(f.clone(), None);
    assert_eq!(
        s.get(ScholarName::OpenAlex, "https://x/2")
            .await
            .unwrap_err(),
        "connection refused"
    );
    assert_eq!(f.tries.load(Ordering::SeqCst), 3);
    assert_eq!(s.log(10).len(), 3);
    // Not found is an answer, not a failure: no retry.
    let f = Arc::new(Flaky {
        fails: 9,
        status: 404,
        tries: AtomicU32::new(0),
    });
    let s = Scholar::new(f.clone(), None);
    assert_eq!(
        s.get(ScholarName::OpenAlex, "https://x/3").await.unwrap(),
        None
    );
    assert_eq!(f.tries.load(Ordering::SeqCst), 1);
}

/// Asks to wait 30 s the first time.
struct Busy(AtomicU32);

impl Fetch for Busy {
    fn get<'a>(&'a self, _url: &'a str) -> BoxFuture<'a, Result<Reply, String>> {
        Box::pin(async move {
            let first = self.0.fetch_add(1, Ordering::SeqCst) == 0;
            Ok(Reply {
                status: if first { 429 } else { 200 },
                body: b"{}".to_vec(),
                retry_after: first.then_some(Duration::from_secs(30)),
            })
        })
    }
}

#[tokio::test(start_paused = true)]
async fn retry_after_is_followed() {
    let f = Arc::new(Busy(AtomicU32::new(0)));
    let s = Scholar::new(f.clone(), None);
    let ask = |doi: &str| {
        let u = url::crossref_doi(doi);
        let s = &s;
        async move { s.get(ScholarName::Crossref, &u).await }
    };
    let e = ask("10.1/a").await.unwrap_err();
    assert!(asks_to_wait(&e) && e.contains("30 s"), "{e}");
    assert_eq!(
        f.0.load(Ordering::SeqCst),
        1,
        "it is not tried again at once"
    );
    // Another question to the same service waits as well.
    tokio::time::sleep(Duration::from_secs(28)).await;
    assert!(asks_to_wait(&ask("10.1/b").await.unwrap_err()));
    assert_eq!(f.0.load(Ordering::SeqCst), 1);
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(ask("10.1/b").await.unwrap().is_some(), "then it goes on");
}

/// Down for a moment, and says to come back in two seconds.
struct Down;

impl Fetch for Down {
    fn get<'a>(&'a self, _url: &'a str) -> BoxFuture<'a, Result<Reply, String>> {
        Box::pin(async {
            Ok(Reply {
                status: 503,
                body: Vec::new(),
                retry_after: Some(Duration::from_secs(2)),
            })
        })
    }
}

#[tokio::test(start_paused = true)]
async fn a_short_wait_is_waited_once() {
    let s = Scholar::new(Arc::new(Down), None);
    let t0 = tokio::time::Instant::now();
    let u = url::crossref_doi("10.1/a");
    let e = s.get(ScholarName::Crossref, &u).await;
    assert_eq!(e.unwrap_err(), "HTTP 503");
    // Three tries: two waits between them, none after the last.
    let took = t0.elapsed();
    let waits = Duration::from_secs(4)..Duration::from_secs(5);
    assert!(waits.contains(&took), "{took:?}");
}

#[tokio::test(start_paused = true)]
async fn a_refusal_of_one_work_holds_for_the_next() {
    let f = Arc::new(Flaky {
        fails: 99,
        status: 429,
        tries: AtomicU32::new(0),
    });
    let s = Scholar::new(f.clone(), None);
    for doi in ["10.1/a", "10.1/b", "10.1/c"] {
        let e = s.get(ScholarName::Crossref, &url::crossref_doi(doi)).await;
        assert!(asks_to_wait(&e.unwrap_err()));
    }
    assert_eq!(f.tries.load(Ordering::SeqCst), 3, "the tries of the first");
}

#[tokio::test(start_paused = true)]
async fn answers_are_cached_and_sources_asked_no_faster_than_they_allow() {
    let dir = tempfile::tempdir().unwrap();
    let r = Arc::new(Recorded::new(replies()));
    let s = Scholar::new(r.clone(), Some(dir.path().join("scholar")));
    let u = url::arxiv_id("2111.12066");
    let t0 = tokio::time::Instant::now();
    assert!(s.get(ScholarName::Arxiv, &u).await.unwrap().is_some());
    // No answer is recorded for this one.
    assert!(
        s.get(ScholarName::Arxiv, &url::arxiv_id("0000.00000"))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        t0.elapsed() >= Duration::from_secs(3),
        "arXiv asks for 3 s between requests"
    );
    assert!(s.get(ScholarName::Arxiv, &u).await.unwrap().is_some());
    assert_eq!(r.asked().len(), 2, "the third came from the cache");
    let log = s.log(10);
    assert!(log[0].cached && !log[1].cached, "{log:?}");
    assert_eq!(log[0].url, u);
}

#[tokio::test(start_paused = true)]
async fn wikipedia_gives_the_introduction_of_the_pages_found_in_search_order() {
    let (s, r) = scholar();
    let found = s
        .search(
            "physics informed neural network",
            &[ScholarName::Wikipedia],
            2,
        )
        .await
        .unwrap();
    // The page without an introduction is left out; the first of the search comes first.
    assert_eq!(found.len(), 1, "{found:?}");
    let w = &found[0];
    assert_eq!(w.title, "Physics-informed neural networks");
    assert!(
        w.r#abstract
            .as_deref()
            .unwrap()
            .contains("embed physical laws")
    );
    assert_eq!(
        w.links.page.as_deref(),
        Some("https://en.wikipedia.org/wiki/Physics-informed_neural_networks")
    );
    assert_eq!(w.sources, vec![ScholarName::Wikipedia]);
    assert!(
        r.asked()[0]
            .starts_with(url::wikipedia_search("physics informed neural network", 2).as_str())
    );
}
