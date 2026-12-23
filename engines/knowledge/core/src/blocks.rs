//! What the lines of a page are (`docs/design/smart-passages-2026-12-23.md`): where paragraphs begin,
//! and which lines are of tables or equations. Found by where they stand on the page and by their
//! signs; what Document knows of the page goes first.

use crate::locate::PageChars;
use crate::pages::caption;
use crate::squash;

/// Lines looked at above a table for its caption, and lines of words within a table, at most.
const ABOVE: usize = 24;
/// Lines of it at most when more than labels stand between.
const NEAR: usize = 12;
const WITHIN: usize = 2;
/// Lines of labels right above a table without a caption there, and words of each, at most.
const HEADER: usize = 12;
const LABELS: usize = 9;
/// Numbers a table has at least, and characters of one without a caption.
const NUMBERS: usize = 8;
const UNNAMED: usize = 200;
/// A line may be missing from a section's text; the next one is looked for this far (characters).
const FAR: usize = 1600;
/// Characters of a line that is hardly there twice.
const LONG: usize = 25;

/// What a part of a page is, as Document tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaKind {
    /// A table or code: cut between its lines.
    Rows,
    /// A displayed equation.
    Equation,
    /// A paragraph or the item of a list.
    Paragraph,
}

/// A part of a page.
#[derive(Debug, Clone, Copy)]
pub struct Area {
    /// 1-based page.
    pub page: u32,
    /// What it is.
    pub kind: AreaKind,
    /// `[x0, y0, x1, y1]`.
    pub rect: [f32; 4],
}

/// What a line is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Of {
    Text,
    Equation,
    /// The caption, the header or a row of the table of this number on its page.
    Caption(usize),
    Header(usize),
    Row(usize),
}

/// A line of a page.
#[derive(Debug, Clone)]
pub struct Line {
    text: String,
    of: Of,
    /// A paragraph begins with it.
    begins: bool,
    /// It stands beside the line before it (cells of one row).
    beside: bool,
    at: Option<[f32; 4]>,
}

/// What a unit of text is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UnitKind {
    /// A sentence.
    #[default]
    Sentence,
    /// The caption of a table, its header and a row of it.
    Caption,
    Header,
    Row,
}

/// The smallest piece of a paper that is not cut: a sentence or the row of a table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Unit {
    /// 1-based page.
    pub page: u32,
    /// Its words, white space made one.
    pub text: String,
    /// What it is.
    pub kind: UnitKind,
    /// A paragraph, or a table, begins with it.
    pub begins: bool,
    /// It explains the unit before it, or is an equation that unit leads to.
    pub bound: bool,
}

/// A number, or what stands for one in a cell.
fn number(w: &str) -> bool {
    let w = w.trim_matches(|c: char| "()[]*†‡±,;%<>≤≥~".contains(c));
    // "1.65M", "128k", "300s".
    let w = match w.strip_suffix(['M', 'k', 'K', 's']) {
        Some(n) if n.ends_with(|c: char| c.is_ascii_digit()) => n,
        _ => w,
    };
    matches!(w, "N/A" | "n/a" | "–" | "—" | "-")
        || w.chars().any(|c| c.is_ascii_digit())
            && w.chars()
                .all(|c| c.is_ascii_digit() || ".,-−–+±×eE%/".contains(c))
}

/// Numbers in a line of cells: at least half of its words.
fn cells(line: &str) -> usize {
    let words = line.split_whitespace().count();
    let n = line.split_whitespace().filter(|w| number(w)).count();
    if n * 2 >= words { n } else { 0 }
}

/// Whether a line may be a row: one with signs, "FNO T = 20s 32 1E-3 0.1", has more numbers.
fn row(l: &Line) -> bool {
    cells(&l.text) >= if l.of == Of::Equation { 4 } else { 1 }
}

