//! Objects of a page (P1.M4.OBJ.1–2) from layout detections and the page text: duplicates
//! removed, captions paired with their figure or table ("Figure 3" → label, number, caption
//! text), equation numbers read from the text beside each formula, headings numbered, and
//! everything put in reading order by recursive XY-cut (columns before rows).
//!
//! Without detections (no layout model), the text alone still gives captions, headings and
//! numbered equations.

use std::sync::LazyLock;

use ep_document_contract::{DocObject, ObjectKind, PageSize, PageText, Panel};
use ep_types::PageRect;
use regex::Regex;

use super::headings::Heading;
use super::{Line, displayed, iou, overlap, text_in};

/// Labels of the Docling layout models (Heron, Egret), in output order.
pub const DOCLING_LABELS: [&str; 17] = [
    "Caption",
    "Footnote",
    "Formula",
    "List-item",
    "Page-footer",
    "Page-header",
    "Picture",
    "Section-header",
    "Table",
    "Text",
    "Title",
    "Document Index",
    "Code",
    "Checkbox-Selected",
    "Checkbox-Unselected",
    "Form",
    "Key-Value Region",
];

/// One detection of the layout model, already in page space.
#[derive(Clone, Debug, PartialEq)]
pub struct Detection {
    /// Index into `DOCLING_LABELS`.
    pub class: usize,
    /// Confidence 0–1.
    pub score: f32,
    /// Box.
    pub rect: PageRect,
}

/// Detections below this confidence are dropped.
pub const MIN_SCORE: f32 = 0.45;

fn kind_of(class: usize) -> Option<ObjectKind> {
    Some(match DOCLING_LABELS.get(class)? {
        &"Caption" => ObjectKind::Caption,
        &"Footnote" => ObjectKind::Footnote,
        &"Formula" => ObjectKind::Equation,
        &"List-item" => ObjectKind::ListItem,
        &"Page-footer" | &"Page-header" => ObjectKind::PageFurniture,
        &"Picture" => ObjectKind::Figure,
        &"Section-header" => ObjectKind::Heading,
        &"Table" => ObjectKind::Table,
        &"Text" | &"Document Index" => ObjectKind::Text,
        &"Title" => ObjectKind::Title,
        &"Code" => ObjectKind::Code,
        _ => return None,
    })
}

/// A caption's label with its full printed number: "Figure 2.3", "Table A.1", "Figure S2",
/// "Fig. 4-2", "Table IV" (review R7), then the rest of the line.
static CAPTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(Fig\.?|Figure|FIGURE|Table|TABLE|Tab\.|شکل|جدول)\s*((?:[A-Z]|S)?[0-9\u{6f0}-\u{6f9}]+(?:[.\-][0-9\u{6f0}-\u{6f9}]+)*|[A-Z]\.[0-9]+|[IVX]+)\b(.*)$",
    )
    .unwrap_or_else(|_| unreachable!())
});
/// A numbered section heading starting a line: "2.6 Forest biomass", "3 | Results".
static NUMBERED_HEAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\d+(?:\.\d+)*\.?\s+(?:\|\s+)?\p{Lu}").unwrap_or_else(|_| unreachable!())
});
/// A numbered statement starting a line: "Theorem 1.", "Lemma 2 (Bound).", "Box 1 |".
static STATEMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(Theorem|Lemma|Definition|Proposition|Corollary|Box|Algorithm)\s+([A-Z]?\d{1,3}(?:\.\d{1,2})?)\s*(?:[.:|]|\(|$)",
    )
    .unwrap_or_else(|_| unreachable!())
});

/// A caption label in text: (is a table, "Table 2", "2").
pub(super) fn caption_label(text: &str) -> Option<(bool, String, String)> {
    let c = CAPTION.captures(text.trim())?;
    // A caption is a label followed by caption text ("Table 1.1 Comparison of …", "Figure 2:
    // …"), not a sentence that starts with a label ("Table 1.1 provides …", "… see" / "Table
    // 1.4."), and not a continuation ("Table 1.7 (Continued)").
    let rest = c[3].trim_start();
    let after_mark = rest
        .strip_prefix([':', '.', '|', '—', '–', '-'])
        .map(str::trim_start);
    let caption = match after_mark {
        Some(t) => t.chars().next().is_some_and(char::is_alphanumeric),
        None => rest.chars().next().is_some_and(|ch| {
            ch.is_uppercase() || ch == '(' && !rest.to_lowercase().starts_with("(cont")
        }),
    };
    if !caption || rest.to_lowercase().starts_with("(cont") {
        return None;
    }
    let word = &c[1];
    let table = word.starts_with('T') || word.starts_with('t') || word == "جدول";
    let num = super::ascii_digits(&c[2]);
    let printed = if table {
        format!("Table {num}")
    } else {
        format!("Figure {num}")
    };
    Some((table, printed, num))
}

/// Remove lower-scored duplicates of the same kind (`IoU` > 0.6).
fn dedupe(mut dets: Vec<Detection>) -> Vec<Detection> {
    dets.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut out: Vec<Detection> = Vec::new();
    for d in dets {
        if d.score < MIN_SCORE {
            continue;
        }
        if out
            .iter()
            .any(|o| o.class == d.class && iou(&o.rect, &d.rect) > 0.6)
        {
            continue;
        }
        out.push(d);
    }
    out
}

/// Recursive XY-cut: split at the widest vertical gap (columns), else at the widest horizontal
/// gap (rows); returns indexes in reading order.
fn xy_cut(rects: &[PageRect], idx: Vec<usize>, depth: u32) -> Vec<usize> {
    if idx.len() <= 1 || depth > 32 {
        let mut v = idx;
        v.sort_by(|&a, &b| {
            rects[a]
                .y0
                .total_cmp(&rects[b].y0)
                .then(rects[a].x0.total_cmp(&rects[b].x0))
        });
        return v;
    }
    // Find gaps along one axis: intervals covered by no rect.
    let cut = |vertical: bool| -> Option<f32> {
        let mut spans: Vec<(f32, f32)> = idx
            .iter()
            .map(|&i| {
                if vertical {
                    (rects[i].x0, rects[i].x1)
                } else {
                    (rects[i].y0, rects[i].y1)
                }
            })
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut end = spans[0].1;
        let mut best: Option<(f32, f32)> = None;
        for (a, b) in spans.into_iter().skip(1) {
            if a > end + 2.0 {
                let width = a - end;
                if best.is_none_or(|(w, _)| width > w) {
                    best = Some((width, f32::midpoint(end, a)));
                }
            }
            end = end.max(b);
        }
        best.map(|(_, at)| at)
    };
    // Columns first: a two-column page reads down one column, then the next. Only where no
    // column gap runs through the region (a full-width title or figure) does a row cut come first.
    let (first, second): (Vec<usize>, Vec<usize>) = if let Some(x) = cut(true) {
        idx.iter()
            .partition(|&&i| f32::midpoint(rects[i].x0, rects[i].x1) < x)
    } else if let Some(y) = cut(false) {
        idx.iter()
            .partition(|&&i| f32::midpoint(rects[i].y0, rects[i].y1) < y)
    } else {
        let mut v = idx;
        v.sort_by(|&a, &b| {
            rects[a]
                .y0
                .total_cmp(&rects[b].y0)
                .then(rects[a].x0.total_cmp(&rects[b].x0))
        });
        return v;
    };
    if first.is_empty() || second.is_empty() {
        let mut v: Vec<usize> = first.into_iter().chain(second).collect();
        v.sort_by(|&a, &b| rects[a].y0.total_cmp(&rects[b].y0));
        return v;
    }
    let mut out = xy_cut(rects, first, depth + 1);
    out.extend(xy_cut(rects, second, depth + 1));
    out
}

