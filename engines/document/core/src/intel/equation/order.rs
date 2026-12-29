//! The letters and digits of a formula in the order in which they are written. Two letters of much
//! the same shape that changed places (*b* and *h*) leave the signs, their levels and nearly the
//! whole picture as they were; the order of the PDF tells.

use std::collections::BTreeMap;

use super::rule::Printed;
use super::signs::plain;
use super::style::tall;
use super::tree::Node;

/// The letters and digits of a text.
pub(super) fn letters(s: &str) -> impl Iterator<Item = char> + use<> {
    // Sums and products are signs in one place and letters in the other.
    let keep = |c: &char| c.is_alphanumeric() && !"ΣΠ".contains(*c);
    plain(s)
        .chars()
        .filter(keep)
        .collect::<Vec<_>>()
        .into_iter()
}

/// The letters as the PDF writes them, without the pieces of tall signs.
#[must_use]
pub fn printed(chars: &[Printed]) -> Vec<char> {
    let mut out = Vec::new();
    for c in chars.iter().filter(|c| !tall(&c.font)) {
        out.extend(letters(&c.sign.to_string()));
    }
    out
}

/// The letters of a drawing, as TeX writes them (what is above goes first) or as they are read.
#[must_use]
pub fn ours(m: &Node, tex: bool) -> Vec<char> {
    let mut out = Vec::new();
    walk(m, tex, &mut out);
    out
}

fn walk(n: &Node, tex: bool, out: &mut Vec<char>) {
    if n.tag == "annotation" {
        return;
    }
    if n.kids.is_empty() {
        out.extend(letters(&n.text));
        return;
    }
    let order: &[usize] = match (n.tag.as_str(), n.kids.len()) {
        ("msubsup", 3) if tex => &[0, 2, 1],
        ("munderover", 3) if tex => &[2, 0, 1],
        ("mover" | "mroot", 2) if tex => &[1, 0],
        _ => &[],
    };
    if order.is_empty() {
        for k in &n.kids {
            walk(k, tex, out);
        }
    } else {
        for i in order {
            walk(&n.kids[*i], tex, out);
        }
    }
}

/// Whether the same letters are written in another order.
#[must_use]
pub fn off(print: &[char], m: &Node) -> bool {
    let bag = |s: &[char]| {
        let mut b: BTreeMap<char, usize> = BTreeMap::new();
        for c in s {
            *b.entry(*c).or_default() += 1;
        }
        b
    };
    let tex = ours(m, true);
    // Other letters are for the other checks.
    bag(print) == bag(&tex) && print != tex && print != ours(m, false)
}

#[cfg(test)]
mod tests {
    use super::super::tree::read;
    use super::*;

    #[test]
    fn letters_that_changed_places_are_noticed() {
        let print = |s: &str| -> Vec<char> { s.chars().collect() };
        let of = |a: &str, b: &str| {
            read(&format!("<math><mrow><mfrac><mrow><mi>a</mi><mo>+</mo><mi>{a}</mi></mrow><mi>c</mi></mfrac><mo>−</mo><mi>Δ</mi><mi>{b}</mi></mrow></math>")).unwrap()
        };
        assert!(!off(&print("abcΔh"), &of("b", "h")));
        assert!(off(&print("abcΔh"), &of("h", "b")));
        // TeX writes what is above first, others write as it is read: both are the same formula.
        let sum = read("<math><munderover><mo>∑</mo><mrow><mi>i</mi><mo>=</mo><mn>1</mn></mrow><mi>n</mi></munderover><msubsup><mi>x</mi><mi>j</mi><mi>k</mi></msubsup></math>").unwrap();
        assert!(!off(&print("ni1xkj"), &sum));
        assert!(!off(&print("i1nxjk"), &sum));
        assert!(off(&print("ni1kxj"), &sum));
    }
}
