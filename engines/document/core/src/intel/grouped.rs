//! Rows of a table that belong together under one entry (P1.M4.TAB.1).
//!
//! A name for several rows ("Early" beside four seasons) is printed in the middle of them, or
//! beside the last. A reader finds it by the rulings; here the heights tell it: the entries of the
//! first column are each in the middle of the rows they stand for, and these rows make up the whole
//! table. Such entries go to the first of their rows, where every other table has them. When the
//! heights do not agree exactly, nothing moves.

use super::median;
use super::tables::{Word, value};

/// The words of a row, each with its column.
type Row = Vec<(usize, Word)>;

fn middle(w: &Word) -> f32 {
    f32::midpoint(w.rect.y0, w.rect.y1)
}

/// The height of what a row has in a column.
fn at(row: &Row, column: usize) -> Option<f32> {
    let own: Vec<f32> = row
        .iter()
        .filter(|(c, _)| *c == column)
        .map(|(_, w)| middle(w))
        .collect();
    (!own.is_empty()).then(|| median(own))
}

fn text(row: &Row, column: usize) -> String {
    row.iter()
        .filter(|(c, _)| *c == column)
        .map(|(_, w)| w.text.trim())
        .collect()
}

/// Two columns of which one has an entry in the middle between every two of the other
/// ("3.90" beside "2017: 10.57" and "2018: 26.04"): they are never filled in the same row, and are
/// two columns all the same.
pub(super) fn between(rows: &[Row], a: usize, b: usize, h: f32) -> bool {
    let of = |c: usize| -> Vec<f32> { rows.iter().filter_map(|r| at(r, c)).collect() };
    staggered(of(a), of(b), h)
}

/// The same for the heights of the entries of both columns.
pub(super) fn staggered(a: Vec<f32>, b: Vec<f32>, h: f32) -> bool {
    let (few, many) = match (a, b) {
        (a, b) if a.len() < b.len() => (a, b),
        (a, b) => (b, a),
    };
    let centred = few
        .iter()
        .filter(|y| {
            let above = many.iter().filter(|m| *m < y).map(|m| *y - m);
            let below = many.iter().filter(|m| *m > y).map(|m| m - *y);
            let (above, below) = (
                above.fold(f32::MAX, f32::min),
                below.fold(f32::MAX, f32::min),
            );
            above < h * 1.6 && below < h * 1.6 && (above - below).abs() < h * 0.35
        })
        .count();
    // The heading of the few stands in the row of the other heading.
    centred >= 3 && many.len() * 5 >= few.len() * 8 && centred * 5 >= (few.len() - 1) * 4
}

/// An entry that goes on under itself with the rest of its interval ("1.06 (1.05–" over "1.07)")
/// takes the whole line with it: a line without a name, all of it the rest of what stands above.
pub(super) fn close_brackets(rows: Vec<Row>) -> Vec<Row> {
    let open = |t: &str| t.rfind(['(', '[']) > t.rfind([')', ']']);
    let rest = |t: &str| {
        t.find([')', ']'])
            .is_some_and(|i| !t[..i].contains(['(', '[']))
    };
    let mut out: Vec<Row> = Vec::new();
    for r in rows {
        let goes_on = out.last().is_some_and(|above| {
            let mut columns: Vec<usize> = r.iter().map(|(c, _)| *c).collect();
            columns.dedup();
            let closes = |c: &usize| open(&text(above, *c)) && rest(&text(&r, *c));
            let beside = |c: &usize| {
                value(&text(above, *c)).is_some() && text(&r, *c).starts_with(['(', '['])
            };
            !columns.contains(&0)
                && columns.iter().any(closes)
                && columns.iter().all(|c| closes(c) || beside(c))
        });
        match out.last_mut() {
            Some(above) if goes_on => {
                above.extend(r);
                above.sort_by_key(|(c, _)| *c);
            }
            _ => out.push(r),
        }
    }
    out
}

/// Rows `first..=last` (of those a column fills) that one entry stands for.
type Group = (usize, usize);

/// The groups that entries at `names` make of rows at `ys`, each in the middle of its own.
fn centred(ys: &[f32], names: &[f32], h: f32) -> Option<Vec<Group>> {
    let mut out: Vec<Group> = Vec::new();
    let mut from = 0;
    for y in names {
        let off = |last: usize| (f32::midpoint(ys[from], ys[last]) - y).abs();
        let last = (from..ys.len()).min_by(|a, b| off(*a).total_cmp(&off(*b)))?;
        if off(last) > h * 0.3 {
            return None;
        }
        out.push((from, last));
        from = last + 1;
    }
    (from == ys.len()).then_some(out)
}

