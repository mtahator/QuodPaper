//! The AI outline and Quick Read (P1.M7.UND.4–5; plan C12): the model writes short points from
//! numbered passages of the paper, and a point is kept only when its quote stands, word for word,
//! in the passage it names.

use std::collections::HashMap;

use ep_bus::{CommandError, Cx};
use ep_inference_contract::{LlmRequest, LlmResponse, Message};
use ep_knowledge_contract::{
    AiOutline, Cite, KeptOutlineRequest, OutlineRequest, OutlineSection, Passage, PassageSearch,
    QuickRead, QuickReadRequest, QuotedPoint, Role, Scope, errors,
};
use ep_types::PaperId;
use serde_json::{Value, json};

use crate::matrix::stands_in;
use crate::{Knowledge, failed};

/// Most key sections in an outline.
const SECTIONS: usize = 7;
/// Passages of a section shown to the model.
const PER_SECTION: usize = 5;
/// Passages shown for a Quick Read.
const FOR_QUESTION: u32 = 8;
/// Characters of one passage shown.
const SHOWN: usize = 1_200;
/// A section shorter than this (characters) has nothing to outline.
const SHORT: usize = 200;

const OUTLINE_SYSTEM: &str = "You outline one section of a research paper for a reader. You are given numbered passages from that section. Write 2 to 4 short bullets (each under 25 words, plain words) on what the section does or finds. For each bullet give the number of the passage it comes from and a quote copied word for word from that passage that supports it. Never add what is not in the passages.";

const QUICK_SYSTEM: &str = "You help a reader find what ONE research paper says about their question. You are given numbered passages from the paper. If the passages do not speak to the question, set addressed to false and leave the lists empty. Otherwise write an overview of one or two sentences, then: answers (what the paper says in answer, each with a short point and details), approach (how the paper gets there: data, method, setup), considerations (limits or caveats the paper itself names). Every item gives the number of its passage and a quote copied word for word from that passage. Never use what you know from elsewhere.";

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Sections worth outlining.
fn outlined(role: Role) -> bool {
    !matches!(
        role,
        Role::References | Role::Legal | Role::Administrative | Role::Instructions | Role::Appendix
    )
}

/// Which roles come first when there are too many sections.
fn rank(role: Role) -> u8 {
    match role {
        Role::Introduction | Role::Method | Role::Results | Role::Conclusion => 0,
        Role::Discussion | Role::Data => 1,
        Role::Background => 2,
        _ => 3,
    }
}

/// The key sections of a paper, in reading order: its passages grouped by section, without
/// references and other back matter, at most `SECTIONS`.
#[must_use]
pub(crate) fn key_sections(passages: &[Passage]) -> Vec<(String, Vec<&Passage>)> {
    let mut order: Vec<String> = vec![];
    let mut by: HashMap<String, Vec<&Passage>> = HashMap::new();
    for p in passages.iter().filter(|p| outlined(p.role)) {
        if !by.contains_key(&p.section) {
            order.push(p.section.clone());
        }
        by.entry(p.section.clone()).or_default().push(p);
    }
    let mut kept: Vec<(usize, String, Vec<&Passage>)> = order
        .into_iter()
        .enumerate()
        .filter_map(|(n, s)| {
            let ps = by.remove(&s)?;
            let size: usize = ps.iter().map(|p| p.text.chars().count()).sum();
            (size >= SHORT).then(|| (n, ps[0].section_title.clone(), ps))
        })
        .collect();
    if kept.len() > SECTIONS {
        kept.sort_by_key(|(n, _, ps)| (rank(ps[0].role), *n));
        kept.truncate(SECTIONS);
        kept.sort_by_key(|(n, _, _)| *n);
    }
    kept.into_iter().map(|(_, t, ps)| (t, ps)).collect()
}

