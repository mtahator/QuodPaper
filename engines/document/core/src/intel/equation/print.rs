//! What the PDF holds of a formula: its characters with their sizes and fonts.

use ep_types::PageRect;

use super::rule::Printed;
use crate::pdf::{PageGeom, RawChar, Setting, decode_chars};

/// The characters printed inside `rect`. None when the formula is part of a picture (a scan),
/// whatever text lies over it: such text was itself read by a machine.
#[must_use]
pub fn printed(geom: &PageGeom, set: &Setting, rect: &PageRect) -> Vec<Printed> {
    let on_page = |b: &[f32; 4]| geom.rect(rect.page, *b);
    let area = |r: &PageRect| (r.x1 - r.x0).max(0.0) * (r.y1 - r.y0).max(0.0);
    let covered = set.pictures.iter().map(on_page).any(|p| {
        let shared = PageRect {
            page: rect.page,
            x0: p.x0.max(rect.x0),
            y0: p.y0.max(rect.y0),
            x1: p.x1.min(rect.x1),
            y1: p.y1.min(rect.y1),
        };
        area(&shared) > 0.05 * area(rect)
    });
    if covered {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut first: Option<RawChar> = None;
    for c in &set.chars {
        // Signs outside the first plane come in two halves.
        let pair = match (first.take(), c.raw.unit) {
            (None, 0xD800..=0xDBFF) => {
                first = Some(c.raw);
                continue;
            }
            (Some(a), 0xDC00..=0xDFFF) => vec![a, c.raw],
            _ => vec![c.raw],
        };
        let Some((sign, Some(b))) = decode_chars(&pair).first().copied() else {
            continue;
        };
        let sign = if sign == '\u{2}' { '\u{ad}' } else { sign };
        let b = on_page(&b);
        let (x, y) = (f32::midpoint(b.x0, b.x1), f32::midpoint(b.y0, b.y1));
        let inside = x >= rect.x0 && x <= rect.x1 && y >= rect.y0 && y <= rect.y1;
        if !inside || sign.is_whitespace() {
            continue;
        }
        if !c.drawn {
            return Vec::new();
        }
        out.push(Printed {
            sign: if super::style::tall(&c.font) && matches!(sign, 'p'..='s') {
                // Roots of every height, as the TeX font of tall signs holds them.
                '√'
            } else {
                sign
            },
            size: c.size,
            font: c.font.clone(),
            rect: Some(b),
        });
    }
    out
}
