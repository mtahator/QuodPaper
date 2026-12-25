//! The tables behind the evidence of a chat (docs/design/table-numbers-2026-12-22.md): found on
//! the pages of the passages or by the label the question names, and read cell by cell by the
//! Document engine. A long one is shown in part: the rows and columns the question asks for, found
//! by code, else picked by the model from their names (docs/design/table-rows-2026-12-22.md).

use std::sync::Arc;

use ep_bus::Cx;
use ep_document_contract::{Contents, DocObject, ObjectKind, PageObjects, Table};
use ep_inference_client::Ask;
use ep_knowledge_contract::Looked;
use ep_knowledge_core::chat::Evidence;
use ep_knowledge_core::head;
use ep_knowledge_core::tables::{CellTable, Keyed, Part};
use ep_text::tables::named;
use ep_types::{BlobRef, PageQuad, PageRect, PaperId};
use serde_json::{Value, json};

use super::chat::Found;
use super::digest::Item;
use super::{Knowledge, PROMPTS};

/// Tables read for an answer.
const TABLES: usize = 4;
/// Pages looked at for tables.
const PAGES: usize = 4;
/// Papers whose list of tables is read for a label of the question.
const PAPERS: usize = 3;
/// Time for all of it (ms): a page seen for the first time is looked at by the layout model.
const READ_MS: i64 = 8_000;
/// Of that, for the list of all tables: on a paper not prepared yet it looks at every page.
const LIST_MS: i64 = 4_000;
/// Of a table longer than this (bytes) the model is shown a part.
const SHOWN: usize = 1500;
/// Tables of an answer whose rows and columns the model is asked for.
const PICKED: usize = 2;
/// Longest list of names (bytes) the model picks from.
const NAMES: usize = 6_000;

/// A table behind the evidence: all its cells for the check, and what the model reads.
#[derive(Debug)]
pub(super) struct TableRead {
    pub(super) cells: CellTable,
    /// Empty: too long, and nothing in it is asked for.
    shown: String,
    /// What is shown holds every row the question names, or is the whole table.
    enough: bool,
}

/// Says what is being done, for the person.
pub(super) type Say<'a> = &'a (dyn Fn(String) + Sync);

/// The question about the tables of one answer, and what came of it.
pub(super) struct Reading<'a> {
    pub(super) question: &'a str,
    pub(super) say: Say<'a>,
    /// Until when tables are read (ms); the time a model takes to pick is added.
    until: i64,
    /// How often the model may still be asked.
    asks: usize,
    /// The parts taken, for the record.
    pub(super) looked: Vec<Looked>,
}

impl<'a> Reading<'a> {
    pub(super) fn new(question: &'a str, say: Say<'a>) -> Self {
        Self {
            question,
            say,
            until: 0,
            asks: PICKED,
            looked: vec![],
        }
    }
}

/// The names of the tables shown to the model: "Table 1, Table 2 and Table 3".
pub(super) fn names(found: &[Found]) -> String {
    let mut out: Vec<&str> = vec![];
    for t in found.iter().flat_map(|f| &f.tables) {
        if !t.shown.is_empty() && !out.contains(&t.cells.label.as_str()) {
            out.push(&t.cells.label);
        }
    }
    match out.split_last() {
        Some((last, first)) if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        _ => out.concat(),
    }
}

/// What the model may pick: keys of the names, or all.
fn part_schema(columns: &Keyed, rows: &Keyed) -> Value {
    let keys = |of: &Keyed| -> Vec<String> {
        let keys = of.iter().map(|(k, _)| k.clone());
        std::iter::once("all".to_string()).chain(keys).collect()
    };
    json!({
        "type": "object",
        "properties": {
            "rows": { "type": "array", "items": { "type": "string", "enum": keys(rows) }, "minItems": 1, "maxItems": 12 },
            "columns": { "type": "array", "items": { "type": "string", "enum": keys(columns) }, "minItems": 1, "maxItems": 6 },
        },
        "required": ["rows", "columns"],
        "additionalProperties": false
    })
}

/// Time left until then (ms).
fn left_of(cx: &Cx, until: i64) -> u64 {
    u64::try_from(until - cx.clock.now_ms()).unwrap_or(0)
}

/// Whether text can be of a table: several numbers, or it names one.
fn may_hold(text: &str) -> bool {
    ep_knowledge_core::check::numbers(text).len() >= 3 || text.contains("Table")
}

