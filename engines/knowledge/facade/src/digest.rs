//! Making the digest of a paper (contract: *The digest*, *How a summary is made right*).

use std::collections::{HashSet, VecDeque};

use ep_bus::{CommandError, Cx};
use ep_document_contract::{
    Contents, LinkTarget, ObjectKind, OutlineItem, PageText, PaperPage, PaperText,
};
use ep_inference_client::{Marked, Said};
use ep_inference_contract::Sensitivity;
use ep_knowledge_contract::{
    DIGEST_VERSION, Digest, Kind, Level, Method, ObjectDigest, Quote, Role, SectionDigest, Source,
    errors,
};
use ep_knowledge_core::{check, head, pages, split, squash};
use ep_types::{BlobRef, PaperId};
use futures::StreamExt as _;
use futures::stream::FuturesUnordered;
use serde_json::{Value, json};

use super::{Knowledge, PROMPTS, ask};

/// Kinds of document a model may choose.
const KINDS: [&str; 12] = [
    "research paper",
    "report",
    "thesis",
    "book",
    "manual",
    "slides",
    "poster",
    "form",
    "invoice or receipt",
    "letter",
    "lecture notes",
    "other",
];
const ROLES: [&str; 13] = [
    "introduction",
    "background",
    "method",
    "data",
    "results",
    "discussion",
    "conclusion",
    "instructions",
    "legal",
    "administrative",
    "appendix",
    "references",
    "other",
];
/// Another paper goes first.
pub(crate) const GAVE_WAY: &str = "gave_way";
/// Told while a paper is read: the section it is at, how many there are and, before another one is
/// sent, how many may go at the same time. False: stop here, something else goes first.
pub(crate) type Step<'a> = &'a (dyn Fn(usize, usize, Option<usize>) -> bool + Send + Sync);
/// Sentences and characters of a section shown to the model.
const SENTENCES: usize = 60;
const SENTENCE: usize = 420;

/// Characters of a question besides the sentences: the heading and the form of the answer.
const FORM: usize = 700;
/// Tokens of an answer.
const ANSWER: usize = 170;
/// Tokens of the card of the whole paper, and those of each section's card it is made from.
const WHOLE: usize = 700;
const CARD: usize = 90;

/// The sentences of a section that are shown to the model.
fn shown(piece: &split::Piece) -> Vec<(u32, String)> {
    piece
        .sentences()
        .into_iter()
        .filter(|(_, t)| t.chars().count() > 12)
        .take(SENTENCES)
        .collect()
}

/// Is a section of this role read by a model?
pub(crate) fn is_read(r: Role) -> bool {
    !matches!(r, Role::References | Role::Administrative)
}

/// About how many tokens reading these sections takes, at four characters a token.
fn tokens<'a>(read: impl Iterator<Item = &'a split::Piece>, methods: usize) -> u32 {
    let told = PROMPTS
        .get("digest.section")
        .map_or(0, |p| p.system.chars().count());
    let each = read
        .map(shown)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let text: usize = s
                .iter()
                .map(|(_, t)| t.chars().count().min(SENTENCE) + 4)
                .sum();
            (text + told + FORM) / 4 + ANSWER + CARD
        })
        .sum::<usize>();
    u32::try_from(each + methods * ASKED + WHOLE).unwrap_or(u32::MAX)
}

fn role(s: &str) -> Role {
    serde_json::from_value(Value::String(s.into())).unwrap_or_default()
}

/// Methods asked for in one section, in how many sections of a paper, and about how many tokens
/// that adds to each.
const METHODS: usize = 5;
const TELLING: usize = 6;
const ASKED: usize = 230;

/// The sections asked for their methods: what opens the document and its method part, then those
/// whose heading tells nothing.
fn telling(roles: &[Role]) -> HashSet<usize> {
    let of = |r: Role| (0..roles.len()).filter(move |&i| roles[i] == r);
    (0..roles.len())
        .find(|&i| is_read(roles[i]))
        .into_iter()
        .chain(of(Role::Method))
        .chain(of(Role::Other))
        .fold(vec![], |mut v: Vec<usize>, i| {
            if v.len() < TELLING && !v.contains(&i) {
                v.push(i);
            }
            v
        })
        .into_iter()
        .collect()
}

