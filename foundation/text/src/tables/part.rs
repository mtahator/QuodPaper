//! The part of a table a question asks for (docs/design/table-rows-2026-12-22.md): rows and columns
//! found by their names, and the part written out for the model.

use std::collections::BTreeSet;
use std::fmt::Write;

use super::{CellTable, lower, nums, row_said, same};
use crate::squash;
use crate::words::{is_stop, stem};

/// Cells after the first that may be added to a row's name to tell it from others.
const NAMING: usize = 6;
/// Columns whose largest and smallest value are worked out.
const RANKED: usize = 8;

/// Names of rows or columns, each with a short key.
pub type Keyed = Vec<(String, String)>;

/// Rows and columns of a table, by their number.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Part {
    /// Rows; none: none was found.
    pub rows: BTreeSet<usize>,
    /// Columns; none: none was found. Those that name the rows are never among them.
    pub columns: BTreeSet<usize>,
}

/// Which end of the numbers a question asks for.
fn ends(question: &str) -> (bool, bool) {
    let q: Vec<String> = crate::words::words(question).collect();
    let has = |all: &[&str]| q.iter().any(|w| all.contains(&w.as_str()));
    let either = has(&["best", "worst", "fastest", "slowest", "extreme"]);
    (
        either
            || has(&[
                "highest", "largest", "greatest", "biggest", "maximum", "max", "longest",
            ]),
        either
            || has(&[
                "lowest", "smallest", "least", "minimum", "min", "fewest", "shortest",
            ]),
    )
}

/// The words of a name or a question for comparing: "1.5" is one, "Table 2" is none.
fn tokens(text: &str) -> BTreeSet<String> {
    let chars = lower(text);
    let mut all: Vec<String> = vec![];
    let mut word = String::new();
    for (i, c) in chars.iter().enumerate() {
        let digit = |k: Option<usize>| {
            k.and_then(|k| chars.get(k))
                .is_some_and(char::is_ascii_digit)
        };
        let point = *c == '.' && digit(i.checked_sub(1)) && digit(Some(i + 1));
        if c.is_alphanumeric() || point {
            word.push(*c);
        } else {
            all.push(std::mem::take(&mut word));
        }
    }
    all.push(word);
    all.retain(|w| !w.is_empty());
    let mut out = BTreeSet::new();
    let mut label = false;
    for w in all {
        let number = w.starts_with(|c: char| c.is_ascii_digit());
        if (!label || !number) && !is_stop(&w) {
            out.insert(stem(&w));
        }
        label = matches!(w.as_str(), "table" | "tables" | "tab");
    }
    out
}

/// The names a question means: said whole, or more of it said than of any other. A word that all
/// names have tells nothing.
fn meant(names: &[(usize, String, String)], asked: &BTreeSet<String>) -> BTreeSet<usize> {
    let of: Vec<BTreeSet<String>> = names.iter().map(|(_, _, full)| tokens(full)).collect();
    let telling = |w: &&String| of.len() < 2 || !of.iter().all(|t| t.contains(*w));
    let met: Vec<BTreeSet<&String>> = of
        .iter()
        .map(|t| t.intersection(asked).filter(telling).collect())
        .collect();
    let mut out = BTreeSet::new();
    for (k, (id, own, _)) in names.iter().enumerate() {
        let own = tokens(own);
        let whole = !own.is_empty() && own.is_subset(asked) && !met[k].is_empty();
        let beaten = met
            .iter()
            .any(|m| m.len() > met[k].len() && met[k].is_subset(m));
        if whole || (!met[k].is_empty() && !beaten) {
            out.insert(*id);
        }
    }
    out
}

impl CellTable {
    /// Rows that hold values: not the headings that stand between them.
    fn data(&self) -> Vec<usize> {
        (0..self.cells.len())
            .filter(|i| !self.heads_others(*i) && !self.repeats(*i))
            .collect()
    }

    /// A row with a name and nothing else heads those under it.
    fn heads_others(&self, i: usize) -> bool {
        self.cells[i].iter().skip(1).all(String::is_empty)
    }

    /// The headings printed again over the next part of a table.
    fn repeats(&self, i: usize) -> bool {
        let r = &self.cells[i];
        let said = |j: usize| {
            let (name, cell) = (&self.columns[j], &r[j]);
            cell.is_empty() || name == cell || *name == format!("{} {cell}", r[0])
        };
        !self.heads_others(i) && (1..r.len().min(self.columns.len())).all(said)
    }

