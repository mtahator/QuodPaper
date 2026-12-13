//! The language model reviews the links of the golden papers (plan 2026-12-12 A6 acceptance).
//! Each paper's results are kept in `EP_INTEL_CACHE/<paper>`, where the document engine's
//! scorer then reads them: `cargo xtask intel-score --review` runs both and compares the scores
//! with and without the review. Needs the layout model (`EP_MODELS_DIR`) and a language model
//! (`EP_LLM_DIR`); the time of each paper is written to `target/intel-review.json`.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::print_stderr,
    clippy::too_many_lines
)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use ep_bus::{Bus, Envelope};
use ep_document::{BlobAccess, Document};
use ep_inference::Inference;
use ep_types::{BlobRef, Hash, MediaType};
use ep_understanding::Understanding;
use parking_lot::Mutex;
use serde_json::{Value, json};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

#[derive(Default)]
struct Files(Mutex<HashMap<Hash, PathBuf>>);

impl BlobAccess for Files {
    fn path_of(&self, hash: &Hash) -> Option<PathBuf> {
        self.0.lock().get(hash).cloned()
    }
    fn put(&self, _bytes: &[u8], _media_type: MediaType) -> std::io::Result<BlobRef> {
        Err(std::io::Error::other("read-only in this test"))
    }
}

struct Spawner;
struct Child(std::process::Child);

impl Drop for Child {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

impl ep_os::ChildProcess for Child {
    fn id(&self) -> u32 {
        self.0.id()
    }
    fn try_wait(&mut self) -> ep_os::Result<Option<i32>> {
        Ok(self.0.try_wait()?.map(|s| s.code().unwrap_or(-1)))
    }
    fn kill(&mut self) -> ep_os::Result<()> {
        Ok(self.0.kill()?)
    }
}

impl ep_os::ProcessSpawner for Spawner {
    fn spawn(&self, spec: &ep_os::ProcessSpec) -> ep_os::Result<Box<dyn ep_os::ChildProcess>> {
        let child = std::process::Command::new(&spec.program)
            .args(&spec.args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        Ok(Box::new(Child(child)))
    }
}

async fn call(bus: &Bus, name: &str, input: Value) -> Value {
    bus.call(Envelope::new(name, input))
        .await
        .unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

#[tokio::test]
#[ignore = "slow: the language model reviews the golden papers; cargo xtask intel-score --review"]
async fn review_score() {
    let dir = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let (Some(models), Some(llm), Some(kept)) = (
        dir("EP_MODELS_DIR"),
        dir("EP_LLM_DIR"),
        dir("EP_INTEL_CACHE"),
    ) else {
        eprintln!("skipped: EP_MODELS_DIR, EP_LLM_DIR or EP_INTEL_CACHE is not set");
        return;
    };
    let pdfium = ep_document::start_pdfium(&root().join(".natives/pdfium/bin")).expect("pdfium");
    let only = std::env::var("EP_INTEL_PAPER").ok();
    let mut goldens: Vec<PathBuf> = std::fs::read_dir(root().join("fixtures/golden/intel"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    goldens.sort();
    let mut times = Vec::new();
    for g in goldens {
        let golden: toml::Value = toml::from_str(&std::fs::read_to_string(&g).unwrap()).unwrap();
        let paper = golden["paper"].as_str().unwrap().to_string();
        if only.as_deref().is_some_and(|o| !paper.contains(o)) {
            continue;
        }
        let path = root().join(".fixtures/papers").join(&paper);
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("skipped {paper}: not fetched");
            continue;
        };
        let cache = kept.join(paper.trim_end_matches(".pdf"));
        std::fs::create_dir_all(&cache).unwrap();
        let files = Arc::new(Files::default());
        let file = BlobRef {
            hash: Hash::of(&bytes),
            size: bytes.len() as u64,
            media_type: MediaType::pdf(),
        };
        files.0.lock().insert(file.hash, path);
        let bus = Arc::new(Bus::default());
        let document = Document::new(files, Some(pdfium.clone()), Some(&cache)).unwrap();
        document
            .load_page_models(std::slice::from_ref(&models))
            .unwrap();
        document.register(&bus).unwrap();
        Inference::new(
            vec![llm.clone()],
            vec![root().join(".natives")],
            Arc::new(Spawner),
            None,
            None,
        )
        .register(&bus)
        .unwrap();
        Understanding::new().register(&bus).unwrap();

        let t0 = Instant::now();
        let info = call(&bus, "document.prepare", json!({ "file": file })).await;
        let prepare_ms = t0.elapsed().as_millis();
        // A fresh review: what an earlier run kept is removed first.
        call(
            &bus,
            "document.clear_link_override",
            json!({ "file": file }),
        )
        .await;
        call(
            &bus,
            "document.set_reference_fixes",
            json!({ "file": file, "fixes": [] }),
        )
        .await;
        let t1 = Instant::now();
        let r = call(
            &bus,
            "understanding.review_links",
            json!({ "file": file, "background": false }),
        )
        .await;
        let review_ms = t1.elapsed().as_millis();
        let pages = call(&bus, "document.info", json!({ "file": file })).await["pages"].clone();
        eprintln!(
            "{paper}: {pages} pages, prepared in {prepare_ms} ms, reviewed in {review_ms} ms: {r}"
        );
        let _ = info;
        if std::env::var_os("EP_INTEL_DEBUG").is_some() {
            let kept = call(&bus, "document.link_overrides", json!({ "file": file })).await;
            let refs = call(&bus, "document.references", json!({ "file": file })).await;
            let entry = |v: &Value| -> String {
                v["entries"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|e| refs.as_array()?.iter().find(|r| r["index"] == *e))
                    .map(|r| {
                        r["text"]
                            .as_str()
                            .unwrap_or("")
                            .chars()
                            .take(70)
                            .collect::<String>()
                    })
                    .collect::<Vec<_>>()
                    .join(" | ")
            };
            for o in kept.as_array().into_iter().flatten() {
                eprintln!(
                    "  {} p{} {:?} [{}] -> [{}] ({})",
                    o["kind"],
                    o["page"],
                    o["text"].as_str().unwrap_or(""),
                    entry(&o["before"]),
                    entry(&o["after"]),
                    o["why"].as_str().unwrap_or("")
                );
            }
        }
        times.push(json!({ "paper": paper, "pages": pages, "prepare_ms": prepare_ms, "review_ms": review_ms, "review": r }));
    }
    let out = root().join("target/intel-review.json");
    std::fs::write(&out, serde_json::to_string_pretty(&times).unwrap()).unwrap();
}
