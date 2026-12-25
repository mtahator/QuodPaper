//! The cross-paper matrix (plan 2026-12-12 C9): one cell, from one paper's own passages, kept only
//! with a quote that stands in the passage it names. A cell costs a question to the model, so it is
//! kept with its paper (`workspace.save_matrix`) and with everything it was made from.

use ep_bus::{CommandError, Cx};
use ep_inference_client::Said;
use ep_knowledge_contract::{
    CellStatus, KeptCell, MatrixCell, MatrixCellRequest, MatrixKept, MatrixKeptRequest, MatrixKind,
    PassageHit, PassageSearch, Scope, errors,
};
use ep_knowledge_core::squash;
use ep_types::PaperId;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{Knowledge, PROMPTS, ask};

/// The task of one cell.
const TASK: &str = "matrix.cell";
/// Cells asked for at the same time, when a server answers.
const AT_ONCE: usize = 4;
/// Most cells kept with one paper; the oldest go first.
const KEPT: usize = 400;

/// Passages shown to the model at one look.
const PASSAGES: usize = 6;
/// Looks at a paper before a cell is *Not stated*: the second is at the next passages.
const LOOKS: usize = 2;
/// Characters of one passage shown.
const SHOWN: usize = 1_600;

/// The question of a column.
fn question(kind: MatrixKind, custom: Option<&str>) -> Result<String, CommandError> {
    Ok(match kind {
        MatrixKind::Datasets => "Which datasets does this paper use?".into(),
        MatrixKind::Metrics => "Which evaluation metrics does this paper report?".into(),
        MatrixKind::Baselines => "Which baselines or methods does this paper compare against?".into(),
        MatrixKind::Hyperparameters => "Which hyperparameters (learning rate, batch size, epochs, model size) does this paper use?".into(),
        MatrixKind::Population => "What population or participants were studied?".into(),
        MatrixKind::Intervention => "What intervention or exposure was studied?".into(),
        MatrixKind::Comparison => "What was the intervention compared with (control or comparison group)?".into(),
        MatrixKind::Outcome => "Which outcomes were measured?".into(),
        MatrixKind::Custom => {
            let q = custom.map(str::trim).unwrap_or_default();
            if q.is_empty() {
                return Err(CommandError::failed(errors::NOTHING_TO_FIND, "a custom column needs a question"));
            }
            q.to_string()
        }
    })
}

/// Letters and digits a quote needs to mean something.
const QUOTED: usize = 6;

/// Whether a quote stands in a passage word for word, long enough to mean it.
#[must_use]
pub(crate) fn stands_in(passage: &str, quote: &str) -> bool {
    let quote = quote.trim_matches(['"', '“', '”', '…', '.', ' ']);
    ep_text::quote::stands(passage, quote, QUOTED)
}

/// A cell and what it was made from.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Made {
    question: String,
    model: String,
    prompt: String,
    cell: MatrixCell,
}

/// The cells of one paper, made from `file`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Cells {
    file: String,
    cells: Vec<Made>,
}

impl Cells {
    /// The cell of this question by this model and prompt; when the model is not known (none is
    /// there now), the newest.
    fn find(&self, question: &str, model: &str, prompt: &str) -> Option<&MatrixCell> {
        self.cells
            .iter()
            .rev()
            .find(|m| {
                m.question == question
                    && m.prompt == prompt
                    && (model.is_empty() || m.model == model)
            })
            .map(|m| &m.cell)
    }

    fn put(&mut self, made: Made) {
        self.cells.retain(|m| {
            m.prompt == made.prompt && (m.question != made.question || m.model != made.model)
        });
        self.cells.push(made);
        let over = self.cells.len().saturating_sub(KEPT);
        self.cells.drain(..over);
    }
}

fn not_stated(paper: PaperId, model: String) -> MatrixCell {
    MatrixCell {
        paper,
        status: CellStatus::NotStated,
        value: None,
        quote: None,
        page: None,
        quads: vec![],
        model,
    }
}

impl Knowledge {
    /// One cell of the matrix: the kept one, else a new one, which is then kept.
    ///
    /// # Errors
    /// An empty custom question, or the errors of the search or the model.
    pub async fn matrix_cell(
        &self,
        cx: &Cx,
        i: MatrixCellRequest,
    ) -> Result<MatrixCell, CommandError> {
        let asked = question(i.column.kind, i.column.question.as_deref())?;
        let file = self.item(cx, i.paper).await?.file.hash.to_string();
        let (model, prompt) = (self.model.who(cx, TASK).await, PROMPTS.used(TASK));
        if !i.again
            && let Some(c) = self
                .cells(cx, i.paper, &file)
                .await
                .unwrap_or_default()
                .find(&asked, &model, &prompt)
        {
            return Ok(c.clone());
        }
        let hits = self
            .search(
                cx,
                PassageSearch {
                    query: asked.clone(),
                    scope: Scope {
                        papers: Some(vec![i.paper]),
                        collection: None,
                    },
                    limit: u32::try_from(PASSAGES * LOOKS).ok(),
                    kinds: vec![],
                },
            )
            .await?
            .hits;
        let mut cell = not_stated(i.paper, String::new());
        for some in hits.chunks(PASSAGES).take(LOOKS) {
            cell = self.look(cx, i.paper, &asked, some).await?;
            if cell.status == CellStatus::Stated {
                break;
            }
        }
        // Nothing was asked when no passage was found: there is nothing to keep.
        if !hits.is_empty() {
            let made = Made {
                question: asked,
                model: if model.is_empty() {
                    cell.model.clone()
                } else {
                    model
                },
                prompt,
                cell: cell.clone(),
            };
            self.keep_cell(cx, i.paper, file, made).await;
        }
        Ok(cell)
    }

