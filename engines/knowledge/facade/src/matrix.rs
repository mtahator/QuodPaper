//! The cross-paper matrix (plan 2026-12-12 C9): one cell, from one paper's own passages, kept only
//! with a quote that stands in the passage it names.

use ep_bus::{CommandError, Cx};
use ep_inference_contract::{LlmRequest, LlmResponse, Message};
use ep_knowledge_contract::{
    CellStatus, MatrixCell, MatrixCellRequest, MatrixKind, PassageSearch, Scope, errors,
};
use serde_json::{Value, json};

use crate::{Knowledge, failed};

/// Passages shown to the model for one cell.
const PASSAGES: u32 = 6;
/// Characters of one passage shown.
const SHOWN: usize = 1_600;

const SYSTEM: &str = "You fill one cell of a table that compares research papers. You are given numbered passages from ONE paper and a question. Answer only from these passages. If they do not answer it, set stated to false. If they do, give a short value (a few words, the paper's own terms), the number of the passage, and a quote copied word for word from that passage that shows the value. Never guess and never use what you know from elsewhere.";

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
                return Err(failed(errors::NOTHING_TO_FIND, "a custom column needs a question"));
            }
            q.to_string()
        }
    })
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether a quote stands in a passage word for word (spaces aside), long enough to mean it.
#[must_use]
pub(crate) fn stands_in(passage: &str, quote: &str) -> bool {
    let q = squash(quote.trim_matches(['"', '“', '”', '…', '.', ' ']));
    q.chars().count() >= 8 && squash(passage).contains(&q)
}

impl Knowledge {
    /// One cell of the matrix.
    ///
    /// # Errors
    /// An empty custom question, or the errors of the search or the model.
    pub async fn matrix_cell(
        &self,
        cx: &Cx,
        i: MatrixCellRequest,
    ) -> Result<MatrixCell, CommandError> {
        let asked = question(i.column.kind, i.column.question.as_deref())?;
        let none = |model: String| MatrixCell {
            paper: i.paper,
            status: CellStatus::NotStated,
            value: None,
            quote: None,
            page: None,
            quads: vec![],
            model,
        };
        let hits = self
            .search(
                cx,
                PassageSearch {
                    query: asked.clone(),
                    scope: Scope {
                        papers: Some(vec![i.paper]),
                        collection: None,
                    },
                    limit: Some(PASSAGES),
                    kinds: vec![],
                },
            )
            .await?
            .hits;
        if hits.is_empty() {
            return Ok(none(String::new()));
        }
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
        let mut req = LlmRequest::new(
            "matrix.cell",
            vec![
                Message::system(SYSTEM),
                Message::user(format!("Question: {asked}")),
            ],
        );
        req.sensitivity = self.model.sensitivity(cx);
        req.data = Some(data);
        req.schema = Some(schema);
        req.limits.max_tokens = 400;
        req.limits.temperature = 0.0;
        let answer: LlmResponse = self
            .call(
                cx,
                "inference.complete",
                serde_json::to_value(&req).unwrap_or_default(),
            )
            .await?;
        let said: Value = serde_json::from_str(&answer.content)
            .map_err(|e| failed("bad_output", e.to_string()))?;
        let stated = said["stated"].as_bool().unwrap_or(false);
        let value = squash(said["value"].as_str().unwrap_or_default());
        let quote = squash(said["quote"].as_str().unwrap_or_default());
        let hit = said["passage"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .and_then(|n| n.checked_sub(1))
            .and_then(|n| hits.get(n));
        match hit {
            Some(h) if stated && !value.is_empty() && stands_in(&h.passage.text, &quote) => {
                Ok(MatrixCell {
                    paper: i.paper,
                    status: CellStatus::Stated,
                    value: Some(value),
                    quote: Some(quote),
                    page: Some(h.passage.pages[0]),
                    quads: h.passage.quads.clone(),
                    model: answer.model,
                })
            }
            _ => Ok(none(answer.model)),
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
