//! `understanding.review_links`: the language model reviews the paper's citation links (plan
//! 2026-12-12 A6, founder request).
//!
//! The rules of the Document engine find the markers; the model only reads them. (a) Every
//! author–year, narrative or PDF-link marker is shown with its sentence, the entry it points at
//! and up to three other entries of the same name or year: the model says right, wrong (with the
//! better one) or unsure. The "wrong" ones are asked once more with only the two entries; a link
//! changes only when both answers agree, otherwise it is marked unsure. (b) Sentences that name an author
//! and a year but have no marker are shown with the entries; a found citation is kept only when
//! the sentence has the entry's surname and year. Nothing in the detection changes: the results
//! are link overrides kept by the Document engine (`document.set_link_overrides`), each one with
//! the model and its reason, and each one can be undone.
//!
//! Many items go in one question, one paper is checked at a time, and what this model has looked
//! at with these prompts is remembered by the Document engine (`document.links_checked`), so a
//! check that was stopped goes on where it was and a checked paper is not asked about again.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::ops::Range;
use std::time::Instant;

use ep_bus::cache::cache_key;
use ep_bus::{CommandError, Cx};
use ep_document_contract::{
    CitationMarker, DocInfo, LinkOverride, LinkTo, MarkerStyle, OverrideKind, PageCitations,
    PageText, Reference, ReferenceFix,
};
use ep_inference_client::{Ask, Said};
use ep_text::sentences;
use ep_types::{PageQuad, PageRect};
use ep_understanding_contract::{LinksReviewed, ReviewLinks};
use serde_json::{Value, json};

use super::prompts::PROMPTS;
use super::{Understanding, head, ms, squash};

/// Links in one question, and characters of them: with every link at its longest, no more is shown
/// than when 12 went together (plan §4.2).
const BATCH: usize = 20;
const SHOWN: usize = 14_000;
/// Entries, or disputed links, in one question.
const FEW: usize = 12;
/// Sentences of one page that may be missed citations.
const OF_A_PAGE: usize = 12;
/// Characters of a sentence and of an entry shown to the model.
const SENTENCE: usize = 360;
const ENTRY: usize = 220;
/// Most other entries shown with a link.
const OTHERS: usize = 3;

/// One link to check.
struct Item {
    page: u32,
    marker: CitationMarker,
    entry: u32,
    others: Vec<u32>,
    sentence: String,
    /// The words just before the marker on the page.
    before: String,
    /// What the model is shown of it, and what that is remembered by.
    shown: String,
    word: String,
}

/// A sentence that may cite an entry the rules missed.
struct Missed {
    /// Which of the texts, and where in it (bytes).
    text: usize,
    at: Range<usize>,
    shown: String,
    word: String,
}

/// What a file's links have been asked about. The word of a thing is made of the model, the
/// prompts and all that is shown of it: when one of them changes it is another word.
struct Looked {
    before: HashSet<String>,
    now: Vec<String>,
    model: String,
}

impl Looked {
    fn word(&self, tasks: &[&str], shown: &str) -> String {
        let prompts: Vec<String> = tasks.iter().map(|t| PROMPTS.used(t)).collect();
        let made_of = json!({ "model": self.model, "shown": shown });
        cache_key("understanding.review_links", &prompts.join(" "), &made_of).to_hex()[..16]
            .to_owned()
    }

    fn knows(&self, word: &str) -> bool {
        self.before.contains(word)
    }
}

/// Cut things of these lengths into questions of at most `most` things and `room` characters.
fn questions(lengths: impl Iterator<Item = usize>, most: usize, room: usize) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut used = 0;
    for (n, len) in lengths.enumerate() {
        match out.last_mut() {
            Some(q) if q.len() < most && used + len <= room => {
                q.end = n + 1;
                used += len;
            }
            _ => {
                out.push(n..n + 1);
                used = len;
            }
        }
    }
    out
}

/// The item an answer is about, when it is one of `count`.
fn item_of(answer: &Value, field: &str, count: usize) -> Option<usize> {
    let n = usize::try_from(answer[field].as_u64()?).ok()?;
    (n < count).then_some(n)
}