/// The methods a section's answer names: each stands in the sentence it points to.
fn methods(said: &Value, sentences: &[(u32, String)]) -> Vec<Method> {
    let mut out: Vec<Method> = vec![];
    for m in said.as_array().into_iter().flatten().take(METHODS) {
        let at = m["sentence"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok()?.checked_sub(1));
        let Some((page, text)) = at.and_then(|i| sentences.get(i)) else {
            continue;
        };
        let name = [m["name"].as_str().unwrap_or_default().to_string()];
        let Some(name) = check::keep_terms(&name, text, 1).pop() else {
            continue;
        };
        if out.iter().all(|x| !x.name.eq_ignore_ascii_case(&name)) {
            out.push(Method {
                name,
                usage: serde_json::from_value(m["use"].clone()).unwrap_or_default(),
                quote: Quote {
                    page: *page,
                    text: text.clone(),
                },
            });
        }
    }
    out
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(str::to_string))
        .collect()
}

fn flatten(items: &[OutlineItem], level: u32, out: &mut Vec<split::Heading>) {
    for i in items {
        if let Some(LinkTarget::Page { page, .. }) = &i.target {
            out.push(split::Heading {
                title: i.title.clone(),
                level,
                page: *page,
            });
        }
        if level < 6 {
            flatten(&i.children, level + 1, out);
        }
    }
}

/// The section's own first sentences, when no card could be made.
fn quote(piece: &split::Piece, s: &mut SectionDigest) {
    s.support = piece
        .sentences()
        .into_iter()
        .filter(|(_, t)| t.chars().count() > 12)
        .take(2)
        .map(|(page, text)| Quote { page, text })
        .collect();
    let text = s
        .support
        .iter()
        .map(|q| q.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    s.summary = head(&text, 700).to_string();
    s.source = if s.summary.is_empty() {
        Source::None
    } else {
        Source::Quoted
    };
}

/// The document's own cards: its conclusion or its start.
fn own_card(d: &Digest) -> String {
    d.sections
        .iter()
        .find(|s| s.role == Role::Conclusion && !s.summary.is_empty())
        .or_else(|| d.sections.iter().find(|s| !s.summary.is_empty()))
        .map(|s| s.summary.clone())
        .unwrap_or_default()
}

/// What is needed of a paper.
#[derive(Debug, Clone)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub file: BlobRef,
}

impl Knowledge {
    /// The text of every page, with its boxes (empty where a page cannot be read). Running heads,
    /// page numbers and side strips are not the paper's text: they are blanked with spaces, so
    /// passages leave them out and character offsets stay where they were.
    pub(crate) async fn page_texts(
        &self,
        cx: &Cx,
        file: &BlobRef,
    ) -> Result<Vec<PageText>, CommandError> {
        let read: PaperText = self
            .call(
                cx,
                "document.paper_text",
                json!({ "file": file, "background": true }),
            )
            .await?;
        let pages: Vec<PageText> = read.pages.into_iter().map(PaperPage::body).collect();
        if pages.iter().all(|p| p.text.trim().is_empty()) {
            return Err(CommandError::failed(
                errors::NO_TEXT,
                "this document has no text",
            ));
        }
        Ok(pages)
    }

    /// The headings: the PDF's outline, else those found on the pages.
    pub(crate) async fn headings(&self, cx: &Cx, file: &BlobRef) -> Vec<split::Heading> {
        let mut heads = vec![];
        let outline: Vec<OutlineItem> = self
            .call(cx, "document.outline", json!({ "file": file }))
            .await
            .unwrap_or_default();
        flatten(&outline, 1, &mut heads);
        // The bookmarks, unless the headings printed on the pages say more: some publishers'
        // bookmarks list only "Abstract" and "Acknowledgments" around the whole paper.
        let c: Result<Contents, _> = self
            .call(cx, "document.contents", json!({ "file": file }))
            .await;
        if let Ok(c) = c {
            let mut printed = vec![];
            flatten(&c.sections, 1, &mut printed);
            if printed.len() >= 2 && printed.len() > heads.len() + heads.len() / 2 + 1 {
                heads = printed;
            }
        }
        heads
    }

