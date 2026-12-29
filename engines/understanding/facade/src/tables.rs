//! `understanding.table_answer` (P1.M5.UND.6): the model says which cells and which operation, with
//! names taken from the table (enforced schema); everything else is computed. What cannot be
//! computed is read from the whole table (`table_read.rs`).

use std::fmt::Write as _;
use std::time::Instant;

use ep_bus::{CommandError, Cx};
use ep_document_contract::{ObjectRef, Table};
use ep_inference_client::{Ask, Said};
use ep_text::words;
use ep_types::BlobRef;
use ep_understanding_contract::{
    CellRef, CellRole, TableAnswer, TableQuestion, TableReason, TableStatus, errors,
};
use ep_understanding_core::table::{ALL, Grid, Op, Plan, Refusal, Test, Where};
use serde_json::{Value, json};

use super::prompts::PROMPTS;
use super::table_read::unusable;
use super::{Understanding, head, ms, squash};

/// Longest question, and cell in the table shown to the model.
const QUESTION: usize = 400;
const CELL: usize = 48;
/// A table with more cells than this is shown with the first cells of its rows only, which name
/// them: a plan needs the names, and reading every value takes longer than an answer may wait.
const CELLS: usize = 200;
const NAMING: usize = 6;

/// "c2: Error (K)".
fn keyed(prefix: char, names: &[String]) -> Vec<String> {
    names
        .iter()
        .enumerate()
        .map(|(i, n)| format!("{prefix}{}: {}", i + 1, head(&n.replace('"', "'"), 60)))
        .collect()
}

/// The cells to compute on.
pub(crate) fn grid(t: &Table) -> Grid {
    Grid {
        cells: t.texts(),
        header_rows: (t.header_rows as usize).min(t.rows.len().saturating_sub(1)),
        units: t.units.clone(),
    }
}

/// The table as text, rows with their keys.
fn shown(g: &Grid) -> String {
    let columns = keyed('c', &g.column_names());
    let rows = g.row_names();
    let width = columns.len();
    let naming = if width * rows.len() > CELLS {
        NAMING.min(width)
    } else {
        width
    };
    let mut out = format!("Columns: {}\n", columns.join(" | "));
    if naming < width {
        let _ = writeln!(
            out,
            "Of every row only the first {naming} cells are shown; the others hold values too."
        );
    }
    for (i, r) in g.cells[g.header_rows..].iter().enumerate() {
        let cells: Vec<&str> = r.iter().take(naming).map(|c| head(c, CELL)).collect();
        let _ = writeln!(
            out,
            "r{}: {} | {}",
            i + 1,
            head(&rows[i], CELL),
            cells.join(" | ")
        );
    }
    out
}

/// The plan's schema: only names the table has.
fn schema(columns: &[String], rows: &[String]) -> Value {
    let ops: Vec<&str> = Op::NAMES.iter().map(|(n, _)| *n).collect();
    let tests: Vec<&str> = Test::NAMES.iter().map(|(n, _)| *n).collect();
    let with_all = |names: &[String]| -> Vec<String> {
        std::iter::once(ALL.to_string())
            .chain(names.iter().cloned())
            .collect()
    };
    json!({
        "type": "object",
        "properties": {
            "operation": { "type": "string", "enum": ops },
            "columns": { "type": "array", "items": { "type": "string", "enum": with_all(columns) }, "minItems": 1, "maxItems": 6 },
            "rows": { "type": "array", "items": { "type": "string", "enum": with_all(rows) }, "minItems": 1, "maxItems": 12 },
            "conditions": { "type": "array", "maxItems": 2, "items": {
                "type": "object",
                "properties": {
                    "column": { "type": "string", "enum": columns },
                    "test": { "type": "string", "enum": tests },
                    "value": { "type": "string", "maxLength": 40 }
                },
                "required": ["column", "test", "value"], "additionalProperties": false
            } }
        },
        "required": ["operation", "columns", "rows", "conditions"],
        "additionalProperties": false
    })
}

/// What the model said, as a plan.
fn read_plan(v: &Value, columns: &[String], rows: &[String]) -> Plan {
    let pick = |key: &str, names: &[String]| -> Vec<usize> {
        let said: Vec<&str> = v[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if said.contains(&ALL) {
            return vec![];
        }
        let mut out = vec![];
        for s in said {
            if let Some(i) = names.iter().position(|n| n == s)
                && !out.contains(&i)
            {
                out.push(i);
            }
        }
        out
    };
    Plan {
        op: v["operation"]
            .as_str()
            .and_then(Op::named)
            .unwrap_or(Op::None),
        columns: pick("columns", columns),
        rows: pick("rows", rows),
        conditions: v["conditions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| {
                let column = c["column"].as_str()?;
                let test = c["test"].as_str()?;
                Some(Where {
                    column: columns.iter().position(|n| n == column)?,
                    test: Test::NAMES.iter().find(|(n, _)| *n == test)?.1,
                    value: c["value"].as_str()?.to_string(),
                })
            })
            .collect(),
    }
}

