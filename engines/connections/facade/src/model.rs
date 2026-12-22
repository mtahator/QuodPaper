//! E4 and E9: method cards and explanations through `inference.complete` (design §16.3,
//! §16.8). Every quote is checked in the core; what fails is dropped.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::Arc;

use ep_bus::{CommandError, Cx};
use ep_connections_contract::pack::SectionRole;
use ep_connections_contract::profile::ParagraphRole;
use ep_connections_contract::work::{CardOf, CardRequest, ExplainRequest, MethodCard};
use ep_connections_contract::{Edge, ExplanationDropped, PaperId, errors};
use ep_connections_core::ports::Tables;
use ep_connections_core::{card, explain, own};
use ep_inference_contract::{LlmRequest, LlmResponse, Message, Models, Role, Runs, Sensitivity};
use serde::Deserialize;
use serde_json::json;

use crate::{Connections, failed, store_failed};

/// Of a paper's method sections, the one that names its own methods most, when one does.
fn own_section(
    p: &ep_connections_contract::profile::Profile,
    mut sections: Vec<(String, String)>,
) -> Vec<(String, String)> {
    if sections.len() < 2 {
        return sections;
    }
    let names: Vec<String> = ep_connections_core::fuse::own_methods(p)
        .into_iter()
        .take(3)
        .flat_map(|m| std::iter::once(m.name.to_lowercase()).chain(m.short.clone()))
        .collect();
    let said = |s: &str| {
        let l = s.to_lowercase();
        names
            .iter()
            .map(|n| l.matches(n.as_str()).count())
            .sum::<usize>()
    };
    let best = (0..sections.len()).max_by(|&a, &b| {
        said(&sections[a].1)
            .cmp(&said(&sections[b].1))
            .then_with(|| b.cmp(&a))
    });
    match best {
        Some(i) if said(&sections[i].1) > 0 => vec![sections.swap_remove(i)],
        _ => sections,
    }
}

/// Room for an explanation's answer: one sentence and its quote numbers.
const EXPLAIN_TOKENS: u32 = 400;
/// Room for the answer of the paper's own methods: six names and their sentences.
const OWN_TOKENS: u32 = 700;
/// Room for a method card's answer (design §20.7).
const CARD_TOKENS: u32 = 2000;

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
    #[serde(default, alias = "shown")]
    related: bool,
    #[serde(default, alias = "explanation")]
    sentence: String,
    #[serde(default)]
    quotes: Vec<i64>,
}

/// An answer kept for this text and this choice of models; with no model known, the last one.
fn kept_answer(
    t: &Arc<dyn Tables>,
    kind: &str,
    base: &str,
    models: Option<&str>,
) -> Result<Option<String>, CommandError> {
    let key = models.map_or_else(|| base.to_owned(), |m| format!("{base}@{m}"));
    t.memo(kind, &key).map_err(store_failed)
}

/// Keep an answer for this choice of models, and as the last one.
fn keep_answer(
    t: &Arc<dyn Tables>,
    kind: &str,
    base: &str,
    models: Option<&str>,
    value: &str,
) -> Result<(), CommandError> {
    t.put_memo(kind, base, value).map_err(store_failed)?;
    if let Some(m) = models {
        t.put_memo(kind, &format!("{base}@{m}"), value)
            .map_err(store_failed)?;
    }
    Ok(())
}

