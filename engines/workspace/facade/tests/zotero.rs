//! Zotero, read only (plan C2): a collection of a sample Zotero library is brought in, then all of
//! it, then a change in Zotero is brought up to date. Zotero's files are never changed.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines
)] // a scenario test reads top to bottom

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope, FakeClock, SeqIds};
use ep_os::fake::FakeDirs;
use ep_store::rusqlite::Connection;
use ep_workspace::Workspace;
use ep_workspace_contract::{
    Collection, Paper, ProjectInfo, ZoteroApi, ZoteroImported, ZoteroLibrary, ZoteroStatus,
};
use serde_json::{Value, json};

async fn call<T: serde::de::DeserializeOwned>(
    bus: &Bus,
    name: &str,
    input: Value,
) -> Result<T, CommandError> {
    Ok(serde_json::from_value(bus.call(Envelope::new(name, input)).await?).expect("contract"))
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/zotero")
}

/// A Zotero data folder made from the sample (database, Better BibTeX's, two PDFs).
fn sample(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    let db = Connection::open(dir.join("zotero.sqlite")).unwrap();
    db.execute_batch(&std::fs::read_to_string(fixtures().join("sample.sql")).unwrap())
        .unwrap();
    let bbt = Connection::open(dir.join("better-bibtex.sqlite")).unwrap();
    bbt.execute_batch(&std::fs::read_to_string(fixtures().join("better-bibtex.sql")).unwrap())
        .unwrap();
    for (key, name) in [("ATT1", "lovelace.pdf"), ("ATT2", "turing.pdf")] {
        let d = dir.join("storage").join(key);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(name), format!("%PDF-1.4 {name}")).unwrap();
    }
}

fn kind(e: CommandError) -> String {
    match e {
        CommandError::Failed { kind, .. } => kind,
        other => format!("{other:?}"),
    }
}

#[tokio::test]
async fn a_zotero_collection_is_imported_then_brought_up_to_date() {
    let dir = tempfile::tempdir().unwrap();
    let bus = Arc::new(Bus::new(
        Arc::new(FakeClock::at(1_000_000)),
        Arc::new(SeqIds::default()),
    ));
    let ws = Workspace::new(Arc::new(FakeDirs(dir.path().join("app"))));
    ws.register(&bus).unwrap();
    // Nothing answers on this port: Zotero is "not running".
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    ws.use_zotero_port(closed.local_addr().unwrap().port());
    drop(closed);
    let _: ProjectInfo = call(&bus, "workspace.open_default_library", json!(null))
        .await
        .unwrap();

    let status: ZoteroStatus = call(&bus, "workspace.zotero_status", json!(null))
        .await
        .unwrap();
    assert_eq!(status.api, ZoteroApi::NotRunning);
    assert!(!status.better_bibtex);
    let off = call::<ZoteroLibrary>(&bus, "workspace.zotero_library", json!({}))
        .await
        .unwrap_err();
    assert_eq!(kind(off), "zotero_unavailable");

    let data = dir.path().join("Zotero");
    sample(&data);
    let first_copy = std::fs::read(data.join("zotero.sqlite")).unwrap();
    let lib: ZoteroLibrary = call(
        &bus,
        "workspace.zotero_library",
        json!({ "data_dir": data }),
    )
    .await
    .unwrap();
    assert_eq!(lib.items.len(), 3);

    // One collection: "Computing" holds the book and a paper without a PDF.
    let first: ZoteroImported = call(
        &bus,
        "workspace.zotero_import",
        json!({ "data_dir": data, "collections": ["COLL1"] }),
    )
    .await
    .unwrap();
    assert_eq!(
        (first.added, first.already, first.updated, first.without_pdf),
        (1, 0, 0, 1)
    );
    let turing: Paper = call(
        &bus,
        "workspace.get_paper",
        json!({ "id": first.papers[0] }),
    )
    .await
    .unwrap();
    assert_eq!(turing.title.as_deref(), Some("On Computable Numbers"));
    assert_eq!(turing.authors, ["Turing, Alan"]);
    assert_eq!(turing.metadata_source.as_deref(), Some("zotero"));
    assert_eq!(turing.tags, ["computing"]);
    assert_eq!(turing.external.len(), 1);
    assert_eq!(turing.external[0].key, "ITEM2");
    assert!(
        turing
            .original_path
            .as_deref()
            .unwrap()
            .ends_with("turing.pdf")
    );

    // Everything: the article comes in, in "History" inside "Computing"; the book is already there.
    let all: ZoteroImported = call(
        &bus,
        "workspace.zotero_import",
        json!({ "data_dir": data, "collections": [] }),
    )
    .await
    .unwrap();
    assert_eq!(
        (all.added, all.already, all.updated, all.without_pdf),
        (1, 1, 0, 1)
    );
    let cols: Vec<Collection> = call(&bus, "workspace.list_collections", json!(null))
        .await
        .unwrap();
    let computing = cols.iter().find(|c| c.name == "Computing").unwrap();
    let history = cols.iter().find(|c| c.name == "History").unwrap();
    assert_eq!(history.parent, Some(computing.id));
    assert_eq!(cols.len(), 2, "folders are not made twice: {cols:?}");
    let ada: Paper = call(&bus, "workspace.get_paper", json!({ "id": all.papers[0] }))
        .await
        .unwrap();
    assert_eq!(
        ada.external[0].citekey.as_deref(),
        Some("lovelace1843notes")
    );
    assert_eq!(ada.doi.as_deref(), Some("10.1000/ada.1843"));
    assert_eq!(ada.tags, ["computing", "history"]);

    // Reading and importing left Zotero's database as it was.
    assert_eq!(
        std::fs::read(data.join("zotero.sqlite")).unwrap(),
        first_copy
    );

    // A title the person set stays; a new tag in Zotero comes in on the next import.
    let _: Paper = call(
        &bus,
        "workspace.set_paper_metadata",
        json!({ "id": ada.id, "title": "My title", "source": "user" }),
    )
    .await
    .unwrap();
    Connection::open(data.join("zotero.sqlite"))
        .unwrap()
        .execute_batch(
            "INSERT INTO tags VALUES (3, 'engines'); INSERT INTO itemTags VALUES (1, 3, 0);",
        )
        .unwrap();
    // (That stood in for Zotero; from here its file must not change.)
    let before = std::fs::read(data.join("zotero.sqlite")).unwrap();
    let again: ZoteroImported = call(&bus, "workspace.zotero_import", json!({ "data_dir": data }))
        .await
        .unwrap();
    assert_eq!((again.added, again.already, again.updated), (0, 2, 1));
    let ada: Paper = call(&bus, "workspace.get_paper", json!({ "id": ada.id }))
        .await
        .unwrap();
    assert_eq!(ada.title.as_deref(), Some("My title"));
    assert!(ada.tags.contains(&"engines".to_string()));

    // Zotero's database was only read.
    assert_eq!(std::fs::read(data.join("zotero.sqlite")).unwrap(), before);
}