/// The lines of a page as the search for tables needs them.
struct Standing<'a> {
    lines: &'a [Line],
    /// The words of every line.
    words: Vec<Vec<PageRect>>,
}

impl<'a> Standing<'a> {
    fn new(pt: &PageText, lines: &'a [Line]) -> Self {
        let words = lines
            .iter()
            .map(|l| {
                pt.words
                    .iter()
                    .filter(|w| w.start >= l.start && w.start < l.end)
                    .map(|w| w.rect)
                    .collect()
            })
            .collect();
        Self { lines, words }
    }

    /// Left and right edge of the column of text a caption stands in.
    fn column(&self, cap: &PageRect) -> (f32, f32) {
        self.lines
            .iter()
            .filter(|l| {
                l.text.chars().count() > 50 && overlap(l.rect.x0, l.rect.x1, cap.x0, cap.x1) > 0.0
            })
            .fold((cap.x0, cap.x1), |(a, b), l| {
                (a.min(l.rect.x0), b.max(l.rect.x1))
            })
    }

    /// The words at the height of line `i` in the column: how many, and the gaps wider than
    /// `wide` line heights between them.
    fn gaps(&self, i: usize, (left, right): (f32, f32), wide: f32) -> (usize, Vec<(f32, f32)>) {
        let r = &self.lines[i].rect;
        let mut band: Vec<(f32, f32)> = Vec::new();
        for (l, words) in self.lines.iter().zip(&self.words) {
            let same = overlap(l.rect.y0, l.rect.y1, r.y0, r.y1) > 0.5 * l.height().min(r.height())
                && overlap(l.rect.x0, l.rect.x1, left, right) > 0.0;
            if same {
                band.extend(words.iter().map(|w| (w.x0, w.x1)));
            }
        }
        band.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut gaps = Vec::new();
        let mut end = f32::MAX;
        for (a, b) in &band {
            if *a - end > r.height().max(4.0) * wide {
                gaps.push((end, *a));
            }
            end = if end >= f32::MAX { *b } else { end.max(*b) };
        }
        (band.len(), gaps)
    }

    /// Whether line `i` is (a part of) a row of a table: at its height, a gap between two words
    /// of the column that no running text has. A formula in a sentence cuts a line in pieces
    /// too, but the lines beside it have no gap at the same place.
    fn row(&self, i: usize, column: (f32, f32)) -> bool {
        let (words, gaps) = self.gaps(i, column, 1.2);
        if !gaps.is_empty() && words < 12 * gaps.len() {
            return true;
        }
        // A narrow table: its columns stand closer, but there are many of them.
        if self.gaps(i, column, 0.7).1.len() >= 3 {
            return true;
        }
        let r = &self.lines[i].rect;
        let near = |o: &PageRect| {
            let apart = (f32::midpoint(o.y0, o.y1) - f32::midpoint(r.y0, r.y1)).abs();
            apart > 0.6 * r.height() && apart < 2.0 * r.height()
        };
        !gaps.is_empty()
            && (0..self.lines.len())
                .filter(|&o| near(&self.lines[o].rect))
                .any(|o| {
                    self.gaps(o, column, 1.2)
                        .1
                        .iter()
                        .any(|g| gaps.iter().any(|h| overlap(g.0, g.1, h.0, h.1) > 0.0))
                })
    }

    /// A long line of text over most of the column.
    fn running(&self, i: usize, (left, right): (f32, f32)) -> bool {
        let l = &self.lines[i];
        l.text.chars().count() > 50
            && l.rect.width() > 0.8 * (right - left)
            && !self.row(i, (left, right))
    }

    /// Whether line `i` is the label of a table alone ("TABLE I"), its title in the next line.
    fn label_alone(&self, i: usize) -> bool {
        let l = &self.lines[i];
        let Some(c) = CAPTION.captures(l.text.trim()) else {
            return false;
        };
        let near = |gap: f32| gap > -0.5 * l.height() && gap < 0.8 * l.height();
        let across = |o: &Line| overlap(o.rect.x0, o.rect.x1, l.rect.x0, l.rect.x1) > 0.0 && o != l;
        c[1].to_lowercase().starts_with("tab")
            && c[3].trim_matches([' ', '.', ':']).is_empty()
            // The end of a sentence ("… see" / "Table 1.") has its line close above.
            && !self
                .lines
                .iter()
                .any(|o| across(o) && near(l.rect.y0 - o.rect.y1))
            && self
                .lines
                .iter()
                .any(|o| across(o) && near(o.rect.y0 - l.rect.y1))
    }

    /// Whether line `i` begins a caption, and then whether it is that of a table.
    fn labels(&self, i: usize) -> Option<bool> {
        caption_label(&self.lines[i].text)
            .filter(|_| !self.goes_on(i))
            .map(|(table, _, _)| table)
            .or(self.label_alone(i).then_some(true))
    }

    /// Whether line `i` goes on with the sentence above it ("… is listed in" / "Table 4. The
    /// cuts are:"): its label names a table elsewhere.
    fn goes_on(&self, i: usize) -> bool {
        let l = &self.lines[i];
        self.lines.iter().any(|o| {
            let gap = l.rect.y0 - o.rect.y1;
            gap > -0.5 * l.height()
                && gap < 0.45 * l.height()
                && (o.rect.x0 - l.rect.x0).abs() < 2.5 * l.height()
                && (o.height() / l.height() - 1.0).abs() < 0.2
                && o.text.split_whitespace().count() >= 5
                && caption_label(&o.text).is_none()
                && o.text
                    .trim_end()
                    .ends_with(|c: char| c.is_lowercase() || c == ',' || c == '(')
        })
    }

    /// Whether line `i` reads as a sentence although it has a gap: raised and lowered signs of a
    /// formula ("(1 + α)⁻¹") leave one between its words.
    fn sentence(&self, i: usize, column: (f32, f32)) -> bool {
        let (words, gaps) = self.gaps(i, column, 1.2);
        words >= 8 && words >= 5 * gaps.len()
    }