/// Whether a place lies on a table or its caption.
fn lies_on(quads: &[PageQuad], t: &DocObject) -> bool {
    let on = |r: &PageRect, q: &PageQuad| {
        let b = q.bounds();
        let (x, y) = (f32::midpoint(b.x0, b.x1), f32::midpoint(b.y0, b.y1));
        q.page == r.page && x >= r.x0 && x <= r.x1 && y >= r.y0 && y <= r.y1
    };
    quads
        .iter()
        .any(|q| on(&t.rect, q) || t.caption_rect.as_ref().is_some_and(|c| on(c, q)))
}

/// The cells with their names.
fn cells(t: &Table, o: &DocObject) -> Option<CellTable> {
    CellTable::new(
        o.label.as_deref().unwrap_or("Table"),
        o.text.as_deref().unwrap_or_default(),
        &t.entries(),
        t.header_rows as usize,
    )
}

/// The evidence as the model sees it: a table is written out once, at the first passage on it. A
/// passage that is that table gives way to its cells when they hold the rows asked for: in a line of
/// numbers a small model takes the wrong column.
pub(super) fn shown(found: &[Found]) -> Vec<Evidence> {
    let mut seen: Vec<*const TableRead> = vec![];
    found
        .iter()
        .map(|f| {
            let mut ev = f.ev.clone();
            let mut lines = f.table;
            for t in &f.tables {
                if !seen.contains(&Arc::as_ptr(t)) && !t.shown.is_empty() {
                    seen.push(Arc::as_ptr(t));
                    if lines && t.enough {
                        ev.lead = None;
                        ev.text.clone_from(&t.cells.caption);
                    }
                    lines = false;
                    ev.text = format!("{} {}", ev.text, t.shown).trim_start().to_string();
                }
            }
            ev
        })
        .collect()
}

impl Knowledge {
    /// Read the tables the evidence lies on, and those the question names. Without tables (no
    /// layout model, none on the page) the evidence stays as it is.
    pub(super) async fn with_tables(
        &self,
        cx: &Cx,
        r: &mut Reading<'_>,
        items: &[Item],
        found: &mut Vec<Found>,
    ) {
        r.until = cx.clock.now_ms() + READ_MS;
        let mut left = TABLES;
        let file_of = |p: PaperId| {
            items
                .iter()
                .find(|i| i.id == p.to_string())
                .map(|i| i.file.clone())
        };
        // The tables the question names come first.
        let labels = named(r.question);
        let mut read: Vec<(PaperId, String)> = vec![];
        if !labels.is_empty() {
            for item in items.iter().take(PAPERS) {
                let Ok(paper) = item.id.parse::<PaperId>() else {
                    continue;
                };
                let input = json!({ "file": item.file });
                let ms = left_of(cx, r.until - (READ_MS - LIST_MS));
                let Ok(all) = self
                    .model
                    .link()
                    .call_within::<Contents>(cx, "document.contents", input, Some(ms))
                    .await
                else {
                    continue;
                };
                let of_question =
                    |o: &&DocObject| o.number.as_ref().is_some_and(|n| labels.contains(n));
                for o in all.tables.iter().filter(of_question) {
                    if left == 0 || cx.clock.now_ms() > r.until {
                        return;
                    }
                    // The list of contents names it; its cells come from the object on its page.
                    let page = o.rect.page;
                    let Some(o) = self
                        .tables_on(cx, &item.file, page, r.until)
                        .await
                        .into_iter()
                        .find(|x| x.number == o.number)
                    else {
                        continue;
                    };
                    let several = items.len() > 1;
                    let title = if several { head(&item.title, 50) } else { "" };
                    left -= usize::from(
                        self.add_table(cx, &item.file, paper, title, &o, true, r, found)
                            .await,
                    );
                    read.push((paper, o.id.clone()));
                }
            }
        }
        let mut pages: Vec<(PaperId, u32)> = vec![];
        for f in found.iter().filter(|f| may_hold(&f.ev.text)) {
            for q in &f.quads {
                if !pages.contains(&(f.paper, q.page)) {
                    pages.push((f.paper, q.page));
                }
            }
        }
        for (paper, page) in pages.into_iter().take(PAGES) {
            let Some(file) = file_of(paper) else { continue };
            if left == 0 || cx.clock.now_ms() > r.until {
                return;
            }
            for o in self.tables_on(cx, &file, page, r.until).await {
                if left == 0 || read.contains(&(paper, o.id.clone())) {
                    continue;
                }
                left -= usize::from(
                    self.add_table(cx, &file, paper, "", &o, false, r, found)
                        .await,
                );
                read.push((paper, o.id.clone()));
            }
        }
    }

