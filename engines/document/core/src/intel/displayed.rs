//! Displayed equations from a page's text alone, and their printed numbers.
//!
//! A displayed equation stands apart from the text of its column: its lines do not start where
//! the column starts, share no row with words, and read as signs, not as a sentence. That holds
//! with a number and without one, so both are found; one without a number must also hold a
//! relation (`=`, `≤`, `→` …), since a lone name or value in the middle of a column is not an
//! equation.
//!
//! The number may stand at either edge of the column: `(7)`, `(4.2b)`, `(A.1)`, `(S3)`.

use std::sync::LazyLock;

use ep_document_contract::PageText;
use ep_types::PageRect;
use regex::Regex;

static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\(((?:[A-Z]{1,2}[.\-]?)?\d{1,3}(?:[.\-–]\d{1,3}){0,2}[a-z]?[′'*]?)\)$")
        .unwrap_or_else(|_| unreachable!())
});
static PROSE_REF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(see|in|from|of|by|and|eqs?\.?|equations?|using|with)\s*\(\d")
        .unwrap_or_else(|_| unreachable!())
});

/// A call in a program with an argument given by its name: "round(x = a, digits = 4)".
static CALL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[a-z]{3,}\(.*, ?\w{3,} = ").unwrap_or_else(|_| unreachable!()));

/// Words of a listing of steps.
static STEPS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(do|end (for|if|while)|return)\s*;?\s*$|\b(do|end (for|if|while))\b|\b(require|ensure|input|output):")
        .unwrap_or_else(|_| unreachable!())
});

/// Whether the text of a box is an algorithm, not an equation.
pub(super) fn listing(t: &str) -> bool {
    STEPS.is_match(t)
}

/// Names set upright in formulas: they are not words of a sentence.
const NAMES: [&str; 44] = [
    "exp", "log", "sin", "cos", "tan", "sinh", "cosh", "tanh", "cot", "sec", "arcsin", "arccos",
    "arctan", "max", "min", "sup", "inf", "lim", "limsup", "liminf", "arg", "argmax", "argmin",
    "det", "dim", "ker", "deg", "gcd", "rank", "diag", "sign", "sgn", "var", "cov", "tr", "div",
    "curl", "grad", "const", "erf", "mod", "ln", "id", "pr",
];

/// The printed number alone: "7" of "(7)", "A.1" of "(A.1)".
pub(super) fn number(token: &str) -> Option<String> {
    NUMBER.captures(token).map(|c| c[1].to_string())
}

fn overlap(a0: f32, a1: f32, b0: f32, b1: f32) -> f32 {
    (a1.min(b1) - a0.max(b0)).max(0.0)
}

fn middle(r: &PageRect) -> (f32, f32) {
    (f32::midpoint(r.x0, r.x1), f32::midpoint(r.y0, r.y1))
}

/// A stretch of a line without a wide gap.
#[derive(Clone, Debug)]
pub(super) struct Piece {
    pub(super) text: String,
    pub(super) rect: PageRect,
}

/// The lines of a page cut at their wide gaps: a formula and its number, or the text of two
/// columns, may be one line of the PDF. All of them: a lone "1" taken for the number of the page
/// may be the top of a fraction.
pub(super) fn pieces(pt: &PageText) -> Vec<Piece> {
    let chars: Vec<char> = pt.text.chars().collect();
    let mut out = Vec::new();
    let mut read = vec![false; chars.len()];
    for l in &super::lines(pt) {
        let gap = 1.3 * l.height().clamp(6.0, 14.0);
        let from = l.start as usize;
        let to = (l.end as usize).min(chars.len()).min(pt.boxes.len());
        let mut now: Vec<(char, Option<PageRect>)> = Vec::new();
        let mut edge: Option<PageRect> = None;
        for i in from..to {
            read[i] = true;
            let rect = pt.boxes[i]
                .filter(|_| !chars[i].is_whitespace())
                .map(|b| PageRect {
                    page: l.page,
                    x0: b[0],
                    y0: b[1],
                    x1: b[2],
                    y1: b[3],
                });
            if let Some(r) = rect {
                if edge.is_some_and(|e| r.x0 - e.x1 >= gap || e.x0 - r.x1 >= gap) {
                    cut_number(&std::mem::take(&mut now), &mut out);
                    edge = None;
                }
                edge = Some(edge.map_or(r, |e| e.union(&r)));
            }
            now.push((if rect.is_some() { chars[i] } else { ' ' }, rect));
        }
        cut_number(&now, &mut out);
    }
    // Big brackets are often control characters or spaces to the PDF, so they stand in no line.
    // A space much taller than a line is one of them.
    let tall = 1.8 * super::body_height(&[super::lines(pt)]).max(6.0);
    for (i, b) in pt.boxes.iter().enumerate().take(chars.len()) {
        if let Some(b) = b
            && b[2] - b[0] > 1.0
            && (chars[i].is_whitespace() && b[3] - b[1] > tall
                || !read[i] && chars[i].is_control() && b[3] - b[1] > 1.0)
        {
            out.push(Piece {
                text: String::new(),
                rect: PageRect {
                    page: pt.page,
                    x0: b[0],
                    y0: b[1],
                    x1: b[2],
                    y1: b[3],
                },
            });
        }
    }
    out
}

