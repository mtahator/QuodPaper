//! Correcting a reading that the rule cannot prove, with a model that sees pictures (ADR-019).
//!
//! A round: draw our LaTeX, compare it with the characters of the PDF, let the model see the print
//! and our drawing, and take small edits, each behind a guard. A second reader copies the print
//! without seeing ours. It ends by itself; the number of rounds is only a safety limit. Ported from
//! `spikes/s8-equation-loop/harness.py`, where it was measured. What comes out is no proof: the
//! rule judges it again.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Display;
use std::sync::LazyLock;
use std::thread::ScopedJoinHandle;

use regex::Regex;

use super::super::formula::Gray;
use super::super::resize::{Filter, resize};
use super::diff;
use super::pixels::{blur, ink_resized, trim};
use super::rule::{Drawer, Drawn, Print};
use super::shape::{loose, strict};
use super::signs::{Bag, accents, accents_off, minus, printed_accents};
use super::tidy::{halves, tidy, undot};
use super::{levels, tree::Node};

/// Rounds at most.
const MOST: usize = 12;
/// Widest picture that is sent.
const WIDE: u32 = 1300;

/// A piece of a question.
#[derive(Clone, Debug)]
pub enum Part {
    /// Words.
    Text(String),
    /// A picture, dark on white.
    Picture(Gray),
}

/// Port: a model that answers questions about pictures.
pub trait Seer: Sync {
    /// Ask it.
    ///
    /// # Errors
    /// It cannot be reached or gives no answer.
    fn ask(&self, system: &str, parts: &[Part]) -> Result<String, String>;
}

/// How the work ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// The second reader has the same.
    Agreed,
    /// The model saw no difference and the PDF holds the same signs.
    Counted,
    /// The model saw no difference.
    Same,
    /// It came back to an earlier state; the better one was taken.
    Circle,
    /// Its changes could not be used.
    Stuck,
    /// The second reader's text was taken.
    SecondReader,
    /// Nothing could be drawn.
    NotDrawable,
    /// Out of rounds.
    Limit,
}

/// What came of it.
#[derive(Clone, Debug)]
pub struct Corrected {
    /// The LaTeX.
    pub latex: String,
    /// How it ended.
    pub end: End,
    /// The last look at the print and this LaTeX, drawn, found no difference.
    pub same: bool,
}

const COPY: &str = "The printed picture is the only truth. You are a copyist, not an author: never improve, complete, simplify or repair the formula, even when it looks like a printing mistake (an unpaired bracket, a strange index, a small letter where a capital is usual). ";

fn fix() -> String {
    format!(
        r"You are a proofreader for LaTeX that a small program read from a printed formula. You see the printed formula and our LaTeX as it is drawn, and you correct our LaTeX only where the two differ.
{COPY}Everything that already agrees stays untouched, character for character: do not restyle, reorder or reformat it.

Compare sign by sign, line by line, from left to right, and for every sign check: which letter and capital or small; its indices (i or j, one missing, on the wrong sign or level); accents and lines over or under it (dot, two dots, hat, tilde, bar, breve, underline) and how far they reach; bold, script, fraktur or double-struck letters; signs that look alike (nu and v, single and double bars, = and the triple bar, not-equal and not-congruent, arrow kinds, plain dot and centred dot); brackets, also unpaired ones; what is above and below fractions and sums (\prod and \sum are big signs, not the letters Pi and Sigma); rows and columns.
No difference: font, size, line thickness, spacing, alignment of columns, size of brackets, \frac or \tfrac.

Answer in exactly one of these ways.
1. Nothing differs: only the word SAME
2. Something differs: one block for each difference, nothing else
<<<<
the piece of our LaTeX to change, copied exactly, long enough to occur only once
====
what stands there instead
>>>>
Keep each piece as short as possible. Use only amsmath, amssymb, mathrsfs and \bm. No equation number."
    )
}

fn write_out() -> String {
    format!(
        r"You copy a printed formula into LaTeX. {COPY}Use only amsmath, amssymb, mathrsfs and \bm; one aligned block for several lines; no equation number. If a draft is given, keep its parts that are right. Look closely at small signs: indices, accents, underlines, bold, script and fraktur letters, single and double bars. Answer only with the LaTeX in one ``` block."
    )
}

fn which() -> String {
    format!(
        "Two LaTeX versions of a printed formula differ in a few places. Look at the printed formula and decide which version, as drawn, is printed there. {COPY}Answer with one letter only: A or B."
    )
}

fn re(r: &str) -> Regex {
    Regex::new(r).unwrap_or_else(|_| unreachable!())
}

static EDIT: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?s)<{3,}[ \t]*\n(.*?)\n={3,}[ \t]*\n(.*?)\n?>{3,}"));
static FENCE: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)```(?:latex|tex)?\s*(.*?)```"));
static DOLLARS: LazyLock<Regex> =
    LazyLock::new(|| re(r"^\s*(?:\$\$|\\\[|\$)|(?:\$\$|\\\]|\$)\s*$"));
