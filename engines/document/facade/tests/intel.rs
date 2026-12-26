//! Document intelligence on real papers (P1.M4): preparation, objects with the layout model,
//! contents, mentions and citation markers linked to their targets, references, region lookup,
//! tables and equations. Needs `PDFium` and the fixtures; the layout part also needs ONNX Runtime
//! (`cargo xtask fetch-natives onnxruntime`) and the model in `EP_MODELS_DIR` — skipped with a note
//! when missing.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::cast_precision_loss
)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use ep_bus::{Bus, CommandError, Envelope};
use ep_document::{BlobAccess, Document};
use ep_document_contract::{
    CitationMarker, Contents, Mention, MentionKind, ObjectKind, PageCitations, PageObjects,
    Preparation, Reference, RegionHit, StageStatus, Table,
};
use ep_document_core::intel::ocr::{OcrEngine, OcrLine, OcrWord};
use ep_document_core::intel::{LayoutModel, RawDetection};
use ep_document_core::pdf::{BackendError, Bitmap, PageGeom, RawBookmark, RawChar, RawLink};
use ep_testkit::root;
use ep_types::{BlobRef, Hash, MediaType};
use serde_json::{Value, json};

struct OneFile(PathBuf);
impl BlobAccess for OneFile {
    fn path_of(&self, _hash: &Hash) -> Option<PathBuf> {
        Some(self.0.clone())
    }
    fn put(&self, bytes: &[u8], media_type: MediaType) -> std::io::Result<BlobRef> {
        // Tests keep written files next to the source.
        let hash = Hash::of(bytes);
        std::fs::write(self.0.with_extension(format!("{hash}.pdf")), bytes)?;
        Ok(BlobRef {
            hash,
            size: bytes.len() as u64,
            media_type,
        })
    }
}

fn pdfium() -> Option<Arc<dyn ep_document::Backend>> {
    static P: std::sync::OnceLock<Option<Arc<dyn ep_document::Backend>>> =
        std::sync::OnceLock::new();
    P.get_or_init(|| {
        ep_testkit::pdfium().map(|dir| ep_document::start_pdfium(&dir).expect("pdfium"))
    })
    .clone()
}

/// The engine on one fixture paper; with the layout model when `models` is true and it is there.
fn setup(name: &str, models: bool, cache: &Path) -> Option<(Arc<Bus>, BlobRef, bool)> {
    setup_file(root().join(".fixtures/papers").join(name), models, cache)
}

#[allow(clippy::needless_pass_by_value)]
fn setup_file(file: PathBuf, models: bool, cache: &Path) -> Option<(Arc<Bus>, BlobRef, bool)> {
    let name = file.display().to_string();
    let Some(pdf) = pdfium() else {
        eprintln!("skipped: PDFium not fetched");
        return None;
    };
    if !file.exists() {
        eprintln!("skipped: fixture {name} missing");
        return None;
    }
    let doc = Document::new(Arc::new(OneFile(file.clone())), Some(pdf), Some(cache)).unwrap();
    let mut with_model = false;
    if models {
        match std::env::var_os("EP_MODELS_DIR") {
            Some(dir) => {
                let dirs = vec![PathBuf::from(dir)];
                doc.load_page_models(&dirs).expect("models load");
                with_model = ep_document::ModelSpec::present(&Document::model_specs()[0], &dirs);
            }
            None => eprintln!("note: EP_MODELS_DIR not set; layout model parts skipped"),
        }
    }
    let bus = Arc::new(Bus::default());
    doc.register(&bus).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    Some((
        bus,
        BlobRef {
            hash: Hash::of(&bytes),
            size: bytes.len() as u64,
            media_type: MediaType::pdf(),
        },
        with_model,
    ))
}

async fn call<T: serde::de::DeserializeOwned>(
    bus: &Bus,
    name: &str,
    input: Value,
) -> Result<T, CommandError> {
    let v = bus.call(Envelope::new(name, input)).await?;
    Ok(serde_json::from_value(v).expect("output shape"))
}

#[tokio::test]
async fn text_rules_on_a_real_paper() {
    let tmp = tempfile::tempdir().unwrap();
    let Some((bus, file, _)) = setup("arxiv-2111.12066v2.pdf", false, tmp.path()) else {
        return;
    };
    let refs: Vec<Reference> = call(&bus, "document.references", json!({ "file": file }))
        .await
        .unwrap();
    eprintln!("references: {}", refs.len());
    for r in refs.iter().take(3) {
        eprintln!(
            "  [{:?}] {:?} | {:?} | {:?}",
            r.label, r.authors, r.year, r.title
        );
    }
    assert!(refs.len() >= 20, "{} references", refs.len());
    let with_year = refs.iter().filter(|r| r.year.is_some()).count();
    assert!(
        with_year * 10 >= refs.len() * 8,
        "years found in {with_year}/{}",
        refs.len()
    );

    let contents: Contents = call(&bus, "document.contents", json!({ "file": file }))
        .await
        .unwrap();
    let titles: Vec<&str> = contents.sections.iter().map(|s| s.title.as_str()).collect();
    eprintln!("sections: {titles:?}");
    assert!(
        titles.iter().any(|t| t.contains("Introduction")),
        "{titles:?}"
    );
    eprintln!(
        "figures {} tables {} equations {}",
        contents.figures.len(),
        contents.tables.len(),
        contents.equations.len()
    );

    let mut markers = 0;
    let mut linked = 0;
    let mut mentions_total = 0;
    let mut mentions_linked = 0;
    for page in 1..=6 {
        let m: Vec<CitationMarker> = call(
            &bus,
            "document.citation_markers",
            json!({ "file": file, "page": page }),
        )
        .await
        .unwrap();
        markers += m.len();
        linked += m.iter().filter(|x| !x.entries.is_empty()).count();
        let ms: Vec<Mention> = call(
            &bus,
            "document.mentions",
            json!({ "file": file, "page": page }),
        )
        .await
        .unwrap();
        mentions_total += ms.len();
        mentions_linked += ms.iter().filter(|x| x.target.is_some()).count();
        for x in ms.iter().filter(|x| x.target.is_none()).take(3) {
            eprintln!("  unlinked mention p{page}: {:?} {:?}", x.kind, x.text);
        }
    }
    eprintln!(
        "citation markers {markers} (linked {linked}); mentions {mentions_total} (linked {mentions_linked})"
    );
    assert!(
        markers >= 10 && linked == markers,
        "markers {markers} linked {linked}"
    );
    assert!(mentions_total >= 3, "mentions {mentions_total}");
}