fn piece(of: &[(char, Option<PageRect>)]) -> Option<Piece> {
    let rect = of
        .iter()
        .filter_map(|(_, r)| *r)
        .reduce(|a, b| a.union(&b))?;
    let text = ep_text::squash(&of.iter().map(|(c, _)| *c).collect::<String>());
    Some(Piece { text, rect })
}

/// Keeps a stretch; a number that stands close behind or before its formula is a piece of its
/// own ("x = y (7)"), one in a sentence is not.
fn cut_number(of: &[(char, Option<PageRect>)], out: &mut Vec<Piece>) {
    let end = of
        .iter()
        .rposition(|(_, r)| r.is_some())
        .map_or(0, |i| i + 1);
    let of = &of[..end];
    let space = |(c, _): &(char, Option<PageRect>)| *c == ' ';
    let ways = [
        of.iter().rposition(space).map(|i| (i + 1, false)),
        of.iter()
            .skip_while(|c| space(c))
            .position(space)
            .map(|i| (i, true)),
    ];
    for (at, first) in ways.into_iter().flatten() {
        let (Some(a), Some(b)) = (piece(&of[..at]), piece(&of[at..])) else {
            continue;
        };
        let (token, rest) = if first { (&a, &b) } else { (&b, &a) };
        if number(&token.text).is_some() && !prose(&rest.text) {
            out.extend([a, b]);
            return;
        }
    }
    out.extend(piece(of));
}

/// A column of text: its left and right edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Column {
    x0: f32,
    x1: f32,
}

/// The columns of a page, from its long lines, narrow ones first.
pub(super) fn columns(all: &[Piece]) -> Vec<Column> {
    let body: Vec<&Piece> = all.iter().filter(|p| words(&p.text) >= 5).collect();
    let mut found: Vec<Vec<&Piece>> = Vec::new();
    for p in &body {
        // Lines of one column lie over each other for most of the longer one.
        let same = found.iter_mut().find(|c| {
            c.iter().any(|q| {
                overlap(p.rect.x0, p.rect.x1, q.rect.x0, q.rect.x1)
                    > 0.7 * p.rect.width().max(q.rect.width())
            })
        });
        match same {
            Some(c) => c.push(p),
            None => found.push(vec![p]),
        }
    }
    let most = found.iter().map(Vec::len).max().unwrap_or(0);
    let edges: Vec<Column> = found
        .iter()
        .filter(|c| c.len() * 6 >= most && (c.len() > 1 || most == 1))
        .map(|c| {
            // The edge most lines share, not the outermost: a hanging sign is no edge.
            let mut left: Vec<f32> = c.iter().map(|p| p.rect.x0).collect();
            let mut right: Vec<f32> = c.iter().map(|p| p.rect.x1).collect();
            left.sort_by(f32::total_cmp);
            right.sort_by(f32::total_cmp);
            Column {
                x0: left[left.len() / 8],
                x1: right[right.len() - 1 - right.len() / 8],
            }
        })
        .collect();
    // Short lines make no column of their own: a wider one starts where they start (or a little
    // before) and does not reach into a column beside them.
    let part_of = |a: &Column, b: &Column| {
        a != b
            && b.x1 - b.x0 > a.x1 - a.x0
            && a.x0 > b.x0 - 6.0
            && a.x1 < b.x1 + 6.0
            && !edges.iter().any(|o| {
                (o.x0 > a.x1 - 2.0 && o.x0 < b.x1 - 10.0)
                    || (o.x1 < a.x0 + 2.0 && o.x1 > b.x0 + 10.0)
            })
    };
    let mut out: Vec<Column> = edges
        .iter()
        .filter(|a| !edges.iter().any(|b| part_of(a, b)))
        .copied()
        .collect();
    out.sort_by(|a, b| (a.x1 - a.x0).total_cmp(&(b.x1 - b.x0)));
    out
}

/// The narrowest column a box lies in.
fn column_of(cols: &[Column], r: &PageRect) -> Option<usize> {
    let (x, _) = middle(r);
    cols.iter()
        .position(|c| r.x0 > c.x0 - 8.0 && r.x1 < c.x1 + 8.0)
        .or_else(|| cols.iter().position(|c| x > c.x0 && x < c.x1))
}

