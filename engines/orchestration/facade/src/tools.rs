//! The engine's own tools (docs/design/harness-2026-12-22.md §3). Each stands on commands of the
//! engine that knows; nothing is worked out twice.

use ep_bus::CommandError;
use ep_document_contract::{Contents, DocObject, ObjectKind, PageObjects, SearchResult, Table};
use ep_knowledge_contract::{PassageResults, TermUsage};
use ep_orchestration_contract::{Fact, ToolInfo};
use ep_orchestration_core::{cells, fit, route};
use ep_text::squash;
use ep_types::{PageQuad, PaperId};
use ep_understanding_contract::{TableAnswer, TableStatus};
use serde_json::json;

use crate::tool::{Ask, Finding, PaperItem, Tool};

/// Papers whose tables or terms are read; of a larger library those the passages point to.
const PAPERS: usize = 3;
/// Tables read cell by cell to choose among them.
const READ: usize = 8;
/// Pages looked at when the list of all tables takes too long.
const PAGES: usize = 4;
/// Share of the time left that the list of all tables may take: on a paper not prepared yet it
/// looks at every page.
const LIST: i64 = 2;
/// Tables a computation is tried on.
const COMPUTE: usize = 2;

fn info(name: &str, summary: &str, needs_model: bool) -> ToolInfo {
    ToolInfo {
        name: name.into(),
        summary: summary.into(),
        needs_model,
    }
}

/// The papers to look in closely: those given, or the ones whose passages fit the query best.
async fn few<'a>(ask: &Ask<'a>) -> Result<Vec<&'a PaperItem>, CommandError> {
    if ask.papers.len() <= PAPERS {
        return Ok(ask.papers.iter().collect());
    }
    let mut out: Vec<&PaperItem> = vec![];
    for h in passages(ask, 20).await?.hits {
        if let Some(p) = ask.papers.iter().find(|p| p.id == h.passage.paper)
            && !out.iter().any(|q| q.id == p.id)
            && out.len() < PAPERS
        {
            out.push(p);
        }
    }
    Ok(out)
}

async fn passages(ask: &Ask<'_>, limit: usize) -> Result<PassageResults, CommandError> {
    let ids: Vec<PaperId> = ask.papers.iter().map(|p| p.id).collect();
    ask.call(
        "knowledge.search",
        json!({ "query": ask.query, "scope": { "papers": ids }, "limit": limit }),
    )
    .await
}

/// Passages by words and meaning.
pub(crate) struct Search;

impl Tool for Search {
    fn info(&self) -> ToolInfo {
        info(
            route::SEARCH,
            "Passages that speak of something, by words and meaning. Query: a question or a description.",
            false,
        )
    }
    fn find<'a>(&'a self, ask: Ask<'a>) -> Finding<'a> {
        Box::pin(async move {
            let r = passages(&ask, ask.limit).await?;
            Ok(r.hits
                .into_iter()
                .filter_map(|h| {
                    let p = ask.paper(h.passage.paper)?;
                    Some(Fact {
                        tool: route::SEARCH.into(),
                        paper: p.id,
                        title: p.title.clone(),
                        page: h
                            .passage
                            .quads
                            .first()
                            .map_or(h.passage.pages[0], |q| q.page),
                        quads: h.passage.quads,
                        quote: h.passage.text,
                        // The caption and the header of the table it is a part of.
                        said: h.passage.lead.map(|l| format!("(of the table: {l})")),
                    })
                })
                .collect())
        })
    }
}

/// Words, symbols and numbers as written.
pub(crate) struct Exact;

impl Tool for Exact {
    fn info(&self) -> ToolInfo {
        info(
            route::EXACT,
            "Places where words, a symbol or a number stand exactly as written. Query: only those words.",
            false,
        )
    }
    fn find<'a>(&'a self, ask: Ask<'a>) -> Finding<'a> {
        Box::pin(async move {
            ask.say(format!("Looking for \"{}\" as written", ask.query));
            let files: Vec<String> = ask.papers.iter().map(|p| p.file.hash.to_string()).collect();
            let r: SearchResult = ask
                .call(
                    "document.search",
                    json!({
                        "papers": files,
                        "terms": [{ "text": ask.query }],
                        "context": { "unit": "words", "before": 30, "after": 30, "merge_within": 20 },
                        "scope": { "exclude_sections": ["References", "Bibliography"] },
                        "limits": { "max_hits": ask.limit, "max_hits_per_term": ask.limit, "max_context_chars": 6000 }
                    }),
                )
                .await?;
            Ok(r.hits
                .into_iter()
                .filter_map(|h| {
                    let p = ask
                        .papers
                        .iter()
                        .find(|p| p.file.hash.to_string() == h.paper.0)?;
                    Some(Fact {
                        tool: route::EXACT.into(),
                        paper: p.id,
                        title: p.title.clone(),
                        page: h.page,
                        quads: h.rects.iter().map(PageQuad::from_rect).collect(),
                        quote: squash(&format!("{}{}{}", h.before, h.matched, h.after)),
                        said: None,
                    })
                })
                .collect())
        })
    }
}