static TOKEN: LazyLock<Regex> = LazyLock::new(|| re(r"\\[a-zA-Z]+|\\.|\S"));
static LOOSE_TOKEN: LazyLock<Regex> = LazyLock::new(|| re(r"\\[a-zA-Z]+|\S"));
static ENDS_IN_COMMAND: LazyLock<Regex> = LazyLock::new(|| re(r"\\[a-zA-Z]+$"));

/// The LaTeX of an answer.
fn fenced(s: &str) -> String {
    let inner = FENCE
        .captures(s)
        .map_or(s, |c| c.get(1).map_or(s, |m| m.as_str()));
    DOLLARS.replace_all(inner.trim(), "").trim().to_string()
}

/// The edits of an answer: what is to go, and what comes instead.
fn edits(s: &str) -> Vec<(String, String)> {
    EDIT.captures_iter(&s.replace('\r', ""))
        .map(|c| (c[1].trim().to_string(), c[2].trim().to_string()))
        .filter(|(a, b)| a != b)
        .collect()
}

/// Nothing to change, in as many words.
fn says_same(s: &str) -> bool {
    s.trim().trim_matches(['.', '`', '*', '"']) == "SAME"
}

fn letter(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_ascii_alphabetic())
}

/// Put edits in; those whose place is not clear come back, with the number of places.
fn put(latex: &str, edits: &[(String, String)]) -> (String, Vec<(String, usize)>) {
    let mut now = latex.to_string();
    let mut bad = Vec::new();
    for (a, b) in edits {
        if a.is_empty() {
            bad.push((a.clone(), 0));
            continue;
        }
        let mut places: Vec<(usize, usize)> = now
            .match_indices(a.as_str())
            .map(|(i, s)| (i, i + s.len()))
            .collect();
        let count = places.len();
        if count != 1 {
            // Spaces may differ.
            let pieces: Vec<String> = LOOSE_TOKEN
                .find_iter(a)
                .map(|m| regex::escape(m.as_str()))
                .collect();
            if let Ok(r) = Regex::new(&pieces.join(r"\s*")) {
                places = r.find_iter(&now).map(|m| (m.start(), m.end())).collect();
            }
        }
        let [(from, to)] = places[..] else {
            bad.push((a.clone(), count));
            continue;
        };
        let (before, after) = (&now[..from], &now[to..]);
        let gap = |left: &str, right: &str| {
            if letter(right.chars().next()) && ENDS_IN_COMMAND.is_match(left) {
                " "
            } else {
                ""
            }
        };
        now = format!("{before}{}{b}{}{after}", gap(before, b), gap(b, after));
    }
    (now, bad)
}

fn tokens(s: &str) -> Vec<&str> {
    TOKEN.find_iter(s).map(|m| m.as_str()).collect()
}

/// The one place that is nearly the piece asked for.
fn near(latex: &str, piece: &str) -> Option<String> {
    let all: Vec<(&str, usize, usize)> = TOKEN
        .find_iter(latex)
        .map(|m| (m.as_str(), m.start(), m.end()))
        .collect();
    let want = tokens(piece);
    if want.len() < 4 {
        return None;
    }
    let mut found: Vec<(f64, usize, usize)> = Vec::new();
    for n in (want.len() - 2).max(3)..want.len() + 3 {
        for w in all.windows(n) {
            let signs: Vec<&str> = w.iter().map(|t| t.0).collect();
            found.push((diff::ratio(&want, &signs), w[0].1, w[n - 1].2));
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)).then(b.2.cmp(&a.2)));
    let &(best, from, to) = found.first()?;
    let next = found.iter().find(|q| q.2 <= from || q.1 >= to);
    let got = &latex[from..to];
    let open =
        |s: &str| s.matches('{').count().cast_signed() - s.matches('}').count().cast_signed();
    (best >= 0.8
        && next.is_none_or(|q| q.0 < best - 0.05)
        && latex.matches(got).count() == 1
        && open(got) == open(piece))
    .then(|| got.to_string())
}

