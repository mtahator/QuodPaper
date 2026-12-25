//! E3: a paper's text from the other engines (design §16.1–16.2), its profile and vectors.

use std::collections::HashMap;

use ep_bus::{CommandError, Cx};
use ep_connections_contract::PaperId;
use ep_connections_contract::profile::{
    PROFILE_VERSION, PaperText, Profile, ProfileInfo, TextFormula, TextMarker, TextParagraph,
    TextReference,
};
use ep_connections_core::profile::{self, looks_like_equation, same_embedder};
use ep_document_contract::{Contents, Equation, PageCitations};
use ep_inference_contract::{Embedded, Embedder};
use ep_knowledge_contract::{Meaning, Passage, PassageVectors, ReferenceEntry};
use ep_text::meanings::long_key;
use ep_workspace_contract::Paper;
use serde_json::json;

use crate::{Connections, store_failed};

/// Texts per `inference.embed` call (its limit).
const BATCH: usize = 64;
/// Display equations read for their LaTeX, at most.
const EQUATIONS: usize = 40;

/// Tokens of a paragraph embedded, by estimate: the embedding model reads 512 with its prefix,
/// and text full of formulas takes a token for one or two characters (design §20.5).
const EMBED_TOKENS: f64 = 400.0;

/// Where a text must be cut to take about `budget` tokens, by an estimate in the way of the
/// model's word pieces: a run of letters takes one token for each four letters (one at least, so
/// a lone variable is a token), a run of digits one for each three, any other sign one, a space
/// none.
fn cut_at(text: &str, budget: f64) -> usize {
    #[derive(PartialEq)]
    enum Run {
        None,
        Letters,
        Digits,
    }
    let mut used = 0.0;
    let mut run = Run::None;
    let mut len = 0u32;
    for (i, c) in text.char_indices() {
        let now = if c.is_alphabetic() {
            Run::Letters
        } else if c.is_ascii_digit() {
            Run::Digits
        } else {
            Run::None
        };
        if now == run && now != Run::None {
            len += 1;
            let per = if now == Run::Letters { 4 } else { 3 };
            if len % per == 1 {
                used += 1.0;
            }
        } else {
            len = 1;
            if !c.is_whitespace() {
                used += 1.0;
            }
        }
        run = now;
        if used > budget {
            return i;
        }
    }
    text.len()
}

/// A paragraph cut for embedding to about `budget` tokens, at a word end.
fn cut_to(text: &str, budget: f64) -> String {
    let end = cut_at(text, budget);
    if end == text.len() {
        return text.to_owned();
    }
    let head = &text[..end];
    head.rfind(' ').map_or(head, |p| &head[..p]).to_owned()
}

/// The lines that read as equations, with their page. Running heads and feet are left out.
fn equation_lines(read: ep_document_contract::PaperText) -> Vec<(u32, String)> {
    let mut lines = Vec::new();
    for p in read.pages {
        let body = p.body();
        lines.extend(
            body.text
                .lines()
                .filter(|l| looks_like_equation(l))
                .map(|l| (body.page, l.to_owned())),
        );
    }
    lines
}

/// A vector at unit length: kept in few bits, it may be a little off.
fn unit(mut v: Vec<f32>) -> Vec<f32> {
    let long = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if long > 0.0 {
        for x in &mut v {
            *x /= long;
        }
    }
    v
}