    /// How many of the first columns name the rows: cells are added while two names are the same.
    fn naming(&self) -> usize {
        let data = self.data();
        let widest = NAMING.min(self.columns.len().saturating_sub(2)).max(1);
        let distinct = |n: usize| {
            let names: BTreeSet<String> = data.iter().map(|i| self.full(*i, n)).collect();
            names.len()
        };
        (1..=widest)
            .find(|n| distinct(*n) == data.len())
            // Never the same number of names as with fewer columns: those add nothing.
            .or_else(|| (1..=widest).max_by_key(|n| (distinct(*n), std::cmp::Reverse(*n))))
            .unwrap_or(1)
    }

    /// Columns that help to name the rows and hold few different values, over and over: what was
    /// set, not what came of it.
    pub(super) fn settings(&self) -> Vec<usize> {
        let data = self.data();
        (1..self.naming())
            .filter(|j| {
                let held: BTreeSet<&String> =
                    data.iter().filter_map(|i| self.cells[*i].get(*j)).collect();
                held.len() * 2 <= data.len()
            })
            .collect()
    }

    /// The headings a row stands under, then its first `n` cells.
    fn full(&self, i: usize, n: usize) -> String {
        let mut parts = self.above(i);
        for (j, c) in self.cells[i].iter().take(n).enumerate() {
            if c.is_empty() {
                continue;
            }
            // "1.5" alone says nothing: it takes the name of its column, or the heading over it.
            let bare = c.starts_with(|c: char| c.is_ascii_digit());
            let over = parts.last_mut().filter(|p| !p.contains(' '));
            match (self.columns.get(j), over) {
                (Some(name), _) if bare && j > 0 && !name.is_empty() => {
                    parts.push(format!("{name} {c}"));
                }
                (_, Some(over)) if bare && j == 0 => *over = format!("{over} {c}"),
                _ => parts.push(c.clone()),
            }
        }
        parts.join(", ")
    }