impl Understanding {
    pub(crate) async fn table(
        &self,
        cx: &Cx,
        file: &BlobRef,
        object: &ObjectRef,
    ) -> Result<Table, CommandError> {
        let input = json!({ "file": file, "object": object });
        match self.link().call::<Table>(cx, "document.table", input).await {
            Err(CommandError::Failed { kind, message }) if kind == "no_object" => {
                Err(CommandError::failed(errors::NOT_A_TABLE, message))
            }
            r => r,
        }
    }

    /// `understanding.table_answer`: computed from the cells where that is possible; otherwise the
    /// model reads the whole table, unless `exact` is asked for.
    ///
    /// # Errors
    /// No question, no table, or the errors of `inference.complete`. With `exact` also a table
    /// that is too large.
    pub async fn table_answer(
        &self,
        cx: &Cx,
        i: TableQuestion,
    ) -> Result<TableAnswer, CommandError> {
        let started = Instant::now();
        let question = head(i.question.trim(), QUESTION).to_string();
        if question.is_empty() {
            return Err(CommandError::failed(
                errors::EMPTY_QUESTION,
                "ask something about the table",
            ));
        }
        let (table, printed) = match self.table(cx, &i.file, &i.object).await {
            Ok(t) => {
                let p = self.printed(cx, &i.file, &t).await;
                (Some(t), p)
            }
            Err(CommandError::Failed { kind, message })
                if kind == errors::NOT_A_TABLE && !i.exact =>
            {
                match self.words_of_table(cx, &i.file, &i.object).await {
                    Some(p) => (None, p),
                    None => return Err(CommandError::Failed { kind, message }),
                }
            }
            Err(e) => return Err(e),
        };
        let computed = match &table {
            Some(t) => self.compute(cx, &question, t).await,
            None => Err(CommandError::failed(errors::NOT_A_TABLE, "no cells")),
        };
        let mut out = match computed {
            Ok(a) if i.exact || a.status == TableStatus::Computed => {
                return Ok(TableAnswer {
                    total_ms: ms(started),
                    ..a
                });
            }
            Ok(a) => a,
            Err(e) if i.exact => return Err(e),
            Err(e) if !unusable(&e) && !no_plan(&e) => return Err(e),
            Err(_) => refused(&question),
        };
        let read = self
            .read_table(cx, &question, &printed, table.as_ref())
            .await?;
        out.op = "read".into();
        out.text = read.text;
        out.cells = read.cells;
        if !read.model.is_empty() {
            out.model = read.model;
        }
        (out.status, out.reason) = if read.found {
            (TableStatus::Read, None)
        } else {
            (
                TableStatus::NotInTable,
                out.reason.or(Some(TableReason::NotInTable)),
            )
        };
        out.total_ms = ms(started);
        Ok(out)
    }

    /// The model says which cells and which operation; the rest is computed. An answer without
    /// text says why the cells do not give it.
    async fn compute(
        &self,
        cx: &Cx,
        question: &str,
        table: &Table,
    ) -> Result<TableAnswer, CommandError> {
        let g = grid(table);
        if g.cells.len() < 2 {
            return Err(CommandError::failed(
                errors::NOT_A_TABLE,
                "no cells were found",
            ));
        }
        if !g.fits() {
            return Err(CommandError::failed(
                errors::TOO_LARGE,
                "the table is too large to be asked",
            ));
        }
        let (columns, rows) = (keyed('c', &g.column_names()), keyed('r', &g.row_names()));
        let caption = table.object.text.as_deref().map(squash).unwrap_or_default();
        let ask = Ask::prompt(
            "table.plan",
            PROMPTS.get("table.plan")?,
            format!("Question: {question}"),
        )
        .data(format!("{}\n{}", head(&caption, 400), shown(&g)))
        .schema(schema(&columns, &rows));
        let Said { value: said, model } = self.model.json::<Value>(cx, ask).await?;
        let plan = g.narrowed(read_plan(&said, &columns, &rows), question);
        let mut out = TableAnswer {
            op: plan.op.name().into(),
            model,
            ..refused(question)
        };
        // The cells one after another are no answer to "what does it show?", nor is the number of
        // all rows one to a question that names nothing of the table.
        let named = names_one_of(question, &g.column_names())
            || names_one_of(question, &g.row_names())
            || names_one_of(question, &["row".into()]);
        let beside = |cells: usize| {
            let unnamed = plan.conditions.is_empty() && !named;
            match plan.op {
                Op::Value | Op::List => g.mostly(cells) || unnamed && cells > 1,
                Op::Count => unnamed,
                _ => false,
            }
        };
        match g.answer(&plan) {
            Ok(a) if beside(a.cells.len()) => out.reason = Some(TableReason::NotInTable),
            Ok(a) => {
                out.status = TableStatus::Computed;
                out.text = a.text;
                out.value = a.value;
                out.unit = a.unit;
                out.cells = a
                    .cells
                    .iter()
                    .map(|u| {
                        let c = &table.rows[u.row][u.col];
                        CellRef {
                            row: u32::try_from(u.row).unwrap_or(0),
                            col: u32::try_from(u.col).unwrap_or(0),
                            text: squash(&c.text),
                            rect: c.rect,
                            role: if u.answer {
                                CellRole::Answer
                            } else {
                                CellRole::Used
                            },
                        }
                    })
                    .collect();
            }
            Err(why) => {
                out.reason = Some(match why {
                    Refusal::NotInTable => TableReason::NotInTable,
                    Refusal::NotNumbers => TableReason::NotNumbers,
                    Refusal::DifferentUnits => TableReason::DifferentUnits,
                    Refusal::NotTwo => TableReason::NotTwo,
                });
            }
        }
        Ok(out)
    }
}