#[tokio::test]
async fn layout_model_objects_region_table() {
    let tmp = tempfile::tempdir().unwrap();
    let Some((bus, file, with_model)) = setup("arxiv-2111.12066v2.pdf", true, tmp.path()) else {
        return;
    };
    if !with_model {
        eprintln!("skipped: layout model not available");
        return;
    }
    let t = Instant::now();
    let prep: Preparation = call(
        &bus,
        "document.prepare",
        json!({ "file": file, "first_pages": [3] }),
    )
    .await
    .unwrap();
    let secs = t.elapsed().as_secs_f32();
    let objects = prep
        .stages
        .iter()
        .find(|s| s.stage == ep_document_contract::Stage::Objects)
        .unwrap();
    eprintln!(
        "prepared {} pages in {secs:.1} s ({:.0} ms/page)",
        objects.total,
        1000.0 * secs / objects.total as f32
    );
    assert_eq!(objects.status, StageStatus::Done);

    let contents: Contents = call(&bus, "document.contents", json!({ "file": file }))
        .await
        .unwrap();
    eprintln!(
        "figures {:?}\ntables {:?}\nequations {:?}",
        contents
            .figures
            .iter()
            .map(|o| o.label.clone().unwrap_or_default())
            .collect::<Vec<_>>(),
        contents
            .tables
            .iter()
            .map(|o| o.label.clone().unwrap_or_default())
            .collect::<Vec<_>>(),
        contents
            .equations
            .iter()
            .map(|o| o.label.clone().unwrap_or_default())
            .collect::<Vec<_>>()
    );
    assert!(contents.figures.len() >= 3);
    assert!(contents.equations.len() >= 3);

    // Mentions now point at detected figures.
    let mut linked_to_figure = 0;
    for page in 1..=8 {
        let ms: Vec<Mention> = call(
            &bus,
            "document.mentions",
            json!({ "file": file, "page": page }),
        )
        .await
        .unwrap();
        linked_to_figure += ms
            .iter()
            .filter(|m| {
                m.kind == MentionKind::Figure
                    && m.target.as_ref().is_some_and(|t| t.id.contains("figure"))
            })
            .count();
    }
    eprintln!("figure mentions linked to detected figures: {linked_to_figure}");
    assert!(linked_to_figure >= 2);

    // Region: the centre of the first figure is that figure; a crop comes back.
    let fig = &contents.figures[0];
    let (cx, cy) = (
        f32::midpoint(fig.rect.x0, fig.rect.x1),
        f32::midpoint(fig.rect.y0, fig.rect.y1),
    );
    let t = Instant::now();
    let hit: RegionHit = call(
        &bus,
        "document.region",
        json!({ "file": file, "page": fig.rect.page, "point": { "x": cx, "y": cy } }),
    )
    .await
    .unwrap();
    eprintln!("region in {} ms", t.elapsed().as_millis());
    assert_eq!(
        hit.object.as_ref().map(|o| o.id.clone()),
        Some(fig.id.clone())
    );
    assert!(hit.image.size > 1000);

    // A table as cells.
    if let Some(tab) = contents.tables.first() {
        let table: Table = call(
            &bus,
            "document.table",
            json!({ "file": file, "object": { "page": tab.rect.page, "id": tab.id } }),
        )
        .await
        .unwrap();
        eprintln!(
            "{} rows × {} cols, header rows {}\n{}",
            table.rows.len(),
            table.rows.first().map_or(0, Vec::len),
            table.header_rows,
            table.csv.lines().take(4).collect::<Vec<_>>().join("\n")
        );
        assert!(table.rows.len() >= 2);
    }
    let objs: PageObjects = call(&bus, "document.objects", json!({ "file": file, "page": 1 }))
        .await
        .unwrap();
    assert!(
        objs.detected
            && objs
                .objects
                .iter()
                .any(|o| o.kind == ObjectKind::Title || o.kind == ObjectKind::Heading)
    );
}

#[tokio::test]
#[ignore = "debugging aid"]
async fn print_heading_like_lines() {
    let tmp = tempfile::tempdir().unwrap();
    let Some((bus, file, _)) = setup("arxiv-2111.12066v2.pdf", false, tmp.path()) else {
        return;
    };
    for page in 2..=5 {
        let pt: ep_document_contract::PageText =
            call(&bus, "document.text", json!({ "file": file, "page": page }))
                .await
                .unwrap();
        let chars: Vec<char> = pt.text.chars().collect();
        for l in &pt.lines {
            let t: String = chars[l.start as usize..l.end as usize].iter().collect();
            if t.trim().starts_with(|c: char| c.is_ascii_digit()) && t.len() < 80 {
                eprintln!("p{page} h={:.1} {:?}", l.rect.y1 - l.rect.y0, t.trim());
            }
        }
    }
}

/// An image-only ("scanned") copy of page `page` of `src`: the page rendered, put back as a
/// picture, no text layer.
fn scanned_copy(src: &Path, page: u32, out: &Path) {
    use lopdf::{Object, Stream, dictionary};
    let pdf = pdfium().unwrap();
    let (geoms, _) = pdf.info(src).unwrap();
    let size = geoms[(page - 1) as usize].size();
    let bmp = pdf.render(src, page - 1, 1700).unwrap();
    let rgb: Vec<u8> = bmp
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let mut doc = lopdf::Document::with_version("1.7");
    let img = doc.add_object(Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => i64::from(bmp.width), "Height" => i64::from(bmp.height), "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 },
        rgb,
    ));
    let content = format!("q {} 0 0 {} 0 0 cm /Im0 Do Q", size.width, size.height);
    let contents = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
    let pages_id = doc.new_object_id();
    let leaf = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages_id, "MediaBox" => vec![0.into(), 0.into(), Object::Real(size.width), Object::Real(size.height)],
        "Contents" => contents, "Resources" => dictionary! { "XObject" => dictionary! { "Im0" => img } },
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(
            dictionary! { "Type" => "Pages", "Kids" => vec![leaf.into()], "Count" => 1 },
        ),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    doc.save(out).unwrap();
}

fn words(s: &str) -> std::collections::HashMap<String, usize> {
    let mut m = std::collections::HashMap::new();
    for w in s
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 1)
    {
        *m.entry(w.to_lowercase()).or_insert(0) += 1;
    }
    m
}

/// Word-multiset F1 of two texts.
fn f1(a: &str, b: &str) -> f32 {
    let (wa, wb) = (words(a), words(b));
    let common: usize = wa
        .iter()
        .map(|(k, v)| (*v).min(*wb.get(k).unwrap_or(&0)))
        .sum();
    let (na, nb): (usize, usize) = (wa.values().sum(), wb.values().sum());
    if common == 0 {
        0.0
    } else {
        2.0 * common as f32 / (na + nb) as f32
    }
}

