//! Details of an item that were not given, read from the entry as printed (or from a PDF's
//! subject line, which often reads "Journal 12 (2020) 34-56").

use ep_text::squash;
use std::sync::LazyLock;

use ep_publishing_contract::{Detail, Item, Kind};
use regex::Regex;

#[allow(clippy::expect_used)] // the patterns are constants
fn re(p: &str) -> Regex {
    Regex::new(p).expect("valid pattern")
}

/// "12(3):45-67", "12 (3), 45–67".
static VOL_ISSUE_PAGES: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\b(\d{1,4})\s*\(\s*([0-9][0-9A-Za-z/\-–]{0,8})\s*\)\s*[:,]?\s*(e?\d+(?:\s*[-–—]\s*e?\d+)?)?",
    )
});
/// "12:45-67" (Vancouver).
static VOL_PAGES: LazyLock<Regex> =
    LazyLock::new(|| re(r"\b(\d{1,4})\s*:\s*(e?\d+(?:\s*[-–—]\s*e?\d+)?)\b"));
/// ", 30, 5998–6008" (APA, after the journal).
static COMMA_VOL_PAGES: LazyLock<Regex> =
    LazyLock::new(|| re(r",\s*(\d{1,4})\s*,\s*(e?\d+(?:\s*[-–—]\s*e?\d+)?)\b"));
static VOL: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\bvol(?:ume)?\.?\s*(\d+)"));
static NO: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:no|issue)\.?\s*(\d+)"));
static PP: LazyLock<Regex> = LazyLock::new(|| re(r"\bpp?\.\s*(\d+(?:\s*[-–—]\s*\d+)?)"));
static YEAR: LazyLock<Regex> = LazyLock::new(|| re(r"\b(1[89]\d{2}|20\d{2})[a-z]?\b"));
static DOI: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(10\.\d{4,9}/[^\s,;]+)"));

fn is_year(s: &str) -> bool {
    YEAR.is_match(s) && s.len() == 4
}

fn set(field: &mut Option<String>, value: &str) {
    let v = value.trim();
    if field.is_none() && !v.is_empty() {
        *field = Some(v.to_string());
    }
}

/// Where the volume begins in `s`, if a volume is printed.
fn volume_at(s: &str) -> Option<usize> {
    let bracketed = VOL_ISSUE_PAGES
        .captures_iter(s)
        .find(|c| !is_year(&c[2]))
        .and_then(|c| c.get(0));
    let colon = VOL_PAGES.captures(s).and_then(|c| c.get(0));
    let word = VOL.captures(s).and_then(|c| c.get(0));
    let comma = COMMA_VOL_PAGES.captures(s).and_then(|c| c.get(0));
    [bracketed, colon, word, comma]
        .into_iter()
        .flatten()
        .map(|m| m.start())
        .min()
}

fn numbers(item: &mut Item, s: &str) {
    if let Some(c) = VOL_ISSUE_PAGES.captures_iter(s).find(|c| !is_year(&c[2])) {
        set(&mut item.volume, &c[1]);
        set(&mut item.issue, &c[2]);
        if let Some(p) = c.get(3) {
            set(&mut item.pages, p.as_str());
        }
    }
    if let Some(c) = VOL_PAGES.captures(s) {
        if !is_year(&c[1]) {
            set(&mut item.volume, &c[1]);
        }
        set(&mut item.pages, &c[2]);
    }
    if let Some(c) = COMMA_VOL_PAGES.captures(s) {
        set(&mut item.volume, &c[1]);
        set(&mut item.pages, &c[2]);
    }
    if let Some(c) = VOL.captures(s) {
        set(&mut item.volume, &c[1]);
    }
    if let Some(c) = NO.captures(s) {
        set(&mut item.issue, &c[1]);
    }
    if let Some(c) = PP.captures(s) {
        set(&mut item.pages, &c[1]);
    }
}

fn clean_container(s: &str) -> Option<String> {
    let s = s
        .trim_start_matches(|c: char| ".,;:\"'”’“‘ ".contains(c))
        .trim_start_matches("In: ")
        .trim_start_matches("In ");
    let s = s.trim_end_matches(|c: char| ".,;:([ ".contains(c));
    let letters = s.chars().filter(|c| c.is_alphabetic()).count();
    (letters >= 2 && s.chars().count() <= 160 && !is_year(s)).then(|| s.to_string())
}

/// Fill what `item` lacks from `item.text` (the entry as printed). Given fields are never changed.
pub fn complete(item: &mut Item) {
    let Some(text) = item.text.clone() else {
        return;
    };
    let text = squash(&text);
    if let Some(c) = DOI.captures(&text) {
        set(&mut item.doi, c[1].trim_end_matches('.'));
    }
    if let Some(c) = YEAR.captures(&text) {
        set(&mut item.year, &c[1]);
    }
    // The journal follows the title and ends where the numbers begin.
    let title = item.title.trim().trim_end_matches('.').to_lowercase();
    // (Lower case can change lengths, so the place is checked to be in the text.)
    let found = (item.container.is_none() && title.chars().count() >= 8)
        .then(|| text.to_lowercase().find(&title))
        .flatten()
        .and_then(|at| text.get(at + title.len()..));
    if let Some(after) = found {
        let end = volume_at(after)
            .into_iter()
            .chain(YEAR.find(after).map(|m| m.start()))
            .chain(DOI.find(after).map(|m| m.start()))
            .min()
            .unwrap_or(after.len());
        item.container = clean_container(&after[..end]);
        numbers(item, after);
    }
    numbers(item, &text);
}