    /// The whole caption of a table that begins with line `at`: the lines that go on with it.
    fn whole_caption(&self, at: usize) -> PageRect {
        let mut rect = self.lines[at].rect;
        // The last line taken: its box and its words (a formula cuts a line in pieces).
        let (mut now, mut said) = (rect, self.lines[at].text.as_str());
        let mut first = true;
        let h = rect.height().max(6.0);
        for _ in 0..16 {
            let column = self.column(&rect);
            let under: Vec<usize> = (0..self.lines.len())
                .filter(|&i| {
                    let r = &self.lines[i].rect;
                    r.y0 >= now.y1 - 0.5 * h
                        && r.y1 > now.y1 + 0.3 * h
                        && overlap(r.x0, r.x1, rect.x0, rect.x1) > 0.0
                })
                .collect();
            let top = under
                .iter()
                .map(|&i| self.lines[i].rect.y0)
                .fold(f32::MAX, f32::min);
            // The first piece of the next line.
            let next = under
                .into_iter()
                .filter(|&i| self.lines[i].rect.y0 < top + 0.6 * h)
                .min_by(|&a, &b| self.lines[a].rect.x0.total_cmp(&self.lines[b].rect.x0));
            let Some(i) = next else { break };
            let l = &self.lines[i];
            let middle = |r: &PageRect| f32::midpoint(r.x0, r.x1);
            let aligned = (l.rect.x0 - rect.x0).abs() < 2.0 * h
                || (middle(&l.rect) - middle(&rect)).abs() < h;
            let size = l.height() / h;
            // The line above was full, or its sentence goes on here.
            let ended = said.trim_end().ends_with(['.', '?', '!', ':']);
            // … or the next line is as long as it, and reads as a sentence.
            let alike = (l.rect.x0 - rect.x0).abs() < h
                && l.rect.width() > 0.9 * now.width()
                && !self.row(i, column)
                && self.sentence(i, column);
            let full = now.x1 > column.1 - 5.0 * h || alike;
            let goes_on = !ended
                && (l.text.trim_start().starts_with(char::is_lowercase)
                    || l.text.split_whitespace().count() >= 5);
            // Set in behind the label ("Table 1:").
            let set_in = goes_on && l.rect.x0 > rect.x0 && l.rect.x0 < rect.x0 + 8.0 * h;
            if l.rect.y0 - now.y1 > 0.8 * h
                || !(0.6..2.6).contains(&size)
                || !(aligned || set_in)
                || (self.row(i, column)
                    && !(aligned && self.sentence(i, column) && (goes_on || full)))
                || NUMBERED_HEAD.is_match(l.text.trim())
                || caption_label(&l.text).is_some()
            {
                break;
            }
            let titled = first && caption_label(said).is_none();
            if !(full || goes_on || titled) {
                break;
            }
            let mut pieces: Vec<&Line> = self
                .lines
                .iter()
                .filter(|o| {
                    let same = overlap(o.rect.y0, o.rect.y1, l.rect.y0, l.rect.y1);
                    same > 0.5 * o.height().min(l.height())
                        && overlap(o.rect.x0, o.rect.x1, column.0, column.1) > 0.0
                })
                .collect();
            pieces.sort_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
            now = pieces.iter().fold(l.rect, |all, o| all.union(&o.rect));
            said = pieces.last().map_or(l.text.as_str(), |o| o.text.as_str());
            rect = rect.union(&now);
            first = false;
        }
        rect
    }

    /// The rows of the table a caption names: below it, or above it when only text follows.
    fn table_area(&self, cap: &PageRect) -> Option<PageRect> {
        let column = self.column(cap);
        self.rows_beside(cap, column, true)
            .or_else(|| self.rows_beside(cap, column, false))
    }

    fn rows_beside(&self, cap: &PageRect, column: (f32, f32), below: bool) -> Option<PageRect> {
        let mut own: Vec<usize> = (0..self.lines.len())
            .filter(|&i| {
                let r = &self.lines[i].rect;
                let side = if below {
                    r.y0 >= cap.y1 - 1.0
                } else {
                    r.y1 <= cap.y0 + 1.0
                };
                side && overlap(r.x0, r.x1, column.0, column.1) > 0.0
            })
            .collect();
        own.sort_by(|&a, &b| {
            let (a, b) = (&self.lines[a].rect, &self.lines[b].rect);
            if below {
                a.y0.total_cmp(&b.y0)
            } else {
                b.y1.total_cmp(&a.y1)
            }
        });
        // Gaps are measured in the rows' own line height (a caption can be set smaller).
        let h = 6.0_f32.max(super::median(
            own.iter()
                .take(5)
                .map(|&i| self.lines[i].height())
                .collect(),
        ));
        let mut edge = if below { cap.y1 } else { cap.y0 };
        let (mut rows, mut text) = (0, 0);
        // The edge before the last line, when that line is no row.
        let mut before = None;
        for i in own {
            let l = &self.lines[i];
            let gap = if below {
                l.rect.y0 - edge
            } else {
                edge - l.rect.y1
            };
            let running = self.running(i, column);
            let row = self.row(i, column);
            let other = !row && (running || NUMBERED_HEAD.is_match(l.text.trim()));
            // Rows until a gap of more than two lines or running text. The first row may stand
            // further from the caption.
            let far = if rows == 0 && row { 4.5 } else { 2.5 };
            if gap > far * h || (other && gap > 0.8 * h) {
                break;
            }
            // The caption of the next table.
            if below && caption_label(&l.text).is_some() {
                break;
            }
            // Above a caption, running text is never a part of the table, and another caption
            // has its own table.
            if !below && (running || caption_label(&l.text).is_some()) {
                if running {
                    // The short last line of a paragraph above the table is the paragraph's.
                    if let Some(before) = before.filter(|_| gap < 0.8 * h) {
                        edge = before;
                    }
                    break;
                }
                return None;
            }
            before = (!row).then_some(edge);
            rows += usize::from(row);
            text += usize::from(running);
            edge = if below {
                edge.max(l.rect.y1)
            } else {
                edge.min(l.rect.y0)
            };
        }
        // Text that only follows a caption is no table.
        if (rows < 2 && (text > 0 || !below)) || text > 3 * rows.max(1) {
            return None;
        }
        let area = PageRect {
            page: cap.page,
            x0: column.0,
            y0: if below { cap.y1 + 1.0 } else { edge - 1.0 },
            x1: column.1,
            y1: if below { edge } else { cap.y0 - 1.0 },
        };
        (area.height() > 1.8 * h).then_some(area)
    }
}

/// Without the layout model: the area of the figure a caption belongs to, the space above its
/// caption up to the nearest line of running text (or the top of the text area). The width is
/// the column's. `None` when there is no such space (the caption stands alone).
#[must_use]
fn figure_area(on: &Standing, cap: &PageRect) -> Option<PageRect> {
    let (left, right) = on.column(cap);
    let text_top = on.lines.iter().map(|l| l.rect.y0).fold(f32::MAX, f32::min);
    // Up to the nearest running text above, or the top of the text area.
    let top = on
        .lines
        .iter()
        .filter(|l| {
            l.rect.y1 <= cap.y0 - 1.0
                && overlap(l.rect.x0, l.rect.x1, left, right) > 0.0
                && l.text.chars().count() > 50
                && l.rect.width() > 0.8 * (right - left)
        })
        .map(|l| l.rect.y1)
        .fold(text_top, f32::max);
    let area = PageRect {
        page: cap.page,
        x0: left,
        y0: top + 2.0,
        x1: right,
        y1: cap.y0 - 1.0,
    };
    (area.height() > 2.0 * cap.height().max(6.0)).then_some(area)
}