#[tokio::test]
async fn ocr_makes_a_scanned_page_searchable() {
    let tmp = tempfile::tempdir().unwrap();
    let models = root().join(".natives/models");
    let src = root().join(".fixtures/papers/arxiv-2111.12066v2.pdf");
    if pdfium().is_none()
        || !src.exists()
        || !models.join("ppocrv5-rec-en/inference.onnx").exists()
        || ep_document::find_onnxruntime().is_none()
    {
        eprintln!(
            "skipped: PDFium, fixtures, ONNX Runtime or OCR models missing (cargo xtask fetch-models)"
        );
        return;
    }
    let scanned = tmp.path().join("scanned.pdf");
    scanned_copy(&src, 2, &scanned);
    // The end-to-end check of the app (e2e/intel.mjs) opens the same scanned file.
    if let Some(keep) = std::env::var_os("EP_SCANNED_OUT") {
        std::fs::copy(&scanned, keep).unwrap();
    }
    let doc = Document::new(
        Arc::new(OneFile(scanned.clone())),
        pdfium(),
        Some(&tmp.path().join("cache")),
    )
    .unwrap();
    doc.load_page_models(&[models]).unwrap();
    let bus = Arc::new(Bus::default());
    doc.register(&bus).unwrap();
    let bytes = std::fs::read(&scanned).unwrap();
    let file = BlobRef {
        hash: Hash::of(&bytes),
        size: bytes.len() as u64,
        media_type: MediaType::pdf(),
    };

    let before: ep_document_contract::PageText =
        call(&bus, "document.text", json!({ "file": file, "page": 1 }))
            .await
            .unwrap();
    assert!(before.text.trim().is_empty(), "the copy has no text layer");
    let t = Instant::now();
    let prep: Preparation = call(&bus, "document.prepare", json!({ "file": file }))
        .await
        .unwrap();
    let secs = t.elapsed().as_secs_f32();
    assert_eq!(prep.image_only_pages, vec![1]);
    let ocr = prep
        .stages
        .iter()
        .find(|s| s.stage == ep_document_contract::Stage::Ocr)
        .unwrap();
    assert_eq!(ocr.status, StageStatus::Done, "{ocr:?}");

    // The recognised text against the original page's real text.
    let original = {
        let d = Document::new(Arc::new(OneFile(src.clone())), pdfium(), None).unwrap();
        let b = Arc::new(Bus::default());
        d.register(&b).unwrap();
        let ob = std::fs::read(&src).unwrap();
        let of = BlobRef {
            hash: Hash::of(&ob),
            size: ob.len() as u64,
            media_type: MediaType::pdf(),
        };
        call::<ep_document_contract::PageText>(
            &b,
            "document.text",
            json!({ "file": of, "page": 2 }),
        )
        .await
        .unwrap()
    };
    let after: ep_document_contract::PageText =
        call(&bus, "document.text", json!({ "file": file, "page": 1 }))
            .await
            .unwrap();
    let score = f1(&after.text, &original.text);
    eprintln!(
        "OCR of one page: {secs:.1} s, word F1 {score:.3}, {} words\n{}",
        after.words.len(),
        after.text.chars().take(300).collect::<String>()
    );
    assert!(score > 0.85, "word agreement {score}");

    // Search finds a word on the scanned page.
    let found: ep_document_contract::SearchResult = call(
        &bus,
        "document.search",
        json!({ "papers": [file.hash.to_string()], "terms": [{ "text": "controllers" }] }),
    )
    .await
    .unwrap();
    assert!(!found.hits.is_empty(), "search finds recognised words");

    // The text layer written into the PDF is read back by PDFium itself.
    let ocred: ep_document_contract::Ocred = call(&bus, "document.ocr", json!({ "file": file }))
        .await
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(ocred.pages, vec![1]);
    let written = scanned.with_extension(format!("{}.pdf", ocred.file.hash));
    assert!(
        std::fs::read(&written).unwrap().starts_with(&bytes),
        "incremental: the scan is kept as it was"
    );
    let d = Document::new(Arc::new(OneFile(written.clone())), pdfium(), None).unwrap();
    let b = Arc::new(Bus::default());
    d.register(&b).unwrap();
    let layer: ep_document_contract::PageText = call(
        &b,
        "document.text",
        json!({ "file": ocred.file, "page": 1 }),
    )
    .await
    .unwrap();
    let back = f1(&layer.text, &after.text);
    eprintln!("text layer read back by PDFium: F1 {back:.3} against the OCR text");
    assert!(back > 0.9, "{back}");
}

fn titles(items: &[ep_document_contract::OutlineItem], out: &mut Vec<String>) {
    for i in items {
        out.push(i.title.clone());
        titles(&i.children, out);
    }
}

/// What the text rules find in one document (no layout model).
struct Found {
    sections: Vec<String>,
    references: usize,
    markers: usize,
    mentions: Vec<String>,
    stages_ok: bool,
}

async fn found(name: &str) -> Option<Found> {
    let tmp = tempfile::tempdir().unwrap();
    let (bus, file, _) = setup_file(
        root().join("fixtures/documents").join(name),
        false,
        tmp.path(),
    )?;
    let info: ep_document_contract::DocInfo = call(&bus, "document.info", json!({ "file": file }))
        .await
        .unwrap();
    let prep: Preparation = call(
        &bus,
        "document.prepare",
        json!({ "file": file, "first_pages": [1] }),
    )
    .await
    .unwrap();
    let contents: Contents = call(&bus, "document.contents", json!({ "file": file }))
        .await
        .unwrap();
    let refs: Vec<Reference> = call(&bus, "document.references", json!({ "file": file }))
        .await
        .unwrap();
    let mut markers = 0;
    let mut mentions = Vec::new();
    for page in 1..=info.pages {
        let m: Vec<CitationMarker> = call(
            &bus,
            "document.citation_markers",
            json!({ "file": file, "page": page }),
        )
        .await
        .unwrap();
        markers += m.len();
        let ms: Vec<Mention> = call(
            &bus,
            "document.mentions",
            json!({ "file": file, "page": page }),
        )
        .await
        .unwrap();
        mentions.extend(ms.into_iter().map(|m| m.text));
    }
    let mut sections = Vec::new();
    titles(&contents.sections, &mut sections);
    let stages_ok = prep.stages.iter().all(|s| s.status != StageStatus::Failed);
    eprintln!(
        "{name}: {} pages · sections {sections:?} · {} figures, {} tables, {} equations · {} references · {markers} citation markers · mentions {mentions:?} · stages {:?}",
        info.pages,
        contents.figures.len(),
        contents.tables.len(),
        contents.equations.len(),
        refs.len(),
        prep.stages
            .iter()
            .map(|s| format!("{:?}={:?}", s.stage, s.status))
            .collect::<Vec<_>>()
    );
    Some(Found {
        sections,
        references: refs.len(),
        markers,
        mentions,
        stages_ok,
    })
}