impl Connections {
    /// Which models a request would go to, as one mark: an answer kept from another choice of
    /// models is not taken for this one's. `None` when no model is known.
    async fn models_asked(&self, cx: &Cx) -> Option<String> {
        let m: Models = self.call(cx, "inference.models", json!(null)).await.ok()?;
        let first = m.order.first();
        let server = (m.runs != Runs::Local).then(|| {
            let offered = m
                .servers
                .iter()
                .find_map(|s| s.models.first().map(|x| format!("{}/{x}", s.id)));
            (m.routes.get("connections"), offered)
        });
        if first.is_none()
            && server
                .as_ref()
                .is_none_or(|s| s.0.is_none() && s.1.is_none())
        {
            return None;
        }
        Some(hash(&format!("{:?}{first:?}{server:?}", m.runs)))
    }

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
    /// `answer`: the answer's JSON schema and the room it is given, in tokens.
    async fn complete(
        &self,
        cx: &Cx,
        system: String,
        user: String,
        data: String,
        answer: (&str, u32),
        sensitivity: Sensitivity,
    ) -> Result<LlmResponse, CommandError> {
        let (schema, max_tokens) = answer;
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
        req.limits.max_tokens = max_tokens;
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

    /// The paper's own methods as the local model reads them (design §20.8), merged into its
    /// profile; asked once per text and kept. With no model, or a failed call, the profile
    /// stays as code read it.
    pub(crate) async fn read_own_methods(
        &self,
        cx: &Cx,
        t: &Arc<dyn Tables>,
        p: &mut ep_connections_contract::profile::Profile,
    ) -> Result<(), CommandError> {
        #[derive(Deserialize)]
        struct Answer {
            #[serde(default)]
            methods: Vec<Line>,
        }
        #[derive(Deserialize)]
        struct Line {
            #[serde(default)]
            name: String,
            #[serde(default)]
            quote: String,
        }
        if !own::worth_asking(p) {
            return Ok(());
        }
        let (user, data) = own::prompt(p);
        let key = format!(
            "{}:{}",
            own::PROMPT_VERSION,
            hash(&format!("{user}\n{data}"))
        );
        let models = self.models_asked(cx).await;
        let models = models.as_deref();
        let answer = if let Some(kept) = kept_answer(t, "own_methods", &key, models)? {
            kept
        } else {
            let sensitivity = self.sensitivity(cx, &[p.paper]).await;
            match self
                .complete(
                    cx,
                    own::system(),
                    user,
                    data,
                    (own::SCHEMA, OWN_TOKENS),
                    sensitivity,
                )
                .await
            {
                Ok(r) => {
                    keep_answer(t, "own_methods", &key, models, &r.content)?;
                    r.content
                }
                Err(CommandError::Cancelled) => return Err(CommandError::Cancelled),
                Err(_) => return Ok(()),
            }
        };
        if let Ok(a) = serde_json::from_str::<Answer>(&answer) {
            let said: Vec<own::Said> = a
                .methods
                .into_iter()
                .map(|l| own::Said {
                    name: l.name,
                    quote: l.quote,
                })
                .collect();
            own::merge(p, &said);
        }
        Ok(())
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
                let mut sections: Vec<(String, String)> =
                    by.into_iter().map(|((_, t), s)| (t, s)).collect();
                // The whole method part is many long calls: the section that describes the
                // paper's own method is the card (design §20.7).
                if paragraph.is_none() {
                    sections = own_section(&p, sections);
                }
                Ok(sections)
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
        let models = self.models_asked(cx).await;
        let models = models.as_deref();
        if !i.force
            && let Some(kept) = kept_answer(&t, "card", &key, models)?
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
                        // A card asks for ten fields, each with its quote (design §20.7).
                        (card::SCHEMA, CARD_TOKENS),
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
        let kept = serde_json::to_string(&c).map_err(|e| failed("output", e))?;
        keep_answer(&t, "card", &key, models, &kept)?;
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
        let models = self.models_asked(cx).await;
        let models = models.as_deref();
        if !i.force
            && let Some(kept) = kept_answer(&t, "explanation", &key, models)?
        {
            // A kept drop is "!" and its reason (design §20.7).
            match kept.strip_prefix('!') {
                Some(why) => {
                    e.explanation = None;
                    e.explanation_dropped = serde_json::from_value(json!(why)).ok();
                }
                None => e.explanation = (!kept.is_empty()).then_some(kept),
            }
            return Ok(e);
        }
        let sensitivity = self.sensitivity(cx, &[e.a, e.b]).await;
        let r = self
            .complete(
                cx,
                explain::system(),
                user,
                data,
                (explain::SCHEMA, EXPLAIN_TOKENS),
                sensitivity,
            )
            .await?;
        let verdict = match serde_json::from_str::<ExplainAnswer>(&r.content) {
            Ok(a) => explain::checked(&e, a.related, &a.sentence, &a.quotes),
            Err(_) => Err(ExplanationDropped::Unreadable),
        };
        let kept = match verdict {
            Ok(s) => {
                e.explanation = Some(s.clone());
                e.explanation_dropped = None;
                s
            }
            Err(why) => {
                e.explanation = None;
                e.explanation_dropped = Some(why);
                format!(
                    "!{}",
                    serde_json::to_value(why)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_owned))
                        .unwrap_or_default()
                )
            }
        };
        keep_answer(&t, "explanation", &key, models, &kept)?;
        t.put_edge(&e).map_err(store_failed)?;
        Ok(e)
    }
}