    async fn tables_on(&self, cx: &Cx, file: &BlobRef, page: u32, until: i64) -> Vec<DocObject> {
        self.model
            .link()
            .call_within::<PageObjects>(
                cx,
                "document.objects",
                json!({ "file": file, "page": page }),
                Some(left_of(cx, until)),
            )
            .await
            .map(|p| p.objects)
            .unwrap_or_default()
            .into_iter()
            .filter(|o| o.kind == ObjectKind::Table)
            .collect()
    }

    /// Give a table to the passages that lie on it; with `always`, as evidence of its own when
    /// there is none. Whether it was read and given.
    #[allow(clippy::too_many_arguments)] // one table: where it is, what it is, who gets it
    async fn add_table(
        &self,
        cx: &Cx,
        file: &BlobRef,
        paper: PaperId,
        title: &str,
        o: &DocObject,
        always: bool,
        r: &mut Reading<'_>,
        found: &mut Vec<Found>,
    ) -> bool {
        let on: Vec<usize> = (0..found.len())
            .filter(|k| found[*k].paper == paper && lies_on(&found[*k].quads, o))
            .collect();
        if on.is_empty() && !always {
            return false;
        }
        let input = json!({ "file": file, "object": { "page": o.rect.page, "id": o.id } });
        let ms = left_of(cx, r.until);
        let Ok(t) = self
            .model
            .link()
            .call_within::<Table>(cx, "document.table", input, Some(ms))
            .await
        else {
            return false;
        };
        let Some(t) = cells(&t, o) else {
            return false;
        };
        (r.say)(format!(
            "Reading {} (page {}, {} rows)",
            t.label,
            o.rect.page,
            t.len()
        ));
        // Asked for by name, or found for a question that names none: worth asking the model about.
        let names_one = !named(r.question).is_empty();
        let asked = always || (!names_one && on.iter().any(|k| found[*k].passage.is_none()));
        let (shown, enough) = self.part_shown(cx, r, &t, asked).await;
        let caption = if t.caption.is_empty() {
            t.label.clone()
        } else {
            t.caption.clone()
        };
        let t = Arc::new(TableRead {
            cells: t,
            shown,
            enough,
        });
        for k in &on {
            found[*k].tables.push(t.clone());
        }
        if on.is_empty() {
            found.push(Found {
                ev: Evidence {
                    n: found.iter().map(|f| f.ev.n).max().unwrap_or(0) + 1,
                    paper_title: title.to_string(),
                    page: o.rect.page,
                    text: caption,
                    lead: None,
                    summary: false,
                },
                paper,
                passage: None,
                table: false,
                quads: vec![PageQuad::from_rect(
                    o.caption_rect.as_ref().unwrap_or(&o.rect),
                )],
                tables: vec![t],
            });
        }
        true
    }

