//! What the engine reads stays the same however often it is asked, on PDFs written here
//! (needs `PDFium`; no fixtures and no models: the OCR engine is a stand-in).
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)] // tests and their helpers stop loudly

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ep_bus::cache::{ResultCache, cache_key};
use ep_bus::{Bus, CommandError, Envelope};
use ep_document::{BlobAccess, Document};
use ep_document_core::intel::ocr::{OcrEngine, OcrLine, OcrWord};
use ep_document_core::pdf::{
    BackendError, Bitmap, PageGeom, PdfBackend, RawBookmark, RawChar, RawLink,
};
use ep_types::{BlobRef, Hash, MediaType};
use serde_json::{Value, json};

/// One file, with or without an open project.
struct OneFile {
    file: PathBuf,
    project: Option<PathBuf>,
}

impl BlobAccess for OneFile {
    fn path_of(&self, _hash: &Hash) -> Option<PathBuf> {
        Some(self.file.clone())
    }
    fn project(&self) -> Option<(String, PathBuf)> {
        self.project.clone().map(|p| ("p".to_string(), p))
    }
}

/// A line of a page: `(x, y from the top, font size, text)`.
type Line<'a> = (f32, f32, f32, &'a str);

/// A PDF of letter pages with the given lines in Helvetica; a page without lines is a "scan".
fn pdf(path: &Path, pages: &[Vec<Line>]) -> BlobRef {
    use lopdf::content::{Content, Operation};
    use lopdf::{Object, Stream, dictionary};
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let font = doc.add_object(
        dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" },
    );
    let mut kids: Vec<Object> = Vec::new();
    for lines in pages {
        let mut ops = Vec::new();
        for (x, y, size, text) in lines {
            ops.push(Operation::new("BT", vec![]));
            ops.push(Operation::new("Tf", vec!["F1".into(), Object::Real(*size)]));
            ops.push(Operation::new(
                "Td",
                vec![Object::Real(*x), Object::Real(792.0 - y)],
            ));
            ops.push(Operation::new("Tj", vec![Object::string_literal(*text)]));
            ops.push(Operation::new("ET", vec![]));
        }
        let content = Content { operations: ops }.encode().unwrap();
        let contents = doc.add_object(Stream::new(dictionary! {}, content));
        let leaf = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Contents" => contents,
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
        });
        kids.push(leaf.into());
    }
    let count = i64::try_from(kids.len()).unwrap();
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    doc.save(path).unwrap();
    let bytes = std::fs::read(path).unwrap();
    BlobRef {
        hash: Hash::of(&bytes),
        size: bytes.len() as u64,
        media_type: MediaType::pdf(),
    }
}

/// `PDFium`, started once for all tests.
fn backend() -> Option<Arc<dyn PdfBackend>> {
    static P: std::sync::OnceLock<Option<Arc<dyn PdfBackend>>> = std::sync::OnceLock::new();
    P.get_or_init(|| {
        ep_testkit::pdfium().map(|dir| ep_document::start_pdfium(&dir).expect("pdfium"))
    })
    .clone()
}

fn engine(file: &Path, cache: &Path, project: Option<&Path>) -> Option<(Arc<Document>, Arc<Bus>)> {
    let backend = backend()?;
    let blobs = Arc::new(OneFile {
        file: file.to_path_buf(),
        project: project.map(Path::to_path_buf),
    });
    let doc = Document::new(blobs, Some(backend), Some(cache)).expect("engine");
    let bus = Arc::new(Bus::default());
    doc.register(&bus).expect("register");
    Some((doc, bus))
}

async fn call(bus: &Bus, name: &str, input: Value) -> Result<Value, CommandError> {
    bus.call(Envelope::new(name, input)).await
}

async fn ok(bus: &Bus, name: &str, input: Value) -> Value {
    call(bus, name, input).await.expect(name)
}

/// An OCR engine that "reads" these lines on every page; while `broken` it panics.
struct FakeOcr {
    lines: Vec<&'static str>,
    broken: AtomicBool,
}

impl FakeOcr {
    fn new(lines: &[&'static str]) -> Arc<Self> {
        Arc::new(Self {
            lines: lines.to_vec(),
            broken: AtomicBool::new(false),
        })
    }
}

impl OcrEngine for FakeOcr {
    fn id(&self) -> &'static str {
        "ppocr"
    }

