//! When nothing can be computed from a table, the model reads all of it: a question to a table
//! never ends without words. What it says is checked against the cells, and what is left out of
//! everything still says what the table holds.

use std::fmt::Write as _;

use ep_bus::{CommandError, Cx};
use ep_document_contract::{ObjectKind, ObjectRef, PageObjects, RowKind, Table};
use ep_inference_client::{Ask, Correction};
use ep_inference_contract::errors as inference;
use ep_text::tables::{CellTable, faults, without};
use ep_text::words;
use ep_types::{BlobRef, PageRect};
use ep_understanding_contract::{CellRef, CellRole};
use ep_understanding_core::{numbers, written};
use serde_json::{Value, json};

use super::objects::inside;
use super::prompts::PROMPTS;
use super::tables::grid;
use super::{Understanding, head, squash};

/// Characters of a table for a model that says how much it reads, and for one that does not.
/// Numbers take a token for one or two characters.
const LEAST: usize = 3_000;
const MOST: usize = 24_000;
/// Tokens for the instructions, the caption and the answer, twice: a correction holds it again.
const KEPT_FREE: u32 = 1_400;
/// Longest cell, caption and note shown.
const CELL: usize = 400;
const CAPTION: usize = 800;
/// Most cells marked for an answer.
const MARKED: usize = 12;

/// What is known of a table that cannot be computed on.
pub(super) struct Printed {
    label: String,
    caption: String,
    notes: String,
    cells: Vec<Vec<String>>,
    header_rows: usize,
    columns: Vec<String>,
    /// The words in its box, when its cells cannot be read.
    words: String,
}

/// What the model found in a table.
pub(super) struct Reading {
    pub(super) text: String,
    /// Whether the table gives it.
    pub(super) found: bool,
    pub(super) cells: Vec<CellRef>,
    pub(super) model: String,
}

impl Printed {
    fn new(table: &Table) -> Self {
        let g = grid(table);
        let mut cells = g.cells.clone();
        // The error under a coefficient belongs to it: "0.08 (0.004)".
        for (r, row) in table.rows.iter().enumerate() {
            if table.kinds.get(r) != Some(&RowKind::Error) {
                continue;
            }
            let Some(over) = (0..r)
                .rev()
                .find(|o| table.kinds.get(*o) != Some(&RowKind::Error))
            else {
                continue;
            };
            for (c, cell) in row.iter().enumerate() {
                let said = squash(&cell.text);
                if let Some(to) = cells[over].get_mut(c).filter(|_| !said.is_empty()) {
                    *to = format!("{to} {said}").trim().to_string();
                }
            }
        }
        let columns = if cells.is_empty() {
            vec![]
        } else {
            g.column_names()
        };
        Self {
            label: table.object.label.clone().unwrap_or_default(),
            caption: table.object.text.as_deref().map(squash).unwrap_or_default(),
            notes: squash(&table.notes.join(" ")),
            cells,
            header_rows: g.header_rows,
            columns,
            words: String::new(),
        }
    }

    fn body(&self) -> &[Vec<String>] {
        self.cells.get(self.header_rows..).unwrap_or_default()
    }

    fn compared(&self) -> Option<CellTable> {
        CellTable::new(&self.label, &self.caption, &self.cells, self.header_rows)
    }

    /// The table for the model in at most about `room` characters: all of it, or the rows that
    /// share words with the question and as many others as there is room for.
    fn shown(&self, question: &str, room: usize) -> String {
        let mut out = head(&self.caption, CAPTION).to_string();
        if !self.notes.is_empty() {
            out.push_str("\nNotes: ");
            out.push_str(head(&self.notes, CAPTION));
        }
        if self.body().is_empty() {
            let words = head(&self.words, room);
            out.push_str(
                "\nThe rows and columns could not be told apart. The words printed in the table, in reading order:\n",
            );
            out.push_str(words);
            return out;
        }
        // The column's name at every value is what a small model reads best.
        if let Some(t) = self.compared().map(|t| t.shown())
            && t.chars().count() <= room
        {
            return format!("{out}\n{t}");
        }
        let line = |r: &[String]| {
            let cells: Vec<&str> = r.iter().map(|c| head(c, CELL)).collect();
            cells.join(" | ")
        };
        let lines: Vec<String> = self.body().iter().map(|r| line(r)).collect();
        let heading = line(&self.columns);
        let asked: Vec<String> = words::words(&question.to_lowercase())
            .filter(|w| !words::is_stop(w))
            .collect();
        let shared = |l: &str| {
            let l = l.to_lowercase();
            let has: Vec<String> = words::words(&l).collect();
            asked.iter().filter(|a| has.contains(a)).count()
        };
        let mut order: Vec<usize> = (0..lines.len()).collect();
        order.sort_by_key(|i| std::cmp::Reverse(shared(&lines[*i])));
        let mut left = room.saturating_sub(heading.chars().count());
        let mut taken: Vec<usize> = vec![];
        for i in order {
            let long = lines[i].chars().count() + 1;
            if long > left && !taken.is_empty() {
                break;
            }
            left = left.saturating_sub(long);
            taken.push(i);
        }
        taken.sort_unstable();
        out.push_str("\nColumns: ");
        out.push_str(head(&heading, room));
        if taken.len() < lines.len() {
            let _ = write!(
                out,
                "\nOnly {} of the {} rows are shown here. Say so when the answer needs the others.",
                taken.len(),
                lines.len()
            );
        }
        for i in taken {
            out.push('\n');
            out.push_str(head(&lines[i], room));
        }
        out
    }