    /// Text of every page, and its pieces.
    async fn pieces(
        &self,
        cx: &Cx,
        file: &BlobRef,
    ) -> Result<(u32, Vec<split::Piece>), CommandError> {
        let texts = self.page_texts(cx, file).await?;
        let heads = self.headings(cx, file).await;
        let pages: Vec<String> = texts.into_iter().map(|t| t.text).collect();
        let n = u32::try_from(pages.len()).unwrap_or(u32::MAX);
        let pages = split::without_running(&pages);
        Ok((n, split::split(&pages::joined(&pages, &heads), &heads)))
    }

    async fn objects(&self, cx: &Cx, file: &BlobRef) -> Vec<ObjectDigest> {
        let c: Result<Contents, _> = self
            .call(cx, "document.contents", json!({ "file": file }))
            .await;
        let Ok(c) = c else { return vec![] };
        c.figures
            .into_iter()
            .map(|o| (Kind::Figure, o))
            .chain(c.tables.into_iter().map(|o| (Kind::Table, o)))
            .chain(c.equations.into_iter().map(|o| (Kind::Equation, o)))
            .filter(|(_, o)| !matches!(o.kind, ObjectKind::Heading))
            .map(|(kind, o)| ObjectDigest {
                kind,
                label: o.label.unwrap_or_default(),
                page: o.rect.page,
                y: o.rect.y0,
                rect: Some([o.rect.x0, o.rect.y0, o.rect.x1, o.rect.y1]),
                object: o.id,
                caption: head(&squash(&o.text.unwrap_or_default()), 400).to_string(),
            })
            .collect()
    }

    /// A digest without a model.
    pub(crate) async fn basic(
        &self,
        cx: &Cx,
        item: &Item,
    ) -> Result<(Digest, Vec<split::Piece>), CommandError> {
        let (pages, pieces) = self.pieces(cx, &item.file).await?;
        let objects = self.objects(cx, &item.file).await;
        let roles = split::roles(&pieces);
        let sections: Vec<SectionDigest> = pieces
            .iter()
            .zip(roles)
            .enumerate()
            .map(|(i, (p, role))| {
                let role = role.unwrap_or_default();
                let quiet = !is_read(role);
                SectionDigest {
                    id: format!("s{}", i + 1),
                    title: head(&p.title, 160).to_string(),
                    level: p.level,
                    pages: p.pages(),
                    role,
                    terms: if quiet {
                        vec![]
                    } else {
                        check::telling(&p.text(), 8)
                    },
                    ..SectionDigest::default()
                }
            })
            .collect();
        let all: String = pieces
            .iter()
            .filter(|p| split::role_of(&p.title) != Some(Role::References))
            .map(split::Piece::text)
            .collect::<Vec<_>>()
            .join(" ");
        let d = Digest {
            version: DIGEST_VERSION,
            paper: item.id.clone(),
            file: Some(item.file.hash.to_string()),
            pages,
            level: Level::Basic,
            complete: true,
            title: item.title.clone(),
            topics: check::telling(&all, 8),
            tokens: tokens(
                pieces
                    .iter()
                    .zip(&sections)
                    .filter(|(_, s)| is_read(s.role))
                    .map(|(p, _)| p),
                telling(&sections.iter().map(|s| s.role).collect::<Vec<_>>()).len(),
            ),
            sections,
            objects,
            made_ms: cx.clock.now_ms(),
            ..Digest::default()
        };
        Ok((d, pieces))
    }

