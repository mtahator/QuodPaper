//! A table written out for a reader without the page: a line per row, the column's name at every
//! value.

use std::fmt::Write;

/// Longest text of a table (characters); the rows after it are counted, not shown.
const MOST: usize = 2_400;

fn one(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Names of the columns: the headings above each, joined. A number takes the name of its row:
/// "Layer 5".
fn columns(heads: &[Vec<String>], width: usize) -> Vec<String> {
    (0..width)
        .map(|j| {
            let mut name: Vec<String> = vec![];
            for h in heads {
                let mut c = h.get(j).map(|c| one(c)).unwrap_or_default();
                let row = h.first().map(|c| one(c)).unwrap_or_default();
                if j > 0 && !row.is_empty() && c.parse::<u32>().is_ok() {
                    c = format!("{row} {c}");
                }
                if !c.is_empty() && !name.contains(&c) {
                    name.push(c);
                }
            }
            name.join(" ")
        })
        .collect()
}

/// "Table 2: Tr: MLP = 0.209; LSTM = 0.226. …", or none for a table without cells.
#[must_use]
pub fn shown(label: &str, rows: &[Vec<String>], header_rows: usize) -> Option<String> {
    let (heads, body) = rows.split_at(header_rows.min(rows.len()));
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let names = columns(heads, width);
    let mut out = format!("{}, cell by cell:", one(label));
    let (mut written, mut left) = (0, 0);
    for r in body {
        let cells: Vec<String> = r
            .iter()
            .enumerate()
            .skip(1)
            .map(|(j, c)| (j, one(c)))
            .filter(|(_, c)| !c.is_empty())
            .map(|(j, c)| match names[j].as_str() {
                "" => c,
                n => format!("{n} = {c}"),
            })
            .collect();
        let name = r.first().map(|c| one(c)).unwrap_or_default();
        if cells.is_empty() && name.is_empty() {
            continue;
        }
        let line = match (name.as_str(), cells.is_empty()) {
            (n, true) => format!(" [{n}]"),
            ("", false) => format!(" {}.", cells.join("; ")),
            (n, false) => format!(" {n}: {}.", cells.join("; ")),
        };
        if left > 0 || out.chars().count() + line.chars().count() > MOST {
            left += 1;
            continue;
        }
        out.push_str(&line);
        written += 1;
    }
    if left > 0 {
        let _ = write!(out, " ({left} more rows)");
    }
    (written > 0).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(r: &[&[&str]]) -> Vec<Vec<String>> {
        r.iter()
            .map(|r| r.iter().map(ToString::to_string).collect())
            .collect()
    }

    #[test]
    fn a_numbered_column_has_the_name_of_its_numbers() {
        let t = rows(&[&["Layer", "1", "2"], &["L2", "31.54%", "21.98%"]]);
        assert_eq!(
            shown("Table 1", &t, 1).as_deref(),
            Some("Table 1, cell by cell: L2: Layer 1 = 31.54%; Layer 2 = 21.98%.")
        );
    }

    #[test]
    fn every_value_has_its_row_and_column() {
        let t = rows(&[
            &["", "Error", "Error"],
            &["", "MLP", "PhysNet"],
            &["Tr", "0.209", "0.226"],
            &["Group", "", ""],
        ]);
        assert_eq!(
            shown("Table 2", &t, 2).as_deref(),
            Some("Table 2, cell by cell: Tr: Error MLP = 0.209; Error PhysNet = 0.226. [Group]")
        );
    }

    #[test]
    fn a_long_table_says_how_much_is_left_out() {
        let mut t = rows(&[&["n", "value"]]);
        t.extend((0..400).map(|i| vec![format!("row {i}"), i.to_string()]));
        let s = shown("Table 1", &t, 1).unwrap_or_default();
        assert!(
            s.chars().count() < MOST + 40 && s.ends_with("more rows)"),
            "{s}"
        );
    }

    #[test]
    fn nothing_is_shown_of_a_table_without_cells() {
        assert_eq!(shown("Table 1", &rows(&[&["a", "b"]]), 1), None);
        assert_eq!(shown("Table 1", &[], 0), None);
    }
}
