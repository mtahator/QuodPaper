//! What an answer says about a table, against the table's cells
//! (docs/design/table-numbers-2026-12-22.md). Code decides, and only what the cells contradict is
//! refuted.

use std::collections::{BTreeSet, HashSet};
use std::fmt::Write;

mod part;

pub use part::{Keyed, Part};

use crate::cites::{cites, without_cites};
use crate::markdown::{line_mark, prose};
use crate::squash;
use crate::words::{is_stop, words};

/// A table with its rows and columns named.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CellTable {
    /// "Table 2".
    pub label: String,
    /// The caption.
    pub caption: String,
    /// Name of every column; empty when it has none. The first column holds the rows' names.
    pub columns: Vec<String>,
    /// Name of every row; empty when it has none.
    pub rows: Vec<String>,
    /// Cells by rows, the headings left out.
    pub cells: Vec<Vec<String>>,
    /// Headings over the first rows that name no column: "Panel A".
    over: Vec<String>,
    /// Words for a name, from the caption: "room temperature (Tr)".
    aliases: Vec<(String, String)>,
}

/// The text and the tables behind the cites of a sentence (none: all of them).
pub type Source<'s, 'a> = &'s dyn Fn(&[u32]) -> (String, Vec<&'a CellTable>);

/// A statement the cells contradict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    /// Line of the (trimmed) answer, from 0.
    pub line: usize,
    /// The sentence, or the whole line of a Markdown table.
    pub sentence: String,
    /// What the cells say.
    pub why: String,
}

/// Rows or columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    Row,
    Column,
}

/// A name of the table in a text: characters `start..end`.
#[derive(Debug, Clone, Copy)]
struct Mention {
    axis: Axis,
    id: usize,
    start: usize,
    end: usize,
}

/// A number in a text.
#[derive(Debug, Clone)]
struct Num {
    /// In the one spelling of [`numbers`].
    said: String,
    value: f64,
    start: usize,
    end: usize,
}

const NOT_GIVEN: [&str; 16] = [
    "not provided",
    "not given",
    "not reported",
    "not listed",
    "not shown",
    "not stated",
    "not specified",
    "not available",
    "not included",
    "not mentioned",
    "no value",
    "no number",
    "does not give",
    "does not report",
    "does not provide",
    "isn't given",
];
/// What a cell of a table is called in general.
const MEASURE: &str = " value values number numbers result results score scores mean average error errors absolute mae rmse mse figure data metric performance measurement estimate exact table corresponding ";
/// Things "all" can speak of without leaving some out ("all physics-informed models" does).
const EVERY: &str = " models model methods method networks network approaches approach architectures architecture cases case settings setting datasets dataset metrics metric variants variant systems system conditions condition configurations configuration of three four five six ";
const BELOW: [&str; 8] = [
    "below",
    "under",
    "less than",
    "lower than",
    "smaller than",
    "at most",
    "within",
    "not exceed",
];
const ABOVE: [&str; 6] = [
    "above",
    "over",
    "more than",
    "greater than",
    "higher than",
    "at least",
];

/// The numbers of the tables a question names: "Table 2", "(Tab. B.5)", "tables IV", "Table 1's".
#[must_use]
pub fn named(question: &str) -> Vec<String> {
    let all: Vec<&str> = question.split_whitespace().collect();
    all.windows(2)
        .filter(|w| {
            let first = w[0].trim_matches(|c: char| !c.is_alphanumeric());
            matches!(first.to_lowercase().as_str(), "table" | "tables" | "tab")
        })
        .map(|w| w[1].split(['\'', '’']).next().unwrap_or(w[1]))
        .map(|n| n.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|n| {
            let roman = !n.is_empty() && n.chars().all(|c| "IVX".contains(c));
            roman || n.chars().any(|c| c.is_ascii_digit())
        })
        .map(str::to_string)
        .collect()
}

/// The name of a column from the headings above it, each given with the first cell of its row and
/// said once. A number takes the name of its row: "Layer | 1 | 2" names the column "Layer 1".
pub fn heading<'a>(above: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    let mut parts: Vec<String> = vec![];
    for (row, cell) in above {
        let (row, mut cell) = (squash(row), squash(cell));
        if !row.is_empty() && cell != row && cell.parse::<u32>().is_ok() {
            cell = format!("{row} {cell}");
        }
        if !cell.is_empty() && !parts.contains(&cell) {
            parts.push(cell);
        }
    }
    parts.join(" ")
}

/// A row for a reader without the page: "Tr: MLP = 0.209; LSTM = 0.226.", "[Tr]" for a row that
/// heads those under it, none for an empty one. `cells` without the first, which is the name.
#[must_use]
pub fn row_said(name: &str, columns: &[String], cells: &[String]) -> Option<String> {
    let cells: Vec<String> = columns
        .iter()
        .zip(cells)
        .filter(|(_, c)| !c.trim().is_empty())
        .map(|(n, c)| match n.as_str() {
            "" => squash(c),
            n => squash(&format!("{n} = {c}")),
        })
        .collect();
    match (name, cells.is_empty()) {
        ("", true) => None,
        (n, true) => Some(format!("[{n}]")),
        ("", false) => Some(format!("{}.", cells.join("; "))),
        (n, false) => Some(format!("{n}: {}.", cells.join("; "))),
    }
}

