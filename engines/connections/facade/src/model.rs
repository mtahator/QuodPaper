//! E4 and E9: method cards and explanations through `inference.complete` (design §16.3,
//! §16.8). Every quote is checked in the core; what fails is dropped.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use ep_bus::{CommandError, Cx};
use ep_connections_contract::pack::SectionRole;
use ep_connections_contract::profile::ParagraphRole;
use ep_connections_contract::work::{CardOf, CardRequest, ExplainRequest, MethodCard};
use ep_connections_contract::{Edge, PaperId, errors};
use ep_connections_core::{card, explain};
use ep_inference_contract::{LlmRequest, LlmResponse, Message, Role, Sensitivity};
use serde::Deserialize;
use serde_json::json;

use crate::{Connections, failed, store_failed};

/// FNV-1a of a text, for memo keys.
fn hash(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

#[derive(Deserialize)]
struct CardAnswer {
    #[serde(default)]
    lines: Vec<CardAnswerLine>,
}

#[derive(Deserialize)]
struct CardAnswerLine {
    field: String,
    #[serde(default)]
    value: String,
    #[serde(default)]
    quote: String,
}

#[derive(Deserialize)]
struct ExplainAnswer {
    #[serde(default)]
    related: bool,
    #[serde(default)]
    sentence: String,
    #[serde(default)]
    quotes: Vec<i64>,
}

impl Connections {
    /// Whether these papers' text may leave this computer (Knowledge decides, design §16).
    async fn sensitivity(&self, cx: &Cx, papers: &[PaperId]) -> Sensitivity {
        #[derive(Deserialize)]
        struct S {
            local_only: bool,
        }
        match self
            .call::<S>(
                cx,
                "knowledge.sensitivity",
                json!({ "papers": papers, "files": [] }),
            )
            .await
        {
            Ok(S { local_only: false }) => Sensitivity::Any,
            _ => Sensitivity::LocalOnly,
        }
    }

    /// One structured model call.
    async fn complete(
        &self,
        cx: &Cx,
        system: String,
        user: String,
        data: String,
        schema: &str,
        sensitivity: Sensitivity,
    ) -> Result<LlmResponse, CommandError> {
        let mut req = LlmRequest::new(
            "connections",
            vec![
                Message {
                    role: Role::System,
                    content: system,
                },
                Message {
                    role: Role::User,
                    content: user,
                },
            ],
        );
        req.data = Some(data);
        req.schema = serde_json::from_str(schema).ok();
        req.sensitivity = sensitivity;
        req.background = true;
        req.limits.max_tokens = 900;
        req.limits.temperature = 0.0;
        self.call(
            cx,
            "inference.complete",
            serde_json::to_value(&req).map_err(|e| failed("input", e))?,
        )
        .await
        .map_err(|e| match e {
            CommandError::Failed { kind, message } if kind == "no_model" => {
                failed(errors::NO_MODEL, message)
            }
            other => other,
        })
    }

    /// The sections a card is made from: (title, text).
    async fn card_sections(
        &self,
        cx: &Cx,
        of: &CardOf,
    ) -> Result<Vec<(String, String)>, CommandError> {
        match of {
            CardOf::Paper { paper, paragraph } => {
                let p = self
                    .tables(cx)
                    .await?
                    .profile_data(*paper)
                    .map_err(store_failed)?
                    .ok_or_else(|| failed(errors::NO_PROFILE, "profile the paper first"))?;
                let mut by: BTreeMap<(u32, String), String> = BTreeMap::new();
                for x in &p.paragraphs {
                    let wanted = match paragraph {
                        Some(n) => x.n == *n,
                        None => x.role == ParagraphRole::Method,
                    };
                    if wanted {
                        let first = by
                            .keys()
                            .find(|(_, t)| *t == x.section)
                            .map_or(x.n, |k| k.0);
                        let s = by.entry((first, x.section.clone())).or_default();
                        if !s.is_empty() {
                            s.push('\n');
                        }
                        s.push_str(&x.text);
                    }
                }
                Ok(by.into_iter().map(|((_, t), s)| (t, s)).collect())
            }
            CardOf::Page { pack, title } => {
                let pages = self
                    .packs
                    .pages(pack)
                    .map_err(|e| failed(errors::NO_PACK, e))?;
                let (ix, page) = pages
                    .iter()
                    .enumerate()
                    .find(|(_, p)| p.title == *title)
                    .ok_or_else(|| failed(errors::NOT_FOUND, format!("no page {title}")))?;
                let info = self
                    .packs
                    .packs()
                    .map_err(store_failed)?
                    .into_iter()
                    .find(|p| p.id == *pack)
                    .ok_or_else(|| failed(errors::NO_PACK, pack.clone()))?;
                let mut by: BTreeMap<u16, String> = BTreeMap::new();
                for n in 0..u32::try_from(info.paragraphs).unwrap_or(u32::MAX) {
                    let Some(par) = self.packs.paragraph(pack, n).map_err(store_failed)? else {
                        break;
                    };
                    if par.page as usize != ix {
                        continue;
                    }
                    let role = page.sections.get(par.section as usize).map(|s| s.role);
                    if matches!(
                        role,
                        Some(
                            SectionRole::Lead
                                | SectionRole::Formulation
                                | SectionRole::Algorithm
                                | SectionRole::Relations
                        )
                    ) {
                        let s = by.entry(par.section).or_default();
                        if !s.is_empty() {
                            s.push('\n');
                        }
                        s.push_str(&par.text);
                    }
                }
                Ok(by
                    .into_iter()
                    .map(|(k, s)| {
                        let t = page
                            .sections
                            .get(k as usize)
                            .map_or_else(String::new, |x| x.title.clone());
                        (if t.is_empty() { page.title.clone() } else { t }, s)
                    })
                    .collect())
            }
        }
    }

    /// A method card, section by section (design §6, §16.3), kept by text, prompt version.
    #[allow(clippy::many_single_char_names)] // i, t, e, s, m: input, tables, edge, section, model
    pub(crate) async fn card(&self, cx: &Cx, i: &CardRequest) -> Result<MethodCard, CommandError> {
        let sections = self.card_sections(cx, &i.of).await?;
        if sections.is_empty() {
            return Err(failed(
                errors::NOT_FOUND,
                "no method section to make a card of",
            ));
        }
        let all: String = sections.iter().fold(String::new(), |mut all, (t, s)| {
            let _ = writeln!(all, "{t}\n{s}");
            all
        });
        let key = format!("{}:{}", card::PROMPT_VERSION, hash(&all));
        let t = self.tables(cx).await?;
        if !i.force
            && let Some(kept) = t.memo("card", &key).map_err(store_failed)?
            && let Ok(c) = serde_json::from_str::<MethodCard>(&kept)
        {
            return Ok(c);
        }
        let papers: Vec<PaperId> = match &i.of {
            CardOf::Paper { paper, .. } => vec![*paper],
            CardOf::Page { .. } => vec![],
        };
        let sensitivity = if papers.is_empty() {
            Sensitivity::Any
        } else {
            self.sensitivity(cx, &papers).await
        };
        let mut parts = Vec::new();
        let mut dropped = 0;
        let mut model = String::new();
        for (title, text) in &sections {
            for w in card::windows(text) {
                let r = self
                    .complete(
                        cx,
                        card::system(),
                        card::user(title),
                        w.to_owned(),
                        card::SCHEMA,
                        sensitivity,
                    )
                    .await?;
                model.clone_from(&r.model);
                let a: CardAnswer =
                    serde_json::from_str(&r.content).unwrap_or(CardAnswer { lines: vec![] });
                let (kept, d) = card::check(
                    a.lines
                        .into_iter()
                        .map(|l| (l.field, l.value, l.quote))
                        .collect(),
                    w,
                );
                dropped += d;
                parts.push(kept);
            }
        }
        let c = MethodCard {
            of: i.of.clone(),
            lines: card::reduce(parts),
            dropped,
            model,
            prompt: card::PROMPT_VERSION,
        };
        t.put_memo(
            "card",
            &key,
            &serde_json::to_string(&c).map_err(|e| failed("output", e))?,
        )
        .map_err(store_failed)?;
        Ok(c)
    }

    /// Check an edge against its quotes and explain it (design §10.4, §16.8).
    #[allow(clippy::many_single_char_names)] // i, t, e, s, m: input, tables, edge, section, model
    pub(crate) async fn explain(&self, cx: &Cx, i: &ExplainRequest) -> Result<Edge, CommandError> {
        let t = self.tables(cx).await?;
        let mut e = t
            .edge(&i.id)
            .map_err(store_failed)?
            .ok_or_else(|| failed(errors::NOT_FOUND, format!("no connection {}", i.id)))?;
        let (user, data) = explain::prompt(&e);
        let key = format!(
            "{}:{}",
            explain::PROMPT_VERSION,
            hash(&format!("{user}\n{data}"))
        );
        if !i.force
            && let Some(kept) = t.memo("explanation", &key).map_err(store_failed)?
        {
            e.explanation = (!kept.is_empty()).then_some(kept);
            return Ok(e);
        }
        let sensitivity = self.sensitivity(cx, &[e.a, e.b]).await;
        let r = self
            .complete(
                cx,
                explain::system(),
                user,
                data,
                explain::SCHEMA,
                sensitivity,
            )
            .await?;
        let a: ExplainAnswer = serde_json::from_str(&r.content).unwrap_or(ExplainAnswer {
            related: false,
            sentence: String::new(),
            quotes: vec![],
        });
        e.explanation = explain::checked(&e, a.related, &a.sentence, &a.quotes);
        t.put_memo("explanation", &key, e.explanation.as_deref().unwrap_or(""))
            .map_err(store_failed)?;
        t.put_edge(&e).map_err(store_failed)?;
        Ok(e)
    }
}
