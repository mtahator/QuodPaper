//! A caption and its figure on two pages, and Extended Data figures.
//!
//! Journals print a full-page figure on one page and its caption at the foot of the page before
//! (or at the top of the one after): *Nature Energy* 2026, Fig. 1 on page 3, its caption on page
//! 2. What one page shows is then a caption over an empty strip, so this step looks at the pages
//! beside it. It works on objects already found (and cached) page by page.

use std::sync::LazyLock;

use ep_document_contract::{DocObject, ObjectKind, PageSize};
use ep_types::PageRect;
use regex::Regex;

use super::layout::{caption_label, new_object, panels_in};
use super::{Line, overlap};

/// One page as this step reads it: its lines without furniture and the objects found on it.
pub struct Page<'a> {
    /// Page size.
    pub size: PageSize,
    /// Text lines without running heads and feet.
    pub lines: &'a [Line],
    /// The objects of the page, changed in place.
    pub objects: Vec<DocObject>,
}

/// How many pages before and after one page decide what is joined on it.
pub const REACH: u32 = 2;

/// "Extended Data Fig. 1 | …": in the PDF, unlike supplementary material.
static EXTENDED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^Extended Data (Fig\.|Figure|Table)\s*([0-9]{1,2})\s*[|:.]")
        .unwrap_or_else(|_| unreachable!())
});

fn drawn(o: &DocObject) -> bool {
    matches!(o.kind, ObjectKind::Figure | ObjectKind::Table)
}

/// Extended Data figures and tables get the label of the caption beside them.
fn label_extended(p: &mut Page) {
    for l in p.lines {
        let Some(c) = EXTENDED.captures(l.text.trim()) else {
            continue;
        };
        let table = &c[1] == "Table";
        let gap = |o: &DocObject| (l.rect.y0 - o.rect.y1).max(o.rect.y0 - l.rect.y1).max(0.0);
        let best = p
            .objects
            .iter_mut()
            .filter(|o| {
                drawn(o)
                    && o.label.is_none()
                    && gap(o) < 80.0
                    && overlap(o.rect.x0, o.rect.x1, l.rect.x0, l.rect.x1) > 0.3 * l.rect.width()
            })
            .max_by(|a, b| {
                let area = |o: &DocObject| o.rect.width() * o.rect.height();
                area(a).total_cmp(&area(b))
            });
        if let Some(o) = best {
            // These tables are printed as pictures.
            if table {
                o.kind = ObjectKind::Table;
            }
            o.label = Some(format!("Extended Data {} {}", &c[1], &c[2]));
            o.number = Some(format!("ED{}", &c[2]));
            o.text = Some(l.text.trim().to_string());
            o.caption_rect = Some(l.rect);
        }
    }
}

/// A figure caption whose figure is not on its page: (its object, the empty strip taken for it).
fn alone(p: &Page) -> Vec<(usize, Option<usize>)> {
    let mut out = Vec::new();
    for (i, cap) in p.objects.iter().enumerate() {
        if cap.kind != ObjectKind::Caption
            || !cap
                .label
                .as_deref()
                .is_some_and(|l| l.starts_with("Figure"))
        {
            continue;
        }
        let figure = p
            .objects
            .iter()
            .position(|o| o.kind == ObjectKind::Figure && o.label == cap.label);
        if let Some(f) = figure {
            // A strip lower than a few caption lines with nothing written in it is no figure.
            let r = p.objects[f].rect;
            let empty = !p.lines.iter().any(|l| {
                let y = f32::midpoint(l.rect.y0, l.rect.y1);
                y > r.y0 && y < r.y1 && overlap(l.rect.x0, l.rect.x1, r.x0, r.x1) > 0.0
            });
            if p.objects[f].score > 0.5 || r.height() > 48.0 || !empty {
                continue;
            }
        }
        // A caption stands apart from the text over it; "Fig. 2. Residents pay …" in the middle
        // of a paragraph is a sentence.
        let near = p.lines.iter().any(|l| {
            let gap = cap.rect.y0 - l.rect.y1;
            l.rect.y0 < cap.rect.y0 - 1.0
                && gap < 0.8 * l.rect.height()
                && overlap(l.rect.x0, l.rect.x1, cap.rect.x0, cap.rect.x1) > 0.0
        });
        if !near {
            out.push((i, figure));
        }
    }
    out
}