/// Whether a line may stand in a header: a few words without a stop.
fn label(l: &Line) -> bool {
    matches!(l.of, Of::Text | Of::Equation) && prose(&l.text) <= LABELS && !stops(&l.text)
}

/// Whether a line stands further from the lines before it than they do from each other.
fn apart(before: &[Line], l: &Line) -> bool {
    let top = |l: &Line| l.at.map(|r| r[1]);
    let ([.., a, b], Some(y)) = (before, top(l)) else {
        // One line: by its height.
        let one = before.last().and_then(|b| b.at);
        return one
            .zip(top(l))
            .is_some_and(|(b, y)| y - b[1] > 2.3 * (b[3] - b[1]));
    };
    let (Some(a), Some(b)) = (top(a), top(b)) else {
        return false;
    };
    b > a && y - b > 1.5 * (b - a)
}

/// Words of prose in a line.
fn prose(line: &str) -> usize {
    line.split_whitespace()
        .filter(|w| w.chars().filter(|c| c.is_lowercase()).count() >= 3)
        .count()
}

/// Whether a line is an equation: mostly signs, or few words before its number, "(7)".
fn equation(line: &str) -> bool {
    let signs = line
        .chars()
        .filter(|c| "=≤≥≈≡∑∏∫∂∇√∞∈≪≫∝".contains(*c))
        .count();
    let last = line.split_whitespace().last().unwrap_or("");
    let numbered = last.len() <= 7
        && last.starts_with('(')
        && last.ends_with(')')
        && last.chars().any(|c| c.is_ascii_digit());
    prose(line) <= 1 && (signs > 0 || numbered && line.split_whitespace().count() > 1)
}

/// Whether a line can be the last of a paragraph.
fn stops(line: &str) -> bool {
    let end = |l: &str| {
        l.trim_end_matches(|c: char| ")]\"”’".contains(c))
            .ends_with(['.', '?', '!', ':'])
    };
    // "… of wind.12": the number of a note, not "0.12".
    let bare = line.trim_end_matches(|c: char| c.is_ascii_digit() || c == ',');
    end(line)
        || end(bare)
            && bare
                .trim_end_matches(['.', '?', '!', ':'])
                .ends_with(|c: char| c.is_alphabetic() || c == ')')
}

/// The lines of a page, and what they are.
#[must_use]
pub fn lines(page: &PageChars<'_>, areas: &[Area]) -> Vec<Line> {
    let mut out: Vec<Line> = vec![];
    let mut at = 0;
    for l in page.text.split('\n') {
        let n = l.chars().count();
        let mut rect: Option<[f32; 4]> = None;
        for (i, c) in l.chars().enumerate() {
            if let (false, Some(b)) = (c.is_whitespace(), page.boxes.get(at + i).copied().flatten())
            {
                rect = Some(rect.map_or(b, |r| {
                    [
                        r[0].min(b[0]),
                        r[1].min(b[1]),
                        r[2].max(b[2]),
                        r[3].max(b[3]),
                    ]
                }));
            }
        }
        at += n + 1;
        let text = squash(l);
        if text.is_empty() {
            continue;
        }
        let of = if equation(&text) {
            Of::Equation
        } else {
            Of::Text
        };
        out.push(Line {
            text,
            of,
            begins: false,
            beside: false,
            at: rect,
        });
    }
    for i in 1..out.len() {
        out[i].begins = begins(&out, i);
        out[i].beside = beside(&out[i - 1], &out[i]);
    }
    let known: Vec<&Area> = areas.iter().filter(|a| a.page == page.page).collect();
    let told = objects(&mut out, &known);
    tables(&mut out, told);
    out
}

fn beside(a: &Line, b: &Line) -> bool {
    let (Some(a), Some(b)) = (a.at, b.at) else {
        return false;
    };
    let h = (a[3] - a[1]).min(b[3] - b[1]);
    a[3].min(b[3]) - a[1].max(b[1]) > h * 0.5
}