/// Documents that are not research papers (fixtures/documents): manuals, posters, slides,
/// brochures, reports, forms. Nothing fails, nothing academic is invented (no reference list,
/// no citation markers where there are none), and the structure that is there is found.
#[tokio::test]
async fn non_academic_documents() {
    if pdfium().is_none() {
        eprintln!("skipped: PDFium not fetched");
        return;
    }
    let names = [
        "product-manual.pdf",
        "poster-research.pdf",
        "poster-event.pdf",
        "slides.pdf",
        "brochure.pdf",
        "report-business.pdf",
        "form-irs-w4-2024.pdf",
    ];
    let mut all = Vec::new();
    for n in names {
        all.push((n, found(n).await.expect("document opens")));
    }
    for (n, f) in &all {
        assert!(f.stages_ok, "{n}: a preparation stage failed");
        if *n != "poster-research.pdf" {
            assert_eq!(f.references, 0, "{n}: invented a reference list");
            assert_eq!(f.markers, 0, "{n}: invented citation markers");
        }
    }
    let get = |n: &str| &all.iter().find(|(m, _)| *m == n).unwrap().1;
    // The manual's numbered sections, not its numbered steps.
    let manual = get("product-manual.pdf");
    for want in [
        "Safety instructions",
        "Getting started",
        "Troubleshooting",
        "Technical data",
    ] {
        assert!(
            manual.sections.iter().any(|s| s.contains(want)),
            "manual: missing section {want}: {:?}",
            manual.sections
        );
    }
    assert!(
        !manual
            .sections
            .iter()
            .any(|s| s.contains("Place the grinder")),
        "manual: a step became a section: {:?}",
        manual.sections
    );
    assert!(
        manual.mentions.iter().any(|m| m.contains("Section 4"))
            && manual.mentions.iter().any(|m| m.contains("Table 1")),
        "manual mentions: {:?}",
        manual.mentions
    );
    // Slides: one entry per slide title. Brochure and report: their unnumbered headings; an
    // address is not a section.
    let slides = get("slides.pdf");
    assert!(
        slides.sections.len() >= 6 && slides.sections.iter().any(|s| s == "Roadmap for Q3"),
        "slides: {:?}",
        slides.sections
    );
    let brochure = get("brochure.pdf");
    assert!(
        brochure.sections.iter().any(|s| s == "Plot fees")
            && brochure
                .sections
                .iter()
                .any(|s| s == "Greenway Community Garden")
            && !brochure.sections.iter().any(|s| s.starts_with("12 ")),
        "brochure: {:?}",
        brochure.sections
    );
    let report = get("report-business.pdf");
    assert!(
        report.sections.iter().any(|s| s == "Key figures"),
        "report: {:?}",
        report.sections
    );
    // The research poster keeps its references and markers.
    let poster = get("poster-research.pdf");
    assert_eq!(poster.references, 2, "poster references");
    assert!(poster.markers >= 1, "poster markers");
}

/// Every table of a paper (`EP_PAPER`) as it is read, to compare before and after a change; as one
/// JSON line each in the file `EP_TABLES_OUT`.
#[tokio::test]
#[ignore = "debugging aid"]
async fn print_tables() {
    let tmp = tempfile::tempdir().unwrap();
    let name = std::env::var("EP_PAPER").unwrap_or_else(|_| "arxiv-2111.12066v2.pdf".into());
    let Some((bus, file, _)) = setup(&name, true, tmp.path()) else {
        return;
    };
    let c: Contents = call(&bus, "document.contents", json!({ "file": file }))
        .await
        .unwrap();
    let mut lines = String::new();
    // As the window does it: the objects of the page first, which asks the layout model.
    let mut pages: Vec<u32> = c.tables.iter().map(|o| o.rect.page).collect();
    // Pages that go on with a table ("Table 3 (continued)") name none: EP_PAGES=8,9.
    let more = std::env::var("EP_PAGES").unwrap_or_default();
    pages.extend(more.split(',').filter_map(|p| p.parse::<u32>().ok()));
    pages.sort_unstable();
    pages.dedup();
    let mut tables = vec![];
    for page in pages {
        let on = json!({ "file": file, "page": page });
        let on: PageObjects = call(&bus, "document.objects", on).await.unwrap();
        let of = on.objects.into_iter();
        tables.extend(of.filter(|o| o.kind == ObjectKind::Table));
    }
    for o in &tables {
        let object = json!({ "page": o.rect.page, "id": o.id });
        let t = json!({ "file": file, "object": object });
        match call::<ep_document_contract::Table>(&bus, "document.table", t).await {
            Ok(t) => {
                println!(
                    "== {name} p{} {:?}, {} heading rows\n{}",
                    t.page, o.label, t.header_rows, t.csv
                );
                lines += &serde_json::to_string(&t).unwrap();
                lines.push('\n');
            }
            Err(e) => println!("== {name} p{} {:?}, not read: {e}", o.rect.page, o.label),
        }
    }
    if let Some(out) = std::env::var_os("EP_TABLES_OUT") {
        std::fs::write(out, lines).unwrap();
    }
}

#[tokio::test]
#[ignore = "debugging aid"]
async fn print_equations() {
    let tmp = tempfile::tempdir().unwrap();
    let name = std::env::var("EP_PAPER").unwrap_or_else(|_| "arxiv-2111.12066v2.pdf".into());
    let Some((bus, file, _)) = setup(&name, true, tmp.path()) else {
        return;
    };
    let t0 = Instant::now();
    let prep: Preparation = call(
        &bus,
        "document.prepare",
        json!({ "file": file, "first_pages": [1] }),
    )
    .await
    .unwrap();
    eprintln!(
        "PREPARED in {:.1}s: {:?}",
        t0.elapsed().as_secs_f32(),
        prep.stages
            .iter()
            .map(|s| format!("{:?}={:?} {}/{}", s.stage, s.status, s.done, s.total))
            .collect::<Vec<_>>()
    );
    let c: Contents = call(&bus, "document.contents", json!({ "file": file }))
        .await
        .unwrap();
    if std::env::var_os("EP_LATEX").is_some() {
        for o in &c.equations {
            let t = Instant::now();
            let e: ep_document_contract::Equation = call(
                &bus,
                "document.equation",
                json!({ "file": file, "object": { "page": o.rect.page, "id": o.id } }),
            )
            .await
            .unwrap();
            eprintln!(
                "LATEX {:?} {:.1}s {:?} note={:?}",
                o.label,
                t.elapsed().as_secs_f32(),
                e.latex,
                e.note
            );
        }
    }
    for o in c
        .equations
        .iter()
        .chain(c.figures.iter().take(3))
        .chain(c.tables.iter().take(2))
    {
        eprintln!(
            "{:?} p{} label={:?} number={:?} score={:.2} w={:.0} h={:.0} text={:?}",
            o.kind,
            o.rect.page,
            o.label,
            o.number,
            o.score,
            o.rect.x1 - o.rect.x0,
            o.rect.y1 - o.rect.y0,
            o.text
                .as_deref()
                .map(|t| t.chars().take(80).collect::<String>())
        );
    }
}