/// The groups of rows whose entries repeat ("Rotation", "Translation", "Closure", again and
/// again), with one name in each, always at the same place and never at the first.
fn repeated(rows: &[&Row], column: usize) -> Option<Vec<Group>> {
    let said: Vec<String> = rows.iter().map(|r| text(r, column)).collect();
    let n = said.len();
    let every = (2..=n / 2).find(|p| {
        n.is_multiple_of(*p) && (0..n - p).all(|i| said[i] == said[i + p]) && said[0] != said[1]
    })?;
    let named = |i: &usize| !text(rows[*i], 0).is_empty();
    let first = (0..every).find(named)?;
    let same = (0..n).all(|i| named(&i) == (i % every == first));
    (first > 0 && same).then(|| {
        (0..n / every)
            .map(|g| (g * every, (g + 1) * every - 1))
            .collect()
    })
}

/// The rows with each entry that stands for several of them in the first of these.
pub(super) fn rows(rows: Vec<Row>, columns: usize, h: f32) -> Vec<Row> {
    let filled = |c: usize| rows.iter().filter(|r| at(r, c).is_some()).count();
    let mut bases: Vec<usize> = (1..columns).filter(|&c| filled(c) > filled(0)).collect();
    bases.sort_by_key(|&c| std::cmp::Reverse(filled(c)));
    for base in bases {
        let own: Vec<usize> = (0..rows.len())
            .filter(|&i| at(&rows[i], base).is_some())
            .collect();
        for head in 1..own.len().min(5) {
            // The rows above are the heading: no numbers there.
            let above = own[head - 1];
            if rows[..=above]
                .iter()
                .flat_map(|r| (1..columns).map(|c| text(r, c)))
                .any(|t| value(&t).is_some())
            {
                break;
            }
            let body: Vec<&Row> = own[head..].iter().map(|&i| &rows[i]).collect();
            let ys: Vec<f32> = body.iter().filter_map(|r| at(r, base)).collect();
            let edge = f32::midpoint(at(&rows[above], base).unwrap_or(f32::MIN), ys[0]);
            let names: Vec<f32> = rows
                .iter()
                .filter_map(|r| at(r, 0))
                .filter(|y| *y > edge)
                .collect();
            // A name beside the first row is the usual table.
            if names.len() < 2 || names[0] < ys[0] + h * 0.3 {
                continue;
            }
            if let Some(g) = centred(&ys, &names, h) {
                return moved(&rows, columns, base, &ys, &g, h, true);
            }
            if let Some(g) = repeated(&body, base) {
                return moved(&rows, columns, base, &ys, &g, h, false);
            }
        }
    }
    rows
}

