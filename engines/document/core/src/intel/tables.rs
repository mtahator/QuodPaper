//! Tables from the words inside a table box (P1.M4.TAB.1–2): rows by vertical position, columns
//! by the gaps that run through (almost) every row, header rows, units and numeric values, CSV.
//!
//! A heading over several columns, or one long entry, crosses a gap that the other rows have; so a
//! few rows may cross it. Words of one entry stand close together; two numbers next to each other
//! are two entries even when they are close. Entries over several lines are put together in
//! `wrapped`; a table printed sideways is read as it is after turning the page.

use std::sync::LazyLock;

use ep_document_contract::{Cell, DocObject, PageText, Table};
use ep_types::PageRect;
use regex::Regex;

use super::{grouped, median, regression, wrapped};

/// A word with its box.
#[derive(Clone, Debug)]
pub(super) struct Word {
    pub(super) text: String,
    pub(super) rect: PageRect,
    /// It goes on in the next line (it ends with a soft hyphen).
    pub(super) hyphen: bool,
}

/// How the letters of a table stand on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    /// Read from left to right.
    Upright,
    /// Read from the bottom of the page to its top.
    Up,
    /// Read from the top of the page to its bottom.
    Down,
}

impl Turn {
    /// How most letters inside `r` follow each other.
    fn of(pt: &PageText, r: &PageRect) -> Self {
        let mut votes = [0_usize; 3];
        let centre = |b: &[f32; 4]| (f32::midpoint(b[0], b[2]), f32::midpoint(b[1], b[3]));
        let letters: Vec<Option<(f32, f32)>> = pt
            .text
            .chars()
            .zip(&pt.boxes)
            .map(|(c, b)| b.as_ref().filter(|_| !c.is_whitespace()).map(centre))
            .collect();
        for p in letters.windows(2) {
            let (Some((ax, ay)), Some((bx, by))) = (p[0], p[1]) else {
                continue;
            };
            if ax < r.x0 || ax > r.x1 || ay < r.y0 || ay > r.y1 {
                continue;
            }
            let (dx, dy) = (bx - ax, by - ay);
            if dx.abs() >= dy.abs() {
                votes[0] += 1;
            } else if dy < 0.0 {
                votes[1] += 1;
            } else {
                votes[2] += 1;
            }
        }
        match votes {
            [a, b, c] if b > a && b > c => Self::Up,
            [a, b, c] if c > a && c > b => Self::Down,
            _ => Self::Upright,
        }
    }

    /// A box as it stands after turning the page so that the letters are upright.
    fn upright(self, r: PageRect) -> PageRect {
        let (x0, y0, x1, y1) = match self {
            Self::Upright => (r.x0, r.y0, r.x1, r.y1),
            Self::Up => (-r.y1, r.x0, -r.y0, r.x1),
            Self::Down => (r.y0, -r.x1, r.y1, -r.x0),
        };
        PageRect {
            x0,
            y0,
            x1,
            y1,
            ..r
        }
    }

    /// The box on the page of a box after turning.
    fn on_page(self, r: PageRect) -> PageRect {
        let (x0, y0, x1, y1) = match self {
            Self::Upright => (r.x0, r.y0, r.x1, r.y1),
            Self::Up => (r.y0, -r.x1, r.y1, -r.x0),
            Self::Down => (-r.y1, r.x0, -r.y0, r.x1),
        };
        PageRect {
            x0,
            y0,
            x1,
            y1,
            ..r
        }
    }
}

/// The words of a sideways table, turned upright. The words of the page's text are cut where a
/// line would end, so they are made again from the letters.
fn turned_words(pt: &PageText, r: &PageRect, turn: Turn) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    let mut open = false;
    for (c, b) in pt.text.chars().zip(&pt.boxes) {
        // Generated line ends stand between the letters of one word here.
        if c == '\n' || c == '\r' {
            continue;
        }
        let Some(b) = b.filter(|_| !c.is_whitespace()) else {
            open = false;
            continue;
        };
        let (cx, cy) = (f32::midpoint(b[0], b[2]), f32::midpoint(b[1], b[3]));
        if cx < r.x0 || cx > r.x1 || cy < r.y0 || cy > r.y1 {
            open = false;
            continue;
        }
        let rect = turn.upright(PageRect {
            page: r.page,
            x0: b[0],
            y0: b[1],
            x1: b[2],
            y1: b[3],
        });
        let h = rect.height();
        match out.last_mut() {
            Some(w)
                if open
                    && (rect.x0 - w.rect.x1).abs() < h * 0.25
                    && (f32::midpoint(rect.y0, rect.y1) - f32::midpoint(w.rect.y0, w.rect.y1))
                        .abs()
                        < h * 0.6 =>
            {
                w.hyphen = c == '\u{ad}';
                if !w.hyphen {
                    w.text.push(c);
                }
                w.rect = w.rect.union(&rect);
            }
            _ => out.push(Word {
                text: c.to_string(),
                rect,
                hyphen: false,
            }),
        }
        open = true;
    }
    out
}

fn words_in(pt: &PageText, r: &PageRect) -> Vec<Word> {
    let chars: Vec<char> = pt.text.chars().collect();
    pt.words
        .iter()
        .filter(|w| {
            let (cx, cy) = (
                f32::midpoint(w.rect.x0, w.rect.x1),
                f32::midpoint(w.rect.y0, w.rect.y1),
            );
            cx >= r.x0 && cx <= r.x1 && cy >= r.y0 && cy <= r.y1
        })
        .map(|w| {
            let text: String = chars[w.start as usize..(w.end as usize).min(chars.len())]
                .iter()
                .collect();
            Word {
                hyphen: text.trim_end().ends_with('\u{ad}'),
                text: text.replace('\u{ad}', ""),
                rect: w.rect,
            }
        })
        .filter(|w| !w.text.trim().is_empty())
        .collect()
}

/// The number in a cell: "1.2e-3", "45 %", "−0.7 ± 0.1" → −0.7, "1,234.5" → 1234.5, and a
/// coefficient with its error in brackets, "0.21*** (0.03)" → 0.21.
#[must_use]
pub fn value(text: &str) -> Option<f64> {
    if let Some(first) = regression::without_error(text) {
        return number(first);
    }
    number(text)
}

fn number(text: &str) -> Option<f64> {
    static NUM: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^[(\[]?([-+]?\d+(?:\.\d+)?(?:[eE][-+]?\d+)?)\s*%?[)\]]?$")
            .unwrap_or_else(|_| unreachable!())
    });
    let t = text
        .trim()
        .replace(['\u{2212}', '\u{2013}'], "-")
        .replace(',', "")
        .split(['±', '\u{00b1}'])
        .next()
        .unwrap_or("")
        .trim()
        .trim_end_matches(['*', '†', '‡'])
        .to_string();
    NUM.captures(&t).and_then(|c| c[1].parse().ok())
}

