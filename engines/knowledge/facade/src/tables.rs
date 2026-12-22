//! The tables behind the evidence of a chat (docs/design/table-numbers-2026-12-22.md): found on
//! the pages of the passages or by the label the question names, and read cell by cell by the
//! Document engine.

use std::sync::Arc;

use ep_bus::Cx;
use ep_document_contract::{Contents, DocObject, ObjectKind, PageObjects, RowKind, Table};
use ep_knowledge_core::chat::Evidence;
use ep_knowledge_core::tables::CellTable;
use ep_knowledge_core::{head, squash};
use ep_types::{BlobRef, PageQuad, PageRect, PaperId};
use serde_json::json;

use super::Knowledge;
use super::chat::Found;
use super::digest::Item;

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
/// A table longer than this is not shown to the model, only used for the check.
const SHOWN: usize = 1500;

/// Added to the instructions when tables are among the evidence.
pub(super) const NOTE: &str = " Where a table is given cell by cell, take every number from the cell of the row and the column you write about.";
/// Asks for the answer again, with what the cells say.
pub(super) const CORRECT: &str = "Some statements of this answer do not agree with the cells of the table. Write the whole answer again in the same form and with its passage numbers, and correct only these statements:";

/// The numbers of the tables a question names: "Table 2", "tables 1".
fn named(question: &str) -> Vec<String> {
    let words: Vec<&str> = question.split_whitespace().collect();
    words
        .windows(2)
        .filter(|w| {
            matches!(
                w[0].trim_start_matches(['(', '"']).to_lowercase().as_str(),
                "table" | "tables" | "tab."
            )
        })
        .map(|w| {
            w[1].trim_matches(|c: char| !c.is_alphanumeric())
                .to_string()
        })
        .filter(|n| n.chars().any(|c| c.is_ascii_digit()) || n.chars().all(|c| "IVX".contains(c)))
        .filter(|n| !n.is_empty())
        .collect()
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

/// The cells with their names; a merged heading names every column it covers, and standard errors
/// under a value are no values.
fn cells(t: &Table, o: &DocObject) -> Option<CellTable> {
    let grid: Vec<Vec<String>> = t
        .rows
        .iter()
        .enumerate()
        .filter(|(i, _)| t.kinds.get(*i) != Some(&RowKind::Error))
        .map(|(_, r)| {
            let mut out: Vec<String> = Vec::with_capacity(r.len());
            for c in r {
                let merged = c.span == 0;
                out.push(if merged {
                    out.last().cloned().unwrap_or_default()
                } else {
                    squash(&c.text)
                });
            }
            out
        })
        .collect();
    CellTable::new(
        o.label.as_deref().unwrap_or("Table"),
        o.text.as_deref().unwrap_or_default(),
        &grid,
        t.header_rows as usize,
    )
}

/// The evidence as the model sees it: a table is written out once, at the first passage on it.
pub(super) fn shown(found: &[Found]) -> Vec<Evidence> {
    let mut seen: Vec<*const CellTable> = vec![];
    found
        .iter()
        .map(|f| {
            let mut ev = f.ev.clone();
            for t in &f.tables {
                let s = t.shown();
                if !seen.contains(&Arc::as_ptr(t)) && s.len() <= SHOWN {
                    seen.push(Arc::as_ptr(t));
                    ev.text = format!("{} {s}", ev.text);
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
        question: &str,
        items: &[Item],
        found: &mut Vec<Found>,
    ) {
        let until = cx.clock.now_ms() + READ_MS;
        let mut left = TABLES;
        let file_of = |p: PaperId| {
            items
                .iter()
                .find(|i| i.id == p.to_string())
                .map(|i| i.file.clone())
        };
        // The tables the question names come first.
        let labels = named(question);
        let mut read: Vec<(PaperId, String)> = vec![];
        if !labels.is_empty() {
            for item in items.iter().take(PAPERS) {
                let Ok(paper) = item.id.parse::<PaperId>() else {
                    continue;
                };
                let input = json!({ "file": item.file });
                let ms = left_of(cx, until - (READ_MS - LIST_MS));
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
                    if left == 0 || cx.clock.now_ms() > until {
                        return;
                    }
                    // The list of contents names it; its cells come from the object on its page.
                    let page = o.rect.page;
                    let Some(o) = self
                        .tables_on(cx, &item.file, page, until)
                        .await
                        .into_iter()
                        .find(|x| x.number == o.number)
                    else {
                        continue;
                    };
                    let several = items.len() > 1;
                    let title = if several { head(&item.title, 50) } else { "" };
                    left -= usize::from(
                        self.add_table(cx, &item.file, paper, title, &o, true, until, found)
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
            if left == 0 || cx.clock.now_ms() > until {
                return;
            }
            for o in self.tables_on(cx, &file, page, until).await {
                if left == 0 || read.contains(&(paper, o.id.clone())) {
                    continue;
                }
                left -= usize::from(
                    self.add_table(cx, &file, paper, "", &o, false, until, found)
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
        until: i64,
        found: &mut Vec<Found>,
    ) -> bool {
        let on: Vec<usize> = (0..found.len())
            .filter(|k| found[*k].paper == paper && lies_on(&found[*k].quads, o))
            .collect();
        if on.is_empty() && !always {
            return false;
        }
        let input = json!({ "file": file, "object": { "page": o.rect.page, "id": o.id } });
        let ms = left_of(cx, until);
        let Ok(t) = self
            .model
            .link()
            .call_within::<Table>(cx, "document.table", input, Some(ms))
            .await
        else {
            return false;
        };
        let Some(t) = cells(&t, o).map(Arc::new) else {
            return false;
        };
        for k in &on {
            found[*k].tables.push(t.clone());
        }
        if on.is_empty() {
            found.push(Found {
                ev: Evidence {
                    n: found.iter().map(|f| f.ev.n).max().unwrap_or(0) + 1,
                    paper_title: title.to_string(),
                    page: o.rect.page,
                    text: if t.caption.is_empty() {
                        t.label.clone()
                    } else {
                        t.caption.clone()
                    },
                },
                paper,
                passage: None,
                quads: vec![PageQuad::from_rect(
                    o.caption_rect.as_ref().unwrap_or(&o.rect),
                )],
                tables: vec![t],
            });
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_names_its_tables() {
        assert_eq!(named("What does Table 2 say about MLP?"), ["2"]);
        assert_eq!(named("Compare tables 1, and (Table IV)."), ["1", "IV"]);
        assert_eq!(named("Is there a table of results?"), Vec::<String>::new());
    }
}