impl CellTable {
    /// A table from its cells, the first `header_rows` of them headings. None when nothing can be
    /// compared: no names, or no numbers.
    #[must_use]
    pub fn new(
        label: &str,
        caption: &str,
        grid: &[Vec<String>],
        header_rows: usize,
    ) -> Option<Self> {
        // "CO 2 emissions" is a heading with a name in it, and not a number.
        let grid: Vec<Vec<String>> = grid
            .iter()
            .map(|r| r.iter().map(|c| crate::formulas::plain(c)).collect())
            .collect();
        let filled = |r: &[String]| r.iter().filter(|c| !c.trim().is_empty()).count();
        let numeric = |r: &[String]| {
            r.iter()
                .skip(1)
                .any(|c| c.chars().any(|x| x.is_ascii_digit()))
        };
        // More rows than said can be headings (a caption read as a row, two headings): those
        // without numbers that name no row, or as long as the columns have no names.
        let mut from = header_rows.min(grid.len());
        let mut headed = grid[..from].iter().any(|r| filled(r) > 1);
        while let Some(r) = grid.get(from) {
            let names_a_row = r.first().is_some_and(|c| !c.trim().is_empty());
            if numeric(r) || (headed && names_a_row) {
                break;
            }
            headed |= filled(r) > 1;
            from += 1;
        }
        if !grid[from..].iter().any(|r| numeric(r)) {
            return None;
        }
        let width = grid.iter().map(Vec::len).max()?;
        // One cell alone is the caption or a heading over everything.
        let several = |r: &&Vec<String>| {
            let filled = r.iter().map(|c| c.trim()).filter(|c| !c.is_empty());
            filled.collect::<HashSet<_>>().len() > 1
        };
        let heads: Vec<&Vec<String>> = grid[..from].iter().filter(several).collect();
        // It may be said once, or in every column it spans.
        let lone =
            |r: &&Vec<String>| !several(r) && r.first().is_some_and(|c| !c.trim().is_empty());
        let over = grid[..from]
            .iter()
            .filter(lone)
            .map(|r| squash(&r[0]))
            .filter(|h| label.is_empty() || !h.starts_with(&squash(label)))
            .collect();
        let columns: Vec<String> = (0..width)
            .map(|j| {
                let above = heads
                    .iter()
                    .filter_map(|r| r.get(j).map(|c| (&*r[0], &**c)));
                heading(above)
            })
            .collect();
        let cells: Vec<Vec<String>> = grid[from..]
            .iter()
            .map(|r| r.iter().map(|c| squash(c)).collect())
            .collect();
        let rows: Vec<String> = cells
            .iter()
            .map(|r| r.first().cloned().unwrap_or_default())
            .collect();
        if columns.iter().skip(1).all(String::is_empty) && rows.iter().all(String::is_empty) {
            return None;
        }
        let aliases = aliases(caption);
        Some(Self {
            label: squash(label),
            caption: squash(caption),
            columns,
            rows,
            cells,
            over,
            aliases,
        })
    }

    /// The table for the model: a line per row, the column's name at every value.
    #[must_use]
    pub fn shown(&self) -> String {
        let mut out = format!("{}, cell by cell:", self.label);
        for (name, r) in self.rows.iter().zip(&self.cells) {
            let meant = self
                .aliases
                .iter()
                .find(|(_, n)| same(n, name))
                .map_or(String::new(), |(a, _)| format!(" ({a})"));
            let name = format!("{name}{meant}");
            if let Some(row) = row_said(
                &name,
                self.columns.get(1..).unwrap_or_default(),
                r.get(1..).unwrap_or_default(),
            ) {
                let _ = write!(out, " {row}");
            }
        }
        out
    }

    fn name(&self, axis: Axis, id: usize) -> &str {
        match axis {
            Axis::Row => &self.rows[id],
            Axis::Column => &self.columns[id],
        }
    }