/// Whether a question has a word of these names, also in the plural.
fn names_one_of(question: &str, names: &[String]) -> bool {
    let telling = |t: &str| -> Vec<String> {
        words::words(&t.to_lowercase())
            .filter(|w| !words::is_stop(w))
            .collect()
    };
    let asked = telling(question);
    let same = |a: &str, b: &str| {
        a == b || a.strip_suffix('s') == Some(b) || b.strip_suffix('s') == Some(a)
    };
    names
        .iter()
        .flat_map(|n| telling(n))
        .any(|n| asked.iter().any(|a| same(a, &n)))
}

/// An answer that is not there yet.
fn refused(question: &str) -> TableAnswer {
    TableAnswer {
        question: question.into(),
        text: String::new(),
        op: Op::None.name().into(),
        cells: vec![],
        value: None,
        unit: None,
        status: TableStatus::NotInTable,
        reason: None,
        model: String::new(),
        total_ms: 0,
    }
}

/// The table is not one to plan on: it can still be read.
fn no_plan(e: &CommandError) -> bool {
    matches!(e, CommandError::Failed { kind, .. }
        if [errors::NOT_A_TABLE, errors::TOO_LARGE].contains(&kind.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_names_only_what_the_table_has() {
        let columns = keyed('c', &["Model".into(), "Error".into()]);
        let rows = keyed('r', &["A".into(), "A".into()]);
        assert_eq!(rows, ["r1: A", "r2: A"], "equal names stay apart");
        let p = read_plan(
            &json!({ "operation": "ratio", "columns": ["c2: Error", "c9: x"], "rows": ["r2: A", "r1: A", "r2: A"],
                "conditions": [{ "column": "c2: Error", "test": "above", "value": "1" }, { "column": "zz", "test": "above", "value": "1" }] }),
            &columns,
            &rows,
        );
        assert_eq!((p.op, p.conditions.len()), (Op::Ratio, 1));
        assert_eq!((p.columns, p.rows), (vec![1], vec![1, 0]));
        let p = read_plan(
            &json!({ "operation": "guess", "columns": ["all"], "rows": ["all", "r1: A"] }),
            &columns,
            &rows,
        );
        assert_eq!((p.op, p.columns.len(), p.rows.len()), (Op::None, 0, 0));
    }

    #[test]
    fn a_list_is_asked_for_by_name() {
        let names = ["Model".to_string(), "RMSE (K)".to_string()];
        assert!(names_one_of("List all models", &names));
        assert!(names_one_of("What are the RMSE values?", &names));
        assert!(!names_one_of("What does this table show?", &names));
    }

    #[test]
    fn standard_errors_are_not_entries_and_merged_headings_name_their_columns() {
        let cell = |text: &str, span: u32| {
            serde_json::from_value::<ep_document_contract::Cell>(json!({
                "text": text, "span": span,
                "rect": { "page": 1, "x0": 0.0, "y0": 0.0, "x1": 1.0, "y1": 1.0 }
            }))
            .unwrap_or_else(|_| unreachable!())
        };
        let t: Table = serde_json::from_value(json!({
            "object": { "id": "t", "kind": "table", "rect": { "page": 1, "x0": 0.0, "y0": 0.0, "x1": 1.0, "y1": 1.0 }, "score": 1.0, "order": 0 },
            "page": 1,
            "rows": [
                [cell("", 1), cell("Wage", 2), cell("", 0)],
                [cell("Variable", 1), cell("(1)", 1), cell("(2)", 1)],
                [cell("Education", 1), cell("0.08", 1), cell("0.06", 1)],
                [cell("", 1), cell("(0.004)", 1), cell("(0.005)", 1)],
            ],
            "header_rows": 2,
            "units": [null, null, null],
            "csv": "",
            "kinds": ["header", "header", "data", "error"],
        }))
        .unwrap_or_else(|e| panic!("{e}"));
        let g = grid(&t);
        assert_eq!(g.column_names(), ["Variable", "Wage (1)", "Wage (2)"]);
        assert_eq!(g.cells[3], ["", "", ""]);
        assert_eq!(g.cells[2], ["Education", "0.08", "0.06"]);
    }
}
