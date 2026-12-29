//! Rows of a table whose entries run over several lines (P1.M4.TAB.1).
//!
//! Lines of one entry stand closer together than rows do. So the lines of each column are put
//! together by that distance, and entries that stand beside each other make a row, however they are
//! aligned (top, middle). A dense table, whose rows stand as close as lines, is left alone, and so
//! is a group of lines that does not read as wrapped text: its lines are rows.

use super::median;
use super::tables::{Word, value};

/// A line of one column.
struct Line {
    words: Vec<Word>,
    /// Line of the whole table each word stands in.
    of: Vec<usize>,
    /// Vertical middle.
    y: f32,
    x0: f32,
    x1: f32,
}

impl Line {
    fn number(&self) -> bool {
        let text: Vec<&str> = self.words.iter().map(|w| w.text.trim()).collect();
        value(&text.join(" ")).is_some()
    }

    /// More digits than letters ("850 / 2,872", "26 (5 µm)").
    fn figures(&self) -> bool {
        let count = |f: fn(char) -> bool| -> usize {
            self.words
                .iter()
                .map(|w| w.text.chars().filter(|c| f(*c)).count())
                .sum()
        };
        count(|c| c.is_ascii_digit()) > count(char::is_alphabetic)
    }
}

/// Lines that stand close together in one column.
struct Block {
    column: usize,
    lines: Vec<Line>,
}

impl Block {
    fn top(&self, h: f32) -> f32 {
        self.lines.first().map_or(0.0, |l| l.y) - h / 2.0
    }

    fn bottom(&self, h: f32) -> f32 {
        self.lines.last().map_or(0.0, |l| l.y) + h / 2.0
    }

    fn overlap(&self, other: &Block, h: f32) -> f32 {
        self.bottom(h).min(other.bottom(h)) - self.top(h).max(other.top(h))
    }
}

fn middle(w: &Word) -> f32 {
    f32::midpoint(w.rect.y0, w.rect.y1)
}

/// Words put together by their height on the page, each line from left to right.
fn lines_of(mut words: Vec<(usize, Word)>, h: f32) -> Vec<Vec<(usize, Word)>> {
    words.sort_by(|a, b| middle(&a.1).total_cmp(&middle(&b.1)));
    let mut out: Vec<Vec<(usize, Word)>> = Vec::new();
    for w in words {
        let y = middle(&w.1);
        match out.last_mut() {
            Some(l) if (y - median(l.iter().map(|x| middle(&x.1)).collect())).abs() < h * 0.55 => {
                l.push(w);
            }
            _ => out.push(vec![w]),
        }
    }
    for l in &mut out {
        l.sort_by(|a, b| a.1.rect.x0.total_cmp(&b.1.rect.x0));
    }
    out
}

/// Whether `next` can only be the rest of `line`: its first word had no room there.
fn no_room(line: &Line, next: &Line, width: f32, h: f32) -> bool {
    let first = next.words.first().map_or(0.0, |w| w.rect.width());
    item(next) || line.x1 - line.x0 + h * 0.2 + first > width * 0.95
}

/// Whether a line is an item of a list inside an entry.
fn item(line: &Line) -> bool {
    line.words
        .first()
        .is_some_and(|w| w.text.starts_with(['•', '▪', '◦', '‣']))
}

/// Whether a row may start with `next`, close under `line`: `None` when it reads on, else whether
/// the line above is clearly finished. A symbol ("p") may be a small letter.
fn may_start(line: &Line, next: &Line, width: f32, h: f32) -> Option<bool> {
    let symbol = next.words.first().is_some_and(|w| {
        !w.text.starts_with(['(', '[', '+', '/'])
            && w.text.chars().filter(|c| c.is_alphabetic()).count() < 2
    });
    if item(next) || (!symbol && reads_on(line, next)) {
        return None;
    }
    let ended = line
        .words
        .last()
        .is_some_and(|w| w.text.ends_with(['.', '?', '!']));
    Some(ended || (line.figures() && next.figures()) || !no_room(line, next, width, h))
}

/// Whether `next` reads on from `line`.
fn reads_on(line: &Line, next: &Line) -> bool {
    let (Some(last), Some(first)) = (line.words.last(), next.words.first()) else {
        return false;
    };
    last.hyphen
        || item(next)
        || last
            .text
            .ends_with([',', ';', '-', '–', '—', '/', '+', '&'])
        || first
            .text
            .starts_with(|c: char| c.is_lowercase() || matches!(c, '(' | '[' | '+' | '/'))
}

/// The words of a row, each with its column.
type Row = Vec<(usize, Word)>;

