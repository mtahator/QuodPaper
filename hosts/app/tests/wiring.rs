//! What each kind of host gets on its bus, and that a test can compose the engines over its own
//! data folder with a stand-in model.
#![allow(clippy::expect_used)]

use std::collections::BTreeSet;
use std::sync::Arc;

use ep_app::App;
use ep_bus::Envelope;
use ep_inference::{Inference, Replay};
use ep_os::fake::FakeDirs;
use serde_json::{Value, json};

fn engines(app: &App) -> BTreeSet<String> {
    app.bus
        .commands()
        .iter()
        .filter_map(|c| c.name.split_once('.').map(|(e, _)| e.to_string()))
        .collect()
}

#[tokio::test]
async fn every_engine_or_only_the_library_ones() {
    let d = tempfile::tempdir().expect("tmp");
    let dirs = Arc::new(FakeDirs(d.path().to_path_buf()));
    let model = Inference::with_backend(Arc::new(Replay::new()));
    let full = App::builder(dirs.clone())
        .inference(model.clone())
        .pdf(None)
        .realization()
        .build()
        .expect("all");
    assert_eq!(
        engines(&full).into_iter().collect::<Vec<_>>(),
        [
            "connections",
            "document",
            "inference",
            "knowledge",
            "orchestration",
            "publishing",
            "realization",
            "understanding",
            "workspace"
        ]
    );
    assert!(Arc::ptr_eq(full.inference.as_ref().expect("given"), &model));
    full.open(None).await.expect("default library");

    let library = App::builder(dirs)
        .library_only()
        .read_only()
        .pdf(None)
        .build()
        .expect("library");
    assert_eq!(
        engines(&library).into_iter().collect::<Vec<_>>(),
        ["document", "knowledge", "workspace"]
    );
    library.open(None).await.expect("default library");
}

async fn stays_here(app: &App) -> Value {
    app.bus
        .call(Envelope::new(
            "knowledge.sensitivity",
            json!({ "papers": [], "files": [] }),
        ))
        .await
        .expect("ask")["local_only"]
        .clone()
}

#[tokio::test]
async fn the_app_air_gap_is_honoured_by_every_host() {
    let d = tempfile::tempdir().expect("tmp");
    let dirs = Arc::new(FakeDirs(d.path().to_path_buf()));
    let first = App::builder(dirs.clone())
        .library_only()
        .pdf(None)
        .build()
        .expect("app");
    first.open(None).await.expect("open");
    assert_eq!(stays_here(&first).await, false);
    let _: Value = first
        .bus
        .call(Envelope::new(
            "knowledge.set_network",
            json!({ "allowed": false, "air_gapped": true }),
        ))
        .await
        .expect("set");
    let other = App::builder(dirs)
        .library_only()
        .pdf(None)
        .build()
        .expect("app");
    assert_eq!(stays_here(&other).await, true);
}