    /// The names of the table in a text, the longest first: "red box" is not also "box".
    fn mentions(&self, text: &str) -> Vec<Mention> {
        let t = lower(text);
        let mut names: Vec<(Vec<char>, Axis, usize)> = vec![];
        let mut add = |name: &str, axis: Axis, id: usize| {
            let short = name.split(['(', '[']).next().unwrap_or(name);
            // "Layer 5" is also "5 layers".
            let turned = name
                .rsplit_once(' ')
                .filter(|(_, n)| n.parse::<u32>().is_ok())
                .map(|(w, n)| format!("{n} {w}"));
            for n in [Some(name), Some(short), turned.as_deref()]
                .into_iter()
                .flatten()
            {
                let n = lower(n.trim());
                // Two letters, or a letter with a number: "L2".
                let letters = n.iter().filter(|c| c.is_alphabetic()).count();
                if (letters >= 2 || (letters == 1 && n.iter().any(char::is_ascii_digit)))
                    && !is_stop(&n.iter().collect::<String>())
                    && !names.iter().any(|x| x.0 == n)
                {
                    names.push((n, axis, id));
                }
            }
        };
        // "At T = 1.5 the error is 68.4" says nothing about a T of 68.4.
        let settings = self.settings();
        let axes = [(Axis::Column, &self.columns, 1), (Axis::Row, &self.rows, 0)];
        for (axis, list, skip) in axes {
            for (id, name) in list.iter().enumerate().skip(skip) {
                if matches!(axis, Axis::Column) && settings.contains(&id) {
                    continue;
                }
                add(name, axis, id);
                for (alias, of) in &self.aliases {
                    if same(of, name) {
                        add(alias, axis, id);
                    }
                }
            }
        }
        names.sort_by_key(|n| std::cmp::Reverse(n.0.len()));
        let mut out: Vec<Mention> = vec![];
        for (n, axis, id) in &names {
            for start in 0..(t.len() + 1).saturating_sub(n.len()) {
                let mut end = start + n.len();
                if t[start..end] != n[..] || (start > 0 && t[start - 1].is_alphanumeric()) {
                    continue;
                }
                // "MLPs" is "MLP".
                if t.get(end) == Some(&'s') {
                    end += 1;
                }
                if t.get(end).is_some_and(|c| c.is_alphanumeric())
                    || out.iter().any(|m| start < m.end && m.start < end)
                {
                    continue;
                }
                out.push(Mention {
                    axis: *axis,
                    id: *id,
                    start,
                    end,
                });
            }
        }
        out.sort_by_key(|m| m.start);
        out
    }

    /// The cells holding a number. "β = 0.1" in a cell is a heading, no value.
    fn holding(&self, n: &str) -> Vec<(usize, usize)> {
        let mut out = vec![];
        for (i, r) in self.cells.iter().enumerate() {
            for (j, c) in r.iter().enumerate().skip(1) {
                if !c.contains('=') && numbers(c).contains(n) {
                    out.push((i, j));
                }
            }
        }
        out
    }

    /// Whether a row or column is the one named (two rows can have the same name).
    fn is(&self, axis: Axis, at: usize, id: usize) -> bool {
        at == id || same(self.name(axis, at), self.name(axis, id))
    }

    /// The cells of the rows and columns named; an axis without a name is taken whole.
    fn meant(&self, rows: &BTreeSet<usize>, columns: &BTreeSet<usize>) -> Vec<(usize, usize)> {
        let ok = |axis, at, ids: &BTreeSet<usize>| {
            ids.is_empty() || ids.iter().any(|id| self.is(axis, at, *id))
        };
        let mut out = vec![];
        for (i, r) in self.cells.iter().enumerate() {
            for j in 1..r.len() {
                if ok(Axis::Row, i, rows) && ok(Axis::Column, j, columns) {
                    out.push((i, j));
                }
            }
        }
        out
    }

    /// Cells as a correction: `PhysNet, Tr = 0.226 °C`.
    fn say(&self, cells: &[(usize, usize)]) -> String {
        let said: Vec<String> = cells
            .iter()
            .filter(|(i, j)| !self.cells[*i][*j].is_empty())
            .take(6)
            .map(|(i, j)| {
                format!(
                    "{}, {} = {}",
                    self.columns[*j], self.rows[*i], self.cells[*i][*j]
                )
            })
            .collect();
        format!("{} says: {}", self.label, said.join("; "))
    }
}

/// `words (SYMBOL)` in a caption: the words mean the symbol.
fn aliases(caption: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    let mut rest = caption;
    while let Some(a) = rest.find('(') {
        let before = &rest[..a];
        let after = &rest[a + 1..];
        let Some(b) = after.find(')') else { break };
        let symbol = squash(&after[..b]);
        if (1..=12).contains(&symbol.chars().count()) && !symbol.contains(' ') {
            let mut w: Vec<&str> = before
                .split_whitespace()
                .rev()
                .take_while(|w| !is_stop(&w.to_lowercase()) && !w.ends_with([',', ':', ';', '.']))
                .take(3)
                .collect();
            w.reverse();
            if !w.is_empty() {
                out.push((w.join(" "), symbol));
            }
        }
        rest = &after[b + 1..];
    }
    out
}

/// Lower case, one character for one, a lowered figure as a plain one ("CO₂").
fn lower(s: &str) -> Vec<char> {
    s.chars()
        .map(crate::formulas::figure)
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect()
}

/// The same name, whatever its case, spaces and marks: `T_r`, "Tr".
fn same(a: &str, b: &str) -> bool {
    let f = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    let (a, b) = (f(a), f(b));
    !a.is_empty() && a == b
}

/// The numbers of a text in order, with their place in characters and their sign.
fn nums(text: &[char]) -> Vec<Num> {
    let s: String = text.iter().collect();
    let at = |byte: usize| s[..byte].chars().count();
    crate::numbers::scan(&s)
        .into_iter()
        .filter_map(|n| {
            let (start, value) = (at(n.at.start), n.value?);
            let minus = start > 0
                && matches!(text[start - 1], '-' | '−')
                && (start < 2 || !text[start - 2].is_alphanumeric());
            Some(Num {
                said: n.spelled,
                value: if minus { -value } else { value },
                start,
                end: at(n.at.end),
            })
        })
        .collect()
}

