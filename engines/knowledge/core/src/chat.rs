//! Chat answers by code: what to look for exactly, the numbered evidence a model sees, the cites
//! an answer makes and the numbers it takes from them (KNO.5).

use std::collections::BTreeSet;

pub use ep_text::cites::{cites, without_cites};
use ep_text::markdown::{line_mark, prose};

use crate::check::wrong_numbers;
use crate::split::sentences;
use crate::tables::Fault;

/// Most characters of evidence shown to a small model.
pub const EVIDENCE_CHARS: usize = 6000;
/// The same for one that reads [`READS_MUCH`] tokens or more.
pub const EVIDENCE_MOST: usize = 24_000;
/// Tokens a model reads at once from which it has room for more than the best passages.
const READS_MUCH: usize = 16_000;

/// Words and symbols of a question to look for exactly: what is in quotes, symbols (`C_p`, `α`,
/// `x^2`), abbreviations (`NPV`, `LBM`), and words mixing letters and digits (`CO2`, `k-epsilon`).
#[must_use]
pub fn exact_terms(question: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut push = |t: &str| {
        let t =
            t.trim_matches(|c: char| matches!(c, '?' | '.' | ',' | ';' | ':' | '!' | '(' | ')'));
        if !t.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(t)) {
            out.push(t.to_string());
        }
    };
    for q in ep_text::words::quoted(question) {
        if q.split_whitespace().count() <= 6 {
            push(&q);
        }
    }
    for w in question.split_whitespace() {
        let w = w.trim_matches(|c: char| {
            matches!(
                c,
                '?' | '.' | ',' | ';' | ':' | '!' | '(' | ')' | '"' | '“' | '”'
            )
        });
        let letters = w.chars().filter(|c| c.is_alphabetic()).count();
        let upper = w.chars().filter(|c| c.is_uppercase()).count();
        let symbol = w.contains('_')
            || w.contains('^')
            || w.contains('\\')
            || w.chars().any(|c| ('\u{391}'..='\u{3c9}').contains(&c));
        let mixed = letters > 0 && w.chars().any(|c| c.is_ascii_digit());
        let abbreviation = letters >= 2 && upper >= 2 && w.chars().count() <= 10;
        if symbol || mixed || abbreviation {
            push(w);
        }
    }
    out
}

/// One piece of evidence shown to the model.
#[derive(Debug, Clone, PartialEq)]
pub struct Evidence {
    /// 1-based number the model cites.
    pub n: u32,
    /// Paper title (for the model) — short.
    pub paper_title: String,
    /// 1-based page.
    pub page: u32,
    /// The words.
    pub text: String,
    /// The caption and header of the table they are a later part of.
    pub lead: Option<String>,
    /// A summary made from the paper, not words of it: it stands behind the passages.
    pub summary: bool,
}

impl Evidence {
    /// What the model reads of it.
    #[must_use]
    pub fn read(&self) -> String {
        match &self.lead {
            Some(l) => format!("{l} {}", self.text),
            None => self.text.clone(),
        }
    }
}

/// Characters of evidence for a model that reads this many tokens at once (0: not known). A small
/// one gets [`EVIDENCE_CHARS`] at most, and never more characters than its tokens; one with much
/// room gets up to [`EVIDENCE_MOST`], and has the rest for the question and the answer.
#[must_use]
pub fn room(context_tokens: u32) -> usize {
    let tokens = usize::try_from(context_tokens).unwrap_or(usize::MAX);
    match tokens {
        0 => EVIDENCE_CHARS,
        t if t < READS_MUCH => t.min(EVIDENCE_CHARS),
        t => (t / 4 * 3).min(EVIDENCE_MOST),
    }
}

/// The evidence as the model reads it, within `room` characters: `[n] (title, p. 4) text`, and
/// the numbers that fitted. Only those may be cited: what was left out, the model never saw.
///
/// Passages come before summaries, which have at most a third of the room, and more only where
/// the passages leave it free. When not all passages fit, those from number `named` on (tables the
/// question names) come first, in up to half of the room; then the first pieces (what the tools
/// gave, the best for the question), in up to two thirds of it; then those from `wanted` on (what
/// the model asked for), and last the rest.
#[must_use]
pub fn evidence_block(
    ev: &[Evidence],
    several_papers: bool,
    wanted: u32,
    named: u32,
    room: usize,
) -> (String, Vec<u32>) {
    let line = |e: &Evidence| {
        if several_papers {
            format!(
                "[{}] ({}, p. {}) {}\n",
                e.n,
                e.paper_title,
                e.page,
                e.read()
            )
        } else {
            format!("[{}] (p. {}) {}\n", e.n, e.page, e.read())
        }
    };
    let lines: Vec<(u32, String, bool)> = ev.iter().map(|e| (e.n, line(e), e.summary)).collect();
    let mut used = 0;
    let mut shown: Vec<u32> = vec![];
    // At most `share` for these, and all of them within `most`.
    let mut take = |which: &dyn Fn(u32, bool) -> bool, share: usize, most: usize| {
        let room = most.min(used + share);
        for (n, l, summary) in &lines {
            if which(*n, *summary) && !shown.contains(n) && used + l.len() <= room {
                used += l.len();
                shown.push(*n);
            }
        }
    };
    let length = |which: &dyn Fn(u32, bool) -> bool| -> usize {
        let of = lines.iter().filter(|(n, _, summary)| which(*n, *summary));
        of.map(|(_, l, _)| l.len()).sum()
    };
    // Room is kept only for the summaries there are.
    let passages = room - length(&|_, summary| summary).min(room / 3);
    take(&|n, summary| !summary && n >= named, passages / 2, passages);
    // The same for what was asked for: with nothing asked, the first have it all.
    let asked = length(&|n, summary| !summary && (wanted..named).contains(&n));
    take(
        &|n, summary| !summary && n < wanted,
        passages - asked.min(passages / 3),
        passages,
    );
    take(&|n, summary| !summary && n >= wanted, passages, passages);
    take(&|_, summary| !summary, passages, passages);
    take(&|_, summary| summary, room / 3, room);
    take(&|_, _| true, room, room);
    let kept = lines.iter().filter(|(n, _, _)| shown.contains(n));
    let text = kept.map(|(_, l, _)| l.as_str()).collect();
    shown.sort_unstable();
    (text, shown)
}

