//! Understanding engine facade: `understanding.explain_span` (P1.M5.UND.2).
//!
//! Objects on the page: `objects` (P1.M5.UND.3–5). Writing notes: `notes`. A fast draft from the nearby text, streamed; meanwhile the paper is searched for the
//! selection; then the model checks the draft against those passages and either agrees or
//! corrects it (spike S3: 83% → 98% correct with Qwen3-4B). The engine uses the Document and
//! Inference engines through their contracts only, over the bus.

mod draft;
mod equations;
mod figures;
mod glossary;
mod links;
mod methods;
mod notes;
mod objects;
mod prompts;
mod sorting;
mod table_read;
mod tables;
mod translate;

use std::collections::hash_map::Entry;
use std::sync::Arc;
use std::time::Instant;

use ep_bus::{Bus, CommandError, Cx, Link, Permission, RegisterError, Spec, Stability};
use ep_document_contract::{Hit, PageText, PaperPage, PaperText, SearchResult};
use ep_inference_client::{Marked, Model};
use ep_knowledge_contract::{Meaning, MeaningFrom, MeaningsRequest};
use ep_text::{abbreviations, head, squash, tail};
use ep_types::BlobRef;
pub use ep_understanding_contract as contract;
use ep_understanding_contract::{
    Evidence, ExplainRegion, ExplainRequest, ExplainStatus, ExplainTimings, ExplainedKind,
    Explanation, FiguresSeenRequest, LookAtFigures, ReviewLinks, SuggestFolders, TableQuestion,
    commands as cmd, errors, events,
};
use ep_understanding_core::numbers;
use serde_json::{Value, json};

use draft::Draft;
use prompts::prompts;

const NEARBY: usize = 500;
const PASSAGES: usize = 6;
const PASSAGE_CHARS: usize = 400;

/// The engine.
#[derive(Default)]
pub struct Understanding {
    /// The language models, and through their link the other engines.
    model: Model,
    /// What was seen in figures is kept by one at a time.
    keeping: tokio::sync::Mutex<()>,
    /// The links of one paper are checked at a time.
    reviewing: tokio::sync::Mutex<()>,
    /// The symbols each paper defines, by file hash, once they are read.
    symbols: parking_lot::Mutex<std::collections::HashMap<String, Vec<contract::PaperSymbol>>>,
}