/// Whether a text between a name and a number ends what is said of the name: a comma, semicolon
/// or full stop with words after it.
fn parted(between: &[char]) -> bool {
    between.iter().enumerate().any(|(i, c)| {
        matches!(c, ',' | ';' | '.')
            && between[i + 1..]
                .iter()
                .find(|x| !x.is_whitespace())
                .is_some_and(|x| x.is_alphabetic())
    })
}

/// Whether a text between a number and a name ties them: "°C for", "% with the".
fn tied(between: &[char]) -> bool {
    let s: String = between.iter().collect();
    between.len() <= 24
        && !s.contains([',', ';', '(', ')'])
        && s.split_whitespace()
            .any(|w| matches!(w, "for" | "by" | "with" | "of" | "in" | "on" | "from"))
}

/// The mention a number is written with.
fn bound<'a>(t: &[char], n: &Num, all: &'a [Mention]) -> Option<&'a Mention> {
    let next = all.iter().find(|m| m.start >= n.end);
    if let Some(m) = next
        && tied(&t[n.end..m.start])
    {
        return Some(m);
    }
    let prev = all.iter().rev().find(|m| m.end <= n.start)?;
    (!parted(&t[prev.end..n.start])).then_some(prev)
}

/// Whether the number stands in brackets.
fn bracketed(t: &[char], at: usize) -> bool {
    t[..at]
        .iter()
        .rev()
        .find(|c| matches!(c, '(' | ')'))
        .is_some_and(|c| *c == '(')
}

/// Whether the number is what a symbol was set to, "with β = 0.1", where the table has no such name.
fn is_set(t: &[char], n: &Num, own: &[Mention]) -> bool {
    let mut before = (0..n.start).rev().filter(|i| !t[*i].is_whitespace());
    let (Some(sign), Some(symbol)) = (before.next(), before.next()) else {
        return false;
    };
    t[sign] == '='
        && t[symbol].is_alphabetic()
        && (symbol == 0 || !t[symbol - 1].is_alphanumeric())
        && !own.iter().any(|m| (m.start..m.end).contains(&symbol))
}

/// Whether the number is part of a division: "\frac{0.0089}{0.0043}", "0.0089 / 0.0043".
fn is_divided(t: &[char], n: &Num) -> bool {
    let before: String = t[..n.start].iter().collect();
    let after: String = t[n.end..].iter().collect();
    let (before, after) = (before.trim_end(), after.trim_start());
    let digit = |c: char| c.is_ascii_digit();
    let sign = ['/', '÷'];
    before.ends_with("frac{")
        || (before.ends_with("}{") && before.contains("frac{"))
        || after
            .strip_prefix(sign)
            .is_some_and(|a| a.trim_start().starts_with(digit))
        || before
            .strip_suffix(sign)
            .is_some_and(|b| b.trim_end().ends_with(digit))
}

/// The rows (or columns) a statement names, itself or in the lines above it.
fn ids(own: &[Mention], above: &[Mention], axis: Axis) -> BTreeSet<usize> {
    let of = |ms: &[Mention]| -> BTreeSet<usize> {
        ms.iter().filter(|m| m.axis == axis).map(|m| m.id).collect()
    };
    let own = of(own);
    if own.is_empty() { of(above) } else { own }
}

enum Verdict {
    /// The table says it.
    Stands,
    /// The table contradicts it: what it says.
    Refuted(String),
    /// Nothing to compare.
    Open,
}

/// One number of a sentence against one table.
fn number(t: &[char], n: &Num, own: &[Mention], above: &[Mention], table: &CellTable) -> Verdict {
    let small = !n.said.contains('.') && n.said.len() < 3;
    let percent = t[n.end..].iter().find(|c| !c.is_whitespace()) == Some(&'%');
    let held = table.holding(&n.said);
    if held.is_empty() || (small && !percent) || is_set(t, n, own) || is_divided(t, n) {
        return Verdict::Open;
    }
    let text: String = t.iter().collect();
    // "A, B and C reach 1, 2 and 3, respectively": the order is not followed.
    if text.contains("respectively") && !bracketed(t, n.start) {
        return Verdict::Open;
    }
    let Some(m) = bound(t, n, own) else {
        return Verdict::Open;
    };
    let other = match m.axis {
        Axis::Row => Axis::Column,
        Axis::Column => Axis::Row,
    };
    let at = |cell: &(usize, usize), axis| match axis {
        Axis::Row => cell.0,
        Axis::Column => cell.1,
    };
    // The other axis counts when it is named before the number, or in the lines above.
    let before: Vec<Mention> = own
        .iter()
        .filter(|x| x.end <= n.start || std::ptr::eq(*x, m))
        .copied()
        .collect();
    let others = ids(&before, above, other);
    let named = ids(own, above, other);
    let stands = held.iter().any(|c| {
        table.is(m.axis, at(c, m.axis), m.id)
            && (others.is_empty() || named.iter().any(|id| table.is(other, at(c, other), *id)))
    });
    if stands {
        return Verdict::Stands;
    }
    let this = BTreeSet::from([m.id]);
    let cells = match m.axis {
        Axis::Row => table.meant(&this, &others),
        Axis::Column => table.meant(&others, &this),
    };
    // An empty cell contradicts nothing.
    if cells
        .iter()
        .all(|(i, j)| numbers(&table.cells[*i][*j]).is_empty())
    {
        return Verdict::Open;
    }
    Verdict::Refuted(table.say(&cells))
}

