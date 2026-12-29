//! Document intelligence commands (P1.M4): background preparation, objects, region lookup,
//! contents, mentions, citation markers, references, equations and tables.
//!
//! Results are derived data: per-page objects go to the result cache (keyed by file, page, rules
//! version and layout model), so preparation resumes where it stopped and costs nothing twice.
//! Paper-wide analysis (headings, reference list) is recomputed from the text and kept in memory.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use ep_bus::cache::cache_key;
use ep_bus::{CommandError, Cx};
use ep_document_contract::{
    AddLinksChecked, CitationMarker, ClearLinkOverride, Contents, DocObject, Equation,
    EquationRequest, FileOnly, FormulaDrawn, Furniture, FurnitureLine, KnownEquation,
    KnownEquations, Link, LinkOverride, LinkReview, LinkTo, Mention, MentionKind, Missing,
    ModelInfo, ObjectKind, ObjectRef, ObjectsRequest, Ocred, OverrideKind, PageCitations,
    PageColors, PageObjects, PageText, Preparation, PrepareRequest, ReadEquations, Reference,
    ReferenceFix, RegionHit, RegionRequest, SetLinkOverrides, SetReferenceFixes, Stage, StageState,
    StageStatus, Table, TableRequest, TextSource, errors, intel_errors, intel_events,
};
use ep_document_core::intel::formula::FormulaModel;
use ep_document_core::intel::headings::{self, Heading};
use ep_document_core::intel::ocr::OcrEngine;
use ep_document_core::intel::{
    self as core, LayoutModel, Line, facing, furniture, layout, mentions, references, tables,
};
use ep_document_core::pdf::{Bitmap, PageGeom};
use ep_types::{BlobRef, Hash, MediaType, PageRect};
use serde_json::json;

use crate::corrections::Kind;
use crate::kept::{self, PageMarkers};
use crate::models::{self, LAYOUT, Lazy};
use crate::{Document, ReadPage, backend_err, blocking, png};

/// Version of the rules that shape objects; bump to recompute cached objects.
pub(crate) const INTEL_IMPL: &str = "intel-10";
/// Width the page is rendered at for the layout model.
const LAYOUT_RENDER_W: u32 = 800;
/// A page with fewer characters than this has no usable text layer.
const MIN_CHARS: usize = 20;
/// The text recognition engine, in the names of cached pages.
pub(crate) const OCR: &str = "ppocr";

/// The paper-wide analysis: every page's text and lines, headings, reference list.
pub(crate) struct Analysis {
    pub(crate) pages: Vec<Arc<PageText>>,
    /// Where each page's text came from.
    pub(crate) sources: Vec<TextSource>,
    /// Lines of each page without page furniture.
    pub(crate) lines: Vec<Vec<Line>>,
    /// The furniture that was left out.
    pub(crate) furniture: Vec<FurnitureLine>,
    pub(crate) heads: Vec<Heading>,
    refs: Vec<Reference>,
    image_only: Vec<u32>,
    /// Citation markers of the pages asked for so far (they go with the text they come from).
    markers: Vec<PageMarkers>,
}

impl Analysis {
    /// About how much memory it takes, its pages with it.
    fn weight(&self) -> usize {
        let line = |l: &Line| std::mem::size_of::<Line>() + l.text.len();
        self.pages.iter().map(|p| kept::weight(p)).sum::<usize>()
            + self.lines.iter().flatten().map(line).sum::<usize>()
    }
}

/// Mention kinds and object kinds share these keys for looking a number up.
fn target_key(kind: MentionKind, word: &str) -> Option<&'static str> {
    Some(match kind {
        MentionKind::Figure => "figure",
        MentionKind::Table => "table",
        MentionKind::Equation => "equation",
        MentionKind::Section => "section",
        MentionKind::Appendix => "appendix",
        MentionKind::Algorithm => "algorithm",
        MentionKind::Statement => statement_word(word)?,
        MentionKind::Supplementary => return None,
    })
}

/// "Theorem", "Thm.", "Lemmas" → "theorem", "lemma" (a theorem 1 and a lemma 1 are two things).
fn statement_word(word: &str) -> Option<&'static str> {
    let w = word.split_whitespace().last().unwrap_or("").to_lowercase();
    Some(if w.starts_with("theorem") || w.starts_with("thm") {
        "theorem"
    } else if w.starts_with("lemma") {
        "lemma"
    } else if w.starts_with("def") {
        "definition"
    } else if w.starts_with("prop") {
        "proposition"
    } else if w.starts_with("corollar") {
        "corollary"
    } else if w.starts_with("box") {
        "box"
    } else {
        return None;
    })
}

/// "A.1" and "A1" are one number.
fn number_key(n: &str) -> String {
    let n = n.trim().trim_matches(['(', ')']);
    match n.char_indices().nth(1) {
        Some((i, '.')) if n.starts_with(|c: char| c.is_ascii_alphabetic()) => {
            format!("{}{}", &n[..i], &n[i + 1..])
        }
        _ => n.to_string(),
    }
}

/// Page-model state of the engine.
#[derive(Default)]
pub(crate) struct Models {
    dirs: Vec<PathBuf>,
    layout: Option<Arc<Lazy<dyn LayoutModel>>>,
    pub(crate) formula: Option<Arc<Lazy<dyn FormulaModel>>>,
}

static RUNTIME: OnceLock<Result<ep_document_adapter_onnx::Runtime, String>> = OnceLock::new();

fn runtime() -> Result<&'static ep_document_adapter_onnx::Runtime, String> {
    RUNTIME
        .get_or_init(|| {
            let lib = models::find_onnxruntime()
                .ok_or_else(|| "ONNX Runtime is not installed".to_string())?;
            ep_document_adapter_onnx::Runtime::load(&lib)
        })
        .as_ref()
        .map_err(Clone::clone)
}

fn no_object(what: impl std::fmt::Display) -> CommandError {
    CommandError::failed(intel_errors::NO_OBJECT, what)
}

fn crop(bmp: &Bitmap, x0: u32, y0: u32, x1: u32, y1: u32) -> Bitmap {
    let (x1, y1) = (x1.min(bmp.width), y1.min(bmp.height));
    let (w, h) = (x1.saturating_sub(x0).max(1), y1.saturating_sub(y0).max(1));
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in y0..y0 + h {
        let row = ((y.min(bmp.height - 1) * bmp.width + x0) * 4) as usize;
        let end = (row + (w * 4) as usize).min(bmp.rgba.len());
        rgba.extend_from_slice(&bmp.rgba[row..end]);
    }
    rgba.resize((w * h * 4) as usize, 255);
    Bitmap {
        width: w,
        height: h,
        rgba,
    }
}

impl Document {
    /// Folders that hold page models (the app's bundled ones first, then downloaded ones): the
    /// layout model, PP-OCR text recognition and the formula model. Each is loaded when a page
    /// first needs it. Hosts call this at start-up and again after a model was removed.
    pub fn use_page_models(&self, dirs: &[PathBuf]) {
        let mut m = self.models.write();
        m.dirs = dirs.to_vec();
        let files = models::find_all(&[LAYOUT], dirs);
        m.layout = models::renewed(m.layout.take(), LAYOUT.id, files, |f| {
            Ok(Arc::new(runtime()?.layout(&f[0])?))
        });
        let formula = [
            models::FORMULA_RESIZER,
            models::FORMULA_ENCODER,
            models::FORMULA_DECODER,
            models::FORMULA_TOKENIZER,
        ];
        let files = models::find_all(&formula, dirs);
        m.formula = models::renewed(m.formula.take(), models::FORMULA_ENCODER.id, files, |f| {
            Ok(Arc::new(runtime()?.latex_ocr(&f[0], &f[1], &f[2], &f[3])?))
        });
        drop(m);
        let recognition = [models::OCR_DET, models::OCR_REC, models::OCR_DICT];
        let files = models::find_all(&recognition, dirs);
        let mut ocr = self.ocr.write();
        let now = ocr.take();
        *ocr = if files.is_some() {
            models::renewed(now, OCR, files, |f| {
                Ok(Arc::new(runtime()?.ppocr(&f[0], &f[1], &f[2])?))
            })
        } else {
            now.filter(|m| m.needs_no_files())
        };
    }

    /// [`Self::use_page_models`], and load every model found there now (after a download, to say
    /// whether it works).
    ///
    /// # Errors
    /// ONNX Runtime or a present model could not be loaded (the engine keeps working without).
    pub fn load_page_models(&self, dirs: &[PathBuf]) -> Result<(), String> {
        self.use_page_models(dirs);
        let (layout, formula) = {
            let m = self.models.read();
            (m.layout.clone(), m.formula.clone())
        };
        let ocr = self.ocr.read().clone();
        if let Some(m) = layout {
            m.get()?;
        }
        if let Some(m) = ocr {
            m.get()?;
        }
        if let Some(m) = formula {
            m.get()?;
        }
        Ok(())
    }

    /// Find figures and tables with this model; `load` is called once, when a page first needs it.
    pub fn use_layout_model(
        &self,
        load: impl Fn() -> Result<Arc<dyn LayoutModel>, String> + Send + Sync + 'static,
    ) {
        self.models.write().layout = Some(Lazy::new(LAYOUT.id, Vec::new(), load));
    }

    /// Loads the model when it was not yet, so ask only when there is work for it.
    pub(crate) fn formula_model(&self) -> Option<Arc<dyn FormulaModel>> {
        let m = self.models.read().formula.clone();
        m?.get().ok()
    }

