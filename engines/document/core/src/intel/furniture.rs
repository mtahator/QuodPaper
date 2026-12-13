//! Page furniture (plan-2026-12-12-m6-m8.md, A1): running headers and footers, page numbers,
//! journal names, "Downloaded from …" strips, licence lines and DOIs printed on every page, and
//! text turned on its side in the margin. Found once per paper and left out of references,
//! citations, mentions, headings, figure objects and passages.

use std::collections::HashMap;

use ep_document_contract::PageSize;

use super::Line;

/// A line's text with digits as `#`, lower case, spaces collapsed: "Page 3 of 12" → "page # of #".
fn shape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_digit = false;
    let mut last_space = false;
    for c in text.trim().chars() {
        if c.is_ascii_digit() || ('\u{6f0}'..='\u{6f9}').contains(&c) {
            if !last_digit {
                out.push('#');
            }
            last_digit = true;
            last_space = false;
        } else if c.is_whitespace() {
            if !last_space {
                out.push(' ');
            }
            last_space = true;
            last_digit = false;
        } else {
            out.extend(c.to_lowercase());
            last_digit = false;
            last_space = false;
        }
    }
    out
}

/// Where a line sits on its page, as fractions: (top band, bottom band, outer margin).
fn bands(l: &Line, size: PageSize) -> (bool, bool, bool) {
    let (w, h) = (size.width.max(1.0), size.height.max(1.0));
    let top = l.rect.y1 <= h * 0.10;
    let bottom = l.rect.y0 >= h * 0.90;
    let outer = l.rect.x1 <= w * 0.08 || l.rect.x0 >= w * 0.92;
    (top, bottom, outer)
}

/// Text set on its side: much taller than wide, with several characters.
fn sideways(l: &Line) -> bool {
    let (w, h) = (l.rect.x1 - l.rect.x0, l.rect.y1 - l.rect.y0);
    l.text.chars().count() >= 4 && h > 2.5 * w.max(0.1)
}

/// Which lines of each page are furniture: `out[page][line]`.
#[must_use]
pub fn furniture(pages: &[Vec<Line>], sizes: &[PageSize]) -> Vec<Vec<bool>> {
    let n = pages.len();
    // How many pages carry each margin line's shape (once per page).
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (lines, size) in pages.iter().zip(sizes) {
        let mut here: Vec<String> = lines
            .iter()
            .filter(|l| {
                let (t, b, o) = bands(l, *size);
                t || b || o
            })
            .map(|l| shape(&l.text))
            .collect();
        here.sort();
        here.dedup();
        for s in here {
            *seen.entry(s).or_default() += 1;
        }
    }
    let repeated = |s: &str| {
        #[allow(clippy::cast_precision_loss)]
        let enough = (n * 2).div_ceil(5).max(3);
        n >= 3 && seen.get(s).is_some_and(|&c| c >= enough)
    };
    pages
        .iter()
        .zip(sizes)
        .map(|(lines, size)| {
            lines
                .iter()
                .map(|l| {
                    let (top, bottom, outer) = bands(l, *size);
                    let s = shape(&l.text);
                    let number_only = s.chars().all(|c| "#.-–— ivxlc|".contains(c));
                    (sideways(l)
                        && (outer
                            || l.rect.x1 <= size.width * 0.12
                            || l.rect.x0 >= size.width * 0.88))
                        || ((top || bottom || outer) && (repeated(&s) || number_only))
                        || ((top || bottom) && is_print_note(&l.text))
                })
                .collect()
        })
        .collect()
}

/// Lines publishers print in a margin of every page whatever they say.
fn is_print_note(text: &str) -> bool {
    let t = text.to_lowercase();
    t.contains("downloaded from")
        || t.contains("terms and conditions")
        || t.contains("see the terms")
        || t.starts_with("this article is protected by copyright")
        || t.starts_with("©") && t.len() < 120
}

/// The lines of each page without furniture.
#[must_use]
pub fn without(pages: &[Vec<Line>], marks: &[Vec<bool>]) -> Vec<Vec<Line>> {
    pages
        .iter()
        .zip(marks)
        .map(|(lines, m)| {
            lines
                .iter()
                .zip(m)
                .filter(|(_, f)| !**f)
                .map(|(l, _)| l.clone())
                .collect()
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::{lines, testing::page};
    use super::*;
    use ep_types::PageRect;

    fn size() -> PageSize {
        PageSize {
            width: 600.0,
            height: 800.0,
        }
    }

    #[test]
    fn headers_page_numbers_and_side_strips_are_furniture() {
        let mut pages = Vec::new();
        for p in 1..=5u32 {
            let mut pt = page(
                p,
                &[
                    (
                        "Journal of Cleaner Production 421 (2023) 138487",
                        72.0,
                        30.0,
                        8.0,
                    ),
                    (
                        "The body text of this page, long enough to be a paragraph line.",
                        72.0,
                        300.0,
                        10.0,
                    ),
                    (&format!("{p}"), 300.0, 770.0, 8.0),
                ],
            );
            // A strip turned on its side in the right margin.
            pt.lines.push(ep_document_contract::TextSpan {
                start: 0,
                end: 10,
                rect: PageRect {
                    page: p,
                    x0: 575.0,
                    y0: 100.0,
                    x1: 583.0,
                    y1: 700.0,
                },
            });
            pages.push(lines(&pt));
        }
        let sizes = vec![size(); 5];
        let marks = furniture(&pages, &sizes);
        for m in &marks {
            assert_eq!(m, &vec![true, false, true, true], "{marks:?}");
        }
        let kept = without(&pages, &marks);
        assert!(
            kept.iter()
                .all(|l| l.len() == 1 && l[0].text.starts_with("The body"))
        );
    }

    #[test]
    fn a_short_paper_and_body_lines_keep_their_text() {
        let pt = page(
            1,
            &[
                ("A Title in the Top Band", 72.0, 40.0, 14.0),
                (
                    "Downloaded from https://onlinelibrary.wiley.com by the reader.",
                    72.0,
                    780.0,
                    7.0,
                ),
            ],
        );
        let pages = vec![lines(&pt)];
        let marks = furniture(&pages, &[size()]);
        assert_eq!(
            marks[0],
            vec![false, true],
            "a title alone is kept; a print note is not"
        );
    }
}