/// Whether a paragraph begins with line `i`: the one before it ends a sentence, and it is set in,
/// stands apart, or follows a short line.
fn begins(ls: &[Line], i: usize) -> bool {
    let (before, this) = (&ls[i - 1], &ls[i]);
    if !stops(&before.text) || this.of == Of::Equation {
        return false;
    }
    let (Some(p), Some(t)) = (before.at, this.at) else {
        return false;
    };
    let h = (t[3] - t[1]).max(1.0);
    // The top of another column.
    if t[1] < p[1] - h {
        return false;
    }
    let next = ls.get(i + 1).and_then(|n| n.at).filter(|n| n[1] > t[1]);
    let set_in = next.is_some_and(|n| (0.6..6.0).contains(&((t[0] - n[0]) / h)));
    let above = i.checked_sub(2).and_then(|k| ls[k].at);
    let apart = next
        .map(|n| n[1] - t[1])
        .into_iter()
        .chain(above.map(|a| p[1] - a[1]))
        .filter(|d| *d > 0.3 * h)
        .fold(f32::INFINITY, f32::min);
    let apart = apart.is_finite() && t[1] - p[1] > 1.35 * apart;
    let right = [above, next, Some(t)]
        .into_iter()
        .flatten()
        .fold(p[2], |m, r| m.max(r[2]));
    set_in || apart || right - p[2] > 0.15 * (right - p[0])
}

/// Take what Document knows of the page; how many tables that were.
fn objects(ls: &mut [Line], known: &[&Area]) -> usize {
    let mut tables = 0;
    for a in known {
        let inside = |l: &Line| {
            l.at.is_some_and(|r| {
                let (x, y) = (f32::midpoint(r[0], r[2]), f32::midpoint(r[1], r[3]));
                x >= a.rect[0] && x <= a.rect[2] && y >= a.rect[1] && y <= a.rect[3]
            })
        };
        let on: Vec<usize> = (0..ls.len()).filter(|&i| inside(&ls[i])).collect();
        let Some(&first) = on.first() else { continue };
        match a.kind {
            AreaKind::Rows => {
                for &i in &on {
                    ls[i].of = Of::Row(tables);
                    ls[i].begins = false;
                }
                tables += 1;
            }
            AreaKind::Equation => {
                for &i in &on {
                    ls[i].of = Of::Equation;
                    ls[i].begins = false;
                }
            }
            AreaKind::Paragraph => {
                if first > 0 && stops(&ls[first - 1].text) {
                    ls[first].begins = true;
                }
            }
        }
    }
    tables
}