    /// Everything printed in the table: a number of an answer stands here.
    fn everything(&self) -> String {
        let cells: Vec<String> = self.cells.iter().map(|r| r.join(" | ")).collect();
        [
            self.caption.as_str(),
            &self.notes,
            &self.columns.join(" | "),
            &cells.join("\n"),
            &self.words,
        ]
        .join("\n")
    }

    /// What the table holds, said by code: for a question nobody could answer.
    pub(super) fn holds(&self) -> String {
        let list = |names: Vec<&str>| {
            let mut seen: Vec<&str> = vec![];
            for n in names {
                let n = n.trim();
                if !n.is_empty() && !seen.contains(&n) {
                    seen.push(n);
                }
            }
            let more = seen.len().saturating_sub(5);
            let mut said: Vec<String> = seen
                .iter()
                .take(5)
                .map(|n| head(n, 60).to_string())
                .collect();
            if more > 0 {
                said.push(format!("{more} more"));
            }
            match said.len() {
                0 | 1 => said.concat(),
                n => format!("{} and {}", said[..n - 1].join(", "), said[n - 1]),
            }
        };
        let columns = list(self.columns.iter().skip(1).map(String::as_str).collect());
        let rows = list(
            self.body()
                .iter()
                .filter_map(|r| r.first().map(String::as_str))
                .collect(),
        );
        match (columns.is_empty(), rows.is_empty()) {
            (false, false) => {
                format!("This table does not say that. It gives {columns} for {rows}.")
            }
            (false, true) => format!("This table does not say that. It gives {columns}."),
            (true, false) => format!("This table does not say that. It is about {rows}."),
            (true, true) if self.words.is_empty() => {
                "This table is printed as a picture, so its text cannot be read here. Look at it on the page."
                    .into()
            }
            (true, true) => {
                "This table does not say that, as far as its words can be read. Look at it on the page."
                    .into()
            }
        }
    }
}

/// Whether `part` stands in `text` as a whole: "0.3" does not stand in "0.31".
fn stands(text: &str, part: &str) -> bool {
    let edge = |c: Option<char>, beyond: Option<char>| match c {
        None => true,
        Some('.' | ',') => !beyond.is_some_and(|b| b.is_ascii_digit()),
        Some(c) => !c.is_alphanumeric(),
    };
    text.match_indices(part).any(|(at, _)| {
        let mut before = text[..at].chars().rev();
        let mut after = text[at + part.len()..].chars();
        edge(before.next(), before.next()) && edge(after.next(), after.next())
    })
}

/// A text for comparing: papers print "0.38◦C" and "−3" where a model writes "0.38 °C" and "-3".
fn alike(text: &str) -> String {
    text.to_lowercase()
        .replace(['◦', '∘', 'º'], "°")
        .replace(" °", "°")
        .replace('−', "-")
}

/// The cells an answer speaks of: values it says, of rows it names where it names any.
fn spoken_of(table: &Table, text: &str) -> Vec<CellRef> {
    let g = grid(table);
    let text = alike(text);
    let mut said: Vec<(usize, usize)> = vec![];
    for (r, row) in g.cells.iter().enumerate().skip(g.header_rows) {
        for (c, cell) in row.iter().enumerate() {
            let cell = alike(cell);
            let long = cell.chars().count();
            let telling = long > 1 || (c > 0 && cell.chars().any(|x| x.is_ascii_digit()));
            if telling && stands(&text, &cell) {
                said.push((r, c));
            }
        }
    }
    let named: Vec<usize> = said.iter().filter(|s| s.1 == 0).map(|s| s.0).collect();
    let values = said.iter().any(|s| s.1 > 0 && named.contains(&s.0));
    said.retain(|(r, c)| {
        if values {
            named.contains(r)
        } else {
            *c == 0 || named.is_empty()
        }
    });
    // A value that stands everywhere tells nothing.
    if said.len() > MARKED {
        return vec![];
    }
    said.into_iter()
        .filter_map(|(row, col)| {
            let cell = table.rows.get(row)?.get(col)?;
            Some(CellRef {
                row: u32::try_from(row).ok()?,
                col: u32::try_from(col).ok()?,
                text: squash(&cell.text),
                rect: cell.rect,
                role: if values && col == 0 {
                    CellRole::Used
                } else {
                    CellRole::Answer
                },
            })
        })
        .collect()
}