fn unit(header: &str) -> Option<String> {
    static U: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"[(\[]([^()\[\]]{1,12})[)\]]\s*$").unwrap_or_else(|_| unreachable!())
    });
    U.captures(header.trim())
        .map(|c| c[1].trim().to_string())
        .filter(|u| !u.chars().all(char::is_numeric))
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Words of a row that belong together: first and last word.
fn phrases(row: &[Word], h: f32) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (i, w) in row.iter().enumerate() {
        if let Some(p) = out.last_mut() {
            let last = &row[p.1];
            // A number and its error in brackets after it ("0.21*** (0.03)") are one entry.
            let error = regression::bracketed(&w.text) && !regression::bracketed(&last.text);
            let both = value(&last.text).is_some() && value(&w.text).is_some() && !error;
            // An interval that opened goes on ("(0.80," and "0.90)"), also after its number.
            let inside = open_bracket(&row[p.0..=p.1]) && !w.text.starts_with(['(', '[']);
            let opens = open_bracket(std::slice::from_ref(w))
                && value(&last.text).is_some()
                && row[i + 1..]
                    .iter()
                    .take(3)
                    .any(|x| x.text.trim_end_matches([',', ';']).ends_with([')', ']']));
            // Between two numbers even a narrow gap is one between columns.
            let near = if both && !inside && !opens {
                h * 0.18
            } else {
                h * 0.72
            };
            if w.rect.x0 - last.rect.x1 < near {
                p.1 = i;
                continue;
            }
        }
        out.push((i, i));
    }
    out
}

/// Whether the last bracket of these words is still open.
fn open_bracket(words: &[Word]) -> bool {
    let last = words
        .iter()
        .flat_map(|w| w.text.chars())
        .rfind(|c| matches!(c, '(' | '[' | ')' | ']'));
    matches!(last, Some('(' | '['))
}

/// Every gap between columns, from left to right. A heading of several lines can lie over a gap
/// the numbers below it leave ("Average annual mitigation" over "2035" and "2055"): such a gap is
/// one when every row of numbers has it, clearly.
fn separators(rows: &[Vec<Word>], h: f32) -> Vec<(f32, f32)> {
    let mut out = gaps_of(rows, h, false);
    let of_numbers = |r: &Vec<Word>| {
        let n = r.iter().filter(|w| value(&w.text).is_some()).count();
        n >= 2 && n * 2 >= r.len()
    };
    let head = rows.iter().take_while(|r| !of_numbers(r)).count();
    if head > 0 {
        for (a, b) in gaps_of(&rows[head..], h, true) {
            if !out.iter().any(|(x, y)| a < *y && *x < b) {
                out.push((a, b));
            }
        }
        out.sort_by(|x, y| x.0.total_cmp(&y.0));
    }
    out
}

/// The gaps the rows leave; `sure`: only those between two numbers in every row, wider than a
/// space inside a number.
fn gaps_of(rows: &[Vec<Word>], h: f32, sure: bool) -> Vec<(f32, f32)> {
    type Row<'a> = (&'a Vec<Word>, Vec<(usize, usize)>);
    let many: Vec<Row> = rows
        .iter()
        .map(|r| (r, phrases(r, h)))
        .filter(|(_, p)| p.len() > 1)
        .collect();
    let crossing = match many.len() {
        _ if sure => 0,
        0..=3 => 0,
        4..=6 => 1,
        n => n * 15 / 100,
    };
    let span = |r: &[Word], p: (usize, usize)| (r[p.0].rect.x0, r[p.1].rect.x1);
    let mut xs: Vec<f32> = many
        .iter()
        .flat_map(|(r, p)| {
            p.iter().flat_map(|p| {
                let (a, b) = span(r, *p);
                [a, b]
            })
        })
        .collect();
    xs.sort_by(f32::total_cmp);
    xs.dedup();
    let mut free: Vec<(f32, f32)> = Vec::new();
    let mut open = false;
    for w in xs.windows(2) {
        let m = f32::midpoint(w[0], w[1]);
        let covered = many
            .iter()
            .filter(|(r, p)| {
                p.iter().any(|p| {
                    let (a, b) = span(r, *p);
                    a < m && m < b
                })
            })
            .count();
        if covered <= crossing {
            match free.last_mut() {
                Some(f) if open => f.1 = w[1],
                _ => free.push((w[0], w[1])),
            }
        }
        open = covered <= crossing;
    }
    let all = free.clone();
    let found: Vec<(f32, f32)> = free
        .into_iter()
        .enumerate()
        .filter(|(at, (a, b))| {
            let m = f32::midpoint(*a, *b);
            let (mut gaps, mut numbers) = (Vec::new(), 0);
            for (r, p) in &many {
                let left = p.iter().rfind(|p| r[p.1].rect.x1 <= m);
                let right = p.iter().find(|p| r[p.0].rect.x0 >= m);
                let crossed = p.iter().any(|p| {
                    let (a, b) = span(r, *p);
                    a < m && m < b
                });
                let (Some(l), Some(q), false) = (left, right, crossed) else {
                    continue;
                };
                gaps.push(r[q.0].rect.x0 - r[l.1].rect.x1);
                numbers +=
                    usize::from(value(&r[l.1].text).is_some() && value(&r[q.0].text).is_some());
            }
            if gaps.is_empty() || (many.len() > 2 && gaps.len() < 2) {
                // Names in the middle of their rows have none of these beside them.
                let from = at.checked_sub(1).map_or(f32::MIN, |i| all[i].1);
                let to = all.get(at + 1).map_or(f32::MAX, |f| f.0);
                return !sure
                    && b - a >= h
                    && grouped::staggered(
                        within(rows, from, *b, h).0,
                        within(rows, *b, to, h).0,
                        h,
                    );
            }
            if sure {
                let all = gaps.len() >= 3 && gaps.len() == many.len() && numbers == gaps.len();
                return all && b - a >= h * 0.5;
            }
            let wide = if numbers * 2 >= gaps.len() {
                h * 0.18
            } else {
                h * 0.6
            };
            b - a >= h * 0.18 && median(gaps) >= wide
        })
        .map(|(_, gap)| gap)
        .collect();
    if sure {
        found
    } else {
        alone_between(rows, found, h)
    }
}

/// The heights of the phrases between two places, and where these begin and end together.
fn within(rows: &[Vec<Word>], from: f32, to: f32, h: f32) -> (Vec<f32>, f32, f32) {
    let (mut ys, mut x0, mut x1) = (Vec::new(), f32::MAX, f32::MIN);
    for r in rows {
        for (i, j) in phrases(r, h) {
            let (left, right) = (r[i].rect.x0, r[j].rect.x1);
            if left >= from && right <= to {
                ys.push(f32::midpoint(r[i].rect.y0, r[i].rect.y1));
                (x0, x1) = (x0.min(left), x1.max(right));
            }
        }
    }
    (ys, x0, x1)
}

/// Columns whose entries never have one beside them: they stand in a gap, and those of the column
/// before it are each in the middle between two of them ("3.90" beside "2017: 10.57" and
/// "2018: 26.04").
fn alone_between(rows: &[Vec<Word>], gaps: Vec<(f32, f32)>, h: f32) -> Vec<(f32, f32)> {
    let mut out: Vec<(f32, f32)> = Vec::new();
    for (a, b) in gaps {
        let from = out.last().map_or(f32::MIN, |g| g.1);
        let (own, x0, x1) = within(rows, a, b, h);
        let more = own.len() >= 3 && {
            let (left, ..) = within(rows, from, a, h);
            left.len() < own.len() && grouped::staggered(left, own, h)
        };
        if more {
            out.extend([(a, x0), (x1, b)]);
        } else {
            out.push((a, b));
        }
    }
    out
}