    #[allow(clippy::cast_precision_loss)]
    fn recognize(&self, _page: &Bitmap) -> Result<Vec<OcrLine>, String> {
        assert!(!self.broken.load(Ordering::SeqCst), "the OCR engine broke");
        Ok(self
            .lines
            .iter()
            .enumerate()
            .map(|(row, text)| {
                let y = 0.1 + 0.03 * row as f32;
                let mut x = 0.1;
                let words = text
                    .split(' ')
                    .map(|w| {
                        let x1 = x + 0.011 * w.len() as f32;
                        let rect = [x, y, x1, y + 0.015];
                        x = x1 + 0.011;
                        OcrWord {
                            text: w.to_string(),
                            rect,
                        }
                    })
                    .collect();
                OcrLine { words }
            })
            .collect())
    }
}

fn paper_with_references() -> Vec<Vec<Line<'static>>> {
    vec![
        vec![
            (72.0, 80.0, 12.0, "1 Introduction"),
            (
                72.0,
                100.0,
                10.0,
                "We study the gradient of a loss that is long enough to count.",
            ),
            (
                72.0,
                114.0,
                10.0,
                "Nothing else in this paragraph matters for the search at all.",
            ),
        ],
        vec![
            (72.0, 80.0, 12.0, "References"),
            (
                72.0,
                100.0,
                10.0,
                "[1] A. Smith, Gradient methods for long reference lines, 2020.",
            ),
            (
                72.0,
                114.0,
                10.0,
                "[2] B. Jones, Another gradient paper with a long title, 2021.",
            ),
        ],
    ]
}

#[tokio::test]
async fn search_leaves_the_reference_list_out_when_asked() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.pdf");
    let file = pdf(&path, &paper_with_references());
    let Some((_doc, bus)) = engine(&path, &tmp.path().join("cache"), None) else {
        return;
    };
    let search = |scope: Value| json!({ "papers": [file.hash.to_string()], "terms": [{ "text": "gradient" }], "scope": scope });
    // The first search (no index yet) and the second (index kept) answer alike.
    for _ in 0..2 {
        let out = ok(
            &bus,
            "document.search",
            search(json!({ "exclude_sections": ["References", "Bibliography"] })),
        )
        .await;
        assert_eq!(out["counts"][0]["total"], 1, "{out}");
        assert_eq!(out["hits"][0]["page"], 1);
        assert_eq!(out["hits"][0]["section"], "1 Introduction");
    }
    let only = ok(
        &bus,
        "document.search",
        search(json!({ "include_sections": ["references"] })),
    )
    .await;
    assert_eq!(only["counts"][0]["total"], 2, "{only}");
}

#[tokio::test]
async fn a_scanned_page_stays_scanned_on_the_second_reading() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("scan.pdf");
    let file = pdf(&path, &[vec![]]);
    let cache = tmp.path().join("cache");
    let Some((doc, bus)) = engine(&path, &cache, None) else {
        return;
    };
    doc.set_ocr(FakeOcr::new(&[
        "Words that only the picture of this page holds",
    ]));
    let first = ok(&bus, "document.prepare", json!({ "file": file })).await;
    assert_eq!(first["image_only_pages"], json!([1]));

    // The app starts again: the page's text is asked for, then preparation.
    let (doc, bus) = engine(&path, &cache, None).unwrap();
    doc.set_ocr(FakeOcr::new(&[]));
    let text = ok(&bus, "document.text", json!({ "file": file, "page": 1 })).await;
    assert!(text["text"].as_str().unwrap().contains("picture"));
    let second = ok(&bus, "document.prepare", json!({ "file": file })).await;
    assert_eq!(second["image_only_pages"], json!([1]), "{second}");
}