/// The pieces of the figure that fills a page without a caption: its unlabelled pictures, or,
/// where no picture was looked for, the page itself when only a figure's words are on it.
fn uncaptioned(p: &Page) -> Option<Vec<PageRect>> {
    let captioned = p.objects.iter().any(|o| {
        o.kind == ObjectKind::Caption && o.label.is_some() || drawn(o) && o.label.is_some()
    }) || p.lines.iter().any(|l| caption_label(&l.text).is_some());
    if captioned {
        return None;
    }
    let (w, h) = (p.size.width.max(1.0), p.size.height.max(1.0));
    let pictures: Vec<PageRect> = p
        .objects
        .iter()
        .filter(|o| o.kind == ObjectKind::Figure)
        .map(|o| o.rect)
        .collect();
    let pieces = if pictures.is_empty() {
        let prose = p.lines.iter().any(|l| l.text.chars().count() > 50);
        if prose || p.lines.len() < 8 {
            return None;
        }
        let words = union(p.lines.iter().map(|l| l.rect))?;
        // Lines and curves reach a little further than the words.
        vec![PageRect {
            x0: (words.x0 - 12.0).max(0.0),
            y0: (words.y0 - 6.0).max(0.0),
            x1: (words.x1 + 12.0).min(w),
            y1: (words.y1 + 6.0).min(h),
            ..words
        }]
    } else {
        pictures
    };
    let all = union(pieces.iter().copied())?;
    (all.width() * all.height() > 0.12 * w * h).then_some(pieces)
}

fn union(mut rects: impl Iterator<Item = PageRect>) -> Option<PageRect> {
    let first = rects.next()?;
    Some(rects.fold(first, |a, b| a.union(&b)))
}

