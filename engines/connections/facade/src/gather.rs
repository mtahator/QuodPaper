//! E3: a paper's text from the other engines (design §16.1–16.2), its profile and vectors.

use ep_bus::{CommandError, Cx};
use ep_connections_contract::PaperId;
use ep_connections_contract::profile::{
    PROFILE_VERSION, PaperText, Profile, ProfileInfo, TextFormula, TextMarker, TextParagraph,
    TextReference,
};
use ep_connections_core::profile::{self, looks_like_equation};
use ep_document_contract::PageText;
use ep_document_contract::{CitationMarker, Contents, Equation};
use ep_inference_contract::{Embedded, Embedder};
use ep_knowledge_contract::Passage;
use ep_knowledge_contract::ReferenceEntry;
use ep_workspace_contract::Paper;
use serde_json::json;

use crate::{Connections, store_failed};

/// Texts per `inference.embed` call (its limit).
const BATCH: usize = 64;
/// Display equations read for their LaTeX, at most.
const EQUATIONS: usize = 40;

/// Characters of a paragraph embedded: text full of formulas takes many tokens, and the
/// embedding model reads 512 (Inference cuts at 1,500 characters, which a page of symbols
/// exceeds).
const EMBED_CHARS: usize = 900;

/// A paragraph cut for embedding, at a word end.
fn cut(text: &str) -> String {
    if text.len() <= EMBED_CHARS {
        return text.to_owned();
    }
    let mut end = EMBED_CHARS;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let head = &text[..end];
    head.rfind(' ').map_or(head, |p| &head[..p]).to_owned()
}

/// The same embedding model, whatever its path or extension.
pub(crate) fn same_embedder(a: &str, b: &str) -> bool {
    let stem = |s: &str| {
        let s = s.rsplit(['/', '\\']).next().unwrap_or(s).to_lowercase();
        s.strip_suffix(".gguf").map(str::to_owned).unwrap_or(s)
    };
    stem(a) == stem(b)
}

impl Connections {
    /// The embedding model `inference.embed` would use, if any.
    pub(crate) async fn embedder(&self, cx: &Cx) -> Option<String> {
        self.call::<Option<Embedder>>(cx, "inference.embedder", json!(null))
            .await
            .ok()
            .flatten()
            .map(|e| e.model)
    }

    /// Unit vectors of texts (passage side), or `None` without a model.
    pub(crate) async fn embed(
        &self,
        cx: &Cx,
        texts: &[String],
        kind: &str,
    ) -> Result<Option<(String, Vec<Vec<f32>>)>, CommandError> {
        let mut model = None;
        let mut out = Vec::with_capacity(texts.len());
        for chunk in texts.chunks(BATCH) {
            let e: Result<Embedded, _> = self
                .call(
                    cx,
                    "inference.embed",
                    json!({ "texts": chunk, "kind": kind }),
                )
                .await;
            match e {
                Ok(e) => {
                    model = Some(e.model);
                    out.extend(e.vectors);
                }
                Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
                Err(_) => return Ok(None),
            }
        }
        Ok(model.map(|m| (m, out)))
    }