#[tokio::test]
async fn objects_are_found_again_once_a_page_was_recognised() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("scan.pdf");
    let file = pdf(&path, &[vec![]]);
    let Some((doc, bus)) = engine(&path, &tmp.path().join("cache"), None) else {
        return;
    };
    let ask = json!({ "file": file, "page": 1 });
    let before = ok(&bus, "document.objects", ask.clone()).await;
    assert_eq!(before["objects"], json!([]));
    doc.set_ocr(FakeOcr::new(&[
        "Table 1: Values that only the picture holds",
    ]));
    ok(&bus, "document.prepare", json!({ "file": file })).await;
    let after = ok(&bus, "document.objects", ask).await;
    assert!(
        after["objects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["number"] == "1"),
        "{after}"
    );
}

#[tokio::test]
async fn a_preparation_that_broke_can_run_again() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("scan.pdf");
    let file = pdf(&path, &[vec![]]);
    let Some((doc, bus)) = engine(&path, &tmp.path().join("cache"), None) else {
        return;
    };
    let ocr = FakeOcr::new(&["Words that only the picture of this page holds"]);
    ocr.broken.store(true, Ordering::SeqCst);
    doc.set_ocr(ocr.clone());
    call(&bus, "document.prepare", json!({ "file": file }))
        .await
        .unwrap_err();
    ocr.broken.store(false, Ordering::SeqCst);
    let out = ok(&bus, "document.prepare", json!({ "file": file })).await;
    let stage = out["stages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["stage"] == "ocr")
        .unwrap();
    assert_eq!(stage["status"], "done", "{out}");
}

fn correction(id: &str) -> Value {
    json!({
        "id": id, "kind": "unsure", "citation": true, "page": 1, "text": "[1]",
        "rect": { "page": 1, "x0": 1.0, "y0": 1.0, "x1": 2.0, "y1": 2.0 },
        "before": null, "after": null, "model": "m", "why": "w", "made_ms": 1
    })
}

fn ids(v: &Value) -> Vec<String> {
    let mut out: Vec<String> = v
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_str().unwrap().to_string())
        .collect();
    out.sort();
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn corrections_made_together_are_all_kept_and_outlive_the_cache() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.pdf");
    let file = pdf(&path, &paper_with_references());
    let project = tmp.path().join("project");
    std::fs::create_dir(&project).unwrap();
    let cache = tmp.path().join("cache");
    let Some((_doc, bus)) = engine(&path, &cache, Some(&project)) else {
        return;
    };
    let mut want = Vec::new();
    let mut running = tokio::task::JoinSet::new();
    for n in 0..40 {
        let id = format!("c{n:02}");
        want.push(id.clone());
        let (bus, file) = (bus.clone(), file.clone());
        running.spawn(async move {
            ok(
                &bus,
                "document.set_link_overrides",
                json!({ "file": file, "overrides": [correction(&id)] }),
            )
            .await;
        });
    }
    while let Some(r) = running.join_next().await {
        r.unwrap();
    }
    let fix = json!({ "index": 0, "authors": ["A"], "year": "2020", "title": null, "model": "m", "made_ms": 1 });
    ok(
        &bus,
        "document.set_reference_fixes",
        json!({ "file": file, "fixes": [fix] }),
    )
    .await;

    // The cache is cleared (it is disposable).
    std::fs::remove_dir_all(&cache).unwrap();
    let (_doc, bus) = engine(&path, &cache, Some(&project)).unwrap();
    let kept = ok(&bus, "document.link_overrides", json!({ "file": file })).await;
    assert_eq!(ids(&kept), want);
    let fixes = ok(&bus, "document.reference_fixes", json!({ "file": file })).await;
    assert_eq!(fixes.as_array().unwrap().len(), 1, "{fixes}");
}