/// A paragraph cut for embedding.
fn cut(text: &str) -> String {
    cut_to(text, EMBED_TOKENS)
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

    /// The vectors Knowledge has of a paper's passages and that `embedder` made, by the very text
    /// each was made of; none is made for this.
    async fn vectors_there(
        &self,
        cx: &Cx,
        paper: PaperId,
        embedder: Option<&str>,
    ) -> HashMap<String, Vec<f32>> {
        let there: PassageVectors = self
            .call(cx, "knowledge.passage_vectors", json!({ "paper": paper }))
            .await
            .unwrap_or_default();
        if !matches!((&there.model, embedder), (Some(a), Some(b)) if same_embedder(a, b)) {
            return HashMap::new();
        }
        there
            .vectors
            .into_iter()
            .map(|x| (x.text, unit(x.vector)))
            .collect()
    }

    /// Vectors of a paper's paragraphs (design §20.5), those that are `there` taken: a batch the
    /// model refuses is tried again text by text, then cut to half; a text it still refuses gets
    /// an empty vector, so one long paragraph never leaves the paper without vectors. `None`
    /// without a model.
    async fn embed_paragraphs(
        &self,
        cx: &Cx,
        texts: &[String],
        mut there: HashMap<String, Vec<f32>>,
    ) -> Result<Option<(String, Vec<Vec<f32>>)>, CommandError> {
        let new: Vec<String> = texts
            .iter()
            .filter(|t| !there.contains_key(*t))
            .cloned()
            .collect();
        let mut model = None;
        if new.len() < texts.len() {
            model = self.embedder(cx).await;
        }
        let mut out = Vec::with_capacity(new.len());
        for chunk in new.chunks(BATCH) {
            match self.embed(cx, chunk, "passage").await? {
                Some((m, v)) if v.len() == chunk.len() => {
                    model = Some(m);
                    out.extend(v);
                }
                _ => {
                    for t in chunk {
                        let mut got = None;
                        for text in [t.clone(), cut_to(t, EMBED_TOKENS / 2.0)] {
                            if let Some((m, mut v)) = self
                                .embed(cx, std::slice::from_ref(&text), "passage")
                                .await?
                                && v.len() == 1
                            {
                                model = Some(m);
                                got = v.pop();
                                break;
                            }
                        }
                        out.push(got.unwrap_or_default());
                    }
                }
            }
        }
        there.extend(new.into_iter().zip(out));
        let out: Vec<Vec<f32>> = texts
            .iter()
            .map(|t| there.get(t).cloned().unwrap_or_default())
            .collect();
        // The profile tells how many were refused (`ProfileInfo.unembedded`).
        let refused = out.iter().filter(|v| v.is_empty()).count();
        Ok(model.filter(|_| refused < out.len()).map(|m| (m, out)))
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
            // The reference list is not the paper's text (design §20.4).
            .filter(|p| p.role != ep_knowledge_contract::Role::References)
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
        let meanings = self.meanings(cx, paper).await.unwrap_or_default();
        let file = json!(item.file);
        let mut markers = Vec::new();
        let mut lines = Vec::new();
        // Every page at once. Without them only the sources a method cites are lost.
        match self
            .call::<Vec<PageCitations>>(cx, "document.paper_markers", json!({ "file": file }))
            .await
        {
            Ok(read) => markers.extend(read.into_iter().flat_map(|p| {
                p.markers.into_iter().map(move |m| TextMarker {
                    page: p.page,
                    text: m.text,
                    entries: m.entries,
                })
            })),
            Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
            Err(_) => {}
        }
        // Every page at once. Without it only the equation lines are lost.
        match self
            .call::<ep_document_contract::PaperText>(
                cx,
                "document.paper_text",
                json!({ "file": file, "text_only": true, "background": true }),
            )
            .await
        {
            Ok(read) => lines = equation_lines(read),
            Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
            Err(_) => {}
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
        // A title and DOI the library lacks, from the first page (design §20.6).
        let page_one = self.page_one(cx, &item).await;
        let title = item
            .title
            .clone()
            .or_else(|| page_one.as_ref().and_then(|m| m.title.clone()));
        let doi = item
            .doi
            .clone()
            .or_else(|| page_one.as_ref().and_then(|m| m.doi.clone()));
        Ok((
            PaperText {
                paper,
                title,
                doi,
                paragraphs,
                formulas,
                markers,
                references,
                meanings,
            },
            lines,
        ))
    }

    /// What the abbreviations of a paper stand for in it: those with one meaning. None when
    /// Knowledge could not tell.
    pub(crate) async fn meanings(&self, cx: &Cx, paper: PaperId) -> Option<Vec<(String, String)>> {
        let all: Vec<Meaning> = self
            .call(
                cx,
                "knowledge.meanings",
                json!({ "paper": paper, "indexed_only": true }),
            )
            .await
            .ok()?;
        let one = |m: &&Meaning| {
            let long = long_key(&m.long);
            all.iter()
                .all(|o| o.short != m.short || long_key(&o.long) == long)
        };
        let mut of: Vec<(String, String)> = all
            .iter()
            .filter(one)
            .map(|m| (m.short.clone(), m.long.clone()))
            .collect();
        of.dedup_by(|a, b| a.0 == b.0);
        Some(of)
    }

    /// Whether a paper's abbreviations stand for the methods they stood for when it was profiled.
    async fn same_methods(&self, cx: &Cx, p: &Profile) -> Result<bool, CommandError> {
        let Some(now) = self.meanings(cx, p.paper).await else {
            return Ok(true);
        };
        if now == p.meanings {
            return Ok(true);
        }
        let known = self.registry(cx).await?.known();
        Ok(profile::method_meanings(&now, &known) == profile::method_meanings(&p.meanings, &known))
    }

    /// Profile one paper when its kept profile is missing, of another version or embedder; says
    /// whether it was made now. Its questions are marked by `cx`: papers profiled at the same time
    /// need one each.
    pub(crate) async fn profile_one(
        &self,
        cx: &Cx,
        paper: PaperId,
        force: bool,
    ) -> Result<(ProfileInfo, bool), CommandError> {
        let turn = self.turn_of(paper);
        let _one = turn.lock().await;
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
            && self.same_methods(cx, &p).await?
        {
            return Ok((p.info(), false));
        }
        // Answered on this computer, papers take turns; a server gets them all at once.
        let _here = if self.at_once(cx, &[paper]).await > 1 {
            None
        } else {
            self.turns.here.acquire().await.ok()
        };
        let (text, lines) = {
            let _turn = self.turns.reading.acquire().await;
            self.paper_text(cx, paper).await?
        };
        if text.paragraphs.is_empty() {
            return Err(CommandError::failed("no_text", "the paper has no text"));
        }
        let known = self.registry(cx).await?.known();
        let mut p: Profile = profile::profile(&text, &lines, &known, cx.clock.now_ms());
        let texts: Vec<String> = p.paragraphs.iter().map(|x| cut(&x.text)).collect();
        let vectors = async {
            if embedder.is_none() {
                return Ok(None);
            }
            let _turn = self.turns.vectors.acquire().await;
            let there = self.vectors_there(cx, paper, embedder.as_deref()).await;
            self.embed_paragraphs(cx, &texts, there).await
        };
        let (asked, vectors) = tokio::join!(self.read_own_methods(cx, &t, &mut p), vectors);
        asked?;
        if let Some((model, v)) = vectors?
            && v.len() == texts.len()
        {
            p.vectors = v;
            p.embedder = Some(model);
        }
        self.changing(t.as_ref(), || t.put_profile_data(&p))?;
        Ok((p.info(), true))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{cut, equation_lines};

    #[test]
    fn equation_lines_come_from_the_body_of_every_page_not_its_running_head() {
        let page = |n: u32| {
            serde_json::json!({ "page": n, "text": "E = ∇u\n∇²u = 0", "boxes": [], "words": [],
                "lines": [], "unknown": 0,
                "source": "pdf", "furniture": [{ "start": 0, "end": 6 }] })
        };
        let read = serde_json::from_value(serde_json::json!({
            "text_version": "v", "pages": [page(1), page(2)], "headings": []
        }))
        .unwrap();
        assert_eq!(
            equation_lines(read),
            [(1, "∇²u = 0".to_owned()), (2, "∇²u = 0".to_owned())]
        );
    }

    #[test]
    fn a_paragraph_of_symbols_is_cut_shorter_than_one_of_words() {
        let words = "the flow past a cylinder is computed again ".repeat(80);
        let symbols = "u_t + (u·∇)u = −∇p/ρ + ν∇²u, ∇·u = 0; ".repeat(80);
        let (w, s) = (cut(&words), cut(&symbols));
        assert!(s.len() * 3 < w.len() * 2, "{} {}", w.len(), s.len());
        // Every sign of the formula is a token at most: within the model's 512.
        assert!(
            s.chars().filter(|c| !c.is_whitespace()).count() <= 512,
            "{}",
            s.len()
        );
        assert_eq!(cut("short text"), "short text");
    }
}