/// The places a too short piece stands at, with their surroundings.
fn places(latex: &str, piece: &str) -> String {
    let all: Vec<char> = latex.chars().collect();
    let n = piece.chars().count();
    latex
        .match_indices(piece)
        .take(6)
        .map(|(i, _)| {
            let i = latex[..i].chars().count();
            let around: String = all[i.saturating_sub(8)..(i + n + 8).min(all.len())]
                .iter()
                .collect();
            format!("`{}`", around.replace('\n', " "))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// How many signs two drawings differ by.
fn apart(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    diff::gaps(&a, &b)
        .iter()
        .map(|g| (g[1] - g[0]).max(g[3] - g[2]))
        .sum()
}

/// Where two readings part, with a few signs around.
fn partings(ours: &str, theirs: &str) -> String {
    let (x, y): (Vec<char>, Vec<char>) = (ours.chars().collect(), theirs.chars().collect());
    let mut out: Vec<[usize; 4]> = Vec::new();
    for g in diff::gaps(&x, &y) {
        match out.last_mut() {
            Some(o) if g[0] - o[1] < 5 => (o[1], o[3]) = (g[1], g[3]),
            _ => out.push(g),
        }
    }
    let cut = |s: &[char], from: usize, to: usize| -> String {
        s[from.saturating_sub(9)..(to + 7).min(s.len())]
            .iter()
            .collect()
    };
    out.iter()
        .take(7)
        .map(|g| {
            format!(
                "- ours: {}   second reader: {}",
                cut(&x, g[0], g[1]),
                cut(&y, g[2], g[3])
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn say<K: Display>(b: &BTreeMap<K, i32>) -> String {
    if b.is_empty() {
        return "none".into();
    }
    b.iter()
        .map(|(c, n)| {
            if *n > 1 {
                format!("{c}×{n}")
            } else {
                c.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn say_levels(off: &[(char, [i32; 3], [i32; 3])]) -> String {
    let one = |a: &[i32; 3]| {
        a.iter()
            .zip(["on the line", "small", "smallest"])
            .filter(|(n, _)| **n > 0)
            .map(|(n, w)| format!("{n}× {w}"))
            .collect::<Vec<_>>()
            .join(" + ")
    };
    off.iter()
        .take(12)
        .map(|(c, a, b)| format!("{c}: print {}, ours {}", one(a), one(b)))
        .collect::<Vec<_>>()
        .join("; ")
}

fn plain_letters(b: &Bag) -> Bag {
    b.iter()
        .filter(|(c, _)| c.is_ascii_alphanumeric())
        .map(|(c, n)| (*c, *n))
        .collect()
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // sizes of pictures
fn scaled(g: &Gray, f: f64) -> Gray {
    let of = |v: u32| (f64::from(v) * f).round().max(1.0) as u32;
    resize(g, of(g.width), of(g.height), Filter::Lanczos)
}

fn at_most(g: &Gray, width: u32) -> Gray {
    if g.width <= width {
        g.clone()
    } else {
        scaled(g, f64::from(width) / f64::from(g.width))
    }
}

/// The columns `x0..x1`.
fn columns(g: &Gray, x0: u32, x1: u32) -> Gray {
    let data = g
        .data
        .chunks_exact(g.width.max(1) as usize)
        .flat_map(|r| r[x0 as usize..x1 as usize].iter().copied())
        .collect();
    Gray {
        width: x1 - x0,
        height: g.height,
        data,
    }
}

/// Part `i` of `n` of a width, with some of its neighbours.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn share(width: u32, i: u32, n: u32, more: f64) -> (u32, u32) {
    let w = f64::from(width);
    let at = |i: u32| w * f64::from(i) / f64::from(n);
    (
        (at(i) - more).max(0.0) as u32,
        ((at(i + 1) + more) as u32).min(width),
    )
}

/// The same part of both, one over the other with a grey line between, enlarged.
fn over_each_other(print: &Gray, drawn: &Gray, n: u32) -> Vec<Part> {
    let drawn = scaled(drawn, f64::from(print.width) / f64::from(drawn.width));
    let width = print.width.min(drawn.width);
    (0..n)
        .map(|i| {
            let (x0, x1) = share(width, i, n, f64::from(width) * 0.03);
            let (a, b) = (columns(print, x0, x1), columns(&drawn, x0, x1));
            let row = (x1 - x0) as usize;
            let mut data = a.data;
            data.extend(vec![255; 14 * row]);
            data.extend(vec![120; 3 * row]);
            data.extend(vec![255; 14 * row]);
            data.extend(b.data);
            let both = Gray {
                width: x1 - x0,
                height: a.height + 31 + b.height,
                data,
            };
            Part::Picture(scaled(&both, (1100.0 / f64::from(both.width)).min(2.2)))
        })
        .collect()
}

/// How alike two pictures of a formula are, 0 to 1; the size of the ink does not matter.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
#[allow(clippy::many_single_char_names)] // pictures: width, x, y and their parts
fn alike(a: &Gray, b: &Gray) -> f64 {
    const H: usize = 64;
    let ink = |g: &Gray| {
        let g = trim(g, 0);
        let w = ((f64::from(g.width) * H as f64 / f64::from(g.height)).round() as usize).max(8);
        let whole = [0, 0, g.width.cast_signed(), g.height.cast_signed()];
        let v: Vec<f32> = ink_resized(&g, whole, w, H)
            .iter()
            .map(|x| x / 255.0)
            .collect();
        (v, w)
    };
    let ((a, wa), (b, wb)) = (ink(a), ink(b));
    let step = wb as f64 / wa as f64;
    let stretched: Vec<f32> = (0..H * wa)
        .map(|i| {
            let (y, x) = (i / wa, i % wa);
            let at = ((x as f64 + 0.5) * step - 0.5).clamp(0.0, (wb - 1) as f64);
            let (l, f) = (at.floor() as usize, at.fract() as f32);
            b[y * wb + l] * (1.0 - f) + b[y * wb + (l + 1).min(wb - 1)] * f
        })
        .collect();
    let (a, b) = (blur(&a, wa, H, 1.6), blur(&stretched, wa, H, 1.6));
    let dot = |x: &[f32], y: &[f32]| -> f64 {
        x.iter()
            .zip(y)
            .map(|(p, q)| f64::from(*p) * f64::from(*q))
            .sum()
    };
    let size = (dot(&a, &a) * dot(&b, &b)).sqrt().max(1e-9);
    dot(&a, &b) / size * wa.min(wb) as f64 / wa.max(wb) as f64
}

/// One question to the model; an empty answer is asked for once more.
fn ask(seer: &dyn Seer, system: &str, parts: &[Part]) -> Result<String, String> {
    for _ in 0..2 {
        let said = seer.ask(system, parts)?;
        if !said.trim().is_empty() {
            return Ok(said);
        }
    }
    Err("the model gave an empty answer".into())
}

fn text(s: impl Into<String>) -> Part {
    Part::Text(s.into())
}

/// Everything that stays the same during the work.
struct Desk<'a> {
    print: &'a Print,
    /// The print without blank edges, and as it is sent.
    crop: Gray,
    whole: Part,
    by: &'a (dyn Drawer + Sync),
    seer: &'a dyn Seer,
}

/// Our LaTeX, drawn, and how it stands to the PDF.
struct State {
    drawn: Drawn,
    /// The drawing without blank edges.
    picture: Gray,
    good: bool,
    far: i32,
    missing: Bag,
    extra: Bag,
    accents: super::signs::Accents,
    levels: Vec<(char, [i32; 3], [i32; 3])>,
}

impl<'a> Desk<'a> {
    fn new(print: &'a Print, by: &'a (dyn Drawer + Sync), seer: &'a dyn Seer) -> Self {
        let crop = trim(&print.picture, 6);
        let sent = if crop.width < 1000 {
            scaled(&crop, 1.4)
        } else {
            crop.clone()
        };
        Desk {
            print,
            whole: Part::Picture(at_most(&sent, WIDE)),
            crop,
            by,
            seer,
        }
    }

    fn state(&self, latex: &str) -> Option<State> {
        let drawn = self.by.draw(latex)?;
        let m = &drawn.signs;
        let good = self.print.signs.good(m);
        let (missing, extra) = self.print.signs.diff(m);
        Some(State {
            far: self.far(m),
            good,
            missing,
            extra,
            accents: accents(m),
            levels: if good {
                levels::off(self.print.levels.as_ref(), &levels::ours(m))
            } else {
                Vec::new()
            },
            picture: trim(&drawn.picture, 6),
            drawn,
        })
    }

    fn far(&self, m: &Node) -> i32 {
        if self.print.signs.good(m) {
            self.print.far(m)
        } else {
            self.print.signs.far(m)
        }
    }

    /// With single brackets if that is what it takes to draw it.
    fn drawable(&self, latex: String) -> (String, bool) {
        if self.by.signs(&latex).is_some() {
            return (latex, true);
        }
        let single = halves(&latex);
        if single != latex && self.by.signs(&single).is_some() {
            (single, true)
        } else {
            (latex, false)
        }
    }

    fn undotted(&self, latex: &str) -> String {
        self.by.draw(latex).map_or_else(
            || latex.to_string(),
            |d| undot(latex, &d, &self.print.signs, &self.print.text, self.by),
        )
    }

    /// The print copied without our LaTeX (or with a bad draft).
    fn write(&self, draft: &str) -> Result<String, String> {
        let (mut draft, mut refused) = (draft.to_string(), false);
        for _ in 0..3 {
            let mut parts = vec![text("The printed formula:"), self.whole.clone()];
            if !draft.is_empty() {
                let d: String = draft.chars().take(1500).collect();
                parts.push(text(format!("A bad draft, for its right parts only:\n{d}")));
            }
            if refused {
                parts.push(text("The renderer refused the last try."));
            }
            let new = fenced(&ask(self.seer, &write_out(), &parts)?);
            if self.by.signs(&new).is_some() {
                return Ok(new);
            }
            (draft, refused) = (new, true);
        }
        Ok(draft)
    }

    /// Print and drawing, side by side.
    fn pictures(&self, s: &State) -> Vec<Part> {
        let (c, p) = (&self.crop, &s.picture);
        let shape = |g: &Gray| f64::from(g.width) / f64::from(g.height);
        let ratio = shape(c) / shape(p);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 1 to 4
        let n = ((f64::from(c.width) / 600.0)
            .round_ties_even()
            .clamp(1.0, 4.0)) as u32;
        let mut parts = vec![text("The printed formula:"), self.whole.clone()];
        if ratio > 0.85 && ratio < 1.18 {
            parts.push(text("Part by part, each time the printed one above the grey line and our LaTeX, drawn, below it:"));
            parts.extend(over_each_other(c, p, n));
        } else {
            parts.push(text("Our LaTeX, drawn:"));
            parts.push(Part::Picture(at_most(p, WIDE)));
            if n > 1 {
                parts.push(text("The printed formula enlarged, part by part:"));
                parts.extend((0..n).map(|i| {
                    let (x0, x1) = share(c.width, i, n, 20.0);
                    Part::Picture(scaled(&columns(c, x0, x1), 1.6))
                }));
            }
        }
        parts
    }

    /// What the characters of the PDF say of our LaTeX.
    fn counted(&self, s: &State) -> Vec<Part> {
        let pdf = printed_accents(&self.print.text);
        let mut parts = Vec::new();
        if self.print.signs.n >= 8 {
            let chars: String = self.print.text.chars().take(700).collect();
            parts.push(text(format!("The characters the PDF holds for the printed formula (the order may be mixed, a few may be wrong or missing; long arrows and signs such as \\cong or \\neq may lie there in pieces like =⇒, −→, ∼=; big signs such as an integral, a sum or a product may lie there as letters like Z, X, P, Y or Q): {chars}")));
        }
        if !s.missing.is_empty() || !s.extra.is_empty() {
            parts.push(text(format!("Counted: in the PDF but not in ours: {}. In ours but not in the PDF: {}. Look at these places first; the picture decides.", say(&s.missing), say(&s.extra))));
        }
        if !s.levels.is_empty() {
            parts.push(text(format!("By the size of its characters in the PDF these signs stand at another level than in our LaTeX (small = index or exponent, smallest = index of an index): {}. Look which signs belong up, down or on the line.", say_levels(&s.levels))));
        }
        if s.accents != pdf {
            parts.push(text(format!("Accents counted in the PDF: {}; in ours: {}. (The dot that belongs to the letters i and j is not an accent.)", say(&pdf), say(&s.accents))));
        }
        parts
    }

    /// Which of two versions is printed? True for the other one.
    fn other_is_better(&self, ours: &State, other: &State) -> Result<bool, String> {
        let said = ask(
            self.seer,
            &which(),
            &[
                text("The printed formula:"),
                self.whole.clone(),
                text(format!(
                    "A and B part here (A is called ours, B second reader):\n{}",
                    partings(&loose(&ours.drawn.signs), &loose(&other.drawn.signs))
                )),
                text("A, drawn:"),
                Part::Picture(at_most(&ours.picture, WIDE)),
                text("B, drawn:"),
                Part::Picture(at_most(&other.picture, WIDE)),
            ],
        )?;
        Ok(said.trim_start().starts_with(['B', 'b']))
    }

    /// Our LaTeX with the edits in it, those that were used, and a note on the others. Nothing when
    /// it can no longer be drawn.
    fn with_edits(&self, latex: &str, all: &[(String, String)]) -> Changed {
        let (mut new, mut bad) = put(latex, all);
        bad.retain(|(piece, _)| {
            let Some(place) = near(&new, piece) else {
                return true;
            };
            let to = all.iter().find(|e| e.0 == *piece).map(|e| e.1.clone());
            new = put(&new, &[(place, to.unwrap_or_default())]).0;
            false
        });
        let (new, fine) = self.drawable(new);
        if fine {
            return Changed {
                latex: Some(new),
                used: all.to_vec(),
                bad,
                note: String::new(),
            };
        }
        // One of them may have broken it: each on its own.
        let mut now = latex.to_string();
        let mut used = Vec::new();
        if all.len() > 1 {
            for e in all {
                let (next, fine) = self.drawable(put(&now, std::slice::from_ref(e)).0);
                if fine && next != now {
                    now = next;
                    used.push(e.clone());
                }
            }
        }
        let list = |e: &[&(String, String)], by: &str| {
            e.iter()
                .map(|(a, b)| format!("{a} -> {b}"))
                .collect::<Vec<_>>()
                .join(by)
        };
        if used.is_empty() {
            return Changed {
                latex: None,
                used,
                bad,
                note: format!(
                    "Your last changes could not be drawn, so they were not used:\n{}",
                    list(&all.iter().collect::<Vec<_>>(), "\n")
                ),
            };
        }
        let unused: Vec<_> = all.iter().filter(|e| !used.contains(e)).collect();
        Changed {
            note: format!(
                "These changes could not be drawn and were left out: {}",
                list(&unused, "; ")
            ),
            latex: Some(now),
            used,
            bad,
        }
    }
}

struct Changed {
    latex: Option<String>,
    used: Vec<(String, String)>,
    bad: Vec<(String, usize)>,
    note: String,
}

/// Compare `first` with the print and correct it in small steps.
///
/// # Errors
/// The model could not be asked.
#[allow(clippy::too_many_lines, clippy::many_single_char_names)] // one loop, as it was measured
pub fn correct(
    print: &Print,
    first: &str,
    by: &(dyn Drawer + Sync),
    seer: &dyn Seer,
) -> Result<Corrected, String> {
    let desk = &Desk::new(print, by, seer);
    let pdf_accents = printed_accents(&print.text);
    let system = fix();
    std::thread::scope(|threads| {
        type Job<'s> = Option<ScopedJoinHandle<'s, Result<String, String>>>;
        let read_alone = || threads.spawn(|| desk.write(""));
        let done = |job: ScopedJoinHandle<'_, Result<String, String>>| {
            job.join()
                .unwrap_or_else(|_| Err("the second reader broke off".into()))
        };
        let mut job: Job<'_> = Some(read_alone());
        let mut cur = if by.signs(first).is_some() {
            tidy(first, by)
        } else {
            first.to_string()
        };
        // A first reading that is of no use is replaced by what the model writes.
        let usable = desk.state(&cur).is_some_and(|s| {
            if print.signs.n >= 8 {
                print.signs.over(&s.drawn.signs) >= 0.5
            } else {
                alike(&desk.crop, &s.picture) >= 0.35
            }
        });
        if !usable && let Some(j) = job.take() {
            let written = done(j)?;
            if by.signs(&written).is_some() || by.signs(&cur).is_none() {
                cur = written;
            }
            job = Some(read_alone());
        }
        let mut end = End::Limit;
        // The LaTeX the model last called the same as the print.
        let mut same: Option<String> = None;
        // The second reader's LaTeX, and its signs when it can be drawn.
        let mut second = String::new();
        let mut witness: Option<String> = None;
        let (mut told, mut moved, mut shown) = (false, false, false);
        let (mut sames, mut misses) = (0, 0);
        let mut note = String::new();
        let mut visited: HashMap<String, usize> = HashMap::new();
        let mut held_back: HashSet<String> = HashSet::new();
        let mut rounds: Vec<(String, i32)> = Vec::new();
        for round in 0..MOST {
            cur = desk.undotted(&cur);
            let Some(s) = desk.state(&cur) else {
                end = End::NotDrawable;
                break;
            };
            let m = &s.drawn.signs;
            let (key, signs) = (strict(m), loose(m));
            rounds.push((cur.clone(), s.far));
            let letters =
                !plain_letters(&s.missing).is_empty() && !plain_letters(&s.extra).is_empty();
            let clean = s.good
                && s.missing.is_empty()
                && s.extra.is_empty()
                && s.levels.is_empty()
                && s.accents == pdf_accents;
            let alarm = s.good && (!s.levels.is_empty() || letters) && !told;
            if witness.as_ref() == Some(&signs) && !alarm {
                end = End::Agreed;
                break;
            }
            if moved && let Some(&since) = visited.get(&key) {
                // Back where it was: the better of the two states.
                let other = rounds[since..round]
                    .iter()
                    .filter(|r| r.0 != cur)
                    .min_by_key(|r| r.1)
                    .cloned();
                if let Some((latex, far)) = other
                    && let Some(o) = desk.state(&latex)
                    && strict(&o.drawn.signs) != key
                {
                    let take = if s.good && far != s.far {
                        far < s.far
                    } else {
                        desk.other_is_better(&s, &o)?
                    };
                    if take {
                        cur = latex;
                    }
                }
                end = End::Circle;
                break;
            }
            visited.entry(key.clone()).or_insert(round);
            moved = false;
            let mut parts = desk.pictures(&s);
            if s.good {
                parts.extend(desk.counted(&s));
                told |= !s.levels.is_empty() || (!s.missing.is_empty() && !s.extra.is_empty());
            }
            if let Some(w) = witness.as_ref().filter(|_| !shown) {
                parts.push(text(format!("A second reader copied the print on his own, without seeing our LaTeX. Where the two readings part (letter styles left out, ^ and _ mark upper and lower signs):\n{}\nSettle each place by the print: ours may be right, his may be right, or neither.", partings(&signs, w))));
                shown = true;
            }
            if !note.is_empty() {
                parts.push(text(std::mem::take(&mut note)));
            }
            parts.push(text(format!("Our LaTeX:\n{cur}")));
            let said = ask(seer, &system, &parts)?;
            let wanted = edits(&said);
            same = says_same(&said).then(|| cur.clone());
            if let Some(j) = job.take() {
                second = done(j)?;
                if by.signs(&second).is_some() {
                    second = desk.undotted(&second);
                    witness = by.signs(&second).map(|m| loose(&m));
                }
            }
            if usable && witness.as_ref() == Some(&signs) && !alarm {
                // Two independent readings against one doubt.
                end = End::Agreed;
                break;
            }
            if !wanted.is_empty() {
                let c = desk.with_edits(&cur, &wanted);
                note = c.note;
                let new = c.latex.and_then(|l| desk.state(&l).map(|n| (l, n)));
                let mut only_style = false;
                match new {
                    None => {
                        misses += 1;
                        shown = false;
                    }
                    Some((l, _)) if l == cur => {
                        misses += 1;
                        let list: Vec<String> = c
                            .bad
                            .iter()
                            .map(|(a, n)| match n {
                                0 => format!("{a} (not found)"),
                                n => format!("{a} (occurs {n} times: {})", places(&cur, a)),
                            })
                            .collect();
                        note = format!(
                            "These pieces could not be placed: {}. Copy the piece exactly from our LaTeX, longer or shorter.",
                            list.join("; ")
                        );
                    }
                    Some((l, n)) if strict(&n.drawn.signs) == key => {
                        cur = l;
                        only_style = true;
                    }
                    Some((l, n)) => {
                        let nm = &n.drawn.signs;
                        let far = if s.good {
                            print.far(nm)
                        } else {
                            print.signs.far(nm)
                        };
                        let before = if s.good {
                            print.far(m)
                        } else {
                            print.signs.far(m)
                        };
                        let gone_signs = minus(&n.missing, &s.missing);
                        let added = minus(&n.extra, &s.extra);
                        let list = c
                            .used
                            .iter()
                            .map(|(a, b)| format!("{a}  ->  {b}"))
                            .collect::<Vec<_>>()
                            .join("\n");
                        let (lost_letters, new_letters) =
                            (plain_letters(&gone_signs), plain_letters(&added));
                        let nkey = strict(nm);
                        let from_second = |w: &String| apart(&loose(nm), w) > apart(&signs, w);
                        let against_second = witness.as_ref().is_some_and(from_second);
                        let less_alike =
                            || alike(&desk.crop, &n.picture) < alike(&desk.crop, &s.picture) - 0.02;
                        if s.good
                            && far > before
                            && !lost_letters.is_empty()
                            && !new_letters.is_empty()
                        {
                            // It swaps a letter the PDF holds for one it does not: never.
                            let once = |b: &Bag| {
                                b.keys()
                                    .map(ToString::to_string)
                                    .collect::<Vec<_>>()
                                    .join(" ")
                            };
                            note = format!(
                                "The PDF holds {} and not {}, so this change is not allowed:\n{list}\nIf the other changes in it are right, give only those; if nothing else differs, answer SAME.",
                                once(&lost_letters),
                                once(&new_letters)
                            );
                            misses += 1;
                        } else if !held_back.contains(&nkey)
                            && ((s.good && far > before)
                                || (far >= before && (against_second || less_alike())))
                        {
                            held_back.insert(nkey);
                            let why = if s.good && far > before {
                                let gone = if gone_signs.is_empty() {
                                    String::new()
                                } else {
                                    format!(
                                        ", and holds these, which would be lost: {}",
                                        say(&gone_signs)
                                    )
                                };
                                format!("the PDF does not hold these signs: {}{gone}", say(&added))
                            } else if against_second {
                                "the second reader, on his own, read it as we had it".into()
                            } else {
                                "the drawing became less like the print".into()
                            };
                            note = format!(
                                "Your last changes were held back, because {why}. The changes were:\n{list}\nLook again. Repeat a change only if the print clearly shows it."
                            );
                        } else {
                            cur = l;
                            sames = 0;
                            moved = true;
                            continue;
                        }
                    }
                }
                if !only_style {
                    if misses >= 3 {
                        end = End::Stuck;
                        break;
                    }
                    continue;
                }
            }
            let now = by.signs(&cur).map(|m| loose(&m));
            sames += 1;
            if witness.is_some() && now == witness && (told || !alarm) {
                end = End::Agreed;
                break;
            }
            let open = witness.is_some() && !shown;
            if clean && !open {
                end = End::Counted;
                break;
            }
            if open {
                continue;
            }
            if sames >= 2 || (witness.is_some() && shown) {
                end = End::Same;
                break;
            }
            note = "An earlier look found no difference. Check once more on your own: accents and lines that only one of the two has; how far a line reaches; what stands under or beside a sum, product or limit; towers of indices; brackets.".into();
        }
        // Ours was of no use or could not be mended: the reading nearer to the PDF.
        if !second.is_empty()
            && (!usable || matches!(end, End::Stuck | End::Limit))
            && let (Some(a), Some(b)) = (desk.state(&second), desk.state(&cur))
            && loose(&a.drawn.signs) != loose(&b.drawn.signs)
        {
            let far = |s: &State| {
                print.signs.far(&s.drawn.signs)
                    + accents_off(&s.accents, &pdf_accents)
                    + levels::far(print.levels.as_ref(), &levels::ours(&s.drawn.signs))
            };
            if (a.good && far(&a) < far(&b))
                || (end == End::Stuck
                    && !a.good
                    && alike(&desk.crop, &a.picture) > alike(&desk.crop, &b.picture))
            {
                cur = second;
                end = End::SecondReader;
            }
        }
        Ok(Corrected {
            same: same.as_ref() == Some(&cur),
            latex: cur,
            end,
        })
    })
}

/// Look once more at the print and at LaTeX that was corrected and not looked at since: does the
/// model see no difference?
///
/// # Errors
/// The model could not be asked.
pub fn looked_again(
    print: &Print,
    latex: &str,
    by: &(dyn Drawer + Sync),
    seer: &dyn Seer,
) -> Result<bool, String> {
    let desk = Desk::new(print, by, seer);
    let Some(s) = desk.state(latex) else {
        return Ok(false);
    };
    let mut parts = desk.pictures(&s);
    if s.good {
        parts.extend(desk.counted(&s));
    }
    parts.push(text(format!("Our LaTeX:\n{latex}")));
    Ok(says_same(&ask(seer, &fix(), &parts)?))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::super::rule::Printed;
    use super::*;

    /// Draws letters with spaces between them: a bar per sign.
    struct Bars;
    impl Drawer for Bars {
        fn signs(&self, latex: &str) -> Option<Node> {
            if latex.contains("\\bad") || latex.trim().is_empty() {
                return None;
            }
            let parts: Vec<_> = latex.split_whitespace().collect();
            let k = if parts.is_empty() {
                String::new()
            } else {
                format!("<mi>{}</mi>", parts.join("</mi><mi>"))
            };
            super::super::tree::read(&format!("<math><mrow>{k}</mrow></math>"))
        }
        fn draw(&self, latex: &str) -> Option<Drawn> {
            Some(Drawn {
                signs: self.signs(latex)?,
                picture: bars(latex.split_whitespace().count()),
            })
        }
    }

    fn bars(n: usize) -> Gray {
        let w = 20 * n + 10;
        let mut data = vec![255u8; w * 40];
        for y in 8..32 {
            for i in 0..n {
                data[y * w + 10 + 20 * i..y * w + 20 + 20 * i].fill(0);
            }
        }
        Gray {
            width: u32::try_from(w).unwrap_or(0),
            height: 40,
            data,
        }
    }

    fn print(text: &str) -> Print {
        let chars: Vec<Printed> = text
            .chars()
            .map(|sign| Printed {
                sign,
                size: 10.0,
                font: "CMMI10".into(),
                rect: None,
            })
            .collect();
        Print::new(bars(chars.len()), chars)
    }

    /// The second reader says `alone`; the proofreader says one of `said` after the other.
    struct Script {
        alone: Result<&'static str, String>,
        said: Mutex<Vec<&'static str>>,
        asked: Mutex<Vec<String>>,
    }
    impl Seer for Script {
        fn ask(&self, system: &str, parts: &[Part]) -> Result<String, String> {
            if system.starts_with("You copy") {
                return self.alone.clone().map(|l| format!("```latex\n{l}\n```"));
            }
            let words: Vec<String> = parts
                .iter()
                .filter_map(|p| match p {
                    Part::Text(t) => Some(t.clone()),
                    Part::Picture(_) => None,
                })
                .collect();
            self.asked.lock().unwrap().push(words.join("\n"));
            let mut said = self.said.lock().unwrap();
            Ok(if said.is_empty() {
                "SAME"
            } else {
                said.remove(0)
            }
            .into())
        }
    }
    fn script(alone: &'static str, said: &[&'static str]) -> Script {
        Script {
            alone: Ok(alone),
            said: Mutex::new(said.to_vec()),
            asked: Mutex::default(),
        }
    }

    #[test]
    fn a_wrong_letter_is_mended_with_one_small_edit() {
        let s = script("a b c d e f g h", &["<<<<\nf g k\n====\nf g h\n>>>>"]);
        let r = correct(&print("abcdefgh"), "a b c d e f g k", &Bars, &s).unwrap();
        assert_eq!((r.latex.as_str(), r.end), ("a b c d e f g h", End::Agreed));
        assert!(s.asked.lock().unwrap()[0].contains("in the PDF but not in ours: h"));
    }

    #[test]
    fn a_letter_the_pdf_holds_is_never_given_up() {
        let swap = "<<<<\ng h\n====\ng k\n>>>>";
        let s = script("a b c d e f g k", &[swap, swap, swap, swap]);
        let r = correct(&print("abcdefgh"), "a b c d e f g h", &Bars, &s).unwrap();
        assert_eq!((r.latex.as_str(), r.end), ("a b c d e f g h", End::Stuck));
        assert!(s.asked.lock().unwrap()[1].contains("not allowed"));
    }

    #[test]
    fn a_useless_first_reading_is_written_anew() {
        let s = script("a b c d e f g h", &[]);
        let r = correct(&print("abcdefgh"), "\\bad", &Bars, &s).unwrap();
        assert_eq!(r.latex, "a b c d e f g h");
    }

    #[test]
    fn a_model_that_cannot_be_asked_changes_nothing() {
        let s = Script {
            alone: Err("no route".into()),
            ..script("", &[])
        };
        assert!(correct(&print("abcdefgh"), "a b c d e f g k", &Bars, &s).is_err());
    }

    #[test]
    fn edits_find_their_place() {
        let e = |a: &str, b: &str| vec![(a.to_string(), b.to_string())];
        assert_eq!(put("\\alpha x + y", &e("x +", "z -")).0, "\\alpha z - y");
        assert_eq!(put("a \\cdot b", &e("\\cdot b", "\\times")).0, "a \\times");
        assert_eq!(put("2 b", &e("2 ", "\\beta")).0, "\\beta b");
        assert_eq!(put("x_{ 1 } y", &e("x_{1}", "x_{2}")).0, "x_{2} y");
        assert_eq!(put("x + x", &e("x", "y")).1, [("x".to_string(), 2)]);
        assert_eq!(
            near("a + \\frac{ b }{ c } - d", "\\frac{b}{e}").as_deref(),
            Some("\\frac{ b }{ c }")
        );
        assert_eq!(fenced("```latex\n\\[ x \\]\n```"), "x");
    }
}
