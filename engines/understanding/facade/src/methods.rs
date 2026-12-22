//! The methods and statistics card (plan 2026-12-12 C8; P1.M7.UND.1): code finds what it can, each
//! line with the sentence it stands in; the model is asked only about the fields left empty, and
//! a line it gives is kept only when its quote stands in the paper word for word.

use std::time::Instant;

use ep_bus::{CommandError, Cx};
use ep_document_contract::DocInfo;
use ep_understanding_contract::{MethodField, MethodLine, MethodsCard, MethodsRequest};
use ep_understanding_core::methods::{self, Field, Found};
use serde_json::{Value, json};

use super::equations::Pages;
use super::{Understanding, head, ms};

/// Most pages read.
const PAGES: u32 = 60;
/// Text shown to the model (characters).
const SHOWN: usize = 14_000;
/// Most lines the model may give.
const ASKED: usize = 12;

const SYSTEM: &str = "You read the methods of a research paper. For each field you are asked about, give what the paper itself says, with a quote copied word for word from the paper text (one sentence or a part of one) that contains the value. Leave a field out when the paper does not say it. Never guess, never combine sentences, never write anything that is not in the text.";

fn contract_field(f: Field) -> MethodField {
    match f {
        Field::SampleSize => MethodField::SampleSize,
        Field::Design => MethodField::Design,
        Field::Data => MethodField::Data,
        Field::Software => MethodField::Software,
        Field::ReferenceGenome => MethodField::ReferenceGenome,
        Field::Hardware => MethodField::Hardware,
        Field::StatisticalModel => MethodField::StatisticalModel,
        Field::Correction => MethodField::Correction,
    }
}

/// What each field asks for, in the question to the model.
fn about(f: Field) -> &'static str {
    match f {
        Field::SampleSize => "the number of participants, subjects or samples studied",
        Field::Design => {
            "the study design (for example randomized trial, cohort study, simulation study, benchmark)"
        }
        Field::Data => "the data or datasets used (names, sources)",
        Field::Software => "software used, with its version",
        Field::ReferenceGenome => "the reference genome",
        Field::Hardware => "the computing hardware",
        Field::StatisticalModel => "the statistical model or tests",
        Field::Correction => "the correction for multiple comparisons",
    }
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Where the methods begin (byte), to show the model that part first.
fn methods_start(text: &str) -> usize {
    // ASCII only, so that the places in the copy are the places in the text.
    let lower = text.to_ascii_lowercase();
    [
        "materials and methods",
        "\nmethods",
        "methodology",
        "experimental setup",
        "\ndata and methods",
    ]
    .iter()
    .filter_map(|h| lower.find(h))
    .min()
    .unwrap_or(0)
}

/// A line the model gave, kept only when its quote stands in the paper and holds its value.
#[must_use]
pub(crate) fn checked(text: &str, field: Field, value: &str, quote: &str) -> Option<Found> {
    let (value, quote) = (squash(value), squash(quote));
    if value.is_empty()
        || !methods::stands_in(text, &quote)
        || !quote.to_lowercase().contains(&value.to_lowercase())
    {
        return None;
    }
    Some(Found {
        field,
        value,
        at: methods::place_of(text, &quote)?,
        quote,
    })
}

impl Understanding {
    /// The methods card of a paper.
    ///
    /// # Errors
    /// The file cannot be read, or the errors of `inference.complete` when the model is asked.
    pub async fn methods(&self, cx: &Cx, i: MethodsRequest) -> Result<MethodsCard, CommandError> {
        let started = Instant::now();
        let info: DocInfo = self
            .call(cx, "document.info", json!({ "file": i.file }))
            .await?;
        let mut pages = Vec::new();
        for page in 1..=info.pages.min(PAGES) {
            let t = self.page(cx, &i.file, page).await;
            if !t.text.is_empty() {
                pages.push(t);
            }
        }
        let pages = Pages::new(pages);
        // Each line with whether the model gave it.
        let mut found: Vec<(Found, bool)> = methods::find(&pages.text)
            .into_iter()
            .map(|f| (f, false))
            .collect();
        let mut model = None;
        if i.ask_model {
            let empty: Vec<Field> = Field::ALL
                .into_iter()
                .filter(|f| !found.iter().any(|(x, _)| x.field == *f))
                .collect();
            if !empty.is_empty() {
                let (lines, m) = self.ask_methods(cx, &pages.text, &empty).await?;
                model = Some(m);
                found.extend(lines.into_iter().map(|f| (f, true)));
                found.sort_by_key(|(f, _)| (f.field, f.at));
            }
        }
        let lines = found
            .iter()
            .map(|(f, by_model)| {
                let (page, y) = pages.place(f.at).unwrap_or((1, 0.0));
                MethodLine {
                    field: contract_field(f.field),
                    value: f.value.clone(),
                    quote: f.quote.clone(),
                    page,
                    y,
                    by_model: *by_model,
                }
            })
            .collect::<Vec<_>>();
        Ok(MethodsCard {
            lines,
            asked: model.is_some(),
            model,
            total_ms: ms(started),
        })
    }

    async fn ask_methods(
        &self,
        cx: &Cx,
        text: &str,
        empty: &[Field],
    ) -> Result<(Vec<Found>, String), CommandError> {
        let shown = head(&text[methods_start(text)..], SHOWN).to_string();
        let names: Vec<&str> = empty.iter().map(|f| f.name()).collect();
        let question = format!(
            "Fields: {}. Answer only from the paper text in the data.",
            empty
                .iter()
                .map(|f| format!("{} = {}", f.name(), about(*f)))
                .collect::<Vec<_>>()
                .join("; ")
        );
        let schema = json!({
            "type": "object",
            "properties": { "lines": { "type": "array", "maxItems": ASKED, "items": {
                "type": "object",
                "properties": {
                    "field": { "type": "string", "enum": names },
                    "value": { "type": "string", "minLength": 1, "maxLength": 120 },
                    "quote": { "type": "string", "minLength": 12, "maxLength": 400 }
                },
                "required": ["field", "value", "quote"],
                "additionalProperties": false
            } } },
            "required": ["lines"],
            "additionalProperties": false
        });
        let (v, model): (Value, String) = self
            .ask(cx, "methods.card", SYSTEM, question, shown, schema, 900)
            .await?;
        let lines = v["lines"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter_map(|l| {
                let field = Field::from_name(l["field"].as_str()?)?;
                if !empty.contains(&field) {
                    return None;
                }
                checked(text, field, l["value"].as_str()?, l["quote"].as_str()?)
            })
            .collect();
        Ok((lines, model))
    }
}