/// Sentences that define a term.
pub(crate) struct Define;

impl Tool for Define {
    fn info(&self) -> ToolInfo {
        info(
            route::DEFINE,
            "Sentences that define a term, an abbreviation or a symbol. Query: only the term.",
            false,
        )
    }
    fn find<'a>(&'a self, ask: Ask<'a>) -> Finding<'a> {
        Box::pin(async move {
            ask.say(format!("Looking for where \"{}\" is defined", ask.query));
            let mut out = vec![];
            for p in few(&ask).await? {
                let u: TermUsage = ask
                    .call(
                        "knowledge.term_usage",
                        json!({ "paper": p.id, "term": ask.query }),
                    )
                    .await?;
                out.extend(u.definitions.into_iter().map(|d| Fact {
                    tool: route::DEFINE.into(),
                    paper: p.id,
                    title: p.title.clone(),
                    page: d.page,
                    quads: d.quads,
                    quote: squash(&d.quote),
                    said: None,
                }));
            }
            out.truncate(ask.limit);
            Ok(out)
        })
    }
}

/// A table that fits a question.
struct Fitting<'a> {
    paper: &'a PaperItem,
    object: DocObject,
    rows: Vec<Vec<String>>,
    header_rows: usize,
    fits: f32,
}

impl Fitting<'_> {
    fn label(&self) -> &str {
        self.object.label.as_deref().unwrap_or("Table")
    }
    /// Its caption, else its label.
    fn caption(&self) -> String {
        match self.object.text.as_deref().map(squash) {
            Some(t) if !t.is_empty() => t,
            _ => self.label().to_string(),
        }
    }
    fn fact(&self, tool: &str, quads: Vec<PageQuad>, said: String) -> Fact {
        Fact {
            tool: tool.into(),
            paper: self.paper.id,
            title: self.paper.title.clone(),
            page: self.object.rect.page,
            quads,
            quote: self.caption(),
            said: Some(said),
        }
    }
}

/// Where the tables of a paper are: all of them, or, when that takes too long, those on the pages
/// whose passages fit.
async fn tables_of(ask: &Ask<'_>, p: &PaperItem) -> Result<Vec<DocObject>, CommandError> {
    let now = ask.cx.clock.now_ms();
    let listing = Ask {
        until: now + (ask.until - now) / LIST,
        ..*ask
    };
    let all: Result<Contents, _> = listing
        .call("document.contents", json!({ "file": p.file }))
        .await;
    match all {
        Ok(c) => return Ok(c.tables),
        Err(CommandError::DeadlineExceeded { .. }) => {}
        Err(e) => return Err(e),
    }
    let of_paper = Ask {
        papers: std::slice::from_ref(p),
        ..*ask
    };
    let mut pages: Vec<u32> = vec![];
    for q in passages(&of_paper, 10)
        .await?
        .hits
        .iter()
        .flat_map(|h| &h.passage.quads)
    {
        if !pages.contains(&q.page) && pages.len() < PAGES {
            pages.push(q.page);
        }
    }
    let mut out = vec![];
    for page in pages {
        out.extend(tables_on(ask, p, page).await?);
    }
    Ok(out)
}

/// The tables seen on a page.
async fn tables_on(
    ask: &Ask<'_>,
    p: &PaperItem,
    page: u32,
) -> Result<Vec<DocObject>, CommandError> {
    let on: PageObjects = ask
        .call("document.objects", json!({ "file": p.file, "page": page }))
        .await?;
    if !on.detected {
        // A caption alone is not a table: its cells cannot be read.
        return Err(CommandError::failed(
            "model_missing",
            "the page models are not installed",
        ));
    }
    Ok(on
        .objects
        .into_iter()
        .filter(|o| o.kind == ObjectKind::Table)
        .collect())
}