/// Equations are whole formula blocks with their number, and their text is never just
/// punctuation (founder report: the Equations list showed ","). Without the layout model too.
#[tokio::test]
async fn equations_are_whole() {
    let tmp = tempfile::tempdir().unwrap();
    let Some((bus, file, _)) = setup("arxiv-2111.12066v2.pdf", false, tmp.path()) else {
        return;
    };
    let c: Contents = call(&bus, "document.contents", json!({ "file": file }))
        .await
        .unwrap();
    let numbers: Vec<String> = c
        .equations
        .iter()
        .filter_map(|o| o.number.clone())
        .collect();
    let want: Vec<String> = (1..=13).map(|n| n.to_string()).collect();
    assert_eq!(numbers, want, "equations found from the text alone");
    for o in &c.equations {
        let t = o.text.as_deref().unwrap_or("");
        assert!(
            t.is_empty() || t.chars().any(char::is_alphanumeric),
            "{:?}: text {t:?}",
            o.label
        );
        assert!(
            !t.chars()
                .any(|c| c.is_control() || ('\u{e000}'..='\u{f8ff}').contains(&c)),
            "{:?}: raw glyphs",
            o.label
        );
        assert!(
            o.rect.x1 - o.rect.x0 > 100.0,
            "{:?}: only a piece of the formula: {:?}",
            o.label,
            o.rect
        );
    }
}

/// Debugging aid for a large document given by path (`EP_DOC`): timings of opening, search and
/// preparation, and what Contents gets. Not run by default.
#[tokio::test]
#[ignore = "debugging aid"]
async fn probe_document() {
    let Some(path) = std::env::var_os("EP_DOC").map(PathBuf::from) else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let t = Instant::now();
    let Some((bus, file, model)) = setup_file(path, true, tmp.path()) else {
        return;
    };
    let info: ep_document_contract::DocInfo = call(&bus, "document.info", json!({ "file": file }))
        .await
        .unwrap();
    eprintln!(
        "PROBE info: {} pages in {:.2}s (model: {model})",
        info.pages,
        t.elapsed().as_secs_f32()
    );
    for w in [800u32, 1600, 2400, 3600] {
        let t = Instant::now();
        let r: Value = call(
            &bus,
            "document.render",
            json!({ "file": file, "page": 46, "width_px": w }),
        )
        .await
        .unwrap();
        eprintln!(
            "PROBE render p46 {w}px: {:.0} ms ({}x{})",
            t.elapsed().as_secs_f64() * 1000.0,
            r["width_px"],
            r["height_px"]
        );
    }
    if let Ok(range) = std::env::var("EP_PAGES") {
        let (a, b) = range.split_once('-').unwrap();
        for page in a.parse::<u32>().unwrap()..=b.parse::<u32>().unwrap() {
            let t = Instant::now();
            let po: PageObjects = call(
                &bus,
                "document.objects",
                json!({ "file": file, "page": page }),
            )
            .await
            .unwrap();
            for o in po.objects.iter().filter(|o| {
                matches!(
                    o.kind,
                    ObjectKind::Table | ObjectKind::Figure | ObjectKind::Caption
                )
            }) {
                eprintln!(
                    "  OBJ p{page} {:?} {:?} h={:.0} {:?} ({:.1}s)",
                    o.kind,
                    o.label,
                    o.rect.y1 - o.rect.y0,
                    o.text
                        .as_deref()
                        .map(|t| t.chars().take(50).collect::<String>()),
                    t.elapsed().as_secs_f32()
                );
            }
        }
    }
    let t = Instant::now();
    let r: Value = call(
        &bus,
        "document.search",
        json!({ "papers": [file.hash], "terms": [{ "text": "hydrogen" }] }),
    )
    .await
    .unwrap();
    eprintln!(
        "PROBE search (cold): {:.1}s, hits {}",
        t.elapsed().as_secs_f32(),
        r["hits"].as_array().map_or(0, Vec::len)
    );
    let t = Instant::now();
    let _: Value = call(
        &bus,
        "document.search",
        json!({ "papers": [file.hash], "terms": [{ "text": "PDE" }] }),
    )
    .await
    .unwrap();
    eprintln!("PROBE search (warm): {:.3}s", t.elapsed().as_secs_f32());
    let t = Instant::now();
    let c: Contents = call(&bus, "document.contents", json!({ "file": file }))
        .await
        .unwrap();
    eprintln!(
        "PROBE contents: {:.1}s, {} figures, {} tables, {} equations",
        t.elapsed().as_secs_f32(),
        c.figures.len(),
        c.tables.len(),
        c.equations.len()
    );
    for o in c.figures.iter().take(12).chain(c.tables.iter().take(12)) {
        eprintln!(
            "  {:?} p{} {:?} h={:.0} {:?}",
            o.kind,
            o.rect.page,
            o.label,
            o.rect.y1 - o.rect.y0,
            o.text
                .as_deref()
                .map(|t| t.chars().take(70).collect::<String>())
        );
    }
}

