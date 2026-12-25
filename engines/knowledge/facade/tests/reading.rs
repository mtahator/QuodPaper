//! The AI outline and Quick Read (plan C12, P1.M7.UND.4–5): every bullet and point rests on a
//! quote that stands in the passage it names; made-up quotes are dropped; the outline is kept.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{MANUAL, lib};
use ep_inference::Inference;
use ep_knowledge_contract::{AiOutline, QuickRead};
use serde_json::json;

type Answer<'a> = std::pin::Pin<
    Box<
        dyn std::future::Future<
                Output = Result<ep_inference::Completion, ep_inference::BackendError>,
            > + Send
            + 'a,
    >,
>;

/// A model that quotes the first passage it is shown, adds one made-up point, and counts calls.
struct Quoting(Arc<AtomicUsize>, AtomicUsize);
impl ep_inference::InferenceBackend for Quoting {
    fn name(&self) -> String {
        "quoting".into()
    }
    fn is_local(&self) -> bool {
        true
    }
    fn model(&self) -> Option<String> {
        Some("quoting".into())
    }
    fn complete<'a>(
        &'a self,
        req: &'a ep_inference::Prepared,
        _: ep_inference::OnToken<'a>,
        _: ep_inference::IsCancelled<'a>,
    ) -> Answer<'a> {
        self.0.fetch_add(1, Ordering::SeqCst);
        let all: String = req
            .messages
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let start = all.find("[1] (page ").expect("passages");
        let after = &all[start..];
        let body = &after[after.find(") ").unwrap() + 2..];
        let quote = body
            .split_whitespace()
            .take(8)
            .collect::<Vec<_>>()
            .join(" ");
        let real = json!({ "text": "What the passage says", "details": "More", "passage": 1, "quote": quote });
        let fake = json!({ "text": "Made up", "details": "", "passage": 1, "quote": "the moon is made of green cheese" });
        let bare = |mut v: serde_json::Value| {
            v.as_object_mut().unwrap().remove("details");
            v
        };
        // Answered by what is read next, not by the first passages.
        let later = all.contains("dragon") && self.1.fetch_add(1, Ordering::SeqCst) == 0;
        let text = if all.contains("You outline one section") {
            json!({ "bullets": [bare(real), bare(fake)] })
        } else if later || all.contains("unicorn") {
            json!({ "addressed": false, "overview": "", "answers": [], "approach": [], "considerations": [] })
        } else {
            json!({ "addressed": true, "overview": "The manual says how.", "answers": [real.clone(), fake.clone()], "approach": [bare(real)], "considerations": [bare(fake)] })
        };
        Box::pin(async move {
            Ok(ep_inference::Completion {
                text: text.to_string(),
                ..Default::default()
            })
        })
    }
}