/// What `item` lacks for a citation.
#[must_use]
pub fn missing(item: &Item) -> Vec<Detail> {
    let blank = |v: Option<&String>| v.is_none_or(|v| v.trim().is_empty());
    let mut out = vec![];
    if item.authors.iter().all(|a| a.trim().is_empty()) {
        out.push(Detail::Authors);
    }
    if blank(item.year.as_ref()) {
        out.push(Detail::Year);
    }
    if item.kind == Kind::Article && blank(item.container.as_ref()) {
        out.push(Detail::Container);
    }
    out
}

/// The same item with what the library knows: it says more than the PDF's subject line.
#[must_use]
pub fn known(mut item: Item, year: Option<u32>, venue: Option<&str>) -> Item {
    if let Some(y) = year {
        item.year = Some(y.to_string());
    }
    if let Some(v) = venue.map(str::trim).filter(|v| !v.is_empty()) {
        item.container = Some(v.to_string());
    }
    item
}

/// An item for a paper of the library, from its record and its PDF's subject line.
#[must_use]
pub fn of_paper(title: &str, authors: &[String], doi: Option<&str>, subject: Option<&str>) -> Item {
    let mut item = Item {
        title: title.to_string(),
        authors: authors.to_vec(),
        doi: doi.map(str::to_string),
        ..Item::default()
    };
    if let Some(s) = subject.map(squash) {
        let end = s
            .find(|c: char| c.is_ascii_digit() || c == ',' || c == '(')
            .unwrap_or(s.len());
        // A subject without a year or a volume is something else ("Corrected proof").
        if !YEAR.is_match(&s) && volume_at(&s).is_none() {
            return item;
        }
        item.container = clean_container(&s[..end]);
        if let Some(c) = YEAR.captures(&s) {
            item.year = Some(c[1].to_string());
        }
        // A year printed in brackets is not an issue: "12 (2020) 34-56".
        let without_year = YEAR.replace_all(&s, "");
        numbers(&mut item, &without_year);
        if let Some(c) =
            re(r"\b(\d{1,4})\s*\(\s*(?:1[89]|20)\d{2}\s*\)\s*,?\s*(e?\d+(?:\s*[-–]\s*\d+)?)")
                .captures(&s)
        {
            item.volume = Some(c[1].to_string());
            item.pages = Some(c[2].to_string());
            item.issue = None;
        }
    }
    item
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn details_are_read_from_the_printed_entry() {
        let mut item = Item {
            title: "Deep residual learning for image recognition".into(),
            text: Some("He K, Zhang X, Ren S, Sun J. Deep residual learning for image recognition. IEEE Trans Pattern Anal. 2016;38(4):770-8. doi:10.1109/x.2016.1.".into()),
            ..Item::default()
        };
        complete(&mut item);
        assert_eq!(item.container.as_deref(), Some("IEEE Trans Pattern Anal"));
        assert_eq!(item.year.as_deref(), Some("2016"));
        assert_eq!(item.volume.as_deref(), Some("38"));
        assert_eq!(item.issue.as_deref(), Some("4"));
        assert_eq!(item.pages.as_deref(), Some("770-8"));
        assert_eq!(item.doi.as_deref(), Some("10.1109/x.2016.1"));

        let mut apa = Item {
            title: "Attention is all you need".into(),
            text: Some("Vaswani, A., et al. (2017). Attention is all you need. Advances in Neural Information Processing Systems, 30, 5998–6008.".into()),
            ..Item::default()
        };
        complete(&mut apa);
        assert_eq!(
            apa.container.as_deref(),
            Some("Advances in Neural Information Processing Systems")
        );
        assert_eq!(apa.year.as_deref(), Some("2017"));
        assert_eq!(apa.volume.as_deref(), Some("30"));
        assert_eq!(apa.pages.as_deref(), Some("5998–6008"));

        // What was given stays.
        let mut given = Item {
            title: "Attention is all you need".into(),
            container: Some("NeurIPS".into()),
            text: apa.text.clone(),
            ..Item::default()
        };
        complete(&mut given);
        assert_eq!(given.container.as_deref(), Some("NeurIPS"));
    }

    #[test]
    fn a_subject_line_gives_journal_year_volume_and_pages() {
        let p = of_paper(
            "T",
            &[],
            None,
            Some("Journal of Power Sources, 512 (2021) 230494. doi:10.1016/j.jpowsour.2021.230494"),
        );
        assert_eq!(p.container.as_deref(), Some("Journal of Power Sources"));
        assert_eq!(p.year.as_deref(), Some("2021"));
        assert_eq!(p.volume.as_deref(), Some("512"));
        assert_eq!(p.pages.as_deref(), Some("230494"));
        assert_eq!(p.issue, None);
        let none = of_paper("T", &[], None, Some("Corrected proof"));
        assert_eq!(none.container, None);
        assert_eq!(none.year, None);
    }
}
