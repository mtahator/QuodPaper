//! Writing notes (design `docs/design/notes-writing.md`): formulas drawn as `MathML`, hints for
//! writing them with the paper's own symbols, and Continue, a suggestion of how the notes go on.
//! Nothing here writes into the notes: the window does that when the person keeps a suggestion.

use std::fmt::Write as _;
use std::sync::LazyLock;
use std::time::Instant;

use ep_bus::{CommandError, Cx};
use ep_document_contract::{Equation, EquationCheck, Hit, ObjectKind, PageObjects, TextSource};
use ep_types::BlobRef;
use ep_understanding_contract::{
    Continuation, ContinueNotes, DrawnFormula, Evidence, MathDrawn, MathMarkup, MathWord,
    MathWords, MathWordsRequest, PaperSymbol, UnprovenEquation, errors,
};
use ep_understanding_core::mathml;
use ep_understanding_core::symbols::{self, Definition};
use regex::Regex;
use serde_json::json;

use super::{Understanding, head, ms, numbered, prompts, squash, tail};
use crate::draft::Draft;
use crate::equations::{UNPROVEN, unproven};

/// Notes read before and after the cursor (characters).
const BEFORE: usize = 1500;
const AFTER: usize = 300;
/// Passages of the paper given to the model.
const PASSAGES: usize = 5;
/// Equations of the paper given to the model.
const EQUATIONS: usize = 3;
/// Formulas drawn in one call.
const MOST_FORMULAS: usize = 500;
/// The paper's symbols offered as hints.
const MOST_SYMBOLS: usize = 200;
/// Pages read for the paper's symbols.
const PAGES_READ: usize = 60;

/// Names of numbers written as two letters ("Re is the Reynolds number").
const NUMBER_NAMES: [&str; 17] = [
    "Re", "Pr", "Nu", "Ma", "St", "Gr", "Ra", "Pe", "Sc", "Sh", "Bi", "Fr", "We", "Ek", "Da", "Kn",
    "Le",
];

/// Words that say nothing about what a paragraph is about.
const STOP: [&str; 40] = [
    "about", "above", "after", "again", "against", "because", "before", "being", "below",
    "between", "could", "every", "first", "where", "which", "while", "would", "their", "there",
    "these", "those", "through", "under", "until", "other", "since", "still", "though", "using",
    "shows", "think", "should", "might", "really", "maybe", "means", "paper", "authors", "notes",
    "section",
];

/// The paper's definition as a hint: its LaTeX, when the printed words are a symbol.
fn paper_symbol(d: &Definition) -> Option<String> {
    let printed = d.printed.trim();
    let mut chars = printed
        .chars()
        .filter(|c| !matches!(c, '\u{300}'..='\u{36f}' | '\u{20d7}' | 'ˆ'));
    let base = chars.next()?;
    let rest: String = chars.filter(|c| !matches!(c, '′' | '\'' | '*')).collect();
    let symbol = rest.is_empty() && !matches!(printed, "a" | "I")
        || printed.contains(['_', '{'])
        || !base.is_ascii()
        || !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit())
        || NUMBER_NAMES.contains(&printed);
    if !symbol || d.meaning.trim().is_empty() {
        return None;
    }
    let latex = mathml::from_printed(printed);
    mathml::mathml(&latex, false)
        .unknown
        .is_empty()
        .then_some(latex)
}

/// Words of a paragraph worth searching the paper for, the last written first.
fn search_words(paragraph: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let push = |w: String, out: &mut Vec<String>| {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(&w)) {
            out.push(w);
        }
    };
    let text = FORMULA.replace_all(paragraph, " ");
    let text = CHIP.replace_all(&text, " ");
    for w in text
        .split(|c: char| !(c.is_alphanumeric() || c == '-'))
        .rev()
        .map(|w| w.trim_matches('-'))
    {
        if w.chars().count() >= 5 && !STOP.contains(&w.to_lowercase().as_str()) {
            push(w.to_owned(), &mut out);
        }
        if out.len() >= 6 {
            break;
        }
    }
    for f in FORMULA.captures_iter(paragraph) {
        for s in symbols::from_latex(&f[1]) {
            if s.shown.chars().count() >= 2 && out.len() < 9 {
                push(s.shown, &mut out);
            }
        }
    }
    out
}

/// An equation the model is given.
struct Given {
    line: String,
    symbols: Vec<String>,
    /// Its place, when its reading is not proven.
    compare: Option<UnprovenEquation>,
}