/// The answer in what a model wrote: the JSON it was asked for, or its words when it wrote none.
fn said(content: &str) -> Option<(bool, String)> {
    let content = content.trim();
    let (found, text) = match serde_json::from_str::<Value>(content) {
        Ok(v) => (
            v["found"].as_bool().unwrap_or(true),
            v["answer"].as_str()?.to_string(),
        ),
        Err(_) if content.starts_with(['{', '[', '`']) => return None,
        Err(_) => (true, content.to_string()),
    };
    let text = numbers::whole(&written::written(text.trim()));
    (!text.is_empty()).then_some((found, text))
}

/// Whether a failed question is worth asking in another way: the model answered, but not usably.
pub(super) fn unusable(e: &CommandError) -> bool {
    matches!(e, CommandError::Failed { kind, .. }
        if [inference::BAD_OUTPUT, inference::EMPTY_ANSWER, inference::RUNTIME_FAILED].contains(&kind.as_str()))
}

impl Understanding {
    /// A table of the page whose cells cannot be read, from the words in its box. None when the
    /// object is no table.
    pub(super) async fn words_of_table(
        &self,
        cx: &Cx,
        file: &BlobRef,
        object: &ObjectRef,
    ) -> Option<Printed> {
        let input = json!({ "file": file, "page": object.page });
        let here: PageObjects = self.link().call(cx, "document.objects", input).await.ok()?;
        let o = here
            .objects
            .into_iter()
            .find(|o| o.id == object.id && o.kind == ObjectKind::Table)?;
        Some(Printed {
            label: o.label.unwrap_or_default(),
            caption: o.text.as_deref().map(squash).unwrap_or_default(),
            notes: String::new(),
            cells: vec![],
            header_rows: 0,
            columns: vec![],
            words: self.words_in(cx, file, &o.rect).await,
        })
    }

    async fn words_in(&self, cx: &Cx, file: &BlobRef, rect: &PageRect) -> String {
        inside(&self.page(cx, file, rect.page).await, rect)
    }

    /// A table with its cells, and with its words when there are no rows to speak of.
    pub(super) async fn printed(&self, cx: &Cx, file: &BlobRef, table: &Table) -> Printed {
        let mut p = Printed::new(table);
        if p.body().is_empty() {
            let rect = PageRect {
                page: table.page,
                ..table.object.rect
            };
            p.words = self.words_in(cx, file, &rect).await;
        }
        p
    }

    /// The model reads the whole table and answers in words. Its statements are checked against
    /// the cells, corrected once, and what is still wrong is taken out.
    ///
    /// # Errors
    /// Those of `inference.complete` that no other question would help with.
    pub(super) async fn read_table(
        &self,
        cx: &Cx,
        question: &str,
        printed: &Printed,
        table: Option<&Table>,
    ) -> Result<Reading, CommandError> {
        let nothing = |model: String| Reading {
            text: printed.holds(),
            found: false,
            cells: vec![],
            model,
        };
        let everything = printed.everything();
        if printed.body().is_empty() && printed.words.is_empty() {
            return Ok(nothing(String::new()));
        }
        let reads = self.model.context(cx, "table.read").await;
        let room = usize::try_from(reads.saturating_sub(KEPT_FREE)).unwrap_or(0) * 3 / 2;
        let ask = Ask::prompt(
            "table.read",
            PROMPTS.get("table.read")?,
            format!("Question: {question}"),
        )
        .data(printed.shown(question, room.clamp(LEAST, MOST)))
        .schema(json!({
            "type": "object",
            "properties": { "found": { "type": "boolean" }, "answer": { "type": "string" } },
            "required": ["found", "answer"],
            "additionalProperties": false
        }));
        let first = match self.model.text(cx, ask.clone()).await {
            Ok(r) => r,
            Err(e) if unusable(&e) && !is_runtime(&e) => return Ok(nothing(String::new())),
            Err(e) => return Err(e),
        };
        let model = first.model;
        let Some((found, _)) = said(&first.content) else {
            return Ok(nothing(model));
        };
        let compared = printed.compared();
        let known = format!("{everything}\n{question}");
        let source = |_: &[u32]| (known.clone(), compared.iter().collect());
        let words = |content: &str| said(content).map(|(_, t)| t).unwrap_or_default();
        let wrong = |content: &str| -> Vec<String> {
            let text = words(content);
            let contradicted = faults(&text, &source);
            let mut out: Vec<String> = contradicted
                .iter()
                .map(|f| format!("\"{}\" - {}", f.sentence.trim(), f.why))
                .collect();
            let unknown = ep_text::numbers::missing(&text, &known);
            out.extend(
                unknown
                    .iter()
                    .map(|n| format!("{n} is not printed in the table")),
            );
            out
        };
        let how = Correction {
            task: "table.read.correct",
            words: &PROMPTS.get("table.read.correct")?.system,
            first: first.content,
        };
        let (content, _) = self
            .model
            .corrected(
                cx,
                ask,
                how,
                |c| said(c).map(|_| c.to_string()),
                wrong,
                String::clone,
            )
            .await?;
        let found = said(&content).map_or(found, |(f, _)| f);
        let text = words(&content);
        let (text, _) = without(&text, &faults(&text, &source));
        let (text, _) = numbers::supported(&text, &[&known]);
        if text.is_empty() {
            return Ok(nothing(model));
        }
        let cells = table
            .filter(|_| found)
            .map_or(vec![], |t| spoken_of(t, &text));
        Ok(Reading {
            text,
            found,
            cells,
            model,
        })
    }
}