/// The answer checked against what it cites: a sentence holding a number that none of its cites
/// (or, without cites of its own, none of the answer's cites) holds is taken out. Returns the kept
/// answer and the cites whose numbers were wrongly taken.
#[must_use]
pub fn check_numbers(
    answer: &str,
    text_of: &dyn Fn(u32) -> Option<String>,
) -> (String, BTreeSet<u32>) {
    let all = cites(answer);
    let mut kept = vec![];
    let mut wrong = BTreeSet::new();
    for s in sentences(answer) {
        let own = cites(&s);
        let from = if own.is_empty() { all.clone() } else { own };
        let source: String = from
            .iter()
            .filter_map(|n| text_of(*n))
            .collect::<Vec<_>>()
            .join(" ");
        if wrong_numbers(&without_cites(&s), &source).is_empty() {
            kept.push(s);
        } else {
            wrong.extend(from);
        }
    }
    (kept.join(" "), wrong)
}

/// An answer in Markdown checked against what it cites (KNO.5, CONTRACT *Chatting* 6).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Checked {
    /// The answer kept, its lines, list marks and code as written.
    pub answer: String,
    /// Cites whose numbers were wrongly taken.
    pub wrong: BTreeSet<u32>,
    /// Paragraphs and list items citing nothing.
    pub uncited: u32,
}