/// "Not given", when the cell is there.
fn missing(text: &str, own: &[Mention], above: &[Mention], table: &CellTable) -> Option<String> {
    let low = text.to_lowercase();
    let at = NOT_GIVEN.iter().filter_map(|p| low.find(p)).min()?;
    let (rows, columns) = (ids(own, above, Axis::Row), ids(own, above, Axis::Column));
    if rows.len() != 1 || columns.len() != 1 {
        return None;
    }
    // What is said to be missing is the table's measure, not something else about the same row.
    let known: HashSet<String> = words(&format!(
        "{} {} {}",
        table.caption,
        table.rows.join(" "),
        table.columns.join(" ")
    ))
    .collect();
    if words(&low[..at])
        .any(|w| !is_stop(&w) && !known.contains(&w) && !MEASURE.contains(&format!(" {w} ")))
    {
        return None;
    }
    let cells = table.meant(&rows, &columns);
    cells
        .iter()
        .any(|(i, j)| !numbers(&table.cells[*i][*j]).is_empty())
        .then(|| table.say(&cells))
}

/// "Below 0.5 for all models", when one is not.
fn every(text: &str, own: &[Mention], above: &[Mention], table: &CellTable) -> Option<String> {
    let low = text.to_lowercase();
    let all: Vec<&str> = low
        .split(|c: char| !(c.is_alphanumeric() || c == '-'))
        .filter(|w| !w.is_empty())
        .collect();
    let speaks_of_all = all.windows(2).enumerate().any(|(i, w)| {
        matches!(w[0], "all" | "every" | "each")
            && EVERY.contains(&format!(" {} ", w[1]))
            && (i == 0 || !matches!(all[i - 1], "not" | "nearly" | "almost"))
    });
    let (rows, columns) = (ids(own, above, Axis::Row), ids(own, above, Axis::Column));
    if !speaks_of_all || (rows.is_empty() && columns.is_empty()) {
        return None;
    }
    let t = lower(text);
    for n in nums(&t) {
        let before: String = t[n.start.saturating_sub(18)..n.start].iter().collect();
        let before = before.trim_end();
        let below = BELOW.iter().any(|w| before.ends_with(w));
        let above_it = ABOVE.iter().any(|w| before.ends_with(w));
        if below == above_it {
            continue;
        }
        let percent = t[n.end..].iter().find(|c| !c.is_whitespace()) == Some(&'%');
        let in_percent = |i: usize, j: usize| {
            [
                &table.cells[i][j],
                &table.columns[j],
                &table.rows[i],
                &table.caption,
            ]
            .iter()
            .any(|s| s.contains('%'))
        };
        let broken: Vec<(usize, usize)> = table
            .meant(&rows, &columns)
            .into_iter()
            .filter(|(i, j)| percent == in_percent(*i, *j))
            .filter(|(i, j)| {
                nums(&lower(&table.cells[*i][*j])).first().is_some_and(|v| {
                    if below {
                        v.value > n.value
                    } else {
                        v.value < n.value
                    }
                })
            })
            .collect();
        if !broken.is_empty() {
            return Some(table.say(&broken));
        }
    }
    None
}

/// Whether the text of a passage gives this number to this name in a sentence of its own, not in
/// the row of a table (three numbers or more).
fn in_prose(source: &str, name: &str, n: &str) -> bool {
    let name = name.to_lowercase();
    sentences(source).iter().any(|s| {
        let have = numbers(s);
        have.len() < 3 && have.contains(n) && s.to_lowercase().contains(&name)
    })
}

/// One sentence against the tables: what they say, when they contradict it.
fn refute(sentence: &str, above: &str, tables: &[&CellTable], source: &str) -> Option<String> {
    let t = lower(sentence);
    let seen: Vec<(Vec<Mention>, Vec<Mention>)> = tables
        .iter()
        .map(|x| (x.mentions(sentence), x.mentions(above)))
        .collect();
    for n in nums(&t) {
        let mut why = None;
        let mut stands = false;
        for (table, (own, over)) in tables.iter().zip(&seen) {
            match number(&t, &n, own, over, table) {
                Verdict::Stands => stands = true,
                Verdict::Refuted(w) => {
                    let name = bound(&t, &n, own).map_or("", |m| table.name(m.axis, m.id));
                    stands |= in_prose(source, name, &n.said);
                    why = why.or(Some(w));
                }
                Verdict::Open => {}
            }
        }
        if !stands && why.is_some() {
            return why;
        }
    }
    tables.iter().zip(&seen).find_map(|(table, (own, over))| {
        missing(sentence, own, over, table).or_else(|| every(sentence, own, over, table))
    })
}