    /// What the other engines know of a paper (design §16.1).
    #[allow(clippy::too_many_lines)] // one call per engine, in the order of the design's table
    async fn paper_text(
        &self,
        cx: &Cx,
        paper: PaperId,
    ) -> Result<(PaperText, Vec<(u32, String)>), CommandError> {
        let item: Paper = self
            .call(cx, "workspace.get_paper", json!({ "id": paper }))
            .await?;
        let _: serde_json::Value = self
            .call(
                cx,
                "knowledge.index_paper",
                json!({ "paper": paper, "force": false }),
            )
            .await?;
        let passages: Vec<Passage> = self
            .call(cx, "knowledge.passages", json!({ "paper": paper }))
            .await?;
        let paragraphs = passages
            .iter()
            .map(|p| {
                let role = serde_json::to_value(p.role)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_default();
                TextParagraph {
                    n: p.n,
                    role: profile::role_of(&role, &p.section_title, p.n),
                    section: p.section_title.clone(),
                    pages: p.pages,
                    text: p.text.clone(),
                }
            })
            .collect();
        let references: Vec<TextReference> = self
            .call::<Vec<ReferenceEntry>>(cx, "knowledge.references", json!({ "paper": paper }))
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|r| {
                let w = r.work.as_ref();
                TextReference {
                    index: r.index,
                    text: r.text,
                    title: w.map(|w| w.title.clone()).filter(|t| !t.is_empty()),
                    doi: w.and_then(|w| w.ids.doi.clone()),
                    arxiv: w.and_then(|w| w.ids.arxiv.clone()),
                    year: w.and_then(|w| w.year),
                }
            })
            .collect();
        let file = json!(item.file);
        let pages = item.pages.unwrap_or(0);
        let mut markers = Vec::new();
        let mut lines = Vec::new();
        for page in 1..=pages {
            if cx.is_cancelled() {
                return Err(CommandError::Cancelled);
            }
            if let Ok(ms) = self
                .call::<Vec<CitationMarker>>(
                    cx,
                    "document.citation_markers",
                    json!({ "file": file, "page": page }),
                )
                .await
            {
                markers.extend(ms.into_iter().map(|m| TextMarker {
                    page,
                    text: m.text,
                    entries: m.entries,
                }));
            }
            if let Ok(t) = self
                .call::<PageText>(
                    cx,
                    "document.text",
                    json!({ "file": file, "page": page, "background": true }),
                )
                .await
            {
                lines.extend(
                    t.text
                        .lines()
                        .filter(|l| looks_like_equation(l))
                        .map(|l| (page, l.to_owned())),
                );
            }
        }
        let mut formulas = Vec::new();
        if let Ok(c) = self
            .call::<Contents>(cx, "document.contents", json!({ "file": file }))
            .await
        {
            for o in c.equations.iter().take(EQUATIONS) {
                let page = o.rect.page;
                let Ok(e) = self
                    .call::<Equation>(
                        cx,
                        "document.equation",
                        json!({ "file": file, "object": { "page": page, "id": o.id } }),
                    )
                    .await
                else {
                    continue;
                };
                match e.latex.filter(|l| !l.trim().is_empty()) {
                    Some(latex) => formulas.push(TextFormula {
                        page: e.page,
                        latex,
                    }),
                    None if e.text.contains('=') => lines.push((e.page, e.text)),
                    None => {}
                }
            }
        }
        Ok((
            PaperText {
                paper,
                title: item.title,
                doi: item.doi,
                paragraphs,
                formulas,
                markers,
                references,
            },
            lines,
        ))
    }

    /// Profile one paper when its kept profile is missing, of another version or embedder.
    pub(crate) async fn profile_one(
        &self,
        cx: &Cx,
        paper: PaperId,
        force: bool,
    ) -> Result<ProfileInfo, CommandError> {
        let t = self.tables(cx).await?;
        let embedder = self.embedder(cx).await;
        if !force
            && let Some(p) = t.profile_data(paper).map_err(store_failed)?
            && p.version == PROFILE_VERSION
            && match (&p.embedder, &embedder) {
                (Some(a), Some(b)) => same_embedder(a, b),
                // Vectors made earlier stay while no model is found now; a model found
                // since then gives vectors to a profile made without one.
                (_, None) => true,
                (None, Some(_)) => false,
            }
        {
            return Ok(p.info());
        }
        let (text, lines) = self.paper_text(cx, paper).await?;
        if text.paragraphs.is_empty() {
            return Err(crate::failed("no_text", "the paper has no text"));
        }
        let known = self.registry(cx).await?.known();
        let mut p: Profile = profile::profile(&text, &lines, &known, cx.clock.now_ms());
        let texts: Vec<String> = p.paragraphs.iter().map(|x| cut(&x.text)).collect();
        if embedder.is_some()
            && let Some((model, v)) = self.embed(cx, &texts, "passage").await?
            && v.len() == texts.len()
        {
            p.vectors = v;
            p.embedder = Some(model);
        }
        t.put_profile_data(&p).map_err(store_failed)?;
        Ok(p.info())
    }
}