/// Words with their column, and how many columns there are. Neighbouring columns that are never
/// filled in the same row are one (entries of one column that stand apart).
fn join_columns(
    rows: Vec<Vec<Word>>,
    cuts: &[(f32, f32)],
    h: f32,
) -> (Vec<Vec<(usize, Word)>>, usize) {
    let column = |r: &[Word], first: usize, last: usize| {
        let x = begin(r, first, last, h);
        // What begins in a gap and reaches the column behind it belongs there ("Make with policy"
        // over "4/4" at its right end).
        let (left, right) = (r[first].rect.x0, r[last].rect.x1);
        let reaches = |a: f32, b: f32| left > a && right > b;
        cuts.iter()
            .filter(|(a, b)| x > f32::midpoint(*a, *b) || reaches(*a, *b))
            .count()
    };
    let mut out: Vec<Vec<(usize, Word)>> = rows
        .into_iter()
        .map(|r| {
            let mut at = vec![0; r.len()];
            for (first, last) in phrases(&r, h) {
                let gaps: Vec<f32> = (first..last)
                    .map(|i| r[i + 1].rect.x0 - r[i].rect.x1)
                    .collect();
                // The space between two words of this line.
                let usual = gaps.iter().copied().fold(f32::MAX, f32::min).max(h * 0.15);
                let mut start = first;
                // A phrase over a gap stays whole (a heading of several columns), unless it is
                // itself wider apart there or says the same of both.
                for i in first..last {
                    let (a, b) = (r[i].rect.x1, r[i + 1].rect.x0);
                    let here = cuts.iter().any(|(x0, x1)| a < *x1 && b > *x0);
                    let wider = gaps.len() > 1 && b - a > usual * 1.6;
                    if here && (wider || said_twice(&r[start..=i], &r[i + 1..=last])) {
                        at[start..=i].fill(column(&r, start, i));
                        start = i + 1;
                    }
                }
                at[start..=last].fill(column(&r, start, last));
            }
            at.into_iter().zip(r).collect()
        })
        .collect();
    let mut n = cuts.len() + 1;
    let mut c = 0;
    while c + 1 < n {
        let filled = |row: &[(usize, Word)], c: usize| row.iter().any(|(at, _)| *at == c);
        let both = out.iter().any(|r| filled(r, c) && filled(r, c + 1));
        let first = out.iter().filter(|r| filled(r, c)).count();
        let second = out.iter().filter(|r| filled(r, c + 1)).count();
        if first > 0 && second > 0 && (both || grouped::between(&out, c, c + 1, h)) {
            c += 1;
            continue;
        }
        for (at, _) in out.iter_mut().flatten() {
            if *at > c {
                *at -= 1;
            }
        }
        n -= 1;
    }
    (out, n)
}

/// Whether two parts of a phrase name two columns alike: "ν = 0.1" and "ν = 0.01".
fn said_twice(a: &[Word], b: &[Word]) -> bool {
    a.len() > 1 && a.len() == b.len() && a[0].text.trim() == b[0].text.trim()
}

/// Where a phrase stands: the middle of it, or of its beginning when it is long.
fn begin(r: &[Word], first: usize, last: usize, h: f32) -> f32 {
    let (a, b) = (r[first].rect.x0, r[last].rect.x1);
    f32::midpoint(a, b.min(a + h * 4.0))
}