/// Words of a sentence in a text: three letters and more, not the name of a function.
fn words(t: &str) -> usize {
    t.split_whitespace()
        .map(|w| w.trim_matches(|c: char| matches!(c, ',' | '.' | ';' | ':' | '(' | ')')))
        .filter(|w| {
            w.chars().count() >= 3
                && w.chars()
                    .all(|c| c.is_alphabetic() && !math_letter(c) || c == '-')
                && !NAMES.contains(&w.to_lowercase().as_str())
        })
        .count()
}

/// Letters of the mathematical alphabets and Greek ones.
fn math_letter(c: char) -> bool {
    ('\u{1d400}'..='\u{1d7ff}').contains(&c) || ('\u{370}'..='\u{3ff}').contains(&c)
}

fn relation(c: char) -> bool {
    matches!(
        c,
        '=' | '<'
            | '>'
            | '≤'
            | '≥'
            | '≈'
            | '≠'
            | '≡'
            | '∼'
            | '≃'
            | '≅'
            | '∝'
            | '→'
            | '←'
            | '↔'
            | '⇒'
            | '⇔'
            | '↦'
            | '∈'
            | '⊂'
            | '⊆'
            | '≪'
            | '≫'
            | '≜'
            | '≔'
            | '⩽'
            | '⩾'
            | '≲'
            | '≳'
    )
}

/// Whether text reads like a sentence (prose that merely ends in "(3)").
pub(super) fn prose(t: &str) -> bool {
    words(t) >= 4 || PROSE_REF.is_match(t)
}

/// A sentence may be one short line: it starts with a word and no sign follows it.
fn starts_as_text(t: &str) -> bool {
    let mut tokens = t.split_whitespace();
    let Some(first) = tokens.next() else {
        return false;
    };
    let bare = first.trim_end_matches([',', '.', ':', ';']);
    if matches!(first, "•" | "–" | "—" | "·" | "*") {
        return true;
    }
    let word = bare.chars().count() >= 2
        && bare.chars().all(|c| c.is_alphabetic() && !math_letter(c))
        && !NAMES.contains(&bare.to_lowercase().as_str());
    let sign_next = tokens
        .next()
        .and_then(|n| n.chars().next())
        .is_some_and(|c| relation(c) || matches!(c, '(' | ':' | '−' | '+' | '·' | '×'));
    word && !(sign_next && bare == first)
}

/// One displayed equation.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Displayed {
    /// The equation with its number.
    pub(super) rect: PageRect,
    pub(super) number: Option<String>,
}

/// The displayed equations of a page. `taken` are boxes of tables, figures and captions:
/// an equation in them must have a number of its own.
pub(super) fn equations(pt: &PageText, taken: &[PageRect]) -> Vec<Displayed> {
    let all = pieces(pt);
    let cols = columns(&all);
    let height = {
        let mut h: Vec<f32> = all
            .iter()
            .filter(|p| words(&p.text) >= 3)
            .map(|p| p.rect.height())
            .collect();
        h.sort_by(f32::total_cmp);
        h.get(h.len() / 2).copied().unwrap_or(10.0)
    };
    let mut out = Vec::new();
    for (k, col) in cols.iter().enumerate() {
        let mine: Vec<&Piece> = all
            .iter()
            .filter(|p| column_of(&cols, &p.rect) == Some(k))
            .collect();
        out.extend(in_column(&mine, *col, height, taken));
    }
    out
}

/// A part of a block: a piece of the formula, or a printed number.
#[derive(Clone)]
struct Part<'a> {
    text: &'a str,
    rect: PageRect,
    number: Option<String>,
}

