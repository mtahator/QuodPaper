//! The text of a whole paper (`document.paper_text`), and the section headings it and the search
//! index share.

use std::sync::Arc;

use ep_bus::cache::cache_key;
use ep_bus::{CommandError, Cx};
use ep_document_contract::{
    PageSize, PageText, PaperHeading, PaperPage, PaperText, PaperTextRequest, TextRange, TextSource,
};
use ep_document_core::intel::headings::{self, Heading};
use ep_document_core::intel::{self as core, Line, furniture, references};
use ep_document_core::search;
use ep_types::{BlobRef, Hash};
use serde_json::json;

use crate::intel::INTEL_IMPL;
use crate::{Document, blocking};

/// Version of what `document.paper_text` keeps (with `INTEL_IMPL`, the version of the rules).
const PAPER_IMPL: &str = "paper-1";

/// The headings, with the one the reference list was found after when the heading rules did not
/// take it: a reference list is always a section of its own.
fn with_reference_list(lines: &[Vec<Line>], heads: &[Heading]) -> Vec<Heading> {
    let mut out = heads.to_vec();
    if let Some(l) = references::heading(lines)
        && !out
            .iter()
            .any(|h| h.line.page == l.page && h.line.start == l.start)
    {
        let at = out
            .iter()
            .position(|h| (h.line.page, h.line.start) > (l.page, l.start))
            .unwrap_or(out.len());
        let text = l.text.trim_end_matches(':').trim();
        let lower = text.to_lowercase();
        let title = if lower.contains("reference") || lower.contains("bibliograph") {
            text.to_string()
        } else {
            format!("{text} (references)")
        };
        out.insert(
            at,
            Heading {
                number: String::new(),
                title,
                depth: 1,
                line: l.clone(),
            },
        );
    }
    out
}

/// The section headings of these pages at their places in the search index's text (every page's
/// characters, one page after the other).
pub(crate) fn search_headings(pages: &[Arc<PageText>], sizes: &[PageSize]) -> Vec<search::Heading> {
    let all: Vec<Vec<Line>> = pages.iter().map(|p| core::lines(p)).collect();
    let marks = furniture::furniture(&all, sizes);
    let lines = furniture::without(&all, &marks);
    let heads = with_reference_list(&lines, &headings::headings(&lines));
    let mut before = Vec::with_capacity(pages.len());
    let mut n = 0;
    for p in pages {
        before.push(n);
        n += p.text.chars().count().min(p.boxes.len());
    }
    heads
        .into_iter()
        .filter_map(|h| {
            let page = pages.iter().position(|p| p.page == h.line.page)?;
            let title = format!("{} {}", h.number, h.title).trim().to_string();
            Some(search::Heading {
                at: before[page] + h.line.start as usize,
                title,
            })
        })
        .collect()
}

/// The answer without what `text_only` leaves out.
fn trimmed(mut t: PaperText, text_only: bool) -> PaperText {
    if text_only {
        for p in &mut t.pages {
            p.text.boxes.clear();
            p.text.words.clear();
        }
    }
    t
}

impl Document {
    /// The key of a file's whole text when exactly the pages in `recognised` hold OCR text.
    fn paper_key(file: &BlobRef, recognised: &[u32]) -> Hash {
        cache_key(
            "document.paper_text",
            PAPER_IMPL,
            &json!({ "file": file.hash, "ocr": recognised, "rules": INTEL_IMPL }),
        )
    }

    pub(crate) async fn paper_text(
        self: Arc<Self>,
        cx: Cx,
        i: PaperTextRequest,
    ) -> Result<PaperText, CommandError> {
        let path = self.path(&i.file)?;
        let me = self.clone();
        blocking(move || {
            let read = || {
                let (sizes, _) = me.sizes(i.file.hash, &path)?;
                let n = u32::try_from(sizes.len()).unwrap_or(0);
                let recognised: Vec<u32> = (1..=n)
                    .filter(|&p| me.cached_ocr(&i.file.hash, p).is_some())
                    .collect();
                let kept = me.renders.as_ref().and_then(|(_, index)| {
                    index
                        .get(&Self::paper_key(&i.file, &recognised))
                        .and_then(|v| serde_json::from_value::<PaperText>(v).ok())
                });
                if let Some(t) = kept {
                    return Ok(trimmed(t, i.text_only));
                }
                let mut a = me.analysis_until(&i.file, &path, &|| cx.is_cancelled())?;
                // A page recognised since the analysis was made.
                if recognised
                    .iter()
                    .any(|&p| a.sources.get((p - 1) as usize) == Some(&TextSource::Unread))
                {
                    me.text_changed(&i.file.hash);
                    a = me.analysis_until(&i.file, &path, &|| cx.is_cancelled())?;
                }
                let pages: Vec<PaperPage> = a
                    .pages
                    .iter()
                    .zip(&a.sources)
                    .map(|(text, &source)| PaperPage {
                        text: (**text).clone(),
                        source,
                        furniture: a
                            .furniture
                            .iter()
                            .filter(|f| f.rect.page == text.page)
                            .map(|f| TextRange {
                                start: f.start,
                                end: f.end,
                            })
                            .collect(),
                    })
                    .collect();
                let recognised: Vec<u32> = pages
                    .iter()
                    .filter(|p| p.source == TextSource::Ocr)
                    .map(|p| p.text.page)
                    .collect();
                let key = Self::paper_key(&i.file, &recognised);
                let out = PaperText {
                    text_version: key.to_hex(),
                    pages,
                    headings: with_reference_list(&a.lines, &a.heads)
                        .into_iter()
                        .map(|h| PaperHeading {
                            number: h.number,
                            title: h.title,
                            depth: h.depth,
                            page: h.line.page,
                            start: h.line.start,
                            end: h.line.end,
                        })
                        .collect(),
                };
                if let Some((_, index)) = me.renders.as_ref() {
                    let _ = index.put(&key, &serde_json::to_value(&out).unwrap_or_default());
                }
                Ok(trimmed(out, i.text_only))
            };
            if i.background {
                ep_document_core::pdf::background(read)
            } else {
                read()
            }
        })
        .await
    }
}