/// The passages as the model sees them.
fn shown(passages: &[&Passage]) -> String {
    passages
        .iter()
        .enumerate()
        .map(|(n, p)| {
            let text: String = p.text.chars().take(SHOWN).collect();
            format!("[{}] (page {}) {}", n + 1, p.pages[0], squash(&text))
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// The items of one list the model gave, kept only when their quotes stand in their passages.
#[must_use]
pub(crate) fn checked(items: &Value, passages: &[&Passage], most: usize) -> Vec<QuotedPoint> {
    items
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|it| {
            let text = squash(it["text"].as_str()?);
            let quote = squash(it["quote"].as_str()?);
            let n = usize::try_from(it["passage"].as_u64()?)
                .ok()?
                .checked_sub(1)?;
            let p = passages.get(n)?;
            (!text.is_empty() && stands_in(&p.text, &quote)).then(|| QuotedPoint {
                text,
                details: squash(it["details"].as_str().unwrap_or_default()),
                quote,
                page: p.pages[0],
                quads: p.quads.clone(),
            })
        })
        .take(most)
        .collect()
}

/// The schema of a list of quoted items.
fn items(most: usize, passages: usize, details: bool) -> Value {
    let mut props = json!({
        "text": { "type": "string", "minLength": 3, "maxLength": 200 },
        "passage": { "type": "integer", "minimum": 1, "maximum": passages },
        "quote": { "type": "string", "minLength": 8, "maxLength": 400 }
    });
    let mut required = vec!["text", "passage", "quote"];
    if details {
        props["details"] = json!({ "type": "string", "maxLength": 400 });
        required.push("details");
    }
    json!({ "type": "array", "maxItems": most, "items": {
        "type": "object", "properties": props, "required": required, "additionalProperties": false
    } })
}

impl Knowledge {
    #[allow(clippy::too_many_arguments)] // one question: who, what, with which data and schema
    async fn ask_model(
        &self,
        cx: &Cx,
        task: &str,
        system: &str,
        question: String,
        data: String,
        schema: Value,
        tokens: u32,
    ) -> Result<(Value, String), CommandError> {
        let mut req = LlmRequest::new(task, vec![Message::system(system), Message::user(question)]);
        req.sensitivity = self.marks.of(cx);
        req.data = Some(data);
        req.schema = Some(schema);
        req.limits.max_tokens = tokens;
        req.limits.temperature = 0.0;
        let answer: LlmResponse = self
            .call(
                cx,
                "inference.complete",
                serde_json::to_value(&req).unwrap_or_default(),
            )
            .await?;
        let v = serde_json::from_str(&answer.content)
            .map_err(|e| failed("bad_output", e.to_string()))?;
        Ok((v, answer.model))
    }

    /// The AI outline of a paper, kept by the paper's file until asked again.
    ///
    /// # Errors
    /// The paper has no passages, or the errors of the model.
    pub async fn outline(&self, cx: &Cx, i: OutlineRequest) -> Result<AiOutline, CommandError> {
        let hash = self.item(cx, i.paper).await?.file.hash.to_string();
        if !i.fresh
            && let Some(kept) = self.kept(cx, i.paper, &hash).await
        {
            return Ok(kept);
        }
        let passages = self.passages_of(cx, i.paper).await?;
        let sections = key_sections(&passages);
        if sections.is_empty() {
            return Err(failed(
                errors::NOTHING_TO_FIND,
                "the paper has no text to outline",
            ));
        }
        let mut out = vec![];
        let mut model = String::new();
        for (title, ps) in sections {
            let ps: Vec<&Passage> = ps.into_iter().take(PER_SECTION).collect();
            let schema = json!({
                "type": "object",
                "properties": { "bullets": items(4, ps.len(), false) },
                "required": ["bullets"],
                "additionalProperties": false
            });
            let (said, m) = self
                .ask_model(
                    cx,
                    "outline.section",
                    OUTLINE_SYSTEM,
                    format!("Section: {title}"),
                    shown(&ps),
                    schema,
                    500,
                )
                .await?;
            model = m;
            let bullets = checked(&said["bullets"], &ps, 4);
            if !bullets.is_empty() {
                out.push(OutlineSection {
                    title,
                    page: ps[0].pages[0],
                    bullets,
                });
            }
        }
        let made = AiOutline {
            paper: i.paper,
            sections: out,
            model,
            kept: false,
        };
        self.outlines.lock().insert(hash.clone(), made.clone());
        // Kept with the paper, so it is there after a restart; an outline not kept is still shown.
        let kept: Result<(), CommandError> = self
            .call(
                cx,
                "workspace.save_outline",
                json!({ "paper": i.paper, "data": { "hash": hash, "outline": made } }),
            )
            .await;
        if let Err(e) = kept {
            tracing::warn!(%e, "the outline was not kept with the paper");
        }
        Ok(made)
    }

    /// The outline kept for this file of the paper: made since the app started, else kept with
    /// the paper (a changed file has none).
    async fn kept(&self, cx: &Cx, paper: PaperId, hash: &str) -> Option<AiOutline> {
        let found = self.outlines.lock().get(hash).cloned();
        let found = match found {
            Some(o) => o,
            None => {
                let kept: Vec<Value> = self
                    .call(cx, "workspace.get_outlines", json!({ "papers": [paper] }))
                    .await
                    .ok()?;
                let data = &kept.first()?["data"];
                if data["hash"].as_str() != Some(hash) {
                    return None;
                }
                let o: AiOutline = serde_json::from_value(data["outline"].clone()).ok()?;
                self.outlines.lock().insert(hash.to_string(), o.clone());
                o
            }
        };
        Some(AiOutline {
            paper,
            kept: true,
            ..found
        })
    }

    /// The AI outline kept with a paper, if there is one; nothing is made.
    ///
    /// # Errors
    /// No such paper.
    pub async fn kept_outline(
        &self,
        cx: &Cx,
        i: KeptOutlineRequest,
    ) -> Result<Option<AiOutline>, CommandError> {
        let hash = self.item(cx, i.paper).await?.file.hash.to_string();
        Ok(self.kept(cx, i.paper, &hash).await)
    }

    /// Quick Read: what one paper says about a question, with quotes.
    ///
    /// # Errors
    /// An empty question, or the errors of the search or the model.
    pub async fn quick_read(
        &self,
        cx: &Cx,
        i: QuickReadRequest,
    ) -> Result<QuickRead, CommandError> {
        let question = squash(&i.question);
        if question.is_empty() {
            return Err(failed(errors::NOTHING_TO_FIND, "ask a question"));
        }
        let none = |model: String| QuickRead {
            paper: i.paper,
            question: question.clone(),
            addressed: false,
            overview: String::new(),
            answers: vec![],
            approach: vec![],
            considerations: vec![],
            model,
        };
        let hits = self
            .search(
                cx,
                PassageSearch {
                    query: question.clone(),
                    scope: Scope {
                        papers: Some(vec![i.paper]),
                        collection: None,
                    },
                    limit: Some(FOR_QUESTION),
                    kinds: vec![],
                },
            )
            .await?
            .hits;
        if hits.is_empty() {
            return Ok(none(String::new()));
        }
        let ps: Vec<&Passage> = hits.iter().map(|h| &h.passage).collect();
        let schema = json!({
            "type": "object",
            "properties": {
                "addressed": { "type": "boolean" },
                "overview": { "type": "string", "maxLength": 500 },
                "answers": items(4, ps.len(), true),
                "approach": items(3, ps.len(), false),
                "considerations": items(3, ps.len(), false)
            },
            "required": ["addressed", "overview", "answers", "approach", "considerations"],
            "additionalProperties": false
        });
        let (said, model) = self
            .ask_model(
                cx,
                "quick_read",
                QUICK_SYSTEM,
                format!("Question: {question}"),
                shown(&ps),
                schema,
                1_400,
            )
            .await?;
        let answers = checked(&said["answers"], &ps, 4);
        if !said["addressed"].as_bool().unwrap_or(false) || answers.is_empty() {
            return Ok(none(model));
        }
        Ok(QuickRead {
            paper: i.paper,
            question: question.clone(),
            addressed: true,
            overview: squash(said["overview"].as_str().unwrap_or_default()),
            answers,
            approach: checked(&said["approach"], &ps, 3),
            considerations: checked(&said["considerations"], &ps, 3),
            model,
        })
    }
}

/// A Quick Read as a chat answer: the overview, then Answers, Approach and Considerations as
/// lists, each point with `[n]` for its quote; and those quotes as cites.
pub(crate) fn quick_turn(q: &QuickRead) -> (String, Vec<Cite>) {
    let mut text = q.overview.trim().to_string();
    let mut cites: Vec<Cite> = vec![];
    for (title, points) in [
        ("Answers", &q.answers),
        ("Approach", &q.approach),
        ("Considerations", &q.considerations),
    ] {
        if points.is_empty() {
            continue;
        }
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str("**");
        text.push_str(title);
        text.push_str("**\n");
        for p in points {
            let n = u32::try_from(cites.len() + 1).unwrap_or(u32::MAX);
            cites.push(Cite {
                n,
                passage: None,
                paper: q.paper,
                page: p.page,
                quads: p.quads.clone(),
                quote: p.quote.clone(),
                numbers_ok: true,
            });
            text.push_str(&format!("\n- {} [{n}]", p.text.trim()));
            if !p.details.trim().is_empty() {
                text.push_str(" — ");
                text.push_str(p.details.trim());
            }
        }
    }
    (text, cites)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ep_knowledge_contract::PassageKind;

    #[test]
    fn quick_read_becomes_an_answer_with_its_quotes_as_cites() {
        let paper = PaperId::from_uuid(uuid::Uuid::nil());
        let point = |text: &str, quote: &str, page: u32| QuotedPoint {
            text: text.into(),
            details: String::new(),
            quote: quote.into(),
            page,
            quads: vec![],
        };
        let q = QuickRead {
            paper,
            question: "How was it measured?".into(),
            addressed: true,
            overview: "With loggers.".into(),
            answers: vec![point(
                "Loggers at two depths",
                "loggers at 10 cm and 50 cm",
                2,
            )],
            approach: vec![],
            considerations: vec![point("One summer only", "from June to August", 3)],
            model: "m".into(),
        };
        let (text, cites) = quick_turn(&q);
        assert_eq!(
            text,
            "With loggers.\n\n**Answers**\n\n- Loggers at two depths [1]\n\n**Considerations**\n\n- One summer only [2]"
        );
        assert_eq!(cites.len(), 2);
        assert_eq!(
            (cites[1].n, cites[1].page, cites[1].quote.as_str()),
            (2, 3, "from June to August")
        );
        assert!(cites.iter().all(|c| c.paper == paper));
    }

    fn passage(section: &str, title: &str, role: Role, page: u32, text: &str) -> Passage {
        Passage {
            id: format!("{section}{page}"),
            paper: ep_types::PaperId::from_uuid(uuid::Uuid::nil()),
            n: page,
            section: section.into(),
            section_title: title.into(),
            role,
            kind: PassageKind::Text,
            pages: [page, page],
            text: text.into(),
            quads: vec![],
        }
    }

    #[test]
    fn key_sections_leave_out_back_matter_and_keep_reading_order() {
        let long = "word ".repeat(60);
        let ps = vec![
            passage("s1", "Introduction", Role::Introduction, 1, &long),
            passage("s2", "Methods", Role::Method, 2, &long),
            passage("s2", "Methods", Role::Method, 3, &long),
            passage("s3", "Funding", Role::Administrative, 4, &long),
            passage("s4", "Note", Role::Other, 4, "too short"),
            passage("s5", "References", Role::References, 5, &long),
        ];
        let got: Vec<(String, usize)> = key_sections(&ps)
            .into_iter()
            .map(|(t, p)| (t, p.len()))
            .collect();
        assert_eq!(got, vec![("Introduction".into(), 1), ("Methods".into(), 2)]);
    }

    #[test]
    fn points_stand_only_on_their_own_passage() {
        let a = passage(
            "s1",
            "Results",
            Role::Results,
            3,
            "Accuracy rose to 91 percent on the held-out set.",
        );
        let b = passage(
            "s1",
            "Results",
            Role::Results,
            4,
            "Training took two days on one GPU.",
        );
        let ps = vec![&a, &b];
        let said = json!([
            { "text": "Accuracy is 91%", "passage": 1, "quote": "Accuracy rose to 91 percent" },
            { "text": "Made up", "passage": 1, "quote": "Training took two days" },
            { "text": "Out of range", "passage": 9, "quote": "Training took two days" },
            { "text": "Cheap", "passage": 2, "quote": "two days on one GPU", "details": "One  GPU." }
        ]);
        let kept = checked(&said, &ps, 4);
        assert_eq!(
            kept.iter()
                .map(|p| (p.text.as_str(), p.page))
                .collect::<Vec<_>>(),
            vec![("Accuracy is 91%", 3), ("Cheap", 4)]
        );
        assert_eq!(kept[1].details, "One GPU.");
    }
}