/// A row of a Markdown table in the answer: every number in the cell its headings name.
fn refute_row(head: &[String], row: &[String], tables: &[&CellTable]) -> Option<String> {
    let first = row.first()?;
    for (h, cell) in head.iter().zip(row).skip(1) {
        let mut why = None;
        let mut stands = false;
        for table in tables {
            let (over, side) = (table.mentions(h), table.mentions(first));
            let all: Vec<Mention> = over.into_iter().chain(side).collect();
            let (rows, columns) = (ids(&all, &[], Axis::Row), ids(&all, &[], Axis::Column));
            if rows.len() != 1 || columns.len() != 1 {
                continue;
            }
            let cells = table.meant(&rows, &columns);
            let have: HashSet<String> = cells
                .iter()
                .flat_map(|(i, j)| numbers(&table.cells[*i][*j]))
                .collect();
            let said = numbers(cell);
            if have.is_empty() || said.is_empty() {
                continue;
            }
            if said.is_subset(&have) {
                stands = true;
            } else if said.iter().any(|n| !table.holding(n).is_empty()) {
                why = why.or(Some(table.say(&cells)));
            }
        }
        if !stands && why.is_some() {
            return why;
        }
    }
    None
}

fn row_of(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(|c| squash(&without_cites(c)))
        .collect()
}

/// The statements of an answer that the tables contradict.
#[must_use]
pub fn faults(answer: &str, source: Source<'_, '_>) -> Vec<Fault> {
    let mut out = vec![];
    // The lines a list item stands under, by their indent, and the line that leads the list.
    let mut under: Vec<(usize, String)> = vec![];
    let mut lead = String::new();
    let mut heading: Option<Vec<String>> = None;
    let mut fence = false;
    for (line, raw) in answer.trim().lines().enumerate() {
        let t = raw.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence || t.is_empty() {
            continue;
        }
        if t.starts_with('|') {
            let row = row_of(t);
            if t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ')) {
                continue;
            }
            let Some(head) = &heading else {
                heading = Some(row);
                continue;
            };
            let (_, tables) = source(&cites(t));
            if let Some(why) = refute_row(head, &row, &tables) {
                out.push(Fault {
                    line,
                    sentence: raw.to_string(),
                    why,
                });
            }
            continue;
        }
        heading = None;
        let (mark, body) = line_mark(raw);
        let indent = raw.len() - t.len();
        let item = !mark.trim().is_empty();
        under.retain(|(i, _)| *i < indent);
        if !item {
            under.clear();
            lead.clear();
        }
        let above = std::iter::once(lead.as_str())
            .chain(under.iter().map(|(_, s)| s.as_str()))
            .collect::<Vec<_>>()
            .join(" ");
        for s in sentences(body) {
            let (text, tables) = source(&cites(&s));
            let said = prose(&without_cites(&s));
            if let Some(why) = refute(&said, &above, &tables, &text) {
                out.push(Fault {
                    line,
                    sentence: s,
                    why,
                });
            }
        }
        let own = without_cites(body);
        if item {
            under.push((indent, own));
        } else if own.trim_end().ends_with(':') || t.starts_with('#') {
            lead = own;
        }
    }
    out
}

/// A text without these statements, and how many were taken out.
#[must_use]
pub fn without(text: &str, faults: &[Fault]) -> (String, u32) {
    let mut left_out = 0;
    let mut lines = vec![];
    for (line, raw) in text.trim().lines().enumerate() {
        let wrong = |s: &str| faults.iter().any(|f| f.line == line && f.sentence == s);
        if !faults.iter().any(|f| f.line == line) {
            lines.push(raw.to_string());
            continue;
        }
        if wrong(raw) {
            left_out += 1;
            continue;
        }
        let (mark, body) = line_mark(raw);
        let all = sentences(body);
        let kept: Vec<&str> = all
            .iter()
            .map(String::as_str)
            .filter(|s| !wrong(s))
            .collect();
        left_out += u32::try_from(all.len() - kept.len()).unwrap_or(u32::MAX);
        if !kept.is_empty() {
            lines.push(format!("{mark}{}", kept.join(" ")));
        }
    }
    (lines.join("\n"), left_out)
}

/// Numbers of a text, each once.
fn numbers(s: &str) -> HashSet<String> {
    crate::numbers::numbers(s).into_iter().collect()
}

