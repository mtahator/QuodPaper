//! Tables exactly (plan 2026-12-12 C6): regression tables (a coefficient with its standard error
//! in brackets on the next row, significance stars, statistics, fixed-effects and controls rows),
//! notes under a table, and model numbers "(1) (2)" as a header.

use std::sync::LazyLock;

use ep_document_contract::{Cell, RowKind};
use regex::Regex;

use super::tables::value;

/// The number before an error in brackets in the same cell: "0.21*** (0.03)" → "0.21***".
#[must_use]
pub fn without_error(text: &str) -> Option<&str> {
    let t = text.trim();
    let open = t.rfind(['(', '['])?;
    let (first, error) = t.split_at(open);
    let first = first.trim_end();
    (!first.is_empty() && first.len() < t.len() && bracketed(error) && !first.ends_with(['(', '[']))
        .then_some(first)
        .filter(|f| !f.contains(['(', '[']))
}

/// Significance stars after a number ("0.21***" → 3, "0.21*** (0.03)" → 3); none after a word.
#[must_use]
pub fn stars(text: &str) -> u8 {
    let t = without_error(text).unwrap_or(text).trim();
    let n = t.chars().rev().take_while(|c| *c == '*').count();
    if n == 0 || value(t).is_none() {
        return 0;
    }
    u8::try_from(n.min(4)).unwrap_or(4)
}

/// A number in brackets on its own: a standard error, t- or z-value ("(0.045)", "[1.96]").
#[must_use]
pub fn bracketed(text: &str) -> bool {
    let t = text.trim().trim_end_matches('*');
    ((t.starts_with('(') && t.ends_with(')')) || (t.starts_with('[') && t.ends_with(']')))
        && value(t).is_some()
}

/// A model number in a header: "(1)", "(12)", "Model 2", "M3".
#[must_use]
pub fn model_number(text: &str) -> bool {
    static M: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:\(\d{1,2}\)|\[\d{1,2}\]|(?i:model)\s*\d{1,2}|M\d{1,2})$")
            .unwrap_or_else(|_| unreachable!())
    });
    M.is_match(text.trim())
}

/// A row whose entries (after the first column) are all model numbers.
#[must_use]
pub fn model_numbers(row: &[Cell]) -> bool {
    let rest: Vec<&Cell> = row.iter().skip(1).filter(|c| !c.text.is_empty()).collect();
    rest.len() >= 2 && rest.iter().all(|c| model_number(&c.text))
}

/// A note at the foot of a table: "Note:", "Notes.", "Source:", "* p < 0.05", "Standard errors …".
#[must_use]
pub fn is_note(text: &str) -> bool {
    let t = text.trim_start();
    let lower = t.to_lowercase();
    ["note", "notes", "source", "sources"].iter().any(|w| {
        lower
            .strip_prefix(w)
            .is_some_and(|r| r.starts_with([':', '.']))
    }) || [
        "standard errors",
        "robust standard errors",
        "clustered standard errors",
        "t-statistics",
        "t statistics",
        "z-statistics",
        "significance",
    ]
    .iter()
    .any(|p| lower.starts_with(p))
        || (t.starts_with('*') && (lower.contains("p <") || lower.contains("p<")))
}

/// First words of rows of model statistics.
const STARTS: [&str; 22] = [
    "observations",
    "obs.",
    "n",
    "r2",
    "r²",
    "r-squared",
    "r squared",
    "adjusted r",
    "adj. r",
    "pseudo r",
    "log likelihood",
    "log-likelihood",
    "aic",
    "bic",
    "f-statistic",
    "f statistic",
    "fixed effects",
    "controls",
    "clusters",
    "number of",
    "within r",
    "mean of dep",
];

/// A row of model statistics, fixed effects or controls (by its first cell).
#[must_use]
pub fn is_statistic(first: &str) -> bool {
    let l = first.trim().to_lowercase();
    STARTS
        .iter()
        .any(|s| l == *s || l.starts_with(&format!("{s} ")) || l.starts_with(&format!("{s}:")))
        || l.ends_with(" fe")
        || l.ends_with(" fixed effects")
        || l.ends_with(" controls")
}

/// What each row is, and whether the table is a regression table.
#[must_use]
pub fn kinds(rows: &[Vec<Cell>], header_rows: usize) -> (Vec<RowKind>, bool) {
    let mut errors = false;
    let kinds = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            if i < header_rows {
                return RowKind::Header;
            }
            let first = r.first().map_or("", |c| c.text.as_str());
            let rest: Vec<&Cell> = r.iter().skip(1).filter(|c| !c.text.is_empty()).collect();
            if first.trim().is_empty()
                && !rest.is_empty()
                && rest.iter().all(|c| bracketed(&c.text))
            {
                errors = true;
                RowKind::Error
            } else if is_statistic(first) {
                RowKind::Statistic
            } else {
                RowKind::Data
            }
        })
        .collect();
    let starred = rows.iter().skip(header_rows).flatten().any(|c| c.stars > 0);
    (kinds, errors || starred)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_brackets_and_model_numbers() {
        assert_eq!(stars("0.081***"), 3);
        assert_eq!(stars("−1.2*"), 1);
        assert_eq!(stars("Yes*"), 0);
        assert_eq!(stars("0.5"), 0);
        assert_eq!(stars("0.21*** (0.03)"), 3);
        assert_eq!(without_error("0.21*** (0.03)"), Some("0.21***"));
        assert_eq!(without_error("(0.03)"), None);
        assert_eq!(value("0.21*** (0.03)"), Some(0.21));
        assert_eq!(value("12.3 (4.5)"), Some(12.3));
        assert!(bracketed("(0.004)"));
        assert!(bracketed("[1.96]"));
        assert!(!bracketed("0.004"));
        assert!(model_number("(3)") && model_number("Model 2") && !model_number("(0.3)"));
        assert!(is_note("Note: Standard errors in parentheses."));
        assert!(is_note("*** p<0.01, ** p<0.05"));
        assert!(!is_note("Notebook sales"));
        assert!(is_statistic("Observations") && is_statistic("Year FE") && is_statistic("R²"));
        assert!(!is_statistic("Education"));
    }
}
