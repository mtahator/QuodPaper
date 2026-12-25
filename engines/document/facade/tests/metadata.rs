//! `document.metadata` on the fixture papers (P1.M1.WSP.3 snapshot).
//!
//! The committed fixture always runs; the downloaded ones (`cargo xtask fetch-fixtures`) run
//! when present. `EP_PRINT_METADATA=1` prints what was read; `EP_UPDATE_SNAPSHOT=1` rewrites
//! the snapshot after a reviewed change.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)] // tests and their helpers stop loudly

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ep_bus::{Bus, Envelope};
use ep_document::{BlobAccess, Document};
use ep_document_contract::PdfMetadata;
use ep_testkit::root;
use ep_types::{BlobRef, Hash, MediaType};
use serde_json::json;

struct ByName(PathBuf);
impl BlobAccess for ByName {
    fn path_of(&self, _hash: &Hash) -> Option<PathBuf> {
        self.0.exists().then(|| self.0.clone())
    }
}

async fn read(path: &Path) -> PdfMetadata {
    read_with(path, None).await
}

async fn read_with(path: &Path, pdf: Option<Arc<dyn ep_document::Backend>>) -> PdfMetadata {
    let bus = Arc::new(Bus::default());
    Document::new(Arc::new(ByName(path.to_path_buf())), pdf, None)
        .expect("engine")
        .register(&bus)
        .expect("register");
    let file = BlobRef {
        hash: Hash::of(b"any"),
        size: 0,
        media_type: MediaType::pdf(),
    };
    let v = bus
        .call(Envelope::new("document.metadata", json!({ "file": file })))
        .await
        .expect("metadata");
    serde_json::from_value(v).expect("contract")
}

/// A page with `heading` in large letters over a line of text, and `title` in the title field.
fn one_page(title: &str, author: &str, heading: &str) -> Vec<u8> {
    let text = format!(
        "BT /F1 20 Tf 72 700 Td ({heading}) Tj ET BT /F1 10 Tf 72 640 Td (Every plant was watered once a day for six weeks in the same room.) Tj ET BT /F1 10 Tf 72 620 Td (The leaves were counted on each Monday by two persons.) Tj ET"
    );
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
        format!("<< /Length {} >>\nstream\n{text}\nendstream", text.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        format!("<< /Title ({title}) /Author ({author}) >>"),
    ];
    let mut out = String::from("%PDF-1.4\n");
    let mut places = vec![];
    for (n, o) in objects.iter().enumerate() {
        places.push(format!("{:010} 00000 n \n", out.len()));
        out = format!("{out}{} 0 obj\n{o}\nendobj\n", n + 1);
    }
    let at = out.len();
    let places = places.concat();
    format!("{out}xref\n0 7\n0000000000 65535 f \n{places}trailer\n<< /Size 7 /Root 1 0 R /Info 6 0 R >>\nstartxref\n{at}\n%%EOF\n").into_bytes()
}

/// Some programs write the name of the person into the title field.
#[tokio::test]
async fn a_name_is_not_a_title() {
    let Some(natives) = ep_testkit::pdfium() else {
        return;
    };
    let pdf = ep_document::start_pdfium(&natives).expect("pdfium");
    let dir = tempfile::tempdir().unwrap();
    let title = async |field: &str, author: &str, heading: &str| {
        // A file of its own for each: the reader keeps an open file by its path.
        let f = tempfile::NamedTempFile::new_in(dir.path())
            .unwrap()
            .into_temp_path();
        std::fs::write(&f, one_page(field, author, heading)).unwrap();
        read_with(&f, Some(pdf.clone())).await.title.unwrap()
    };
    let page = "How plants grow in the shade";
    assert_eq!(title("Jane Q. Example", "", page).await, page);
    assert_eq!(title("jane example", "Jane Example", page).await, page);
    // The page says nothing else, or the field is a title: it stays.
    assert_eq!(
        title("Deep Learning", "", "Deep Learning").await,
        "Deep Learning"
    );
    // A title of capitalised words that the page prints is a title, whatever is printed larger.
    let journal = "Letters on Plants and Light";
    let heading = format!("{journal}) Tj ET BT /F1 12 Tf 72 670 Td (Graph Attention Networks");
    let right = "Graph Attention Networks";
    assert_eq!(title(right, "Jane Example", &heading).await, right);
    // The name of an author is none, also where the page's title reads like a name.
    assert_eq!(title("Jane Example", "Jane Example", right).await, right);
    let good = "Growth of plants without light";
    assert_eq!(title(good, "Jane Example", page).await, good);
}

#[tokio::test]
async fn committed_fixture() {
    let m = read(&root().join("fixtures/papers/fawiki-artificial-neural-network.pdf")).await;
    assert!(m.pages > 0);
    assert!(!m.encrypted);
}

#[tokio::test]
async fn downloaded_fixtures_snapshot() {
    let dir = root().join(".fixtures/papers");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "pdf"))
        .collect();
    files.sort();
    let mut snapshot = serde_json::Map::new();
    for f in &files {
        let m = read(f).await;
        assert!(m.pages > 0, "{}", f.display());
        snapshot.insert(
            f.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            serde_json::to_value(&m).expect("json"),
        );
    }
    if std::env::var_os("EP_PRINT_METADATA").is_some() {
        eprintln!("{}", serde_json::to_string_pretty(&snapshot).expect("json"));
    }
    let expected_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/metadata-snapshot.json");
    if std::env::var_os("EP_UPDATE_SNAPSHOT").is_some() {
        std::fs::write(
            &expected_path,
            serde_json::to_string_pretty(&snapshot).expect("json")
                + "
",
        )
        .expect("write snapshot");
        return;
    }
    if let Ok(text) = std::fs::read_to_string(&expected_path) {
        let expected: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(&text).expect("snapshot json");
        for (name, value) in &snapshot {
            if let Some(want) = expected.get(name) {
                assert_eq!(
                    value, want,
                    "metadata of {name} changed; review and update the snapshot"
                );
            }
        }
    }
}