#[tokio::test]
async fn corrections_found_in_the_cache_are_taken_over_once() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.pdf");
    let file = pdf(&path, &paper_with_references());
    let project = tmp.path().join("project");
    std::fs::create_dir(&project).unwrap();
    let cache = tmp.path().join("cache");
    let Some((_doc, bus)) = engine(&path, &cache, Some(&project)) else {
        return;
    };
    // As versions before kept them.
    let old = ResultCache::open(cache.join("index")).unwrap();
    let key = cache_key(
        "document.link_overrides",
        "1",
        &json!({ "file": file.hash }),
    );
    old.put(&key, &json!([correction("old")])).unwrap();

    let ask = json!({ "file": file });
    assert_eq!(
        ids(&ok(&bus, "document.link_overrides", ask.clone()).await),
        ["old"]
    );
    let cleared = ok(&bus, "document.clear_link_override", ask.clone()).await;
    assert_eq!(cleared, json!([]));
    // Once: what was cleared does not come back from the cache.
    assert_eq!(
        ok(&bus, "document.link_overrides", ask.clone()).await,
        json!([])
    );

    // Outside a project the old values are still read, and nothing can be written.
    let (_doc, bus) = engine(&path, &cache, None).unwrap();
    assert_eq!(
        ids(&ok(&bus, "document.link_overrides", ask).await),
        ["old"]
    );
    let e = call(
        &bus,
        "document.set_link_overrides",
        json!({ "file": file, "overrides": [correction("new")] }),
    )
    .await
    .unwrap_err();
    assert!(
        matches!(&e, CommandError::Failed { kind, .. } if kind == "no_project_open"),
        "{e:?}"
    );
}

#[tokio::test]
async fn mentions_meet_roman_and_hyphenated_numbers_and_skip_running_heads() {
    const HEAD: Line = (72.0, 40.0, 8.0, "Notes on Figure 4-2 and more");
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("m.pdf");
    let file = pdf(
        &path,
        &[
            vec![
                HEAD,
                (
                    72.0,
                    120.0,
                    10.0,
                    "The values are in Table IV and drawn in Fig. 4-2 for all cases.",
                ),
            ],
            vec![
                HEAD,
                (
                    72.0,
                    300.0,
                    10.0,
                    "Table IV: Values of every case that was measured.",
                ),
                (
                    72.0,
                    600.0,
                    10.0,
                    "Fig. 4-2: The same values drawn as curves.",
                ),
            ],
            vec![
                HEAD,
                (
                    72.0,
                    120.0,
                    10.0,
                    "A last page with a body line of its own.",
                ),
            ],
        ],
    );
    let Some((_doc, bus)) = engine(&path, &tmp.path().join("cache"), None) else {
        return;
    };
    let found = ok(
        &bus,
        "document.mentions",
        json!({ "file": file, "page": 1 }),
    )
    .await;
    let texts: Vec<&str> = found
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["text"].as_str().unwrap())
        .collect();
    assert_eq!(texts, ["Table IV", "Fig. 4-2"], "{found}");
    for (m, number) in found.as_array().unwrap().iter().zip(["IV", "4-2"]) {
        assert_eq!(m["numbers"], json!([number]), "{found}");
        assert_eq!(m["target"]["page"], 2, "{found}");
    }
}

