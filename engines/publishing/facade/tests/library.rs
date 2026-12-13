//! `publishing.export_library` (plan C10): the library written as a folder that works without the
//! app, read back. The annotations written into an exported PDF come back when it is added to
//! another library; notes and marks are Markdown linking to the PDF's pages; the `.bib` names each
//! PDF; a second export into the same folder writes the same bytes.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines
)] // a scenario test reads top to bottom

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use ep_bus::{Bus, Envelope};
use ep_document::{BlobAccess, Document};
use ep_document_contract::AnnotationSet;
use ep_publishing::Publishing;
use ep_publishing_contract::LibraryExported;
use ep_types::{BlobRef, Hash, MediaType};
use ep_workspace::Workspace;
use serde_json::{Value, json};

static PDF: OnceLock<Arc<dyn ep_document::Backend>> = OnceLock::new();

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

struct Blobs(Arc<Workspace>);
impl BlobAccess for Blobs {
    fn path_of(&self, hash: &Hash) -> Option<PathBuf> {
        self.0.blob_path(hash)
    }
    fn put(&self, bytes: &[u8], media_type: MediaType) -> std::io::Result<BlobRef> {
        self.0.store_blob(bytes, media_type)
    }
    fn project(&self) -> Option<(String, PathBuf)> {
        self.0
            .project_folder()
            .map(|(id, dir)| (id.to_string(), dir))
    }
}

/// A library on a bus with the Workspace, Document and Publishing engines.
async fn library(dir: &Path) -> Arc<Bus> {
    let bus = Arc::new(Bus::default());
    let ws = Workspace::new(Arc::new(ep_os::RootDirs(dir.join("data"))));
    ws.register(&bus).unwrap();
    Document::new(
        Arc::new(Blobs(ws.clone())),
        Some(PDF.get().unwrap().clone()),
        Some(&dir.join("cache")),
    )
    .unwrap()
    .register(&bus)
    .unwrap();
    let publishing = Publishing::new();
    let w = ws.clone();
    publishing.use_files(Arc::new(move |h: &Hash| w.blob_path(h)));
    publishing.register(&bus).unwrap();
    ok(&bus, "workspace.open_default_library", Value::Null).await;
    bus
}

async fn ok(bus: &Bus, c: &str, i: Value) -> Value {
    bus.call(Envelope::new(c, i))
        .await
        .unwrap_or_else(|e| panic!("{c}: {e:?}"))
}

fn read(dir: &Path, rel: &str) -> String {
    std::fs::read_to_string(dir.join(rel)).unwrap()
}