/// The lines of each column.
fn columns_of(rows: &[Row], columns: usize, h: f32) -> Vec<Vec<Line>> {
    (0..columns)
        .map(|c| {
            let own: Vec<(usize, Word)> = rows
                .iter()
                .enumerate()
                .flat_map(|(i, r)| r.iter().map(move |(at, w)| (i, *at, w)))
                .filter(|(_, at, _)| *at == c)
                .map(|(i, _, w)| (i, w.clone()))
                .collect();
            lines_of(own, h)
                .into_iter()
                .map(|l| {
                    let (of, words): (Vec<usize>, Vec<Word>) = l.into_iter().unzip();
                    Line {
                        y: median(words.iter().map(middle).collect()),
                        x0: words.iter().fold(f32::MAX, |a, w| a.min(w.rect.x0)),
                        x1: words.iter().fold(f32::MIN, |a, w| a.max(w.rect.x1)),
                        words,
                        of,
                    }
                })
                .collect()
        })
        .collect()
}

/// The lines of each column put together into entries.
fn blocks(lines: Vec<Vec<Line>>, widths: &[f32], near: f32, h: f32) -> Vec<Block> {
    let starts = starts(&lines, widths, near, h);
    let mut blocks: Vec<Block> = Vec::new();
    for (column, own) in lines.into_iter().enumerate() {
        let mut last = f32::MIN;
        for l in own {
            let y = l.y;
            match blocks.last_mut() {
                Some(b)
                    if b.column == column
                        && y - last <= near
                        && !starts.iter().any(|s| (s - y).abs() < h * 0.3) =>
                {
                    b.lines.push(l);
                }
                _ => blocks.push(Block {
                    column,
                    lines: vec![l],
                }),
            }
            last = y;
        }
    }
    blocks
}

/// Whether the lines of a row read as entries over several lines.
fn is_wrapped(row: &[Block], widths: &[f32], h: f32) -> bool {
    let pairs: Vec<(&Line, &Line, f32)> = row
        .iter()
        .flat_map(|b| {
            let w = widths[b.column];
            b.lines.windows(2).map(move |p| (&p[0], &p[1], w))
        })
        .collect();
    let full = pairs
        .iter()
        .filter(|(a, b, w)| no_room(a, b, *w, h))
        .count();
    let on = pairs.iter().filter(|(a, b, _)| reads_on(a, b)).count();
    // A word under a number ("0.001", "tanh") does not go on with it.
    let goes_on = pairs
        .iter()
        .filter(|(a, b, _)| !a.figures() && reads_on(a, b))
        .count();
    // Numbers do not run over lines: they are rows as close as lines.
    let numbers = pairs.iter().any(|(a, b, _)| a.number() && b.number());
    !pairs.is_empty()
        && !numbers
        && (goes_on != 0 || !side_by_side(row, h))
        && (full == pairs.len() || full * 5 >= pairs.len() * 3 && on * 2 >= pairs.len())
}

/// Whether every line has one beside it in each column, and a later column holds figures
/// ("Learning rate 0.001", "Activation tanh", "Batch size 2048"): short rows set close, which a
/// narrow column makes look like wrapped text.
fn side_by_side(row: &[Block], h: f32) -> bool {
    let n = row.first().map_or(0, |b| b.lines.len());
    let figure = |l: &Line| {
        l.words.first().is_some_and(|w| {
            w.text
                .trim_start_matches(['-', '\u{2212}', '<', '>', '~'])
                .starts_with(|c: char| c.is_ascii_digit())
        })
    };
    row.len() > 1
        && row.iter().all(|b| {
            b.lines.len() == n
                && b.lines
                    .iter()
                    .zip(&row[0].lines)
                    .all(|(a, c)| (a.y - c.y).abs() < h * 0.3)
        })
        && row
            .iter()
            .skip(1)
            .any(|b| b.lines.iter().skip(1).any(figure))
}