fn in_column(mine: &[&Piece], col: Column, height: f32, taken: &[PageRect]) -> Vec<Displayed> {
    let width = col.x1 - col.x0;
    let at_left = |r: &PageRect| r.x0 < col.x0 + 4.0;
    // Numbers at an edge of the column.
    let is_number = |p: &Piece| {
        number(&p.text).filter(|_| {
            p.rect.x1 > col.x1 - 0.08 * width
                || at_left(&p.rect) && p.rect.x1 < col.x0 + 0.2 * width
        })
    };
    let numbers: Vec<PageRect> = mine
        .iter()
        .filter(|p| is_number(p).is_some())
        .map(|p| p.rect)
        .collect();
    let wide = wide_formulas(mine, col, &numbers, height);
    let mut text: Vec<bool> = mine
        .iter()
        .zip(&wide)
        .map(|(p, wide)| {
            is_number(p).is_none()
                && !wide
                && (prose(&p.text)
                    || at_left(&p.rect)
                    || p.rect.x0 < col.x0 + 0.12 * width && starts_as_text(&p.text))
        })
        .collect();
    // A row of text takes along what stands in it: formulas and scripts between its words.
    loop {
        let mut grew = false;
        for i in 0..mine.len() {
            if text[i] || wide[i] {
                continue;
            }
            let r = &mine[i].rect;
            let joins = mine
                .iter()
                .zip(&text)
                .any(|(t, is_text)| *is_text && in_one_row(&t.rect, r, height));
            // The number of an equation is no part of a sentence, except "(3)" at its end.
            if joins {
                text[i] = true;
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    let rows_of_text: Vec<&PageRect> = mine
        .iter()
        .zip(&text)
        .filter(|(_, is_text)| **is_text)
        .map(|(p, _)| &p.rect)
        .collect();
    let mut parts: Vec<Part> = mine
        .iter()
        .zip(&text)
        .filter(|(_, is_text)| !**is_text)
        .map(|(p, _)| Part {
            text: &p.text,
            rect: p.rect,
            number: is_number(p),
        })
        .collect();
    parts.sort_by(|a, b| a.rect.y0.total_cmp(&b.rect.y0));

    blocks(parts, &rows_of_text, height)
        .into_iter()
        .flat_map(|of| units(of, height))
        .filter_map(|of| {
            let mut e = equation(&of, taken)?;
            clear_of_text(&mut e.rect, &of, &rows_of_text, height);
            Some(e)
        })
        .collect()
}

/// Parts that belong together (sorted by their top): little space between them and no text.
fn blocks<'a>(parts: Vec<Part<'a>>, rows_of_text: &[&PageRect], height: f32) -> Vec<Vec<Part<'a>>> {
    let mut blocks: Vec<(PageRect, Vec<Part>)> = Vec::new();
    for p in parts {
        match blocks.last_mut() {
            Some((r, of))
                if p.rect.y0 - r.y1 < 0.95 * height
                    && !rows_of_text.iter().any(|t| {
                        let y = middle(t).1;
                        y > r.y1 - 1.0 && y < p.rect.y0 + 1.0
                    }) =>
            {
                *r = r.union(&p.rect);
                of.push(p);
            }
            _ => blocks.push((p.rect, vec![p])),
        }
    }
    // A row that begins with "=" or "+" goes on from the one above, also with more space.
    let mut joined: Vec<(PageRect, Vec<Part>)> = Vec::new();
    for (r, of) in blocks {
        let first = of
            .iter()
            .filter(|p| p.rect.y0 < middle(&of[0].rect).1)
            .min_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
        let more = first.is_some_and(|p| p.text.starts_with(goes_on));
        match joined.last_mut() {
            Some((above, all))
                if more
                    && r.y0 - above.y1 < 2.0 * height
                    && !rows_of_text.iter().any(|t| {
                        let y = middle(t).1;
                        y > above.y1 - 1.0 && y < r.y0 + 1.0
                    }) =>
            {
                *above = above.union(&r);
                all.extend(of);
            }
            _ => joined.push((r, of)),
        }
    }
    joined.into_iter().map(|(_, of)| of).collect()
}

/// The box of a big sign is taller than its ink and may reach into the rows of text above and
/// below: the equation ends where they begin.
fn clear_of_text(r: &mut PageRect, of: &[Part], text: &[&PageRect], height: f32) {
    let plain = || of.iter().filter(|p| p.rect.height() < 1.8 * height);
    let (Some(top), Some(end)) = (
        plain().map(|p| p.rect.y0).reduce(f32::min),
        plain().map(|p| p.rect.y1).reduce(f32::max),
    ) else {
        return;
    };
    for t in text {
        if overlap(t.x0, t.x1, r.x0, r.x1) <= 0.0 {
            continue;
        }
        if middle(t).1 > end && t.y0 < r.y1 {
            r.y1 = t.y0.max(end);
        }
        if middle(t).1 < top && t.y1 > r.y0 {
            r.y0 = t.y1.min(top);
        }
    }
}

/// Whether two pieces stand side by side in one row. A big sign reaches into the rows above and
/// below its own, so for it the middles count.
fn in_one_row(a: &PageRect, b: &PageRect, height: f32) -> bool {
    let near = a.x0 - b.x1 < 1.2 * height && b.x0 - a.x1 < 1.2 * height;
    let tall = a.height().max(b.height()) > 1.8 * height;
    near && overlap(a.y0, a.y1, b.y0, b.y1) > 0.4 * a.height().min(b.height())
        && (!tall || (middle(a).1 - middle(b).1).abs() < 0.7 * height)
}

/// The pieces of formulas as wide as their column, which start at its edge as text does: rows
/// without a word that have a number beside or right below them, and such rows next to those.
fn wide_formulas(mine: &[&Piece], col: Column, numbers: &[PageRect], height: f32) -> Vec<bool> {
    let mut row_of: Vec<Option<usize>> = vec![None; mine.len()];
    let mut rows: Vec<PageRect> = Vec::new();
    let mut starts: Vec<PageRect> = Vec::new();
    let mut signs_only: Vec<bool> = Vec::new();
    for i in 0..mine.len() {
        if row_of[i].is_some() || numbers.contains(&mine[i].rect) {
            continue;
        }
        let row = rows.len();
        row_of[i] = Some(row);
        let mut todo = vec![i];
        let mut rect = mine[i].rect;
        let mut first = i;
        let mut only = true;
        while let Some(k) = todo.pop() {
            rect = rect.union(&mine[k].rect);
            if mine[k].rect.x0 < mine[first].rect.x0 {
                first = k;
            }
            // A script may be a word ("int").
            only &= mine[k].rect.height() < 0.75 * height || !reads(&mine[k].text);
            for j in 0..mine.len() {
                if row_of[j].is_none()
                    && !numbers.contains(&mine[j].rect)
                    && in_one_row(&mine[k].rect, &mine[j].rect, height)
                {
                    row_of[j] = Some(row);
                    todo.push(j);
                }
            }
        }
        rows.push(rect);
        only &= !starts_as_text(&mine[first].text);
        starts.push(mine[first].rect);
        signs_only.push(only);
    }
    let gap = |a: &PageRect, b: &PageRect| (a.y0 - b.y1).max(b.y0 - a.y1);
    // The last line of a paragraph may be signs only: it follows the line above it closely.
    // Its first piece counts, for a big bracket reaches up.
    let ends_text: Vec<bool> = starts
        .iter()
        .map(|r| {
            rows.iter().zip(&signs_only).any(|(t, only)| {
                !only
                    && middle(t).1 < middle(r).1
                    && r.y0 - t.y1 < 0.35 * height
                    && t.x0 < r.x1
                    && t.x1 > r.x0
            })
        })
        .collect();
    let mut wide: Vec<bool> = rows
        .iter()
        .zip(signs_only.iter().zip(&ends_text))
        .map(|(r, (only, ends_text))| {
            let beside = |n: &PageRect| overlap(n.y0, n.y1, r.y0, r.y1) > 0.5 * n.height();
            *only
                && (!ends_text || numbers.iter().any(beside))
                && numbers
                    .iter()
                    .any(|n| beside(n) || n.y0 > middle(r).1 && gap(n, r) < 0.5 * height)
        })
        .collect();
    loop {
        let more: Vec<usize> = (0..rows.len())
            .filter(|&i| {
                !wide[i]
                    && signs_only[i]
                    && !ends_text[i]
                    && (0..rows.len()).any(|j| wide[j] && gap(&rows[i], &rows[j]) < 0.95 * height)
            })
            .collect();
        if more.is_empty() {
            break;
        }
        for i in more {
            wide[i] = true;
        }
    }
    // Only rows at the edge need this; the others are told from text by where they stand.
    row_of
        .iter()
        .map(|r| r.is_some_and(|r| wide[r] && rows[r].x0 < col.x0 + 4.0))
        .collect()
}

/// Whether a word of a sentence is in it, short ones too.
fn reads(t: &str) -> bool {
    const SHORT: [&str; 16] = [
        "of", "in", "is", "we", "if", "to", "by", "on", "as", "at", "an", "be", "it", "or", "so",
        "no",
    ];
    words(t) > 0
        || t.split_whitespace()
            .any(|w| SHORT.contains(&w.trim_matches([',', '.', ';', ':'])))
}

/// A limit or a script: smaller than the letters of the text.
fn small(p: &Part, height: f32) -> bool {
    p.number.is_none() && p.rect.height() < 0.8 * height
}

/// The free bands across a block, top to bottom: (from, to). Limits do not count: they stand
/// between two rows and belong to the nearer one.
fn free_bands(of: &[Part], height: f32) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    let mut end: Option<f32> = None;
    for p in of.iter().filter(|p| !small(p, height)) {
        if let Some(e) = end.filter(|e| p.rect.y0 > *e) {
            out.push((e, p.rect.y0));
        }
        end = end.map_or(Some(p.rect.y1), |e: f32| Some(e.max(p.rect.y1)));
    }
    out
}