/// The answer checked line by line: fenced code, display formulas, headings and rules are kept
/// as written; in other lines a sentence holding a number that none of its cites (or, without
/// cites of its own, none of the answer's) holds is taken out; a paragraph or list item that
/// cites nothing is counted (a line ending in `:` and table rows need no cite of their own).
/// What the tables contradict (`refuted`, [`crate::tables::faults`]) is taken out too.
#[must_use]
pub fn check_answer(
    answer: &str,
    text_of: &dyn Fn(u32) -> Option<String>,
    refuted: &[Fault],
) -> Checked {
    let is_refuted =
        |line: usize, s: &str| refuted.iter().any(|f| f.line == line && f.sentence == s);
    let all = cites(answer);
    let source_of = |from: &[u32]| -> String {
        from.iter()
            .filter_map(|n| text_of(*n))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let have = crate::check::numbers(&source_of(&all));
    let given: Vec<f64> = crate::check::numbers(&prose(&without_cites(answer)))
        .iter()
        .filter(|n| have.contains(*n))
        .filter_map(|n| n.parse().ok())
        .collect();
    let mut out: Vec<String> = vec![];
    let mut wrong = BTreeSet::new();
    let mut uncited = 0;
    let mut fence: Option<&str> = None;
    let mut math = false;
    for (at, line) in answer.trim().lines().enumerate() {
        let t = line.trim_start();
        if let Some(f) = fence {
            if t.starts_with(f) {
                fence = None;
            }
            out.push(line.to_string());
            continue;
        }
        if let Some(f) = ["```", "~~~"].into_iter().find(|f| t.starts_with(f)) {
            fence = Some(f);
            out.push(line.to_string());
            continue;
        }
        if math {
            math = !t.trim_end().ends_with("$$");
            out.push(line.to_string());
            continue;
        }
        if let Some(rest) = t.strip_prefix("$$") {
            math = !rest.contains("$$");
            out.push(line.to_string());
            continue;
        }
        let rule = t.len() >= 3 && t.chars().all(|c| matches!(c, '-' | '*' | '_' | ' '));
        if t.is_empty() || t.starts_with('#') || rule {
            out.push(line.to_string());
            continue;
        }
        if t.starts_with('|') {
            // A table row: its numbers must stand in the answer's sources.
            let row = without_cites(t);
            if t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
                || (!is_refuted(at, line)
                    && wrong_numbers(&prose(&row), &source_of(&all)).is_empty())
            {
                out.push(line.to_string());
            } else {
                wrong.extend(all.iter().copied());
            }
            continue;
        }
        let (mark, body) = line_mark(line);
        let mut kept = vec![];
        for s in sentences(body) {
            let own = cites(&s);
            let from = if own.is_empty() { all.clone() } else { own };
            let said = prose(&without_cites(&s));
            if !is_refuted(at, &s)
                && wrong_numbers(&said, &source_of(&from))
                    .iter()
                    .all(|n| !have.contains(n) && worked_out(n, &said, &given))
            {
                kept.push(s);
            } else {
                wrong.extend(from);
            }
        }
        let text = kept.join(" ");
        // Nothing left, or only the cites of what was taken out.
        if without_cites(&text).trim().is_empty() {
            continue;
        }
        let lead_in = text.trim_end().trim_end_matches(['*', '_']).ends_with(':');
        if cites(&text).is_empty() && !lead_in {
            uncited += 1;
        }
        out.push(format!("{mark}{text}"));
    }
    Checked {
        answer: out.join("\n").trim().to_string(),
        wrong,
        uncited,
    }
}

/// Whether half or more of what a question names stands nowhere in the papers: "How many patients took
/// part in the clinical trial?" asked of a paper on flow. It may still be answered there in other
/// words or another language, so this alone refuses nothing.
#[must_use]
pub fn unnamed(question: &str, papers: &str) -> bool {
    let asked: BTreeSet<String> = crate::content(question).collect();
    let have: std::collections::HashSet<String> = crate::content(papers).collect();
    let missing = asked.iter().filter(|w| !have.contains(*w)).count();
    missing >= 2 && missing * 2 >= asked.len()
}

/// The names a question asks about that the papers never use, written out or as their initials:
/// "Vision Transformer" of a paper with other models. A name is two or more capitalised words
/// together; the first word of the question is not one.
#[must_use]
pub fn absent_names(question: &str, papers: &str) -> Vec<String> {
    let words = |t: &str| -> Vec<String> {
        t.replace('\u{ad}', "")
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect()
    };
    let (mut names, mut now): (Vec<Vec<&str>>, Vec<&str>) = (vec![], vec![]);
    for w in question.split_whitespace().skip(1) {
        let name = w.trim_matches(|c: char| !c.is_alphanumeric());
        let capital = name.starts_with(char::is_uppercase);
        if capital {
            now.push(name);
        }
        // A small letter, or a mark after the word, ends the name.
        if !capital || !w.ends_with(name) {
            names.push(std::mem::take(&mut now));
        }
    }
    names.push(now);
    names.retain(|n| n.len() > 1);
    if names.is_empty() {
        return vec![];
    }
    let have = words(papers);
    let text = format!(" {} ", have.join(" ").to_lowercase());
    names
        .into_iter()
        .filter(|n| {
            let initials: String = n.iter().filter_map(|w| w.chars().next()).collect();
            let written = words(&n.join(" ")).join(" ").to_lowercase();
            !text.contains(&format!(" {written}")) && !have.contains(&initials)
        })
        .map(|n| n.join(" "))
        .collect()
}

/// Whether an answer says of something that the papers do not give it: "The error of a Vision
/// Transformer is not stated. The FNO reaches 0.0128." It may be what was asked, or a detail. What
/// a thing of the paper leaves out ("the model does not include policies") is an answer.
#[must_use]
pub fn says_lacking(answer: &str) -> bool {
    let low = without_cites(answer).to_lowercase();
    let near = |after: &str, of: &[&str]| {
        let mut next = after.split_whitespace().take(4);
        next.any(|w| of.iter().any(|g| w.starts_with(g)))
    };
    // "is not stated"; "the paper does not include".
    let passive = [
        "specified",
        "stated",
        "reported",
        "mentioned",
        "provided",
        "given",
        "listed",
    ];
    let active = [
        "specif", "state", "report", "mention", "provide", "give", "say", "list", "include",
        "contain",
    ];
    let sources = [
        "paper", "source", "data", "text", "passage", "document", "table", "evidence", "excerpt",
    ];
    sentences(&low).iter().any(|s| {
        [" not ", "n't ", " no "].iter().any(|n| {
            s.split_once(n).is_some_and(|(before, after)| {
                let by_source = before.split(|c: char| !c.is_alphanumeric()).any(|w| {
                    sources
                        .iter()
                        .any(|x| w.strip_suffix('s').unwrap_or(w) == *x)
                });
                near(after, &passive) || (by_source && near(after, &active))
            })
        })
    })
}

/// An answer with what the papers say, without a closing "The paper does not say." the model
/// added by habit (a small model often ends so even after answering). Kept where the sentence
/// before it concludes the same.
#[must_use]
pub fn without_closing_refusal(answer: &str) -> String {
    let t = answer.trim_end();
    for end in ["The paper does not say.", "The papers do not say."] {
        if let Some(head) = t.strip_suffix(end) {
            // As a list item of its own too.
            let head = head.trim_end();
            let head = head
                .strip_suffix("\n-")
                .or_else(|| head.strip_suffix("\n*"))
                .unwrap_or(head)
                .trim_end();
            if !head.is_empty()
                && !refuses(head)
                && (head.ends_with('\n')
                    || head.ends_with(']')
                    || head.ends_with('.')
                    || head.ends_with(')'))
            {
                return head.to_string();
            }
        }
    }
    answer.to_string()
}

/// Words that say whether the papers tell something.
const TOLD: [&str; 5] = ["given", "provided", "specified", "mentioned", "reported"];

/// Whether the last sentence concludes that the answer is not in the papers, and says nothing else.
fn concludes_not(low: &str) -> bool {
    let last = low.trim().lines().last().unwrap_or_default();
    sentences(last).last().is_some_and(|s| {
        let s = s.trim_start_matches(['-', '*', ' ']);
        let starts = ["therefore", "thus", "so ", "hence"];
        let said_not = s
            .match_indices(" not ")
            .any(|(at, not)| !answers_first(&s[..at]) && is_left_out(&s[at + not.len()..]));
        // One that gives a value answers something.
        starts.iter().any(|w| s.starts_with(w))
            && said_not
            && !s.contains(|c: char| c.is_ascii_digit())
    })
}

/// Whether what stands before "not" holds a statement of its own: "FNO has the lowest error, but
/// the time is" does; "the optimizer is discussed but" and "while the paper describes it, the
/// rate is" do not.
fn answers_first(before: &str) -> bool {
    const VERBS: [&str; 6] = ["is", "are", "was", "were", "has", "have"];
    let joined = [
        ";",
        " but ",
        ", while ",
        ", whereas ",
        ", although ",
        ", though ",
        " and the ",
        " and its ",
        " and their ",
    ];
    joined.iter().any(|j| {
        before.match_indices(j).any(|(at, _)| {
            let head: Vec<&str> = before[..at].split_whitespace().collect();
            let rest: Vec<&str> = before[at + j.len()..].split_whitespace().collect();
            // "It is not given" still speaks of the same thing.
            let new = rest
                .first()
                .is_some_and(|w| !["it", "this", "that", "they"].contains(w));
            // "The size and the rate are" is one statement about two things.
            let one = j.starts_with(" and")
                && !rest.last().is_some_and(|w| ["is", "was"].contains(w))
                && !head.iter().any(|w| VERBS.contains(w));
            head.len() >= 3 && new && !one
        })
    })
}

/// Whether what stands after "not" says that the papers leave it out: "provided in the data",
/// "explicitly given", "mentioned at all". "Given any labelled data", "provided by hand" and
/// "specified in advance but learned" tell of the thing itself.
fn is_left_out(after_not: &str) -> bool {
    let words: Vec<&str> = after_not
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphabetic()))
        .filter(|w| !w.is_empty())
        .collect();
    let Some(at) = words.iter().take(2).position(|w| TOLD.contains(w)) else {
        return false;
    };
    let rest = &words[at + 1..];
    if rest.contains(&"but") {
        return false;
    }
    let sources = [
        "paper", "papers", "data", "text", "table", "tables", "figure", "figures", "passages",
        "section", "sections", "detail",
    ];
    let next = rest.get(1).copied().unwrap_or_default();
    match rest.first().copied() {
        None => true,
        Some("or" | "and") => TOLD.contains(&next),
        Some("at") => next == "all",
        Some("by") => rest
            .iter()
            .any(|w| ["author", "authors", "study"].contains(w) || sources.contains(w)),
        // "Not provided for training" is what it is for, not where it is missing.
        Some("for") => !next.ends_with("ing"),
        Some("in" | "on" | "within" | "from" | "inside" | "throughout") => {
            [
                "the", "this", "these", "that", "any", "either", "our", "its",
            ]
            .contains(&next)
                || sources.contains(&next)
        }
        Some(w) => [
            "here",
            "anywhere",
            "explicitly",
            "directly",
            "because",
            "since",
            "as",
            "so",
        ]
        .contains(&w),
    }
}

