//! The cross-paper matrix (plan 2026-12-12 C9): one cell, from one paper's own passages, kept only
//! with a quote that stands in the passage it names. A cell costs a question to the model, so it is
//! kept with its paper (`workspace.save_matrix`) and with everything it was made from.

use ep_bus::{CommandError, Cx};
use ep_inference_client::Said;
use ep_knowledge_contract::{
    CellQuote, CellStatus, KeptCell, MatrixCell, MatrixCellRequest, MatrixKept, MatrixKeptRequest,
    MatrixKind, MeaningsRequest, Passage, PassageSearch, Role, Scope, errors,
};
use ep_knowledge_core::named::{self, Name};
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
/// Looks when more passages of the text may hold the answer than the search found.
const MOST_LOOKS: usize = 3;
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
        names: None,
        model,
    }
}

/// A question about one paper.
struct Asked {
    question: String,
    /// What it asks about by name.
    names: Vec<Name>,
}

/// What a look at some passages gave.
struct Looked {
    cell: MatrixCell,
    /// The model had an answer, but nothing it gave proves it.
    claimed: bool,
}

/// The passages to show, the best first: those a search found and those whose words may hold the
/// answer in turn, each once.
fn in_turn(found: Vec<Passage>, may: &[&Passage]) -> Vec<Passage> {
    let mut out: Vec<Passage> = vec![];
    let mut found = found.into_iter();
    let mut may = may.iter();
    loop {
        let (a, b) = (found.next(), may.next().map(|p| (*p).clone()));
        if a.is_none() && b.is_none() {
            return out;
        }
        for p in [a, b].into_iter().flatten() {
            if !out.iter().any(|x| x.n == p.n) {
                out.push(p);
            }
        }
    }
}

/// The part of a passage that is shown: all of it, or what stands around the thing asked about.
fn shown(text: &str, names: &[Name]) -> String {
    let from = if text.chars().count() <= SHOWN {
        0
    } else {
        named::sentence(names, text)
            .and_then(|s| text.find(s))
            .map_or(0, |at| {
                let before = text[..at].chars().count();
                before.saturating_sub(SHOWN / 2)
            })
    };
    squash(&text.chars().skip(from).take(SHOWN).collect::<String>())
}