/// Find the tables: many lines of numbers near one another, below or above a caption, or many
/// enough without one (the labels of a figure's axes). `told` tables are known already.
fn tables(ls: &mut [Line], told: usize) {
    let mut n = told;
    let mut i = 0;
    while i < ls.len() {
        let known = matches!(ls[i].of, Of::Row(_));
        if !known && !row(&ls[i]) {
            i += 1;
            continue;
        }
        let (first, mut last) = (i, i);
        if let Of::Row(t) = ls[i].of {
            while ls.get(last + 1).is_some_and(|l| l.of == Of::Row(t)) {
                last += 1;
            }
        } else {
            let mut k = i + 1;
            while k < ls.len() && k - last <= WITHIN + 1 && (ls[k].of == Of::Text || row(&ls[k])) {
                if caption(&ls[k].text) {
                    break;
                }
                if cells(&ls[k].text) > 0 {
                    last = k;
                } else if prose(&ls[k].text) > 6 {
                    break;
                }
                k += 1;
            }
        }
        i = last + 1;
        let numbers: usize = ls[first..=last].iter().map(|l| cells(&l.text)).sum();
        let size: usize = ls[first..=last].iter().map(|l| l.text.len()).sum();
        if !known && numbers < NUMBERS {
            continue;
        }
        let table = |l: &Line| caption(&l.text) && l.text.to_lowercase().starts_with("tab");
        let above = (first.saturating_sub(ABOVE)..=first)
            .rev()
            .take_while(|&k| k == first || matches!(ls[k].of, Of::Text | Of::Equation))
            .find(|&k| table(&ls[k]))
            .filter(|&k| {
                let end = (k..first).rev().find(|&e| stops(&ls[e].text)).unwrap_or(k);
                first - k <= NEAR || ls[end + 1..first].iter().all(label)
            });
        let below = (last + 1..(last + 4).min(ls.len())).find(|&k| table(&ls[k]));
        if !known && above.is_none() && below.is_none() && size < UNNAMED {
            continue;
        }
        if let Some(from) = above {
            // The caption goes on to its last full stop; what is left is the header.
            let ended = (from..first).rev().find(|&k| stops(&ls[k].text));
            let mut to = ended.unwrap_or(from);
            while to + 1 < first && ls[to + 1].beside {
                to += 1;
            }
            for (k, l) in ls.iter_mut().enumerate().take(first).skip(from) {
                l.of = if k <= to {
                    Of::Caption(n)
                } else {
                    Of::Header(n)
                };
                l.begins = false;
            }
        } else if let Some(from) = below {
            // To its full stop, or to where the text stands further off.
            let to = (from..(from + NEAR).min(ls.len()))
                .find(|&k| {
                    stops(&ls[k].text) || ls.get(k + 1).is_none_or(|l| apart(&ls[from..=k], l))
                })
                .unwrap_or(from);
            for l in &mut ls[from..=to] {
                l.of = Of::Caption(n);
                l.begins = false;
            }
            i = to + 1;
        }
        if above.is_none() {
            // Its header: the few lines of labels between the text above and the first row.
            let from = (first.saturating_sub(HEADER)..first).rev().find(|&k| {
                k == 0
                    || stops(&ls[k - 1].text)
                    || !matches!(ls[k - 1].of, Of::Text | Of::Equation)
                    || apart(&ls[k - 1..k], &ls[k])
            });
            if let Some(from) = from.filter(|&f| ls[f..first].iter().all(label)) {
                for l in &mut ls[from..first] {
                    l.of = Of::Header(n);
                    l.begins = false;
                }
            }
        }
        let mut header = above.is_none_or(|a| (a..first).all(|k| ls[k].of == Of::Caption(n)))
            && (first == 0 || ls[first - 1].of != Of::Header(n));
        for (k, l) in ls[first..=last].iter_mut().enumerate() {
            // Within a known table: the rows of words at its top.
            header = header && k < WITHIN + 1 && !l.text.split_whitespace().any(number);
            l.of = if header { Of::Header(n) } else { Of::Row(n) };
            l.begins = false;
        }
        // Text goes on after it anew.
        if let Some(l) = ls.get_mut(i)
            && l.of == Of::Text
        {
            l.begins = l.text.starts_with(char::is_uppercase);
        }
        n += 1;
    }
}

/// Words with which a sentence explains the equation before it.
const EXPLAINS: [&str; 5] = ["where", "with", "here", "in which", "for which"];