    /// What the model reads of a table: all of it when it is short, else the part the question asks
    /// for, and whether that holds every row the question names (or the whole table). `asked`: the
    /// table is one the question is about, not only near a passage.
    async fn part_shown(
        &self,
        cx: &Cx,
        r: &mut Reading<'_>,
        t: &CellTable,
        asked: bool,
    ) -> (String, bool) {
        let whole = t.shown();
        if whole.len() <= SHOWN {
            return (whole, true);
        }
        // The question is about other tables, by their names.
        if !asked && !named(r.question).is_empty() {
            return (String::new(), false);
        }
        let all = t.len();
        let write = |p: &Part| t.shown_part(p, r.question, SHOWN);
        // A part with rows of its own, all of which fit.
        let fits = |p: &Part| {
            let (s, n) = write(p);
            (n > 0 && n == p.rows.len()).then_some((s, n))
        };
        // By code: the rows named, and when they are too long the columns named.
        let code = t.asked(r.question);
        let rows_only = Part {
            rows: code.rows.clone(),
            columns: t.steps_asked(r.question),
        };
        let by_code =
            fits(&rows_only).or_else(|| (!code.columns.is_empty()).then(|| fits(&code)).flatten());
        // All the rows named by the question itself; rows a model picked may miss one.
        let enough = by_code.is_some();
        let mut by_model = None;
        let (shown, taken) = if let Some(s) = by_code {
            s
        } else if !asked {
            return (String::new(), false);
        } else if code.rows.is_empty() && t.ranks_whole(r.question) {
            write(&Part {
                columns: code.columns.clone(),
                ..Part::default()
            })
        } else {
            let mut picked = None;
            if r.asks > 0 {
                (r.say)(format!(
                    "Finding the rows and columns of {} the question asks about",
                    t.label
                ));
                let started = cx.clock.now_ms();
                picked = self.pick_part(cx, r.question, t).await;
                r.asks -= 1;
                r.until += cx.clock.now_ms() - started;
            }
            if let Some(p) = picked {
                by_model = Some(PROMPTS.used("chat.table_part"));
                // The rows the code found, in the columns picked; those of them picked when that is
                // too long; else what was picked.
                let of_code = Part {
                    rows: code.rows.clone(),
                    columns: p.columns.clone(),
                };
                let both = Part {
                    rows: code.rows.intersection(&p.rows).copied().collect(),
                    columns: p.columns.clone(),
                };
                fits(&of_code)
                    .or_else(|| fits(&both))
                    .unwrap_or_else(|| write(&p))
            } else {
                write(&code)
            }
        };
        (r.say)(format!("Using {taken} of {all} rows of {}", t.label));
        r.looked.push(Looked {
            tool: "table_part".into(),
            query: t.label.clone(),
            facts: u32::try_from(taken).unwrap_or(0),
            reason: None,
            asked: by_model,
            unsure: false,
        });
        (shown, enough)
    }

    /// The model picks rows and columns by their names; it sees no values.
    async fn pick_part(&self, cx: &Cx, question: &str, t: &CellTable) -> Option<Part> {
        let (columns, rows) = t.names();
        let list = |of: &Keyed| {
            let lines = of.iter().map(|(k, n)| format!("{k}: {n}"));
            lines.collect::<Vec<_>>().join("\n")
        };
        let names = format!(
            "{}\nColumns:\n{}\nRows:\n{}",
            head(&t.caption, 600),
            list(&columns),
            list(&rows)
        );
        if names.len() > NAMES {
            return None;
        }
        let ask = Ask::prompt(
            "chat.table_part",
            PROMPTS.get("chat.table_part").ok()?,
            format!("Question: {question}"),
        )
        .data(names)
        .schema(part_schema(&columns, &rows));
        let said = match self.model.json::<Value>(cx, ask).await {
            Ok(s) => s.value,
            Err(e) => {
                tracing::info!(%e, "no rows were picked");
                return None;
            }
        };
        let keys = |k: &str| {
            said[k]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
        };
        Some(t.picked(keys("rows").chain(keys("columns"))))
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_passage_that_is_the_table_gives_way_to_its_cells() {
        let row = |r: [&str; 3]| r.map(str::to_string).to_vec();
        let grid = [
            row(["Model", "Burgers", "Heat"]),
            row(["FNO", "0.2", "0.4"]),
        ];
        let cells = CellTable::new("Table 1", "Table 1: Errors", &grid, 1).unwrap_or_default();
        let whole = cells.shown();
        let of = |table: bool, shown: &str, enough: bool| {
            let t = Arc::new(TableRead {
                cells: cells.clone(),
                shown: shown.to_string(),
                enough,
            });
            let f = Found {
                ev: Evidence {
                    n: 1,
                    paper_title: String::new(),
                    page: 1,
                    text: "Model Burgers Heat FNO 0.2 0.4".into(),
                    lead: Some("Table 1: Errors".into()),
                    summary: false,
                },
                paper: "018f0000-0000-7000-8000-000000000000"
                    .parse()
                    .expect("an id"),
                passage: None,
                table,
                quads: vec![],
                tables: vec![t],
            };
            super::shown(&[f])[0].read()
        };
        let part = "Table 1, a part: FNO";
        for shown in [whole.as_str(), part] {
            assert_eq!(of(true, shown, true), format!("Table 1: Errors {shown}"));
        }
        // Text beside a table stays, and so do the lines when a row asked for may be missing.
        for (table, shown, enough) in [(false, whole.as_str(), true), (true, part, false)] {
            let said = of(table, shown, enough);
            assert!(
                said.contains("FNO 0.2 0.4") && said.ends_with(shown),
                "{said}"
            );
        }
    }
}