/// Math-font text made safe to show or search: private-use glyphs (big brackets) and control
/// characters dropped, spaces collapsed; empty when no letter or digit is left.
#[must_use]
pub fn clean_math_text(t: &str) -> String {
    let kept: String = t
        .chars()
        .map(|c| {
            if c.is_control() || ('\u{e000}'..='\u{f8ff}').contains(&c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let out = ep_text::squash(&kept);
    if out.chars().any(char::is_alphanumeric) {
        out
    } else {
        String::new()
    }
}

/// With a model: what the text shows more surely than its boxes. Two numbered equations in one
/// box are two, a numbered equation the model passed over is one, and an algorithm is none.
fn by_the_text(objs: &mut Vec<DocObject>, pt: &PageText) {
    let is_equation = |o: &DocObject| o.kind == ObjectKind::Equation;
    let others: Vec<PageRect> = objs
        .iter()
        .filter(|o| !is_equation(o))
        .map(|o| o.rect)
        .collect();
    let read = displayed::equations(pt, &others);
    let numbered: Vec<PageRect> = read
        .iter()
        .filter(|e| e.number.is_some())
        .map(|e| e.rect)
        .collect();
    let within = |r: &PageRect, of: &PageRect| {
        of.contains(ep_types::PagePoint {
            x: f32::midpoint(r.x0, r.x1),
            y: f32::midpoint(r.y0, r.y1),
        })
    };
    // Of boxes within each other one is enough: the outer one, unless it holds several.
    let boxes: Vec<PageRect> = objs
        .iter()
        .filter(|o| is_equation(o))
        .map(|o| o.rect)
        .collect();
    let inside = |a: &PageRect, b: &PageRect| {
        a.width() * a.height() < 0.9 * b.width() * b.height()
            && overlap(a.x0, a.x1, b.x0, b.x1) > 0.9 * a.width()
            && overlap(a.y0, a.y1, b.y0, b.y1) > 0.9 * a.height()
    };
    let holds = |b: &PageRect| boxes.iter().filter(|a| inside(a, b)).count();
    objs.retain(|o| {
        !is_equation(o)
            || numbered.iter().filter(|e| within(e, &o.rect)).count() < 2
                && holds(&o.rect) < 2
                && !boxes.iter().any(|b| inside(&o.rect, b) && holds(b) == 1)
                && !displayed::listing(&text_in(pt, &o.rect))
    });
    whole_boxes(objs, &read, pt);
    for e in numbered {
        let known = objs
            .iter()
            .any(|o| iou(&o.rect, &e) > 0.02 || within(&e, &o.rect));
        if !known {
            objs.push(new_object(ObjectKind::Equation, e, 0.6));
        }
    }
}

/// The model's box often ends inside the last row of a formula, or holds one row of a longer one.
/// Where the text shows one equation there, the box takes in all of it. The text itself may have it
/// in pieces (a limit far below its sign): one number says that they are one.
fn whole_boxes(objs: &mut Vec<DocObject>, read: &[displayed::Displayed], pt: &PageText) {
    let holds = |a: &PageRect, b: &PageRect| {
        a.contains(ep_types::PagePoint {
            x: f32::midpoint(b.x0, b.x1),
            y: f32::midpoint(b.y0, b.y1),
        })
    };
    let meet = |a: &PageRect, b: &PageRect| holds(a, b) || holds(b, a);
    for e in read {
        let of: Vec<usize> = (0..objs.len())
            .filter(|&k| objs[k].kind == ObjectKind::Equation && meet(&objs[k].rect, &e.rect))
            .collect();
        let pieces: Vec<&displayed::Displayed> = read
            .iter()
            .filter(|x| of.iter().any(|&k| meet(&objs[k].rect, &x.rect)))
            .collect();
        let numbers = pieces.iter().filter(|x| x.number.is_some()).count();
        // Rows of their own, each whole, stay apart.
        let rows = of.len() > 1
            && numbers == 0
            && !of
                .iter()
                .any(|&k| displayed::goes_beyond(&text_in(pt, &objs[k].rect)));
        let Some(&first) = of.first() else { continue };
        if rows || !(numbers == 1 || pieces.len() == 1) {
            continue;
        }
        objs[first].rect = pieces
            .iter()
            .map(|x| x.rect)
            .chain(of.iter().map(|&k| objs[k].rect))
            .fold(e.rect, |a, b| PageRect {
                x0: a.x0.min(b.x0),
                y0: a.y0.min(b.y0),
                x1: a.x1.max(b.x1),
                y1: a.y1.max(b.y1),
                ..a
            });
        for &k in of[1..].iter().rev() {
            objs.remove(k);
        }
    }
}

#[allow(clippy::too_many_lines)] // one pass per rule, in order: detect, text, captions, numbers, order
/// Objects of one page. `detections` from the layout model (may be empty); `lines` and `pt`
/// are the page's text; `heads` the document's headings (for heading numbers).
#[must_use]
pub fn objects(
    page: u32,
    size: PageSize,
    detections: Vec<Detection>,
    pt: &PageText,
    lines: &[Line],
    heads: &[Heading],
) -> Vec<DocObject> {
    let dets = dedupe(detections);
    let detected = !dets.is_empty();
    let standing = Standing::new(pt, lines);
    let mut objs: Vec<DocObject> = dets
        .iter()
        .filter_map(|d| {
            let kind = kind_of(d.class)?;
            Some(new_object(kind, PageRect { page, ..d.rect }, d.score))
        })
        .collect();

    // With a model: caption lines it read as text are captions too.
    if detected {
        for (at, l) in lines.iter().enumerate() {
            let Some(table) = standing.labels(at) else {
                continue;
            };
            let centre = ep_types::PagePoint {
                x: f32::midpoint(l.rect.x0, l.rect.x1),
                y: f32::midpoint(l.rect.y0, l.rect.y1),
            };
            let known = objs.iter().any(|o| {
                o.kind == ObjectKind::Caption
                    && (o.rect.contains(centre) || iou(&o.rect, &l.rect) > 0.3)
            });
            if !known {
                let rect = if table {
                    standing.whole_caption(at)
                } else {
                    l.rect
                };
                objs.push(new_object(ObjectKind::Caption, rect, 0.6));
            }
        }
    }

    // Without a model: captions, headings and numbered equations from the text alone.
    if !detected {
        for (at, l) in lines.iter().enumerate() {
            if let Some(table) = standing.labels(at) {
                let rect = if table {
                    standing.whole_caption(at)
                } else {
                    l.rect
                };
                objs.push(new_object(ObjectKind::Caption, rect, 1.0));
                // The figure or table itself, from the space around its caption.
                let area = if table {
                    standing.table_area(&rect)
                } else {
                    figure_area(&standing, &rect)
                };
                if let Some(area) = area {
                    objs.push(new_object(
                        if table {
                            ObjectKind::Table
                        } else {
                            ObjectKind::Figure
                        },
                        area,
                        0.5,
                    ));
                }
            }
        }
        let taken: Vec<PageRect> = objs.iter().map(|o| o.rect).collect();
        let found = displayed::equations(pt, &taken);
        // A short row of signs may look like a heading: in an equation it is none.
        for h in heads.iter().filter(|h| h.line.page == page) {
            let (x, y) = (
                f32::midpoint(h.line.rect.x0, h.line.rect.x1),
                f32::midpoint(h.line.rect.y0, h.line.rect.y1),
            );
            if !found
                .iter()
                .any(|e| e.rect.contains(ep_types::PagePoint { x, y }))
            {
                objs.push(new_object(ObjectKind::Heading, h.line.rect, 1.0));
            }
        }
        for e in found {
            let mut o = new_object(ObjectKind::Equation, e.rect, 1.0);
            o.label = e.number.as_ref().map(|n| format!("({n})"));
            o.number = e.number;
            objs.push(o);
        }
    }

    if detected {
        by_the_text(&mut objs, pt);
    }
    // A figure taken from another PDF may bring text along that lies outside the page, unseen.
    objs.retain(|o| {
        o.kind != ObjectKind::Equation
            || o.rect.y1 <= size.height + 2.0 && o.rect.x1 <= size.width + 2.0
    });

    // Text of every object. Equation text is math-font text: cleaned, and dropped when nothing
    // readable is left (it is never shown as the equation; the picture or LaTeX is).
    for o in &mut objs {
        let t = text_in(pt, &o.rect);
        let t = if o.kind == ObjectKind::Equation {
            clean_math_text(&t)
        } else {
            t
        };
        if !t.is_empty() {
            o.text = Some(t);
        }
    }

    // Captions → their figure or table.
    let captions: Vec<(usize, bool, String, String)> = objs
        .iter()
        .enumerate()
        .filter(|(_, o)| o.kind == ObjectKind::Caption)
        .filter_map(|(i, o)| caption_label(o.text.as_deref()?).map(|(t, l, n)| (i, t, l, n)))
        .collect();
    for (ci, is_table, label, number) in captions {
        let cap = objs[ci].rect;
        let want = if is_table {
            ObjectKind::Table
        } else {
            ObjectKind::Figure
        };
        let best = objs
            .iter()
            .enumerate()
            .filter(|(_, o)| o.kind == want && o.label.is_none())
            .filter(|(_, o)| {
                overlap(o.rect.x0, o.rect.x1, cap.x0, cap.x1)
                    > 0.3 * cap.width().min(o.rect.width())
            })
            .map(|(i, o)| {
                let (above, below) = (o.rect.y1 <= cap.y0 + 4.0, cap.y1 <= o.rect.y0 + 4.0);
                let gap = if o.rect.y1 <= cap.y0 {
                    cap.y0 - o.rect.y1
                } else if cap.y1 <= o.rect.y0 {
                    o.rect.y0 - cap.y1
                } else {
                    0.0
                };
                // Figures have their caption below, tables above: the other side costs more.
                let wrong = if is_table {
                    above && !below
                } else {
                    below && !above
                };
                (i, gap, gap + if wrong { 40.0 } else { 0.0 })
            })
            .filter(|(_, g, _)| *g < 80.0)
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(i, _, _)| i);
        objs[ci].label = Some(label.clone());
        objs[ci].number = Some(number.clone());
        if let Some(t) = best {
            let text = objs[ci].text.clone();
            let o = &mut objs[t];
            o.label = Some(label);
            o.number = Some(number);
            o.text = text;
            o.caption_rect = Some(cap);
        } else if detected
            && let Some(area) = if is_table {
                standing.table_area(&cap)
            } else {
                figure_area(&standing, &cap)
            }
        {
            // The model saw the caption but not what it names (a table without rulings).
            let mut o = new_object(want, area, 0.4);
            o.label = Some(label);
            o.number = Some(number);
            o.text.clone_from(&objs[ci].text);
            o.caption_rect = Some(cap);
            objs.push(o);
        }
    }

    if detected {
        mark_furniture(&mut objs, page, size);
        merge_panels(&mut objs, lines);
    }

    // Numbered statements and algorithms, from the text.
    for l in lines {
        if let Some(c) = STATEMENT.captures(l.text.trim()) {
            let kind = if &c[1] == "Algorithm" {
                ObjectKind::Code
            } else {
                ObjectKind::Statement
            };
            let mut o = new_object(kind, l.rect, 1.0);
            o.label = Some(format!("{} {}", &c[1], &c[2]));
            o.number = Some(c[2].to_string());
            o.text = Some(l.text.clone());
            objs.push(o);
        }
    }

    // Equation numbers. Detected boxes often leave the number out; the object covers both.
    if detected {
        let all = displayed::pieces(pt);
        let cols = displayed::columns(&all);
        for o in objs.iter_mut().filter(|o| o.kind == ObjectKind::Equation) {
            if let Some((n, at)) = displayed::number_beside(&all, &cols, &o.rect) {
                o.label = Some(format!("({n})"));
                o.number = Some(n);
                o.rect = o.rect.union(&at);
            }
        }
    }
    let read = if detected {
        displayed::equations(pt, &[])
    } else {
        Vec::new()
    };
    for o in objs.iter_mut().filter(|o| o.kind == ObjectKind::Equation) {
        o.doubtful = displayed::goes_beyond(o.text.as_deref().unwrap_or_default())
            || detected && !displayed::one_whole(&read, &o.rect);
    }

    // Headings: the number from the text.
    for o in objs.iter_mut().filter(|o| o.kind == ObjectKind::Heading) {
        let same = |h: &&Heading| {
            let centre = ep_types::PagePoint {
                x: f32::midpoint(h.line.rect.x0, h.line.rect.x1),
                y: f32::midpoint(h.line.rect.y0, h.line.rect.y1),
            };
            h.line.page == page && (iou(&h.line.rect, &o.rect) > 0.2 || o.rect.contains(centre))
        };
        if let Some(h) = heads.iter().find(same)
            && !h.number.is_empty()
        {
            o.number = Some(h.number.clone());
            o.label = Some(h.number.clone());
        }
    }

    // Reading order and ids.
    let rects: Vec<PageRect> = objs.iter().map(|o| o.rect).collect();
    let order = xy_cut(&rects, (0..objs.len()).collect(), 0);
    let mut out: Vec<DocObject> = order.into_iter().map(|i| objs[i].clone()).collect();
    let mut counts = std::collections::HashMap::new();
    for (n, o) in out.iter_mut().enumerate() {
        o.order = u32::try_from(n).unwrap_or(u32::MAX);
        let k = counts.entry(o.kind).or_insert(0u32);
        *k += 1;
        let kind = serde_kind(o.kind);
        o.id = format!("p{page}-{kind}-{k}");
    }
    out
}

/// Pictures of one figure found apart (its panels) become that figure: an unlabelled picture
/// joins the labelled figure whose caption it stands over, with no running text or other caption
/// between them. Unlabelled boxes inside a labelled figure or table go too. Panel letters ("a",
/// "(b)") inside a figure are kept.
#[allow(clippy::too_many_lines)] // each picture is weighed against every rule in one place
fn merge_panels(objs: &mut Vec<DocObject>, lines: &[Line]) {
    let captions: Vec<PageRect> = objs.iter().filter_map(|o| o.caption_rect).collect();
    let running = |l: &Line, x0: f32, x1: f32| {
        l.text.chars().count() > 45 && overlap(l.rect.x0, l.rect.x1, x0, x1) > 0.6 * l.rect.width()
    };
    let mut gone = vec![false; objs.len()];
    for f in 0..objs.len() {
        let o = &objs[f];
        if o.label.is_none() || !matches!(o.kind, ObjectKind::Figure | ObjectKind::Table) {
            continue;
        }
        let Some(cap) = o.caption_rect else { continue };
        let is_figure = o.kind == ObjectKind::Figure;
        let mut whole = o.rect;
        let mut parts = vec![o.rect];
        for u in 0..objs.len() {
            let c = &objs[u];
            if u == f
                || gone[u]
                || c.label.is_some()
                || !matches!(c.kind, ObjectKind::Figure | ObjectKind::Table)
            {
                continue;
            }
            let inside = {
                let i = PageRect {
                    x0: c.rect.x0.max(whole.x0),
                    y0: c.rect.y0.max(whole.y0),
                    x1: c.rect.x1.min(whole.x1),
                    y1: c.rect.y1.min(whole.y1),
                    ..c.rect
                };
                let a = (i.width().max(0.0) * i.height().max(0.0))
                    / (c.rect.width() * c.rect.height()).max(1.0);
                i.x1 > i.x0 && i.y1 > i.y0 && a > 0.8
            };
            if inside {
                gone[u] = true;
                if is_figure && c.kind == ObjectKind::Figure && parts.len() > 1 {
                    parts.push(c.rect);
                }
                continue;
            }
            if !is_figure || c.kind != ObjectKind::Figure {
                continue;
            }
            // Over the caption (figures have theirs below), within the figure's and caption's width.
            let over = c.rect.y1 <= cap.y0 + 4.0
                && overlap(
                    c.rect.x0,
                    c.rect.x1,
                    cap.x0.min(whole.x0) - 12.0,
                    cap.x1.max(whole.x1) + 12.0,
                ) > 0.6 * c.rect.width();
            if !over {
                continue;
            }
            let top = c.rect.y1.min(whole.y0);
            let text_between = lines.iter().any(|l| {
                l.rect.y0 >= top - 1.0
                    && l.rect.y1 <= cap.y0 + 1.0
                    && l.rect.y0 >= c.rect.y1 - 1.0
                    && !(l.rect.y0 >= whole.y0 - 1.0 && l.rect.y1 <= whole.y1 + 1.0)
                    && running(l, cap.x0.min(whole.x0), cap.x1.max(whole.x1))
            });
            let caption_between = captions.iter().any(|k| {
                *k != cap
                    && k.y0 >= c.rect.y1 - 1.0
                    && k.y1 <= cap.y0 + 1.0
                    && overlap(k.x0, k.x1, cap.x0, cap.x1) > 0.0
            });
            if text_between || caption_between {
                continue;
            }
            whole = whole.union(&c.rect);
            parts.push(c.rect);
            gone[u] = true;
        }
        let o = &mut objs[f];
        if parts.len() > 1 {
            o.rect = whole;
            o.parts = parts;
        }
        if is_figure {
            o.panels = panels_in(lines, &whole);
        }
    }
    let mut i = 0;
    objs.retain(|_| {
        i += 1;
        !gone[i - 1]
    });
}

/// The panel letters ("a", "(b)") printed on their own inside a figure.
pub(super) fn panels_in(lines: &[Line], figure: &PageRect) -> Vec<Panel> {
    lines
        .iter()
        .filter(|l| {
            l.rect.x0 >= figure.x0 - 2.0
                && l.rect.x1 <= figure.x1 + 2.0
                && l.rect.y0 >= figure.y0 - 2.0
                && l.rect.y1 <= figure.y1 + 2.0
        })
        .filter_map(|l| {
            let t = l.text.trim().trim_start_matches('(').trim_end_matches(')');
            let mut cs = t.chars();
            match (cs.next(), cs.next()) {
                (Some(c), None) if c.is_ascii_alphabetic() => Some(Panel {
                    letter: c.to_string(),
                    rect: l.rect,
                }),
                _ => None,
            }
        })
        .collect()
}

/// Pictures that are not the paper's: unlabelled pictures in the top or bottom band of a page
/// (journal logos in running heads), small ones near the top of the first page (publisher logo,
/// cover, "Check for updates") and tiny icons anywhere become page furniture.
fn mark_furniture(objs: &mut [DocObject], page: u32, size: PageSize) {
    let (w, h) = (size.width.max(1.0), size.height.max(1.0));
    for o in objs.iter_mut() {
        if o.kind != ObjectKind::Figure || o.label.is_some() {
            continue;
        }
        let r = o.rect;
        let area = r.width() * r.height();
        let band = r.y1 <= 0.08 * h || r.y0 >= 0.92 * h;
        let first_page_logo = page == 1 && r.y1 <= 0.3 * h && area <= 0.06 * w * h;
        let icon = area <= 0.004 * w * h;
        if band || first_page_logo || icon {
            o.kind = ObjectKind::PageFurniture;
        }
    }
}

/// A new object of a page, not yet labelled or placed in reading order.
#[must_use]
pub fn new_object(kind: ObjectKind, rect: PageRect, score: f32) -> DocObject {
    DocObject {
        id: String::new(),
        kind,
        rect,
        label: None,
        number: None,
        text: None,
        caption_rect: None,
        score,
        order: 0,
        parts: Vec::new(),
        panels: Vec::new(),
        doubtful: false,
    }
}

fn serde_kind(k: ObjectKind) -> &'static str {
    match k {
        ObjectKind::Figure => "figure",
        ObjectKind::Table => "table",
        ObjectKind::Equation => "equation",
        ObjectKind::Heading => "heading",
        ObjectKind::Title => "title",
        ObjectKind::Caption => "caption",
        ObjectKind::Text => "text",
        ObjectKind::ListItem => "list",
        ObjectKind::Footnote => "footnote",
        ObjectKind::PageFurniture => "furniture",
        ObjectKind::Code => "code",
        ObjectKind::Statement => "statement",
    }
}

/// Reading order of boxes (indexes), by the same XY-cut as objects: columns before rows.
#[must_use]
pub fn reading_order(rects: &[PageRect]) -> Vec<usize> {
    xy_cut(rects, (0..rects.len()).collect(), 0)
}

/// The object a point falls in: the smallest object containing it (figures, tables and
/// equations before text).
#[must_use]
pub fn at_point(objs: &[DocObject], x: f32, y: f32) -> Option<&DocObject> {
    let rank = |k: ObjectKind| match k {
        ObjectKind::Figure | ObjectKind::Table | ObjectKind::Equation => 0,
        ObjectKind::Caption | ObjectKind::Heading | ObjectKind::Title => 1,
        _ => 2,
    };
    objs.iter()
        .filter(|o| o.rect.contains(ep_types::PagePoint { x, y }))
        .min_by(|a, b| {
            rank(a.kind).cmp(&rank(b.kind)).then(
                (a.rect.width() * a.rect.height()).total_cmp(&(b.rect.width() * b.rect.height())),
            )
        })
}

/// The object a dragged rectangle best covers (`IoU` over 0.5), for snapping.
#[must_use]
pub fn best_cover<'a>(objs: &'a [DocObject], r: &PageRect) -> Option<&'a DocObject> {
    objs.iter()
        .map(|o| (o, iou(&o.rect, r)))
        .filter(|(_, v)| *v > 0.5)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(o, _)| o)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::{lines as page_lines, testing::page};
    use super::*;

    const LETTER: PageSize = PageSize {
        width: 612.0,
        height: 792.0,
    };

    #[test]
    fn panels_join_their_figure_and_logos_are_furniture() {
        // Figure 2 in three pictures over one caption, panel letters a and b; a body line above.
        let p = page(
            1,
            &[
                (
                    "This is a running line of body text that stands above the figure here.",
                    72.0,
                    120.0,
                    10.0,
                ),
                ("a", 74.0, 152.0, 8.0),
                ("b", 300.0, 152.0, 8.0),
                ("Figure 2: Two panels of results.", 72.0, 420.0, 10.0),
                ("Table 1: Policies.", 72.0, 500.0, 10.0),
                ("Policy  Year  Cost", 72.0, 520.0, 10.0),
                ("Tax     2020  12", 72.0, 534.0, 10.0),
            ],
        );
        let dets = vec![
            det("Picture", 0.9, 72.0, 150.0, 290.0, 300.0),
            det("Picture", 0.9, 296.0, 150.0, 520.0, 300.0),
            det("Picture", 0.9, 72.0, 310.0, 520.0, 410.0),
            det("Caption", 0.9, 72.0, 420.0, 300.0, 430.0),
            det("Caption", 0.9, 72.0, 500.0, 180.0, 510.0),
            // the publisher's logo and a picture in the running head
            det("Picture", 0.8, 36.0, 20.0, 96.0, 60.0),
            det("Picture", 0.8, 320.0, 10.0, 470.0, 40.0),
        ];
        let o = objects(1, LETTER, dets, &p, &page_lines(&p), &[]);
        let figs: Vec<&DocObject> = o.iter().filter(|x| x.kind == ObjectKind::Figure).collect();
        assert_eq!(figs.len(), 1, "{o:#?}");
        assert_eq!(figs[0].label.as_deref(), Some("Figure 2"));
        assert_eq!(figs[0].parts.len(), 3);
        assert_eq!((figs[0].rect.y0, figs[0].rect.y1), (150.0, 410.0));
        let letters: Vec<&str> = figs[0].panels.iter().map(|p| p.letter.as_str()).collect();
        assert_eq!(letters, ["a", "b"]);
        assert_eq!(
            o.iter()
                .filter(|x| x.kind == ObjectKind::PageFurniture)
                .count(),
            2
        );
        // The model missed the table under its caption: the rows below are taken.
        let t = o.iter().find(|x| x.kind == ObjectKind::Table).unwrap();
        assert_eq!(t.label.as_deref(), Some("Table 1"));
        assert!(t.rect.y1 >= 540.0, "{t:#?}");
    }

    fn det(class: &str, score: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> Detection {
        Detection {
            class: DOCLING_LABELS.iter().position(|l| *l == class).unwrap(),
            score,
            rect: PageRect {
                page: 1,
                x0,
                y0,
                x1,
                y1,
            },
        }
    }

    /// The only table of a page read without the model.
    fn only_table(lines: &[(&str, f32, f32, f32)]) -> Option<DocObject> {
        let p = page(3, lines);
        objects(3, LETTER, vec![], &p, &page_lines(&p), &[])
            .into_iter()
            .find(|x| x.kind == ObjectKind::Table)
    }

    const TEXT: &str =
        "This is running text across the whole column, long enough to count as such.";

    #[test]
    fn every_line_of_a_caption_is_caption() {
        let t = only_table(&[
            (TEXT, 72.0, 60.0, 10.0),
            (
                "Table 2. Errors of all models on the four problems, given as the mean and the",
                72.0,
                100.0,
                10.0,
            ),
            (
                "deviation over five runs. The best value of every column is printed in bold and",
                72.0,
                112.0,
                10.0,
            ),
            ("the second is underlined.", 72.0, 124.0, 10.0),
            ("Model      Heat     Burgers", 72.0, 142.0, 10.0),
            ("FNO        4.80     8.22", 72.0, 156.0, 10.0),
            ("PINN       0.38     0.23", 72.0, 170.0, 10.0),
            (TEXT, 72.0, 220.0, 10.0),
        ])
        .expect("table");
        assert!(
            t.rect.y0 > 130.0 && t.rect.y1 >= 180.0 && t.rect.y1 < 220.0,
            "{t:?}"
        );
        assert!(t.text.unwrap().ends_with("the second is underlined."));
    }

    #[test]
    fn a_short_caption_leaves_the_heading_to_the_table() {
        let t = only_table(&[
            (TEXT, 72.0, 60.0, 10.0),
            ("Table 2: Training time", 72.0, 100.0, 10.0),
            ("Network      Time", 72.0, 112.0, 10.0),
            ("PhysNet      4.1", 72.0, 124.0, 10.0),
            ("PINN         5.2", 72.0, 136.0, 10.0),
        ])
        .expect("table");
        assert!(t.rect.y0 < 114.0, "{t:?}");
    }

    #[test]
    fn a_label_alone_has_its_title_in_the_next_line() {
        let t = only_table(&[
            (TEXT, 72.0, 60.0, 10.0),
            ("TABLE II", 260.0, 100.0, 10.0),
            ("COEFFICIENTS OF THE FIT", 215.0, 112.0, 10.0),
            ("Case      a        b", 220.0, 132.0, 10.0),
            ("A         1.2      0.4", 220.0, 146.0, 10.0),
            ("B         1.3      0.5", 220.0, 160.0, 10.0),
        ])
        .expect("table");
        assert_eq!(t.label.as_deref(), Some("Table II"));
        assert!(t.rect.y0 > 120.0, "{t:?}");
    }

    #[test]
    fn a_sentence_that_names_a_table_is_not_its_caption() {
        let lines = [
            (
                "the share of every sample that was found is listed in",
                72.0,
                100.0,
                10.0,
            ),
            (
                "Table 4. The cuts shown in the figure are:",
                72.0,
                112.0,
                10.0,
            ),
            ("a - b      0.4       2.92", 72.0, 138.0, 10.0),
            ("b - c      0.2       2.95", 72.0, 150.0, 10.0),
            ("c - d      0.3       2.91", 72.0, 162.0, 10.0),
        ];
        assert!(only_table(&lines).is_none());
        // Below the end of a sentence it is one.
        let mut lines = lines;
        lines[0].0 = "the share of every sample that was found is listed.";
        assert!(only_table(&lines).is_some());
    }

    #[test]
    fn a_caption_set_in_behind_its_label_is_whole() {
        let t = only_table(&[
            (TEXT, 72.0, 60.0, 10.0),
            (
                "Table 1: Slopes and intercepts for every level of the noise. All",
                72.0,
                100.0,
                10.0,
            ),
            ("of the slopes are near two.", 112.0, 112.0, 10.0),
            ("Noise      slope       intercept", 180.0, 138.0, 10.0),
            ("0.01       2.01        -2.92", 180.0, 150.0, 10.0),
            ("0.02       2.03        -2.95", 180.0, 162.0, 10.0),
        ])
        .expect("table");
        assert!(t.rect.y0 > 120.0, "{t:?}");
        assert!(
            t.text.as_deref().is_some_and(|s| s.ends_with("near two.")),
            "{t:?}"
        );
    }

    #[test]
    fn the_end_of_a_paragraph_above_a_table_is_no_heading() {
        let t = only_table(&[
            (TEXT, 72.0, 60.0, 10.0),
            (TEXT, 72.0, 72.0, 10.0),
            ("run until the shock is steady.", 72.0, 84.0, 10.0),
            ("Case        Density      Speed", 100.0, 106.0, 10.0),
            ("Four        1.0          5.6", 100.0, 118.0, 10.0),
            ("Eight       1.2          11.8", 100.0, 130.0, 10.0),
            ("Table 4. Quantities at the start.", 72.0, 152.0, 10.0),
            (TEXT, 72.0, 180.0, 10.0),
        ])
        .expect("table");
        assert!(t.rect.y0 > 95.0 && t.rect.y0 < 107.0, "{t:?}");
    }

    #[test]
    fn a_table_may_stand_a_little_away_from_its_caption() {
        let t = only_table(&[
            ("Table 1. Data of both stars.", 72.0, 60.0, 10.0),
            ("Star        Size      Speed", 100.0, 108.0, 10.0),
            ("First       9.5       1.6", 100.0, 122.0, 10.0),
            ("Second      11.1      1.7", 100.0, 136.0, 10.0),
        ])
        .expect("table");
        assert!(t.rect.y1 > 140.0, "{t:?}");
    }

    #[test]
    fn a_caption_below_its_table_takes_the_rows_above() {
        let t = only_table(&[
            (TEXT, 72.0, 60.0, 10.0),
            ("Source      Frequency", 72.0, 90.0, 10.0),
            ("LES         540", 72.0, 104.0, 10.0),
            ("Test        510", 72.0, 118.0, 10.0),
            ("Table 1. Frequency of the largest peak.", 72.0, 140.0, 10.0),
            (TEXT, 72.0, 170.0, 10.0),
            (TEXT, 72.0, 182.0, 10.0),
        ])
        .expect("table");
        assert!(
            t.rect.y0 > 70.0 && t.rect.y0 < 91.0 && t.rect.y1 < 140.0,
            "{t:?}"
        );
    }

    #[test]
    fn running_text_after_a_caption_is_no_table() {
        let t = only_table(&[
            ("Table 1. Printed on another page.", 72.0, 100.0, 10.0),
            (TEXT, 72.0, 113.0, 10.0),
            (TEXT, 72.0, 125.0, 10.0),
            (TEXT, 72.0, 137.0, 10.0),
        ]);
        assert!(t.is_none(), "{t:?}");
    }

    #[test]
    fn without_the_model_a_caption_brings_its_figure_or_table() {
        let p = page(
            3,
            &[
                (
                    "This is running text across the whole column, long enough to count as such.",
                    72.0,
                    100.0,
                    10.0,
                ),
                ("x axis label", 150.0, 250.0, 8.0),
                (
                    "Figure 2.3 Urbanisation levels compared.",
                    72.0,
                    300.0,
                    10.0,
                ),
                ("Table 1.4 Comparison between schemes.", 72.0, 400.0, 10.0),
                ("Bus  12  40", 72.0, 414.0, 9.0),
                ("Train  3  10", 72.0, 426.0, 9.0),
                (
                    "This is running text again after the table, long enough to count as such.",
                    72.0,
                    520.0,
                    10.0,
                ),
            ],
        );
        let o = objects(3, LETTER, vec![], &p, &page_lines(&p), &[]);
        let fig = o
            .iter()
            .find(|x| x.kind == ObjectKind::Figure)
            .expect("figure");
        assert_eq!(fig.label.as_deref(), Some("Figure 2.3"));
        assert!(
            fig.rect.y0 > 105.0 && fig.rect.y1 < 300.0 && fig.rect.height() > 150.0,
            "{:?}",
            fig.rect
        );
        let tab = o
            .iter()
            .find(|x| x.kind == ObjectKind::Table)
            .expect("table");
        assert_eq!(tab.label.as_deref(), Some("Table 1.4"));
        assert!(
            tab.rect.y0 > 405.0 && tab.rect.y1 >= 435.0 && tab.rect.y1 < 520.0,
            "{:?}",
            tab.rect
        );
    }

    #[test]
    fn labels_keep_the_printed_number_and_sentences_are_not_captions() {
        let label = |t: &str| caption_label(t).map(|(_, l, _)| l);
        assert_eq!(
            label("Figure 2.3 Urbanisation levels compared"),
            Some("Figure 2.3".into())
        );
        assert_eq!(
            label("Table 1.1 Comparison of electric vehicles"),
            Some("Table 1.1".into())
        );
        assert_eq!(label("Fig. 4: The setup."), Some("Figure 4".into()));
        assert_eq!(label("Table A.1 Hyperparameters"), Some("Table A.1".into()));
        assert_eq!(label("Figure S2. Extra results"), Some("Figure S2".into()));
        assert_eq!(label("TABLE IV Results"), Some("Table IV".into()));
        // Sentences and continuations are not captions.
        assert_eq!(label("Table 1.1 provides a detailed comparison"), None);
        assert_eq!(label("Table 1.6 was created to compare urban"), None);
        assert_eq!(label("Table 1.4."), None);
        assert_eq!(label("Table 1.7 (Continued)"), None);
    }

    #[test]
    fn captions_pair_numbers_attach_and_order_is_by_columns() {
        let p = page(
            1,
            &[
                (
                    "Left column text that is long enough to be body text here.",
                    50.0,
                    100.0,
                    10.0,
                ),
                ("Figure 2: Results of the model.", 50.0, 330.0, 10.0),
                (
                    "Right column text that is long enough to be body text too.",
                    320.0,
                    100.0,
                    10.0,
                ),
                ("Table 1. Errors of every model.", 320.0, 200.0, 10.0),
                ("(7)", 520.0, 420.0, 10.0),
            ],
        );
        let ls = page_lines(&p);
        let dets = vec![
            det("Text", 0.9, 50.0, 100.0, 290.0, 110.0),
            det("Picture", 0.95, 50.0, 150.0, 290.0, 320.0),
            det("Picture", 0.5, 52.0, 152.0, 288.0, 318.0),
            det("Caption", 0.9, 50.0, 330.0, 290.0, 340.0),
            det("Text", 0.9, 320.0, 100.0, 560.0, 110.0),
            det("Caption", 0.9, 320.0, 200.0, 560.0, 210.0),
            det("Table", 0.9, 320.0, 215.0, 560.0, 300.0),
            det("Formula", 0.8, 320.0, 415.0, 500.0, 435.0),
            det("Text", 0.3, 0.0, 0.0, 10.0, 10.0),
        ];
        let o = objects(1, LETTER, dets, &p, &ls, &[]);
        assert_eq!(o.len(), 7, "duplicate and low-score removed: {o:#?}");
        let fig = o.iter().find(|x| x.kind == ObjectKind::Figure).unwrap();
        assert_eq!(fig.label.as_deref(), Some("Figure 2"));
        assert_eq!(
            fig.text.as_deref(),
            Some("Figure 2: Results of the model."),
            "words keep their spaces"
        );
        let tab = o.iter().find(|x| x.kind == ObjectKind::Table).unwrap();
        assert_eq!(tab.number.as_deref(), Some("1"));
        let eq = o.iter().find(|x| x.kind == ObjectKind::Equation).unwrap();
        assert_eq!(eq.label.as_deref(), Some("(7)"));
        assert!(
            eq.rect.x1 > 520.0,
            "the number is inside the equation's box"
        );
        // Left column first, then the right one.
        let kinds: Vec<&str> = o.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(kinds[0], "p1-text-1");
        assert!(
            o.iter().position(|x| x.kind == ObjectKind::Figure)
                < o.iter().position(|x| x.kind == ObjectKind::Table)
        );
        assert_eq!(at_point(&o, 100.0, 200.0).unwrap().kind, ObjectKind::Figure);
        assert_eq!(
            best_cover(
                &o,
                &PageRect {
                    page: 1,
                    x0: 315.0,
                    y0: 210.0,
                    x1: 565.0,
                    y1: 305.0
                }
            )
            .unwrap()
            .kind,
            ObjectKind::Table
        );
    }

    #[test]
    fn text_only_equations_are_formula_blocks_not_prose() {
        // A column of body text from x=72 to about 300; a displayed formula with its number on
        // the line below; a sentence ending in "(3)"; a lone number with nothing above it.
        let p = page(
            2,
            &[
                (
                    "This is a long line of body text that sets the column width here.",
                    72.0,
                    100.0,
                    10.0,
                ),
                ("x_{i+1} = f(x_i, u_i)", 130.0, 130.0, 10.0),
                (", (2)", 240.0, 143.0, 10.0),
                (
                    "The model is trained as described in Section 2 and (3)",
                    72.0,
                    180.0,
                    10.0,
                ),
                (
                    "Another long line of body text that also spans the whole column.",
                    72.0,
                    300.0,
                    10.0,
                ),
                ("(4)", 280.0, 400.0, 10.0),
            ],
        );
        let blocks: Vec<PageRect> = displayed::equations(&p, &[])
            .into_iter()
            .map(|e| e.rect)
            .collect();
        assert_eq!(blocks.len(), 1, "{blocks:?}");
        assert!(blocks[0].y0 < 131.0 && blocks[0].y1 > 143.0, "{blocks:?}");
        assert_eq!(clean_math_text("x\u{10} = \u{f8ee}y\u{11}"), "x = y");
        assert_eq!(clean_math_text(" , "), "");
    }

    #[test]
    fn text_outside_the_page_is_no_equation() {
        let row = |y| [("a = b + c", 200.0, y, 10.0), ("(12)", 456.0, y, 10.0)];
        let found = |y: f32| {
            let mut l = vec![(
                "A long line of body text that sets where the column starts and ends.",
                72.0,
                150.0,
                10.0,
            )];
            l.extend(row(y));
            let p = page(3, &l);
            objects(3, LETTER, vec![], &p, &page_lines(&p), &[])
                .iter()
                .filter(|o| o.kind == ObjectKind::Equation)
                .count()
        };
        assert_eq!(found(300.0), 1);
        assert_eq!(found(900.0), 0);
    }

    #[test]
    fn text_only_finds_captions_and_equations() {
        let p = page(
            3,
            &[
                ("Figure 4: A caption.", 72.0, 100.0, 10.0),
                (
                    "A long line of body text that sets where the column starts and ends.",
                    72.0,
                    150.0,
                    10.0,
                ),
                ("a = b + c", 200.0, 200.0, 10.0),
                ("(12)", 456.0, 200.0, 10.0),
            ],
        );
        let o = objects(3, LETTER, vec![], &p, &page_lines(&p), &[]);
        assert!(
            o.iter()
                .any(|x| x.kind == ObjectKind::Caption && x.label.as_deref() == Some("Figure 4"))
        );
        assert!(
            o.iter()
                .any(|x| x.kind == ObjectKind::Equation && x.number.as_deref() == Some("12"))
        );
    }
}