    /// The headings over a row, the outermost first.
    fn above(&self, i: usize) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        let mut from = i;
        // Up to the nearest heading, over the rows it heads.
        while from > 0 && !self.heads_others(from - 1) && !self.repeats(from - 1) {
            from -= 1;
        }
        while from > 0 && (self.heads_others(from - 1) || self.repeats(from - 1)) {
            from -= 1;
            if self.heads_others(from) && !self.cells[from][0].is_empty() {
                out.push(self.cells[from][0].clone());
            }
        }
        if from == 0 {
            out.extend(self.over.iter().rev().cloned());
        }
        out.reverse();
        out
    }

    /// The columns with values, by number and name.
    fn values(&self) -> impl Iterator<Item = usize> + '_ {
        (self.naming()..self.columns.len()).filter(|j| {
            self.cells
                .iter()
                .any(|r| r.get(*j).is_some_and(|c| !c.is_empty()))
        })
    }

    /// How many rows hold values.
    #[must_use]
    pub fn len(&self) -> usize {
        self.data().len()
    }

    /// Whether no row holds values.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.data().is_empty()
    }

    /// Another word for a name, from the caption, with it.
    fn known(&self, name: &str) -> String {
        let also = self.aliases.iter().filter(|(_, of)| same(of, name));
        also.fold(name.to_string(), |s, (a, _)| format!("{s} {a}"))
    }

    /// The rows and columns whose names the question says.
    #[must_use]
    pub fn asked(&self, question: &str) -> Part {
        let asked = tokens(question);
        let n = self.naming();
        let rows: Vec<_> = self
            .data()
            .into_iter()
            .map(|i| {
                let own = self.cells[i].iter().take(n).cloned().collect::<Vec<_>>();
                (i, own.join(" "), self.known(&self.full(i, n)))
            })
            .collect();
        let columns: Vec<_> = self
            .values()
            .map(|j| (j, self.columns[j].clone(), self.known(&self.columns[j])))
            .collect();
        Part {
            rows: meant(&rows, &asked),
            columns: meant(&columns, &asked),
        }
    }

    /// Of the columns the question says, those named whole with a number ("NP 160"): no other
    /// column is asked for then.
    #[must_use]
    pub fn steps_asked(&self, question: &str) -> BTreeSet<usize> {
        let asked = tokens(question);
        self.values()
            .filter(|j| {
                let name = tokens(&self.columns[*j]);
                let number = |w: &String| w.starts_with(|c: char| c.is_ascii_digit());
                name.iter().any(number) && name.is_subset(&asked)
            })
            .collect()
    }

    /// Whether the question asks for the largest or smallest and code can give it over the whole
    /// table: no rows have to be picked.
    #[must_use]
    pub fn ranks_whole(&self, question: &str) -> bool {
        let (high, low) = ends(question);
        let columns: Vec<usize> = self.values().collect();
        (high || low) && (columns.len() <= RANKED || self.are_steps(&columns))
    }

    /// Columns that are steps of one thing: "Nn 2", "Nn 5".
    fn are_steps(&self, columns: &[usize]) -> bool {
        let step = |j: &usize| {
            let (name, n) = self.columns[*j].rsplit_once(' ')?;
            n.parse::<f64>().ok().map(|_| name)
        };
        let first = columns.first().and_then(step);
        columns.len() > 1 && first.is_some() && columns.iter().all(|j| step(j) == first)
    }

    /// The names of the columns and rows with values, each with its number, for a model to choose
    /// from: `("c5", "ρ (%) Lik.")`, `("r1", "Direct, Full, GPT-4o")`.
    #[must_use]
    pub fn names(&self) -> (Keyed, Keyed) {
        let n = self.naming();
        (
            self.values()
                .map(|j| (format!("c{j}"), self.columns[j].clone()))
                .collect(),
            self.data()
                .into_iter()
                .map(|i| (format!("r{}", i + 1), self.full(i, n)))
                .collect(),
        )
    }

    /// The part the keys of [`Self::names`] stand for; keys it has not are left out.
    #[must_use]
    pub fn picked<'k>(&self, keys: impl IntoIterator<Item = &'k str>) -> Part {
        let (columns, rows) = (self.values().collect::<Vec<_>>(), self.data());
        let mut out = Part::default();
        for k in keys {
            let Some((kind, n)) = k.split_at_checked(1) else {
                continue;
            };
            match (kind, n.parse::<usize>()) {
                ("r", Ok(n)) if n > 0 && rows.contains(&(n - 1)) => {
                    out.rows.insert(n - 1);
                }
                ("c", Ok(n)) if columns.contains(&n) => {
                    out.columns.insert(n);
                }
                _ => {}
            }
        }
        out
    }

    /// A part written out like [`Self::shown`], in at most about `most` bytes, and how many rows
    /// of it fitted. No rows or no columns: all of them. When the question asks for the largest or
    /// smallest, those of the part are said first.
    #[must_use]
    pub fn shown_part(&self, part: &Part, question: &str, most: usize) -> (String, usize) {
        let n = self.naming();
        let rows: Vec<usize> = self
            .data()
            .into_iter()
            .filter(|i| part.rows.is_empty() || part.rows.contains(i))
            .collect();
        let columns: Vec<usize> = self
            .values()
            .filter(|j| part.columns.is_empty() || part.columns.contains(j))
            .collect();
        let names: Vec<String> = columns.iter().map(|j| self.columns[*j].clone()).collect();
        let (ranked, ends) = self.ranked(&rows, &columns, n, ends(question));
        let room = most.saturating_sub(ranked.len() + self.label.len() + 60);
        let lines: Vec<(usize, String)> = rows
            .iter()
            .filter_map(|i| {
                let cells: Vec<String> = columns
                    .iter()
                    .map(|j| self.cells[*i].get(*j).cloned().unwrap_or_default())
                    .collect();
                Some((*i, row_said(&self.full(*i, n), &names, &cells)?))
            })
            .collect();
        // Rows that do not all fit say less than those the largest and smallest stand in.
        let all = lines.iter().map(|(_, l)| l.len() + 1).sum::<usize>() <= room;
        let mut body = String::new();
        let mut fitted = 0;
        for (i, row) in &lines {
            if !all && !ends.is_empty() && !ends.contains(i) {
                continue;
            }
            if body.len() + row.len() + 1 > room {
                break;
            }
            let _ = write!(body, " {row}");
            fitted += 1;
        }
        let of = self.len();
        let head = if fitted == of {
            format!("{}, cell by cell:", self.label)
        } else {
            format!("{}, cell by cell ({fitted} of its {of} rows):", self.label)
        };
        (format!("{head}{ranked}{body}"), fitted)
    }

    /// " Largest ρ (%): 89.6 (Direct, GPT-4o)." of the rows and columns: over all columns when they
    /// are steps of one thing ("Nn 2", "Nn 5"), else of each.
    fn ranked(
        &self,
        rows: &[usize],
        columns: &[usize],
        naming: usize,
        (high, low): (bool, bool),
    ) -> (String, BTreeSet<usize>) {
        if (!high && !low) || rows.len() < 2 {
            return (String::new(), BTreeSet::new());
        }
        let steps = self.are_steps(columns);
        let groups: Vec<Vec<usize>> = if steps {
            vec![columns.to_vec()]
        } else {
            columns.iter().take(RANKED).map(|j| vec![*j]).collect()
        };
        let of = match rows.len() {
            n if n == self.len() => "all rows".to_string(),
            n => format!("these {n} rows"),
        };
        let mut out = String::new();
        let mut at_rows = BTreeSet::new();
        for g in groups {
            let read: Vec<(f64, usize, usize)> = rows
                .iter()
                .flat_map(|i| g.iter().map(move |j| (*i, *j)))
                .filter_map(|(i, j)| {
                    let n = nums(&lower(self.cells[i].get(j)?));
                    n.first().map(|n| (n.value, i, j))
                })
                .collect();
            if read.len() < 2 {
                continue;
            }
            let what = if steps { "value" } else { &self.columns[g[0]] };
            let mut say = |word: &str, at: Option<&(f64, usize, usize)>| {
                if let Some((_, i, j)) = at {
                    at_rows.insert(*i);
                    let mut name = self.full(*i, naming);
                    if steps {
                        name = format!("{name} and {}", self.columns[*j]);
                    }
                    let _ = write!(
                        out,
                        " {word} {what} of {of}: {} (at {name}).",
                        squash(&self.cells[*i][*j])
                    );
                }
            };
            if high {
                say(
                    "Largest",
                    read.iter().rev().max_by(|a, b| a.0.total_cmp(&b.0)),
                );
            }
            if low {
                say("Smallest", read.iter().min_by(|a, b| a.0.total_cmp(&b.0)));
            }
        }
        (out, at_rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(label: &str, caption: &str, heads: usize, rows: &[&str]) -> CellTable {
        let grid: Vec<Vec<String>> = rows
            .iter()
            .map(|r| r.split('|').map(squash).collect())
            .collect();
        CellTable::new(label, caption, &grid, heads).expect("a table")
    }

    /// Table 1 of arXiv 2510.08338, a part of it.
    fn ratings() -> CellTable {
        table(
            "Table 1",
            "Metrics for all experiments",
            2,
            &[
                "Elicit. | Dem. | Model | Stim. | T | Best | ρ (%) | ρ (%) | K | K",
                " | | | | | | SSR | Lik. | SSR | Lik.",
                "Direct | Full | GPT-4o | Text | 1.5 | | | 88.5 | | 0.37",
                "Direct | Full | GPT-4o | Text | 0.5 | | | 89.6 | | 0.36",
                "Direct | Full | Gem-2f | Text | 1.5 | | | 68.4 | | 0.46",
                "Direct | Full | Gem-2f | Image | 0.5 | | | 80.2 | | 0.39",
                "Textual | Full | GPT-4o | Text | 0.5 | 4 | 83.1 | | 0.84 |",
                "Textual | Full | GPT-4o | Text | 0.5 | avg. | 82.5 | 69.2 | 0.84 | 0.64",
                "Textual | None | Gem-2f | Image | 0.5 | 4 | 50.1 | | 0.91 |",
            ],
        )
    }

    /// Table 1 of PLOS ONE 0232683, a part of it.
    fn panels() -> CellTable {
        table(
            "Table 1",
            "Relative L2 errors",
            2,
            &[
                "Panel A: Average over 1 realization | Panel A: Average over 1 realization | Panel A: Average over 1 realization | Panel A: Average over 1 realization",
                "NP | 80 | 160 | 320",
                "Nb | | |",
                "48 | 0.0013 | 0.0035 | 0.0002",
                "96 | 0.0017 | 0.0009 | 0.0007",
                "Panel B: Average over 3 realizations | | |",
                "NP | 80 | 160 | 320",
                "Nb | | |",
                "48 | 0.0072 | 0.0042 | 0.0060",
                "96 | 0.0011 | 0.0008 | 0.0019",
            ],
        )
    }

    fn said(t: &CellTable, q: &str) -> String {
        t.shown_part(&t.asked(q), q, 1500).0
    }

    #[test]
    fn the_rows_of_a_method_and_the_largest_of_them() {
        let q = "What is the highest correlation attainment of the direct method in Table 1, and which model reaches it?";
        let s = said(&ratings(), q);
        assert!(
            s.starts_with("Table 1, cell by cell (4 of its 7 rows):"),
            "{s}"
        );
        assert!(
            s.contains(
                "Largest ρ (%) Lik. of these 4 rows: 89.6 (at Direct, Full, GPT-4o, Text, T 0.5"
            ),
            "{s}"
        );
        assert!(!s.contains("Textual"), "{s}");
    }

    #[test]
    fn a_row_named_by_several_cells_is_found_alone() {
        let q = "What does Gem-2f reach with direct ratings from text at T = 1.5?";
        let s = said(&ratings(), q);
        assert!(s.contains("68.4") && s.contains("1 of its 7 rows"), "{s}");
    }

    #[test]
    fn what_was_set_for_a_row_is_not_what_it_reached() {
        let t = ratings();
        assert_eq!(t.settings(), [1, 2, 3, 4, 5]);
        let source = |_: &[u32]| (String::new(), vec![&t]);
        let answer =
            "The attainment for Gem-2f with direct ratings from text at T = 1.5 is ρ = 68.4% [1].";
        assert_eq!(super::super::faults(answer, &source).len(), 0);
    }

    #[test]
    fn a_row_of_each_panel_with_the_panel_named() {
        let t = panels();
        let part = t.asked("What is the error for Nb = 96 and Np = 160 in Table 1?");
        assert_eq!((part.rows.len(), part.columns.len()), (2, 1));
        let s = t.shown_part(&part, "", 1500).0;
        assert_eq!(
            s,
            "Table 1, cell by cell (2 of its 4 rows): Panel A: Average over 1 realization, Nb 96: NP 160 = 0.0009. Panel B: Average over 3 realizations, Nb 96: NP 160 = 0.0008."
        );
    }

    #[test]
    fn the_largest_over_all_steps_of_one_thing() {
        let s = said(&panels(), "What is the largest error?");
        assert!(
            s.contains("Largest value of all rows: 0.0072 (at Panel B: Average over 3 realizations, Nb 48 and NP 80)."),
            "{s}"
        );
    }

    #[test]
    fn of_a_table_too_long_the_row_of_the_largest_is_shown() {
        let (q, t) = ("What is the largest error?", panels());
        assert!(t.ranks_whole(q));
        let (s, n) = t.shown_part(&t.asked(q), q, 260);
        assert!(n == 1 && s.contains("Nb 48: NP 80 = 0.0072;"), "{s}");
        assert_eq!(t.steps_asked("Nb = 96 and Np = 160?"), BTreeSet::from([2]));
    }

    #[test]
    fn the_shorter_of_two_names_is_kept_when_said_whole() {
        let t = table(
            "Table 2",
            "Errors",
            1,
            &["Model | Error", "MLP | 1", "PhysReg MLP | 2", "PhysNet | 3"],
        );
        let of = |q: &str| t.asked(q).rows.into_iter().collect::<Vec<_>>();
        assert_eq!(of("Compare MLP and PhysReg MLP"), [0, 1]);
        assert_eq!(of("What does PhysNet reach?"), [2]);
        assert_eq!(of("Who paid for it?"), [0_usize; 0]);
    }

    #[test]
    fn what_does_not_fit_is_counted() {
        let rows: Vec<String> = std::iter::once("n | value".to_string())
            .chain((0..200).map(|i| format!("row {i} | {i}.5")))
            .collect();
        let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
        let t = table("Table 3", "", 1, &rows);
        let (s, n) = t.shown_part(&Part::default(), "", 600);
        assert!(s.len() <= 600 && n < 200, "{s}");
        assert!(s.contains(&format!("({n} of its 200 rows)")), "{s}");
    }

    #[test]
    fn the_keys_a_model_picks_are_those_of_the_names() {
        let t = panels();
        let (columns, rows) = t.names();
        assert_eq!(columns[1], ("c2".into(), "NP 160".into()));
        assert_eq!(rows.len(), 4);
        let part = t.picked([rows[1].0.as_str(), "c2", "r99", "c0", "all", ""]);
        assert_eq!(part.columns, BTreeSet::from([2]));
        assert!(
            t.shown_part(&part, "", 900)
                .0
                .contains("Nb 96: NP 160 = 0.0009.")
        );
    }
}