/// Whether a box holds just one of the equations read from the text, and all of it. Pieces with
/// one number between them are one.
pub(super) fn one_whole(read: &[Displayed], r: &PageRect) -> bool {
    let has = |a: &PageRect, b: &PageRect| a.contains(centre(b));
    let of: Vec<&Displayed> = read
        .iter()
        .filter(|e| has(r, &e.rect) || has(&e.rect, r))
        .collect();
    let numbers = of.iter().filter(|e| e.number.is_some()).count();
    // Boxes of text are taller than their ink: a part of a row may stand out.
    let all_of = |e: &PageRect| {
        let out = (r.x0 - e.x0)
            .max(e.x1 - r.x1)
            .max(r.y0 - e.y0)
            .max(e.y1 - r.y1);
        out < 6.0
    };
    (of.len() == 1 || numbers == 1) && of.iter().all(|e| all_of(&e.rect))
}

/// Whether a formula begins or ends with a sign that needs more: a part of it is missing.
pub(super) fn goes_beyond(t: &str) -> bool {
    let t = t.trim();
    t.starts_with(|c| relation(c) || matches!(c, '+' | '×' | '·'))
        || t.ends_with(|c| relation(c) || matches!(c, '+' | '−' | '×' | '·'))
}

/// The equations of a block (its parts sorted by their top): one for each number.
fn units(of: Vec<Part>, height: f32) -> Vec<Vec<Part>> {
    let mut at: Vec<f32> = of
        .iter()
        .filter(|p| p.number.is_some())
        .map(|p| middle(&p.rect).1)
        .collect();
    at.sort_by(f32::total_cmp);
    // The size of the formula's own letters, which may not be that of the text.
    let height = of
        .iter()
        .filter(|p| p.number.is_none() && p.text.chars().count() <= 2)
        .map(|p| p.rect.height())
        .filter(|h| *h < 1.2 * height)
        .reduce(f32::max)
        .unwrap_or(height);
    let bands = free_bands(&of, height);
    let mut cuts: Vec<f32> = Vec::new();
    for w in at.windows(2) {
        // A number stands at the last row of its equation: the first wide band below it.
        let between = || bands.iter().filter(|b| b.0 > w[0] && b.1 < w[1]);
        let widest = between().map(|b| b.1 - b.0).fold(0.0_f32, f32::max);
        cuts.push(
            between()
                .find(|b| b.1 - b.0 >= 0.6 * widest)
                .map_or(f32::midpoint(w[0], w[1]), |b| f32::midpoint(b.0, b.1)),
        );
    }
    // What stands below the last number and starts anew is an equation without a number, unless
    // the number stands in the middle of all of it.
    if let (Some(last), Some(end)) = (
        at.last().copied(),
        of.iter().map(|p| p.rect.y1).reduce(f32::max),
    ) {
        let top = cuts.last().copied().unwrap_or_else(|| of[0].rect.y0);
        let centred = (f32::midpoint(top, end) - last).abs() < 0.2 * (end - top);
        if !centred && let Some(b) = bands.iter().find(|b| b.0 > last && b.1 - b.0 > 2.0) {
            let mut below: Vec<&Part> = of.iter().filter(|p| p.rect.y0 >= b.1 - 0.1).collect();
            below.sort_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
            let relates = below.iter().any(|p| p.text.chars().any(relation));
            if relates && !below[0].text.starts_with(goes_on) {
                cuts.push(f32::midpoint(b.0, b.1));
            }
        }
    }
    let mut out: Vec<Vec<Part>> = vec![Vec::new(); cuts.len() + 1];
    let big: Vec<PageRect> = of
        .iter()
        .filter(|p| !small(p, height))
        .map(|p| p.rect)
        .collect();
    for p in of {
        // Nearest above all up and down; a script also stands close beside its letter.
        let far = |r: &PageRect| {
            (p.rect.y0 - r.y1).max(r.y0 - p.rect.y1).max(0.0)
                + 0.2 * (p.rect.x0 - r.x1).max(r.x0 - p.rect.x1).max(0.0)
                + 0.3 * (middle(r).1 - middle(&p.rect).1).abs()
        };
        let home = big
            .iter()
            .filter(|_| small(&p, height))
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .unwrap_or(&p.rect);
        let y = middle(home).1;
        out[cuts.iter().filter(|c| **c < y).count()].push(p);
    }
    out
}