    /// The card of one section.
    #[allow(clippy::too_many_lines)] // asked, checked, kept
    pub(crate) async fn section(
        &self,
        cx: &Cx,
        piece: &split::Piece,
        s: &mut SectionDigest,
        with_methods: bool,
    ) -> Result<String, CommandError> {
        let sentences = shown(piece);
        if sentences.is_empty() {
            return Ok(String::new());
        }
        let source = piece.text();
        let lines = sentences
            .iter()
            .enumerate()
            .map(|(i, (_, t))| format!("{}. {}", i + 1, head(t, SENTENCE)))
            .collect::<Vec<_>>()
            .join("\n");
        let mut schema = json!({
            "type": "object",
            "properties": {
                "summary": { "type": "string", "maxLength": 520 },
                "tags": { "type": "array", "items": { "type": "string", "maxLength": 40 }, "maxItems": 5 },
                "terms": { "type": "array", "items": { "type": "string", "maxLength": 40 }, "maxItems": 6 },
                "role": { "type": "string", "enum": ROLES },
                "support": { "type": "array", "items": { "type": "integer", "minimum": 1, "maximum": sentences.len() }, "maxItems": 3 }
            },
            "required": ["summary", "tags", "terms", "role", "support"],
            "additionalProperties": false
        });
        let mut question = format!("Heading: {}", s.title);
        if with_methods {
            question = format!("{question}\n\n{}", PROMPTS.get("digest.methods")?.system);
            schema["properties"]["methods"] = json!({
                "type": "array", "maxItems": METHODS, "items": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "maxLength": 60 },
                        "use": { "type": "string", "enum": ["used", "mentioned", "unclear"] },
                        "sentence": { "type": "integer", "minimum": 1, "maximum": sentences.len() }
                    },
                    "required": ["name", "use", "sentence"],
                    "additionalProperties": false
                }
            });
            if let Some(needed) = schema["required"].as_array_mut() {
                needed.push(json!("methods"));
            }
        }
        let told = |question| {
            Ok::<_, CommandError>(
                ask("digest.section", question, schema.clone())?
                    .data(lines.clone())
                    .background(true),
            )
        };
        let Said {
            value: mut said,
            model,
        } = self
            .model
            .json::<Value>(cx, told(question.clone())?)
            .await?;
        let mut summary =
            check::clean_summary(said["summary"].as_str().unwrap_or_default(), &s.title);
        let wrong = check::wrong_numbers(&summary, &source);
        if !wrong.is_empty() {
            let again = format!(
                "{question}\n\nThese numbers do not stand in the section: {}. Write the card again without them.",
                wrong.join(", ")
            );
            if let Ok(Said { value: v, .. }) = self.model.json::<Value>(cx, told(again)?).await {
                summary = check::clean_summary(v["summary"].as_str().unwrap_or_default(), &s.title);
                said = v;
            }
            summary = check::drop_wrong(&summary, &source);
        }
        s.support = said["support"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .filter_map(|n| sentences.get(usize::try_from(n).ok()?.checked_sub(1)?))
            .map(|(page, t)| Quote {
                page: *page,
                text: t.clone(),
            })
            .fold(vec![], |mut v: Vec<Quote>, q| {
                if !v.contains(&q) {
                    v.push(q);
                }
                v
            });
        // The card is the model's only when the section carries it; else the section's own words.
        (s.summary, s.source) =
            if !summary.is_empty() && check::grounded(&summary, &source) >= check::GROUNDED {
                (head(&summary, 700).to_string(), Source::Written)
            } else {
                let own = if s.support.is_empty() {
                    sentences
                        .iter()
                        .take(2)
                        .map(|(p, t)| Quote {
                            page: *p,
                            text: t.clone(),
                        })
                        .collect()
                } else {
                    s.support.clone()
                };
                let text = own
                    .iter()
                    .map(|q| q.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                (head(&text, 700).to_string(), Source::Quoted)
            };
        s.tags = check::clean_tags(&strings(&said["tags"]), 6);
        let terms = check::keep_terms(&strings(&said["terms"]), &source, 8);
        if !terms.is_empty() {
            s.terms = terms;
        }
        s.methods = with_methods.then(|| methods(&said["methods"], &sentences));
        if s.role == Role::Other {
            s.role = role(said["role"].as_str().unwrap_or("other"));
        }
        Ok(model)
    }

    /// The card of the whole paper, from its sections' cards.
    async fn whole(&self, cx: &Cx, d: &mut Digest) -> Result<(), CommandError> {
        let cards: Vec<String> = d
            .sections
            .iter()
            .filter(|s| !s.summary.is_empty() && s.role != Role::References)
            .map(|s| format!("{}: {}", head(&s.title, 80), head(&s.summary, 320)))
            .collect();
        if cards.is_empty() {
            return Ok(());
        }
        // At most what fits: every k-th section of a long document.
        let step = cards.len().div_ceil(40);
        let data = cards
            .iter()
            .step_by(step)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");
        let source = format!("{} {}", d.title, cards.join(" "));
        let schema = json!({
            "type": "object",
            "properties": {
                "summary": { "type": "string", "maxLength": 900 },
                "topics": { "type": "array", "items": { "type": "string", "maxLength": 40 }, "maxItems": 8 },
                "kind": { "type": "string", "enum": KINDS },
                "questions": { "type": "array", "items": { "type": "string", "maxLength": 120 }, "maxItems": 4 }
            },
            "required": ["summary", "topics", "kind", "questions"],
            "additionalProperties": false
        });
        let question = format!("Title: {}\nPages: {}", head(&d.title, 200), d.pages);
        let told = |question| {
            Ok::<_, CommandError>(
                ask("digest.paper", question, schema.clone())?
                    .data(data.clone())
                    .background(true),
            )
        };
        let mut said = self
            .model
            .json::<Value>(cx, told(question.clone())?)
            .await?
            .value;
        let mut summary =
            check::clean_summary(said["summary"].as_str().unwrap_or_default(), &d.title);
        let wrong = check::wrong_numbers(&summary, &source);
        if !wrong.is_empty() {
            let again = format!(
                "{question}\n\nThese numbers do not stand in the cards: {}. Write the card again without them.",
                wrong.join(", ")
            );
            if let Ok(Said { value: v, .. }) = self.model.json::<Value>(cx, told(again)?).await {
                summary = check::clean_summary(v["summary"].as_str().unwrap_or_default(), &d.title);
                said = v;
            }
            summary = check::drop_wrong(&summary, &source);
        }
        d.summary = if check::grounded(&summary, &source) >= check::GROUNDED {
            head(&summary, 1400).to_string()
        } else {
            own_card(d)
        };
        let topics = check::clean_tags(&strings(&said["topics"]), 8);
        if !topics.is_empty() {
            d.topics = topics;
        }
        d.kind = said["kind"].as_str().unwrap_or("other").to_string();
        d.questions = strings(&said["questions"])
            .iter()
            .filter_map(|q| check::clean_question(q))
            .take(5)
            .collect();
        Ok(())
    }

    /// A call of its own within `cx`, marked with this paper: what its text may reach is asked anew
    /// each time, so a paper kept offline while it is being read stays here from then on.
    pub(crate) async fn about(&self, cx: &Cx, paper: &str) -> (Cx, Marked) {
        let mut own = Cx::new(
            cx.actor.clone(),
            cx.ids.next(),
            cx.clock.clone(),
            cx.ids.clone(),
        );
        own.cancel = cx.cancel.clone();
        let mark = match paper.parse::<PaperId>() {
            Ok(id) => self.mark(&own, Some(vec![id]), vec![]).await,
            Err(_) => self.model.mark(&own, Sensitivity::LocalOnly),
        };
        (own, mark)
    }

    /// How many sections of this paper are worth reading at the same time.
    pub(crate) async fn at_once(&self, cx: &Cx, paper: &str) -> usize {
        let (own, _mark) = self.about(cx, paper).await;
        self.model.at_once(&own, "digest.section").await
    }

    /// Make (or finish) the full digest; it is kept after every section. On this computer the
    /// sections are read one after the other; a server elsewhere gets them all at once. `step` is
    /// told where it is and how many go at once, and says whether to go on.
    #[allow(clippy::too_many_lines)] // sent, received, kept
    pub(crate) async fn full(
        &self,
        cx: &Cx,
        item: &Item,
        old: Option<Digest>,
        step: Step<'_>,
    ) -> Result<Digest, CommandError> {
        let (mut d, pieces) = self.basic(cx, item).await?;
        let for_methods = telling(&d.sections.iter().map(|s| s.role).collect::<Vec<_>>());
        // Go on where it stopped, when the document is still cut the same way.
        if let Some(o) =
            old.filter(|o| o.version == DIGEST_VERSION && o.sections.len() == d.sections.len())
        {
            for (new, was) in d.sections.iter_mut().zip(o.sections) {
                if new.title == was.title && new.pages == was.pages && was.source != Source::None {
                    *new = was;
                }
            }
            d.model = o.model;
        }
        d.level = Level::Full;
        d.complete = false;
        let total = pieces.len();
        let mut left: VecDeque<usize> = d
            .sections
            .iter()
            .enumerate()
            .filter(|(_, s)| s.source == Source::None && is_read(s.role))
            .map(|(i, _)| i)
            .collect();
        let mut asked = FuturesUnordered::new();
        // A question that failed among many is asked once more, by itself.
        let (mut many, mut alone, mut again) = (false, false, HashSet::new());
        let mut ended = None;
        loop {
            while ended.is_none()
                && let Some(&i) = left.front()
            {
                let most = if alone {
                    1
                } else {
                    self.at_once(cx, &item.id).await
                };
                if asked.len() >= most {
                    break;
                }
                many |= most > 1;
                // What a person wants first goes first; what is made so far is kept.
                let at = total - left.len() - asked.len() + 1;
                if !step(at, total, Some(most)) {
                    ended = Some(CommandError::failed(GAVE_WAY, "another paper goes first"));
                    break;
                }
                left.pop_front();
                let (piece, mut s) = (&pieces[i], d.sections[i].clone());
                let with_methods = for_methods.contains(&i);
                asked.push(async move {
                    let (own, _mark) = self.about(cx, &item.id).await;
                    let r = self.section(&own, piece, &mut s, with_methods).await;
                    (i, s, r)
                });
            }
            let Some((i, mut section, said)) = asked.next().await else {
                break;
            };
            match said {
                Ok(model) => {
                    if !model.is_empty() {
                        d.model = Some(model);
                    }
                }
                // One section that cannot be read does not lose the others.
                Err(CommandError::Failed { kind, .. }) if kind == "bad_output" => {
                    quote(&pieces[i], &mut section);
                }
                Err(why) => {
                    let cancelled = matches!(why, CommandError::Cancelled);
                    if ended.is_none() && many && !cancelled && again.insert(i) {
                        alone = true;
                        left.push_back(i);
                    } else {
                        ended.get_or_insert(why);
                    }
                    continue;
                }
            }
            d.sections[i] = section;
            // What is made so far is kept, and can be read.
            self.keep(cx, &d).await?;
            self.say_digested(cx, &d);
            if !asked.is_empty() {
                step(total - left.len() - asked.len() + 1, total, None);
            }
        }
        drop(asked);
        if let Some(e) = ended {
            return Err(e);
        }
        let (own, _mark) = self.about(cx, &item.id).await;
        match self.whole(&own, &mut d).await {
            Ok(()) => {}
            // No card of the whole: what its own sections say.
            Err(CommandError::Failed { kind, message }) if kind == "bad_output" => {
                tracing::info!(paper = %item.title, %message, "no card of the whole paper");
                d.summary = own_card(&d);
            }
            Err(e) => {
                self.keep(cx, &d).await?;
                return Err(e);
            }
        }
        d.complete = true;
        d.made_ms = cx.clock.now_ms();
        self.keep(cx, &d).await?;
        Ok(d)
    }

    /// Keep a digest with its paper.
    pub(crate) async fn keep(&self, cx: &Cx, d: &Digest) -> Result<(), CommandError> {
        let data = serde_json::to_value(d).unwrap_or_default();
        self.call(
            cx,
            "workspace.save_digest",
            json!({ "paper": d.paper, "data": data }),
        )
        .await
    }
}