    /// The cells of a matrix that are there; the model is not asked.
    ///
    /// # Errors
    /// An empty custom question, or the errors of the library.
    pub async fn matrix_kept(
        &self,
        cx: &Cx,
        i: MatrixKeptRequest,
    ) -> Result<MatrixKept, CommandError> {
        let asked = i
            .columns
            .iter()
            .map(|c| question(c.kind, c.question.as_deref()))
            .collect::<Result<Vec<_>, _>>()?;
        let prompt = PROMPTS.used(TASK);
        let (mut cells, mut at_once) = (vec![], AT_ONCE);
        for paper in i.papers {
            // A paper that was removed meanwhile has no cells.
            let Some(item) = self.item_there(cx, paper).await? else {
                continue;
            };
            // Another model may answer for a paper that stays on this computer.
            let (own, _mark) = self.about(cx, &item.id).await;
            let model = self.model.who(&own, TASK).await;
            at_once = at_once.min(self.model.at_once(&own, TASK).await);
            let file = item.file.hash.to_string();
            let kept = self.cells(&own, paper, &file).await.unwrap_or_default();
            for (column, q) in (0..).zip(&asked) {
                if let Some(c) = kept.find(q, &model, &prompt) {
                    cells.push(KeptCell {
                        column,
                        cell: c.clone(),
                    });
                }
            }
        }
        Ok(MatrixKept {
            cells,
            at_once: u32::try_from(at_once).unwrap_or(1).max(1),
        })
    }

    /// The cells kept for this file of a paper; none when the file is another one now.
    /// An error when they are there and cannot be read.
    async fn cells(&self, cx: &Cx, paper: PaperId, file: &str) -> Result<Cells, CommandError> {
        let kept: Vec<Value> = self
            .call(cx, "workspace.get_matrices", json!({ "papers": [paper] }))
            .await?;
        Ok(kept
            .into_iter()
            .next()
            .and_then(|mut d| serde_json::from_value::<Cells>(d["data"].take()).ok())
            .filter(|c| c.file == file)
            .unwrap_or_else(|| Cells {
                file: file.to_owned(),
                cells: vec![],
            }))
    }

    /// Keep a cell with its paper. One that cannot be kept is right all the same.
    async fn keep_cell(&self, cx: &Cx, paper: PaperId, file: String, made: Made) {
        // Cells of one paper are made side by side: each is added to what is there.
        let _one = self.keeping_cells.lock().await;
        let mut all = match self.cells(cx, paper, &file).await {
            Ok(all) => all,
            // Written now, this one cell would take the place of all the others.
            Err(e) => return tracing::warn!(%e, "a cell of the matrix was not kept"),
        };
        all.put(made);
        let kept: Result<(), _> = self
            .call(
                cx,
                "workspace.save_matrix",
                json!({ "paper": paper, "data": all }),
            )
            .await;
        if let Err(e) = kept {
            tracing::warn!(%e, "a cell of the matrix was not kept");
        }
    }

    /// What these passages say to a question.
    async fn look(
        &self,
        cx: &Cx,
        paper: PaperId,
        asked: &str,
        hits: &[PassageHit],
    ) -> Result<MatrixCell, CommandError> {
        let data = hits
            .iter()
            .enumerate()
            .map(|(n, h)| {
                let text: String = h.passage.text.chars().take(SHOWN).collect();
                format!(
                    "[{}] (page {}) {}",
                    n + 1,
                    h.passage.pages[0],
                    squash(&text)
                )
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        let schema = json!({
            "type": "object",
            "properties": {
                "stated": { "type": "boolean" },
                "value": { "type": "string", "maxLength": 200 },
                "passage": { "type": "integer", "minimum": 0, "maximum": hits.len() },
                "quote": { "type": "string", "maxLength": 400 }
            },
            "required": ["stated", "value", "passage", "quote"],
            "additionalProperties": false
        });
        let told = ask("matrix.cell", format!("Question: {asked}"), schema)?;
        let Said { value: said, model } = self.model.json::<Value>(cx, told.data(data)).await?;
        let stated = said["stated"].as_bool().unwrap_or(false);
        let value = squash(said["value"].as_str().unwrap_or_default());
        let quote = squash(said["quote"].as_str().unwrap_or_default());
        let hit = said["passage"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .and_then(|n| n.checked_sub(1))
            .and_then(|n| hits.get(n));
        match hit {
            Some(h)
                if stated
                    && !value.is_empty()
                    && stands_in(&h.passage.text, &quote)
                    && ep_text::numbers::missing(&value, &h.passage.text).is_empty() =>
            {
                Ok(MatrixCell {
                    paper,
                    status: CellStatus::Stated,
                    value: Some(value),
                    quote: Some(quote),
                    page: Some(h.passage.pages[0]),
                    quads: h.passage.quads.clone(),
                    model,
                })
            }
            _ => Ok(not_stated(paper, model)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quote_stands_only_when_it_is_the_paper_s_words() {
        let p = "We evaluate on  ImageNet-1k and\nCIFAR-10, reporting top-1 accuracy.";
        assert!(stands_in(p, "evaluate on ImageNet-1k and CIFAR-10"));
        assert!(stands_in(p, "\u{201c}reporting top-1 accuracy.\u{201d}"));
        assert!(!stands_in(p, "evaluated on ImageNet"));
        assert!(!stands_in(p, "and"));
    }
}
