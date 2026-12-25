//! Air-gap (plan C3), the guarantee "local-only text never goes to a remote backend" for papers
//! and folders kept offline and for the whole app: with models running on a server, a chat about
//! such a paper is answered here, and nothing goes to the web.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{MANUAL, lib, root};
use ep_inference::contract::Server;
use ep_inference::{Inference, Replay};
use ep_knowledge_adapter_scholar::Recorded;
use ep_knowledge_contract::ChatTurn;
use serde_json::{Value, json};

type Answer<'a> = std::pin::Pin<
    Box<
        dyn std::future::Future<
                Output = Result<ep_inference::Completion, ep_inference::BackendError>,
            > + Send
            + 'a,
    >,
>;

/// A model on another computer that counts what it was asked.
struct Served(Arc<AtomicUsize>);
impl ep_inference::InferenceBackend for Served {
    fn name(&self) -> String {
        "openai/University".into()
    }
    fn is_local(&self) -> bool {
        false
    }
    fn model(&self) -> Option<String> {
        Some("big".into())
    }
    fn complete<'a>(
        &'a self,
        req: &'a ep_inference::Prepared,
        _: ep_inference::OnToken<'a>,
        _: ep_inference::IsCancelled<'a>,
    ) -> Answer<'a> {
        self.0.fetch_add(1, Ordering::SeqCst);
        let text = if req.task == "chat.step" {
            common::ENOUGH
        } else {
            "From the server."
        };
        Box::pin(async move {
            Ok(ep_inference::Completion {
                text: text.into(),
                ..Default::default()
            })
        })
    }
}

