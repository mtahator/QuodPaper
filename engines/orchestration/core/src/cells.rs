//! A table written out for a reader without the page: a line per row, the column's name at every
//! value.

use std::fmt::Write;

use ep_text::squash;
use ep_text::tables::{heading, row_said};

/// Longest text of a table (characters); the rows after it are counted, not shown.
const MOST: usize = 2_400;

/// "Table 2: Tr: MLP = 0.209; LSTM = 0.226. …", or none for a table without cells.
#[must_use]
pub fn shown(label: &str, rows: &[Vec<String>], header_rows: usize) -> Option<String> {
    let (heads, body) = rows.split_at(header_rows.min(rows.len()));
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let names: Vec<String> = (1..width)
        .map(|j| {
            heading(
                heads
                    .iter()
                    .filter_map(|h| Some((&**h.first()?, &**h.get(j)?))),
            )
        })
        .collect();
    let mut out = format!("{}, cell by cell:", squash(label));
    let (mut written, mut left) = (0, 0);
    for r in body {
        let Some((name, cells)) = r.split_first() else {
            continue;
        };
        let Some(line) = row_said(&squash(name), &names, cells).map(|l| format!(" {l}")) else {
            continue;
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
    fn an_empty_heading_row_names_nothing() {
        let t = rows(&[&[], &["", "MLP"], &["Tr", "0.209"]]);
        assert_eq!(
            shown("Table 2", &t, 2).as_deref(),
            Some("Table 2, cell by cell: Tr: MLP = 0.209.")
        );
    }

    #[test]
    fn nothing_is_shown_of_a_table_without_cells() {
        assert_eq!(shown("Table 1", &rows(&[&["a", "b"]]), 1), None);
        assert_eq!(shown("Table 1", &[], 0), None);
    }
}
