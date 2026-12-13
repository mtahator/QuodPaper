//! Papers and folders kept offline (plan C3): a folder keeps the papers in it, and in the folders
//! inside it, offline; a paper can be kept offline by itself; papers are found by id or file.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope, FakeClock, SeqIds};
use ep_os::fake::FakeDirs;
use ep_workspace::Workspace;
use ep_workspace_contract::{Added, AirGap, Collection, Paper, ProjectInfo};
use serde_json::{Value, json};

async fn call<T: serde::de::DeserializeOwned>(
    bus: &Bus,
    name: &str,
    input: Value,
) -> Result<T, CommandError> {
    Ok(serde_json::from_value(bus.call(Envelope::new(name, input)).await?).expect("contract"))
}

#[tokio::test]
async fn folders_and_papers_kept_offline() {
    let dir = tempfile::tempdir().unwrap();
    let bus = Arc::new(Bus::new(
        Arc::new(FakeClock::at(1_000_000)),
        Arc::new(SeqIds::default()),
    ));
    let ws = Workspace::new(Arc::new(FakeDirs(dir.path().join("app"))));
    ws.register(&bus).unwrap();
    let _: ProjectInfo = call(&bus, "workspace.open_default_library", json!(null))
        .await
        .unwrap();
    let mut papers = vec![];
    for name in ["a.pdf", "b.pdf"] {
        let f = dir.path().join(name);
        std::fs::write(&f, format!("%PDF-1.4 {name}")).unwrap();
        let a: Added = call(&bus, "workspace.add_file", json!({ "path": f }))
            .await
            .unwrap();
        papers.push(a.paper);
    }
    let (a, b) = (&papers[0], &papers[1]);
    let outer: Collection = call(
        &bus,
        "workspace.create_collection",
        json!({ "name": "Clinic" }),
    )
    .await
    .unwrap();
    let inner: Collection = call(
        &bus,
        "workspace.create_collection",
        json!({ "name": "Patients", "parent": outer.id }),
    )
    .await
    .unwrap();
    let _: Collection = call(
        &bus,
        "workspace.add_to_collection",
        json!({ "collection": inner.id, "papers": [a.id] }),
    )
    .await
    .unwrap();
    let gap = |q: Value| {
        let bus = bus.clone();
        async move {
            call::<AirGap>(&bus, "workspace.air_gap", q)
                .await
                .unwrap()
                .air_gapped
        }
    };
    assert!(!gap(json!({ "papers": [a.id, b.id] })).await);
    assert!(!gap(json!({ "library": true })).await);

    // The outer folder keeps the paper in the inner one offline, found by id or by its file.
    let _: Value = call(
        &bus,
        "workspace.set_air_gap",
        json!({ "collection": outer.id, "on": true }),
    )
    .await
    .unwrap();
    assert!(gap(json!({ "papers": [a.id] })).await);
    assert!(gap(json!({ "files": [a.file.hash] })).await);
    assert!(!gap(json!({ "papers": [b.id] })).await);
    assert!(gap(json!({ "library": true })).await);
    let cols: Vec<Collection> = call(&bus, "workspace.list_collections", json!(null))
        .await
        .unwrap();
    assert!(cols.iter().find(|c| c.id == outer.id).unwrap().air_gapped);

    // Off again; then one paper by itself.
    let _: Value = call(
        &bus,
        "workspace.set_air_gap",
        json!({ "collection": outer.id, "on": false }),
    )
    .await
    .unwrap();
    assert!(!gap(json!({ "papers": [a.id] })).await);
    let _: Value = call(
        &bus,
        "workspace.set_air_gap",
        json!({ "paper": b.id, "on": true }),
    )
    .await
    .unwrap();
    assert!(gap(json!({ "papers": [a.id, b.id] })).await);
    let p: Paper = call(&bus, "workspace.get_paper", json!({ "id": b.id }))
        .await
        .unwrap();
    assert!(p.air_gapped);

    let neither = call::<Value>(&bus, "workspace.set_air_gap", json!({ "on": true }))
        .await
        .unwrap_err();
    assert!(matches!(neither, CommandError::InvalidInput { .. }));
}