/// The units of a section: `parts` as [`crate::split::Piece`] keeps them, `lines` by page (from 1),
/// `read` how many lines of each page the sections before had. A table that stands within a
/// sentence comes after it.
#[must_use]
#[allow(clippy::too_many_lines)] // one walk over the text, its lines and its tables
pub fn units(parts: &[(u32, String)], lines: &[Vec<Line>], read: &mut [usize]) -> Vec<Unit> {
    let mut out: Vec<Unit> = vec![];
    // Whether the unit before ends with an equation.
    let mut formula = false;
    for (page, text) in parts {
        let none = vec![];
        let n = *page as usize - 1;
        let ls = lines.get(n).unwrap_or(&none);
        let found = stand(text, ls, read.get(n).copied().unwrap_or(0));
        if let (Some(r), Some(last)) = (read.get_mut(n), found.last()) {
            *r = last.2 + 1;
        }
        // The text without its tables, and the byte each of its bytes had.
        let mut words = String::with_capacity(text.len());
        let mut from: Vec<usize> = Vec::with_capacity(text.len());
        let mut marks: Vec<(usize, bool)> = vec![];
        let mut rows: Vec<(usize, Unit, usize)> = vec![];
        let mut formulas: Vec<(usize, usize)> = vec![];
        let mut at = 0;
        let add = |words: &mut String, from: &mut Vec<usize>, a: usize, b: usize| {
            words.push_str(&text[a..b]);
            from.extend(a..b);
        };
        for &(a, b, l) in &found {
            let l = &ls[l];
            let kind = match l.of {
                Of::Text | Of::Equation => None,
                Of::Caption(t) => Some((t, UnitKind::Caption)),
                Of::Header(t) => Some((t, UnitKind::Header)),
                Of::Row(t) => Some((t, UnitKind::Row)),
            };
            add(&mut words, &mut from, at, a);
            at = b;
            let Some((t, kind)) = kind else {
                if l.begins {
                    marks.push((words.len(), true));
                }
                let start = words.len();
                add(&mut words, &mut from, a, b);
                if l.of == Of::Equation {
                    formulas.push((start, words.len()));
                }
                continue;
            };
            match rows.last_mut() {
                // Cells of one row, and the lines of one caption.
                Some((_, u, last))
                    if *last == t && u.kind == kind && (l.beside || kind != UnitKind::Row) =>
                {
                    u.text.push(' ');
                    u.text.push_str(&text[a..b]);
                }
                r => {
                    let begins = r.is_none_or(|(_, _, last)| *last != t);
                    rows.push((
                        a,
                        Unit {
                            page: *page,
                            text: text[a..b].to_string(),
                            kind,
                            begins,
                            bound: false,
                        },
                        t,
                    ));
                }
            }
        }
        add(&mut words, &mut from, at, text.len());
        let mut rows = rows.into_iter().peekable();
        for r in ep_text::sentences(&words) {
            // A sentence is cut where a paragraph begins: a heading without a full stop.
            let mut cuts: Vec<usize> = marks
                .iter()
                .map(|m| m.0)
                .filter(|m| *m > r.start && *m < r.end)
                .collect();
            cuts.push(r.end);
            let mut a = r.start;
            for b in cuts {
                let said = squash(&words[a..b]);
                if said.is_empty() {
                    a = b;
                    continue;
                }
                while let Some((_, u, _)) = rows.next_if(|x| x.0 <= from[a]) {
                    out.push(u);
                    formula = false;
                }
                let low = said.to_lowercase();
                let first = formulas.iter().any(|f| f.0 <= a + 1 && f.1 > a);
                let explains = formula
                    && EXPLAINS.iter().any(|w| {
                        low.strip_prefix(w)
                            .is_some_and(|r| r.starts_with([' ', ',']))
                    });
                let bound = first || explains;
                out.push(Unit {
                    page: *page,
                    text: said,
                    kind: UnitKind::Sentence,
                    begins: !bound && marks.iter().any(|m| m.0 <= a && m.0 + 1 >= a),
                    bound,
                });
                formula = formulas.iter().any(|f| f.0 < b && f.1 + 1 >= b);
                a = b;
            }
        }
        for (_, u, _) in rows {
            out.push(u);
            formula = false;
        }
    }
    going_on(out)
}

/// The halves of a sentence with a table between them put together, before the table.
fn going_on(units: Vec<Unit>) -> Vec<Unit> {
    let mut out: Vec<Unit> = Vec::with_capacity(units.len());
    for u in units {
        let last = out
            .iter()
            .rposition(|x| x.kind == UnitKind::Sentence)
            .filter(|&k| k + 1 < out.len());
        match last {
            Some(k)
                if u.kind == UnitKind::Sentence
                    && !stops(&out[k].text)
                    && prose(&out[k].text) > LABELS / 2
                    && prose(&u.text) > LABELS / 2
                    && !u.text.contains(['_', '='])
                    && u.text.starts_with(char::is_lowercase) =>
            {
                out[k].text.push(' ');
                out[k].text.push_str(&u.text);
            }
            _ => out.push(u),
        }
    }
    out
}