/// Words of a sentence that compares two values.
const COMPARES: [&str; 13] = [
    "times", "ratio", "differ", "lower", "higher", "larger", "smaller", "greater", "longer",
    "shorter", "less", "more", "factor",
];

/// Whether a number of a sentence that compares is the ratio or the difference of two numbers the
/// answer takes from its sources, as exactly as it is written.
fn worked_out(n: &str, sentence: &str, given: &[f64]) -> bool {
    let low = sentence.to_lowercase();
    let decimals = n.split_once('.').map_or(0, |(_, d)| d.len());
    // "3" is the difference of too many numbers.
    if (decimals == 0 && n.len() < 3) || !COMPARES.iter().any(|w| low.contains(w)) {
        return false;
    }
    let Ok(v) = n.parse::<f64>() else {
        return false;
    };
    let near = 0.501 * 10f64.powi(-i32::try_from(decimals).unwrap_or(0));
    given.iter().any(|x| {
        given.iter().any(|y| {
            (x - y).abs() > f64::EPSILON * x.abs()
                && ((x - y - v).abs() <= near || (*y != 0.0 && (x / y - v).abs() <= near))
        })
    })
}

/// Words for what an answer stands on.
const GIVEN: [&str; 10] = [
    "passage", "text", "summary", "summarie", "evidence", "excerpt", "source", "document",
    "context", "data",
];
/// The same for the work itself: "the paper does not include taxes" may tell of its model.
const WORK: [&str; 3] = ["paper", "article", "study"];

/// Whether a sentence only says that what was given to read does not tell: "The provided passages do not
/// state how many runs were made", "There is no information on this in the text", "The learning rate is not
/// specified in the passages".
fn only_lacks(sentence: &str) -> bool {
    let s = sentence.trim_start_matches(['-', '*', '•', ' ']);
    // "Based on the provided passages, the paper does not state …"
    let s = match s.split_once(", ") {
        Some((first, rest))
            if [
                "based on",
                "according to",
                "from the",
                "in the",
                "unfortunately",
                "however",
            ]
            .iter()
            .any(|w| first.starts_with(w)) =>
        {
            rest
        }
        _ => s,
    };
    // With a "but" it says something too.
    let adds = [
        " but ",
        "; ",
        " however",
        " although ",
        " though ",
        " only ",
        " while ",
        " whereas ",
        " except ",
        " instead",
    ];
    if adds.iter().any(|w| s.contains(w)) {
        return false;
    }
    let s = s.replace("n't ", " not ").replace("n’t ", " not ");
    let words: Vec<&str> = s
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| !w.is_empty())
        .collect();
    if no_information(&s) || s.starts_with("there is no mention of") {
        return true;
    }
    // "The learning rate is not specified in the provided passages."
    let lacking = [" is not ", " are not ", " was not ", " were not "];
    if lacking.iter().any(|not| {
        s.split_once(not).is_some_and(|(before, after)| {
            let named = after.split(|c: char| !c.is_alphanumeric());
            !answers_first(before)
                && is_left_out(after)
                && named.into_iter().any(|w| is(w, &GIVEN) || is(w, &WORK))
        })
    }) {
        return true;
    }
    does_not_state(&words)
}