/// The rows after moving: the first column, and with `all` every column whose entries stand in the
/// middle of the groups.
fn moved(
    rows: &[Row],
    columns: usize,
    base: usize,
    ys: &[f32],
    groups: &[Group],
    h: f32,
    all: bool,
) -> Vec<Row> {
    // The group at a height.
    let ends: Vec<f32> = groups
        .iter()
        .map(|&(_, last)| {
            ys.get(last + 1)
                .map_or(f32::MAX, |next| f32::midpoint(ys[last], *next))
        })
        .collect();
    let top = groups.first().map_or(f32::MAX, |g| ys[g.0] - h * 0.7);
    let group = |y: f32| {
        (y > top)
            .then(|| ends.iter().position(|e| y < *e))
            .flatten()
    };
    let mut goes: Vec<bool> = (0..columns).map(|c| c == 0).collect();
    for (c, goes) in goes.iter_mut().enumerate().skip(1) {
        if !all || c == base {
            continue;
        }
        let lines: Vec<f32> = rows.iter().filter_map(|r| at(r, c)).collect();
        let mut several = false;
        *goes = groups.iter().enumerate().all(|(g, &(first, last))| {
            let own: Vec<f32> = (lines.iter().copied())
                .filter(|y| group(*y) == Some(g))
                .collect();
            let (Some(a), Some(b)) = (own.first(), own.last()) else {
                return true;
            };
            several |= last > first;
            let centre = f32::midpoint(ys[first], ys[last]);
            (f32::midpoint(*a, *b) - centre).abs() < h * 0.35
                && (last == first || own.len() <= last - first)
                // Entries beside rows of their own belong to these rows.
                && (own.len() < 2 || own.iter().all(|y| ys.iter().all(|r| (r - y).abs() > h * 0.2)))
        }) && several;
    }
    // The row of each height of the base column.
    let mut out: Vec<(f32, Row)> = Vec::new();
    let mut place = |y: f32, c: usize, w: Word| match out
        .iter_mut()
        .find(|(o, _)| (*o - y).abs() < f32::EPSILON)
    {
        Some((_, r)) => r.push((c, w)),
        None => out.push((y, vec![(c, w)])),
    };
    for r in rows {
        let height = median(r.iter().map(|(_, w)| middle(w)).collect());
        for (c, w) in r {
            let own = at(r, base).unwrap_or(height);
            let y = match group(own) {
                Some(g) if goes[*c] => ys[groups[g].0],
                // A piece of a row that stands a little higher or lower.
                Some(_) => ys
                    .iter()
                    .copied()
                    .find(|y| (y - own).abs() < h * 0.6)
                    .unwrap_or(own),
                None => own,
            };
            place(y, *c, w.clone());
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter()
        .map(|(_, mut r)| {
            r.sort_by_key(|(c, _)| *c);
            r
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::testing::page;
    use super::*;
    use ep_document_contract::{DocObject, ObjectKind};
    use ep_types::PageRect;

    /// The rows of a table of words, `|` between the cells.
    fn read(lines: &[(&str, f32, f32)]) -> Vec<String> {
        let lines: Vec<_> = lines.iter().map(|(t, x, y)| (*t, *x, *y, 10.0)).collect();
        let object = DocObject {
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
        let t = super::super::tables::table(&page(1, &lines), &object);
        let row = |r: &Vec<ep_document_contract::Cell>| {
            let cells: Vec<_> = r.iter().map(|c| c.text.as_str()).collect();
            cells.join("|")
        };
        t.rows.iter().map(row).collect()
    }

    #[test]
    fn a_name_in_the_middle_of_its_rows_goes_to_the_first() {
        let mut lines = vec![
            ("Site", 100.0, 100.0),
            ("Year", 200.0, 100.0),
            ("Yield", 300.0, 100.0),
        ];
        for (i, name) in ["North", "South", "Coast"].iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let y = 120.0 + 32.0 * i as f32;
            lines.push(("2017", 200.0, y));
            lines.push(("10.5", 300.0, y));
            lines.push((name, 100.0, y + 8.0));
            lines.push(("2018", 200.0, y + 16.0));
            lines.push(("26.1", 300.0, y + 16.0));
        }
        let rows = read(&lines);
        assert_eq!(rows[1], "North|2017|10.5", "{rows:?}");
        assert_eq!(rows[2], "|2018|26.1", "{rows:?}");
        assert_eq!(rows[3], "South|2017|10.5", "{rows:?}");
        assert_eq!(rows.len(), 7, "{rows:?}");
    }

    #[test]
    fn a_column_between_the_rows_of_another_is_a_column() {
        let ys = |from: f32, step: f32, n: u8| -> Vec<f32> {
            (0..n).map(|i| from + step * f32::from(i)).collect()
        };
        assert!(staggered(ys(8.0, 32.0, 4), ys(0.0, 16.0, 8), 10.0));
        // Rows of one column that stand apart are not two columns.
        assert!(!staggered(ys(0.0, 32.0, 4), ys(16.0, 32.0, 4), 10.0));
    }

    #[test]
    fn the_rest_of_an_interval_goes_to_its_beginning() {
        let word = |t: &str, x: f32, y: f32| Word {
            text: t.into(),
            rect: PageRect {
                page: 1,
                x0: x,
                y0: y,
                x1: x + 30.0,
                y1: y + 10.0,
            },
            hyphen: false,
        };
        let rows = vec![
            vec![
                (0, word("Age", 0.0, 0.0)),
                (1, word("1.06 (1.05\u{2013}", 90.0, 0.0)),
            ],
            vec![(1, word("1.07)", 90.0, 11.0))],
            vec![
                (0, word("Income", 0.0, 22.0)),
                (1, word("0.98", 90.0, 22.0)),
            ],
        ];
        let rows = close_brackets(rows);
        assert_eq!(rows.len(), 2);
        assert_eq!(text(&rows[0], 1), "1.06 (1.05\u{2013}1.07)");
    }
}