/// Words of a passage, and where it is.
fn from_passage(p: &Passage, words: &str) -> CellQuote {
    CellQuote {
        quote: squash(words),
        page: p.pages[0],
        quads: p.quads.clone(),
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
        let known: Vec<(String, String)> = self
            .meanings(
                cx,
                MeaningsRequest {
                    paper: Some(i.paper),
                    ..MeaningsRequest::default()
                },
            )
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|m| (m.short, m.long))
            .collect();
        let question = Asked {
            names: named::names(&asked, &known),
            question: asked.clone(),
        };
        // The whole text is looked through too: a search ranks low what is named once in passing.
        let all = self.passages_of(cx, i.paper).await?;
        let all: Vec<&Passage> = all.iter().filter(|p| p.role != Role::References).collect();
        let texts: Vec<&str> = all.iter().map(|p| p.text.as_str()).collect();
        let may: Vec<&Passage> = named::places(&asked, &question.names, &texts)
            .into_iter()
            .map(|at| all[at])
            .collect();
        let mut show = in_turn(hits.into_iter().map(|h| h.passage).collect(), &may);
        if show.is_empty() {
            // No word of the question is in the paper, which may say it in other words.
            show = all.iter().take(PASSAGES).map(|p| (*p).clone()).collect();
        }
        let of_may = |p: &Passage| may.iter().any(|m| m.n == p.n);
        let mut cell = not_stated(i.paper, String::new());
        let mut claimed = false;
        let mut read = 0;
        for (n, some) in show.chunks(PASSAGES).take(MOST_LOOKS).enumerate() {
            if n >= LOOKS && !some.iter().any(of_may) {
                break;
            }
            let looked = self.look(cx, i.paper, &question, some).await?;
            read += some.len();
            claimed |= looked.claimed;
            // An answer without a proof stands until one with a proof comes.
            if looked.cell.status != CellStatus::NotStated || cell.status == CellStatus::NotStated {
                cell = looked.cell;
            }
            if cell.status == CellStatus::Stated {
                break;
            }
        }
        if cell.status != CellStatus::Stated {
            cell.names = may
                .iter()
                .find_map(|p| Some(from_passage(p, named::sentence(&question.names, &p.text)?)));
            let unread = show.iter().skip(read).any(of_may);
            if claimed || unread || cell.names.is_some() {
                cell.status = CellStatus::Unproven;
            }
        }
        // Nothing was asked of a paper without text: there is nothing to keep.
        if !show.is_empty() {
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
        asked: &Asked,
        shown_now: &[Passage],
    ) -> Result<Looked, CommandError> {
        let data = shown_now
            .iter()
            .enumerate()
            .map(|(n, p)| {
                format!(
                    "[{}] (page {}) {}",
                    n + 1,
                    p.pages[0],
                    shown(&p.text, &asked.names)
                )
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        let most = shown_now.len();
        let schema = json!({
            "type": "object",
            "properties": {
                "stated": { "type": "boolean" },
                "value": { "type": "string", "maxLength": 200 },
                "passage": { "type": "integer", "minimum": 0, "maximum": most },
                "quote": { "type": "string", "maxLength": 400 },
                "names_passage": { "type": "integer", "minimum": 0, "maximum": most },
                "names": { "type": "string", "maxLength": 400 }
            },
            "required": ["stated", "value", "passage", "quote"],
            "additionalProperties": false
        });
        let question = format!("Question: {}", asked.question);
        let told = ask("matrix.cell", question, schema)?;
        let Said { value: said, model } = self.model.json::<Value>(cx, told.data(data)).await?;
        let value = squash(said["value"].as_str().unwrap_or_default());
        if !said["stated"].as_bool().unwrap_or(false) || value.is_empty() {
            return Ok(Looked {
                cell: not_stated(paper, model),
                claimed: false,
            });
        }
        // The words of a passage, when they are its words.
        let quoted = |words: &str, passage: &str| {
            let quote = squash(said[words].as_str().unwrap_or_default());
            let at = usize::try_from(said[passage].as_u64()?).ok()?;
            let p = shown_now.get(at.checked_sub(1)?)?;
            stands_in(&p.text, &quote).then_some((quote, p))
        };
        let names_it = |text: &str| named::named(&asked.names, text) > 0;
        let nothing = Looked {
            cell: not_stated(paper, model.clone()),
            claimed: true,
        };
        let Some((quote, p)) = quoted("quote", "passage") else {
            return Ok(nothing);
        };
        // A quote that does not name what was asked about needs the words that do: those the model
        // gives, or a sentence beside the quote.
        let names = if asked.names.is_empty() || names_it(&quote) {
            None
        } else {
            quoted("names", "names_passage")
                .filter(|(q, _)| names_it(q))
                .map(|(quote, p)| from_passage(p, &quote))
                .or_else(|| {
                    Some(from_passage(
                        p,
                        named::beside(&asked.names, &p.text, &quote)?,
                    ))
                })
        };
        let beside = names.as_ref().map_or("", |n| n.quote.as_str());
        if !ep_text::numbers::missing(&value, &format!("{} {beside}", p.text)).is_empty() {
            return Ok(nothing);
        }
        let proven = asked.names.is_empty() || names.is_some() || names_it(&quote);
        Ok(Looked {
            cell: MatrixCell {
                paper,
                status: if proven {
                    CellStatus::Stated
                } else {
                    CellStatus::Unproven
                },
                value: Some(value),
                quote: Some(quote),
                page: Some(p.pages[0]),
                quads: p.quads.clone(),
                names,
                model,
            },
            claimed: true,
        })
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