/// Whether a word is one of these, or its plural.
fn is(w: &str, of: &[&str]) -> bool {
    of.contains(&w.strip_suffix('s').unwrap_or(w)) || of.contains(&w)
}

/// "No information" as the papers' silence: "there is no information on this", "the text gives no
/// information about it". "No information loss" and "the model has no information about the test
/// set" tell of the work.
fn no_information(s: &str) -> bool {
    s.match_indices("no information").any(|(at, w)| {
        let before = s[..at].rsplit(['.', '\n']).next().unwrap_or_default();
        let before = before.trim_matches(|c: char| c.is_whitespace() || "-*•".contains(c));
        let mut named = before.split(|c: char| !c.is_alphanumeric());
        let papers = before.is_empty()
            || ["there is", "there's", "there was"]
                .iter()
                .any(|w| before.ends_with(w))
            || named.any(|w| is(w, &GIVEN) || is(w, &WORK));
        let after = s[at + w.len()..].split('.').next().unwrap_or_default();
        let mut words = after
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty());
        papers
            && match words.next() {
                None => true,
                Some("in" | "within") => words.any(|w| is(w, &GIVEN) || is(w, &WORK)),
                Some("is" | "was") => words
                    .next()
                    .is_some_and(|w| TOLD.contains(&w) || w == "available"),
                Some(w) => {
                    let on = ["about", "on", "regarding", "concerning", "as", "available"];
                    on.contains(&w) || TOLD.contains(&w)
                }
            }
    })
}

/// "The provided passages do not (explicitly) state …": what was given to read is the subject, and
/// it does not tell. "The data do not contain missing values" and "the text does not identify
/// speakers" tell of the work's own data and text.
fn does_not_state(words: &[&str]) -> bool {
    let Some(not) = words.iter().position(|w| *w == "not") else {
        return false;
    };
    if !(2..=7).contains(&not) || !["do", "does", "did"].contains(&words[not - 1]) {
        return false;
    }
    let subject = &words[..not - 1];
    let around = [
        "the",
        "these",
        "this",
        "any",
        "of",
        "provided",
        "given",
        "numbered",
        "available",
        "supplied",
        "cited",
        "above",
        "in",
        "and",
        "from",
    ];
    let source = |w: &&str| is(w, &GIVEN) || is(w, &WORK);
    if !subject.iter().any(source) || !subject.iter().all(|w| source(w) || around.contains(w)) {
        return false;
    }
    // Only what was shown to the model has these names; "data" and "text" may be the work's own.
    let shown = subject
        .iter()
        .any(|w| is(w, &["passage", "excerpt", "evidence"]))
        || (subject.iter().any(|w| ["provided", "supplied"].contains(w))
            && !subject.contains(&"data"));
    let mut rest = words[not + 1..].iter().skip_while(|w| w.ends_with("ly"));
    let verb = rest.next().copied().unwrap_or_default();
    let object: Vec<&str> = rest.take(4).copied().collect();
    let tells = [
        "state", "specify", "say", "mention", "report", "indicate", "disclose", "detail", "answer",
    ];
    // What the work itself leaves out may be what was asked: "the paper does not discuss costs".
    let treats = [
        "address", "explain", "describe", "discuss", "identify", "list",
    ];
    let holds = ["provide", "give", "contain", "include", "offer"];
    let says = [
        "information",
        "detail",
        "details",
        "answer",
        "explanation",
        "mention",
    ];
    tells.contains(&verb)
        || (shown && (treats.contains(&verb) || holds.contains(&verb)))
        || (holds.contains(&verb) && object.iter().any(|w| says.contains(w)))
}