/// Its sentences, each on one line.
fn sentences(text: &str) -> Vec<String> {
    crate::sentences(text)
        .into_iter()
        .map(|r| squash(&text[r]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_named_table_is_known_however_it_is_written() {
        assert_eq!(named("What do Table 1's numbers say?"), ["1"]);
        assert_eq!(named("Compare (Table B.5) with tables II."), ["B.5", "II"]);
        assert_eq!(named("Compare tables 1, and (Tab. IV)."), ["1", "IV"]);
        assert_eq!(named("Is there a table of results?"), Vec::<String>::new());
    }

    #[test]
    fn a_column_is_named_by_the_headings_above_it() {
        assert_eq!(heading([("", "Error"), ("", "MLP")]), "Error MLP");
        assert_eq!(heading([("Layer", "5")]), "Layer 5");
        assert_eq!(heading([("", "Error"), ("", "Error")]), "Error");
    }

    #[test]
    fn refuted_statements_are_taken_out_and_the_rest_stays() {
        let fault = |line, sentence: &str| Fault {
            line,
            sentence: sentence.into(),
            why: String::new(),
        };
        let text = "It compares two models. A has 3.\n- B has 4. It is best.\n- C has 9.";
        let wrong = [
            fault(0, "A has 3."),
            fault(1, "B has 4."),
            fault(2, "C has 9."),
        ];
        assert_eq!(
            without(text, &wrong),
            ("It compares two models.\n- It is best.".to_string(), 3)
        );
        assert_eq!(without(text, &[]), (text.to_string(), 0));
    }

    /// Table 2 of arXiv 2111.12066, as the Document engine reads it.
    fn table() -> CellTable {
        let row = |r: [&str; 4]| r.map(str::to_string).to_vec();
        CellTable::new(
            "Table 2",
            "Table 2: Comparison of MAEs for room temperature (Tr) and hidden state (Tm) for proposed architectures",
            &[
                row(["state (Tm) for proposed architectures", "", "", ""]),
                row(["", "MLP", "PhysReg MLP", "PhysNet"]),
                row(["Tr", "0.209◦C", "0.197◦C", "0.226◦C"]),
                row(["Tm", "1.413◦C", "0.385◦C", "0.436◦C"]),
            ],
            1,
        )
        .unwrap_or_default()
    }

    fn refuted(answer: &str) -> Vec<String> {
        let t = table();
        faults(answer, &|_| (String::new(), vec![&t]))
            .into_iter()
            .map(|f| f.why)
            .collect()
    }

    #[test]
    fn values_written_as_formulas_belong_to_their_own_names() {
        let right = r"- **Room temperature ($T_r$):** MLP = $0.209^\circ\mathrm{C}$, PhysReg MLP = $0.197^\circ\mathrm{C}$, PhysNet = $0.226^\circ\mathrm{C}$. [1]";
        assert_eq!(refuted(right), Vec::<String>::new());
        let wrong = right.replace("0.226", "0.197");
        assert_eq!(refuted(&wrong).len(), 1);
    }

    #[test]
    fn a_table_is_shown_with_the_column_at_every_value() {
        let s = table().shown();
        assert!(
            s.contains("Tr (room temperature): MLP = 0.209◦C; PhysReg MLP = 0.197◦C"),
            "{s}"
        );
        assert!(s.contains("Tm (hidden state): MLP = 1.413◦C"), "{s}");
    }

    #[test]
    fn a_number_of_another_column_is_refuted() {
        // The answer shown in the README of 0.1.0-alpha.
        let why = refuted(
            "- PhysReg MLP has a lower MAE for room temperature (0.197°C) and hidden state (0.385°C) compared to plain MLP (0.226°C and 1.413°C), respectively [1].",
        );
        assert_eq!(why.len(), 1, "{why:?}");
        assert!(why[0].contains("MLP, Tr = 0.209◦C"), "{why:?}");
        for wrong in [
            "MLP: 0.226 °C.",
            "The error is 0.226 °C for MLP and 0.436 °C for PhysNet.",
            "For the hidden state:\n- MLP: 0.209 °C [1]\n- PhysNet: 0.436 °C [1]",
            "| Model | Room temperature | Hidden state |\n|---|---|---|\n| MLP | 0.226 | 1.413 |",
        ] {
            assert_eq!(refuted(wrong).len(), 1, "{wrong}");
        }
    }

    #[test]
    fn what_was_set_is_no_value() {
        // Table 1 of arXiv 2402.12652: "0.1" was taken for an error of the column "Advection".
        let row = |r: [&str; 3]| r.map(str::to_string).to_vec();
        let t = CellTable::new(
            "Table 1",
            "Table 1: Relative error",
            &[
                row(["Model", "Burgers", "Advection"]),
                row(["", "ν = 0.1", "β = 0.1"]),
                row(["U-Net", "0.1627", "0.0873"]),
                row(["FNO", "0.0155", "0.0089"]),
                row(["DeepONet", "0.1", "0.0186"]),
            ],
            1,
        )
        .unwrap_or_default();
        let why = |a: &str| faults(a, &|_| (String::new(), vec![&t]));
        for right in [
            "FNO reaches 0.0089 on Advection with β = 0.1 [1].",
            "For FNO on Burgers with ν = 0.1 the error is 0.0155 [1].",
            "Ratio of FNO to DeepONet on Advection: $ \\frac{0.0089}{0.0186} \\approx 0.48 $ [1]",
        ] {
            assert!(why(right).is_empty(), "{:?}", why(right));
        }
        assert_eq!(
            why("FNO reaches 0.0873 on Advection with β = 0.1 [1].").len(),
            1
        );
        assert_eq!(why("FNO reaches 0.1 on Burgers [1].").len(), 1);
    }

    #[test]
    fn a_column_known_by_its_number_is_named() {
        // Table 1 of arXiv 2211.08985: "0.58%" was looked for in the row "Layer".
        let row = |r: [&str; 4]| r.map(str::to_string).to_vec();
        let t = CellTable::new(
            "Table 1",
            "Table 1. The relative error L2 with different layers",
            &[
                row(["Layer", "1", "5", "6"]),
                row(["L2", "31.54%", "0.58%", "6.62%"]),
                row(["Time", "1528.5s", "14911.3s", "18498.5s"]),
            ],
            1,
        )
        .unwrap_or_default();
        let why = |a: &str| faults(a, &|_| (String::new(), vec![&t])).len();
        for right in [
            "- The relative error L2 with 5 layers is 0.58% [1].",
            "- With 6 layers, L2 is 6.62% [1].",
            "- Training takes 1528.5s with 1 layer [1].",
        ] {
            assert_eq!(why(right), 0, "{right}");
        }
        assert_eq!(
            why("- The relative error L2 with 5 layers is 6.62% [1]."),
            1
        );
    }

    #[test]
    fn what_the_cells_say_stands() {
        for right in [
            "- PhysReg MLP has a lower MAE for room temperature (0.197°C) and hidden state (0.385°C) compared to plain MLP (0.209°C and 1.413°C), respectively [1].",
            "- PhysNet has a higher MAE for room temperature (0.226°C) and hidden state (0.436°C) than PhysReg MLP [1].",
            "0.209 °C for MLP, 0.197 °C for PhysReg MLP and 0.226 °C for PhysNet.",
            "MLP, PhysReg MLP and PhysNet reach 0.209, 0.197 and 0.226 °C, respectively.",
            "- For room temperature (Tr):\n  - MLP: 0.209°C\n  - PhysNet: 0.226°C\n- For hidden state (Tm):\n  - MLP: 1.413°C\n  - PhysNet: 0.436°C",
            "| Model | Tr | Tm |\n|---|---|---|\n| MLP | 0.209 | 1.413 |\n| PhysNet | 0.226 | 0.436 |",
            "Our network reaches 0.226 °C, better than MLP on the hidden state.",
            "The MLP has 8 layers and was trained on 5,760 samples.",
        ] {
            assert_eq!(refuted(right), Vec::<String>::new(), "{right}");
        }
    }

    #[test]
    fn a_value_in_the_table_is_not_missing() {
        let said = "- For hidden state (Tm):\n  - MLP: The mean error is not provided, as conventional MLPs cannot estimate this state [1]";
        let why = refuted(said);
        assert_eq!(why.len(), 1, "{why:?}");
        assert!(why[0].contains("MLP, Tm = 1.413◦C"), "{why:?}");
        // Something else about the same row and column may well be missing.
        for other in [
            "The training time of MLP for the hidden state is not reported.",
            "The error of MLP on real data is not given.",
        ] {
            assert_eq!(refuted(other), Vec::<String>::new(), "{other}");
        }
    }

    #[test]
    fn a_bound_for_all_must_hold_for_all() {
        let all = "The error for room temperature and hidden state is consistently below 0.5°C for all models [1].";
        let why = refuted(all);
        assert_eq!(why.len(), 1, "{why:?}");
        assert!(why[0].contains("1.413"), "{why:?}");
        for right in [
            "The room temperature error is below 0.25°C for all models.",
            "The hidden state error is below 0.5°C for all physics-informed models.",
            "The hidden state error is not below 0.5°C for PhysNet alone.",
        ] {
            assert!(refuted(right).is_empty(), "{right}");
        }
    }

    #[test]
    fn a_number_the_text_gives_to_the_name_is_not_refuted() {
        let t = table();
        let text = "On real data the MLP reaches 0.226 on average.".to_string();
        let f = faults("On real data MLP reaches 0.226 [1].", &|_| {
            (text.clone(), vec![&t])
        });
        assert!(f.is_empty(), "{f:?}");
    }

    #[test]
    fn rows_of_words_are_no_headings_and_group_rows_head_the_rows_under_them() {
        let row = |r: [&str; 2]| r.map(str::to_string).to_vec();
        let t = CellTable::new(
            "Table A.4",
            "",
            &[
                row(["Parameter", "Value"]),
                row(["Optimizer", "Adam"]),
                row(["Batch Size", "2048"]),
                row(["Encoder Module", ""]),
                row(["Hidden Layers", "2"]),
            ],
            1,
        )
        .unwrap_or_default();
        assert_eq!(
            t.shown(),
            "Table A.4, cell by cell: Optimizer: Value = Adam. Batch Size: Value = 2048. [Encoder Module] Hidden Layers: Value = 2."
        );
    }

    #[test]
    fn a_table_without_names_or_numbers_is_not_compared() {
        let g = |r: &[&[&str]]| -> Vec<Vec<String>> {
            r.iter()
                .map(|r| r.iter().map(ToString::to_string).collect())
                .collect()
        };
        assert!(CellTable::new("", "", &g(&[&["a", "b"], &["c", "d"]]), 1).is_none());
        assert!(CellTable::new("", "", &g(&[&["", "1.5"], &["", "2.5"]]), 0).is_none());
    }
}