#[tokio::test]
async fn outline_and_quick_read_rest_on_quotes() {
    let calls = Arc::new(AtomicUsize::new(0));
    let inference = Inference::with_backend(Arc::new(Quoting(calls.clone(), AtomicUsize::new(0))));
    let Some(l) = lib(&[MANUAL], inference).await else {
        return;
    };
    let paper = &l.ids[0];
    let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");

    // The outline: key sections, each bullet with its quote; the made-up one is gone.
    let o: AiOutline =
        serde_json::from_value(l.ok("knowledge.outline", json!({ "paper": paper })).await).unwrap();
    assert!(!o.sections.is_empty(), "{o:?}");
    assert!(!o.kept);
    let p = l.ok("workspace.get_paper", json!({ "id": paper })).await;
    for s in &o.sections {
        assert_eq!(s.bullets.len(), 1, "{s:?}");
        let b = &s.bullets[0];
        let text = l
            .ok(
                "document.text",
                json!({ "file": p["file"], "page": b.page }),
            )
            .await;
        let page = squash(text["text"].as_str().unwrap()).replace('\u{ad}', "");
        assert!(
            page.contains(&squash(&b.quote)) || b.quads.iter().any(|q| q.page != b.page),
            "{:?} not on page {}",
            b.quote,
            b.page
        );
    }
    // Asked again: kept, the model is not asked.
    let before = calls.load(Ordering::SeqCst);
    let again: AiOutline =
        serde_json::from_value(l.ok("knowledge.outline", json!({ "paper": paper })).await).unwrap();
    assert!(again.kept);
    assert_eq!(again.sections, o.sections);
    assert_eq!(calls.load(Ordering::SeqCst), before);
    // Kept with the paper (outlines/), and given back without making one.
    let kept = l
        .ok("workspace.get_outlines", json!({ "papers": [paper] }))
        .await;
    assert_eq!(kept[0]["data"]["hash"], p["file"]["hash"]);
    let shown: Option<AiOutline> = serde_json::from_value(
        l.ok("knowledge.kept_outline", json!({ "paper": paper }))
            .await,
    )
    .unwrap();
    assert_eq!(shown.map(|o| o.sections), Some(o.sections.clone()));
    assert_eq!(calls.load(Ordering::SeqCst), before);

    // Quick Read: answers and approach with quotes; the made-up consideration is gone.
    let q: QuickRead = serde_json::from_value(
        l.ok(
            "knowledge.quick_read",
            json!({ "paper": paper, "question": "How is the grinder cleaned?" }),
        )
        .await,
    )
    .unwrap();
    assert!(q.addressed, "{q:?}");
    assert_eq!(
        (q.answers.len(), q.approach.len(), q.considerations.len()),
        (1, 1, 0)
    );
    assert_eq!(q.answers[0].details, "More");
    // Not in the paper: said so, nothing listed.
    let no: QuickRead = serde_json::from_value(
        l.ok(
            "knowledge.quick_read",
            json!({ "paper": paper, "question": "Where does the unicorn live?" }),
        )
        .await,
    )
    .unwrap();
    assert!(!no.addressed);
    assert!(no.answers.is_empty() && no.overview.is_empty());

    // Quick Read in the chat: a turn whose points cite their quotes.
    let turn = l
        .ok(
            "knowledge.paper_chat",
            json!({ "scope": { "papers": [paper] }, "question": "How is the grinder cleaned?", "mode": "quick_read" }),
        )
        .await;
    assert_eq!(turn["mode"], json!("quick_read"));
    assert_eq!(turn["status"], json!("supported"), "{turn}");
    assert_eq!(turn["cites"].as_array().map(Vec::len), Some(2));
    assert!(
        turn["answer"]
            .as_str()
            .unwrap_or("")
            .contains("**Answers**")
    );
}

/// Not in the best passages: the next ones are read before it says so (a paper's table stood
/// thirteenth for a question about it, and Quick Read said the paper did not have it).
#[tokio::test]
async fn quick_read_reads_on_before_it_says_not_found() {
    let calls = Arc::new(AtomicUsize::new(0));
    let inference = Inference::with_backend(Arc::new(Quoting(calls.clone(), AtomicUsize::new(0))));
    let Some(l) = lib(&[".fixtures/papers/gcbb-13013.pdf"], inference).await else {
        return;
    };
    let read = async |question: &str| -> (QuickRead, usize) {
        let before = calls.load(Ordering::SeqCst);
        let q = l
            .ok(
                "knowledge.quick_read",
                json!({ "paper": l.ids[0], "question": question }),
            )
            .await;
        let made = calls.load(Ordering::SeqCst) - before;
        (serde_json::from_value(q).unwrap(), made)
    };
    let (first, n) = read("How does forest carbon change with demand?").await;
    assert!(first.addressed && n == 1, "{n} {first:?}");
    let (later, n) = read("How does forest carbon change with dragon demand?").await;
    assert!(later.addressed && n == 2, "{n} {later:?}");
    let (none, n) = read("How does forest carbon change with unicorn demand?").await;
    assert!(!none.addressed && n == 2, "{n} {none:?}");
}