/// Whether an answer is a refusal: it says the papers do not answer, and says little else. An
/// answer that tells what the paper does say and then "it does not say how…" is kept.
#[must_use]
pub fn refuses(answer: &str) -> bool {
    let a = without_cites(answer).trim().to_lowercase();
    if a.is_empty() {
        return true;
    }
    // "… so the answer must be: The paper does not say.", "Therefore it is not given in the data."
    let closing = ["the paper does not say.", "the papers do not say."]
        .iter()
        .find_map(|end| a.strip_suffix(end));
    if closing.is_some_and(|h| h.trim_end().ends_with(':')) || concludes_not(closing.unwrap_or(&a))
    {
        return true;
    }
    // Every sentence says so: in whatever words, it answers nothing.
    // Split as it was written: a capital letter begins a sentence.
    let said: Vec<String> = sentences(without_cites(answer).trim())
        .iter()
        .map(|s| s.to_lowercase())
        .collect();
    if said.first().is_some_and(|s| only_lacks(s))
        && said.iter().skip(1).all(|s| {
            let so = [
                "therefore",
                "thus",
                "so ",
                "hence",
                "as such",
                "consequently",
            ];
            only_lacks(s) || (so.iter().any(|w| s.starts_with(w)) && s.contains(" not "))
        })
    {
        return true;
    }
    let says_not = [
        "does not say",
        "do not say",
        "does not mention",
        "not found in the paper",
    ]
    .iter()
    .any(|k| a.contains(k))
        || no_information(&a);
    let opening = [
        "the paper does not",
        "the papers do not",
        "the passages do not",
        "not found",
        "no information",
    ]
    .iter()
    .any(|k| a.starts_with(k));
    says_not && (opening || a.chars().count() < 120)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_name_the_papers_never_use_is_known() {
        let of = |q: &str| {
            absent_names(
                q,
                "Finite elements (FEM) and the vision trans\u{ad}formers of PhysReg-MLP.",
            )
        };
        assert_eq!(
            of("What error does a Swin Transformer reach on the Burgers equation?"),
            ["Swin Transformer"]
        );
        for q in [
            "What error does a Vision Transformer reach?",
            "What does the Finite Element Method give?",
            "Compare PhysReg MLP, Heun and the plain MLP.",
            "What does Table 2 say of Burgers?",
        ] {
            assert!(of(q).is_empty(), "{q}: {:?}", of(q));
        }
    }

    #[test]
    fn an_answer_that_says_something_is_lacking_is_known() {
        for (a, lacking) in [
            (
                "The Vision Transformer does not reach a specified error [1]. PDEformer reaches 0.0128 [1].",
                true,
            ),
            ("The memory of the U-Net is not specified.", true),
            ("There is no reported value. The FNO needs 12 GB.", true),
            ("It isn't explicitly stated which one is used.", true),
            ("The error is 0.0295 [1].", false),
            ("The method does not converge for sharp fronts.", false),
            ("The paper does not report the memory [1].", true),
            // Limits of what is studied are an answer.
            (
                "The baseline scenario does not include current policies [4]. The model does not list prices.",
                false,
            ),
        ] {
            assert_eq!(super::says_lacking(a), lacking, "{a}");
        }
    }

    #[test]
    fn what_a_question_names_is_looked_for_in_the_paper() {
        let paper = "Water flows in many parts of a cylinder. The training used 25′000 points. A trial function \
                     is chosen. Two optimizers minimise the loss.";
        for (q, none) in [
            ("How many patients took part in the clinical trial?", true),
            ("How many GPUs were bought for the project?", true),
            ("How many points did the training take?", false),
            // One word of another kind is no reason.
            ("Which optimizers are employed for the loss?", false),
            ("What is the goal of this paper?", false),
        ] {
            assert_eq!(unnamed(q, paper), none, "{q}");
        }
    }

    #[test]
    fn a_refusal_added_after_an_answer_is_dropped() {
        assert_eq!(
            without_closing_refusal("- They use PINNs [1].\n\nThe paper does not say."),
            "- They use PINNs [1]."
        );
        assert_eq!(
            without_closing_refusal("The paper does not say."),
            "The paper does not say."
        );
    }

    /// An answer of two lines whose second concludes this.
    fn concluded(last: &str) -> String {
        format!(
            "- PINN reaches a low error on Burgers' equation with the setting of the first table [1].\n- {last}"
        )
    }

    #[test]
    fn a_conclusion_that_answers_is_no_refusal() {
        for last in [
            // It tells of the thing itself.
            "Thus, the network is not given any labelled data [1].",
            "Thus, the network is not provided with labelled data [1].",
            "Thus, the labels are not provided by hand but come from the solver [1].",
            "Thus, labels are not provided for training [1].",
            "Hence, the boundary values are not specified in advance but learned [1].",
            "Therefore, the pressure is not given explicitly but follows from the velocity [1].",
            // It answers, and adds what is not reported.
            "Therefore, FNO is the more accurate; the training time is not reported.",
            "Therefore, FNO is the more accurate and the training time is not reported.",
            "Therefore, FNO has the lowest error, but the training time is not reported.",
            "Therefore, FNO has the lowest error, while its training time is not reported.",
            "Thus, FNO performs best and the training time is not reported.",
        ] {
            assert!(!refuses(&concluded(last)), "{last}");
        }
    }

    #[test]
    fn a_conclusion_that_it_is_left_out_is_a_refusal() {
        for last in [
            "Therefore, the batch size is not reported.",
            "Therefore, the batch size and the learning rate are not reported.",
            "Therefore, the error of a Vision Transformer is not provided in the data.",
            "Therefore, the error is not given for the cylinder.",
            "Thus, the optimizer is not mentioned within the provided text.",
            "Thus, the optimizer is not mentioned at all.",
            "Thus, the optimizer is discussed but not specified.",
            "Thus, while the paper describes the network, the learning rate is not given.",
            "Therefore, the price is not specified on these pages.",
            "Therefore, the price is not given or mentioned anywhere.",
            "Therefore, the number of GPUs that were bought is not given.",
            "Therefore, what the costs are is not reported in the paper.",
            "So the learning rate is not explicitly given.",
            "Hence it is not provided by the authors.",
        ] {
            assert!(refuses(&concluded(last)), "{last}");
        }
    }

    #[test]
    fn only_an_answer_that_is_a_refusal_refuses() {
        assert!(refuses("The paper does not say."));
        assert!(refuses("The papers do not say which dataset was used [1]."));
        assert!(refuses(""));
        let guess = "- PDEformer reaches 0.0921 [2].\n- It is the only model discussed in the context of differential equations, not a Vision Transformer [1, 2].\n- Therefore, the error of a Vision Transformer is not provided in the data.";
        assert!(refuses(guess));
        assert!(refuses(&without_closing_refusal(&format!(
            "{guess}\n\nThe paper does not say."
        ))));
        assert_eq!(
            without_closing_refusal("- The error is 0.0155 [1].\n- The paper does not say."),
            "- The error is 0.0155 [1]."
        );
        assert!(refuses(&format!(
            "- {} [8]\n\nNo such model is described, so the answer must be: The paper does not say.",
            "Physics-informed networks are used for the thermal model of the building".repeat(3)
        )));
        assert!(!refuses(
            "The study assesses how forest biomass supply affects forest carbon and ecosystem services [1]. \
             It finds that plantations can grow without losing natural forest [2]. The paper does not say how costs are split."
        ));
    }

    use super::*;

    #[test]
    fn symbols_abbreviations_and_quotes_are_looked_for_exactly() {
        let t =
            exact_terms("What is C_p and the \"heat capacity ratio\" for CO2 in the NPV model?");
        assert!(t.contains(&"C_p".to_string()), "{t:?}");
        assert!(t.contains(&"heat capacity ratio".to_string()), "{t:?}");
        assert!(
            t.contains(&"CO2".to_string()) && t.contains(&"NPV".to_string()),
            "{t:?}"
        );
        assert!(!t.iter().any(|x| x == "What" || x == "model"));
        assert_eq!(exact_terms("How does it work?").len(), 0);
    }

    #[test]
    fn cites_are_read_in_every_form() {
        assert_eq!(
            cites("A [2]. B [1, 3]. C [4–6] and [2]."),
            vec![2, 1, 3, 4, 5, 6]
        );
        assert_eq!(cites("See Fig. [a] and [ ].").len(), 0);
        assert_eq!(without_cites("It rose by 5% [2]."), "It rose by 5%.");
    }

    #[test]
    fn what_was_asked_for_is_shown_when_not_all_fits() {
        let piece = |n: u32, len: usize| Evidence {
            n,
            paper_title: String::new(),
            page: 1,
            text: "x".repeat(len),
            lead: None,
            summary: false,
        };
        let evidence_block = |ev: &[Evidence], several, wanted, named| {
            evidence_block(ev, several, wanted, named, EVIDENCE_CHARS)
        };
        let first: Vec<Evidence> = (1..=8).map(|n| piece(n, 1000)).collect();
        let (text, shown) = evidence_block(&first, false, 9, u32::MAX);
        assert_eq!(shown, [1, 2, 3, 4, 5]);
        assert!(text.len() <= EVIDENCE_CHARS && text.starts_with("[1] (p. 1) "));
        // Found because the model asked: shown, in the order of the numbers.
        let mut more = first.clone();
        more.push(piece(9, 500));
        let (text, shown) = evidence_block(&more, false, 9, u32::MAX);
        assert_eq!(shown, [1, 2, 3, 4, 5, 9]);
        assert!(text.contains("\n[9] ("));
        // Much found by asking does not push out the best of the first.
        let mut more = first.clone();
        more.extend((9..=14).map(|n| piece(n, 700)));
        let (_, shown) = evidence_block(&more, false, 9, u32::MAX);
        assert_eq!(shown, [1, 2, 3, 9, 10, 11, 12]);
        // A long table the question names is shown, however much else was found.
        more.push(piece(15, 1900));
        let (_, shown) = evidence_block(&more, false, 9, u32::MAX);
        assert!(!shown.contains(&15));
        let (text, shown) = evidence_block(&more, false, 9, 15);
        assert_eq!(shown, [1, 2, 3, 9, 15]);
        assert!(text.len() <= EVIDENCE_CHARS);
        // With nothing asked for, no room is left for it: in order, as many as fit.
        let sizes = [743, 815, 837, 782, 863, 764, 855, 732];
        let read: Vec<_> = (1..).zip(sizes).map(|(n, s)| piece(n, s)).collect();
        let (_, shown) = evidence_block(&read, false, 9, 9);
        assert_eq!(shown, [1, 2, 3, 4, 5, 6, 7]);
        // A long one does not hide the shorter ones after it.
        let (_, shown) = evidence_block(&[piece(1, 7000), piece(2, 10)], false, 9, u32::MAX);
        assert_eq!(shown, [2]);
    }

    #[test]
    fn the_room_goes_by_the_model() {
        assert_eq!(room(0), EVIDENCE_CHARS, "not known");
        assert_eq!(room(4_000), 4_000);
        assert_eq!(
            room(8_192),
            EVIDENCE_CHARS,
            "a local model reads what it read before"
        );
        assert_eq!(room(16_000), 12_000);
        assert_eq!(room(128_000), EVIDENCE_MOST);
        // Never over the context, also when a token is one character.
        let mut last = 0;
        for tokens in (1_000..200_000).step_by(500) {
            let r = room(tokens);
            assert!(
                r <= usize::try_from(tokens).unwrap() && r >= last,
                "{tokens}: {r}"
            );
            last = r;
        }
    }

    #[test]
    fn passages_stand_before_summaries() {
        let piece = |n: u32, len: usize, summary: bool| Evidence {
            n,
            paper_title: String::new(),
            page: 1,
            text: "x".repeat(len),
            lead: None,
            summary,
        };
        // Much summary: at most a third, and the passages get the rest.
        let mut ev: Vec<_> = (1..=5).map(|n| piece(n, 700, false)).collect();
        ev.extend((6..=12).map(|n| piece(n, 900, true)));
        let (_, shown) = evidence_block(&ev, false, 99, u32::MAX, 6000);
        assert_eq!(shown, [1, 2, 3, 4, 5, 6, 7]);
        // Few passages: the summaries have what is free.
        let (_, shown) = evidence_block(&ev[4..], false, 99, u32::MAX, 6000);
        assert_eq!(shown, [5, 6, 7, 8, 9, 10]);
    }

    #[test]
    fn a_refusal_is_never_supported() {
        for a in [
            "The provided passages do not state how many runs were made [1, 2].",
            "The provided passages do not specify the learning rate.",
            "The passages don't explicitly mention a limit [3]. Therefore, it cannot be said and is not known.",
            "Based on the provided passages, the paper does not report the number of GPUs that were used for the training of the larger one of both networks [1].",
            "The summaries and passages do not provide any information on the funding of this work.",
            "The paper does not provide details on how the test cases were chosen [2].",
            "There is no information about the cost of the experiments in the given text, neither for the first nor for the second set-up.",
            "The learning rate is not specified in the provided passages [1].",
            "The provided text does not include the learning rate [1].",
            "The passages do not identify the authors of the data.",
            "The data do not contain information on the cost [1].",
            "The paper gives no information on the cost [1].",
            "No information is given about the cost.",
        ] {
            assert!(refuses(a), "{a}");
        }
        for a in [
            "The authors do not state a limit, but use 5 [1].",
            "The passages do not state a limit, but the authors use 5 [1].",
            "The provided passages do not state a number. The runs were repeated until the error fell below 0.01 [2].",
            "The paper does not include taxes in its model of the plant, which it names as a limit [1].",
            "The method does not provide details of the flow near the wall, as the mesh is coarse there [1].",
            "The boundary values are not specified in advance [1].",
            "It uses the Adam optimizer with a rate of 0.001 [1].",
            // The data, the text and the context of the work itself.
            "The data do not contain missing values [1].",
            "The data do not include patients under 18 years [2].",
            "The source text does not include punctuation, which was removed [1].",
            "The text does not identify speakers [1].",
            "The context does not contain future frames, so that the model is causal [3].",
            "There is no information loss in the encoder [1].",
            "No information is lost in the encoder [1].",
            "The model has no information about the test set [1].",
        ] {
            assert!(!refuses(a), "{a}");
        }
    }

    #[test]
    fn a_number_not_in_its_passage_is_taken_out() {
        let text = |n: u32| match n {
            1 => Some("The error is 1.2 % for the cylinder.".to_string()),
            2 => Some("Training took 10000 iterations.".to_string()),
            _ => None,
        };
        let (kept, wrong) =
            check_numbers("The error is 1.2% [1]. It took 500 iterations [2].", &text);
        assert_eq!(kept, "The error is 1.2% [1].");
        assert_eq!(wrong.into_iter().collect::<Vec<_>>(), vec![2]);
        let (kept, wrong) = check_numbers("Training took 10,000 iterations [2].", &text);
        assert!(wrong.is_empty(), "{kept}");
    }

    #[test]
    fn a_markdown_answer_keeps_its_shape_and_counts_what_cites_nothing() {
        let text = |n: u32| match n {
            1 => Some("The loss weights the residual of the PDE by 0.5.".to_string()),
            2 => Some("Training took 10000 iterations on 2 GPUs.".to_string()),
            _ => None,
        };
        let answer = "## How it is trained\n\n**The steps are:**\n\n1. The residual is weighted by 0.5 [1].\n2. It ran for 500 iterations [2].\n- [ ] Plain words with no source.\n\n$$\nL = 3 x^2 + 7\n$$\n\n```python\nfor i in range(42):\n    pass\n```\n\nThe energy is $E = 9 m c^2$ and `n_iter = 77` [2].";
        let c = check_answer(answer, &text, &[]);
        // The wrong number goes with its sentence; list marks, the formula and the code stay.
        assert!(!c.answer.contains("500"), "{}", c.answer);
        assert!(
            c.answer.contains("1. The residual is weighted by 0.5 [1]."),
            "{}",
            c.answer
        );
        assert!(c.answer.contains("- [ ] Plain words with no source."));
        assert!(c.answer.contains("L = 3 x^2 + 7") && c.answer.contains("range(42)"));
        assert!(
            c.answer
                .contains("## How it is trained\n\n**The steps are:**")
        );
        // Digits inside a formula or code are not claims.
        assert!(c.answer.contains("$E = 9 m c^2$"), "{}", c.answer);
        assert_eq!(c.wrong.into_iter().collect::<Vec<_>>(), vec![2]);
        // The task line cites nothing; the line ending in a colon needs nothing.
        assert_eq!(c.uncited, 1);
    }

    #[test]
    fn a_ratio_worked_out_right_is_kept() {
        let src = "Advection: FNO = 0.0089; PDEformer-FT = 0.0043; U-Net = 0.0873";
        let text_of = |n: u32| (n == 1).then(|| src.to_string());
        let with = |end: &str| {
            let a = format!("- FNO: 0.0089 [1]\n- PDEformer-FT: 0.0043 [1]\n\n{end}");
            check_answer(&a, &text_of, &[]).answer.contains(end)
        };
        assert!(with("The error is 2.07 times larger [1]."));
        assert!(with("The error is 0.0046 lower [1]."));
        // Worked out wrong, no comparison, or too short to tell.
        assert!(!with("The error is 2.17 times larger [1]."));
        assert!(!with("The error is 2.07 [1]."));
        assert!(!with("The error is 2 times larger [1]."));
        // No line of cites alone is left.
        let c = check_answer("FNO: 0.0089 [1]\n\nIt is 7.77. [1]", &text_of, &[]);
        assert_eq!(c.answer, "FNO: 0.0089 [1]");
    }

    #[test]
    fn a_table_row_with_a_number_from_nowhere_is_taken_out() {
        let text = |n: u32| (n == 1).then(|| "Accuracy was 91.2 % on the test set.".to_string());
        let c = check_answer(
            "| Set | Accuracy |\n|---|---|\n| test | 91.2% |\n| train | 99.9% |\n\nSee the table [1].",
            &text,
            &[],
        );
        assert!(
            c.answer.contains("| test | 91.2% |") && !c.answer.contains("99.9"),
            "{}",
            c.answer
        );
        assert_eq!(c.uncited, 0);
    }
}