/// A sign that carries on the row above.
fn goes_on(c: char) -> bool {
    relation(c) || matches!(c, '+' | '−' | '-' | '×' | '·' | '±')
}

/// Program code, a row of dots that leads to a page number, or a piece of a sentence.
fn not_signs(t: &str) -> bool {
    ["::", "<-", "==", "!=", "%>%", "\"", "();", ". . . ."]
        .iter()
        .any(|m| t.contains(m))
        || CALL.is_match(t)
        || t.split_whitespace()
            .map(|w| usize::from(words(w) == 1))
            .scan(0, |run, w| {
                *run = if w == 1 { *run + 1 } else { 0 };
                Some(*run)
            })
            .any(|run| run >= 3)
}

/// More than half of the signs are in names of three letters and more, as in program code. Names
/// in capitals only are symbols (SSE, MS).
fn mostly_names(t: &str) -> bool {
    let all = t.chars().filter(|c| !c.is_whitespace()).count();
    let named: usize = t
        .split(|c: char| !c.is_alphabetic() || math_letter(c))
        .filter(|w| {
            w.chars().count() >= 3
                && w.chars().any(char::is_lowercase)
                && !NAMES.contains(&w.to_lowercase().as_str())
        })
        .map(|w| w.chars().count())
        .sum();
    named * 10 > all * 6
}