fn ms(t: Instant) -> u64 {
    u64::try_from(t.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Where a hit stands in its page, found by its letters and digits (spaces, line ends and
/// hyphens differ between the search's text and the page's).
fn locate(page: &[char], before: &str, matched: &str, after: &str) -> Option<(usize, usize)> {
    const NEAR: usize = 24;
    let fold = |s: &str| -> Vec<char> { s.chars().filter(|c| c.is_alphanumeric()).collect() };
    let letters: Vec<usize> = (0..page.len())
        .filter(|i| page[*i].is_alphanumeric())
        .collect();
    let (b, m, a) = (fold(before), fold(matched), fold(after));
    let (b, a) = (&b[b.len().saturating_sub(NEAR)..], &a[..a.len().min(NEAR)]);
    if m.is_empty() {
        return None;
    }
    let find = |needle: &[char]| {
        letters
            .windows(needle.len())
            .position(|w| w.iter().zip(needle).all(|(i, c)| page[*i] == *c))
    };
    let whole: Vec<char> = b.iter().chain(&m).chain(a).copied().collect();
    let start = find(&whole).map(|i| i + b.len()).or_else(|| find(&m))?;
    Some((letters[start], letters[start + m.len() - 1] + 1))
}

/// At most `max` characters of the page around `range`, cut at word boundaries, white space
/// collapsed.
fn around(chars: &[char], range: (usize, usize), max: usize) -> String {
    let (start, end) = (range.0.min(chars.len()), range.1.min(chars.len()));
    let side = max.saturating_sub(end - start) / 2;
    let (mut a, mut b) = (start.saturating_sub(side), (end + side).min(chars.len()));
    while a > 0 && a < start && !chars[a - 1].is_whitespace() {
        a += 1;
    }
    while b < chars.len() && b > end && !chars[b].is_whitespace() {
        b -= 1;
    }
    squash(&chars[a..b].iter().collect::<String>())
}

/// Quotes as the model sees them.
fn numbered(quotes: &[Evidence]) -> String {
    quotes
        .iter()
        .enumerate()
        .map(|(n, e)| format!("[{}] {}", n + 1, e.quote))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Whether two quotes of a page are mostly the same passage (the middle of one is in the other).
fn overlap(a: &str, b: &str) -> bool {
    let middle = |s: &str| {
        let c: Vec<char> = s.chars().collect();
        c[c.len() / 4..c.len() - c.len() / 4]
            .iter()
            .collect::<String>()
    };
    a.contains(&middle(b)) || b.contains(&middle(a))
}

impl Understanding {
    /// A new engine.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// The bus, as the engine was registered on it.
    fn link(&self) -> &Link {
        self.model.link()
    }

    /// Mark this call with the papers whose text it sends to a model (Knowledge decides).
    async fn mark(&self, cx: &Cx, papers: Vec<String>, files: Vec<String>) -> Marked {
        self.model.mark_papers(cx, &papers, &files, None).await
    }

    fn publish(&self, cx: &Cx, id: &str, phase: &str, text: &str) {
        self.link().publish(
            cx,
            events::EXPLAINING,
            json!({ "id": id, "phase": phase, "text": text }),
        );
    }

    /// `understanding.explained`: an explanation was made (kept as provenance by the Knowledge
    /// engine).
    #[allow(clippy::too_many_arguments)]
    fn explained(
        &self,
        cx: &Cx,
        file: &BlobRef,
        paper: Option<&str>,
        page: u32,
        what: Option<ExplainedKind>,
        about: &str,
        text: &str,
        model: &str,
        evidence: &[Evidence],
    ) {
        let version = prompts::prompts().version;
        let mut assets = match what {
            None => vec![
                format!("explain.draft@{version}"),
                format!("explain.check@{version}"),
            ],
            Some(k) => {
                let name = objects::kind_name(k);
                vec![
                    format!("explain.{name}@{version}"),
                    format!("explain.{name}.check@{version}"),
                ]
            }
        };
        if what == Some(ExplainedKind::Table) {
            assets.push(prompts::PROMPTS.used("explain.table.correct"));
        }
        self.link().publish(
                cx,
                events::EXPLAINED,
                json!({
                    "file": file.hash.to_string(),
                    "paper": paper,
                    "page": page,
                    "kind": if what.is_some() { "object" } else { "selection" },
                    "assets": assets,
                    "about": about,
                    "text": text,
                    "model": model,
                    "sources": evidence.iter().map(|e| json!({ "page": e.page, "quote": e.quote })).collect::<Vec<_>>(),
                }),
        );
    }

    /// The text around the selection on its page.
    async fn nearby(&self, cx: &Cx, i: &ExplainRequest) -> (String, String) {
        if i.before.is_some() || i.after.is_some() {
            return (
                i.before.clone().unwrap_or_default(),
                i.after.clone().unwrap_or_default(),
            );
        }
        let Ok(t) = self
            .link()
            .call::<PageText>(
                cx,
                "document.text",
                json!({ "file": i.file, "page": i.page }),
            )
            .await
        else {
            return (String::new(), String::new());
        };
        match t.text.find(i.selection.trim()) {
            Some(at) => {
                let end = at + i.selection.trim().len();
                (
                    tail(&t.text[..at], NEARBY).to_string(),
                    head(&t.text[end..], NEARBY).to_string(),
                )
            }
            None => (String::new(), head(&t.text, NEARBY).to_string()),
        }
    }

    /// Passages of the paper with the selection; definitions ("… (PINN)", "PINN = …") first,
    /// other pages before the selection's own spot.
    async fn passages(&self, cx: &Cx, i: &ExplainRequest) -> Vec<Evidence> {
        let defines = |h: &Hit| {
            h.after.trim_start().starts_with(')')
                || h.before.trim_end().ends_with('(')
                || h.after.trim_start().starts_with('=')
                || h.after.trim_start().starts_with(" is")
        };
        let mut hits = self
            .hits(cx, &i.file, &[i.selection.trim().to_string()])
            .await;
        hits.sort_by_key(|h| (!defines(h), h.page == i.page, h.page));
        self.quotes(cx, &i.file, hits, PASSAGES).await
    }

    /// What Knowledge knows of the abbreviations of a paper; nothing when it was not read yet.
    async fn meanings(&self, cx: &Cx, file: &BlobRef) -> Vec<Meaning> {
        let ask = MeaningsRequest {
            file: Some(file.hash.to_string()),
            indexed_only: true,
            ..MeaningsRequest::default()
        };
        self.link()
            .call(cx, "knowledge.meanings", json!(ask))
            .await
            .unwrap_or_default()
    }

    /// What abbreviations stand for on `page`: what a person said, else what the paper defines
    /// there, else what the rest of it tells. Those nothing tells are not there.
    async fn stands_for(
        &self,
        cx: &Cx,
        file: &BlobRef,
        page: u32,
        abbrs: &[String],
    ) -> Vec<(String, String)> {
        if abbrs.is_empty() {
            return vec![];
        }
        let (known, defined) =
            tokio::join!(self.meanings(cx, file), self.defined(cx, file, page, abbrs));
        let of = |abbr: &str| {
            let k = abbreviations::key(abbr);
            known
                .iter()
                .filter(move |m| abbreviations::key(&m.short) == k)
        };
        abbrs
            .iter()
            .filter_map(|abbr| {
                let person = of(abbr).find(|m| m.from == MeaningFrom::Person);
                let words = person
                    .map(|m| m.long.clone())
                    .or_else(|| {
                        let own = defined.iter().find(|(a, _)| a == abbr);
                        own.map(|(_, words)| words.clone())
                    })
                    .or_else(|| {
                        // Two meanings: the last one before the place counts.
                        of(abbr)
                            .rfind(|m| m.page.is_none_or(|p| p <= page))
                            .or_else(|| of(abbr).next())
                            .map(|m| m.long.clone())
                    })?;
                Some((abbr.clone(), words))
            })
            .collect()
    }

    /// What the paper itself says abbreviations stand for: the last place at or before `page` that
    /// defines one, else the first one after it. Those it does not define are not there.
    async fn defined(
        &self,
        cx: &Cx,
        file: &BlobRef,
        page: u32,
        abbrs: &[String],
    ) -> Vec<(String, String)> {
        let terms: Vec<String> = abbrs
            .iter()
            .flat_map(|a| [format!("({a}"), format!("{a} (")])
            .collect();
        let mut hits = self.hits(cx, file, &terms).await;
        hits.sort_by_key(|h| (h.page > page, h.page.abs_diff(page)));
        abbrs
            .iter()
            .enumerate()
            .filter_map(|(n, abbr)| {
                let found: Vec<abbreviations::Definition> = hits
                    .iter()
                    .filter(|h| h.term / 2 == n)
                    .flat_map(|h| {
                        let around = format!("{}{}{}", h.before, h.matched, h.after);
                        abbreviations::definitions(&around)
                    })
                    .collect();
                let words = abbreviations::meaning_of(abbr, &found)?;
                Some((abbr.clone(), words))
            })
            .collect()
    }

    /// Where the paper has one of the `terms`.
    async fn hits(&self, cx: &Cx, file: &BlobRef, terms: &[String]) -> Vec<Hit> {
        let most = 40 * terms.len().max(1);
        let terms: Vec<Value> = terms.iter().map(|t| json!({ "text": t })).collect();
        let req = json!({
            "papers": [file.hash.to_string()],
            "terms": terms,
            "context": { "unit": "words", "before": 40, "after": 40 },
            "limits": { "max_hits": most, "max_hits_per_term": 40 },
            "matching": { "mode": "exact" },
        });
        self.link()
            .call::<SearchResult>(cx, "document.search", req)
            .await
            .map(|r| r.hits)
            .unwrap_or_default()
    }

    /// The first `most` pages of a paper without their running heads and page numbers.
    async fn paper(
        &self,
        cx: &Cx,
        file: &BlobRef,
        most: usize,
        text_only: bool,
    ) -> Result<Vec<PaperPage>, CommandError> {
        let input = json!({ "file": file, "text_only": text_only });
        let read: PaperText = self.link().call(cx, "document.paper_text", input).await?;
        Ok(read.pages.into_iter().take(most).collect())
    }

    /// The text of a page; empty when it cannot be read.
    async fn page(&self, cx: &Cx, file: &BlobRef, page: u32) -> PageText {
        self.link()
            .call(cx, "document.text", json!({ "file": file, "page": page }))
            .await
            .unwrap_or(PageText {
                page,
                text: String::new(),
                boxes: vec![],
                words: vec![],
                lines: vec![],
                unknown: 0,
            })
    }

    /// At most `most` quotes of `hits`, in their order, each place once. Quotes are kept only when
    /// they are verbatim in the page text (guarantee 3).
    async fn quotes(&self, cx: &Cx, file: &BlobRef, hits: Vec<Hit>, most: usize) -> Vec<Evidence> {
        let mut out: Vec<Evidence> = vec![];
        let mut pages: std::collections::HashMap<u32, Vec<char>> = std::collections::HashMap::new();
        for h in hits {
            if out.len() >= most {
                break;
            }
            let chars = match pages.entry(h.page) {
                Entry::Occupied(e) => e.into_mut(),
                Entry::Vacant(e) => {
                    let page = self.page(cx, file, h.page).await;
                    e.insert(page.text.chars().collect())
                }
            };
            let Some(at) = locate(chars, &h.before, &h.matched, &h.after) else {
                continue;
            };
            let quote = around(chars, at, PASSAGE_CHARS);
            if quote.is_empty()
                || out
                    .iter()
                    .any(|e| e.page == h.page && overlap(&e.quote, &quote))
            {
                continue;
            }
            out.push(Evidence {
                page: h.page,
                y: h.rects.first().map_or(0.0, |r| r.y0),
                quote,
            });
        }
        out
    }

    /// `understanding.explain_span`.
    ///
    /// # Errors
    /// An empty selection, or the errors of `inference.complete`.
    pub async fn explain_span(
        &self,
        cx: &Cx,
        i: ExplainRequest,
    ) -> Result<Explanation, CommandError> {
        let started = Instant::now();
        let sel = i.selection.trim().to_string();
        if sel.is_empty() {
            return Err(CommandError::failed(
                errors::EMPTY_SELECTION,
                "select a word or a sentence first",
            ));
        }
        let sel = head(&sel, 300).to_string();
        let id = i.stream.as_ref().map(|s| s.id.clone());
        let (before, after) = self.nearby(cx, &i).await;
        // An abbreviation stands for what the paper says, not for what the model thinks of first.
        let abbr: Vec<String> = abbreviations::definable(&sel).into_iter().collect();
        let stands_for = self.stands_for(cx, &i.file, i.page, &abbr).await.pop();
        let begin = match &stands_for {
            Some((abbr, words)) => format!("{abbr} stands for {words}"),
            None => format!("{sel} "),
        };

        // The draft streams while the paper is searched.
        let (words, level) = (&prompts().span, prompts().level(i.depth));
        let (draft, passages) = tokio::join!(
            self.draft(
                cx,
                Draft {
                    task: "explain.draft",
                    id: id.as_deref(),
                    system: level.told(&words.draft),
                    question: format!("Explain only these words: \"{sel}\""),
                    data: format!(
                        "Text just before them: {before}\n\nText just after them: {after}"
                    ),
                    prefill: Some(begin),
                    tokens: level.draft,
                    latex: false,
                }
            ),
            self.passages(cx, &i)
        );
        let draft = draft?;
        let draft_ms = ms(started);
        let first_token_ms =
            draft_ms.saturating_sub(draft.usage.total_ms) + draft.usage.first_token_ms;
        let mut text = numbers::whole(&draft.content);
        if let Some(id) = &id {
            let phase = if passages.is_empty() {
                "draft"
            } else {
                "checking"
            };
            self.publish(cx, id, phase, &text);
        }

        let mut status = ExplainStatus::Unchecked;
        let mut check_ms = 0;
        if !passages.is_empty() {
            let t = Instant::now();
            let (said, corrected) = self
                .check(
                    cx,
                    "explain.check",
                    level.told(&words.check),
                    format!("Term: \"{sel}\"\n\nExplanation: {text}"),
                    format!("Passages from the PDF:\n{}", numbered(&passages)),
                    level.check,
                )
                .await?;
            check_ms = ms(t);
            status = said;
            let keeps = |c: &String| {
                stands_for
                    .as_ref()
                    .is_none_or(|(_, w)| abbreviations::says(c, w))
            };
            if corrected.as_ref().is_some_and(|c| !keeps(c)) {
                status = ExplainStatus::Unchecked;
            } else if let Some(c) = corrected {
                text = c;
                if let Some(id) = &id {
                    self.publish(cx, id, "check", &text);
                }
            }
        }
        Ok(Explanation {
            selection: sel,
            text,
            status,
            evidence: passages,
            model: draft.model,
            timings: ExplainTimings {
                first_token_ms,
                draft_ms,
                check_ms,
                total_ms: ms(started),
            },
        })
    }

    /// Register the commands on `bus`.
    ///
    /// # Errors
    /// Duplicate names.
    #[allow(clippy::too_many_lines)] // a list
    pub fn register(self: &Arc<Self>, bus: &Arc<Bus>) -> Result<(), RegisterError> {
        self.model.link().set(bus);
        let me = self.clone();
        bus.register(
            Spec {
                name: cmd::EXPLAIN_SPAN,
                summary: "Explain a selection: a fast draft, then a version checked against the paper",
                stability: Stability::Experimental,
                permission: Permission::read(),
            },
            move |cx, i: ExplainRequest| {
                let me = me.clone();
                async move {
                    let _mark = me.mark(&cx, vec![], vec![i.file.hash.to_hex()]).await;
                    let (file, page) = (i.file.clone(), i.page);
                    let r = me.explain_span(&cx, i).await;
                    if let Ok(e) = &r {
                        me.explained(&cx, &file, None, page, None, &e.selection, &e.text, &e.model, &e.evidence);
                    }
                    r
                }
            },
        )?;
        let me = self.clone();
        bus.register(
            Spec {
                name: cmd::REVIEW_LINKS,
                summary: "The language model checks the paper's citation links and finds missed ones; corrections are kept as link overrides",
                stability: Stability::Experimental,
                permission: Permission::create(),
            },
            move |cx, i: ReviewLinks| {
                let me = me.clone();
                async move {
                    let _mark = me.mark(&cx, vec![], vec![i.file.hash.to_hex()]).await; me.review_links(&cx, i).await }
            },
        )?;
        let me = self.clone();
        bus.register(
            Spec {
                name: cmd::SUGGEST_FOLDERS,
                summary: "Suggest folders for papers; nothing is moved",
                stability: Stability::Experimental,
                permission: Permission::read(),
            },
            move |cx, i: SuggestFolders| {
                let me = me.clone();
                async move {
                    let _mark = me
                        .mark(
                            &cx,
                            i.papers.iter().map(|p| p.id.clone()).collect(),
                            i.papers.iter().map(|p| p.file.hash.to_hex()).collect(),
                        )
                        .await;
                    me.suggest_folders(&cx, i).await
                }
            },
        )?;
        let me = self.clone();
        bus.register(
            Spec {
                name: cmd::TABLE_ANSWER,
                summary: "Answer a question to a table: computed from its cells, or read from all of it",
                stability: Stability::Experimental,
                permission: Permission::read(),
            },
            move |cx, i: TableQuestion| {
                let me = me.clone();
                async move {
                    let _mark = me.mark(&cx, vec![], vec![i.file.hash.to_hex()]).await;
                    me.table_answer(&cx, i).await
                }
            },
        )?;
        let me = self.clone();
        bus.register(
            Spec {
                name: cmd::EXPLAIN_REGION,
                summary: "Explain what is at a place: a paragraph, an equation, a figure or a table",
                stability: Stability::Experimental,
                permission: Permission::read(),
            },
            move |cx, i: ExplainRegion| {
                let me = me.clone();
                async move {
                    let _mark = me.mark(&cx, i.paper.iter().cloned().collect(), vec![i.file.hash.to_hex()]).await;
                    let (file, paper, page) = (i.file.clone(), i.paper.clone(), i.page);
                    let r = me.explain_region(&cx, i, None).await;
                    if let Ok(e) = &r {
                        let about = e.label.clone().unwrap_or_default();
                        me.explained(&cx, &file, paper.as_deref(), page, Some(e.kind), &about, &e.text, &e.model, &e.evidence);
                    }
                    r
                }
            },
        )?;
        let me = self.clone();
        bus.register(
            Spec {
                name: cmd::EXPLAIN_EQUATION,
                summary: "Explain an equation: meaning, symbols, units",
                stability: Stability::Experimental,
                permission: Permission::read(),
            },
            move |cx, i: ExplainRegion| {
                let me = me.clone();
                async move {
                    let _mark = me
                        .mark(
                            &cx,
                            i.paper.iter().cloned().collect(),
                            vec![i.file.hash.to_hex()],
                        )
                        .await;
                    let (file, paper, page) = (i.file.clone(), i.paper.clone(), i.page);
                    let r = me
                        .explain_region(&cx, i, Some(ExplainedKind::Equation))
                        .await;
                    if let Ok(e) = &r {
                        let about = e.label.clone().unwrap_or_default();
                        me.explained(
                            &cx,
                            &file,
                            paper.as_deref(),
                            page,
                            Some(e.kind),
                            &about,
                            &e.text,
                            &e.model,
                            &e.evidence,
                        );
                    }
                    r
                }
            },
        )?;
        let me = self.clone();
        bus.register(
            Spec {
                name: cmd::EXPLAIN_FIGURE,
                summary: "Explain a figure from what the paper says about it",
                stability: Stability::Experimental,
                permission: Permission::read(),
            },
            move |cx, i: ExplainRegion| {
                let me = me.clone();
                async move {
                    let _mark = me
                        .mark(
                            &cx,
                            i.paper.iter().cloned().collect(),
                            vec![i.file.hash.to_hex()],
                        )
                        .await;
                    let (file, paper, page) = (i.file.clone(), i.paper.clone(), i.page);
                    let r = me.explain_region(&cx, i, Some(ExplainedKind::Figure)).await;
                    if let Ok(e) = &r {
                        let about = e.label.clone().unwrap_or_default();
                        me.explained(
                            &cx,
                            &file,
                            paper.as_deref(),
                            page,
                            Some(e.kind),
                            &about,
                            &e.text,
                            &e.model,
                            &e.evidence,
                        );
                    }
                    r
                }
            },
        )?;
        let me = self.clone();
        bus.register(
            Spec {
                name: cmd::LOOK_AT_FIGURES,
                summary: "Look at the pictures of a paper, when the user agrees, and keep what was seen",
                stability: Stability::Experimental,
                permission: Permission::create(),
            },
            move |cx, i: LookAtFigures| {
                let me = me.clone();
                async move { me.look_at_figures(&cx, i).await }
            },
        )?;
        let me = self.clone();
        bus.register(
            Spec {
                name: cmd::FIGURES_SEEN,
                summary: "What was seen in a paper's pictures",
                stability: Stability::Experimental,
                permission: Permission::read(),
            },
            move |cx, i: FiguresSeenRequest| {
                let me = me.clone();
                async move { me.figures_seen(&cx, i).await }
            },
        )?;
        let me = self.clone();
        bus.register(
            Spec {
                name: cmd::MATH_MARKUP,
                summary: "Formulas of notes as MathML; no model",
                stability: Stability::Experimental,
                permission: Permission::read(),
            },
            move |_cx, i: contract::MathMarkup| {
                let me = me.clone();
                async move { me.math_markup(&i) }
            },
        )?;
        let me = self.clone();
        bus.register(
            Spec {
                name: cmd::METHODS,
                summary: "The methods and statistics card: code first, the model for the rest, every line with its quote",
                stability: Stability::Experimental,
                permission: Permission::read(),
            },
            move |cx, i: contract::MethodsRequest| {
                let me = me.clone();
                async move {
                    let _mark = me.mark(&cx, vec![], vec![i.file.hash.to_hex()]).await;
                    me.methods(&cx, i).await
                }
            },
        )?;
        let me = self.clone();
        bus.register(
            Spec {
                name: cmd::GLOSSARY,
                summary: "The glossary of a paper: abbreviations, defined terms and symbols, each where it is defined; no model",
                stability: Stability::Experimental,
                permission: Permission::read(),
            },
            move |cx, i: contract::GlossaryRequest| {
                let me = me.clone();
                async move { me.glossary(&cx, i).await }
            },
        )?;
        let me = self.clone();
        bus.register(
            Spec {
                name: cmd::TRANSLATE,
                summary: "Translate a selection into English with the model; numbers lost in it are named",
                stability: Stability::Experimental,
                permission: Permission::read(),
            },
            move |cx, i: contract::TranslateRequest| {
                let me = me.clone();
                async move {
                    let _mark = me.mark(&cx, i.paper.iter().cloned().collect(), vec![]).await;
                    me.translate(&cx, i).await
                }
            },
        )?;
        let me = self.clone();
        bus.register(
            Spec {
                name: cmd::MATH_WORDS,
                summary: "Hints for writing formulas, with the paper's own symbols; no model",
                stability: Stability::Experimental,
                permission: Permission::read(),
            },
            move |cx, i: contract::MathWordsRequest| {
                let me = me.clone();
                async move {
                    let _mark = me
                        .mark(
                            &cx,
                            vec![],
                            i.file.iter().map(|f| f.hash.to_hex()).collect(),
                        )
                        .await;
                    me.math_words(&cx, i).await
                }
            },
        )?;
        let me = self.clone();
        bus.register(
            Spec {
                name: cmd::CONTINUE_NOTES,
                summary: "Suggest how notes go on at the cursor; nothing is written",
                stability: Stability::Experimental,
                permission: Permission::read(),
            },
            move |cx, i: contract::ContinueNotes| {
                let me = me.clone();
                async move {
                    let _mark = me.mark(&cx, vec![], vec![i.file.hash.to_hex()]).await;
                    me.continue_notes(&cx, i).await
                }
            },
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_are_cut_from_the_page_at_words() {
        let page: Vec<char> = "alpha beta\ngamma delta epsilon".chars().collect();
        let at = page.iter().collect::<String>().find("gamma").unwrap();
        assert_eq!(around(&page, (at, at + 5), 18), "beta gamma delta");
        assert_eq!(
            around(&page, (at, at + 5), 400),
            "alpha beta gamma delta epsilon"
        );
        assert_eq!(
            around(&page, (500, 600), 40),
            "gamma delta epsilon",
            "a range past the end is harmless"
        );
        let hit = locate(&page, "alpha be-", "ta gam", "ma delta").unwrap();
        assert_eq!(page[hit.0..hit.1].iter().collect::<String>(), "ta\ngam");
        assert_eq!(locate(&page, "", "zeta", ""), None);
        assert!(overlap(
            "one two three four five",
            "two three four five six"
        ));
        assert!(!overlap("one two three four", "seven eight nine ten"));
    }

    #[test]
    fn head_and_tail_count_characters() {
        assert_eq!(head("αβγδ", 2), "αβ");
        assert_eq!(tail("αβγδ", 2), "γδ");
        assert_eq!(tail("ab", 5), "ab");
    }
}
