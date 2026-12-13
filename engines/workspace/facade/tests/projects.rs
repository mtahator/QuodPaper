//! `workspace.add_to_project` (P1.M7.BRG.1): papers of the open library are copied, with their
//! details and tags, into another project folder that is not opened; the library stays open.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope, FakeClock, SeqIds};
use ep_os::fake::FakeDirs;
use ep_workspace::Workspace;
use ep_workspace_contract::{Added, AddedToProject, Paper, ProjectInfo};
use serde_json::{Value, json};

async fn call<T: serde::de::DeserializeOwned>(
    bus: &Bus,
    name: &str,
    input: Value,
) -> Result<T, CommandError> {
    Ok(serde_json::from_value(bus.call(Envelope::new(name, input)).await?).expect("contract"))
}

#[tokio::test]
async fn papers_go_to_another_project_with_their_tags() {
    let dir = tempfile::tempdir().unwrap();
    let bus = Arc::new(Bus::new(
        Arc::new(FakeClock::at(1_000_000)),
        Arc::new(SeqIds::default()),
    ));
    let ws = Workspace::new(Arc::new(FakeDirs(dir.path().join("app"))));
    ws.register(&bus).unwrap();
    // A project folder, made once; then the library is the open one.
    let thesis = dir.path().join("Thesis");
    let made: ProjectInfo = call(
        &bus,
        "workspace.create_project",
        json!({ "folder": thesis, "name": "Thesis", "kind": "project" }),
    )
    .await
    .unwrap();
    let library: ProjectInfo = call(&bus, "workspace.open_default_library", json!(null))
        .await
        .unwrap();
    let pdf = dir.path().join("swirl.pdf");
    std::fs::write(&pdf, "%PDF-1.4 swirl").unwrap();
    let paper = call::<Added>(&bus, "workspace.add_file", json!({ "path": pdf }))
        .await
        .unwrap()
        .paper;
    call::<Value>(
        &bus,
        "workspace.set_tags",
        json!({ "paper": paper.id, "tags": ["flames"] }),
    )
    .await
    .unwrap();

    let r: AddedToProject = call(
        &bus,
        "workspace.add_to_project",
        json!({ "folder": thesis, "papers": [paper.id], "tags": ["chapter 2"] }),
    )
    .await
    .unwrap();
    assert_eq!((r.project.as_str(), r.added, r.already), ("Thesis", 1, 0));
    // Again: it is there already, and nothing is doubled.
    let again: AddedToProject = call(
        &bus,
        "workspace.add_to_project",
        json!({ "folder": thesis, "papers": [paper.id], "tags": [] }),
    )
    .await
    .unwrap();
    assert_eq!((again.added, again.already), (0, 1));
    // The library is still the open one.
    let now: ProjectInfo = call(&bus, "workspace.current", json!(null)).await.unwrap();
    assert_eq!(now.id, library.id);
    // The open library itself is refused.
    let lib_dir = dir.path().join("app").join("data").join("Library");
    let same = call::<AddedToProject>(
        &bus,
        "workspace.add_to_project",
        json!({ "folder": lib_dir, "papers": [paper.id] }),
    )
    .await
    .unwrap_err();
    assert!(format!("{same:?}").contains("conflict"), "{same:?}");

    // In the project: the paper, with its tags and the new one.
    let opened: ProjectInfo = call(&bus, "workspace.open_project", json!({ "folder": thesis }))
        .await
        .unwrap();
    assert_eq!(opened.id, made.id);
    let there: Vec<Paper> = call(&bus, "workspace.list_papers", json!({}))
        .await
        .unwrap();
    assert_eq!(there.len(), 1);
    assert_eq!(there[0].file.hash, paper.file.hash);
    assert_eq!(
        there[0].tags,
        vec!["chapter 2".to_string(), "flames".to_string()]
    );
}