#[tokio::test]
async fn paper_text_gives_every_page_with_furniture_and_headings() {
    const HEAD: Line = (72.0, 40.0, 8.0, "Journal of Written Tests");
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("p.pdf");
    let mut pages = paper_with_references();
    for p in &mut pages {
        p.insert(0, HEAD);
    }
    pages[1][1] = (72.0, 80.0, 12.0, "Literature Cited");
    pages.push(vec![HEAD]);
    pages.push(vec![]);
    let file = pdf(&path, &pages);
    let cache = tmp.path().join("cache");
    let Some((doc, bus)) = engine(&path, &cache, None) else {
        return;
    };
    let ask = json!({ "file": file });
    let first = ok(&bus, "document.paper_text", ask.clone()).await;
    let all = first["pages"].as_array().unwrap();
    assert_eq!(all.len(), 4);
    assert_eq!(all[3]["source"], "unread");
    // Each page is `document.text`'s page, with the same positions (characters).
    let one = ok(&bus, "document.text", json!({ "file": file, "page": 1 })).await;
    for field in ["page", "text", "boxes", "words", "lines"] {
        assert_eq!(all[0][field], one[field], "{field}");
    }
    assert_eq!(all[0]["source"], "pdf");
    let cut = |page: &Value, r: &Value| -> String {
        let (start, end) = (r["start"].as_u64().unwrap(), r["end"].as_u64().unwrap());
        page["text"]
            .as_str()
            .unwrap()
            .chars()
            .skip(usize::try_from(start).unwrap())
            .take(usize::try_from(end - start).unwrap())
            .collect::<String>()
            .trim()
            .to_string()
    };
    assert_eq!(
        cut(&all[0], &all[0]["furniture"][0]),
        "Journal of Written Tests"
    );
    let heads: Vec<(&str, String)> = first["headings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| {
            let page = usize::try_from(h["page"].as_u64().unwrap()).unwrap();
            (h["title"].as_str().unwrap(), cut(&all[page - 1], h))
        })
        .collect();
    assert_eq!(
        heads,
        [
            ("Introduction", "1 Introduction".to_string()),
            (
                "Literature Cited (references)",
                "Literature Cited".to_string()
            ),
        ]
    );
    // The reference list is a section of its own for search too, whatever it is called.
    let found = ok(
        &bus,
        "document.search",
        json!({ "papers": [file.hash.to_string()], "terms": [{ "text": "gradient" }],
                "scope": { "exclude_sections": ["References"] } }),
    )
    .await;
    assert_eq!(found["counts"][0]["total"], 1, "{found}");

    // Without boxes; and the same after a restart, from the cache.
    let small = ok(
        &bus,
        "document.paper_text",
        json!({ "file": file, "text_only": true }),
    )
    .await;
    assert_eq!(small["pages"][0]["boxes"], json!([]));
    assert_eq!(small["pages"][0]["text"], all[0]["text"]);
    let (doc2, bus2) = engine(&path, &cache, None).unwrap();
    assert_eq!(ok(&bus2, "document.paper_text", ask.clone()).await, first);
    drop(doc2);

    // Recognised text is another version of the paper's text.
    doc.set_ocr(FakeOcr::new(&[
        "Words that only the picture of this page holds",
    ]));
    ok(&bus, "document.prepare", ask.clone()).await;
    let after = ok(&bus, "document.paper_text", ask).await;
    assert_eq!(after["pages"][3]["source"], "ocr", "{after}");
    assert_ne!(after["text_version"], first["text_version"]);
}

/// `PDFium`, but the second page is damaged, or the program is slow there.
struct SecondPage(Arc<dyn PdfBackend>, fn() -> BackendError);

impl PdfBackend for SecondPage {
    fn info(&self, file: &Path) -> Result<(Vec<PageGeom>, bool), BackendError> {
        self.0.info(file)
    }
    fn chars(&self, file: &Path, index: u32) -> Result<Vec<RawChar>, BackendError> {
        if index == 1 {
            return Err(self.1());
        }
        self.0.chars(file, index)
    }
    fn render(&self, file: &Path, index: u32, width_px: u32) -> Result<Bitmap, BackendError> {
        self.0.render(file, index, width_px)
    }
    fn outline(&self, file: &Path) -> Result<Vec<RawBookmark>, BackendError> {
        self.0.outline(file)
    }
    fn links(&self, file: &Path, index: u32) -> Result<Vec<RawLink>, BackendError> {
        self.0.links(file, index)
    }
}

#[tokio::test]
async fn one_damaged_page_does_not_lose_the_others() {
    let Some(pdfium) = backend() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("p.pdf");
    let words = |t| vec![(72.0, 80.0, 12.0, t)];
    let file = pdf(
        &path,
        &[
            words("The first page has enough words to be read"),
            words("The second page has enough words too"),
            words("The third page has enough words to be read"),
        ],
    );
    let ask = json!({ "file": file });
    let read = async |why: fn() -> BackendError, cache: &str| {
        let blobs = Arc::new(OneFile {
            file: path.clone(),
            project: None,
        });
        let pages = Arc::new(SecondPage(pdfium.clone(), why));
        let doc = Document::new(blobs, Some(pages), Some(&tmp.path().join(cache))).unwrap();
        let bus = Arc::new(Bus::default());
        doc.register(&bus).unwrap();
        call(&bus, "document.paper_text", ask.clone()).await
    };
    let got = read(|| BackendError::Unreadable("cut off".into()), "a")
        .await
        .unwrap();
    assert_eq!(got["pages"][1]["text"], "");
    assert_eq!(got["pages"][1]["source"], "unread");
    let third = got["pages"][2]["text"].as_str().unwrap();
    assert!(third.contains("third page"), "{third}");
    // What may pass is not taken for a page without text.
    assert!(read(|| BackendError::Timeout, "b").await.is_err());
}