/// Letters and digits only, lower case, without accents, to compare names.
fn fold(s: &str) -> String {
    ep_text::fold(s)
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// The surname in a name as printed ("Smith, J.", "J. Smith", "Smith JA"): its first word that
/// is more than one letter and not initials ("J.-F.").
fn family(name: &str) -> &str {
    name.split([',', ' '])
        .find(|w| w.chars().count() > 1 && w.split(['.', '-']).any(|part| part.chars().count() > 1))
        .unwrap_or("")
}

/// The byte of `text` where the folded `name` begins, within one of its words.
fn name_at(text: &str, name: &str) -> Option<usize> {
    if name.is_empty() {
        return None;
    }
    let mut start = 0;
    for word in text.split_inclusive(char::is_whitespace) {
        let (mut folded, mut from) = (String::new(), Vec::new());
        for (i, c) in word.char_indices() {
            let plain = fold(c.encode_utf8(&mut [0; 4]));
            from.extend(std::iter::repeat_n(start + i, plain.len()));
            folded.push_str(&plain);
        }
        if let Some(at) = folded.find(name) {
            return from.get(at).copied();
        }
        start += word.len();
    }
    None
}

/// The first author's surname of an entry, folded.
fn surname(r: &Reference) -> String {
    fold(family(
        r.authors.first().map_or(r.text.as_str(), String::as_str),
    ))
}

/// Where a marker is in its page's text (bytes): of the places with its words, the one whose
/// characters are where its box is.
fn marker_at(pt: &PageText, m: &CitationMarker) -> Option<usize> {
    let needle = m.text.trim();
    let q = m.quads.first().map(PageQuad::bounds);
    let mut best: Option<(f32, usize)> = None;
    for (at, _) in pt.text.match_indices(needle) {
        let ca = pt.text[..at].chars().count();
        let d = match (q, rect_of(pt, ca, ca + needle.chars().count())) {
            (Some(q), Some(r)) => (r.x0 - q.x0).abs() + (r.y0 - q.y0).abs(),
            _ => f32::MAX,
        };
        if best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, at));
        }
    }
    best.map(|(_, at)| at)
}

/// Up to 80 characters of a page's text just before byte `at`.
fn words_before(text: &str, at: usize) -> String {
    let mut v: Vec<char> = text[..at].chars().rev().take(80).collect();
    v.reverse();
    v.into_iter().collect()
}

/// The sentence of a page's text around byte `at` (with the one before when it is short).
fn sentence_around(text: &str, at: usize) -> Option<String> {
    let all = sentences(text);
    let k = all.iter().position(|r| r.contains(&at))?;
    let (mut start, end) = (all[k].start, all[k].end);
    if at - start < 60 && k > 0 {
        start = all[k - 1].start;
    }
    Some(squash(&text[start..end].replace('\u{ad}', "")))
}

/// Whether an entry can be what a marker says: the marker's years include the entry's and,
/// when the marker has a name, it is the entry's first author's.
fn fits(r: &Reference, marker: &str, before: &str) -> bool {
    let years: Vec<&str> = marker
        .split(|c: char| !c.is_ascii_digit())
        .filter(|w| w.len() == 4)
        .collect();
    if !years.is_empty() && !r.year.as_deref().is_some_and(|y| years.contains(&y)) {
        return false;
    }
    // A narrative citation's marker may be only the year: the name is just before it.
    let name = surname(r);
    name.chars().count() > 1 && (fold(marker).contains(&name) || fold(before).contains(&name))
}

/// Whether bytes `a..b` of a page are part of the reference list: inside an entry's box, or
/// their words are an entry's.
fn in_reference_list(pt: &PageText, a: usize, b: usize, refs: &[Reference]) -> bool {
    let text = fold(&squash(&pt.text[a..b]));
    let start: String = text.chars().take(40).collect();
    if start.chars().count() >= 12 && refs.iter().any(|r| fold(&squash(&r.text)).contains(&start)) {
        return true;
    }
    let (ca, cb) = (pt.text[..a].chars().count(), pt.text[..b].chars().count());
    rect_of(pt, ca, cb).is_some_and(|q| {
        let (x, y) = (f32::midpoint(q.x0, q.x1), q.y0 + 2.0);
        refs.iter().any(|r| {
            r.page == pt.page
                && r.rect.x0 - 2.0 <= x
                && x <= r.rect.x1 + 2.0
                && r.rect.y0 - 2.0 <= y
                && y <= r.rect.y1 + 2.0
        })
    })
}