#[tokio::test]
async fn page_sizes_stay_the_same_after_preparation() {
    let path = root().join("fixtures/documents/mixed-pages.pdf");
    if pdfium().is_none() {
        eprintln!("skipped: PDFium missing");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let doc = Document::new(Arc::new(OneFile(path.clone())), pdfium(), Some(tmp.path())).unwrap();
    let bus = Arc::new(Bus::default());
    doc.register(&bus).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let file = BlobRef {
        hash: Hash::of(&bytes),
        size: bytes.len() as u64,
        media_type: MediaType::pdf(),
    };
    let sizes = async || {
        let i: ep_document_contract::DocInfo = call(&bus, "document.info", json!({ "file": file }))
            .await
            .unwrap();
        i.sizes
            .iter()
            .map(|s| (s.width.round(), s.height.round()))
            .collect::<Vec<_>>()
    };
    let before = sizes().await;
    let _: Preparation = call(&bus, "document.prepare", json!({ "file": file }))
        .await
        .unwrap();
    assert_eq!(before, sizes().await);
    assert_eq!(
        before[1],
        (842.0, 595.0),
        "a turned page whose box is inherited"
    );
    assert_eq!(before[5], (400.0, 500.0), "a cropped page");
}

/// OCR comparison bench (ADR-013, spike S7): every `pdf:page` in `EP_OCR_BENCH` (`;`-separated)
/// is turned into a scanned copy, read by the shipped OCR (PP-OCRv5 only, no other page models)
/// and written as one JSON line to `EP_OCR_BENCH_OUT`: the page's real text, the OCR text and
/// the seconds taken. Other OCR engines are scored against the same lines outside this test.
#[tokio::test]
#[ignore = "bench: run by hand with EP_OCR_BENCH and EP_OCR_BENCH_OUT"]
async fn ocr_bench() {
    use std::io::Write as _;
    let (Some(cases), Some(out)) = (
        std::env::var_os("EP_OCR_BENCH"),
        std::env::var_os("EP_OCR_BENCH_OUT"),
    ) else {
        eprintln!("skipped: EP_OCR_BENCH or EP_OCR_BENCH_OUT not set");
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    // Only the OCR models, so the time is OCR's own.
    let all = root().join(".natives/models");
    let models = tmp.path().join("models");
    for entry in std::fs::read_dir(&all).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if name.to_string_lossy().starts_with("ppocrv5") {
            let dst = models.join(&name);
            std::fs::create_dir_all(&dst).unwrap();
            for f in std::fs::read_dir(entry.path()).unwrap() {
                let f = f.unwrap();
                std::fs::copy(f.path(), dst.join(f.file_name())).unwrap();
            }
        }
    }
    let mut lines = std::fs::File::create(out).unwrap();
    for (i, case) in cases
        .to_string_lossy()
        .split(';')
        .filter(|c| !c.is_empty())
        .enumerate()
    {
        let (path, page) = case.rsplit_once(':').unwrap();
        let src = PathBuf::from(path);
        let page: u32 = page.parse().unwrap();
        let scanned = tmp.path().join(format!("scan-{i}.pdf"));
        scanned_copy(&src, page, &scanned);
        let original = {
            let d = Document::new(Arc::new(OneFile(src.clone())), pdfium(), None).unwrap();
            let b = Arc::new(Bus::default());
            d.register(&b).unwrap();
            let ob = std::fs::read(&src).unwrap();
            let of = BlobRef {
                hash: Hash::of(&ob),
                size: ob.len() as u64,
                media_type: MediaType::pdf(),
            };
            call::<ep_document_contract::PageText>(
                &b,
                "document.text",
                json!({ "file": of, "page": page }),
            )
            .await
            .unwrap()
        };
        let doc = Document::new(
            Arc::new(OneFile(scanned.clone())),
            pdfium(),
            Some(&tmp.path().join(format!("cache-{i}"))),
        )
        .unwrap();
        doc.load_page_models(std::slice::from_ref(&models)).unwrap();
        let bus = Arc::new(Bus::default());
        doc.register(&bus).unwrap();
        let bytes = std::fs::read(&scanned).unwrap();
        let file = BlobRef {
            hash: Hash::of(&bytes),
            size: bytes.len() as u64,
            media_type: MediaType::pdf(),
        };
        let t = Instant::now();
        let _: Preparation = call(&bus, "document.prepare", json!({ "file": file }))
            .await
            .unwrap();
        let secs = t.elapsed().as_secs_f32();
        let after: ep_document_contract::PageText =
            call(&bus, "document.text", json!({ "file": file, "page": 1 }))
                .await
                .unwrap();
        eprintln!(
            "{case}: {secs:.1} s, F1 {:.3}",
            f1(&after.text, &original.text)
        );
        writeln!(
            lines,
            "{}",
            json!({ "case": case, "truth": original.text, "ocr": after.text, "secs": secs })
        )
        .unwrap();
    }
}

/// Finds one picture on every page.
struct OnePicture;
impl LayoutModel for OnePicture {
    fn detect(&self, _: &Bitmap) -> Result<Vec<RawDetection>, String> {
        Ok(vec![(6, 0.9, [0.2, 0.2, 0.8, 0.5])])
    }
}

/// The engine on a paper of the repository, with the bus it answers on.
fn on_the_manual(cache: &Path) -> Option<(Arc<Document>, Arc<Bus>, BlobRef)> {
    let path = root().join("fixtures/documents/product-manual.pdf");
    let bytes = std::fs::read(&path).unwrap();
    let doc = Document::new(Arc::new(OneFile(path)), Some(pdfium()?), Some(cache)).unwrap();
    let bus = Arc::new(Bus::default());
    doc.register(&bus).unwrap();
    let file = BlobRef {
        hash: Hash::of(&bytes),
        size: bytes.len() as u64,
        media_type: MediaType::pdf(),
    };
    Some((doc, bus, file))
}

/// Use [`OnePicture`], which takes `secs` to load; how often it was loaded.
fn slow_model(doc: &Document, secs: u64) -> Arc<AtomicU32> {
    let loads = Arc::new(AtomicU32::new(0));
    let n = loads.clone();
    doc.use_layout_model(move || {
        n.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_secs(secs));
        Ok(Arc::new(OnePicture))
    });
    loads
}