/// The rows (words with their column) of a table with entries over several lines, or `None` when
/// every line is a row. `rows` are the lines of the whole table, `h` the height of its words.
pub(super) fn rows(rows: &[Row], columns: usize, h: f32) -> Option<Vec<Row>> {
    let lines = columns_of(rows, columns, h);
    let widths: Vec<f32> = lines
        .iter()
        .map(|c| c.iter().fold(0.0, |a: f32, l| a.max(l.x1 - l.x0)))
        .collect();
    // The distance of lines in an entry, and more than that between rows.
    let mut steps: Vec<f32> = lines
        .iter()
        .flat_map(|c| c.windows(2).map(|p| p[1].y - p[0].y))
        .filter(|d| *d > h * 0.7)
        .collect();
    steps.sort_by(f32::total_cmp);
    let near = steps.get(steps.len() / 20)? * 1.2;
    let heights: Vec<f32> = rows
        .iter()
        .filter(|r| !r.is_empty())
        .map(|r| median(r.iter().map(|(_, w)| middle(w)).collect()))
        .collect();
    if lines.iter().filter(|c| !c.is_empty()).count() < 2 {
        return None;
    }
    // Rows as close as lines: only running text tells that entries go on.
    if heights.windows(2).all(|p| p[1] - p[0] <= near) {
        let close = lines.iter().flat_map(|c| c.windows(2));
        let (mut on, mut all) = (0, 0);
        for p in close.filter(|p| p[1].y - p[0].y <= near) {
            on += usize::from(reads_on(&p[0], &p[1]));
            all += 1;
        }
        if on * 2 <= all {
            return None;
        }
    }
    let blocks = blocks(lines, &widths, near, h);
    let merged = beside(blocks, columns, h);
    let mut any = false;
    let mut out: Vec<(Option<usize>, Row)> = Vec::new();
    for row in merged {
        let wrapped = is_wrapped(&row, &widths, h);
        let words = row.into_iter().flat_map(|b| {
            let c = b.column;
            b.lines
                .into_iter()
                .flat_map(move |l| l.of.into_iter().zip(l.words).map(move |(i, w)| (i, c, w)))
        });
        if wrapped {
            any = true;
            out.push((None, words.map(|(_, c, w)| (c, w)).collect()));
            continue;
        }
        // Every line stays the row it was.
        for (i, c, w) in words {
            match out.iter_mut().rfind(|(of, _)| *of == Some(i)) {
                Some((_, r)) => r.push((c, w)),
                None => out.push((Some(i), vec![(c, w)])),
            }
        }
    }
    for (_, r) in out.iter_mut().filter(|(of, _)| of.is_some()) {
        r.sort_by(|a, b| a.1.rect.x0.total_cmp(&b.1.rect.x0));
    }
    // From the top, by where each row begins.
    let top = |r: &[(usize, Word)]| r.iter().fold(f32::MAX, |t, (_, w)| t.min(middle(w)));
    out.sort_by(|a, b| top(&a.1).total_cmp(&top(&b.1)));
    any.then(|| out.into_iter().map(|(_, r)| r).collect())
}

/// Heights where a row must start although it stands as close as lines do: (nearly) every column
/// has a line there, none reads on from the line above, and one of them at least is clearly new.
fn starts(lines: &[Vec<Line>], widths: &[f32], near: f32, h: f32) -> Vec<f32> {
    let used: Vec<usize> = (0..lines.len()).filter(|&c| !lines[c].is_empty()).collect();
    // `None`: this column goes on there.
    let begins = |c: usize, y: f32| -> Option<Start> {
        let own = &lines[c];
        let Some(at) = own.iter().position(|l| (l.y - y).abs() < h * 0.3) else {
            let within = own
                .windows(2)
                .any(|p| p[0].y < y && y < p[1].y && p[1].y - p[0].y <= near);
            return (!within).then_some(Start::Nothing);
        };
        if at == 0 || own[at].y - own[at - 1].y > near {
            return Some(Start::New);
        }
        may_start(&own[at - 1], &own[at], widths[c], h)
            .map(|new| if new { Start::New } else { Start::Perhaps })
    };
    let mut out: Vec<f32> = Vec::new();
    for y in lines.iter().flatten().map(|l| l.y) {
        let all: Option<Vec<Start>> = used.iter().map(|&c| begins(c, y)).collect();
        let Some(all) = all else { continue };
        let empty = all.iter().filter(|s| **s == Start::Nothing).count();
        if used.len() > 1 && empty <= used.len() / 4 && all.contains(&Start::New) {
            out.push(y);
        }
    }
    out
}

/// What stands in a column at a height.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Start {
    /// A new entry.
    New,
    /// An entry that may be new.
    Perhaps,
    /// No text.
    Nothing,
}

/// Blocks that stand beside each other, from the top; in a row from left to right.
fn beside(blocks: Vec<Block>, columns: usize, h: f32) -> Vec<Vec<Block>> {
    let touch = |a: &Block, b: &Block| a.overlap(b, h) > h * 0.3;
    // An entry over several rows ("Harvesting" for two of them) does not join them.
    let over = |b: &Block| {
        (0..columns).any(|c| {
            c != b.column
                && blocks
                    .iter()
                    .filter(|x| x.column == c && touch(x, b))
                    .count()
                    > 1
        })
    };
    let spans: Vec<bool> = blocks.iter().map(over).collect();
    let (mut tall, mut own) = (Vec::new(), Vec::new());
    for (b, s) in blocks.into_iter().zip(spans) {
        if s { tall.push(b) } else { own.push(b) }
    }
    own.sort_by(|a, b| a.top(h).total_cmp(&b.top(h)));
    let mut rows: Vec<Vec<Block>> = Vec::new();
    for b in own {
        match rows.last_mut() {
            Some(r) if r.iter().any(|x| touch(x, &b)) => r.push(b),
            _ => rows.push(vec![b]),
        }
    }
    // It goes to the first row it stands beside, where a reader looks for it.
    for b in tall {
        let at = rows.iter().position(|r| r.iter().any(|x| touch(x, &b)));
        match at {
            Some(i) => rows[i].push(b),
            None => rows.push(vec![b]),
        }
    }
    for r in &mut rows {
        r.sort_by(|a, b| (a.column.cmp(&b.column)).then(a.top(h).total_cmp(&b.top(h))));
    }
    rows
}
