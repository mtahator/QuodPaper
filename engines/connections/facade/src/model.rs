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
use ep_inference_client::{Ask, PromptAsset};
use ep_inference_contract::{Models, Runs, Sensitivity};
use futures::{StreamExt, TryStreamExt};
use serde::Deserialize;
use serde_json::json;

use crate::{Connections, store_failed};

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

/// What the models are told, with its versions and the room each answer is given.
static PROMPTS: PromptAsset = PromptAsset::new(include_str!("../assets/prompts.toml"));

/// A question of the engine with the prompt called `name`, for JSON of this schema. Nobody is
/// waiting: what a person asks of a model goes first.
fn ask(name: &str, question: String, data: String, schema: &str) -> Result<Ask, CommandError> {
    let mut ask = Ask::prompt("connections", PROMPTS.get(name)?, question)
        .data(data)
        .background(true);
    if let Ok(schema) = serde_json::from_str(schema) {
        ask = ask.schema(schema);
    }
    Ok(ask)
}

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
        let chosen = m.routes.get("digest").filter(|to| *to != "local");
        let server = (m.runs != Runs::Local || chosen.is_some()).then(|| {
            let offered = m
                .servers
                .iter()
                .find_map(|s| s.models.first().map(|x| format!("{}/{x}", s.id)));
            (m.routes.get("digest"), offered)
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
            PROMPTS.get("own_methods")?.version,
            hash(&format!("{user}\n{data}"))
        );
        let models = self.models_asked(cx).await;
        let models = models.as_deref();
        let answer = if let Some(kept) = kept_answer(t, "own_methods", &key, models)? {
            kept
        } else {
            let sensitivity = self.model.of_papers(cx, &[p.paper], &[], None).await;
            let _mark = self.model.mark(cx, sensitivity);
            let question = ask("own_methods", user, data, own::SCHEMA)?;
            match self.model.text(cx, question).await {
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
                    .ok_or_else(|| {
                        CommandError::failed(errors::NO_PROFILE, "profile the paper first")
                    })?;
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
                    .map_err(|e| CommandError::failed(errors::NO_PACK, e))?;
                let (ix, page) = pages
                    .iter()
                    .enumerate()
                    .find(|(_, p)| p.title == *title)
                    .ok_or_else(|| {
                        CommandError::failed(errors::NOT_FOUND, format!("no page {title}"))
                    })?;
                let info = self
                    .packs
                    .packs()
                    .map_err(store_failed)?
                    .into_iter()
                    .find(|p| p.id == *pack)
                    .ok_or_else(|| CommandError::failed(errors::NO_PACK, pack.clone()))?;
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
            return Err(CommandError::failed(
                errors::NOT_FOUND,
                "no method section to make a card of",
            ));
        }
        let all: String = sections.iter().fold(String::new(), |mut all, (t, s)| {
            let _ = writeln!(all, "{t}\n{s}");
            all
        });
        let prompt = PROMPTS.get("card")?.version;
        let key = format!("{prompt}:{}", hash(&all));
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
            Sensitivity::Any.into()
        } else {
            self.model.of_papers(cx, &papers, &[], None).await
        };
        let _mark = self.model.mark(cx, sensitivity);
        let mut parts = Vec::new();
        let mut dropped = 0;
        let mut model = String::new();
        let mut windows = Vec::new();
        for (title, text) in &sections {
            for w in card::windows(text) {
                let question = ask("card", card::user(title), w.to_owned(), card::SCHEMA)?;
                windows.push((w.to_owned(), question));
            }
        }
        // All at once on a server elsewhere, one after the other on this computer.
        let most = self.model.at_once(cx, "connections").await;
        let answers: Vec<_> = futures::stream::iter(windows)
            .map(|(w, question)| async move {
                let r = self.model.text(cx, question).await?;
                Ok::<_, CommandError>((w, r))
            })
            .buffered(most)
            .try_collect()
            .await?;
        for (w, r) in answers {
            model.clone_from(&r.model);
            let a: CardAnswer =
                serde_json::from_str(&r.content).unwrap_or(CardAnswer { lines: vec![] });
            let (kept, d) = card::check(
                a.lines
                    .into_iter()
                    .map(|l| (l.field, l.value, l.quote))
                    .collect(),
                &w,
            );
            dropped += d;
            parts.push(kept);
        }
        let c = MethodCard {
            of: i.of.clone(),
            lines: card::reduce(parts),
            dropped,
            model,
            prompt,
        };
        let kept = serde_json::to_string(&c).map_err(|e| CommandError::failed("output", e))?;
        keep_answer(&t, "card", &key, models, &kept)?;
        Ok(c)
    }

    /// Check an edge against its quotes and explain it (design §10.4, §16.8). `ahead`: nobody
    /// waits for it, so what a person asks goes first.
    #[allow(clippy::many_single_char_names)] // i, t, e, s, m: input, tables, edge, section, model
    pub(crate) async fn explain(
        &self,
        cx: &Cx,
        i: &ExplainRequest,
        ahead: bool,
    ) -> Result<Edge, CommandError> {
        let t = self.tables(cx).await?;
        let mut e = t.edge(&i.id).map_err(store_failed)?.ok_or_else(|| {
            CommandError::failed(errors::NOT_FOUND, format!("no connection {}", i.id))
        })?;
        let (user, data) = explain::prompt(&e);
        let key = format!(
            "{}:{}",
            PROMPTS.get("explain")?.version,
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
        let sensitivity = self.model.of_papers(cx, &[e.a, e.b], &[], None).await;
        let _mark = self.model.mark(cx, sensitivity);
        let question = ask("explain", user, data, explain::SCHEMA)?.background(ahead);
        let r = self.model.text(cx, question).await?;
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
        // The links may have been made again meanwhile: only the same one takes the sentence.
        let _one = self.work.lock().await;
        if let Some(mut now) = t.edge(&e.id).map_err(store_failed)?
            && now.kind == e.kind
            && now.evidence == e.evidence
        {
            now.explanation.clone_from(&e.explanation);
            now.explanation_dropped = e.explanation_dropped;
            self.changing(t.as_ref(), || t.put_edge(&now))?;
        }
        Ok(e)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{PROMPTS, card};

    #[test]
    fn every_prompt_asked_for_is_there_with_the_room_of_its_answer() {
        assert_eq!(
            PROMPTS.all().unwrap().names().collect::<Vec<_>>(),
            ["card", "explain", "own_methods"]
        );
        for name in ["card", "explain", "own_methods"] {
            assert!(PROMPTS.get(name).unwrap().tokens.is_some(), "{name}");
        }
    }

    #[test]
    fn the_prompt_names_every_field_and_the_schema_parses_as_text() {
        let s = &PROMPTS.get("card").unwrap().system;
        for (_, n) in card::FIELDS {
            assert!(s.contains(&format!("- {n}:")));
            assert!(card::SCHEMA.contains(&format!("\"{n}\"")));
        }
    }
}