/// Where the lines of a page, from line `from` on, stand in a part of its text: `(first byte, byte
/// after, line)`.
fn stand(text: &str, ls: &[Line], from: usize) -> Vec<(usize, usize, usize)> {
    let mut out = vec![];
    let mut at = 0;
    // Where a line begins, when it is the next of the text.
    let next = |at: usize, l: &Line| {
        let rest = text[at..].trim_start();
        let a = text.len() - rest.len();
        let whole = rest
            .strip_prefix(l.text.as_str())
            .is_some_and(|r| !r.starts_with(char::is_alphanumeric));
        whole.then_some((a, a + l.text.len()))
    };
    for (i, l) in ls.iter().enumerate().skip(from) {
        // A line may not be there: it was moved to the page before, or is a heading. One further
        // on counts when it is long, or the next line follows it.
        let further = || {
            ep_text::head(&text[at..], FAR)
                .match_indices(l.text.as_str())
                .map(|(k, _)| (at + k, at + k + l.text.len()))
                .find(|&(a, b)| {
                    !text[..a].ends_with(char::is_alphanumeric)
                        && !text[b..].starts_with(char::is_alphanumeric)
                        && (l.text.chars().count() >= LONG
                            || ls.get(i + 1).is_some_and(|n| next(b, n).is_some()))
                })
        };
        if let Some((a, b)) = next(at, l).or_else(further) {
            out.push((a, b, i));
            at = b;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page of lines at `(x, y)`, each character 5 wide and 10 high.
    fn page(ls: &[(f32, f32, &str)]) -> (String, Vec<Option<[f32; 4]>>) {
        let (mut text, mut boxes) = (String::new(), vec![]);
        for (x, y, l) in ls {
            let mut x = *x;
            for c in l.chars() {
                text.push(c);
                boxes.push(Some([x, *y, x + 5.0, y + 10.0]));
                x += 5.0;
            }
            text.push('\n');
            boxes.push(None);
        }
        (text, boxes)
    }

    fn of(ls: &[(f32, f32, &str)], areas: &[Area]) -> Vec<Unit> {
        let (text, boxes) = page(ls);
        let p = PageChars {
            page: 1,
            text: &text,
            boxes: &boxes,
        };
        units(&[(1, squash(&text))], &[lines(&p, areas)], &mut [0])
    }

    #[test]
    fn paragraphs_begin_where_a_line_is_set_in_or_stands_apart() {
        let u = of(
            &[
                (0.0, 0.0, "The first paragraph has two lines of text and"),
                (0.0, 12.0, "it ends here with a full stop and all of it."),
                (10.0, 24.0, "The second is set in. It has two sentences in"),
                (0.0, 36.0, "it, and it goes on to the right end as well."),
                (0.0, 60.0, "The third stands apart from the one above it."),
                (0.0, 72.0, "It is the last."),
            ],
            &[],
        );
        let begins: Vec<&str> = u
            .iter()
            .filter(|u| u.begins)
            .map(|u| ep_text::head(&u.text, 10))
            .collect();
        assert_eq!(begins, ["The second", "The third "]);
        assert_eq!(u.len(), 5);
    }

    #[test]
    fn a_table_is_rows_with_its_caption_and_header_and_leaves_the_sentence_whole() {
        let u = of(
            &[
                (0.0, 0.0, "In the table below we observe"),
                (0.0, 20.0, "Table 2. The error of the test."),
                (0.0, 32.0, "Model Heat Burgers"),
                (0.0, 44.0, "FNO 0.21 0.31 0.41"),
                (0.0, 56.0, "PITT"),
                (50.0, 56.0, "0.11 0.12 0.13"),
                (0.0, 68.0, "OFormer 0.51 0.52 0.53"),
                (0.0, 90.0, "that the accuracy is improved. More follows."),
            ],
            &[],
        );
        let said: Vec<(UnitKind, &str)> = u.iter().map(|u| (u.kind, u.text.as_str())).collect();
        assert_eq!(
            said,
            [
                (
                    UnitKind::Sentence,
                    "In the table below we observe that the accuracy is improved."
                ),
                (UnitKind::Caption, "Table 2. The error of the test."),
                (UnitKind::Header, "Model Heat Burgers"),
                (UnitKind::Row, "FNO 0.21 0.31 0.41"),
                (UnitKind::Row, "PITT 0.11 0.12 0.13"),
                (UnitKind::Row, "OFormer 0.51 0.52 0.53"),
                (UnitKind::Sentence, "More follows."),
            ]
        );
    }

    #[test]
    fn a_table_without_a_caption_above_has_its_header_and_the_sentence_goes_on_after_it() {
        let u = of(
            &[
                (
                    0.0,
                    0.0,
                    "The first mode is large. There is less energy in it, which will allow",
                ),
                (0.0, 40.0, "Number of layers"),
                (90.0, 40.0, "Size"),
                (0.0, 52.0, "FNO T = 20s 32 1E-3 1E-6 0.0 20"),
                (0.0, 64.0, "PITT T = 30s 16 1.65M 0.2 N/A 30"),
                (0.0, 80.0, "TABLE II. Coefficients and energy"),
                (
                    0.0,
                    120.0,
                    "the higher modes to grow until the first becomes large again.",
                ),
            ],
            &[],
        );
        let said: Vec<(UnitKind, &str)> = u.iter().map(|u| (u.kind, u.text.as_str())).collect();
        assert_eq!(
            said,
            [
                (UnitKind::Sentence, "The first mode is large."),
                (
                    UnitKind::Sentence,
                    "There is less energy in it, which will allow the higher modes to grow until \
                     the first becomes large again."
                ),
                (UnitKind::Header, "Number of layers Size"),
                (UnitKind::Row, "FNO T = 20s 32 1E-3 1E-6 0.0 20"),
                (UnitKind::Row, "PITT T = 30s 16 1.65M 0.2 N/A 30"),
                (UnitKind::Caption, "TABLE II. Coefficients and energy"),
            ]
        );
    }

    #[test]
    fn an_equation_is_bound_to_what_leads_to_it_and_what_explains_it() {
        let u = of(
            &[
                (0.0, 0.0, "The energy is known from the mass."),
                (40.0, 20.0, "E = m c 2 . (7)"),
                (0.0, 40.0, "Here, m is the mass and c the speed of light."),
                (0.0, 52.0, "The rest follows from it."),
            ],
            &[],
        );
        let bound: Vec<bool> = u.iter().map(|u| u.bound).collect();
        assert!(!bound[0], "{u:?}");
        assert!(
            u.iter().any(|u| u.text.contains("Here") && u.bound),
            "{u:?}"
        );
        assert!(!u.last().unwrap().bound, "{u:?}");
    }

    #[test]
    fn what_document_knows_goes_first() {
        let area = Area {
            page: 1,
            kind: AreaKind::Rows,
            rect: [0.0, 10.0, 300.0, 50.0],
        };
        let u = of(
            &[
                (0.0, 0.0, "The parts are these."),
                (0.0, 20.0, "Part Made of"),
                (0.0, 35.0, "Wing Wood 12"),
                (0.0, 60.0, "They are strong."),
            ],
            &[area],
        );
        assert_eq!(u[1].kind, UnitKind::Header);
        assert_eq!(u[2].kind, UnitKind::Row);
        assert_eq!(u[3].kind, UnitKind::Sentence);
    }
}