    /// Whether equations can be read, and by which model: nothing is loaded for the answer.
    pub(crate) fn formula_id(&self) -> Option<&'static str> {
        let m = self.models.read().formula.clone()?;
        m.problem().is_none().then(|| m.id())
    }

    /// Loads the engine when it was not yet, so ask only when there is a page to recognise.
    fn ocr_engine(&self) -> Option<Arc<dyn OcrEngine>> {
        let m = self.ocr.read().clone();
        m?.get().ok()
    }

    /// The equation's printed number, as a box, when it sits at the right or left end of the
    /// formula (it is not part of the formula the model reads).
    fn number_box(pt: &PageText, o: &DocObject) -> Option<PageRect> {
        let label = o.label.as_deref()?;
        let chars: Vec<char> = pt.text.chars().collect();
        let want: Vec<char> = label.chars().collect();
        let mid = f32::midpoint(o.rect.x0, o.rect.x1);
        (0..chars.len().saturating_sub(want.len() - 1))
            .filter(|&i| chars[i..i + want.len()] == want[..])
            .filter_map(|i| {
                pt.boxes[i..i + want.len()]
                    .iter()
                    .flatten()
                    .map(|b| PageRect {
                        page: o.rect.page,
                        x0: b[0],
                        y0: b[1],
                        x1: b[2],
                        y1: b[3],
                    })
                    .reduce(|a, b| a.union(&b))
            })
            .find(|b| {
                (b.x0 >= mid || b.x0 <= o.rect.x0 + 4.0)
                    && b.x1 <= o.rect.x1 + 2.0
                    && b.y0 >= o.rect.y0 - 2.0
                    && b.y1 <= o.rect.y1 + 2.0
            })
    }

    /// The box of an equation without its printed number.
    pub(crate) fn without_number(pt: &PageText, o: &DocObject) -> PageRect {
        let mut r = o.rect;
        if let Some(n) = Self::number_box(pt, o) {
            if n.x0 > r.x0 + 4.0 {
                r.x1 = r.x1.min(n.x0 - 5.0);
            } else {
                r.x0 = r.x0.max(n.x1 + 5.0);
            }
        }
        r
    }

    /// The model specs (hosts download from these).
    #[must_use]
    pub fn model_specs() -> &'static [models::ModelSpec] {
        models::ALL
    }

    fn ocr_key(hash: &Hash, page: u32, engine: &str) -> Hash {
        cache_key(
            "document.ocr_text",
            INTEL_IMPL,
            &json!({ "file": hash, "page": page, "engine": engine }),
        )
    }

    /// The OCR text of a page, when it was recognised before.
    pub(crate) fn cached_ocr(&self, hash: &Hash, page: u32) -> Option<PageText> {
        let (_, index) = self.renders.as_ref()?;
        [OCR].iter().find_map(|e| {
            index
                .get(&Self::ocr_key(hash, page, e))
                .and_then(|v| serde_json::from_value(v).ok())
        })
    }

    /// The text of a page: the PDF's own, or for a scanned page the recognised text.
    pub(crate) fn page_text_of(
        &self,
        hash: &Hash,
        path: &Path,
        geom: &PageGeom,
        idx: u32,
    ) -> Result<PageText, CommandError> {
        Ok((*self.read_page(hash, path, geom, idx)?.0).clone())
    }

    /// The text of a page and where it came from, read once and kept. Whether a page is scanned
    /// is judged by the PDF's own text layer, whatever stands in for it, so every reading of a
    /// file answers the same.
    pub(crate) fn read_page(
        &self,
        hash: &Hash,
        path: &Path,
        geom: &PageGeom,
        idx: u32,
    ) -> Result<ReadPage, CommandError> {
        if let Some(t) = self.kept_page(hash, idx) {
            return Ok(t);
        }
        let place = (*hash, idx, ep_document_core::pdf::is_background());
        let turn = self.reading.lock().entry(place).or_default().clone();
        let read = {
            let _one = turn.lock();
            match self.kept_page(hash, idx) {
                Some(t) => Ok(t),
                None => self.read_anew(hash, path, geom, idx),
            }
        };
        self.reading.lock().remove(&place);
        read
    }

    /// A page's text that is in memory.
    fn kept_page(&self, hash: &Hash, idx: u32) -> Option<ReadPage> {
        if let Some(t) = self.texts.lock().get(&(*hash, idx)) {
            return Some(t);
        }
        // A long book does not fit there, and its analysis holds every page. (A page unread then
        // may have been recognised since.)
        let a = self.analyses.lock().get(hash)?;
        let source = *a.sources.get(idx as usize)?;
        (source != TextSource::Unread).then(|| (a.pages[idx as usize].clone(), source))
    }

    fn read_anew(
        &self,
        hash: &Hash,
        path: &Path,
        geom: &PageGeom,
        idx: u32,
    ) -> Result<ReadPage, CommandError> {
        let raw = self.backend()?.chars(path, idx).map_err(backend_err)?;
        let pt = ep_document_core::pdf::page_text(idx + 1, geom, &raw);
        let read = if pt.text.chars().filter(|c| !c.is_whitespace()).count() >= MIN_CHARS {
            (Arc::new(pt), TextSource::Pdf)
        } else {
            match self.cached_ocr(hash, idx + 1) {
                Some(o) => (Arc::new(o), TextSource::Ocr),
                None => (Arc::new(pt), TextSource::Unread),
            }
        };
        self.keep_text(*hash, idx, read.clone());
        Ok(read)
    }

    /// Remember a page's text for the other users of it.
    fn keep_text(&self, hash: Hash, idx: u32, read: ReadPage) {
        let mut texts = self.texts.lock();
        // A reading that began before the page was recognised must not take its text away.
        if read.1 == TextSource::Unread
            && texts
                .get(&(hash, idx))
                .is_some_and(|k| k.1 == TextSource::Ocr)
        {
            return;
        }
        let bytes = kept::weight(&read.0);
        texts.put((hash, idx), read, bytes);
    }

    /// Forget what was derived from a file's text: it changed (OCR).
    pub(crate) fn text_changed(&self, hash: &Hash) {
        self.analyses.lock().retain(|h| h != hash);
        self.indexes.lock().retain(|(h, _)| h != hash);
    }

    /// Whether scanned pages can be recognised, as far as is known: nothing is loaded.
    fn has_ocr(&self) -> bool {
        let m = self.ocr.read().clone();
        m.is_some_and(|m| m.problem().is_none())
    }

    /// Recognise one scanned page and keep its text.
    fn ocr_page(
        &self,
        file: &BlobRef,
        path: &Path,
        g: &[PageGeom],
        page: u32,
    ) -> Result<PageText, CommandError> {
        if let Some(t) = self.cached_ocr(&file.hash, page) {
            let idx = Self::page_index(g, page)?;
            self.keep_text(file.hash, idx, (Arc::new(t.clone()), TextSource::Ocr));
            return Ok(t);
        }
        let engine = self.ocr_engine().ok_or_else(|| {
            let why = "the text recognition models are not downloaded or cannot be loaded";
            CommandError::failed("ocr", why)
        })?;
        let idx = Self::page_index(g, page)?;
        let size = g[idx as usize].size();
        // About 216 dpi, within what the engine accepts.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let width = ((size.width * 3.0) as u32).clamp(600, 2600);
        let bmp = self
            .backend()?
            .render(path, idx, width)
            .map_err(backend_err)?;
        let lines = engine
            .recognize(&bmp)
            .map_err(|e| CommandError::failed("ocr", e))?;
        let pt = ep_document_core::intel::ocr::page_text(page, size.width, size.height, &lines);
        if let Some((_, index)) = self.renders.as_ref() {
            let _ = index.put(
                &Self::ocr_key(&file.hash, page, engine.id()),
                &serde_json::to_value(&pt).unwrap_or_default(),
            );
        }
        self.keep_text(file.hash, idx, (Arc::new(pt.clone()), TextSource::Ocr));
        Ok(pt)
    }

    /// Loads the model when it was not yet, so ask only when there is a page for it.
    fn layout_model(&self) -> Option<Arc<dyn LayoutModel>> {
        let m = self.models.read().layout.clone();
        m?.get().ok()
    }

    /// Whether there is a layout model that can be used, as far as is known: nothing is loaded.
    fn has_layout_model(&self) -> bool {
        let m = self.models.read().layout.clone();
        m.is_some_and(|m| m.problem().is_none())
    }

    /// The paper-wide analysis of a file (cached in memory). It reads every page, so it runs
    /// once per file however many commands ask for it at the same time, as background work
    /// (review 2026-11-15, R2): the page in view is drawn and its text shown first.
    pub(crate) fn analysis(
        &self,
        file: &BlobRef,
        path: &Path,
    ) -> Result<Arc<Analysis>, CommandError> {
        self.analysis_until(file, path, &|| false)
    }

    /// [`Self::analysis`], given up (nothing kept but the pages read) once `cancelled` says so.
    pub(crate) fn analysis_until(
        &self,
        file: &BlobRef,
        path: &Path,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Arc<Analysis>, CommandError> {
        if let Some(a) = self.analyses.lock().get(&file.hash) {
            return Ok(a);
        }
        let gate = self
            .analysing
            .lock()
            .entry(file.hash)
            .or_insert_with(|| Arc::new(parking_lot::Mutex::new(())))
            .clone();
        let _one = gate.lock();
        if let Some(a) = self.analyses.lock().get(&file.hash) {
            return Ok(a);
        }
        let a = ep_document_core::pdf::background(|| self.analyse(file, path, cancelled))?;
        let bytes = a.weight();
        self.analyses.lock().put(file.hash, a.clone(), bytes);
        Ok(a)
    }

    fn analyse(
        &self,
        file: &BlobRef,
        path: &Path,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Arc<Analysis>, CommandError> {
        let (g, _) = self.geoms(file.hash, path)?;
        let mut pages = Vec::with_capacity(g.len());
        let mut sources = Vec::with_capacity(g.len());
        let mut image_only = Vec::new();
        let mut damaged = 0;
        for (i, geom) in g.iter().enumerate() {
            if cancelled() {
                return Err(CommandError::Cancelled);
            }
            let idx = u32::try_from(i).unwrap_or(u32::MAX);
            let (text, source) = match self.read_page(&file.hash, path, geom, idx) {
                // One damaged page does not lose the others. Any other failure may pass, so
                // nothing is made of it.
                Err(CommandError::Failed { kind, message }) if kind == errors::UNREADABLE => {
                    tracing::info!(page = idx + 1, %message, "a page without text");
                    damaged += 1;
                    let empty = ep_document_core::pdf::page_text(idx + 1, geom, &[]);
                    (Arc::new(empty), TextSource::Unread)
                }
                r => r?,
            };
            if source != TextSource::Pdf {
                image_only.push(idx + 1);
            }
            pages.push(text);
            sources.push(source);
        }
        if damaged > 0 && damaged == g.len() {
            return Err(CommandError::failed(
                errors::UNREADABLE,
                "no page of this PDF can be read",
            ));
        }
        let all: Vec<Vec<Line>> = pages.iter().map(|p| core::lines(p)).collect();
        let sizes: Vec<_> = g.iter().map(PageGeom::size).collect();
        let marks = furniture::furniture(&all, &sizes);
        let lines = furniture::without(&all, &marks);
        let furniture: Vec<FurnitureLine> = all
            .iter()
            .zip(&marks)
            .flat_map(|(ls, ms)| ls.iter().zip(ms).filter(|(_, m)| **m))
            .map(|(l, _)| FurnitureLine {
                rect: l.rect,
                start: l.start,
                end: l.end,
                text: l.text.clone(),
            })
            .collect();
        let heads = headings::headings(&lines);
        let refs = references::references(&lines);
        let markers = pages.iter().map(|_| PageMarkers::default()).collect();
        Ok(Arc::new(Analysis {
            pages,
            sources,
            lines,
            furniture,
            heads,
            refs,
            image_only,
            markers,
        }))
    }

    /// Objects found in a page's recognised text are not those found before it was recognised.
    fn objects_key(file: &BlobRef, page: u32, model: &str, recognised: bool) -> Hash {
        let mut input = json!({ "file": file.hash, "page": page, "model": model });
        if recognised {
            input["text"] = json!("ocr");
        }
        cache_key("document.objects", INTEL_IMPL, &input)
    }

    fn cached_objects(&self, file: &BlobRef, page: u32, model: &str) -> Option<PageObjects> {
        let (_, index) = self.renders.as_ref()?;
        let recognised = self.cached_ocr(&file.hash, page).is_some();
        index
            .get(&Self::objects_key(file, page, model, recognised))
            .and_then(|v| serde_json::from_value(v).ok())
    }

    /// Objects of a page as the paper shows them: with the figure whose caption is on the page
    /// beside it.
    fn page_objects(
        &self,
        file: &BlobRef,
        path: &Path,
        page: u32,
        use_model: bool,
    ) -> Result<PageObjects, CommandError> {
        let own = self.found_objects(file, path, page, use_model)?;
        let (g, _) = self.geoms(file.hash, path)?;
        let last = u32::try_from(g.len()).unwrap_or(0);
        let from = page.saturating_sub(facing::REACH).max(1);
        let mut near = Vec::new();
        for p in from..=(page + facing::REACH).min(last) {
            near.push(if p == page {
                own.clone()
            } else {
                self.found_objects(file, path, p, false)?
            });
        }
        let joined = self.joined(file, path, near)?;
        Ok(joined.into_iter().find(|p| p.page == page).unwrap_or(own))
    }

    /// Pages that follow one another, their captions joined with figures on the page beside them.
    fn joined(
        &self,
        file: &BlobRef,
        path: &Path,
        pages: Vec<PageObjects>,
    ) -> Result<Vec<PageObjects>, CommandError> {
        let a = self.analysis(file, path)?;
        let (g, _) = self.geoms(file.hash, path)?;
        let mut out = pages.clone();
        let mut views: Vec<facing::Page> = pages
            .into_iter()
            .map(|p| {
                let i = p.page.saturating_sub(1) as usize;
                facing::Page {
                    size: g[i].size(),
                    lines: &a.lines[i],
                    objects: p.objects,
                }
            })
            .collect();
        facing::join(&mut views);
        for (o, v) in out.iter_mut().zip(views) {
            o.objects = v.objects;
        }
        Ok(out)
    }

    /// Objects found on a page by itself: cached, else computed (with the layout model when
    /// `use_model` and it is loaded; from the text alone otherwise).
    pub(crate) fn found_objects(
        &self,
        file: &BlobRef,
        path: &Path,
        page: u32,
        use_model: bool,
    ) -> Result<PageObjects, CommandError> {
        // A page done with the model is always better than text alone.
        if let Some(o) = self.cached_objects(file, page, LAYOUT.id) {
            return Ok(o);
        }
        let model = if use_model { self.layout_model() } else { None };
        let model_id = if model.is_some() { LAYOUT.id } else { "none" };
        if model.is_none()
            && let Some(o) = self.cached_objects(file, page, "none")
        {
            return Ok(o);
        }
        let mut a = self.analysis(file, path)?;
        let (g, _) = self.geoms(file.hash, path)?;
        let idx = Self::page_index(&g, page)?;
        // The page was recognised since the analysis was made.
        if a.sources[idx as usize] == TextSource::Unread
            && self.cached_ocr(&file.hash, page).is_some()
        {
            self.text_changed(&file.hash);
            a = self.analysis(file, path)?;
        }
        let pt = &a.pages[idx as usize];
        let lines = &a.lines[idx as usize];
        let size = g[idx as usize].size();
        let dets = match &model {
            Some(m) => {
                let bmp = self
                    .backend()?
                    .render(path, idx, LAYOUT_RENDER_W)
                    .map_err(backend_err)?;
                let raw = m
                    .detect(&bmp)
                    .map_err(|e| CommandError::failed("model", e))?;
                core::to_page(page, size.width, size.height, &raw)
            }
            None => Vec::new(),
        };
        let objects = layout::objects(page, size, dets, pt, lines, &a.heads);
        let out = PageObjects {
            page,
            objects,
            detected: model.is_some(),
        };
        if let Some((_, index)) = self.renders.as_ref() {
            let _ = index.put(
                &Self::objects_key(
                    file,
                    page,
                    model_id,
                    a.sources[idx as usize] == TextSource::Ocr,
                ),
                &serde_json::to_value(&out).unwrap_or_default(),
            );
        }
        Ok(out)
    }

    fn preparation_state(&self, file: &BlobRef, a: Option<&Analysis>, pages: u32) -> Preparation {
        let has_model = self.has_layout_model();
        let done_objects = (1..=pages)
            .filter(|&p| self.cached_objects(file, p, LAYOUT.id).is_some())
            .count();
        let all_done = u32::try_from(done_objects).is_ok_and(|d| d == pages);
        let done = |b: bool| {
            if b {
                StageStatus::Done
            } else {
                StageStatus::Pending
            }
        };
        let st = |stage, status, done: usize, note: Option<&str>| StageState {
            stage,
            status,
            done: u32::try_from(done).unwrap_or(0),
            total: pages,
            note: note.map(str::to_string),
        };
        let analysed = a.is_some();
        let image_only = a.map(|a| a.image_only.clone()).unwrap_or_default();
        Preparation {
            file: file.clone(),
            stages: vec![
                st(
                    Stage::Text,
                    done(analysed),
                    if analysed { pages as usize } else { 0 },
                    None,
                ),
                st(
                    Stage::Outline,
                    done(analysed),
                    if analysed { pages as usize } else { 0 },
                    None,
                ),
                if has_model || done_objects > 0 {
                    st(Stage::Objects, done(all_done), done_objects, None)
                } else {
                    st(
                        Stage::Objects,
                        StageStatus::Skipped,
                        0,
                        Some(if self.models.read().layout.is_some() {
                            "The layout model could not be loaded."
                        } else {
                            "The layout model is not downloaded."
                        }),
                    )
                },
                if image_only.is_empty() {
                    st(Stage::Ocr, done(analysed), 0, None)
                } else if !self.has_ocr() {
                    st(
                        Stage::Ocr,
                        StageStatus::Skipped,
                        0,
                        Some("The text recognition models are not downloaded."),
                    )
                } else {
                    let n = image_only
                        .iter()
                        .filter(|&&p| self.cached_ocr(&file.hash, p).is_some())
                        .count();
                    StageState {
                        stage: Stage::Ocr,
                        status: done(n == image_only.len()),
                        done: u32::try_from(n).unwrap_or(0),
                        total: u32::try_from(image_only.len()).unwrap_or(0),
                        note: None,
                    }
                },
                st(
                    Stage::Links,
                    done(analysed),
                    if analysed { pages as usize } else { 0 },
                    None,
                ),
                self.equations_state(file, a.is_some()),
            ],
            image_only_pages: image_only,
        }
    }

    /// Equations stage: how many equations have their LaTeX.
    fn equations_state(&self, file: &BlobRef, analysed: bool) -> StageState {
        if self.formula_id().is_none() {
            return StageState {
                stage: Stage::Equations,
                status: StageStatus::Skipped,
                done: 0,
                total: 0,
                note: Some("The formula model is not downloaded.".into()),
            };
        }
        let eqs = self.cached_equations(file);
        let n = eqs.iter().filter(|o| self.equation_done(file, o)).count();
        StageState {
            stage: Stage::Equations,
            status: if analysed && n == eqs.len() {
                StageStatus::Done
            } else {
                StageStatus::Pending
            },
            done: u32::try_from(n).unwrap_or(0),
            total: u32::try_from(eqs.len()).unwrap_or(0),
            note: None,
        }
    }

    /// Equations of the pages whose objects are already known (no work done here).
    fn cached_equations(&self, file: &BlobRef) -> Vec<DocObject> {
        let Ok(path) = self.path(file) else {
            return Vec::new();
        };
        let Ok((sizes, _)) = self.sizes(file.hash, &path) else {
            return Vec::new();
        };
        let model = if self.has_layout_model() {
            LAYOUT.id
        } else {
            "none"
        };
        (1..=u32::try_from(sizes.len()).unwrap_or(0))
            .filter_map(|p| {
                self.cached_objects(file, p, model)
                    .or_else(|| self.cached_objects(file, p, "none"))
            })
            .flat_map(|po| po.objects)
            .filter(|o| o.kind == ObjectKind::Equation)
            .collect()
    }

    pub(crate) async fn prepare(
        self: Arc<Self>,
        cx: Cx,
        i: PrepareRequest,
    ) -> Result<Preparation, CommandError> {
        let path = self.path(&i.file)?;
        let me = self.clone();
        blocking(move || {
            let (g, _) = me.geoms(i.file.hash, &path)?;
            let pages = u32::try_from(g.len()).unwrap_or(0);
            // One run per file; a second caller gets the state so far.
            let Some(_running) = Preparing::start(&me, i.file.hash) else {
                let a = me.analyses.lock().get(&i.file.hash);
                return Ok(me.preparation_state(&i.file, a.as_deref(), pages));
            };
            // Preparation is background work: the page in view goes first (review R2).
            ep_document_core::pdf::background(|| me.run_preparation(&cx, &i, &path, pages))
        })
        .await
    }

    fn report(&self, cx: &Cx, file: &BlobRef, s: &StageState) {
        cx.progress(s);
        if let Some(bus) = self.bus.lock().upgrade() {
            bus.events().publish(
                intel_events::PREPARING,
                json!({ "file": file, "stage": s }),
                cx.clock.now_ms(),
            );
        }
    }

    #[allow(clippy::too_many_lines)] // one block per stage, in order
    fn run_preparation(
        &self,
        cx: &Cx,
        i: &PrepareRequest,
        path: &Path,
        pages: u32,
    ) -> Result<Preparation, CommandError> {
        let state = |s: Stage, status: StageStatus, done: u32| StageState {
            stage: s,
            status,
            done,
            total: pages,
            note: None,
        };
        self.report(cx, &i.file, &state(Stage::Text, StageStatus::Running, 0));
        let mut a = self.analysis(&i.file, path)?;
        self.report(cx, &i.file, &state(Stage::Text, StageStatus::Done, pages));
        // Scanned pages first get their text (the page in view first), so everything after
        // works on them too.
        let pending: Vec<u32> = a
            .image_only
            .iter()
            .copied()
            .filter(|&p| self.cached_ocr(&i.file.hash, p).is_none())
            .collect();
        if !pending.is_empty() && self.ocr_engine().is_some() {
            let (g, _) = self.geoms(i.file.hash, path)?;
            let total = u32::try_from(a.image_only.len()).unwrap_or(0);
            let mut order: Vec<u32> = i
                .first_pages
                .iter()
                .copied()
                .filter(|p| pending.contains(p))
                .collect();
            order.extend(
                pending
                    .iter()
                    .copied()
                    .filter(|p| !i.first_pages.contains(p)),
            );
            let mut done = total - u32::try_from(pending.len()).unwrap_or(0);
            for p in order {
                if cx.is_cancelled() {
                    break;
                }
                if let Err(e) = self.ocr_page(&i.file, path, &g, p) {
                    tracing::warn!(page = p, error = %e, "OCR failed on a page");
                }
                done += 1;
                let mut s = state(Stage::Ocr, StageStatus::Running, done);
                s.total = total;
                self.report(cx, &i.file, &s);
            }
            // The paper's text changed: analyse again; the search index is rebuilt on next use.
            self.text_changed(&i.file.hash);
            if cx.is_cancelled() {
                return Err(CommandError::Cancelled);
            }
            a = self.analysis(&i.file, path)?;
        }
        self.report(
            cx,
            &i.file,
            &state(Stage::Outline, StageStatus::Done, pages),
        );
        // Objects: pages in view first, then the rest; each page is stored as it finishes.
        let unseen = (1..=pages).any(|p| self.cached_objects(&i.file, p, LAYOUT.id).is_none());
        if unseen && self.layout_model().is_some() {
            let mut order: Vec<u32> = i
                .first_pages
                .iter()
                .copied()
                .filter(|p| *p >= 1 && *p <= pages)
                .collect();
            order.extend((1..=pages).filter(|p| !i.first_pages.contains(p)));
            let mut done = u32::try_from(
                (1..=pages)
                    .filter(|&p| self.cached_objects(&i.file, p, LAYOUT.id).is_some())
                    .count(),
            )
            .unwrap_or(0);
            for p in order {
                if cx.is_cancelled() {
                    return Err(CommandError::Cancelled);
                }
                if self.cached_objects(&i.file, p, LAYOUT.id).is_some() {
                    continue;
                }
                if let Err(e) = self.found_objects(&i.file, path, p, true) {
                    tracing::warn!(page = p, error = %e, "layout failed on a page");
                }
                done += 1;
                if done.is_multiple_of(2) || done == pages {
                    self.report(
                        cx,
                        &i.file,
                        &state(Stage::Objects, StageStatus::Running, done),
                    );
                }
            }
        }
        // Objects, contents and links are ready: say so now, so the panels update at once.
        self.publish_prepared(cx, &self.preparation_state(&i.file, Some(&a), pages));
        // Then equations as LaTeX, last (about a second per formula line), one at a time.
        let mut unread = 0;
        if self.formula_id().is_some() {
            let eqs: Vec<DocObject> = self
                .all_objects(&i.file, path)?
                .into_iter()
                .flat_map(|p| p.objects)
                .filter(|o| o.kind == ObjectKind::Equation)
                .collect();
            let total = u32::try_from(eqs.len()).unwrap_or(0);
            for (k, o) in eqs.iter().enumerate() {
                if cx.is_cancelled() {
                    return Err(CommandError::Cancelled);
                }
                match self.read_equation(&i.file, path, o) {
                    Ok(Some(k)) if k.latex.is_some() => {}
                    Ok(_) => unread += 1,
                    Err(e) => {
                        unread += 1;
                        tracing::warn!(object = %o.id, error = %e, "formula model failed");
                    }
                }
                let mut s = state(
                    Stage::Equations,
                    StageStatus::Running,
                    u32::try_from(k + 1).unwrap_or(0),
                );
                s.total = total;
                self.report(cx, &i.file, &s);
            }
        }
        let mut out = self.preparation_state(&i.file, Some(&a), pages);
        if unread > 0
            && let Some(s) = out.stages.iter_mut().find(|s| s.stage == Stage::Equations)
        {
            s.status = StageStatus::Failed;
            s.note = Some(format!("{unread} equations could not be read as LaTeX."));
        }
        self.publish_prepared(cx, &out);
        Ok(out)
    }

    fn publish_prepared(&self, cx: &Cx, p: &Preparation) {
        if let Some(bus) = self.bus.lock().upgrade() {
            bus.events().publish(
                intel_events::PREPARED,
                serde_json::to_value(p).unwrap_or_default(),
                cx.clock.now_ms(),
            );
        }
    }

    pub(crate) async fn preparation(
        self: Arc<Self>,
        _cx: Cx,
        i: FileOnly,
    ) -> Result<Preparation, CommandError> {
        let path = self.path(&i.file)?;
        let me = self.clone();
        blocking(move || {
            let (g, _) = me.geoms(i.file.hash, &path)?;
            let a = me.analyses.lock().get(&i.file.hash);
            Ok(me.preparation_state(&i.file, a.as_deref(), u32::try_from(g.len()).unwrap_or(0)))
        })
        .await
    }

    pub(crate) async fn objects(
        self: Arc<Self>,
        _cx: Cx,
        i: ObjectsRequest,
    ) -> Result<PageObjects, CommandError> {
        let path = self.path(&i.file)?;
        let me = self.clone();
        blocking(move || me.page_objects(&i.file, &path, i.page, true)).await
    }

    /// Objects of every page: what preparation stored, text alone for the rest (fast).
    pub(crate) fn all_objects(
        &self,
        file: &BlobRef,
        path: &Path,
    ) -> Result<Vec<PageObjects>, CommandError> {
        let (g, _) = self.geoms(file.hash, path)?;
        let found: Result<Vec<_>, _> = (1..=u32::try_from(g.len()).unwrap_or(0))
            .map(|p| self.found_objects(file, path, p, false))
            .collect();
        self.joined(file, path, found?)
    }

    pub(crate) async fn contents(
        self: Arc<Self>,
        _cx: Cx,
        i: FileOnly,
    ) -> Result<Contents, CommandError> {
        let path = self.path(&i.file)?;
        let me = self.clone();
        blocking(move || {
            let a = me.analysis(&i.file, &path)?;
            let all = me.all_objects(&i.file, &path)?;
            let pick = |k: ObjectKind| -> Vec<DocObject> {
                let mut v: Vec<DocObject> = all
                    .iter()
                    .flat_map(|p| p.objects.iter())
                    .filter(|o| o.kind == k && o.label.is_some())
                    .cloned()
                    .collect();
                // Without the model, a caption stands for its figure or table.
                if v.is_empty() && matches!(k, ObjectKind::Figure | ObjectKind::Table) {
                    let prefix = if k == ObjectKind::Figure {
                        "Figure"
                    } else {
                        "Table"
                    };
                    v = all
                        .iter()
                        .flat_map(|p| p.objects.iter())
                        .filter(|o| {
                            o.kind == ObjectKind::Caption
                                && o.label.as_deref().is_some_and(|l| l.starts_with(prefix))
                        })
                        .cloned()
                        .collect();
                }
                // One entry per printed label: the first is the object, later ones continue it
                // (a table across pages) or repeat it (a list of figures).
                let mut seen = std::collections::HashSet::new();
                v.retain(|o| o.label.as_ref().is_none_or(|l| seen.insert(l.clone())));
                v
            };
            Ok(Contents {
                sections: headings::outline(&a.heads),
                figures: pick(ObjectKind::Figure),
                tables: pick(ObjectKind::Table),
                equations: pick(ObjectKind::Equation),
            })
        })
        .await
    }

    /// `document.known_equations`.
    pub(crate) async fn known_equations(
        self: Arc<Self>,
        cx: Cx,
        i: FileOnly,
    ) -> Result<KnownEquations, CommandError> {
        let listed = self.clone().contents(cx, i.clone()).await?.equations;
        let path = self.path(&i.file)?;
        blocking(move || self.known_of(&i.file, &path, listed)).await
    }

    /// Read the first equations of a paper that were not read yet, and tell what is known of them
    /// all. No picture is made of them: drawing the page for each took longer than all else.
    pub(crate) async fn read_equations(
        self: Arc<Self>,
        cx: Cx,
        i: ReadEquations,
    ) -> Result<KnownEquations, CommandError> {
        let file = FileOnly { file: i.file };
        let listed = (self.clone().contents(cx.clone(), file.clone()).await?).equations;
        let path = self.path(&file.file)?;
        blocking(move || {
            // Without the formula model there is nothing to read them with.
            let most = self.formula_id().map_or(0, |_| i.most as usize);
            for o in listed.iter().take(most) {
                if cx.is_cancelled() {
                    return Err(CommandError::Cancelled);
                }
                if let Err(e) = self.read_equation(&file.file, &path, o) {
                    tracing::debug!(error = %e, "an equation was not read");
                }
            }
            self.known_of(&file.file, &path, listed)
        })
        .await
    }

    /// What is known of these equations of a paper.
    fn known_of(
        &self,
        file: &BlobRef,
        path: &Path,
        listed: Vec<DocObject>,
    ) -> Result<KnownEquations, CommandError> {
        let mut named: HashMap<String, u32> = HashMap::new();
        if !listed.is_empty() {
            let a = self.analysis(file, path)?;
            let all = a.pages.iter().flat_map(|p| mentions::mentions(p));
            for m in all.filter(|m| m.kind == MentionKind::Equation) {
                for n in m.numbers {
                    *named.entry(n).or_default() += 1;
                }
            }
        }
        let edits = self.edits(file);
        let confirmed = self.confirmed(file);
        let one = |o: DocObject| {
            let known = edits.known(&o).or_else(|| self.known_equation(file, &o));
            let read = known.is_some();
            let k = known.unwrap_or_default();
            let sure_of = confirmed.of(&o, k.latex.as_deref());
            KnownEquation {
                mentions: o
                    .number
                    .as_ref()
                    .and_then(|n| named.get(n))
                    .copied()
                    .unwrap_or_default(),
                page: o.rect.page,
                doubtful: o.doubtful,
                object: o.id,
                read,
                to_pick: k.to_pick(),
                likely: k.is_likely(),
                half_looked: k.half_looked(),
                latex: k.latex,
                check: k.check,
                looked_by: k.looked_by,
                edited: k.edited,
                confirmed: sure_of.is_some(),
                undrawn: k.undrawn || sure_of.is_some_and(|c| !c.drawn),
            }
        };
        Ok(KnownEquations {
            equations: listed.into_iter().map(one).collect(),
        })
    }

    pub(crate) async fn references(
        self: Arc<Self>,
        _cx: Cx,
        i: FileOnly,
    ) -> Result<Vec<Reference>, CommandError> {
        let path = self.path(&i.file)?;
        let me = self.clone();
        blocking(move || {
            let a = me.analysis(&i.file, &path)?;
            Ok(fixed(&a.refs, &me.reference_fixes_of(&i.file)))
        })
        .await
    }

    #[allow(clippy::too_many_lines)] // find, then name every target, then corrections
    pub(crate) async fn mentions(
        self: Arc<Self>,
        _cx: Cx,
        i: ObjectsRequest,
    ) -> Result<Vec<Mention>, CommandError> {
        let path = self.path(&i.file)?;
        let me = self.clone();
        blocking(move || {
            let a = me.analysis(&i.file, &path)?;
            let pt = a
                .pages
                .get(i.page.saturating_sub(1) as usize)
                .ok_or_else(|| CommandError::failed("bad_page", format!("page {}", i.page)))?;
            let mut found = mentions::mentions(pt);
            if found.is_empty() {
                return Ok(found);
            }
            // Targets: labelled objects of the whole paper, by kind and number.
            let all = me.all_objects(&i.file, &path)?;
            let mut targets: HashMap<(&'static str, String), ObjectRef> = HashMap::new();
            let mut captions: HashMap<(&'static str, String), ObjectRef> = HashMap::new();
            let mut most: HashMap<&'static str, u32> = HashMap::new();
            for po in &all {
                for o in &po.objects {
                    let Some(n) = o.number.clone() else { continue };
                    let label = o.label.as_deref().unwrap_or("");
                    let key = match o.kind {
                        ObjectKind::Figure => "figure",
                        ObjectKind::Table => "table",
                        ObjectKind::Equation => "equation",
                        ObjectKind::Heading if n.starts_with(|c: char| c.is_ascii_uppercase()) => {
                            "appendix"
                        }
                        ObjectKind::Heading => "section",
                        ObjectKind::Code => "algorithm",
                        ObjectKind::Statement => match statement_word(label) {
                            Some(w) => w,
                            None => continue,
                        },
                        ObjectKind::Caption => {
                            let k = if label.starts_with("Table") {
                                "table"
                            } else {
                                "figure"
                            };
                            captions.entry((k, number_key(&n))).or_insert(ObjectRef {
                                page: po.page,
                                id: o.id.clone(),
                            });
                            continue;
                        }
                        _ => continue,
                    };
                    if let Ok(v) = n.parse::<u32>() {
                        let m = most.entry(key).or_insert(0);
                        *m = (*m).max(v);
                    }
                    targets.entry((key, number_key(&n))).or_insert(ObjectRef {
                        page: po.page,
                        id: o.id.clone(),
                    });
                }
            }
            // A paper that numbers with hyphens ("Figure 4-2") is read again that way.
            let hyphenated: Vec<MentionKind> = [
                (MentionKind::Figure, "figure"),
                (MentionKind::Table, "table"),
                (MentionKind::Equation, "equation"),
            ]
            .into_iter()
            .filter(|(_, key)| {
                targets
                    .keys()
                    .chain(captions.keys())
                    .any(|(k, n)| k == key && n.contains('-'))
            })
            .map(|(kind, _)| kind)
            .collect();
            if !hyphenated.is_empty() {
                found = mentions::mentions_numbered(pt, &hyphenated);
            }
            // Running heads and feet mention nothing.
            found.retain(|m| !in_furniture(&a.furniture, &m.quads));
            // A caption's own label is not a mention ("Fig. 1 Global marginal …" in Nature).
            let own: Vec<(PageRect, String)> = all
                .iter()
                .filter(|po| po.page == i.page)
                .flat_map(|po| &po.objects)
                .filter_map(|o| {
                    let rect = match o.kind {
                        ObjectKind::Caption => o.rect,
                        _ => o.caption_rect?,
                    };
                    Some((rect, number_key(o.number.as_deref()?)))
                })
                .collect();
            found.retain(|m| {
                let Some(q) = m.quads.first().map(ep_types::PageQuad::bounds) else {
                    return true;
                };
                !own.iter().any(|(r, n)| {
                    q.x0 >= r.x0 - 2.0
                        && q.y0 >= r.y0 - 2.0
                        && q.y0 <= r.y0 + q.height() * 1.5
                        && q.x0 <= r.x0 + 4.0
                        && m.numbers.first().map(|x| number_key(x)) == Some(n.clone())
                })
            });
            // Without the layout model a caption stands for its figure or table.
            for (k, v) in captions {
                if let Ok(n) = k.1.parse::<u32>() {
                    let m = most.entry(k.0).or_insert(0);
                    *m = (*m).max(n);
                }
                targets.entry(k).or_insert(v);
            }
            for m in &mut found {
                let key = target_key(m.kind, &m.word);
                for t in &mut m.targets {
                    // Extended Data is printed in some PDFs and not in others.
                    if let Some(key) = key
                        && t.number.starts_with("ED")
                        && let Some(o) = targets.get(&(key, t.number.clone()))
                    {
                        t.object = Some(o.clone());
                        t.missing = None;
                        continue;
                    }
                    if t.missing.is_some() {
                        continue;
                    }
                    let Some(key) = key else { continue };
                    t.object = targets.get(&(key, number_key(&t.number))).cloned();
                    if t.object.is_none()
                        && let (Ok(n), Some(&max)) = (t.number.parse::<u32>(), most.get(key))
                        && matches!(key, "figure" | "table")
                        && max > 0
                        && n > max
                    {
                        t.missing = Some(Missing::NotInPaper);
                    }
                }
                m.target = m.targets.iter().find_map(|t| t.object.clone());
            }
            let overrides = me.overrides(&i.file);
            apply_mention_overrides(i.page, &mut found, &overrides);
            Ok(found)
        })
        .await
    }

    pub(crate) async fn citation_markers(
        self: Arc<Self>,
        _cx: Cx,
        i: ObjectsRequest,
    ) -> Result<Vec<CitationMarker>, CommandError> {
        let path = self.path(&i.file)?;
        let me = self.clone();
        blocking(move || {
            let a = me.analysis(&i.file, &path)?;
            let fixes = me.reference_fixes_of(&i.file);
            let mut found = me.markers(&i.file, &path, &a, i.page, &fixes)?;
            apply_marker_overrides(i.page, &mut found, &me.overrides(&i.file));
            Ok(found)
        })
        .await
    }

    pub(crate) async fn paper_markers(
        self: Arc<Self>,
        cx: Cx,
        i: FileOnly,
    ) -> Result<Vec<PageCitations>, CommandError> {
        let path = self.path(&i.file)?;
        let me = self.clone();
        blocking(move || {
            ep_document_core::pdf::background(|| {
                let a = me.analysis_until(&i.file, &path, &|| cx.is_cancelled())?;
                let fixes = me.reference_fixes_of(&i.file);
                let overrides = me.overrides(&i.file);
                a.pages
                    .iter()
                    .map(|p| {
                        if cx.is_cancelled() {
                            return Err(CommandError::Cancelled);
                        }
                        let mut markers = me.markers(&i.file, &path, &a, p.page, &fixes)?;
                        apply_marker_overrides(p.page, &mut markers, &overrides);
                        Ok(PageCitations {
                            page: p.page,
                            markers,
                        })
                    })
                    .collect()
            })
        })
        .await
    }

    /// The citation markers of a page as the rules find them with these reference fields, looked
    /// for once and kept with the analysis.
    fn markers(
        &self,
        file: &BlobRef,
        path: &Path,
        a: &Analysis,
        page: u32,
        fixes: &[ReferenceFix],
    ) -> Result<Vec<CitationMarker>, CommandError> {
        let idx = page.wrapping_sub(1) as usize;
        let (Some(pt), Some(place)) = (a.pages.get(idx), a.markers.get(idx)) else {
            return Err(CommandError::failed("bad_page", format!("page {page}")));
        };
        let mut known = place.0.lock();
        if let Some((with, found)) = known.as_ref()
            && with == fixes
        {
            return Ok(found.clone());
        }
        let refs = fixed(&a.refs, fixes);
        let mut found = mentions::citation_markers(pt, &refs);
        // Links that cannot be read now may be next time: nothing is kept without them.
        if let Ok(links) = self.page_links(file, path, pt.page) {
            mentions::add_link_markers(pt, &links, &refs, &mut found);
            *known = Some((fixes.to_vec(), found.clone()));
        }
        Ok(found)
    }

    /// The PDF's own links of one page.
    fn page_links(
        &self,
        file: &BlobRef,
        path: &Path,
        page: u32,
    ) -> Result<Vec<Link>, CommandError> {
        let (g, _) = self.geoms(file.hash, path)?;
        let idx = Self::page_index(&g, page)?;
        let raw = self.backend()?.links(path, idx).map_err(backend_err)?;
        Ok(raw
            .iter()
            .map(|l| Link {
                rect: g[idx as usize].rect(page, l.rect),
                target: ep_document_core::pdf::target_with(&l.dest, |t| g.get(t as usize).copied()),
            })
            .collect())
    }

    /// A region of a page as a PNG in the render cache, about `width_px` wide.
    #[allow(clippy::cast_precision_loss, clippy::many_single_char_names)] // pixel sizes are small; geometry names
    fn region_image(
        &self,
        path: &Path,
        g: &[PageGeom],
        page: u32,
        r: &PageRect,
        width_px: u32,
        colors: Option<&PageColors>,
    ) -> Result<BlobRef, CommandError> {
        let (store, _) = self.renders.as_ref().ok_or_else(|| {
            CommandError::failed(errors::UNREADABLE, "no render cache configured")
        })?;
        let idx = Self::page_index(g, page)?;
        let size = g[idx as usize].size();
        let scale = (width_px.clamp(64, 2400) as f32 / r.width().max(1.0))
            .min(8192.0 / size.width.max(1.0));
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // positive, bounded
        let page_w = (size.width * scale).round() as u32;
        let bmp = self
            .backend()?
            .render(path, idx, page_w)
            .map_err(backend_err)?;
        let s = bmp.width as f32 / size.width.max(1.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let px = |v: f32| (v * s).max(0.0).round() as u32;
        let mut part = crop(&bmp, px(r.x0), px(r.y0), px(r.x1), px(r.y1));
        if let Some(c) = colors {
            ep_document_core::pdf::on_paper(&mut part.rgba, &c.background, c.foreground.as_deref());
        }
        let bytes = png(part.width, part.height, &part.rgba)?;
        store
            .put(&bytes[..], MediaType("image/png".into()))
            .map_err(|e| CommandError::failed("render", e))
    }

    #[allow(clippy::many_single_char_names)] // i, g, p, o, r: request, geometry, point, object, rect
    pub(crate) async fn region(
        self: Arc<Self>,
        _cx: Cx,
        i: RegionRequest,
    ) -> Result<RegionHit, CommandError> {
        let path = self.path(&i.file)?;
        let me = self.clone();
        blocking(move || {
            let (g, _) = me.geoms(i.file.hash, &path)?;
            let objs = me.page_objects(&i.file, &path, i.page, true)?;
            let (object, rect) = match (&i.point, &i.rect) {
                (Some(p), _) => {
                    let o = layout::at_point(&objs.objects, p.x, p.y)
                        .cloned()
                        .ok_or_else(|| no_object("nothing here"))?;
                    let r = o.rect;
                    (Some(o), r)
                }
                (None, Some(r)) if i.exact => {
                    let o = objs
                        .objects
                        .iter()
                        .filter(|o| core::iou(&o.rect, r) > 0.9)
                        .max_by(|a, b| core::iou(&a.rect, r).total_cmp(&core::iou(&b.rect, r)))
                        .cloned();
                    (o, PageRect { page: i.page, ..*r })
                }
                (None, Some(r)) => {
                    let o = layout::best_cover(&objs.objects, r).cloned();
                    // Snap to the object when the drag nearly covers it.
                    let rect = o.as_ref().map_or(*r, |o| o.rect);
                    (
                        o,
                        PageRect {
                            page: i.page,
                            ..rect
                        },
                    )
                }
                (None, None) => {
                    return Err(CommandError::InvalidInput {
                        message: "give a point or a rectangle".into(),
                    });
                }
            };
            let a = me.analysis(&i.file, &path)?;
            let text = core::text_in(&a.pages[(i.page - 1) as usize], &rect);
            let image = me.region_image(
                &path,
                &g,
                i.page,
                &rect,
                i.width_px.unwrap_or(800),
                i.colors.as_ref(),
            )?;
            Ok(RegionHit {
                object,
                rect,
                image,
                text,
            })
        })
        .await
    }

    pub(crate) fn find_object(
        &self,
        file: &BlobRef,
        path: &Path,
        r: &ObjectRef,
    ) -> Result<DocObject, CommandError> {
        self.page_objects(file, path, r.page, true)?
            .objects
            .into_iter()
            .find(|o| o.id == r.id)
            .ok_or_else(|| no_object(format!("object {} on page {}", r.id, r.page)))
    }

    pub(crate) async fn equation(
        self: Arc<Self>,
        _cx: Cx,
        i: EquationRequest,
    ) -> Result<Equation, CommandError> {
        let path = self.path(&i.file)?;
        let me = self.clone();
        blocking(move || {
            let object = match (&i.object, &i.number) {
                (Some(r), _) => me.find_object(&i.file, &path, r)?,
                (None, Some(n)) => {
                    let n = n.trim().trim_matches(['(', ')']);
                    me.all_objects(&i.file, &path)?
                        .into_iter()
                        .flat_map(|p| p.objects)
                        .find(|o| o.kind == ObjectKind::Equation && o.number.as_deref() == Some(n))
                        .ok_or_else(|| no_object(format!("equation ({n})")))?
                }
                (None, None) => {
                    return Err(CommandError::InvalidInput {
                        message: "give an object or a number".into(),
                    });
                }
            };
            let known = me.read_equation(&i.file, &path, &object)?;
            me.equation_of(&i.file, &path, object, known)
        })
        .await
    }

    /// The answer about one equation: its picture, its text and what is known of its LaTeX.
    pub(crate) fn equation_of(
        &self,
        file: &BlobRef,
        path: &Path,
        object: DocObject,
        known: Option<crate::equations::Known>,
    ) -> Result<Equation, CommandError> {
        let (g, _) = self.geoms(file.hash, path)?;
        let page = object.rect.page;
        let a = self.analysis(file, path)?;
        let pt = &a.pages[(page - 1) as usize];
        // The picture is the formula without its number.
        let rect = Self::without_number(pt, &object);
        let image = self.region_image(path, &g, page, &rect, 900, None)?;
        let text = layout::clean_math_text(&core::text_in(pt, &object.rect));
        let known = known.unwrap_or_default();
        let confirmed = self.is_confirmed(file, &object, Some(&known));
        let (likely, half_looked) = (known.is_likely(), known.half_looked());
        let latex = known.latex;
        let note = latex.is_none().then(|| {
                if self.formula_id().is_some() {
                    "This formula could not be read as LaTeX.".to_string()
                } else {
                    "Equations are shown as LaTeX once the formula model is downloaded (Settings → Page models).".to_string()
                }
            });
        Ok(Equation {
            object,
            page,
            latex,
            note,
            image,
            text,
            check: known.check,
            why: known.why,
            corrected: known.corrected,
            looked_by: known.looked_by,
            other: known.other,
            picked: known.picked,
            likely,
            half_looked,
            edited: known.edited,
            confirmed,
        })
    }

    /// The window's drawing of a formula that is being checked, or its word that it can draw.
    #[allow(clippy::unused_async, clippy::unused_async_trait_impl)] // a command
    pub(crate) async fn formula_drawn(
        self: Arc<Self>,
        _cx: Cx,
        i: FormulaDrawn,
    ) -> Result<(), CommandError> {
        self.board.answer(i);
        Ok(())
    }

    pub(crate) async fn table(
        self: Arc<Self>,
        _cx: Cx,
        i: TableRequest,
    ) -> Result<Table, CommandError> {
        let path = self.path(&i.file)?;
        let me = self.clone();
        blocking(move || {
            let object = me.find_object(&i.file, &path, &i.object)?;
            if object.kind != ObjectKind::Table {
                return Err(no_object(format!("{} is not a table", object.id)));
            }
            let a = me.analysis(&i.file, &path)?;
            Ok(tables::table(
                &a.pages[(object.rect.page - 1) as usize],
                &object,
            ))
        })
        .await
    }

    pub(crate) async fn ocr(self: Arc<Self>, cx: Cx, i: FileOnly) -> Result<Ocred, CommandError> {
        let path = self.path(&i.file)?;
        let me = self.clone();
        blocking(move || {
            let (g, _) = me.geoms(i.file.hash, &path)?;
            let a = me.analysis(&i.file, &path)?;
            let mut layers = Vec::new();
            let mut pages = Vec::new();
            let mut words = 0u32;
            for &p in &a.image_only {
                if cx.is_cancelled() {
                    return Err(CommandError::Cancelled);
                }
                let pt = me.ocr_page(&i.file, &path, &g, p)?;
                if pt.words.is_empty() {
                    continue;
                }
                words += u32::try_from(pt.words.len()).unwrap_or(0);
                layers.push((
                    p - 1,
                    ep_document_core::intel::ocr::text_layer(&g[(p - 1) as usize], &pt, "EPocr"),
                ));
                pages.push(p);
            }
            // Pages recognised just now: what was derived from their text is made again.
            if a.sources.contains(&TextSource::Unread) {
                me.text_changed(&i.file.hash);
            }
            if layers.is_empty() {
                return Err(no_object("no scanned page with recognisable text"));
            }
            let mut bytes = Vec::new();
            ep_document_adapter_lopdf::write_text_layer(&path, &layers, "EPocr", &mut bytes)
                .map_err(|e| CommandError::failed("write_failed", e))?;
            let file = me
                .blobs
                .put(&bytes, MediaType::pdf())
                .map_err(|e| CommandError::failed("write_failed", e))?;
            Ok(Ocred { file, pages, words })
        })
        .await
    }

    pub(crate) async fn furniture(
        self: Arc<Self>,
        _cx: Cx,
        i: FileOnly,
    ) -> Result<Furniture, CommandError> {
        let path = self.path(&i.file)?;
        let me = self.clone();
        blocking(move || {
            let a = me.analysis(&i.file, &path)?;
            // Pictures that are not the paper's: logos and pictures in running heads.
            let images = me
                .all_objects(&i.file, &path)
                .unwrap_or_default()
                .iter()
                .flat_map(|po| &po.objects)
                .filter(|o| o.kind == ObjectKind::PageFurniture)
                .map(|o| o.rect)
                .collect();
            Ok(Furniture {
                lines: a.furniture.clone(),
                images,
            })
        })
        .await
    }

    /// Fields of reference entries read by the language model; none when they cannot be read.
    pub(crate) fn reference_fixes_of(&self, file: &BlobRef) -> Vec<ReferenceFix> {
        self.corrections(file, Kind::References)
            .inspect_err(|e| tracing::warn!(error = %e, "reference corrections unreadable"))
            .unwrap_or_default()
    }

    /// Corrections of links made with the language model; none when they cannot be read.
    pub(crate) fn overrides(&self, file: &BlobRef) -> Vec<LinkOverride> {
        self.corrections(file, Kind::Links)
            .inspect_err(|e| tracing::warn!(error = %e, "link corrections unreadable"))
            .unwrap_or_default()
    }

    pub(crate) async fn reference_fixes(
        self: Arc<Self>,
        _cx: Cx,
        i: FileOnly,
    ) -> Result<Vec<ReferenceFix>, CommandError> {
        blocking(move || self.corrections(&i.file, Kind::References)).await
    }

    pub(crate) async fn set_reference_fixes(
        self: Arc<Self>,
        _cx: Cx,
        i: SetReferenceFixes,
    ) -> Result<Vec<ReferenceFix>, CommandError> {
        blocking(move || self.change_corrections(&i.file, Kind::References, |all| *all = i.fixes))
            .await
    }

    pub(crate) async fn links_checked(
        self: Arc<Self>,
        _cx: Cx,
        i: FileOnly,
    ) -> Result<Vec<String>, CommandError> {
        blocking(move || self.corrections(&i.file, Kind::Checked)).await
    }

    pub(crate) async fn add_links_checked(
        self: Arc<Self>,
        _cx: Cx,
        i: AddLinksChecked,
    ) -> Result<(), CommandError> {
        /// What an older prompt or model looked at goes first.
        const MOST: usize = 5000;
        blocking(move || {
            self.change_corrections(&i.file, Kind::Checked, |all: &mut Vec<String>| {
                all.retain(|x| !i.checked.contains(x));
                all.extend(i.checked);
                all.drain(..all.len().saturating_sub(MOST));
            })
        })
        .await
        .map(|_| ())
    }

    pub(crate) async fn link_overrides(
        self: Arc<Self>,
        _cx: Cx,
        i: FileOnly,
    ) -> Result<Vec<LinkOverride>, CommandError> {
        blocking(move || self.corrections(&i.file, Kind::Links)).await
    }

    pub(crate) async fn set_link_overrides(
        self: Arc<Self>,
        _cx: Cx,
        i: SetLinkOverrides,
    ) -> Result<Vec<LinkOverride>, CommandError> {
        blocking(move || {
            self.change_corrections(&i.file, Kind::Links, |all: &mut Vec<LinkOverride>| {
                for o in i.overrides {
                    all.retain(|x| x.id != o.id);
                    all.push(o);
                }
            })
        })
        .await
    }

    pub(crate) async fn clear_link_override(
        self: Arc<Self>,
        _cx: Cx,
        i: ClearLinkOverride,
    ) -> Result<Vec<LinkOverride>, CommandError> {
        blocking(move || {
            self.change_corrections(
                &i.file,
                Kind::Links,
                |all: &mut Vec<LinkOverride>| match &i.id {
                    Some(id) => all.retain(|x| &x.id != id),
                    None => all.clear(),
                },
            )
        })
        .await
    }

    #[allow(clippy::unused_async, clippy::unused_async_trait_impl)] // bus handlers are async
    pub(crate) async fn models(
        self: Arc<Self>,
        _cx: Cx,
        _i: (),
    ) -> Result<Vec<ModelInfo>, CommandError> {
        let (dirs, layout, formula) = {
            let m = self.models.read();
            (m.dirs.clone(), m.layout.clone(), m.formula.clone())
        };
        let ocr = self.ocr.read().clone();
        let problem = |group: &str| {
            if group == LAYOUT.folder {
                layout.as_ref()?.problem()
            } else if group == models::FORMULA_ENCODER.folder {
                formula.as_ref()?.problem()
            } else {
                ocr.as_ref()?.problem()
            }
        };
        let info = |m: &models::ModelSpec| ModelInfo {
            problem: problem(m.folder),
            ..m.info(&dirs)
        };
        Ok(models::ALL.iter().map(info).collect())
    }
}

/// Marks a file as being prepared until dropped, however the preparation ends.
struct Preparing<'a>(&'a Document, Hash);

impl<'a> Preparing<'a> {
    /// `None` when the file is being prepared already.
    fn start(doc: &'a Document, hash: Hash) -> Option<Self> {
        // `then`, not `then_some`: a guard made and thrown away would end the other run's mark.
        doc.preparing.lock().insert(hash).then(|| Self(doc, hash))
    }
}

impl Drop for Preparing<'_> {
    fn drop(&mut self) {
        self.0.preparing.lock().remove(&self.1);
    }
}

/// The reference list with the language model's fields filled in where the rules left them empty.
fn fixed(refs: &[Reference], fixes: &[ReferenceFix]) -> Vec<Reference> {
    let mut out = refs.to_vec();
    for f in fixes {
        let Some(r) = out.iter_mut().find(|r| r.index == f.index) else {
            continue;
        };
        // Fixes are kept by number: one made when the list was read otherwise is another entry's.
        let letters = |s: &str| -> String { s.chars().filter(|c| c.is_alphanumeric()).collect() };
        let entry = letters(&r.text);
        if !f
            .title
            .iter()
            .chain(&f.authors)
            .chain(&f.year)
            .all(|x| entry.contains(&letters(x)))
        {
            continue;
        }
        if r.authors.is_empty() && !f.authors.is_empty() {
            r.authors.clone_from(&f.authors);
        }
        if r.year.is_none() {
            r.year.clone_from(&f.year);
        }
        if r.title.is_none() {
            r.title.clone_from(&f.title);
        }
    }
    out
}

/// Whether the first of these boxes lies in a line of page furniture.
fn in_furniture(lines: &[FurnitureLine], quads: &[ep_types::PageQuad]) -> bool {
    let Some(q) = quads.first().map(ep_types::PageQuad::bounds) else {
        return false;
    };
    let (x, y) = (f32::midpoint(q.x0, q.x1), f32::midpoint(q.y0, q.y1));
    lines
        .iter()
        .map(|f| f.rect)
        .any(|r| r.page == q.page && x >= r.x0 && x <= r.x1 && y >= r.y0 && y <= r.y1)
}

/// Whether an override is about a place: same page and its box overlaps the quads.
fn at_place(o: &LinkOverride, page: u32, quads: &[ep_types::PageQuad]) -> bool {
    o.page == page
        && quads.iter().any(|q| {
            let r = q.bounds();
            r.x0 < o.rect.x1 && o.rect.x0 < r.x1 && r.y0 < o.rect.y1 && o.rect.y0 < r.y1
        })
}

fn review_of(o: &LinkOverride) -> LinkReview {
    LinkReview {
        id: o.id.clone(),
        verdict: o.kind,
        why: o.why.clone(),
        model: o.model.clone(),
    }
}

/// Corrections of citation markers: a changed marker points at the new entries, a doubted one
/// carries the doubt, an added one is a new marker.
fn apply_marker_overrides(page: u32, markers: &mut Vec<CitationMarker>, all: &[LinkOverride]) {
    for o in all.iter().filter(|o| o.citation && o.page == page) {
        let entries = match &o.after {
            Some(LinkTo::Entries { entries }) => entries.clone(),
            _ => Vec::new(),
        };
        match o.kind {
            OverrideKind::Added => {
                if entries.is_empty() || markers.iter().any(|m| at_place(o, page, &m.quads)) {
                    continue;
                }
                markers.push(CitationMarker {
                    text: o.text.clone(),
                    quads: vec![ep_types::PageQuad::from_rect(&o.rect)],
                    entries,
                    style: ep_document_contract::MarkerStyle::Link,
                    confidence: 0.8,
                    review: Some(review_of(o)),
                });
            }
            OverrideKind::Changed | OverrideKind::Unsure => {
                if let Some(m) = markers.iter_mut().find(|m| at_place(o, page, &m.quads)) {
                    if o.kind == OverrideKind::Changed && !entries.is_empty() {
                        m.entries = entries;
                    }
                    m.review = Some(review_of(o));
                }
            }
        }
    }
}

/// Corrections of mentions, the same way.
fn apply_mention_overrides(page: u32, found: &mut [Mention], all: &[LinkOverride]) {
    for o in all.iter().filter(|o| !o.citation && o.page == page) {
        let Some(m) = found.iter_mut().find(|m| at_place(o, page, &m.quads)) else {
            continue;
        };
        if let (OverrideKind::Changed, Some(LinkTo::Objects { objects })) = (o.kind, &o.after) {
            for (t, obj) in m.targets.iter_mut().zip(objects) {
                t.object = Some(obj.clone());
                t.missing = None;
            }
            m.target = m.targets.iter().find_map(|t| t.object.clone());
        }
        for t in &mut m.targets {
            t.review = Some(review_of(o));
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use ep_document_contract::MarkerStyle;
    use ep_document_core::intel::formula;
    use ep_types::PageQuad;

    use super::*;

    fn rect(x0: f32) -> PageRect {
        PageRect {
            page: 3,
            x0,
            y0: 100.0,
            x1: x0 + 40.0,
            y1: 110.0,
        }
    }

    fn marker(x0: f32, entries: Vec<u32>) -> CitationMarker {
        CitationMarker {
            text: "(Dale, 2017)".into(),
            quads: vec![PageQuad::from_rect(&rect(x0))],
            entries,
            style: MarkerStyle::AuthorYear,
            confidence: 0.6,
            review: None,
        }
    }

    fn correction(id: &str, kind: OverrideKind, x0: f32, after: Option<Vec<u32>>) -> LinkOverride {
        LinkOverride {
            id: id.into(),
            kind,
            page: 3,
            text: "Lewis 2019".into(),
            rect: rect(x0),
            citation: true,
            before: None,
            after: after.map(|entries| LinkTo::Entries { entries }),
            model: "qwen3-4b".into(),
            why: "the title fits".into(),
            made_ms: 0,
        }
    }

    #[test]
    fn corrections_change_add_and_doubt_markers_and_go_with_undo() {
        let all = vec![
            correction("a", OverrideKind::Changed, 10.0, Some(vec![1])),
            correction("b", OverrideKind::Added, 300.0, Some(vec![2])),
            correction("c", OverrideKind::Unsure, 150.0, None),
        ];
        let mut ms = vec![marker(10.0, vec![0]), marker(150.0, vec![4])];
        apply_marker_overrides(3, &mut ms, &all);
        assert_eq!(ms.len(), 3);
        assert_eq!(ms[0].entries, vec![1]);
        assert_eq!(
            ms[0].review.as_ref().unwrap().verdict,
            OverrideKind::Changed
        );
        assert_eq!(ms[1].entries, vec![4], "a doubted link stays");
        assert_eq!(ms[1].review.as_ref().unwrap().verdict, OverrideKind::Unsure);
        assert_eq!(
            (ms[2].entries.clone(), ms[2].style),
            (vec![2], MarkerStyle::Link)
        );
        // Another page is not touched; without the corrections (undone) the markers are as found.
        let mut other = vec![marker(10.0, vec![0])];
        apply_marker_overrides(4, &mut other, &all);
        assert!(other[0].review.is_none());
        let mut undone = vec![marker(10.0, vec![0])];
        apply_marker_overrides(3, &mut undone, &all[1..2]);
        assert_eq!(undone[0].entries, vec![0]);
    }

    #[test]
    fn read_fields_fill_only_what_the_rules_left_empty() {
        let entry = |index: u32, authors: Vec<String>, year: Option<String>| Reference {
            index,
            label: None,
            text: "Swedish Wood. Low-rise housing in wood, 2023.".into(),
            authors,
            year,
            year_suffix: None,
            aliases: vec![],
            title: None,
            doi: None,
            arxiv: None,
            url: None,
            page: 3,
            rect: rect(0.0),
        };
        let refs = vec![
            entry(0, vec![], None),
            entry(1, vec!["Dale, V.".into()], Some("2017".into())),
        ];
        let fix = |index: u32| ReferenceFix {
            index,
            authors: vec!["Swedish Wood".into()],
            year: Some("2023".into()),
            title: Some("Low-rise housing in wood".into()),
            model: "qwen3-4b".into(),
            made_ms: 0,
        };
        let out = fixed(&refs, &[fix(0), fix(1)]);
        assert_eq!(
            (out[0].authors.clone(), out[0].year.clone()),
            (vec!["Swedish Wood".to_string()], Some("2023".into()))
        );
        assert_eq!(out[0].title.as_deref(), Some("Low-rise housing in wood"));
        assert_eq!(
            (out[1].authors.clone(), out[1].year.clone()),
            (vec!["Dale, V.".to_string()], Some("2017".into())),
            "the rules' fields stay"
        );
    }

    struct OneFile(PathBuf);
    impl crate::BlobAccess for OneFile {
        fn path_of(&self, _: &Hash) -> Option<PathBuf> {
            Some(self.0.clone())
        }
    }

    /// Fails the first time it is asked, then reads.
    struct Flaky(std::sync::atomic::AtomicBool);
    impl FormulaModel for Flaky {
        fn id(&self) -> &'static str {
            "flaky"
        }
        fn latex(&self, _: &formula::Gray) -> Result<formula::Reading, String> {
            if self.0.swap(false, std::sync::atomic::Ordering::SeqCst) {
                Err("no".into())
            } else {
                Ok(formula::Reading {
                    latex: "x=1".into(),
                    whole: true,
                })
            }
        }
    }

    #[test]
    fn a_formula_read_in_part_is_not_kept() {
        let Some(dir) = ep_testkit::pdfium() else {
            return;
        };
        let file = ep_testkit::root().join("fixtures/documents/report-business.pdf");
        let tmp = tempfile::tempdir().unwrap();
        let pdf = crate::start_pdfium(&dir).unwrap();
        let doc =
            Document::new(Arc::new(OneFile(file.clone())), Some(pdf), Some(tmp.path())).unwrap();
        let flaky: Arc<dyn FormulaModel> = Arc::new(Flaky(true.into()));
        doc.models.write().formula = Some(Lazy::new("flaky", vec![], move || Ok(flaky.clone())));
        let bytes = std::fs::read(&file).unwrap();
        let blob = BlobRef {
            hash: Hash::of(&bytes),
            size: bytes.len() as u64,
            media_type: MediaType::pdf(),
        };
        // Any part of the page with print on it will do as "the formula".
        let object: DocObject = serde_json::from_value(json!({
            "id": "p1-equation-1", "kind": "equation", "score": 1.0, "order": 0,
            "rect": { "page": 1, "x0": 40.0, "y0": 40.0, "x1": 550.0, "y1": 200.0 },
            "label": null, "number": null, "text": "", "caption_rect": null
        }))
        .unwrap();
        let first = doc.read_equation(&blob, &file, &object).unwrap();
        let second = doc.read_equation(&blob, &file, &object).unwrap();
        let lines = second
            .as_ref()
            .and_then(|k| k.latex.as_deref())
            .map(|l| l.matches("x=1").count());
        assert_eq!(
            lines,
            Some(4),
            "every line is read the second time: {second:?}"
        );
        assert_eq!(first, None, "a formula with a line missing is no result");
    }
}
