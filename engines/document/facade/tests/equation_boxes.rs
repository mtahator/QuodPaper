//! Where the finder says the equations of a folder of PDFs are, for `spikes/s9-equation-boxes`.
//!
//! Ignored: a tool, run by `spikes/s9-equation-boxes/score.py`. `EP_BOXES_IN` is the folder,
//! `EP_BOXES_OUT` the JSON to write; `EP_MODELS_DIR` turns the page model on.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use ep_bus::{Bus, Envelope};
use ep_document::{BlobAccess, Document};
use ep_types::{BlobRef, Hash, MediaType};
use serde_json::{Map, Value, json};

struct OneFile(PathBuf);
impl BlobAccess for OneFile {
    fn path_of(&self, _hash: &Hash) -> Option<PathBuf> {
        Some(self.0.clone())
    }
    fn put(&self, _bytes: &[u8], _media_type: MediaType) -> std::io::Result<BlobRef> {
        Err(std::io::Error::other("nothing is kept here"))
    }
}

async fn call(bus: &Bus, name: &str, input: Value) -> Value {
    bus.call(Envelope::new(name, input))
        .await
        .unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a tool for spikes/s9-equation-boxes"]
async fn equation_boxes() {
    let dir = ep_testkit::pdfium().expect("PDFium not fetched (cargo xtask fetch-natives pdfium)");
    let pdfium = ep_document::start_pdfium(&dir).expect("pdfium");
    let folder = PathBuf::from(std::env::var_os("EP_BOXES_IN").expect("EP_BOXES_IN"));
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "pdf"))
        .filter(|p| !p.to_string_lossy().ends_with("-colour.pdf"))
        .collect();
    files.sort();
    let mut all = Map::new();
    for path in files {
        let cache = tempfile::tempdir().unwrap();
        let doc = Document::new(
            Arc::new(OneFile(path.clone())),
            Some(pdfium.clone()),
            Some(cache.path()),
        )
        .unwrap();
        if let Some(models) = std::env::var_os("EP_MODELS_DIR") {
            doc.load_page_models(&[PathBuf::from(models)])
                .expect("models load");
        }
        let bus = Arc::new(Bus::default());
        doc.register(&bus).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let file = BlobRef {
            hash: Hash::of(&bytes),
            size: bytes.len() as u64,
            media_type: MediaType::pdf(),
        };
        let info = call(&bus, "document.info", json!({ "file": file })).await;
        let count = info["pages"].as_u64().expect("pages");
        let mut pages = Vec::new();
        let start = Instant::now();
        for page in 1..=count {
            pages.push(
                call(
                    &bus,
                    "document.objects",
                    json!({ "file": file, "page": page }),
                )
                .await,
            );
        }
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        eprintln!("{name}: {count} pages, {:?}", start.elapsed());
        all.insert(
            name,
            json!({ "seconds": start.elapsed().as_secs_f32(), "pages": pages }),
        );
    }
    let out = std::env::var_os("EP_BOXES_OUT").expect("EP_BOXES_OUT");
    std::fs::write(out, serde_json::to_vec(&Value::Object(all)).unwrap()).unwrap();
}