/// The model or its server failed, which is no answer about the table.
fn is_runtime(e: &CommandError) -> bool {
    matches!(e, CommandError::Failed { kind, .. } if kind == inference::RUNTIME_FAILED)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn printed(rows: &[&str], header_rows: usize) -> Printed {
        let cells: Vec<Vec<String>> = rows
            .iter()
            .map(|r| r.split('|').map(String::from).collect())
            .collect();
        Printed {
            label: "Table 1".into(),
            caption: "Table 1. Doses.".into(),
            notes: String::new(),
            columns: cells.first().cloned().unwrap_or_default(),
            cells,
            header_rows,
            words: String::new(),
        }
    }

    #[test]
    fn a_table_that_does_not_fit_shows_the_rows_asked_about() {
        let rows: Vec<String> = (0..300).map(|i| format!("Site{i}|{i}.5|{i}.7")).collect();
        let mut all = vec!["Site|Dose|Yield"];
        all.extend(rows.iter().map(String::as_str));
        let p = printed(&all, 1);
        let t = p.shown("What is the dose at site217?", 600);
        assert!(t.contains("Site217 | 217.5 | 217.7"), "{t}");
        assert!(t.contains("of the 300 rows"), "{t}");
        assert!(t.contains("Columns: Site | Dose | Yield"), "{t}");
        assert!(t.chars().count() < 900, "{}", t.chars().count());
        let few = printed(&all[..4], 1).shown("dose?", 3000);
        assert!(
            few.contains("Site2") && !few.contains("rows are shown"),
            "{few}"
        );
    }

    #[test]
    fn what_a_table_holds_is_said_when_nothing_answers() {
        let p = printed(&["Site|Dose|Yield", "A|1|2", "B|3|4"], 1);
        assert_eq!(
            p.holds(),
            "This table does not say that. It gives Dose and Yield for A and B."
        );
        let mut p = printed(&[], 0);
        assert!(p.holds().contains("printed as a picture"));
        p.words = "a b".into();
        assert!(p.holds().contains("Look at it on the page"));
    }

    #[test]
    fn a_number_stands_whole() {
        assert!(stands("it is 0.3.", "0.3") && stands("0.3, then", "0.3"));
        assert!(!stands("it is 0.31", "0.3") && !stands("10.3", "0.3"));
        assert!(!stands("5.0.3", "0.3") && stands("(0.3)", "0.3"));
    }

    #[test]
    fn a_degree_and_a_minus_are_compared_however_they_are_written() {
        assert!(stands(&alike("It is 0.385 °C."), &alike("0.385◦C")));
        assert!(stands(&alike("from -3 to 2"), &alike("−3")));
    }

    #[test]
    fn an_answer_is_read_from_json_or_words() {
        assert_eq!(
            said(r#"{"found": false, "answer": "No."}"#),
            Some((false, "No.".into()))
        );
        assert_eq!(said("It is A."), Some((true, "It is A.".into())));
        assert_eq!(said(r#"{"found": true, "ans"#), None);
        assert_eq!(said(r#"{"found": true, "answer": " "}"#), None);
    }
}