/// Joins every caption standing alone with the figure on the page after it, else on the page
/// before it. `pages` follow one another. Asked with [`REACH`] pages on both sides, a page comes
/// out as it does with the whole paper.
pub fn join(pages: &mut [Page]) {
    for p in pages.iter_mut() {
        label_extended(p);
    }
    let lonely: Vec<_> = pages.iter().map(alone).collect();
    let figures: Vec<_> = pages.iter().map(uncaptioned).collect();
    let mut strips: Vec<(usize, usize)> = Vec::new();
    for (f, pieces) in figures.iter().enumerate() {
        let Some(pieces) = pieces else { continue };
        let before = f.checked_sub(1).and_then(|c| Some((c, *lonely[c].last()?)));
        // The page after, unless its caption belongs to a figure that follows it.
        let after = || {
            let c = f + 1;
            let taken = figures.get(c + 1).is_some_and(Option::is_some);
            let first = *lonely.get(c)?.first()?;
            (!taken).then_some((c, first))
        };
        let Some((c, (cap, strip))) = before.or_else(after) else {
            continue;
        };
        let caption = pages[c].objects[cap].clone();
        let Some(rect) = union(pieces.iter().copied()) else {
            continue;
        };
        let page = &mut pages[f];
        let at = page
            .objects
            .iter()
            .position(|o| o.kind == ObjectKind::Figure);
        let mut whole = new_object(ObjectKind::Figure, rect, 0.6);
        whole.label = caption.label;
        whole.number = caption.number;
        whole.text = caption.text;
        whole.panels = panels_in(page.lines, &rect);
        if pieces.len() > 1 {
            whole.parts.clone_from(pieces);
        }
        if let Some(i) = at {
            whole.id.clone_from(&page.objects[i].id);
            whole.order = page.objects[i].order;
            page.objects.retain(|o| o.kind != ObjectKind::Figure);
        } else {
            whole.id = format!("p{}-figure-1", rect.page);
        }
        let i = at.unwrap_or(0).min(page.objects.len());
        page.objects.insert(i, whole);
        if let Some(s) = strip {
            strips.push((c, s));
        }
    }
    strips.sort_unstable_by(|a, b| b.cmp(a));
    for (page, i) in strips {
        pages[page].objects.remove(i);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{lines, testing::page};
    use super::*;
    use crate::intel::layout::objects;

    const SIZE: PageSize = PageSize {
        width: 595.0,
        height: 790.0,
    };
    type Row = (&'static str, f32, f32, f32);

    const BODY: &str = "This is a running line of body text that fills the column of the page.";

    /// The pages of a paper, found from the text alone and joined.
    fn paper(rows: &[&[Row]]) -> Vec<Vec<DocObject>> {
        let read: Vec<_> = (1u32..)
            .zip(rows)
            .map(|(n, r)| {
                let p = page(n, r);
                let ls = lines(&p);
                let o = objects(n, SIZE, Vec::new(), &p, &ls, &[]);
                (ls, o)
            })
            .collect();
        let mut pages: Vec<Page> = read
            .iter()
            .map(|(ls, o)| Page {
                size: SIZE,
                lines: ls,
                objects: o.clone(),
            })
            .collect();
        join(&mut pages);
        pages.into_iter().map(|p| p.objects).collect()
    }

    fn figures(objects: &[DocObject]) -> Vec<&str> {
        objects
            .iter()
            .filter(|o| o.kind == ObjectKind::Figure)
            .map(|o| o.label.as_deref().unwrap_or("-"))
            .collect()
    }

    const DRAWING: &[Row] = &[
        ("a", 45.0, 60.0, 8.0),
        ("b", 300.0, 60.0, 8.0),
        ("CAISO", 80.0, 80.0, 8.0),
        ("ERCOT", 400.0, 120.0, 8.0),
        ("Price (US$)", 60.0, 300.0, 8.0),
        ("2020", 120.0, 500.0, 8.0),
        ("2025", 420.0, 500.0, 8.0),
        ("Load growth", 250.0, 690.0, 8.0),
    ];

    #[test]
    fn a_caption_finds_its_figure_on_the_next_page() {
        let text: &[Row] = &[
            (BODY, 40.0, 100.0, 10.0),
            (BODY, 40.0, 112.0, 10.0),
            ("Fig. 1 | Projected impact on prices.", 40.0, 150.0, 8.0),
        ];
        let o = paper(&[text, DRAWING, &[(BODY, 40.0, 100.0, 10.0)]]);
        assert_eq!(figures(&o[0]), [""; 0], "the empty strip is gone");
        assert_eq!(figures(&o[1]), ["Figure 1"]);
        let f = &o[1][0];
        assert!(f.rect.height() > 600.0 && f.rect.page == 2, "{f:#?}");
        assert_eq!(f.number.as_deref(), Some("1"));
        assert_eq!(f.panels.len(), 2);
        assert_eq!(figures(&o[2]), [""; 0]);
    }

    #[test]
    fn a_caption_finds_its_figure_on_the_page_before() {
        let text: &[Row] = &[
            ("Fig. 2 | What was seen before.", 40.0, 50.0, 8.0),
            (BODY, 40.0, 100.0, 10.0),
        ];
        let o = paper(&[&[(BODY, 40.0, 100.0, 10.0)], DRAWING, text]);
        assert_eq!(figures(&o[1]), ["Figure 2"]);
    }

    #[test]
    fn a_figure_over_its_caption_and_a_sentence_take_no_other_page() {
        // Figure 3 has its own drawing; "Fig. 2. Residents …" is a sentence in a paragraph.
        let text: &[Row] = &[
            ("a drawing", 40.0, 60.0, 8.0),
            ("Fig. 3 | A figure with its drawing.", 40.0, 300.0, 8.0),
            (BODY, 40.0, 400.0, 10.0),
            (
                "Fig. 2. Residents pay twice, as the text says.",
                40.0,
                412.0,
                10.0,
            ),
        ];
        let o = paper(&[text, DRAWING]);
        assert_eq!(figures(&o[0]), ["Figure 3"]);
        assert_eq!(figures(&o[1]), [""; 0]);
    }

    #[test]
    fn an_extended_data_figure_has_its_label() {
        let p = page(
            1,
            &[(
                "Extended Data Fig. 1 | Ratios across all zones",
                40.0,
                460.0,
                8.0,
            )],
        );
        let ls = lines(&p);
        let r = PageRect {
            page: 1,
            x0: 38.0,
            y0: 48.0,
            x1: 560.0,
            y1: 450.0,
        };
        let mut pages = [Page {
            size: SIZE,
            lines: &ls,
            objects: vec![new_object(ObjectKind::Figure, r, 0.9)],
        }];
        join(&mut pages);
        let o = &pages[0].objects[0];
        assert_eq!(o.label.as_deref(), Some("Extended Data Fig. 1"));
        assert_eq!(o.number.as_deref(), Some("ED1"));
    }
}