/// The tables that fit the question, best first. An error only when nothing was found and
/// something could not be looked at.
async fn fitting<'a>(ask: &Ask<'a>) -> Result<Vec<Fitting<'a>>, CommandError> {
    let mut out: Vec<Fitting<'a>> = vec![];
    let mut problem = None;
    for paper in few(ask).await? {
        ask.say(match ask.papers.len() {
            1 => "Looking for tables that fit the question".to_string(),
            _ => format!(
                "Looking for tables that fit the question in \"{}\"",
                paper.title
            ),
        });
        let mut listed = match tables_of(ask, paper).await {
            Ok(t) => t,
            Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
            Err(e) => {
                problem = Some(e);
                continue;
            }
        };
        // Many tables: those whose captions fit are read first.
        let by_caption = |o: &DocObject| {
            fit::fit(
                ask.query,
                o.number.as_deref(),
                o.text.as_deref().unwrap_or_default(),
            )
        };
        match listed.len().min(READ) {
            0 | 1 => {}
            n => ask.say(format!(
                "Comparing the headings of {n} tables with the question"
            )),
        }
        listed.sort_by(|a, b| by_caption(b).total_cmp(&by_caption(a)));
        for o in listed.into_iter().take(READ) {
            match read(ask, paper, &o).await {
                Ok(Some(f)) if f.fits >= fit::LEAST => out.push(f),
                Ok(_) => {}
                Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
                Err(e) => problem = Some(e),
            }
        }
    }
    out.sort_by(|a, b| b.fits.total_cmp(&a.fits));
    match problem {
        Some(e) if out.is_empty() => Err(e),
        _ => Ok(out),
    }
}

/// Read one table of the list and see how well it fits.
async fn read<'a>(
    ask: &Ask<'a>,
    paper: &'a PaperItem,
    listed: &DocObject,
) -> Result<Option<Fitting<'a>>, CommandError> {
    // The list names it; its box and id are those of the object on its page.
    let on = tables_on(ask, paper, listed.rect.page).await?;
    let Some(object) = on
        .into_iter()
        .find(|o| o.id == listed.id || (o.number.is_some() && o.number == listed.number))
    else {
        return Ok(None);
    };
    let t: Table = ask
        .call(
            "document.table",
            json!({ "file": paper.file, "object": { "page": object.rect.page, "id": object.id } }),
        )
        .await?;
    let rows = t.entries();
    let words: Vec<String> = rows
        .iter()
        .enumerate()
        .flat_map(|(i, r)| {
            // Headings, and the names of the rows.
            let n = if i < t.header_rows as usize {
                r.len()
            } else {
                1
            };
            r.iter().take(n).cloned()
        })
        .collect();
    let text = format!(
        "{} {}",
        object.text.as_deref().unwrap_or_default(),
        words.join(" ")
    );
    Ok(Some(Fitting {
        paper,
        fits: fit::fit(ask.query, object.number.as_deref(), &text),
        header_rows: t.header_rows as usize,
        object,
        rows,
    }))
}

/// The tables that hold what is asked, cell by cell.
pub(crate) struct Tables;

impl Tool for Tables {
    fn info(&self) -> ToolInfo {
        info(
            route::TABLE,
            "Tables that hold the names asked for, every value with its row and column. Query: the question, or the names and the measure; \"Table 2\" picks that table.",
            false,
        )
    }
    fn find<'a>(&'a self, ask: Ask<'a>) -> Finding<'a> {
        Box::pin(async move {
            Ok(fitting(&ask)
                .await?
                .iter()
                .filter_map(|f| {
                    let said = cells::shown(f.label(), &f.rows, f.header_rows)?;
                    let at = f.object.caption_rect.as_ref().unwrap_or(&f.object.rect);
                    Some(f.fact(route::TABLE, vec![PageQuad::from_rect(at)], said))
                })
                .take(ask.limit)
                .collect())
        })
    }
}

/// A value computed from the cells of a table.
pub(crate) struct Compute;

impl Tool for Compute {
    fn info(&self) -> ToolInfo {
        info(
            route::COMPUTE,
            "A value worked out from a table's cells: largest, smallest, average, sum, difference, ratio, change in percent. Query: the question.",
            true,
        )
    }
    fn find<'a>(&'a self, ask: Ask<'a>) -> Finding<'a> {
        Box::pin(async move {
            for f in fitting(&ask).await?.iter().take(COMPUTE) {
                ask.say(format!("Working out the value from {}", f.label()));
                let object = json!({ "page": f.object.rect.page, "id": f.object.id });
                let a: TableAnswer = ask
                    .call(
                        "understanding.table_answer",
                        json!({ "file": f.paper.file, "object": object, "question": ask.query, "exact": true }),
                    )
                    .await?;
                if a.status != TableStatus::Computed || a.text.trim().is_empty() {
                    continue;
                }
                let quads = a
                    .cells
                    .iter()
                    .map(|c| PageQuad::from_rect(&c.rect))
                    .collect();
                let said = format!(
                    "Computed from {} ({}): {}",
                    f.label(),
                    a.op,
                    squash(&a.text)
                );
                return Ok(vec![f.fact(route::COMPUTE, quads, said)]);
            }
            Ok(vec![])
        })
    }
}
