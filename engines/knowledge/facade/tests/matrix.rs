//! The cross-paper matrix (plan C9): a cell is filled only from its paper's own passages, with a
//! quote that stands in the passage it names; an answer whose quote is not the paper's words is
//! *Not stated*.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use std::sync::Arc;

use common::{MANUAL, REPORT, lib};
use ep_inference::Inference;
use ep_knowledge_contract::{CellStatus, MatrixCell};
use serde_json::json;

type Answer<'a> = std::pin::Pin<
    Box<
        dyn std::future::Future<
                Output = Result<ep_inference::Completion, ep_inference::BackendError>,
            > + Send
            + 'a,
    >,
>;

/// A model that quotes the first passage it is shown, or, asked about baselines, makes one up.
struct Quoting;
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
        let all: String = req
            .messages
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let text = if all.contains("baselines") {
            json!({ "stated": true, "value": "Model X", "passage": 1, "quote": "We compare against Model X and Model Y." })
        } else {
            let start = all.find("[1] (page ").expect("passages");
            let after = &all[start..];
            let body = &after[after.find(") ").unwrap() + 2..];
            let words: Vec<&str> = body.split_whitespace().take(9).collect();
            json!({ "stated": true, "value": words[..3].join(" "), "passage": 1, "quote": words.join(" ") })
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
async fn cells_come_from_their_paper_with_quotes_that_stand() {
    let inference = Inference::with_backend(Arc::new(Quoting));
    let Some(l) = lib(&[MANUAL, REPORT], inference).await else {
        return;
    };
    let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    for paper in &l.ids {
        let cell: MatrixCell = serde_json::from_value(
            l.ok(
                "knowledge.matrix_cell",
                json!({ "paper": paper, "column": { "kind": "custom", "question": "How is it cleaned and looked after?" } }),
            )
            .await,
        )
        .unwrap();
        assert_eq!(cell.status, CellStatus::Stated, "{cell:?}");
        // The quote is the paper's own words, on the page given.
        let p = l.ok("workspace.get_paper", json!({ "id": paper })).await;
        let page = cell.page.unwrap();
        let text = l
            .ok("document.text", json!({ "file": p["file"], "page": page }))
            .await;
        let quote = cell.quote.clone().unwrap();
        let page_text = squash(text["text"].as_str().unwrap()).replace('\u{ad}', "");
        assert!(
            page_text.contains(&squash(&quote)) || cell.quads.iter().any(|q| q.page != page),
            "{quote:?} not on page {page}"
        );
        assert!(quote.contains(cell.value.as_deref().unwrap()));

        // A quote that is not the paper's words: not stated.
        let made_up: MatrixCell = serde_json::from_value(
            l.ok(
                "knowledge.matrix_cell",
                json!({ "paper": paper, "column": { "kind": "baselines" } }),
            )
            .await,
        )
        .unwrap();
        assert_eq!(made_up.status, CellStatus::NotStated, "{made_up:?}");
        assert_eq!(made_up.quote, None);
    }
    let empty = l
        .call(
            "knowledge.matrix_cell",
            json!({ "paper": l.ids[0], "column": { "kind": "custom", "question": "  " } }),
        )
        .await
        .unwrap_err();
    assert!(
        format!("{empty:?}").contains("nothing_to_find"),
        "{empty:?}"
    );
}