fn symbols_of(latex: &str) -> Vec<String> {
    symbols::from_latex(latex)
        .into_iter()
        .map(|s| s.shown)
        .collect()
}

/// The equations that are not proven and that `text` may rest on: it names them, or a formula of
/// it shares a symbol with them. Rather one too many than one missing.
fn to_compare(text: &str, given: Vec<Given>) -> Vec<UnprovenEquation> {
    let used: Vec<String> = FORMULA
        .captures_iter(text)
        .flat_map(|f| symbols_of(&f[1]))
        .collect();
    let rests = |g: &Given, label: Option<&str>| {
        label.is_some_and(|l| text.contains(l)) || g.symbols.iter().any(|s| used.contains(s))
    };
    given
        .into_iter()
        .filter(|g| {
            let label = g.compare.as_ref().and_then(|c| c.label.as_deref());
            rests(g, label)
        })
        .filter_map(|g| g.compare)
        .collect()
}

static FORMULA: LazyLock<Regex> = LazyLock::new(|| crate_re(r"\$\$?([^$]+)\$\$?"));
static CHIP: LazyLock<Regex> = LazyLock::new(|| crate_re(r"\[p\. \d+\]\(loc:(\d+)/\d+[^)]*\)"));

fn crate_re(p: &str) -> Regex {
    Regex::new(p).unwrap_or_else(|_| unreachable!("a pattern of this crate"))
}

/// Pages of the location chips in `text`, the nearest to its end first.
fn chip_pages(text: &str) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    let found: Vec<u32> = CHIP
        .captures_iter(text)
        .filter_map(|c| c[1].parse().ok())
        .collect();
    for p in found.into_iter().rev() {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// Words of five letters or more, for comparing a suggestion with a passage.
fn long_words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 5)
        .map(str::to_lowercase)
        .filter(|w| !STOP.contains(&w.as_str()))
        .collect()
}

/// The passages a suggestion rests on (two or more of its words), the closest first.
fn rested_on(text: &str, passages: Vec<Evidence>) -> Vec<Evidence> {
    let mut words = long_words(text);
    words.sort();
    words.dedup();
    let mut scored: Vec<(usize, Evidence)> = passages
        .into_iter()
        .map(|e| {
            let quote = long_words(&e.quote);
            (words.iter().filter(|w| quote.contains(w)).count(), e)
        })
        .collect();
    let best = scored.iter().map(|(n, _)| *n).max().unwrap_or(0);
    // Two words at least, and at least half as close as the closest passage.
    scored.retain(|(n, _)| *n >= 2 && *n * 2 >= best);
    scored.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    scored.into_iter().map(|(_, e)| e).collect()
}

/// The suggestion as it follows the cursor: no label or quotes around it, not the notes again,
/// whole sentences, formulas closed, one space where one is needed.
fn tidy(said: &str, before: &str) -> String {
    let mut t = said.trim().to_owned();
    for label in ["Continuation:", "Next:", "Suggestion:"] {
        if let Some(rest) = t.strip_prefix(label) {
            t = rest.trim().to_owned();
        }
    }
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        t = t[1..t.len() - 1].trim().to_owned();
    }
    // The model began by writing the end of the notes again.
    let end = before.trim_end();
    for n in (8..=end.chars().count().min(80)).rev() {
        let last = tail(end, n);
        if let Some(rest) = t.strip_prefix(last) {
            t = rest.trim_start().to_owned();
            break;
        }
    }
    // Whole sentences only, when there is one.
    if !t.ends_with(['.', '!', '?', '$', ')']) {
        let dollars_before = |i: usize| t[..i].matches('$').count();
        if let Some(cut) = t
            .char_indices()
            .filter(|(i, c)| matches!(c, '.' | '!' | '?') && dollars_before(*i) % 2 == 0)
            .map(|(i, c)| i + c.len_utf8())
            .next_back()
        {
            t.truncate(cut);
        }
    }
    // A formula left open is dropped.
    if t.matches('$').count() % 2 == 1
        && let Some(open) = t.rfind('$')
    {
        t.truncate(open);
        t = t.trim_end().to_owned();
    }
    let joins = before.is_empty()
        || before.ends_with(char::is_whitespace)
        || t.starts_with(|c: char| ",.;:!?)".contains(c));
    if !joins && !t.is_empty() {
        t.insert(0, ' ');
    }
    t
}

