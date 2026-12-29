//! Measured by hand: the links between the public papers, without a model.
#![allow(clippy::expect_used)]

use std::sync::Arc;

use ep_app::App;
use ep_bus::Envelope;
use ep_inference::{Inference, Replay};
use ep_os::fake::FakeDirs;
use serde_json::{Value, json};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "reads every fixture paper (slow); writes to EP_LINKS"]
async fn links_between_the_public_papers() {
    let (Ok(to), Some(natives)) = (std::env::var("EP_LINKS"), ep_testkit::pdfium()) else {
        return;
    };
    let papers = std::env::var("EP_PAPERS")
        .map_or_else(|_| ep_testkit::root().join(".fixtures/papers"), Into::into);
    let d = tempfile::tempdir().expect("tmp");
    let app = App::builder(Arc::new(FakeDirs(d.path().to_path_buf())))
        .inference(Inference::with_backend(Arc::new(Replay::new())))
        .pdf(Some(ep_document::start_pdfium(&natives).expect("pdfium")))
        .build()
        .expect("app");
    app.open(None).await.expect("library");
    let call = async |c: &str, i: Value| app.bus.call(Envelope::new(c, i)).await;
    let mut names = serde_json::Map::new();
    let mut files: Vec<_> = std::fs::read_dir(papers)
        .expect("papers")
        .flatten()
        .map(|f| f.path())
        .collect();
    files.sort();
    for f in files {
        let v = call("workspace.add_file", json!({ "path": f }))
            .await
            .expect("added");
        let name = f.file_stem().map(|n| n.to_string_lossy().to_string());
        names.insert(
            v["paper"]["id"].as_str().expect("id").to_owned(),
            json!(name),
        );
    }
    let profiled = call("connections.profile_library", json!({}))
        .await
        .expect("profiled");
    let _ = call("connections.graph", json!({})).await;
    let graph = call("connections.graph", json!({})).await.expect("graph");
    let map = call("connections.map", json!({})).await.expect("map");
    let mut methods = serde_json::Map::new();
    for id in names.keys() {
        let m = call("connections.methods", json!({ "paper": id })).await;
        methods.insert(id.clone(), m.unwrap_or_default());
    }
    let out = json!({ "names": names, "graph": graph, "profiled": profiled, "methods": methods, "map": map });
    std::fs::write(to, serde_json::to_string(&out).expect("json")).expect("written");
}
