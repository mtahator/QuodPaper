//! What is done before a chat says "The paper does not say.": the passages are read once more without
//! the summaries, and each part of a question that got no answer is asked alone. Nothing is searched
//! again, and what is said here is checked like every other answer.

use std::sync::Arc;

use ep_bus::{CommandError, Cx};
use ep_inference_client::Ask;
use ep_inference_contract::Message;
use ep_knowledge_contract::ChatStep;
use ep_knowledge_core::chat::{
    Evidence, evidence_block, refuses, says_lacking, without_cites, without_closing_refusal,
};
use ep_knowledge_core::plan::Part;
use parking_lot::Mutex;
use serde_json::{Value, json};

use super::chat::Found;
use super::digest::Item;
use super::{Knowledge, PROMPTS, tables};

/// A part of a question with the ids of the passages found for it.
pub(super) struct Asked {
    pub(super) part: Part,
    pub(super) passages: Vec<String>,
}

/// A question with everything its answer is made from.
pub(super) struct Question<'a> {
    pub(super) sid: Option<&'a str>,
    pub(super) chat: &'a str,
    pub(super) text: &'a str,
    /// Empty when it asks one thing.
    pub(super) parts: &'a [Asked],
    pub(super) history: &'a [Message],
    /// What is added to the prompt: tables, web, meanings.
    pub(super) notes: &'a str,
    /// What stands after the passages: web texts and meanings.
    pub(super) after: &'a str,
    pub(super) items: &'a [Item],
    pub(super) found: &'a [Found],
    pub(super) several: bool,
    /// Passages from this number on were asked for, and tables from the other on are named.
    pub(super) wanted: u32,
    pub(super) named: u32,
    /// Characters of evidence the model has room for.
    pub(super) room: usize,
    pub(super) web: bool,
    pub(super) understand: bool,
}

impl Question<'_> {
    /// The evidence of `found` that `which` keeps, as the model reads it, and its numbers.
    fn evidence(
        &self,
        room: usize,
        which: impl Fn(&Evidence, &Found) -> bool,
    ) -> (String, Vec<u32>) {
        let shown = tables::shown(self.found).into_iter().zip(self.found);
        let kept: Vec<Evidence> = shown.filter(|(e, f)| which(e, f)).map(|(e, _)| e).collect();
        evidence_block(&kept, self.several, self.wanted, self.named, room)
    }

    /// The question to the model: all of it, or one `part` alone.
    pub(super) fn ask(
        &self,
        prompt: &str,
        evidence: &str,
        part: Option<&Part>,
    ) -> Result<Ask, CommandError> {
        let base = PROMPTS.get(prompt)?;
        let mut system = format!("{}{}", base.system, self.notes);
        let mut line = format!("Question: {}", self.text);
        if let Some(p) = part {
            line = format!("{line}\nAnswer only this part of it: {}", p.text);
        } else if !self.parts.is_empty() {
            system.push_str(&PROMPTS.get("chat.parts_note")?.system);
            line.push_str("\nIts parts:");
            for (k, p) in self.parts.iter().enumerate() {
                line = format!("{line}\n{}. {}", k + 1, p.part.text);
            }
        }
        let mut msgs = vec![Message::system(&system)];
        msgs.extend(self.history.iter().cloned());
        msgs.push(Message::user(line));
        Ok(Ask::messages("chat.answer", msgs)
            .data(format!("{evidence}{}", self.after))
            .tokens(base.tokens.unwrap_or(600))
            .temperature(0.1))
    }
}

/// The answer so far.
pub(super) struct Reply {
    pub(super) answer: String,
    pub(super) refused: bool,
    /// Numbers of the evidence the model was shown.
    pub(super) seen: Vec<u32>,
    /// How it was asked, for a correction.
    pub(super) ask: Ask,
    pub(super) model: String,
    /// Parts of the question that are not in the papers.
    pub(super) missing: Vec<String>,
    /// Parts that could not be asked: the model failed, which does not say that they are missing.
    pub(super) not_asked: Vec<String>,
}

impl Knowledge {
    /// Whether an answer does not answer: it says so, or tells of something else.
    async fn no_answer(
        &self,
        cx: &Cx,
        q: &Question<'_>,
        asked: &str,
        answer: &str,
        own_words: bool,
    ) -> Result<bool, CommandError> {
        if refuses(answer) {
            return Ok(true);
        }
        // The web, or the paper as a whole, may answer in words of its own.
        if q.web || own_words && !says_lacking(answer) {
            return Ok(false);
        }
        self.misses_question(cx, asked, answer, q.items).await
    }

    /// Look at an answer before it is given: a refusal is tried once more with the passages alone,
    /// and every part of the question gets an answer or is said to be missing.
    ///
    /// # Errors
    /// Only when the person stopped it; `r` holds what was said until then.
    pub(super) async fn settle(
        &self,
        cx: &Cx,
        q: &Question<'_>,
        r: &mut Reply,
    ) -> Result<(), CommandError> {
        r.refused = self
            .no_answer(cx, q, q.text, &r.answer, q.understand)
            .await?;
        if r.refused {
            self.passages_alone(cx, q, r).await?;
        }
        if !q.parts.is_empty() {
            self.every_part(cx, q, r).await?;
        }
        Ok(())
    }

