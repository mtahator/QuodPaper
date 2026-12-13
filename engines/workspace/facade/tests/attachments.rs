//! Supplementary files (plan C7): an SI PDF becomes a paper of the library and is listed under the
//! paper it belongs to; CSV and TSV sheets are kept as they are; other files are refused; taking a
//! file off a paper leaves the file in the store.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines
)]

use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope, FakeClock, SeqIds};
use ep_os::fake::FakeDirs;
use ep_workspace::Workspace;
use ep_workspace_contract::{Added, Attachment, AttachmentKind, Paper, ProjectInfo};
use serde_json::{Value, json};

async fn call<T: serde::de::DeserializeOwned>(
    bus: &Bus,
    name: &str,
    input: Value,
) -> Result<T, CommandError> {
    Ok(serde_json::from_value(bus.call(Envelope::new(name, input)).await?).expect("contract"))
}

#[tokio::test]
async fn attach_list_and_take_off_supplementary_files() {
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
    let main = dir.path().join("paper.pdf");
    std::fs::write(&main, "%PDF-1.4 main").unwrap();
    let paper = call::<Added>(&bus, "workspace.add_file", json!({ "path": main }))
        .await
        .unwrap()
        .paper;

    let si = dir.path().join("Supplementary Information.pdf");
    std::fs::write(&si, "%PDF-1.4 supplement").unwrap();
    let csv = dir.path().join("Supplementary Data 1.csv");
    std::fs::write(&csv, "gene,score\r\nBRCA1,0.9\r\n").unwrap();
    let tsv = dir.path().join("Table S2.txt");
    std::fs::write(&tsv, "a\tb\n1\t2\n").unwrap();
    let xlsx = dir.path().join("Data S3.xlsx");
    std::fs::write(&xlsx, b"PK\x03\x04\0\0binary").unwrap();

    let a: Attachment = call(
        &bus,
        "workspace.attach",
        json!({ "paper": paper.id, "path": si }),
    )
    .await
    .unwrap();
    assert_eq!(a.kind, AttachmentKind::Pdf);
    let si_paper = a.as_paper.expect("an SI PDF is a paper of the library");
    let p: Paper = call(&bus, "workspace.get_paper", json!({ "id": si_paper }))
        .await
        .unwrap();
    assert_eq!(p.file, a.file);
    for f in [&csv, &tsv] {
        let _: Attachment = call(
            &bus,
            "workspace.attach",
            json!({ "paper": paper.id, "path": f }),
        )
        .await
        .unwrap();
    }
    // The same file again changes nothing.
    let again: Attachment = call(
        &bus,
        "workspace.attach",
        json!({ "paper": paper.id, "path": csv }),
    )
    .await
    .unwrap();
    let refused = call::<Attachment>(
        &bus,
        "workspace.attach",
        json!({ "paper": paper.id, "path": xlsx }),
    )
    .await
    .unwrap_err();
    assert!(
        format!("{refused:?}").contains("unsupported_file"),
        "{refused:?}"
    );
    let itself = call::<Attachment>(
        &bus,
        "workspace.attach",
        json!({ "paper": paper.id, "path": main }),
    )
    .await
    .unwrap_err();
    assert!(
        format!("{itself:?}").contains("unsupported_file"),
        "{itself:?}"
    );

    let listed: Vec<Attachment> = call(&bus, "workspace.attachments", json!({ "paper": paper.id }))
        .await
        .unwrap();
    let kinds: Vec<(AttachmentKind, &str)> =
        listed.iter().map(|a| (a.kind, a.name.as_str())).collect();
    assert_eq!(
        kinds,
        [
            (AttachmentKind::Csv, "Supplementary Data 1.csv"),
            (AttachmentKind::Pdf, "Supplementary Information.pdf"),
            (AttachmentKind::Tsv, "Table S2.txt"),
        ]
    );
    assert_eq!(listed[0].file.media_type.0, "text/csv");
    assert_eq!(listed[0].file, again.file);
    let all: Vec<Attachment> = call(&bus, "workspace.attachments", json!({}))
        .await
        .unwrap();
    assert_eq!(all.len(), 3);

    let () = call(
        &bus,
        "workspace.detach",
        json!({ "paper": paper.id, "file": again.file }),
    )
    .await
    .unwrap();
    let left: Vec<Attachment> = call(&bus, "workspace.attachments", json!({ "paper": paper.id }))
        .await
        .unwrap();
    assert_eq!(left.len(), 2);
    assert!(
        ws.blob_path(&again.file.hash).is_some(),
        "the file stays in the store"
    );
    let gone = call::<()>(
        &bus,
        "workspace.detach",
        json!({ "paper": paper.id, "file": again.file }),
    )
    .await
    .unwrap_err();
    assert!(format!("{gone:?}").contains("not_found"), "{gone:?}");
}