#[tokio::test]
async fn the_library_as_files_comes_back_whole() {
    let natives = root().join(".natives/pdfium/bin");
    let manual = root().join("fixtures/documents/product-manual.pdf");
    let report = root().join("fixtures/documents/report-business.pdf");
    if !natives.exists() || !manual.exists() || !report.exists() {
        eprintln!("skipped: PDFium or a fixture is missing");
        return;
    }
    PDF.get_or_init(|| ep_document::start_pdfium(&natives).unwrap());
    let tmp = tempfile::tempdir().unwrap();
    let bus = library(&tmp.path().join("one")).await;
    let a = ok(&bus, "workspace.add_file", json!({ "path": manual })).await["paper"].clone();
    ok(&bus, "workspace.add_file", json!({ "path": report })).await;

    // A highlight with a comment, and notes with a place link, on the first paper.
    let r = json!({ "page": 2, "x0": 100.0, "y0": 120.0, "x1": 220.0, "y1": 134.0 });
    let highlight = json!({
        "id": "ep-1", "page": 2, "kind": "highlight", "rect": r,
        "quads": [{ "page": 2, "p": [{ "x": 100.0, "y": 120.0 }, { "x": 220.0, "y": 120.0 }, { "x": 220.0, "y": 134.0 }, { "x": 100.0, "y": 134.0 }] }],
        "color": "#ffd400", "opacity": 1.0, "width": 1.0,
        "body": "Clean these every week", "text": "the burrs",
        "created_ms": 0, "modified_ms": 0
    });
    ok(
        &bus,
        "document.annotations_apply",
        json!({ "paper": a["id"], "ops": [{ "op": "add", "annotation": highlight }] }),
    )
    .await;
    let notes = "# Grinder\n\nCleaning is on [p. 2](loc:2/120/ep-1).\n";
    ok(
        &bus,
        "workspace.save_notes",
        json!({ "paper": a["id"], "text": notes }),
    )
    .await;

    let out = tmp.path().join("export");
    let done: LibraryExported = serde_json::from_value(
        ok(
            &bus,
            "publishing.export_library",
            json!({ "folder": out.to_string_lossy() }),
        )
        .await,
    )
    .unwrap();
    assert_eq!(
        (done.papers, done.annotated, done.notes),
        (2, 1, 1),
        "{done:?}"
    );
    let pdfs: Vec<&String> = done
        .files
        .iter()
        .filter(|f| f.starts_with("papers/"))
        .collect();
    assert_eq!(pdfs.len(), 2, "{:?}", done.files);
    for f in &done.files {
        assert!(
            f.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "/._".contains(c))
                || f == "README.md",
            "not a plain name: {f}"
        );
    }
    let notes_file = done.files.iter().find(|f| f.starts_with("notes/")).unwrap();
    let key = notes_file
        .trim_start_matches("notes/")
        .trim_end_matches(".md");
    assert_eq!(
        read(&out, notes_file),
        format!("# Grinder\n\nCleaning is on [p. 2](../papers/{key}.pdf#page=2).\n")
    );
    let marks = read(&out, &format!("highlights/{key}.md"));
    assert!(
        marks.contains("*highlight*: “the burrs” — Clean these every week"),
        "{marks}"
    );
    let bib = read(&out, "library.bib");
    for f in &pdfs {
        assert!(bib.contains(&format!("file = {{{f}}}")), "{bib}");
    }

    // The notes to write with (PUB.1): highlights and notes cite their pages, under the paper's key.
    let md = ok(
        &bus,
        "publishing.export_notes",
        json!({ "paper": a["id"], "format": "markdown" }),
    )
    .await;
    let text = md["text"].as_str().unwrap();
    assert!(
        text.contains(&format!(
            "“the burrs” — Clean these every week [@{key}, p. 2]"
        )),
        "{text}"
    );
    assert!(
        text.contains(&format!("Cleaning is on [@{key}, p. 2].")),
        "{text}"
    );
    assert!(md["bib"].as_str().unwrap().contains(&format!("{{{key},")));
    let typ = ok(
        &bus,
        "publishing.export_notes",
        json!({ "paper": a["id"], "format": "typst" }),
    )
    .await;
    assert!(
        typ["text"]
            .as_str()
            .unwrap()
            .ends_with(&format!("#bibliography(\"{key}.bib\")\n"))
    );

    // The PDF with its annotation, added to another library: the highlight comes back.
    let other = library(&tmp.path().join("two")).await;
    let b = ok(
        &other,
        "workspace.add_file",
        json!({ "path": out.join(format!("papers/{key}.pdf")) }),
    )
    .await["paper"]
        .clone();
    let set: AnnotationSet = serde_json::from_value(
        ok(
            &other,
            "document.annotations",
            json!({ "paper": b["id"], "file": b["file"] }),
        )
        .await,
    )
    .unwrap();
    let back = set
        .annotations
        .iter()
        .find(|x| x.body == "Clean these every week")
        .unwrap_or_else(|| panic!("{:?}", set.annotations));
    assert_eq!((back.page, back.pristine), (2, true));

    // The annotation was saved into the paper's own PDF, as Save into PDF does.
    let now = ok(&bus, "workspace.get_paper", json!({ "id": a["id"] })).await;
    assert_ne!(now["file"]["hash"], a["file"]["hash"]);

    // Again into the same folder: the same bytes, so a Git diff is empty (and the PDF still holds
    // the annotation).
    let before: Vec<Vec<u8>> = done
        .files
        .iter()
        .map(|f| std::fs::read(out.join(f)).unwrap())
        .collect();
    ok(
        &bus,
        "publishing.export_library",
        json!({ "folder": out.to_string_lossy() }),
    )
    .await;
    for (f, was) in done.files.iter().zip(before) {
        assert!(std::fs::read(out.join(f)).unwrap() == was, "{f} changed");
    }
}