/// Box of characters `a..b` of a page (character indexes).
fn rect_of(pt: &PageText, a: usize, b: usize) -> Option<PageRect> {
    let boxes: Vec<[f32; 4]> = pt
        .boxes
        .get(a..b.min(pt.boxes.len()))?
        .iter()
        .flatten()
        .copied()
        .collect();
    let first = boxes.first()?;
    let mut r = PageRect {
        page: pt.page,
        x0: first[0],
        y0: first[1],
        x1: first[2],
        y1: first[3],
    };
    for q in &boxes {
        r.x0 = r.x0.min(q[0]);
        r.y0 = r.y0.min(q[1]);
        r.x1 = r.x1.max(q[2]);
        r.y1 = r.y1.max(q[3]);
    }
    Some(r)
}

/// A field read by the model is kept only when it is in the entry: every author's surname, the
/// year, the title (letters and digits compared).
fn checked_fix(r: &Reference, said: &Value, model: &str, now: i64) -> Option<ReferenceFix> {
    let text = fold(&r.text);
    let authors: Vec<String> = said["authors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(squash)
        .filter(|a| {
            let surname = fold(family(a));
            !surname.is_empty() && text.contains(&surname)
        })
        .collect();
    let year = said["year"]
        .as_str()
        .map(str::trim)
        .filter(|y| y.len() == 4 && y.chars().all(|c| c.is_ascii_digit()) && r.text.contains(*y))
        .map(str::to_string);
    let title = said["title"]
        .as_str()
        .map(squash)
        .filter(|t| t.chars().count() >= 10 && text.contains(&fold(t)));
    let useful = (r.authors.is_empty() && !authors.is_empty())
        || (r.year.is_none() && year.is_some())
        || (r.title.is_none() && title.is_some());
    useful.then(|| ReferenceFix {
        index: r.index,
        authors,
        year,
        title,
        model: model.to_string(),
        made_ms: now,
    })
}

impl Understanding {
    /// Ask the model to read the entries the rules could not; keep what is in the entry.
    async fn repair(
        &self,
        cx: &Cx,
        i: &ReviewLinks,
        refs: &[Reference],
        looked: &mut Looked,
        out: &mut LinksReviewed,
    ) -> Result<(), CommandError> {
        let word = |r: &Reference| looked.word(&["refs.parse"], &r.text);
        let broken: Vec<(&Reference, String)> = refs
            .iter()
            .filter(|r| r.authors.is_empty() || r.year.is_none())
            .map(|r| (r, word(r)))
            .filter(|(_, w)| !looked.knows(w))
            .collect();
        if broken.is_empty() {
            return Ok(());
        }
        let mut fixes: Vec<ReferenceFix> = self
            .link()
            .call(cx, "document.reference_fixes", json!({ "file": i.file }))
            .await
            .unwrap_or_default();
        for batch in broken.chunks(FEW) {
            let mut data = String::new();
            for (n, (r, _)) in batch.iter().enumerate() {
                let _ = writeln!(data, "#{n} {}", head(&squash(&r.text), 400));
            }
            let schema = json!({
                "type": "object",
                "properties": { "entries": { "type": "array", "items": {
                    "type": "object",
                    "properties": {
                        "item": { "type": "integer", "minimum": 0, "maximum": batch.len() - 1 },
                        "authors": { "type": "array", "items": { "type": "string", "maxLength": 80 }, "maxItems": 30 },
                        "year": { "type": ["string", "null"] },
                        "title": { "type": ["string", "null"] }
                    },
                    "required": ["item", "authors", "year", "title"],
                    "additionalProperties": false
                } } },
                "required": ["entries"],
                "additionalProperties": false
            });
            let (said, model) = self
                .ask_json(cx, "refs.parse", data, schema, i.background)
                .await?;
            out.model.clone_from(&model);
            let mut read = false;
            for e in said["entries"].as_array().into_iter().flatten() {
                let Some((r, word)) = item_of(e, "item", batch.len()).map(|n| &batch[n]) else {
                    continue;
                };
                looked.now.push(word.clone());
                if let Some(f) = checked_fix(r, e, &model, cx.clock.now_ms()) {
                    fixes.retain(|x| x.index != f.index);
                    fixes.push(f);
                    out.repaired += 1;
                    read = true;
                }
            }
            // Kept as they are read: a later batch may fail.
            if read {
                let _: Value = self
                    .link()
                    .call(
                        cx,
                        "document.set_reference_fixes",
                        json!({ "file": i.file, "fixes": fixes }),
                    )
                    .await?;
            }
            self.remember(cx, &i.file, looked).await;
        }
        Ok(())
    }

    /// Remember what was looked at so far. It is only to save questions: when it cannot be kept
    /// (outside a project), they are asked again another time.
    async fn remember(&self, cx: &Cx, file: &ep_types::BlobRef, looked: &mut Looked) {
        if looked.now.is_empty() {
            return;
        }
        let input = json!({ "file": file, "checked": looked.now });
        let kept: Result<(), _> = self
            .link()
            .call(cx, "document.add_links_checked", input)
            .await;
        if let Err(e) = kept {
            tracing::debug!(%e, "what was checked is not remembered");
        }
        looked.now.clear();
    }

    /// Ask about the items in `data`.
    async fn ask_json(
        &self,
        cx: &Cx,
        task: &str,
        data: String,
        schema: Value,
        background: bool,
    ) -> Result<(Value, String), CommandError> {
        let ask = Ask::prompt(
            task,
            PROMPTS.get(task)?,
            "Answer for the items in the data.",
        )
        .data(data)
        .schema(schema)
        .background(background);
        let Said { value, model } = self.model.json(cx, ask).await?;
        Ok((value, model))
    }

    /// Keep the corrections confirmed so far, so that a failure or a cancel later does not lose
    /// them (the Document engine adds them to those it has, by id).
    async fn confirmed(
        &self,
        cx: &Cx,
        file: &Value,
        overrides: &mut Vec<LinkOverride>,
    ) -> Result<(), CommandError> {
        if !overrides.is_empty() {
            let _: Value = self
                .link()
                .call(
                    cx,
                    "document.set_link_overrides",
                    json!({ "file": file, "overrides": overrides }),
                )
                .await?;
            overrides.clear();
        }
        Ok(())
    }

    /// Review the citation links of a paper with the language model.
    ///
    /// # Errors
    /// The errors of the Document engine and of `inference.complete`.
    #[allow(clippy::too_many_lines, clippy::many_single_char_names)] // read, check, confirm, find, keep
    pub async fn review_links(
        &self,
        cx: &Cx,
        i: ReviewLinks,
    ) -> Result<LinksReviewed, CommandError> {
        let t0 = Instant::now();
        // The next one waits, unless its paper is left before its turn.
        let _one = tokio::select! {
            one = self.reviewing.lock() => one,
            () = cx.cancel.cancelled() => return Err(CommandError::Cancelled),
        };
        let file = json!(i.file);
        let refs: Vec<Reference> = self
            .link()
            .call(cx, "document.references", json!({ "file": file }))
            .await?;
        let mut out = LinksReviewed {
            checked: 0,
            kept: 0,
            changed: 0,
            added: 0,
            unsure: 0,
            repaired: 0,
            model: String::new(),
            total_ms: 0,
        };
        if refs.is_empty() {
            out.total_ms = ms(t0);
            return Ok(out);
        }
        let info: DocInfo = self
            .link()
            .call(cx, "document.info", json!({ "file": file }))
            .await?;
        let pages: Vec<u32> = i
            .pages
            .clone()
            .unwrap_or_else(|| (1..=info.pages).collect());
        let mut looked = Looked {
            before: HashSet::new(),
            now: Vec::new(),
            model: self.model.who(cx, "links.check").await,
        };
        if !i.again {
            looked.before = self
                .link()
                .call(cx, "document.links_checked", json!({ "file": file }))
                .await
                .unwrap_or_default();
        }
        let entry_text = |e: u32| {
            refs.iter()
                .find(|r| r.index == e)
                .map_or(String::new(), |r| head(&squash(&r.text), ENTRY).to_string())
        };
        let mut found: Vec<PageCitations> = self
            .link()
            .call(cx, "document.paper_markers", json!({ "file": file }))
            .await?;
        let mut items: Vec<Item> = Vec::new();
        let mut texts: Vec<PageText> = Vec::new();
        let mut markers_of: Vec<(u32, Vec<CitationMarker>)> = Vec::new();
        for &page in &pages {
            let pt: PageText = self
                .link()
                .call(
                    cx,
                    "document.text",
                    json!({ "file": file, "page": page, "background": i.background }),
                )
                .await?;
            let markers = found
                .iter_mut()
                .find(|p| p.page == page)
                .map(|p| std::mem::take(&mut p.markers))
                .unwrap_or_default();
            for m in &markers {
                // Numbers point at their entry by the number itself; names are what can be wrong.
                if matches!(m.style, MarkerStyle::Bracket | MarkerStyle::Superscript)
                    && m.confidence >= 1.0
                {
                    continue;
                }
                if m.review.is_some() {
                    continue;
                }
                let Some(at) = marker_at(&pt, m) else {
                    continue;
                };
                let Some(sentence) = sentence_around(&pt.text, at) else {
                    continue;
                };
                let before = words_before(&pt.text, at);
                for &e in &m.entries {
                    let Some(r) = refs.iter().find(|r| r.index == e) else {
                        continue;
                    };
                    let name = surname(r);
                    let others: Vec<u32> = refs
                        .iter()
                        .filter(|o| o.index != e && !m.entries.contains(&o.index))
                        .filter(|o| {
                            let s = surname(o);
                            (!name.is_empty() && s == name)
                                || (o.year.is_some()
                                    && o.year == r.year
                                    && fold(&sentence).contains(&s)
                                    && s.len() > 2)
                        })
                        .map(|o| o.index)
                        .take(OTHERS)
                        .collect();
                    // Only what the rules doubt is asked: an entry that does not fit the name
                    // and year at the marker, or a link the rules chose among several. (Measured
                    // on the golden papers: asked about every link, a small model doubts right
                    // ones and mixes up items.)
                    let numbered = !m.text.chars().any(char::is_alphabetic)
                        && !m
                            .text
                            .split(|c: char| !c.is_ascii_digit())
                            .any(|w| w.len() == 4);
                    let sure = m.confidence >= 0.7 && (numbered || fits(r, &m.text, &before));
                    if sure {
                        continue;
                    }
                    let sentence = head(&sentence, SENTENCE).to_string();
                    let mut shown = format!(
                        "Sentence: {sentence}\nCitation: {}\nLinked entry: {}\n",
                        m.text,
                        entry_text(e)
                    );
                    for (k, o) in others.iter().enumerate() {
                        let _ = writeln!(shown, "Other entry {}: {}", k + 1, entry_text(*o));
                    }
                    let word = looked.word(&["links.check", "links.confirm"], &shown);
                    if looked.knows(&word) {
                        continue;
                    }
                    items.push(Item {
                        page,
                        marker: m.clone(),
                        entry: e,
                        others,
                        sentence,
                        before: before.clone(),
                        shown,
                        word,
                    });
                }
            }
            markers_of.push((page, markers));
            texts.push(pt);
        }

        let mut overrides: Vec<LinkOverride> = Vec::new();
        let place = |m: &CitationMarker, page: u32| {
            m.quads.first().map_or(
                PageRect {
                    page,
                    x0: 0.0,
                    y0: 0.0,
                    x1: 0.0,
                    y1: 0.0,
                },
                PageQuad::bounds,
            )
        };
        let correction = |it: &Item, kind, after: Option<LinkTo>, model: &str, why: String| {
            let rect = place(&it.marker, it.page);
            LinkOverride {
                id: format!(
                    "check-{}-{:.0}-{:.0}-{}",
                    it.page, rect.x0, rect.y0, it.entry
                ),
                kind,
                page: it.page,
                text: it.marker.text.clone(),
                rect,
                citation: true,
                before: Some(LinkTo::Entries {
                    entries: it.marker.entries.clone(),
                }),
                after,
                model: model.to_owned(),
                why,
                made_ms: cx.clock.now_ms(),
            }
        };
        // (a) Check, many at a time. Those called wrong wait for the second question, with the
        // better entry.
        let mut disputed: Vec<(&Item, u32, String)> = Vec::new();
        for q in questions(items.iter().map(|it| it.shown.len()), BATCH, SHOWN) {
            let batch = &items[q];
            let mut data = String::new();
            for (n, it) in batch.iter().enumerate() {
                let _ = writeln!(data, "#{n}\n{}", it.shown);
            }
            let schema = json!({
                "type": "object",
                "properties": { "answers": { "type": "array", "items": {
                    "type": "object",
                    "properties": {
                        "item": { "type": "integer", "minimum": 0, "maximum": batch.len() - 1 },
                        "verdict": { "enum": ["right", "wrong", "unsure"] },
                        "better": { "type": ["integer", "null"] },
                        "why": { "type": "string", "maxLength": 120 }
                    },
                    "required": ["item", "verdict", "better", "why"],
                    "additionalProperties": false
                } } },
                "required": ["answers"],
                "additionalProperties": false
            });
            let (said, model) = self
                .ask_json(cx, "links.check", data, schema, i.background)
                .await?;
            out.model.clone_from(&model);
            let mut answered = HashSet::new();
            let mut open = HashSet::new();
            for a in said["answers"].as_array().into_iter().flatten() {
                let Some(n) = item_of(a, "item", batch.len()).filter(|n| answered.insert(*n))
                else {
                    continue;
                };
                let it = &batch[n];
                out.checked += 1;
                let why = head(a["why"].as_str().unwrap_or(""), 120).to_string();
                match a["verdict"].as_str() {
                    Some("right") => out.kept += 1,
                    Some("wrong") => {
                        let better = a["better"]
                            .as_u64()
                            .and_then(|b| usize::try_from(b).ok())
                            .and_then(|b| it.others.get(b.checked_sub(1)?))
                            .copied();
                        if let Some(better) = better {
                            open.insert(n);
                            disputed.push((it, better, why));
                        } else {
                            out.unsure += 1;
                            overrides.push(correction(it, OverrideKind::Unsure, None, &model, why));
                        }
                    }
                    _ => {
                        out.unsure += 1;
                        overrides.push(correction(it, OverrideKind::Unsure, None, &model, why));
                    }
                }
            }
            self.confirmed(cx, &file, &mut overrides).await?;
            // One left out of the answer was not looked at: it is asked about another time.
            let decided = batch
                .iter()
                .enumerate()
                .filter(|(n, _)| answered.contains(n) && !open.contains(n));
            looked.now.extend(decided.map(|(_, it)| it.word.clone()));
            self.remember(cx, &i.file, &mut looked).await;
        }
        // Asked once more with only the two entries, the alternative second.
        for batch in disputed.chunks(FEW) {
            let mut data = String::new();
            for (n, (it, better, _)) in batch.iter().enumerate() {
                let _ = writeln!(
                    data,
                    "#{n}\nSentence: {}\nCitation: {}\n1) {}\n2) {}\n",
                    it.sentence,
                    it.marker.text,
                    entry_text(it.entry),
                    entry_text(*better)
                );
            }
            let schema = json!({
                "type": "object",
                "properties": { "answers": { "type": "array", "items": {
                    "type": "object",
                    "properties": {
                        "item": { "type": "integer", "minimum": 0, "maximum": batch.len() - 1 },
                        "choice": { "enum": [1, 2] },
                        "why": { "type": "string", "maxLength": 120 }
                    },
                    "required": ["item", "choice", "why"],
                    "additionalProperties": false
                } } },
                "required": ["answers"],
                "additionalProperties": false
            });
            let (said, model) = self
                .ask_json(cx, "links.confirm", data, schema, i.background)
                .await?;
            let answers = said["answers"].as_array().cloned().unwrap_or_default();
            for (n, (it, better, why)) in batch.iter().enumerate() {
                let again = answers
                    .iter()
                    .find(|a| item_of(a, "item", batch.len()) == Some(n));
                // The rules' entry stays when it fits the words around the marker, unless the
                // rules were unsure (several entries of one name and year).
                let fit = |e: u32| {
                    refs.iter()
                        .find(|r| r.index == e)
                        .is_some_and(|r| fits(r, &it.marker.text, &it.before))
                };
                let fits = fit(*better) && (!fit(it.entry) || it.marker.confidence < 0.7);
                let (kind, after) = if again.is_some_and(|a| a["choice"] == 2) && fits {
                    out.changed += 1;
                    let mut entries: Vec<u32> = it
                        .marker
                        .entries
                        .iter()
                        .map(|&x| if x == it.entry { *better } else { x })
                        .collect();
                    entries.dedup();
                    (OverrideKind::Changed, Some(LinkTo::Entries { entries }))
                } else {
                    out.unsure += 1;
                    (OverrideKind::Unsure, None)
                };
                overrides.push(correction(it, kind, after, &model, why.clone()));
                looked.now.push(it.word.clone());
            }
            self.confirmed(cx, &file, &mut overrides).await?;
            self.remember(cx, &i.file, &mut looked).await;
        }

        // (b) Citations the rules missed: a surname and a year in a sentence with no marker.
        // Not in a paper that cites by number: there a name and a year are not a citation.
        let all_markers = markers_of.iter().flat_map(|(_, m)| m);
        let by_number = all_markers
            .clone()
            .filter(|m| matches!(m.style, MarkerStyle::Bracket | MarkerStyle::Superscript))
            .count();
        if by_number * 2 > all_markers.count() {
            texts.clear();
        }
        let mut list = String::new();
        for (n, r) in refs.iter().enumerate() {
            let author = r.authors.first().map_or("?", String::as_str);
            let _ = writeln!(list, "{n}) {author} ({})", r.year.as_deref().unwrap_or("?"));
        }
        let found_on = |page: u32| {
            markers_of
                .iter()
                .find(|(p, _)| *p == page)
                .map_or(&[][..], |(_, m)| m.as_slice())
        };
        let mut missed: Vec<Missed> = Vec::new();
        for (text, pt) in texts.iter().enumerate() {
            let markers = found_on(pt.page);
            let candidates = sentences(&pt.text)
                .into_iter()
                .filter(|at| {
                    let (a, b) = (at.start, at.end);
                    let s = &pt.text[a..b];
                    let year = s
                        .split(|c: char| !c.is_ascii_digit())
                        .any(|w| w.len() == 4 && (w.starts_with("19") || w.starts_with("20")));
                    let named = s.contains("et al")
                        || refs.iter().any(|r| {
                            let n = surname(r);
                            n.len() > 3 && fold(s).contains(&n)
                        });
                    year && named
                        && !markers.iter().any(|m| s.contains(m.text.trim()))
                        && !in_reference_list(pt, a, b, &refs)
                })
                .take(OF_A_PAGE);
            for at in candidates {
                let shown = head(&squash(&pt.text[at.clone()]), SENTENCE).to_string();
                // Of the list only the entries it can cite: the others may change.
                let folded = fold(&pt.text[at.clone()]);
                let named: Vec<(String, Option<&str>)> = refs
                    .iter()
                    .map(|r| (surname(r), r.year.as_deref()))
                    .filter(|(name, _)| !name.is_empty() && folded.contains(name))
                    .collect();
                let word = looked.word(&["links.find"], &format!("{shown} {named:?}"));
                if !looked.knows(&word) {
                    missed.push(Missed {
                        text,
                        at,
                        shown,
                        word,
                    });
                }
            }
        }
        let room = SHOWN.saturating_sub(list.len());
        for q in questions(missed.iter().map(|m| m.shown.len()), BATCH, room) {
            let batch = &missed[q];
            let mut data = String::from("Sentences:\n");
            for (n, m) in batch.iter().enumerate() {
                let _ = writeln!(data, "#{n} {}", m.shown);
            }
            data.push_str("\nReference list:\n");
            data.push_str(&list);
            let schema = json!({
                "type": "object",
                "properties": { "found": { "type": "array", "maxItems": 2 * batch.len(), "items": {
                    "type": "object",
                    "properties": {
                        "sentence": { "type": "integer", "minimum": 0, "maximum": batch.len() - 1 },
                        "entry": { "type": "integer", "minimum": 0, "maximum": refs.len() - 1 }
                    },
                    "required": ["sentence", "entry"],
                    "additionalProperties": false
                } } },
                "required": ["found"],
                "additionalProperties": false
            });
            let (said, model) = self
                .ask_json(cx, "links.find", data, schema, i.background)
                .await?;
            out.model.clone_from(&model);
            for f in said["found"].as_array().into_iter().flatten() {
                let (Some(s), Some(e)) = (
                    item_of(f, "sentence", batch.len()),
                    item_of(f, "entry", refs.len()),
                ) else {
                    continue;
                };
                let (m, r) = (&batch[s], &refs[e]);
                let pt = &texts[m.text];
                let markers = found_on(pt.page);
                let a = m.at.start;
                let sentence = &pt.text[m.at.clone()];
                // Kept only when the sentence has the entry's surname and year.
                let name = surname(r);
                let Some(year) = r.year.as_deref() else {
                    continue;
                };
                let Some(at) = name_at(sentence, &name) else {
                    continue;
                };
                let Some(y) = sentence[at..].find(year) else {
                    continue;
                };
                let (from, to) = (a + at, a + at + y + year.len());
                let (ca, cb) = (
                    pt.text[..from].chars().count(),
                    pt.text[..to].chars().count(),
                );
                let Some(rect) = rect_of(pt, ca, cb) else {
                    continue;
                };
                // Not a reference entry itself.
                let words = fold(&pt.text[from..to]);
                if refs.iter().any(|e| fold(&e.text).contains(&words)) {
                    continue;
                }
                // Not already a marker there.
                if markers.iter().any(|m| {
                    m.entries.contains(&r.index)
                        && m.quads.iter().any(|q| {
                            let k = q.bounds();
                            k.x0 < rect.x1 && rect.x0 < k.x1 && k.y0 < rect.y1 && rect.y0 < k.y1
                        })
                }) {
                    continue;
                }
                out.added += 1;
                overrides.push(LinkOverride {
                    id: format!("find-{}-{:.0}-{:.0}-{}", pt.page, rect.x0, rect.y0, r.index),
                    kind: OverrideKind::Added,
                    page: pt.page,
                    text: squash(&pt.text[from..to]),
                    rect,
                    citation: true,
                    before: None,
                    after: Some(LinkTo::Entries {
                        entries: vec![r.index],
                    }),
                    model: model.clone(),
                    why: "the sentence names this entry's author and year".into(),
                    made_ms: cx.clock.now_ms(),
                });
            }
            self.confirmed(cx, &file, &mut overrides).await?;
            looked.now.extend(batch.iter().map(|m| m.word.clone()));
            self.remember(cx, &i.file, &mut looked).await;
        }

        // (c) Entries whose authors or year the rules could not read.
        self.repair(cx, &i, &refs, &mut looked, &mut out).await?;

        out.total_ms = ms(t0);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_is_full_by_count_or_by_length() {
        let cut = |lengths: &[usize]| questions(lengths.iter().copied(), 3, 100);
        assert_eq!(cut(&[]).len(), 0);
        assert_eq!(cut(&[10, 10, 10, 10]), [0..3, 3..4]);
        assert_eq!(cut(&[60, 50, 40, 300, 1]), [0..1, 1..3, 3..4, 4..5]);
    }

    #[test]
    fn sentences_and_their_context() {
        let t = "First one here. As shown by Smith et al. (2020), wood stores carbon. Next.";
        let s = sentences(t);
        assert_eq!(s.len(), 3);
        assert_eq!(
            &t[s[1].clone()],
            "As shown by Smith et al. (2020), wood stores carbon."
        );
        let around = sentence_around(t, t.find("Smith et al.").unwrap()).unwrap();
        assert!(around.contains("wood stores carbon"), "{around}");
    }

    fn entry(index: u32, author: &str, year: &str) -> Reference {
        serde_json::from_value(
            serde_json::json!({ "index": index, "text": format!("{author} {year}. A title."),
            "authors": [author], "year": year, "page": 9,
            "rect": { "page": 9, "x0": 0.0, "y0": 0.0, "x1": 1.0, "y1": 1.0 } }),
        )
        .unwrap()
    }

    #[test]
    fn a_change_must_fit_the_words_at_the_marker_itself() {
        // The second "2019" of a group: its name is Bastin, not the Baker before it.
        let t = "As found (Baker et al., 2019; Bastin et al., 2019) before.";
        let at = t.rfind("2019").unwrap();
        let before = words_before(t, at);
        let (baker, bastin) = (
            entry(0, "Baker, J.", "2019"),
            entry(1, "Bastin, J.-F.", "2019"),
        );
        assert!(fits(&bastin, "2019", &before));
        assert!(
            fits(&baker, "2019", &before),
            "Baker is also in the words before"
        );
        assert!(
            !fits(&baker, "(Baker, 2018)", ""),
            "the year must be the marker's"
        );
        assert!(
            !fits(&bastin, "(Baker, 2019)", ""),
            "the name must be the marker's"
        );
    }

    #[test]
    fn a_surname_is_no_initial_and_accents_do_not_matter() {
        for (author, wanted) in [
            ("J. Smith", "smith"),
            ("J.-F. Bastin", "bastin"),
            ("Smith, J.", "smith"),
            ("Müller, K.", "muller"),
            ("He, K.", "he"),
        ] {
            assert_eq!(surname(&entry(0, author, "2020")), wanted, "{author}");
        }
    }
}
