//! A drawn formula as a line of text, to tell whether two formulas are the same.

use std::sync::LazyLock;

use regex::Regex;

use super::signs::plain;
use super::tree::Node;

fn re(r: &str) -> Regex {
    Regex::new(r).unwrap_or_else(|_| unreachable!())
}

fn group(s: &str) -> String {
    format!("{{{s}}}")
}

fn line(n: &Node) -> String {
    let k = &n.kids;
    if matches!(n.tag.as_str(), "annotation" | "mspace" | "mphantom") {
        return String::new();
    }
    if k.is_empty() && (n.holds_signs() || n.tag == "ms") {
        return plain(&n.text);
    }
    let a: Vec<String> = k.iter().map(line).collect();
    match (n.tag.as_str(), a.len()) {
        ("mfrac", 2) => format!("frac{}{}", group(&a[0]), group(&a[1])),
        ("msqrt", _) => format!("root{}", group(&a.concat())),
        ("mroot", 2) => format!("root[{}]{}", a[1], group(&a[0])),
        ("msub" | "munder", 2) => format!("{}_{}", a[0], group(&a[1])),
        ("msup", 2) => format!("{}^{}", a[0], group(&a[1])),
        ("mover", 2) => {
            if n.attr("accent") == Some("true")
                || matches!(
                    a[1].as_str(),
                    "¯" | "^" | "~" | "·" | "··" | "→" | "⏞" | "˘" | "ˇ"
                )
            {
                format!("acc[{}]{}", a[1], group(&a[0]))
            } else {
                format!("{}^{}", a[0], group(&a[1]))
            }
        }
        ("msubsup" | "munderover", 3) => {
            format!("{}_{}^{}", a[0], group(&a[1]), group(&a[2]))
        }
        ("mtable", _) => format!("[[{}]]", a.join(";;")),
        ("mtr", _) => a.join("&"),
        _ => a.concat(),
    }
}

/// The formula without spaces, letter styles and column alignment.
#[must_use]
pub fn shape(m: &Node) -> String {
    static NO_SCRIPT: LazyLock<Regex> = LazyLock::new(|| re(r"[_^]\{\}"));
    let s = line(m);
    let s = NO_SCRIPT.replace_all(&s, "").replace("{}", "");
    s.replace('∬', "∫∫").replace('∭', "∫∫∫").replace('∣', "|")
}

/// The shape without its columns.
#[must_use]
pub fn strict(m: &Node) -> String {
    shape(m).replace('&', "")
}

/// What the formula says: the shape without what only sets it (columns, a line under a letter, a
/// trailing stop, the slant of ≤). Letters, accents, signs, indices and exponents all count.
#[must_use]
pub fn meaning(m: &Node) -> String {
    static UNDER: LazyLock<Regex> = LazyLock::new(|| re(r"_\{[_̲‾―─]\}"));
    let s = loose(m).replace('⩽', "≤").replace('⩾', "≥");
    UNDER.replace_all(&s, "").into_owned()
}

/// The same signs in the same places: columns and a trailing stop do not count.
#[must_use]
pub fn loose(m: &Node) -> String {
    static DOTS: LazyLock<Regex> = LazyLock::new(|| re(r"acc\[·\]\{acc\[·\]\{(.*?)\}\}"));
    static SCRIPTS: LazyLock<Regex> = LazyLock::new(|| re(r"(\^\{[^{}]*\})(_\{[^{}]*\})"));
    static LIMIT: LazyLock<Regex> = LazyLock::new(|| re(r"lim_\{(←|→)\}_\{"));
    static LIMIT_IN: LazyLock<Regex> = LazyLock::new(|| re(r"lim_\{(←|→)_\{(\w+)\}\}"));
    let mut s = shape(m);
    for x in ["&", "[[", "]]", ";;"] {
        s = s.replace(x, "");
    }
    let s = DOTS.replace_all(&s, "acc[··]{$1}");
    let s = SCRIPTS.replace_all(&s, "$2$1");
    let s = LIMIT.replace_all(&s, "lim_{$1");
    let s = LIMIT_IN.replace_all(&s, "lim_{$1$2}");
    let s = s.replace("^{'}", "'").replace("^{''}", "''");
    s.trim_end_matches(['.', ',', ';']).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intel::equation::tree::read;

    #[test]
    fn how_a_formula_is_set_is_not_its_meaning() {
        let of = |inner: &str| meaning(&read(&format!("<math>{inner}</math>")).unwrap());
        let plain = of("<mi>u</mi><mo>≤</mo><msup><mi>x</mi><mn>2</mn></msup>");
        assert_eq!(
            of(
                "<munder><mi>u</mi><mo>_</mo></munder><mo>⩽</mo><msup><mi>x</mi><mn>2</mn></msup><mo>,</mo>"
            ),
            plain
        );
        // Upright or bold.
        assert_eq!(
            of(
                r#"<mi mathvariant="normal">u</mi><mo>≤</mo><msup><mi mathvariant="bold">x</mi><mn>2</mn></msup>"#
            ),
            plain
        );
        for other in [
            "<mi>u</mi><mo>≥</mo><msup><mi>x</mi><mn>2</mn></msup>",
            "<mi>u</mi><mo>≤</mo><msup><mi>x</mi><mn>3</mn></msup>",
            "<mi>u</mi><mo>≤</mo><mi>x</mi>",
            "<mi>u</mi><mo>≤</mo><msub><mi>x</mi><mn>2</mn></msub>",
            "<mi>u</mi><mo>≤</mo><mo>−</mo><msup><mi>x</mi><mn>2</mn></msup>",
        ] {
            assert_ne!(of(other), plain, "{other}");
        }
    }
}