    /// Summaries can hide what the passages say: they are read alone, as in Facts.
    async fn passages_alone(
        &self,
        cx: &Cx,
        q: &Question<'_>,
        r: &mut Reply,
    ) -> Result<(), CommandError> {
        let mut found = q.found.iter();
        if !found.any(|f| f.ev.summary && r.seen.contains(&f.ev.n)) {
            return Ok(());
        }
        let (data, read) = q.evidence(q.room, |e, _| !e.summary);
        if read.is_empty() {
            return Ok(());
        }
        self.say_detail(
            cx,
            q.sid,
            q.chat,
            ChatStep::Answering,
            Some("Reading the passages once more, without the summaries".into()),
        );
        // A stream of its own: what it says stands in place of the refusal.
        let id = q.sid.map(|s| format!("{s}:answer-again"));
        let text = Arc::new(Mutex::new(String::new()));
        let _forward = id
            .as_ref()
            .and_then(|id| self.forward_tokens(cx, q.sid, id, q.chat, &text));
        let ask = q.ask("chat.answer", &data, None)?.stream(id);
        let Some((answer, model)) = self.said(cx, ask.clone()).await? else {
            return Ok(());
        };
        if !self.no_answer(cx, q, q.text, &answer, false).await? {
            r.answer = answer;
            r.model = model;
            r.refused = false;
            r.seen = read;
            r.ask = ask;
        }
        Ok(())
    }

    /// Each part without an answer is asked alone, with the passages found for it.
    async fn every_part(
        &self,
        cx: &Cx,
        q: &Question<'_>,
        r: &mut Reply,
    ) -> Result<(), CommandError> {
        let open: Vec<usize> = if r.refused {
            r.answer.clear();
            (0..q.parts.len()).collect()
        } else {
            self.unanswered(cx, q, &r.answer).await?
        };
        let before = r.seen.clone();
        for k in open {
            let Asked { part, passages } = &q.parts[k];
            self.say_detail(
                cx,
                q.sid,
                q.chat,
                ChatStep::Answering,
                Some(format!("Answering \"{}\"", part.text)),
            );
            let (data, read) = q.evidence(q.room, |e, f| {
                !e.summary
                    && (e.n >= q.wanted || f.passage.as_ref().is_some_and(|p| passages.contains(p)))
            });
            if read.is_empty() {
                r.missing.push(part.text.clone());
                continue;
            }
            let ask = q.ask("chat.answer", &data, Some(part))?;
            let Some((answer, model)) = self.said(cx, ask).await? else {
                r.not_asked.push(part.text.clone());
                continue;
            };
            if self.no_answer(cx, q, &part.text, &answer, false).await? {
                r.missing.push(part.text.clone());
                continue;
            }
            if r.refused {
                r.seen.clear();
            } else {
                r.answer.push_str("\n\n");
            }
            r.answer.push_str(&answer);
            r.model = model;
            r.refused = false;
            r.seen.extend(read);
            r.seen.sort_unstable();
            r.seen.dedup();
        }
        if !r.refused && r.seen != before {
            // A correction reads everything the answer stands on.
            let (data, _) = q.evidence(q.room * 3 / 2, |e, _| r.seen.contains(&e.n));
            r.ask = q.ask("chat.answer", &data, None)?;
        }
        Ok(())
    }

    /// The parts of a question an answer leaves out. A model that fails leaves out nothing.
    pub(super) async fn unanswered(
        &self,
        cx: &Cx,
        q: &Question<'_>,
        answer: &str,
    ) -> Result<Vec<usize>, CommandError> {
        let p = PROMPTS.get("chat.parts")?;
        let most = q.parts.len();
        let schema = json!({
            "type": "object",
            "properties": { "parts": {
                "type": "array",
                "minItems": most,
                "maxItems": most,
                "items": {
                    "type": "object",
                    "properties": {
                        "gives": { "type": "string", "maxLength": 160 },
                        "is_given": { "type": "boolean" }
                    },
                    "required": ["gives", "is_given"],
                    "additionalProperties": false
                }
            } },
            "required": ["parts"],
            "additionalProperties": false
        });
        let mut data = String::from("Parts of the question:\n");
        for (k, p) in q.parts.iter().enumerate() {
            data = format!("{data}{}. {}\n", k + 1, p.part.text);
        }
        data = format!("{data}Answer: {}", without_cites(answer));
        let ask = Ask::new("chat.parts", p.system.as_str(), "Is each part answered?")
            .data(data)
            .schema(schema)
            .tokens(p.tokens.unwrap_or(400));
        let Some((said, _)) = self.said(cx, ask).await? else {
            return Ok(vec![]);
        };
        let v: Value = serde_json::from_str(&said).unwrap_or_default();
        let each = v["parts"].as_array().cloned().unwrap_or_default();
        let lacks = |p: &Value| {
            let gives = p["gives"].as_str().unwrap_or_default().trim();
            p["is_given"] == false || gives.is_empty() || says_lacking(gives)
        };
        let open = each.iter().take(most).enumerate();
        Ok(open.filter(|(_, p)| lacks(p)).map(|(k, _)| k).collect())
    }

    /// What the model says, and which one; none when it failed.
    async fn said(&self, cx: &Cx, ask: Ask) -> Result<Option<(String, String)>, CommandError> {
        match self.model.text(cx, ask).await {
            Ok(out) => Ok(Some((
                without_closing_refusal(out.content.trim()),
                out.model,
            ))),
            Err(CommandError::Cancelled) => Err(CommandError::Cancelled),
            Err(e) => {
                tracing::info!(%e, "a second look at an answer was not made");
                Ok(None)
            }
        }
    }
}