/// The details of a paper are looked up once, and only when sources may be asked and the paper is
/// not kept offline.
#[tokio::test]
async fn nothing_is_asked_when_sources_are_off() {
    let Some(l) = lib(&[MANUAL], common::no_model()).await else {
        return;
    };
    let recorded = Arc::new(Recorded::new(root().join("fixtures/replay/scholar")));
    l.knowledge
        .use_scholar(recorded.clone(), Some(l.dir.path().join("knowledge.json")));
    let paper = l.ids[0].clone();
    let look = async || {
        l.ok("knowledge.look_up_paper", json!({ "paper": paper }))
            .await
    };
    let set = async |i: Value| l.ok("workspace.set_paper_metadata", i).await;
    let not = json!({ "asked": false, "found": false });
    // Without a DOI there is nothing to ask.
    l.ok("knowledge.set_network", json!({ "allowed": true }))
        .await;
    assert_eq!(look().await, not);
    set(json!({ "id": paper, "title": "Attention is all you need", "doi": "10.48550/arxiv.1706.03762", "source": "pdf-page" })).await;

    // Sources off; the whole app offline; this paper kept offline.
    for off in [
        json!({ "allowed": false }),
        json!({ "allowed": true, "air_gapped": true }),
    ] {
        l.ok("knowledge.set_network", off).await;
        assert_eq!(look().await, not);
    }
    l.ok("knowledge.set_network", json!({ "allowed": true }))
        .await;
    let gap = |on: bool| json!({ "paper": paper, "on": on });
    l.ok("workspace.set_air_gap", gap(true)).await;
    assert_eq!(look().await, not);
    assert!(recorded.asked().is_empty(), "{:?}", recorded.asked());

    // Allowed: asked, kept, and not asked again.
    l.ok("workspace.set_air_gap", gap(false)).await;
    assert_eq!(look().await, json!({ "asked": true, "found": true }));
    let kept = l.ok("workspace.get_paper", json!({ "id": paper })).await;
    assert_eq!(kept["authors"], json!(["Ashish Vaswani", "Noam Shazeer"]));
    assert_eq!(kept["year"], 2017);
    assert_eq!(kept["metadata_source"], "scholar");
    let asked = recorded.asked().len();
    assert_eq!(look().await, not);
    assert_eq!(recorded.asked().len(), asked);

    // A DOI that belongs to another work (one that is only cited) gives no details.
    set(json!({ "id": paper, "title": "User Manual", "doi": "10.48550/arxiv.2111.12066", "source": "pdf-page" })).await;
    assert_eq!(look().await, json!({ "asked": true, "found": false }));
    let kept = l.ok("workspace.get_paper", json!({ "id": paper })).await;
    assert_eq!(kept["title"], "User Manual");
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one scenario
async fn papers_and_folders_kept_offline_are_answered_here() {
    let replay = Replay::new()
        .on("chat.step", common::ENOUGH)
        .on("chat.answer", "From here.")
        .on("chat.outside", "Outside.");
    let inference = Inference::with_backend(Arc::new(replay));
    let asked = Arc::new(AtomicUsize::new(0));
    let a = asked.clone();
    inference.use_server_backends(Arc::new(move |_: &Server, _: &str| {
        Arc::new(Served(a.clone())) as Arc<dyn ep_inference::InferenceBackend>
    }));
    let Some(l) = lib(&[MANUAL], inference).await else {
        return;
    };
    let recorded = Arc::new(Recorded::new(root().join("fixtures/replay/scholar")));
    l.knowledge
        .use_scholar(recorded.clone(), Some(l.dir.path().join("knowledge.json")));
    l.ok("knowledge.set_network", json!({ "allowed": true }))
        .await;
    let s: Server = serde_json::from_value(
        l.ok(
            "inference.add_server",
            json!({ "kind": "openai", "name": "University", "address": "https://gpu.example.org" }),
        )
        .await,
    )
    .unwrap();
    l.ok(
        "inference.set_server_models",
        json!({ "id": s.id, "models": ["big"] }),
    )
    .await;
    l.ok("inference.choose", json!({ "runs": "api" })).await;
    let paper = l.ids[0].clone();
    let chat = |scope: Value| {
        let l = &l;
        async move {
            let v = l
                .ok(
                    "knowledge.paper_chat",
                    json!({ "scope": scope, "question": "How do I clean the grinder?", "outside": true }),
                )
                .await;
            serde_json::from_value::<ChatTurn>(v).unwrap();
        }
    };
    let now = || asked.load(Ordering::SeqCst);
    let by_paper = json!({ "papers": [paper] });

    // Not kept offline: the server answers.
    chat(by_paper.clone()).await;
    let served = now();
    assert!(served >= 1);

    // The paper kept offline: answered here, nothing to the server or the web.
    let web_before = recorded.asked().len();
    l.ok(
        "workspace.set_air_gap",
        json!({ "paper": paper, "on": true }),
    )
    .await;
    chat(by_paper.clone()).await;
    assert_eq!(now(), served, "nothing reached the server");
    l.ok(
        "workspace.set_air_gap",
        json!({ "paper": paper, "on": false }),
    )
    .await;

    // A folder holding it, kept offline: the same, asked by paper or by folder.
    let outer = l
        .ok("workspace.create_collection", json!({ "name": "Clinic" }))
        .await;
    let inner = l
        .ok(
            "workspace.create_collection",
            json!({ "name": "Patients", "parent": outer["id"] }),
        )
        .await;
    l.ok(
        "workspace.add_to_collection",
        json!({ "collection": inner["id"], "papers": [paper] }),
    )
    .await;
    l.ok(
        "workspace.set_air_gap",
        json!({ "collection": outer["id"], "on": true }),
    )
    .await;
    chat(by_paper.clone()).await;
    chat(json!({ "collection": inner["id"] })).await;
    // The whole library holds something kept offline.
    chat(json!({})).await;
    assert_eq!(now(), served, "nothing reached the server");
    assert_eq!(
        recorded.asked().len(),
        web_before,
        "nothing went to the web"
    );
    l.ok(
        "workspace.set_air_gap",
        json!({ "collection": outer["id"], "on": false }),
    )
    .await;

    // The whole app air-gapped: answered here; scholarly sources are off.
    let n = l
        .ok(
            "knowledge.set_network",
            json!({ "allowed": true, "air_gapped": true }),
        )
        .await;
    assert_eq!(n["allowed"], false, "air-gapped: nothing is asked");
    chat(by_paper.clone()).await;
    assert_eq!(now(), served);
    let gap = l
        .ok("knowledge.sensitivity", json!({ "papers": [paper] }))
        .await;
    assert_eq!(gap["local_only"], true);

    // Back on the network: the server answers again.
    l.ok("knowledge.set_network", json!({ "allowed": true }))
        .await;
    chat(by_paper).await;
    assert!(now() > served);
}