fn equation(of: &[Part], taken: &[PageRect]) -> Option<Displayed> {
    let formula = || of.iter().filter(|p| p.number.is_none());
    let number = of.iter().find_map(|p| p.number.clone());
    let rect = of.iter().map(|p| p.rect).reduce(|a, b| a.union(&b))?;
    let relates = formula().any(|p| p.text.chars().any(relation));
    let signs = formula()
        .flat_map(|p| p.text.chars())
        .filter(|c| !c.is_whitespace())
        .count();
    let (x, y) = middle(&rect);
    let covered = taken
        .iter()
        .any(|t| x > t.x0 && x < t.x1 && y > t.y0 && y < t.y1);
    let holds = formula().any(|p| p.text.chars().any(char::is_alphanumeric));
    let keeps = holds
        && match number {
            Some(_) => relates || !covered,
            None => {
                relates && signs >= 4 && !covered && !formula().any(|p| not_signs(p.text)) && {
                    let all: Vec<&str> = formula().map(|p| p.text).collect();
                    !mostly_names(&all.join(" "))
                }
            }
        };
    keeps.then_some(Displayed { rect, number })
}

/// The number printed beside an equation the page model found, with its box.
pub(super) fn number_beside(
    all: &[Piece],
    cols: &[Column],
    r: &PageRect,
) -> Option<(String, PageRect)> {
    let col = column_of(cols, r);
    let (mx, my) = middle(r);
    let near = |p: &&Piece| column_of(cols, &p.rect) == col || r.contains(centre(&p.rect));
    let beside = all
        .iter()
        .filter(near)
        .filter_map(|p| number(&p.text).map(|n| (n, p.rect)))
        .filter(|(_, b)| {
            // At an edge of the box or of its column: "(5)" in a formula is no number.
            let edge = b.x1 >= r.x1 - 4.0
                || b.x0 <= r.x0 + 4.0
                || col.is_some_and(|c| b.x0 > mx && b.x1 > cols[c].x1 - 4.0);
            overlap(b.y0, b.y1, r.y0 - 2.0, r.y1 + 2.0) > 0.5 * b.height() && edge
        })
        .min_by(|(_, a), (_, b)| {
            (middle(a).1 - my)
                .abs()
                .total_cmp(&(middle(b).1 - my).abs())
        });
    beside.or_else(|| {
        // A wide equation has its number on a line of its own, right below.
        all.iter()
            .filter(near)
            .filter_map(|p| number(&p.text).map(|n| (n, p.rect)))
            .find(|(_, b)| {
                b.x0 > mx
                    && b.y0 >= r.y1 - 2.0
                    && b.y0 < r.y1 + 1.2 * b.height()
                    && !all.iter().any(|o| {
                        o.rect != *b
                            && overlap(o.rect.y0, o.rect.y1, b.y0, b.y1) > 0.5 * b.height()
                            && column_of(cols, &o.rect) == col
                    })
            })
    })
}