#[tokio::test(flavor = "multi_thread")]
async fn the_window_does_not_wait_for_models() {
    let tmp = tempfile::tempdir().unwrap();
    let Some((doc, bus, file)) = on_the_manual(tmp.path()) else {
        return;
    };
    let loads = slow_model(&doc, 5);
    let start = Instant::now();
    let work = {
        let (bus, file) = (bus.clone(), file.clone());
        tokio::spawn(async move {
            call::<Preparation>(&bus, "document.prepare", json!({ "file": file })).await
        })
    };
    let info: Value = call(&bus, "document.info", json!({ "file": file }))
        .await
        .unwrap();
    let page: ep_document_contract::PageText =
        call(&bus, "document.text", json!({ "file": file, "page": 1 }))
            .await
            .unwrap();
    assert!(info["pages"].as_u64() > Some(0) && !page.text.trim().is_empty());
    assert!(
        start.elapsed() < Duration::from_secs(4),
        "read while the model loads: {:?}",
        start.elapsed()
    );
    let done = work.await.unwrap().unwrap();
    let objects = done
        .stages
        .iter()
        .find(|s| s.stage == ep_document_contract::Stage::Objects)
        .unwrap();
    assert_eq!(
        objects.status,
        StageStatus::Done,
        "and it is used once there"
    );
    assert_eq!(loads.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_first_page_waits_for_its_model() {
    let mut found = Vec::new();
    for secs in [0, 1] {
        let tmp = tempfile::tempdir().unwrap();
        let Some((doc, bus, file)) = on_the_manual(tmp.path()) else {
            return;
        };
        slow_model(&doc, secs);
        let page: PageObjects = call(&bus, "document.objects", json!({ "file": file, "page": 1 }))
            .await
            .unwrap();
        assert!(page.detected, "found with the model");
        found.push(page);
    }
    assert_eq!(found[0], found[1]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_is_loaded_once() {
    let tmp = tempfile::tempdir().unwrap();
    let Some((doc, bus, file)) = on_the_manual(tmp.path()) else {
        return;
    };
    let loads = slow_model(&doc, 1);
    let mut pages = Vec::new();
    for _ in 0..4 {
        let (bus, file) = (bus.clone(), file.clone());
        pages.push(tokio::spawn(async move {
            call::<PageObjects>(&bus, "document.objects", json!({ "file": file, "page": 1 })).await
        }));
    }
    for p in pages {
        assert!(p.await.unwrap().unwrap().detected);
    }
    assert_eq!(loads.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_broken_model_does_not_stop_the_start() {
    let tmp = tempfile::tempdir().unwrap();
    let Some((doc, bus, file)) = on_the_manual(&tmp.path().join("cache")) else {
        return;
    };
    // The right size and nothing in it.
    let spec = Document::model_specs()[0];
    let path = spec.path(tmp.path());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::File::create(&path)
        .unwrap()
        .set_len(spec.size)
        .unwrap();
    doc.use_page_models(&[tmp.path().to_path_buf()]);
    let page: PageObjects = call(&bus, "document.objects", json!({ "file": file, "page": 1 }))
        .await
        .unwrap();
    assert!(!page.detected, "the page is read without the model");
    let models: Vec<ep_document_contract::ModelInfo> =
        call(&bus, "document.models", Value::Null).await.unwrap();
    let layout = models.iter().find(|m| m.id == spec.id).unwrap();
    assert!(layout.present && layout.problem.is_some(), "{layout:?}");
    assert!(
        models
            .iter()
            .all(|m| m.id == spec.id || m.problem.is_none())
    );
}

/// Papers that exist only here: `pages` texts for every file, and how often each page and its links
/// are read.
struct Counted {
    pages: Vec<String>,
    read: parking_lot::Mutex<std::collections::HashMap<(PathBuf, u32), u32>>,
    links: AtomicU32,
    /// How long one page takes to read.
    slow: Duration,
}

impl Counted {
    fn new(pages: Vec<String>, slow: Duration) -> Arc<Self> {
        Arc::new(Self {
            pages,
            read: parking_lot::Mutex::default(),
            links: AtomicU32::new(0),
            slow,
        })
    }

    /// The most times any page was read, and how many pages were.
    fn most(&self) -> (u32, usize) {
        let r = self.read.lock();
        (r.values().copied().max().unwrap_or(0), r.len())
    }
}

impl ep_document::Backend for Counted {
    fn info(&self, _: &Path) -> Result<(Vec<PageGeom>, bool), BackendError> {
        let page = PageGeom {
            crop: [0.0, 0.0, 612.0, 792.0],
            rotation: 0,
        };
        Ok((vec![page; self.pages.len()], false))
    }
    fn chars(&self, file: &Path, index: u32) -> Result<Vec<RawChar>, BackendError> {
        *self
            .read
            .lock()
            .entry((file.to_path_buf(), index))
            .or_default() += 1;
        std::thread::sleep(self.slow);
        let mut out = Vec::new();
        for (row, line) in self.pages[index as usize].lines().enumerate() {
            let top = 740.0 - 14.0 * row as f32;
            for (n, c) in line.chars().enumerate() {
                let x = 72.0 + 5.0 * n as f32;
                out.push(RawChar {
                    unit: u32::from(c),
                    bounds: Some([x, top - 10.0, x + 5.0, top]),
                });
            }
            for unit in [13, 10] {
                out.push(RawChar { unit, bounds: None });
            }
        }
        Ok(out)
    }
    fn render(&self, _: &Path, _: u32, _: u32) -> Result<Bitmap, BackendError> {
        Ok(Bitmap {
            width: 2,
            height: 2,
            rgba: vec![255; 16],
        })
    }
    fn outline(&self, _: &Path) -> Result<Vec<RawBookmark>, BackendError> {
        Ok(vec![])
    }
    fn links(&self, _: &Path, _: u32) -> Result<Vec<RawLink>, BackendError> {
        self.links.fetch_add(1, Ordering::SeqCst);
        Ok(vec![])
    }
}

/// Every file, by its hash, in a project.
struct AnyFile(PathBuf);
impl BlobAccess for AnyFile {
    fn path_of(&self, hash: &Hash) -> Option<PathBuf> {
        Some(self.0.join(hash.to_string()))
    }
    fn project(&self) -> Option<(String, PathBuf)> {
        Some(("p".into(), self.0.clone()))
    }
}

fn counted_engine(pdf: &Arc<Counted>, dir: &Path) -> (Arc<Document>, Arc<Bus>) {
    let doc = Document::new(
        Arc::new(AnyFile(dir.to_path_buf())),
        Some(pdf.clone()),
        Some(&dir.join("cache")),
    )
    .unwrap();
    let bus = Arc::new(Bus::default());
    doc.register(&bus).unwrap();
    (doc, bus)
}

fn a_file(n: usize) -> BlobRef {
    BlobRef {
        hash: Hash::of(format!("paper {n}").as_bytes()),
        size: 1,
        media_type: MediaType::pdf(),
    }
}

fn a_cited_paper() -> Vec<String> {
    vec![
        "1 Introduction\nWood stores carbon for a long time in buildings [1].\nLater work found more of it in forests [2].".into(),
        "References\n[1] A. Dale, Carbon in the wood of buildings, 2017.\n[2] S. Lewis, Forests and the carbon in them, 2019.".into(),
    ]
}

#[tokio::test]
async fn a_page_is_read_once() {
    let tmp = tempfile::tempdir().unwrap();
    let pdf = Counted::new(a_cited_paper(), Duration::ZERO);
    let (_doc, bus) = counted_engine(&pdf, tmp.path());
    // Six papers are open. Glossary and methods read the whole paper, the check of the links its
    // text and markers, the page its own text and markers; and all of it again.
    for _ in 0..2 {
        for n in 0..6 {
            let file = a_file(n);
            for command in [
                "document.paper_text",
                "document.references",
                "document.paper_markers",
            ] {
                call::<Value>(&bus, command, json!({ "file": file }))
                    .await
                    .unwrap();
            }
            for page in 1..=2 {
                for command in ["document.text", "document.citation_markers"] {
                    call::<Value>(&bus, command, json!({ "file": file, "page": page }))
                        .await
                        .unwrap();
                }
            }
        }
    }
    assert_eq!(pdf.most(), (1, 12), "each page of six papers once");
    assert_eq!(pdf.links.load(Ordering::SeqCst), 12, "and its links");
}

#[tokio::test]
async fn markers_of_the_paper_are_those_of_its_pages_and_follow_corrections() {
    let tmp = tempfile::tempdir().unwrap();
    let pdf = Counted::new(a_cited_paper(), Duration::ZERO);
    let (_doc, bus) = counted_engine(&pdf, tmp.path());
    let file = a_file(0);
    let page = |p: u32| json!({ "file": file, "page": p });
    let all: Vec<PageCitations> = call(&bus, "document.paper_markers", json!({ "file": file }))
        .await
        .unwrap();
    assert_eq!(all.len(), 2);
    for p in &all {
        let one: Vec<CitationMarker> = call(&bus, "document.citation_markers", page(p.page))
            .await
            .unwrap();
        assert_eq!(one, p.markers, "page {}", p.page);
    }
    let first = &all[0].markers;
    assert_eq!(first.len(), 2, "{first:?}");
    // A correction of a link is on the next answer, and off again when it is taken back.
    let rect = first[0].quads[0].bounds();
    call::<Value>(
        &bus,
        "document.set_link_overrides",
        json!({ "file": file, "overrides": [{ "id": "x", "kind": "changed", "page": 1, "text": "[1]", "rect": rect,
            "citation": true, "after": { "type": "entries", "entries": [1] }, "model": "m", "why": "w", "made_ms": 0 }] }),
    )
    .await
    .unwrap();
    let changed: Vec<CitationMarker> = call(&bus, "document.citation_markers", page(1))
        .await
        .unwrap();
    assert_eq!(changed[0].entries, [1]);
    call::<Value>(
        &bus,
        "document.clear_link_override",
        json!({ "file": file }),
    )
    .await
    .unwrap();
    let back: Vec<CitationMarker> = call(&bus, "document.citation_markers", page(1))
        .await
        .unwrap();
    assert_eq!(&back, first);
    // New reference fields: the markers are found anew with them.
    let before = pdf.links.load(Ordering::SeqCst);
    call::<Value>(
        &bus,
        "document.set_reference_fixes",
        json!({ "file": file, "fixes": [{ "index": 0, "authors": ["A. Dale"], "year": "2017", "model": "m", "made_ms": 0 }] }),
    )
    .await
    .unwrap();
    for _ in 0..2 {
        call::<Value>(&bus, "document.citation_markers", page(1))
            .await
            .unwrap();
    }
    assert_eq!(pdf.links.load(Ordering::SeqCst), before + 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn two_askers_share_one_run() {
    let tmp = tempfile::tempdir().unwrap();
    let pdf = Counted::new(a_cited_paper(), Duration::from_millis(200));
    let (_doc, bus) = counted_engine(&pdf, tmp.path());
    let input = json!({ "file": a_file(0), "page": 1 });
    let ask = || call::<Value>(&bus, "document.text", input.clone());
    let (a, b, c) = tokio::join!(ask(), ask(), ask());
    assert_eq!(pdf.most(), (1, 1));
    let a = a.unwrap();
    assert!(a["text"].as_str().unwrap().contains("Wood stores carbon"));
    assert_eq!((&a, &a), (&b.unwrap(), &c.unwrap()));
    let markers = || call::<Value>(&bus, "document.citation_markers", input.clone());
    let (a, b) = tokio::join!(markers(), markers());
    assert_eq!(a.unwrap(), b.unwrap());
    assert_eq!(pdf.most().0, 1);
    assert_eq!(pdf.links.load(Ordering::SeqCst), 1);
}

/// "Reads" the same words on every page.
struct Recogniser;
impl OcrEngine for Recogniser {
    fn id(&self) -> &'static str {
        "ppocr"
    }
    fn recognize(&self, _: &Bitmap) -> Result<Vec<OcrLine>, String> {
        let word = |i: usize, w: &str| OcrWord {
            text: w.into(),
            rect: [0.1 + 0.1 * i as f32, 0.1, 0.18 + 0.1 * i as f32, 0.12],
        };
        let words = ["Recognised", "words", "of", "a", "scan", "[1]"];
        Ok(vec![OcrLine {
            words: words.iter().enumerate().map(|(i, w)| word(i, w)).collect(),
        }])
    }
}

#[tokio::test]
async fn recognised_text_replaces_what_was_kept() {
    let tmp = tempfile::tempdir().unwrap();
    let mut pages = a_cited_paper();
    pages[0] = String::new();
    let pdf = Counted::new(pages, Duration::ZERO);
    let (doc, bus) = counted_engine(&pdf, tmp.path());
    let page = json!({ "file": a_file(0), "page": 1 });
    let paper = json!({ "file": a_file(0) });
    let text = |v: &Value| v["text"].as_str().unwrap().to_string();
    for _ in 0..2 {
        let before: Value = call(&bus, "document.text", page.clone()).await.unwrap();
        assert_eq!(text(&before).trim(), "");
        let markers: Vec<CitationMarker> = call(&bus, "document.citation_markers", page.clone())
            .await
            .unwrap();
        assert_eq!(markers.len(), 0);
    }
    doc.set_ocr(Arc::new(Recogniser));
    call::<Preparation>(&bus, "document.prepare", paper.clone())
        .await
        .unwrap();
    let after: Value = call(&bus, "document.text", page.clone()).await.unwrap();
    assert!(text(&after).contains("Recognised words"), "{after}");
    let whole: Value = call(&bus, "document.paper_text", paper).await.unwrap();
    assert!(text(&whole["pages"][0]).contains("Recognised words"));
    let markers: Vec<CitationMarker> = call(&bus, "document.citation_markers", page).await.unwrap();
    assert_eq!(markers.len(), 1, "the marks come from the new text");
}

#[tokio::test]
async fn what_is_kept_has_a_limit() {
    let tmp = tempfile::tempdir().unwrap();
    let line = "a line of a long book that says very little with many many words in it\n";
    let pdf = Counted::new(vec![line.repeat(75); 750], Duration::ZERO);
    let (doc, bus) = counted_engine(&pdf, tmp.path());
    let page = |n: u32| json!({ "file": a_file(0), "page": n });
    let first: Value = call(&bus, "document.text", page(1)).await.unwrap();
    for n in 2..=750 {
        call::<Value>(&bus, "document.text", page(n)).await.unwrap();
        let (kept, most) = doc.text_kept();
        assert!(kept > 0 && kept <= most, "page {n}: {kept} of {most}");
    }
    assert_eq!(pdf.most(), (1, 750));
    // What had to go is read again and is the same.
    let again: Value = call(&bus, "document.text", page(1)).await.unwrap();
    assert_eq!(first, again);
    assert_eq!(pdf.most().0, 2);
}
