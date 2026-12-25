//! `understanding.translate` (P1.M7.UI.2): a selection put into English by the model. The language is
//! told by code ([`ep_text::language()`]), never by the model: a small one calls a French sentence
//! English. Code also sees that the answer is English, and names the numbers it lost, so the person
//! knows to read it with care.

use ep_bus::{CommandError, Cx};
use ep_document_contract::PageText;
use ep_inference_client::{Ask, Said};
use ep_text::{Language, language, squash};
use ep_understanding_contract::{TranslateRequest, Translation, errors};
use ep_understanding_core::translate::{latin_digits, numbers_lost};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Understanding;
use super::prompts::PROMPTS;

/// Most characters translated at once.
const MOST: usize = 4_000;
/// Most characters of the paper's title.
const TITLE: usize = 300;
/// What stands before the passage when the title is given with it.
const PASSAGE: &str = "Passage:";

/// What the model answers.
#[derive(Deserialize)]
struct Written {
    language: String,
    translation: String,
}

/// What the model is asked, with what code knows of the language: of the passage itself, or only of
/// its page.
fn question(certain: bool, known: Option<&str>) -> String {
    match (certain, known) {
        (true, Some(name)) => {
            format!("The passage in the data is in {name}. Translate it into English.")
        }
        (true, None) => {
            "The passage in the data is not in English. Translate it into English.".into()
        }
        (false, Some(name)) if name != "English" => {
            format!("The passage in the data is from a paper in {name}. Translate it into English.")
        }
        (false, _) => "Translate the passage in the data into English.".into(),
    }
}

impl Understanding {
    /// The selection in English.
    ///
    /// # Errors
    /// Empty or too long a selection, no English from the model, or the errors of
    /// `inference.complete`.
    pub async fn translate(
        &self,
        cx: &Cx,
        i: TranslateRequest,
    ) -> Result<Translation, CommandError> {
        let text = squash(&i.text);
        if text.is_empty() {
            return Err(CommandError::failed(
                errors::EMPTY_SELECTION,
                "select some text first",
            ));
        }
        if text.chars().count() > MOST {
            return Err(CommandError::failed(
                errors::TOO_LARGE,
                format!("select at most {MOST} characters"),
            ));
        }
        let own = language(&text);
        if own.is_some_and(|l| l.english == Some(true)) {
            return Ok(Translation {
                lost_numbers: vec![],
                text,
                from: "English".into(),
                english: true,
                model: String::new(),
            });
        }
        // Two words may be of any language: that of their page is the likeliest.
        let certain = own.filter(|l| l.english == Some(false));
        let known = match certain {
            Some(l) => l.sure.then_some(l.name),
            None => self
                .page_language(cx, &i)
                .await?
                .filter(|l| l.sure)
                .map(|l| l.name),
        };
        let question = question(certain.is_some(), known);
        let schema = json!({
            "type": "object",
            "properties": {
                "language": { "type": "string", "minLength": 2, "maxLength": 40 },
                "translation": { "type": "string", "maxLength": MOST * 2 }
            },
            "required": ["language", "translation"],
            "additionalProperties": false
        });
        let data = match self.title(cx, &i).await? {
            Some(title) => format!("Title of the paper: {title}\n{PASSAGE} {text}"),
            None => text.clone(),
        };
        let tokens = u32::try_from(text.chars().count() / 2 + 200).unwrap_or(2_200);
        let ask = |words: String| -> Result<Ask, CommandError> {
            Ok(Ask::prompt(
                "translate.selection",
                PROMPTS.get("translate.selection")?,
                words,
            )
            .data(data.clone())
            .schema(schema.clone())
            .tokens(tokens))
        };
        // Given back as it was, or in another language still, it is no translation. What may be a
        // name stays as it is.
        let failed = |out: &str| {
            out.is_empty()
                || (certain.is_some() && out == text)
                || language(out).is_some_and(|l| l.english == Some(false))
        };
        let mut said: Said<Written> = self.model.json(cx, ask(question.clone())?).await?;
        let read = |said: &Said<Written>| {
            let out = said.value.translation.trim();
            // What code can change is not left to the model.
            latin_digits(&squash(out.strip_prefix(PASSAGE).unwrap_or(out)))
        };
        let mut out = read(&said);
        if failed(&out) {
            let again =
                format!("{question} Your last answer was not in English. Write English only.");
            said = self.model.json(cx, ask(again)?).await?;
            out = read(&said);
            if failed(&out) {
                return Err(CommandError::failed(
                    "bad_output",
                    "the model did not translate this into English; another model may",
                ));
            }
        }
        // A few words of an English page that the model had nothing to change in.
        let english = known == Some("English") && out == text;
        let model_says = said.value.language.trim();
        let from = match (known, certain) {
            (Some(name), _) if english || name != "English" => name,
            // The model's word, but not that it is English: then the likeliest by its letters.
            (_, Some(l)) if model_says.eq_ignore_ascii_case("english") => l.name,
            _ => model_says,
        }
        .to_owned();
        Ok(Translation {
            lost_numbers: numbers_lost(&text, &out),
            text: out,
            from,
            english,
            model: said.model,
        })
    }

    /// The title of the paper a selection is from: a word with two meanings gets the right one.
    async fn title(&self, cx: &Cx, i: &TranslateRequest) -> Result<Option<String>, CommandError> {
        let Some(paper) = &i.paper else {
            return Ok(None);
        };
        let input = json!({ "id": paper });
        match self
            .link()
            .call::<Value>(cx, "workspace.get_paper", input)
            .await
        {
            Ok(p) => Ok(p["title"]
                .as_str()
                .map(|t| super::head(&squash(t), TITLE).to_string())
                .filter(|t| !t.is_empty())),
            Err(CommandError::Cancelled) => Err(CommandError::Cancelled),
            Err(_) => Ok(None),
        }
    }

    /// The language of the page a selection is on; none when it is not said or cannot be read.
    async fn page_language(
        &self,
        cx: &Cx,
        i: &TranslateRequest,
    ) -> Result<Option<Language>, CommandError> {
        let (Some(file), Some(page)) = (&i.file, i.page) else {
            return Ok(None);
        };
        let input = json!({ "file": file, "page": page });
        match self
            .link()
            .call::<PageText>(cx, "document.text", input)
            .await
        {
            Ok(t) => Ok(language(&t.text)),
            Err(CommandError::Cancelled) => Err(CommandError::Cancelled),
            Err(_) => Ok(None),
        }
    }
}