fn centre(r: &PageRect) -> ep_types::PagePoint {
    let (x, y) = middle(r);
    ep_types::PagePoint { x, y }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::intel::testing::page;

    /// A column of text from x = 100 to 400 with other lines in it: (text, x, y, height).
    fn column(more: &[(&str, f32, f32, f32)]) -> PageText {
        let mut lines = vec![
            (
                "The flow in the channel is slow and even, as said.",
                100.0,
                100.0,
                10.0,
            ),
            (
                "Its mean is taken over the whole of each interval.",
                100.0,
                112.0,
                10.0,
            ),
            (
                "The value on the left side is known from the start",
                100.0,
                300.0,
                10.0,
            ),
            (
                "and does not change when the grid is made smaller.",
                100.0,
                312.0,
                10.0,
            ),
        ];
        lines.extend_from_slice(more);
        page(1, &lines)
    }

    #[allow(clippy::cast_possible_truncation)] // small and positive
    fn found(more: &[(&str, f32, f32, f32)]) -> Vec<(Option<String>, i32, i32)> {
        equations(&column(more), &[])
            .iter()
            .map(|e| (e.number.clone(), e.rect.y0 as i32, e.rect.y1 as i32))
            .collect()
    }

    #[test]
    fn numbers_of_every_kind_are_read() {
        for (t, n) in [
            ("(7)", "7"),
            ("(4.2)", "4.2"),
            ("(A.1)", "A.1"),
            ("(S2)", "S2"),
            ("(3a)", "3a"),
            ("(B-3)", "B-3"),
        ] {
            assert_eq!(number(t).as_deref(), Some(n));
        }
        for t in ["(x)", "(2021)", "7", "(a)", "(7", "f(7)"] {
            assert_eq!(number(t), None, "{t}");
        }
    }

    #[test]
    fn an_equation_is_found_with_a_number_at_either_side_and_without_one() {
        let n = |s: &str| Some(s.to_string());
        assert_eq!(
            found(&[
                ("a = b + c", 220.0, 150.0, 10.0),
                ("(A.1)", 370.0, 150.0, 10.0)
            ]),
            [(n("A.1"), 150, 160)]
        );
        assert_eq!(
            found(&[
                ("(2)", 100.0, 150.0, 10.0),
                ("a = b + c", 220.0, 150.0, 10.0)
            ]),
            [(n("2"), 150, 160)]
        );
        assert_eq!(
            found(&[("a = b + c", 220.0, 150.0, 10.0)]),
            [(None, 150, 160)]
        );
        // A value alone, a sentence that ends in a number and a call in a program are none.
        assert_eq!(found(&[("a b c", 220.0, 150.0, 10.0)]), []);
        assert_eq!(
            found(&[("which is what follows from (3)", 220.0, 124.0, 10.0)]),
            []
        );
        assert_eq!(
            found(&[("round(x = a, digits = 4)", 180.0, 150.0, 10.0)]),
            []
        );
    }

    #[test]
    fn a_fraction_and_its_limits_belong_to_one_equation() {
        assert_eq!(
            found(&[
                ("1", 262.0, 145.0, 10.0),
                ("a =", 220.0, 152.0, 10.0),
                ("n + 1", 250.0, 159.0, 10.0),
                ("(5)", 382.0, 152.0, 10.0),
            ]),
            [(Some("5".into()), 145, 169)]
        );
    }

    #[test]
    fn numbered_rows_are_apart_and_a_row_that_goes_on_is_not() {
        assert_eq!(
            found(&[
                ("a = b", 220.0, 150.0, 10.0),
                ("(1)", 382.0, 150.0, 10.0),
                ("c = d", 220.0, 164.0, 10.0),
                ("(2)", 382.0, 164.0, 10.0),
            ]),
            [(Some("1".into()), 150, 160), (Some("2".into()), 164, 174)]
        );
        assert_eq!(
            found(&[
                ("a = b", 220.0, 150.0, 10.0),
                ("= c + d", 232.0, 176.0, 10.0)
            ]),
            [(None, 150, 186)]
        );
    }

    #[test]
    fn a_formula_as_wide_as_its_column_is_no_text_and_a_last_line_is_no_equation() {
        let wide = "a + b + c + d + e + f + g + h + i + j = k + l";
        assert_eq!(
            found(&[(wide, 100.0, 150.0, 10.0), ("(6)", 382.0, 164.0, 10.0)]),
            [(Some("6".into()), 150, 174)]
        );
        assert_eq!(
            found(&[
                ("a > 0.", 100.0, 124.0, 10.0),
                ("a = b", 220.0, 142.0, 10.0),
                ("(6)", 382.0, 142.0, 10.0),
            ]),
            [(Some("6".into()), 142, 152)]
        );
    }

    #[test]
    fn a_box_that_cuts_or_joins_is_doubtful() {
        let p = column(&[
            ("a = b", 220.0, 150.0, 10.0),
            ("(1)", 382.0, 150.0, 10.0),
            ("c = d", 220.0, 184.0, 10.0),
            ("(2)", 382.0, 184.0, 10.0),
        ]);
        let read = equations(&p, &[]);
        let all = |x0, y0, y1| PageRect {
            page: 1,
            x0,
            y0,
            x1: 400.0,
            y1,
        };
        assert!(one_whole(&read, &all(220.0, 150.0, 160.0)));
        assert!(!one_whole(&read, &all(220.0, 150.0, 194.0)), "two in one");
        assert!(
            !one_whole(&read, &all(300.0, 150.0, 160.0)),
            "a part of one"
        );
        assert!(goes_beyond("= c + d") && goes_beyond("a = b +") && !goes_beyond("−a = b"));
        assert!(listing("for t = 1, 2 do x = y") && !listing("a = b for t > 0"));
    }
}