impl Understanding {
    /// `understanding.math_markup`.
    ///
    /// # Errors
    /// More formulas than are drawn at once.
    pub fn math_markup(&self, i: &MathMarkup) -> Result<MathDrawn, CommandError> {
        if i.formulas.len() > MOST_FORMULAS {
            return Err(CommandError::InvalidInput {
                message: format!("at most {MOST_FORMULAS} formulas at once"),
            });
        }
        Ok(MathDrawn {
            drawn: i
                .formulas
                .iter()
                .map(|f| {
                    let d = mathml::mathml(&f.latex, f.display);
                    DrawnFormula {
                        mathml: d.mathml,
                        unknown: d.unknown,
                    }
                })
                .collect(),
        })
    }

    /// `understanding.math_words`.
    ///
    /// # Errors
    /// None today; a paper that cannot be read has no symbols.
    pub async fn math_words(
        &self,
        cx: &Cx,
        i: MathWordsRequest,
    ) -> Result<MathWords, CommandError> {
        let commands = mathml::words()
            .into_iter()
            .map(|w| MathWord {
                latex: w.latex,
                insert: w.insert,
                about: w.about,
                group: w.group.to_owned(),
                preview: w.preview,
            })
            .collect();
        let paper = match &i.file {
            Some(file) => self.paper_symbols(cx, file).await,
            None => vec![],
        };
        Ok(MathWords { commands, paper })
    }

    /// The symbols a paper defines, the first definition of each; kept while the app runs.
    async fn paper_symbols(&self, cx: &Cx, file: &BlobRef) -> Vec<PaperSymbol> {
        let key = file.hash.to_string();
        if let Some(kept) = self.symbols.lock().get(&key) {
            return kept.clone();
        }
        let Ok(pages) = self.paper(cx, file, PAGES_READ, true).await else {
            return vec![];
        };
        let mut out: Vec<PaperSymbol> = Vec::new();
        let mut whole = true;
        for p in pages {
            whole &= p.source != TextSource::Unread;
            let t = p.body();
            for d in symbols::definitions(&t.text) {
                let Some(latex) = paper_symbol(&d) else {
                    continue;
                };
                if out.len() >= MOST_SYMBOLS || out.iter().any(|s| s.latex == latex) {
                    continue;
                }
                out.push(PaperSymbol {
                    preview: mathml::mathml(&latex, false).mathml,
                    latex,
                    printed: d.printed.trim().to_owned(),
                    meaning: head(d.meaning.trim(), 80).to_owned(),
                    page: t.page,
                });
            }
        }
        // A list without a page is given, but not kept as the paper's.
        if whole {
            self.symbols.lock().insert(key, out.clone());
        }
        out
    }

    /// Equations on `pages`, as LaTeX when it is known, else as printed.
    async fn equations_on(&self, cx: &Cx, file: &BlobRef, pages: &[u32]) -> Vec<Given> {
        let mut out = Vec::new();
        for &page in pages.iter().take(2) {
            let Ok(objects) = self
                .link()
                .call::<PageObjects>(
                    cx,
                    "document.objects",
                    json!({ "file": file, "page": page }),
                )
                .await
            else {
                continue;
            };
            for o in objects
                .objects
                .iter()
                .filter(|o| o.kind == ObjectKind::Equation)
            {
                if out.len() >= EQUATIONS {
                    return out;
                }
                let input = json!({ "file": file, "object": { "page": page, "id": o.id } });
                let Ok(eq) = self
                    .link()
                    .call::<Equation>(cx, "document.equation", input)
                    .await
                else {
                    continue;
                };
                let latex = eq.latex.filter(|l| !l.trim().is_empty());
                let body = latex.as_deref().unwrap_or(&eq.text).trim();
                if body.is_empty() {
                    continue;
                }
                let label = o.label.as_deref().unwrap_or("Equation");
                let proven = latex.is_some() && eq.check == EquationCheck::Sure;
                let line = match (&latex, proven) {
                    (_, true) => format!("{label}, p. {page}: {body}"),
                    (Some(_), false) => format!(
                        "{label}, p. {page} ({UNPROVEN}): {body}\nThe same as the text of the PDF has it: {}",
                        squash(&eq.text)
                    ),
                    (None, _) => {
                        format!("{label}, p. {page} (as far as its text could be read): {body}")
                    }
                };
                out.push(Given {
                    symbols: symbols_of(body),
                    line,
                    compare: (!proven).then(|| unproven(o)),
                });
            }
        }
        out
    }

