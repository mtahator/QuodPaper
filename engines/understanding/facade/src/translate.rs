//! `understanding.translate` (P1.M7.UI.2): a selection put into English by the model. Code names
//! the numbers the translation lost, so the person knows to read it with care.

use ep_bus::{CommandError, Cx};
use ep_understanding_contract::{TranslateRequest, Translation, errors};
use ep_understanding_core::translate::numbers_lost;
use serde_json::json;

use super::{Understanding, failed};

/// Most characters translated at once.
const MOST: usize = 4_000;

const SYSTEM: &str = "You translate a passage from a research paper into plain, faithful English. Keep every number, unit, symbol, name and citation exactly as written. Do not explain, shorten or add anything. Name the language the passage is in, in English. If the passage is English already, say so and give it back unchanged.";

impl Understanding {
    /// The selection in English.
    ///
    /// # Errors
    /// Empty or too long a selection, or the errors of `inference.complete`.
    pub async fn translate(
        &self,
        cx: &Cx,
        i: TranslateRequest,
    ) -> Result<Translation, CommandError> {
        let text = i.text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            return Err(failed(errors::EMPTY_SELECTION, "select some text first"));
        }
        if text.chars().count() > MOST {
            return Err(failed(
                errors::TOO_LARGE,
                format!("select at most {MOST} characters"),
            ));
        }
        let schema = json!({
            "type": "object",
            "properties": {
                "language": { "type": "string", "minLength": 2, "maxLength": 40 },
                "english": { "type": "boolean" },
                "translation": { "type": "string", "maxLength": MOST * 2 }
            },
            "required": ["language", "english", "translation"],
            "additionalProperties": false
        });
        let tokens = u32::try_from(text.chars().count() / 2 + 200).unwrap_or(2_200);
        let (v, model) = self
            .ask(
                cx,
                "translate.selection",
                SYSTEM,
                "Translate the passage in the data.".into(),
                text.clone(),
                schema,
                tokens,
            )
            .await?;
        let english = v["english"].as_bool().unwrap_or(false);
        let from = v["language"]
            .as_str()
            .unwrap_or("unknown")
            .trim()
            .to_string();
        let out = if english {
            text.clone()
        } else {
            v["translation"]
                .as_str()
                .unwrap_or_default()
                .trim()
                .to_string()
        };
        if out.is_empty() {
            return Err(failed("bad_output", "the model gave no translation"));
        }
        Ok(Translation {
            lost_numbers: numbers_lost(&text, &out),
            text: out,
            from,
            english,
            model,
        })
    }
}
