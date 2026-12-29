//! The size of a character in the PDF tells its level: on the line, index, or index of an index.

use std::collections::BTreeMap;

use super::signs::plain;
use super::tree::Node;

/// For every sign how often it stands on the line, as an index, and as an index of an index.
pub type Levels = BTreeMap<char, [i32; 3]>;

/// The levels by the sizes in the PDF; nothing when there are too few characters to tell.
#[must_use]
pub fn printed(chars: &[(char, f32)]) -> Option<Levels> {
    of_at_least(5, chars)
}

/// The same for a formula of any length. With few signs the line itself can be taken wrongly, so
/// this may only take something away, never prove it.
#[must_use]
pub fn printed_short(chars: &[(char, f32)]) -> Option<Levels> {
    of_at_least(1, chars)
}

fn of_at_least(few: usize, chars: &[(char, f32)]) -> Option<Levels> {
    let mut one = Vec::new();
    for (c, z) in chars.iter().filter(|c| c.0.is_alphanumeric()) {
        let p = plain(&c.to_string());
        let mut p = p.chars();
        if let (Some(c), None) = (p.next(), p.next()) {
            one.push((c, f64::from(*z)));
        }
    }
    if one.len() < few {
        return None;
    }
    let mut sizes: BTreeMap<i64, usize> = BTreeMap::new();
    #[allow(clippy::cast_possible_truncation)] // a font size
    for (_, z) in &one {
        *sizes.entry((z * 10.0).round() as i64).or_default() += 1;
    }
    #[allow(clippy::cast_precision_loss)] // a few hundred characters
    let least = (0.04 * one.len() as f64).max(1.0);
    #[allow(clippy::cast_precision_loss)]
    let base = sizes
        .iter()
        .rev()
        .find(|(_, n)| **n as f64 >= least)
        .map(|(z, _)| *z as f64 / 10.0)?;
    let mut out = Levels::new();
    for (c, z) in one {
        let level = if z / base >= 0.86 {
            0
        } else if z / base >= 0.6 {
            1
        } else {
            2
        };
        out.entry(c).or_default()[level] += 1;
    }
    Some(out)
}

/// The levels in our LaTeX, as drawn.
#[must_use]
pub fn ours(m: &Node) -> Levels {
    let mut out = Levels::new();
    walk(m, true, 0, &mut out);
    out
}

fn walk(n: &Node, mut display: bool, mut depth: usize, out: &mut Levels) {
    if n.tag == "annotation" {
        return;
    }
    if n.tag == "mstyle" {
        if let Some(d) = n.attr("scriptlevel").and_then(|d| d.parse().ok()) {
            depth = d;
        }
        if let Some(d) = n.attr("displaystyle") {
            display = d == "true";
        }
    }
    if n.kids.is_empty() {
        for c in plain(&n.text).chars().filter(|c| c.is_alphanumeric()) {
            out.entry(c).or_default()[depth.min(2)] += 1;
        }
        return;
    }
    match n.tag.as_str() {
        "mfrac" => {
            for k in &n.kids {
                walk(k, false, if display { depth } else { depth + 1 }, out);
            }
        }
        "msub" | "msup" | "msubsup" | "munder" | "mover" | "munderover" => {
            walk(&n.kids[0], display, depth, out);
            let accent = n.attr("accent") == Some("true");
            for k in &n.kids[1..] {
                walk(k, false, if accent { depth } else { depth + 1 }, out);
            }
        }
        "mroot" if n.kids.len() == 2 => {
            walk(&n.kids[0], display, depth, out);
            walk(&n.kids[1], false, 2, out);
        }
        _ => {
            for k in &n.kids {
                walk(k, display, depth, out);
            }
        }
    }
}

/// Signs whose number agrees but whose level does not: the print's levels and ours.
#[must_use]
pub fn off(print: Option<&Levels>, ours: &Levels) -> Vec<(char, [i32; 3], [i32; 3])> {
    let Some(print) = print else {
        return Vec::new();
    };
    print
        .iter()
        .filter_map(|(c, a)| {
            let b = ours.get(c)?;
            (a != b && a.iter().sum::<i32>() == b.iter().sum::<i32>()).then_some((*c, *a, *b))
        })
        .collect()
}

/// How many signs stand on another level.
#[must_use]
pub fn far(print: Option<&Levels>, ours: &Levels) -> i32 {
    off(print, ours)
        .iter()
        .flat_map(|(_, a, b)| a.iter().zip(b).map(|(a, b)| (a - b).max(0)))
        .sum()
}