    /// `understanding.continue_notes`.
    ///
    /// # Errors
    /// `nothing_to_continue` without words before the cursor, or the errors of
    /// `inference.complete`.
    #[allow(clippy::too_many_lines)] // the steps of design §4, in order
    pub async fn continue_notes(
        &self,
        cx: &Cx,
        i: ContinueNotes,
    ) -> Result<Continuation, CommandError> {
        let started = Instant::now();
        let before = tail(&i.before, BEFORE);
        let after = head(i.after.as_deref().unwrap_or_default(), AFTER);
        if before.chars().filter(|c| c.is_alphanumeric()).count() < 3 {
            return Err(CommandError::failed(
                errors::NOTHING_TO_CONTINUE,
                "write a few words first",
            ));
        }
        // The paragraph being written decides what is looked for.
        let paragraph = match before.rsplit("\n\n").find(|p| !p.trim().is_empty()) {
            Some(p) if p.split_whitespace().count() >= 4 => p,
            _ => tail(before, 600),
        };
        let mut chips = chip_pages(paragraph);
        for p in chip_pages(before) {
            if !chips.contains(&p) {
                chips.push(p);
            }
        }
        let terms = search_words(paragraph);
        let mut hits: Vec<Hit> = if terms.is_empty() {
            vec![]
        } else {
            self.hits(cx, &i.file, &terms).await
        };
        // Pages of chips first, then the pages with most of the words.
        let mut found: std::collections::HashMap<u32, Vec<usize>> =
            std::collections::HashMap::new();
        for h in &hits {
            let terms = found.entry(h.page).or_default();
            if !terms.contains(&h.term) {
                terms.push(h.term);
            }
        }
        hits.sort_by_key(|h| {
            (
                chips
                    .iter()
                    .position(|p| *p == h.page)
                    .unwrap_or(usize::MAX),
                std::cmp::Reverse(found.get(&h.page).map_or(0, Vec::len)),
                h.term,
                h.page,
            )
        });
        let passages = self.quotes(cx, &i.file, hits, PASSAGES).await;
        let mut pages: Vec<u32> = chips.clone();
        for e in &passages {
            if !pages.contains(&e.page) {
                pages.push(e.page);
            }
        }
        let equations = self.equations_on(cx, &i.file, &pages).await;
        let quoted: String = passages
            .iter()
            .map(|e| e.quote.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let mut defined: Vec<String> = Vec::new();
        for d in symbols::definitions(&quoted) {
            let line = format!("{}: {}", d.printed.trim(), d.meaning.trim());
            if paper_symbol(&d).is_some() && !defined.contains(&line) && defined.len() < 10 {
                defined.push(line);
            }
        }

        let mut data = format!("Notes before the cursor:\n{before}");
        if !after.trim().is_empty() {
            let _ = write!(data, "\n\nNotes after the cursor:\n{after}");
        }
        if !passages.is_empty() {
            let _ = write!(data, "\n\nPassages from the PDF:\n{}", numbered(&passages));
        }
        if !equations.is_empty() {
            let _ = write!(
                data,
                "\n\nEquations of the PDF:\n{}",
                equations
                    .iter()
                    .map(|e| e.line.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            );
        }
        if !defined.is_empty() {
            let _ = write!(data, "\n\nSymbols of the PDF:\n{}", defined.join("\n"));
        }
        let words = &prompts().notes;
        let said = self
            .draft(
                cx,
                Draft {
                    task: "notes.continue",
                    id: i.stream.as_ref().map(|s| s.id.as_str()),
                    system: words.next.clone(),
                    question: "Write what comes next at the cursor.".to_owned(),
                    data,
                    prefill: None,
                    tokens: words.tokens,
                    latex: true,
                },
            )
            .await?;
        let text = tidy(&said.content, before);
        Ok(Continuation {
            evidence: rested_on(&text, passages),
            compare: to_compare(&text, equations),
            text,
            model: said.model,
            total_ms: ms(started),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_suggestion_names_the_unproven_equations_it_may_rest_on() {
        let given = |latex: &str, label: Option<&str>, proven: bool| Given {
            line: String::new(),
            symbols: symbols_of(latex),
            compare: (!proven).then(|| UnprovenEquation {
                label: label.map(Into::into),
                page: 4,
                y: 10.0,
            }),
        };
        let all = || {
            vec![
                given("Q = m c", Some("(7)"), false),
                given("\\lambda = \\mu", Some("(8)"), false),
                given("Q = h A", Some("(9)"), true),
            ]
        };
        let of = |text: &str| -> Vec<String> {
            let found = to_compare(text, all());
            found.into_iter().filter_map(|c| c.label).collect()
        };
        assert_eq!(of("The heat flow is $Q = m c$."), ["(7)"]);
        assert_eq!(of("By Equation (8) it grows."), ["(8)"]);
        assert_eq!(of("The heat flow grows."), Vec::<String>::new());
    }

    fn def(printed: &str, meaning: &str) -> Definition {
        Definition {
            key: printed.to_owned(),
            printed: printed.to_owned(),
            accent: false,
            meaning: meaning.to_owned(),
            unit: None,
            quote: String::new(),
            at: 0,
            said: true,
            listed: false,
        }
    }

    #[test]
    fn only_symbols_become_hints() {
        assert_eq!(
            paper_symbol(&def("ρ", "the density")).as_deref(),
            Some("\\rho")
        );
        assert_eq!(
            paper_symbol(&def("T_in", "inlet temperature")).as_deref(),
            Some("T_{in}")
        );
        assert_eq!(
            paper_symbol(&def("Re", "Reynolds number")).as_deref(),
            Some("\\mathrm{Re}")
        );
        assert_eq!(
            paper_symbol(&def("x1", "first input")).as_deref(),
            Some("x_1")
        );
        assert_eq!(
            paper_symbol(&def("ṁ", "mass flow rate")).as_deref(),
            Some("\\dot{m}")
        );
        assert_eq!(
            paper_symbol(&def("It", "the case")),
            None,
            "a word is no symbol"
        );
        assert_eq!(paper_symbol(&def("a", "good choice")), None);
        assert_eq!(paper_symbol(&def("u", "")), None);
    }

    #[test]
    fn the_paragraph_gives_the_words_to_look_for() {
        let w = search_words(
            "The swirl number controls the vortex breakdown [p. 4](loc:4/120) and $\\dot{m}_{in}$ matters.",
        );
        assert_eq!(w[..3], ["matters", "breakdown", "vortex"]);
        assert!(w.contains(&"swirl".to_owned()), "{w:?}");
        assert!(
            !w.iter().any(|x| x.contains("loc")),
            "chips are no words: {w:?}"
        );
        assert!(w.len() > 6, "symbols of formulas: {w:?}");
        assert_eq!(search_words("it is so"), [] as [std::string::String; 0]);
    }

    #[test]
    fn chips_are_read_nearest_first() {
        let t = "a [p. 2](loc:2/10) b [p. 7](loc:7/300/ann-1) c [p. 2](loc:2/50)";
        assert_eq!(chip_pages(t), vec![2, 7]);
        assert_eq!(chip_pages("no chips"), [] as [u32; 0]);
    }

    #[test]
    fn a_suggestion_follows_the_cursor_tidily() {
        assert_eq!(
            tidy("which grows with the swirl.", "The core"),
            " which grows with the swirl."
        );
        assert_eq!(tidy("It grows.", "The core. "), "It grows.");
        assert_eq!(tidy(", which grows.", "The core"), ", which grows.");
        assert_eq!(tidy("\"It grows.\"", ""), "It grows.");
        assert_eq!(tidy("Continuation: It grows.", ""), "It grows.");
        // Not the notes again.
        assert_eq!(
            tidy(
                "the vortex core precesses and it grows.",
                "We see that the vortex core precesses"
            ),
            " and it grows."
        );
        // Whole sentences; a formula left open is dropped.
        assert_eq!(tidy("It grows. Then it", ""), "It grows.");
        assert_eq!(
            tidy("It grows as $S^2$. So $\\frac{a", ""),
            "It grows as $S^2$."
        );
        assert_eq!(tidy("It is $a = 1.5$ here", ""), "It is $a = 1.5$ here");
    }

    #[test]
    fn a_chip_only_for_a_passage_the_suggestion_rests_on() {
        let e = |q: &str| Evidence {
            page: 3,
            y: 0.0,
            quote: q.to_owned(),
        };
        let passages = vec![
            e("The weather was fine."),
            e("The precessing vortex core appears when the swirl number exceeds 0.6."),
        ];
        let r = rested_on(
            "The vortex core precesses above a swirl of 0.6.",
            passages.clone(),
        );
        assert_eq!(r.len(), 1);
        assert!(r[0].quote.contains("precessing"));
        assert_eq!(
            rested_on("Something else entirely.", passages),
            [] as [ep_understanding_contract::Evidence; 0]
        );
    }
}