/// A table from the words inside `object.rect`.
#[must_use]
#[allow(clippy::too_many_lines)] // rows, columns, cells, headers, units, CSV in one pass
pub fn table(pt: &PageText, object: &DocObject) -> Table {
    let turn = Turn::of(pt, &object.rect);
    let mut ws = if turn == Turn::Upright {
        words_in(pt, &object.rect)
    } else {
        turned_words(pt, &object.rect, turn)
    };
    // A box that reaches over its caption: the caption is no heading.
    if let Some(cap) = object
        .caption_rect
        .filter(|c| turn == Turn::Upright && c.height() < object.rect.height() * 0.5)
    {
        ws.retain(|w| {
            let y = f32::midpoint(w.rect.y0, w.rect.y1);
            let x = f32::midpoint(w.rect.x0, w.rect.x1);
            y < cap.y0 || y > cap.y1 || x < cap.x0 || x > cap.x1
        });
    }
    let area = turn.upright(object.rect);
    // Rows: words whose vertical centres are close.
    let h = median(ws.iter().map(|w| w.rect.height()).collect()).max(4.0);
    let mut sorted = ws.clone();
    sorted.sort_by(|a, b| {
        f32::midpoint(a.rect.y0, a.rect.y1).total_cmp(&f32::midpoint(b.rect.y0, b.rect.y1))
    });
    let mut rows: Vec<Vec<Word>> = Vec::new();
    for w in sorted {
        let cy = f32::midpoint(w.rect.y0, w.rect.y1);
        match rows.last_mut() {
            Some(r)
                if (cy
                    - median(
                        r.iter()
                            .map(|x| f32::midpoint(x.rect.y0, x.rect.y1))
                            .collect(),
                    ))
                .abs()
                    < h * 0.55 =>
            {
                r.push(w);
            }
            _ => rows.push(vec![w]),
        }
    }
    for r in &mut rows {
        r.sort_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
    }
    let cuts = separators(&rows, h);
    let (rows, n) = join_columns(rows, &cuts, h);
    let rows = wrapped::rows(&rows, n, h).unwrap_or(rows);
    let rows = grouped::rows(grouped::close_brackets(rows), n, h);
    let cols: Vec<(f32, f32)> = (0..n)
        .map(|c| {
            let own = rows.iter().flatten().filter(|(at, _)| *at == c);
            let (a, b) = own.fold((f32::MAX, f32::MIN), |(a, b), (_, w)| {
                (a.min(w.rect.x0), b.max(w.rect.x1))
            });
            if a <= b { (a, b) } else { (area.x0, area.x1) }
        })
        .collect();
    let page = tight(&pt.text);
    let mut grid: Vec<Vec<Cell>> = Vec::new();
    // Left and right edge of the words of each cell.
    let mut extents: Vec<Vec<Option<(f32, f32)>>> = Vec::new();
    for r in rows {
        let mut cells: Vec<Cell> = cols
            .iter()
            .map(|c| Cell {
                text: String::new(),
                value: None,
                rect: PageRect {
                    page: object.rect.page,
                    x0: c.0,
                    x1: c.1,
                    y0: f32::MAX,
                    y1: f32::MIN,
                },
                span: 1,
                stars: 0,
                found: true,
            })
            .collect();
        let mut edges: Vec<Option<(f32, f32)>> = vec![None; cols.len()];
        // The lines of each entry, to look for them on the page.
        let mut entry: Vec<Vec<String>> = vec![Vec::new(); cols.len()];
        let mut before: Option<(usize, &Word)> = None;
        for (at, w) in &r {
            let cell = &mut cells[*at];
            let last = before.filter(|(c, _)| c == at).map(|(_, w)| w);
            let new_line = last.is_none_or(|l| {
                (f32::midpoint(l.rect.y0, l.rect.y1) - f32::midpoint(w.rect.y0, w.rect.y1)).abs()
                    > h * 0.7
            });
            if last.is_some_and(|l| new_line && l.hyphen) {
                // "Sub-" and "Saharan" keep their hyphen, "regenera-" and "tion" do not.
                if w.text.starts_with(char::is_uppercase) {
                    cell.text.push('-');
                }
            } else if !cell.text.is_empty() {
                cell.text.push(' ');
            }
            match entry[*at].last_mut() {
                Some(l) if !new_line => l.push_str(w.text.trim()),
                _ => entry[*at].push(w.text.trim().to_string()),
            }
            before = Some((*at, w));
            cell.text.push_str(w.text.trim());
            cell.rect.y0 = cell.rect.y0.min(w.rect.y0);
            cell.rect.y1 = cell.rect.y1.max(w.rect.y1);
            edges[*at] = Some(edges[*at].map_or((w.rect.x0, w.rect.x1), |(a, b)| {
                (a.min(w.rect.x0), b.max(w.rect.x1))
            }));
        }
        let (y0, y1) = r.iter().fold((f32::MAX, f32::MIN), |(a, b), (_, w)| {
            (a.min(w.rect.y0), b.max(w.rect.y1))
        });
        for c in &mut cells {
            if c.text.is_empty() {
                c.rect.y0 = y0;
                c.rect.y1 = y1;
            }
            c.value = value(&c.text);
            c.stars = regression::stars(&c.text);
        }
        for (c, lines) in cells.iter_mut().zip(&entry) {
            c.found = lines.len() > 1 && lines.iter().all(|l| page.contains(&tight(l)));
        }
        grid.push(cells);
        extents.push(edges);
    }
    // Notes at the foot of the box ("Note: …", "* p < 0.05") are not rows.
    let joined = |row: &Vec<Cell>| {
        row.iter()
            .map(|c| c.text.as_str())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut notes: Vec<String> = Vec::new();
    if let Some(i) = grid
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, r)| regression::is_note(&joined(r)))
        .map(|(i, _)| i)
    {
        notes = grid[i..].iter().map(joined).collect();
        grid.truncate(i);
        extents.truncate(i);
    }
    if turn == Turn::Upright {
        notes.extend(notes_below(pt, &object.rect, h));
    }
    // Header rows: leading rows where most filled cells are not numbers, before numeric rows.
    // Model numbers "(1) (2)" are a header.
    let numeric = |row: &Vec<Cell>| {
        let filled: Vec<&Cell> = row.iter().filter(|c| !c.text.is_empty()).collect();
        !regression::model_numbers(row)
            && !filled.is_empty()
            && filled.iter().filter(|c| c.value.is_some()).count() * 2 >= filled.len()
    };
    // A heading without gaps needs no second row, unless that row has no name of its own
    // (the rest of the heading) or holds units.
    let whole = grid
        .first()
        .is_some_and(|r| r.iter().all(|c| !c.text.is_empty()));
    let data = |row: &Vec<Cell>| {
        whole
            && !regression::model_numbers(row)
            && row
                .first()
                .is_some_and(|c| !c.text.is_empty() && !c.text.starts_with(['(', '[']))
    };
    let header_rows = if grid.iter().any(&numeric) {
        let rows = grid
            .iter()
            .enumerate()
            .take_while(|(i, r)| !numeric(r) && (*i == 0 || !data(r)))
            .count();
        // A heading in narrow columns has more lines, none of them with a name.
        let lines = grid.iter().take(rows).skip(1);
        let narrow = rows <= 6 && lines.clone().all(|r| r[0].text.is_empty());
        let rows = if narrow { rows } else { rows.min(3) };
        let named = counts_columns(&grid, rows) || years(&grid, rows);
        u32::try_from(rows + usize::from(named)).unwrap_or(0)
    } else {
        u32::from(!grid.is_empty())
    };
    merge_header_cells(&mut grid, &extents, &cols, header_rows as usize);
    centre_header_cells(&mut grid, &extents, &cols, header_rows as usize, h);
    // An entry over several lines is found when each line is.
    let by_line: Vec<bool> = grid.iter().flatten().map(|c| c.found).collect();
    check_cells(&mut grid, &page);
    for (c, found) in grid.iter_mut().flatten().zip(by_line) {
        c.found |= found;
        c.rect = turn.on_page(c.rect);
    }
    let units = (0..cols.len())
        .map(|ci| {
            grid.iter()
                .take(header_rows as usize)
                .find_map(|r| unit(&r[ci].text))
        })
        .collect();
    let csv = grid
        .iter()
        .map(|r| {
            r.iter()
                .map(|c| csv_field(&c.text))
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect::<Vec<_>>()
        .join("\r\n");
    let (kinds, regression) = regression::kinds(&grid, header_rows as usize);
    Table {
        object: object.clone(),
        page: object.rect.page,
        rows: grid,
        header_rows,
        units,
        csv,
        kinds,
        notes,
        regression,
    }
}

/// Whether row `at` numbers the columns ("Layer 1 2 3", "Nn 2 5 10", "Noise 0% 1% 5%"): a name,
/// then numbers that only rise, with values of another kind below and nothing above that names
/// the columns.
fn counts_columns(grid: &[Vec<Cell>], at: usize) -> bool {
    // The numbers of a row that begins with a name, and whether they are 1, 2, 3 …
    let counts = |row: &[Cell]| -> Option<bool> {
        let mut filled = row.iter().filter(|c| !c.text.trim().is_empty());
        let name = filled.next()?;
        let named = name.value.is_none() && name.text.chars().any(char::is_alphabetic);
        let rest: Vec<&Cell> = filled.collect();
        let n: Vec<f64> = rest.iter().filter_map(|c| c.value).collect();
        // Beside the numbers there may be a heading in words, but no blank.
        let whole = row
            .iter()
            .rev()
            .take_while(|c| c.text.trim().is_empty())
            .count()
            == 0;
        (named
            && whole
            && n.len() >= 3
            && n.len() + 2 >= rest.len()
            && rest.iter().all(|c| !c.text.contains(['±', '(', '*']))
            && n.windows(2).all(|w| w[0] < w[1]))
        .then(|| n.windows(2).all(|w| (w[1] - w[0] - 1.0).abs() < 1e-9))
    };
    let titled = |row: &Vec<Cell>| row.iter().filter(|c| !c.text.is_empty()).count() <= 1;
    let (Some(row), Some(next)) = (grid.get(at), grid.get(at + 1)) else {
        return false;
    };
    let Some(consecutive) = counts(row) else {
        return false;
    };
    // Rows that rise as well are values like these.
    let below: Vec<&Vec<Cell>> = grid[at + 1..].iter().filter(|r| !titled(r)).collect();
    let rising = below.iter().filter(|r| counts(r).is_some()).count();
    counts(next).is_none()
        && rising < below.len().max(1)
        && (consecutive || grid[..at].iter().all(titled))
}

/// Whether row `at` holds the years of the columns: nothing but years, no name of its own, a
/// heading above it and named rows below.
fn years(grid: &[Vec<Cell>], at: usize) -> bool {
    let (Some(row), Some(next)) = (grid.get(at), grid.get(at + 1)) else {
        return false;
    };
    let year = |c: &Cell| {
        let t = c.text.trim();
        t.len() == 4 && t.parse().is_ok_and(|y: u32| (1800..=2200).contains(&y))
    };
    let filled: Vec<&Cell> = row.iter().filter(|c| !c.text.is_empty()).collect();
    at > 0
        && filled.len() >= 2
        && filled.iter().all(|c| year(c))
        && row.first().is_some_and(|c| c.text.is_empty())
        && next.first().is_some_and(|c| !c.text.is_empty())
}

/// A header cell whose words lie over several columns' entries covers them (`span`) when their
/// header cells are empty; the covered cells get `span` 0, and the text moves to the first column
/// it covers. Columns are measured on the rows below the header.
fn merge_header_cells(
    grid: &mut [Vec<Cell>],
    extents: &[Vec<Option<(f32, f32)>>],
    cols: &[(f32, f32)],
    header_rows: usize,
) {
    let n = cols.len();
    let body: Vec<(f32, f32)> = (0..n)
        .map(|c| {
            extents
                .iter()
                .skip(header_rows)
                .filter_map(|r| r[c])
                .fold(None, |acc: Option<(f32, f32)>, (a, b)| {
                    Some(acc.map_or((a, b), |(x, y)| (x.min(a), y.max(b))))
                })
                .unwrap_or(cols[c])
        })
        .collect();
    for r in 0..header_rows.min(grid.len()) {
        for c in 0..n {
            let Some((left, right)) = extents[r][c] else {
                continue;
            };
            let over = |k: usize| body[k].0 < right && body[k].1 > left;
            let free = |grid: &[Vec<Cell>], k: usize| {
                k == c
                    || (grid[r][k].text.is_empty()
                        && grid[r][k].span == 1
                        && extents[r][k].is_none())
            };
            let covered: Vec<usize> = (0..n).filter(|&k| over(k)).collect();
            let (Some(&start), Some(&last)) = (covered.first(), covered.last()) else {
                continue;
            };
            if last == start || !(start..=last).all(|k| free(grid, k)) {
                continue;
            }
            if start != c {
                let text = std::mem::take(&mut grid[r][c].text);
                let (y0, y1) = (grid[r][c].rect.y0, grid[r][c].rect.y1);
                let found = std::mem::take(&mut grid[r][c].found);
                let first = &mut grid[r][start];
                first.text = text;
                first.found = found;
                first.rect.y0 = y0;
                first.rect.y1 = y1;
                first.value = None;
                grid[r][c].value = None;
            }
            let x1 = grid[r][last].rect.x1;
            grid[r][start].span = u32::try_from(last - start + 1).unwrap_or(1);
            grid[r][start].rect.x1 = x1;
            for covered in &mut grid[r][start + 1..=last] {
                covered.span = 0;
            }
        }
    }
}

/// A heading printed in the middle over several columns ("F336W" over "Exp" and "Depth") covers
/// them although its few letters stand over one of them only, or over the gap: of all neighbours
/// without a heading, those whose middle is the heading's.
fn centre_header_cells(
    grid: &mut [Vec<Cell>],
    extents: &[Vec<Option<(f32, f32)>>],
    cols: &[(f32, f32)],
    header_rows: usize,
    h: f32,
) {
    let n = cols.len();
    for r in 0..header_rows.min(grid.len()).saturating_sub(1) {
        // The columns by what stands below the heading.
        let below: Vec<(f32, f32)> = (0..n)
            .map(|c| {
                let own = extents[r + 1..].iter().filter_map(|x| x[c]);
                own.reduce(|(a, b), (x, y)| (a.min(x), b.max(y)))
                    .unwrap_or(cols[c])
            })
            .collect();
        let mut ranges: Vec<(usize, usize, usize)> = Vec::new();
        for c in 0..n {
            let Some((left, right)) = extents[r][c].filter(|_| grid[r][c].span == 1) else {
                continue;
            };
            if grid[r + 1][c].text.is_empty() {
                continue;
            }
            let free = |k: usize| {
                grid[r][k].text.is_empty()
                    && grid[r][k].span == 1
                    && !grid[r + 1][k].text.is_empty()
            };
            let off = |a: usize, b: usize| {
                (f32::midpoint(below[a].0, below[b].1) - f32::midpoint(left, right)).abs()
            };
            let first = (1..c).rev().take_while(|&k| free(k)).last().unwrap_or(c);
            let last = (c + 1..n).take_while(|&k| free(k)).last().unwrap_or(c);
            let best = (first..=c)
                .flat_map(|a| (c..=last).map(move |b| (a, b)))
                .min_by(|x, y| off(x.0, x.1).total_cmp(&off(y.0, y.1)));
            if let Some((a, b)) = best
                && a < b
                && off(a, b) < h
                && off(a, b) + h * 0.5 < off(c, c)
            {
                ranges.push((a, c, b));
            }
        }
        let clear =
            |x: &(usize, usize, usize)| ranges.iter().all(|y| x == y || x.2 < y.0 || y.2 < x.0);
        for &(a, c, b) in ranges.iter().filter(|x| clear(x)) {
            if a != c {
                let row = &mut grid[r];
                let text = std::mem::take(&mut row[c].text);
                let (y0, y1) = (row[c].rect.y0, row[c].rect.y1);
                row[c].value = None;
                row[a].text = text;
                row[a].found = row[c].found;
                row[a].rect.y0 = y0;
                row[a].rect.y1 = y1;
            }
            grid[r][a].rect.x1 = cols[b].1;
            grid[r][a].span = u32::try_from(b - a + 1).unwrap_or(1);
            for k in &mut grid[r][a + 1..=b] {
                k.span = 0;
            }
        }
    }
}

/// Text without spaces, for comparing what a cell says with the page.
fn tight(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{ad}')
        .collect()
}

/// A cell is found when its text stands in the page's text in that order (spaces aside).
fn check_cells(grid: &mut [Vec<Cell>], page: &str) {
    for c in grid.iter_mut().flatten() {
        let t = tight(&c.text);
        c.found = t.is_empty() || page.contains(&t);
    }
}

/// Notes printed just under a table box: lines from one that begins like a note, while they stand
/// close together and within the table's width.
fn notes_below(pt: &PageText, rect: &PageRect, h: f32) -> Vec<String> {
    let chars: Vec<char> = pt.text.chars().collect();
    let mut lines: Vec<(&ep_document_contract::TextSpan, String)> = pt
        .lines
        .iter()
        .filter(|l| {
            l.rect.y0 >= rect.y1 - h * 0.3
                && l.rect.y0 <= rect.y1 + h * 6.0
                && l.rect.x0 < rect.x1
                && l.rect.x1 > rect.x0
        })
        .map(|l| {
            let text: String = chars[l.start as usize..(l.end as usize).min(chars.len())]
                .iter()
                .collect();
            (l, text.trim().to_string())
        })
        .filter(|(_, t)| !t.is_empty())
        .collect();
    lines.sort_by(|a, b| a.0.rect.y0.total_cmp(&b.0.rect.y0));
    let Some(first) = lines.iter().position(|(_, t)| regression::is_note(t)) else {
        return vec![];
    };
    // The first note must be the first line under the box (nothing else in between).
    if first > 0 || lines[0].0.rect.y0 > rect.y1 + h * 2.5 {
        return vec![];
    }
    let mut out: Vec<String> = Vec::new();
    let mut last = lines[0].0.rect.y1;
    for (l, t) in &lines {
        if l.rect.y0 - last > h * 1.2 {
            break;
        }
        last = l.rect.y1;
        // A new note starts a new entry; other lines go on the one before.
        match out.last_mut() {
            Some(prev) if !regression::is_note(t) => {
                prev.push(' ');
                prev.push_str(t);
            }
            _ => out.push(t.clone()),
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::float_cmp)]
mod tests {
    use super::super::testing::page;
    use super::*;
    use ep_document_contract::ObjectKind;

    #[test]
    fn values() {
        assert_eq!(value("1.2e-3"), Some(0.0012));
        assert_eq!(value("45 %"), Some(45.0));
        assert_eq!(value("\u{2212}0.7 ± 0.1"), Some(-0.7));
        assert_eq!(value("1,234.5"), Some(1234.5));
        assert_eq!(value("(12)"), Some(12.0));
        assert_eq!(value("PINN"), None);
    }

    fn read(lines: &[(&str, f32)]) -> Vec<Vec<String>> {
        let lines: Vec<(&str, f32, f32, f32)> =
            lines.iter().map(|(t, y)| (*t, 100.0, *y, 10.0)).collect();
        let p = page(1, &lines);
        let obj = DocObject {
            id: "p1-table-1".into(),
            kind: ObjectKind::Table,
            rect: PageRect {
                page: 1,
                x0: 90.0,
                y0: 95.0,
                x1: 600.0,
                y1: 400.0,
            },
            label: None,
            number: None,
            text: None,
            caption_rect: None,
            score: 1.0,
            order: 0,
            parts: Vec::new(),
            panels: Vec::new(),
            doubtful: false,
        };
        table(&p, &obj)
            .rows
            .iter()
            .map(|r| r.iter().map(|c| c.text.clone()).collect())
            .collect()
    }

    #[test]
    fn steps_and_percent_over_the_columns_are_a_heading() {
        let p = page(
            1,
            &[
                ("Noise    0%     1%     5%     10%", 100.0, 100.0, 10.0),
                ("theta    0.17   1.82   1.40   4.67", 100.0, 114.0, 10.0),
                ("kappa    0.15   0.30   0.10   1.98", 100.0, 128.0, 10.0),
            ],
        );
        assert_eq!(table(&p, &object(1)).header_rows, 1);
    }

    #[test]
    fn a_heading_covers_the_columns_it_stands_in_the_middle_of() {
        let p = page(
            1,
            &[
                ("Case          Red            Blue", 100.0, 96.0, 8.0),
                ("         Time   Depth     Time   Depth", 100.0, 108.0, 8.0),
                ("A        2400    27.1     4788    26.0", 100.0, 120.0, 8.0),
                ("B        3000    28.2     1200    25.5", 100.0, 132.0, 8.0),
            ],
        );
        let t = table(&p, &object(1));
        let spans: Vec<u32> = t.rows[0].iter().map(|c| c.span).collect();
        assert_eq!(spans, [1, 2, 0, 2, 0], "{}", t.csv);
        assert_eq!(t.rows[0][1].text, "Red");
        assert_eq!(t.rows[0][3].text, "Blue");
    }

    #[test]
    fn a_wide_heading_ends_over_its_narrow_column() {
        let t = read(&[
            ("Case       Full build  Make with rules  Content", 100.0),
            ("Edit             4/4              3/4      4/4", 114.0),
            ("New              4/4              2/4      4/4", 128.0),
            ("Old              4/4              1/4      4/4", 142.0),
            ("Missing          4/4              0/4      4/4", 156.0),
            ("Moved            4/4              4/4      4/4", 170.0),
            ("Renamed          4/4              4/4      4/4", 184.0),
        ]);
        assert_eq!(t[0], ["Case", "Full build", "Make with rules", "Content"]);
        assert_eq!(t[1], ["Edit", "4/4", "3/4", "4/4"]);
    }

    #[test]
    fn a_heading_over_columns_does_not_join_them() {
        let t = read(&[
            ("Model      Burgers with two values      Advection", 100.0),
            ("           nu=0.1       nu=0.01        beta=0.1", 114.0),
            ("U-Net      0.1548       0.2222         0.0897", 128.0),
            ("DeepONet   0.0687       0.1758         0.0194", 142.0),
            ("FNO        0.0171       0.0492         0.0125", 156.0),
            ("ResNet     0.0383       0.0843         0.0413", 170.0),
            ("Other      0.0061       0.0180         0.0120", 184.0),
        ]);
        assert_eq!(t[2], ["U-Net", "0.1548", "0.2222", "0.0897"], "{t:?}");
        assert!(
            t[0].contains(&"Burgers with two values".to_string()),
            "{t:?}"
        );
    }

    #[test]
    fn an_interval_is_one_entry() {
        let t = read(&[
            ("Variable    Overall  (95% CI)       P", 100.0),
            ("Carriage    0.004    (0.002, 0.007) 0.02", 114.0),
            ("Smoking     0.008    (0.005, 0.013) 0.01", 128.0),
            ("Age         0.021    (0.015, 0.031) 0.40", 142.0),
            ("Sex         0.005    (0.003, 0.007) 0.33", 156.0),
        ]);
        assert!(
            t[1].iter().any(|c| c.contains("(0.002, 0.007)")),
            "both ends of an interval stay together: {t:?}"
        );
        assert_eq!(t[1].last().map(String::as_str), Some("0.02"), "{t:?}");
    }

    #[test]
    fn short_rows_set_close_together_stay_rows() {
        let t = read(&[
            ("Parameter            Value", 100.0),
            ("Optimizer            Adam", 124.0),
            ("Learning rate        0.001", 136.0),
            ("Activation           tanh", 148.0),
            ("Batch size           2048", 160.0),
            ("Hidden layers        2", 184.0),
            ("Neurons per layer    64", 208.0),
        ]);
        assert!(
            t.contains(&vec!["Learning rate".into(), "0.001".into()]),
            "{t:?}"
        );
        assert!(
            t.contains(&vec!["Batch size".into(), "2048".into()]),
            "{t:?}"
        );
    }

    #[test]
    fn a_caption_inside_the_box_is_no_heading() {
        let p = page(
            1,
            &[
                ("Table 1: Training time", 100.0, 100.0, 10.0),
                ("Network      Time", 100.0, 116.0, 10.0),
                ("PhysNet      4.1", 100.0, 130.0, 10.0),
                ("PINN         5.2", 100.0, 144.0, 10.0),
            ],
        );
        let mut o = object(1);
        o.rect.y1 = 170.0;
        o.caption_rect = Some(PageRect {
            page: 1,
            x0: 95.0,
            y0: 98.0,
            x1: 390.0,
            y1: 112.0,
        });
        let t = table(&p, &o);
        assert_eq!(t.rows[0][0].text, "Network");
        assert_eq!((t.header_rows, t.rows.len()), (1, 3));
    }

    #[test]
    fn entries_of_one_column_that_stand_apart_are_one_column() {
        let t = read(&[
            ("Parameter         Value    Description", 100.0),
            ("layers        2            Number of layers", 114.0),
            ("width         256          Size of a layer", 128.0),
            ("rate          0.0003       Learning rate", 142.0),
        ]);
        assert!(t.iter().all(|r| r.len() == 3), "{t:?}");
        assert_eq!(t[2], ["width", "256", "Size of a layer"]);
    }

    /// A table where the lines of a page stand.
    fn object(page: u32) -> DocObject {
        DocObject {
            id: format!("p{page}-table-1"),
            kind: ObjectKind::Table,
            rect: PageRect {
                page,
                x0: 90.0,
                y0: 95.0,
                x1: 400.0,
                y1: 145.0,
            },
            label: Some("Table 1".into()),
            number: Some("1".into()),
            text: None,
            caption_rect: None,
            score: 1.0,
            order: 0,
            parts: Vec::new(),
            panels: Vec::new(),
            doubtful: false,
        }
    }

    #[test]
    fn a_row_with_words_below_a_whole_heading_is_not_a_heading() {
        let words = page(
            1,
            &[
                ("Parameter         Value", 100.0, 100.0, 10.0),
                ("Optimizer         Adam", 100.0, 114.0, 10.0),
                ("Learning rate     0.001", 100.0, 128.0, 10.0),
                ("Batch size        2048", 100.0, 142.0, 10.0),
            ],
        );
        let t = table(&words, &object(1));
        assert_eq!(t.header_rows, 1, "{}", t.csv);
    }

    #[test]
    fn a_heading_that_says_the_same_of_two_columns_is_two() {
        let words = page(
            1,
            &[
                ("Model        Burgers", 100.0, 100.0, 10.0),
                ("             n = 0.1 n = 0.2", 100.0, 114.0, 10.0),
                ("U-Net        0.162   0.225", 100.0, 128.0, 10.0),
                ("FNO          0.015   0.044", 100.0, 142.0, 10.0),
                ("MLP          0.013   0.039", 100.0, 156.0, 10.0),
            ],
        );
        let mut o = object(1);
        o.rect.y1 = 170.0;
        let t = table(&words, &o);
        assert!(t.csv.contains(",n = 0.1,n = 0.2"), "{}", t.csv);
    }

    #[test]
    fn years_under_a_heading_name_their_columns() {
        // The heading of two lines lies over both of its years.
        let words = page(
            1,
            &[
                (
                    "          Annual mitigation   Annual costs",
                    100.0,
                    100.0,
                    10.0,
                ),
                (
                    "          of the whole world  in billion USD",
                    100.0,
                    114.0,
                    10.0,
                ),
                (
                    "          2035     2055       2035     2055",
                    100.0,
                    128.0,
                    10.0,
                ),
                (
                    "Low       0.6      0.7        1.1      1.9",
                    100.0,
                    142.0,
                    10.0,
                ),
                (
                    "Middle    2.1      2.3        15.7     26.9",
                    100.0,
                    156.0,
                    10.0,
                ),
                (
                    "High      5.0      6.0        177.5    392.7",
                    100.0,
                    170.0,
                    10.0,
                ),
            ],
        );
        let mut o = object(1);
        o.rect.y1 = 190.0;
        let t = table(&words, &o);
        assert_eq!(t.header_rows, 3, "{}", t.csv);
        assert!(t.csv.ends_with("High,5.0,6.0,177.5,392.7"), "{}", t.csv);
        assert!(t.csv.contains(",2035,2055,2035,2055"), "{}", t.csv);
    }

    #[test]
    fn a_row_that_numbers_the_columns_is_the_heading() {
        let lines = |head: &'static str, first: &'static str| {
            page(
                1,
                &[
                    (head, 100.0, 100.0, 10.0),
                    (first, 100.0, 114.0, 10.0),
                    ("L2        31.54%    21.98%    12.21%", 100.0, 128.0, 10.0),
                    ("Time      1528.5    4885.1    8192.6", 100.0, 142.0, 10.0),
                ],
            )
        };
        let of = |head, first| table(&lines(head, first), &object(1)).header_rows;
        let t = table(
            &page(
                1,
                &[
                    ("Layer     1         2         3", 100.0, 100.0, 10.0),
                    ("L2        31.54%    21.98%    12.21%", 100.0, 114.0, 10.0),
                    ("Time      1528.5    4885.1    8192.6", 100.0, 128.0, 10.0),
                ],
            ),
            &object(1),
        );
        assert_eq!(t.header_rows, 1, "{}", t.csv);
        // Columns that have names already: a row of rising numbers is data.
        assert_eq!(
            of(
                "Model     MLP       PhysNet   LSTM",
                "Epochs    10        20        30"
            ),
            1
        );
        // Numbers that do not only rise are data.
        assert_eq!(
            of(
                "Epochs    10        30        20",
                "Batch     8         4         2"
            ),
            0
        );
    }

    #[test]
    fn grid_header_units_csv() {
        let p = page(
            4,
            &[
                ("Model      Error (K)     Time [s]", 100.0, 100.0, 10.0),
                ("PINN       0.42          12", 100.0, 114.0, 10.0),
                ("LSTM, v2   0.87          9.5", 100.0, 128.0, 10.0),
            ],
        );
        let obj = object(4);
        let t = table(&p, &obj);
        assert_eq!(t.rows.len(), 3);
        assert_eq!(
            t.rows[0].len(),
            3,
            "{:?}",
            t.rows[0].iter().map(|c| &c.text).collect::<Vec<_>>()
        );
        assert_eq!(t.header_rows, 1);
        assert_eq!(t.rows[1][1].value, Some(0.42));
        assert_eq!(t.units, vec![None, Some("K".into()), Some("s".into())]);
        assert!(t.csv.contains("\"LSTM, v2\",0.87,9.5"));
    }

    /// A whole table from lines at `y`, in a box from 95 to `bottom`.
    fn whole(lines: &[(&str, f32)], bottom: f32) -> Table {
        let lines: Vec<(&str, f32, f32, f32)> =
            lines.iter().map(|(t, y)| (*t, 100.0, *y, 10.0)).collect();
        let p = page(1, &lines);
        let mut obj = object(1);
        obj.rect.x1 = 600.0;
        obj.rect.y1 = bottom;
        table(&p, &obj)
    }

    fn texts(t: &Table) -> Vec<Vec<&str>> {
        t.rows
            .iter()
            .map(|r| r.iter().map(|c| c.text.as_str()).collect())
            .collect()
    }

    #[test]
    fn a_regression_table_with_errors_below_and_a_note() {
        use ep_document_contract::RowKind::{Data, Error, Header, Statistic};
        let t = whole(
            &[
                ("                  Wage, log (OLS)", 100.0),
                ("Variable        (1)        (2)", 114.0),
                ("Education       0.081***   0.064***", 128.0),
                ("                (0.004)    (0.005)", 142.0),
                ("Experience      0.012**    0.010*", 156.0),
                ("                (0.006)    (0.005)", 170.0),
                ("Observations    1,200      1,180", 184.0),
                ("Year FE         No         Yes", 198.0),
                ("Note: Standard errors in parentheses.", 212.0),
            ],
            225.0,
        );
        assert_eq!(
            texts(&t),
            [
                vec!["", "Wage, log (OLS)", ""],
                vec!["Variable", "(1)", "(2)"],
                vec!["Education", "0.081***", "0.064***"],
                vec!["", "(0.004)", "(0.005)"],
                vec!["Experience", "0.012**", "0.010*"],
                vec!["", "(0.006)", "(0.005)"],
                vec!["Observations", "1,200", "1,180"],
                vec!["Year FE", "No", "Yes"],
            ],
            "{t:?}"
        );
        assert_eq!(t.header_rows, 2);
        assert_eq!([t.rows[0][1].span, t.rows[0][2].span], [2, 0]);
        assert_eq!(
            t.kinds,
            [
                Header, Header, Data, Error, Data, Error, Statistic, Statistic
            ]
        );
        assert!(t.regression);
        assert_eq!(t.rows[2][1].stars, 3);
        assert_eq!(t.rows[2][1].value, Some(0.081));
        assert_eq!(t.notes, ["Note: Standard errors in parentheses."]);
        assert!(t.rows.iter().flatten().all(|c| c.found));
        assert!(!t.csv.contains("Note"));
    }

    #[test]
    fn a_regression_table_with_errors_in_the_same_cell_and_notes_under_it() {
        let t = whole(
            &[
                ("                 Model 1           Model 2", 100.0),
                ("Treatment        0.21*** (0.03)    0.18** (0.07)", 114.0),
                ("Age              -0.01 (0.02)      -0.02 (0.02)", 128.0),
                ("R2               0.31              0.35", 142.0),
                ("Controls         No                Yes", 156.0),
                ("* p<0.1, ** p<0.05, *** p<0.01", 176.0),
                ("Robust standard errors in parentheses,", 190.0),
                ("clustered by school.", 204.0),
            ],
            168.0,
        );
        assert_eq!(
            texts(&t),
            [
                vec!["", "Model 1", "Model 2"],
                vec!["Treatment", "0.21*** (0.03)", "0.18** (0.07)"],
                vec!["Age", "-0.01 (0.02)", "-0.02 (0.02)"],
                vec!["R2", "0.31", "0.35"],
                vec!["Controls", "No", "Yes"],
            ],
            "{t:?}"
        );
        assert_eq!(t.header_rows, 1);
        assert_eq!(t.rows[1][1].value, Some(0.21));
        assert_eq!(t.rows[1][1].stars, 3);
        assert!(t.regression);
        assert_eq!(
            t.notes,
            [
                "* p<0.1, ** p<0.05, *** p<0.01",
                "Robust standard errors in parentheses, clustered by school."
            ]
        );
    }

    #[test]
    fn a_header_over_column_groups_is_one_merged_cell_each() {
        let t = whole(
            &[
                ("               Train set             Test set", 100.0),
                ("Method        Acc      F1          Acc      F1", 114.0),
                ("Baseline      81.2     79.0        78.4     75.1", 128.0),
                ("Ours          88.9     87.5        85.0     83.2", 142.0),
            ],
            155.0,
        );
        assert_eq!(
            texts(&t),
            [
                vec!["", "Train set", "", "Test set", ""],
                vec!["Method", "Acc", "F1", "Acc", "F1"],
                vec!["Baseline", "81.2", "79.0", "78.4", "75.1"],
                vec!["Ours", "88.9", "87.5", "85.0", "83.2"],
            ],
            "{t:?}"
        );
        assert_eq!(t.header_rows, 2);
        let spans: Vec<u32> = t.rows[0].iter().map(|c| c.span).collect();
        assert_eq!(spans, [1, 2, 0, 2, 0]);
        assert!(!t.regression);
        assert_eq!(t.notes, Vec::<String>::new());
    }

    #[test]
    fn a_cell_not_in_the_page_text_in_that_order_is_marked() {
        let mut t = whole(&[("Name   Value", 100.0), ("alpha  0.5", 114.0)], 125.0);
        assert!(t.rows.iter().flatten().all(|c| c.found));
        t.rows[1][1].text = "0.5 alpha".into();
        let p = page(
            1,
            &[
                ("Name   Value", 100.0, 100.0, 10.0),
                ("alpha  0.5", 100.0, 114.0, 10.0),
            ],
        );
        check_cells(&mut t.rows, &tight(&p.text));
        assert!(!t.rows[1][1].found);
    }

    #[test]
    fn an_entry_over_several_lines_is_one_row() {
        // Lines stand 12 points apart, rows 18.
        let t = read(&[
            ("Risk              Where it comes from", 100.0),
            ("Water           Dust and chemicals from the", 118.0),
            ("pollution       mill and from the harbour", 130.0),
            ("Noise           Trucks", 148.0),
        ]);
        assert_eq!(
            t,
            [
                ["Risk", "Where it comes from"],
                [
                    "Water pollution",
                    "Dust and chemicals from the mill and from the harbour"
                ],
                ["Noise", "Trucks"],
            ]
        );
    }

    #[test]
    fn an_entry_beside_the_middle_of_a_long_one_is_in_its_row() {
        let t = read(&[
            ("Kind            What it is", 100.0),
            ("                Collected from the branches of", 120.0),
            ("Firewood", 126.0),
            ("                trees found in the forest", 132.0),
            ("                A product of the sawmill, used", 152.0),
            ("Chips", 158.0),
            ("                for making heat and power", 164.0),
        ]);
        assert_eq!(
            t[1..],
            [
                [
                    "Firewood",
                    "Collected from the branches of trees found in the forest"
                ],
                [
                    "Chips",
                    "A product of the sawmill, used for making heat and power"
                ],
            ]
        );
    }

    #[test]
    fn rows_as_close_as_lines_start_where_every_column_starts() {
        let t = read(&[
            ("Study           What it does", 100.0),
            ("Engels and      Combines the reserve with", 118.0),
            ("others          peak shaving.", 130.0),
            ("Attarha         Uses safe limits for energy", 142.0),
            ("                and for reserve bids.", 154.0),
        ]);
        assert_eq!(
            t[1..],
            [
                [
                    "Engels and others",
                    "Combines the reserve with peak shaving."
                ],
                [
                    "Attarha",
                    "Uses safe limits for energy and for reserve bids."
                ],
            ]
        );
    }

    #[test]
    fn numbers_under_numbers_stay_rows() {
        let t = read(&[
            ("Year         Wood       Paper", 100.0),
            ("2030         0.52       12.1", 118.0),
            ("2050         0.61       14.3", 130.0),
            ("2030         0.33       11.0", 148.0),
            ("2050         0.42       11.9", 160.0),
        ]);
        assert_eq!(t.len(), 5, "{t:?}");
        assert_eq!(t[2], ["2050", "0.61", "14.3"]);
    }

    #[test]
    fn a_table_printed_sideways_is_read_as_after_turning_the_page() {
        let lines = [
            ("Year         Wood       Paper", 100.0),
            ("2030         0.52       12.1", 114.0),
            ("2050         0.61       14.3", 128.0),
        ];
        let upright = whole(&lines, 145.0);
        let words = |t: &Table| -> Vec<Vec<String>> {
            t.rows
                .iter()
                .map(|r| r.iter().map(|c| c.text.clone()).collect())
                .collect()
        };
        for turn in [Turn::Up, Turn::Down] {
            let mut sheet = page(
                1,
                &lines
                    .iter()
                    .map(|(t, y)| (*t, 100.0, *y, 10.0))
                    .collect::<Vec<_>>(),
            );
            let mut obj = object(1);
            obj.rect = PageRect {
                page: 1,
                x0: 80.0,
                y0: 90.0,
                x1: 500.0,
                y1: 145.0,
            };
            let there = |r: PageRect| turn.on_page(r);
            for b in sheet.boxes.iter_mut().flatten() {
                let r = there(PageRect {
                    page: 1,
                    x0: b[0],
                    y0: b[1],
                    x1: b[2],
                    y1: b[3],
                });
                *b = [r.x0, r.y0, r.x1, r.y1];
            }
            // The words of such a page are cut anywhere: they must not be used.
            sheet.words.clear();
            obj.rect = there(obj.rect);
            let t = table(&sheet, &obj);
            assert_eq!(words(&t), words(&upright), "{turn:?}");
            assert!(t.rows.iter().flatten().all(|c| c.found), "{turn:?}");
            let (a, b) = (t.rows[1][1].rect, there(upright.rows[1][1].rect));
            assert!((a.x0 - b.x0).abs() < 1.0 && (a.y0 - b.y0).abs() < 1.0);
        }
    }
}
