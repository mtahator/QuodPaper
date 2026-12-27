//! Small repairs of LaTeX that change nothing in its drawing.

use std::sync::LazyLock;

use regex::{Captures, Regex};

use super::rule::{Drawer, Drawn};
use super::shape;
use super::signs::{Text, printed_accents};

fn re(r: &str) -> Regex {
    Regex::new(r).unwrap_or_else(|_| unreachable!())
}

static THREE: LazyLock<Regex> =
    LazyLock::new(|| re(r"\\int(?:\\[!,;]|\s)*\\int(?:\\[!,;]|\s)*\\int([^a-zA-Z]|$)"));
static TWO: LazyLock<Regex> = LazyLock::new(|| re(r"\\int(?:\\[!,;]|\s)*\\int([^a-zA-Z]|$)"));
static NAMED: LazyLock<Regex> =
    LazyLock::new(|| re(r"\\operatorname\*?\s*\{\s*(lim|max|min|sup|inf|log|exp|det|ln)\s*\}"));
static OLD_FONT: LazyLock<Regex> =
    LazyLock::new(|| re(r"\{\s*\\(bf|cal|rm|it|sf)\s+([A-Za-z0-9 ]+?)\s*\}"));
static BRACES3: LazyLock<Regex> = LazyLock::new(|| re(r"\{\{\{([^{}]*)\}\}\}"));
static BRACES2: LazyLock<Regex> = LazyLock::new(|| re(r"\{\{([^{}]*)\}\}"));
static EMPTY_FRACTION: LazyLock<Regex> = LazyLock::new(|| re(r"\\frac\s*\{\s*\}\s*\{\s*\}"));
static EMPTY_STACK: LazyLock<Regex> = LazyLock::new(|| re(r"\\stackrel\s*\{\s*\}\s*\{([^{}]*)\}"));
static DOTTED: LazyLock<Regex> =
    LazyLock::new(|| re(r"\\dot\s*\{?\s*(?:\\([ij])math|([ij]))(\s*\}|\s+|[^a-zA-Z\s}]|$)"));

/// Plainer LaTeX that is drawn the same.
#[must_use]
pub fn tidy(latex: &str, by: &dyn Drawer) -> String {
    let steps: [&dyn Fn(&str) -> String; 6] = [
        &|s| THREE.replace_all(s, r"\iiint $1").into_owned(),
        &|s| TWO.replace_all(s, r"\iint $1").into_owned(),
        &|s| NAMED.replace_all(s, r"\$1").into_owned(),
        &|s| {
            OLD_FONT
                .replace_all(s, |c: &Captures<'_>| {
                    let text = if &c[1] == "rm" {
                        c[2].to_string()
                    } else {
                        c[2].replace(' ', "")
                    };
                    format!("\\math{}{{{text}}}", &c[1])
                })
                .into_owned()
        },
        &|s| BRACES3.replace_all(s, "{$1}").into_owned(),
        &|s| BRACES2.replace_all(s, "{$1}").into_owned(),
    ];
    let mut out = latex.to_string();
    for step in steps {
        let new = step(&out);
        if new != out
            && let (Some(a), Some(b)) = (by.signs(&new), by.signs(&out))
            && shape::strict(&a) == shape::strict(&b)
        {
            out = new;
        }
    }
    // Empty fractions and empty stacks hold nothing.
    let new = EMPTY_STACK
        .replace_all(&EMPTY_FRACTION.replace_all(&out, " "), "$1 ")
        .into_owned();
    if new != out && by.signs(&new).is_some() {
        out = new;
    }
    out
}

/// A dot over i or j that the PDF does not hold is the letter's own dot.
#[must_use]
pub fn undot(latex: &str, drawn: &Drawn, text: &Text, chars: &str, by: &dyn Drawer) -> String {
    if !text.good(&drawn.signs) || printed_accents(chars).contains_key("dot") {
        return latex.to_string();
    }
    let new = DOTTED
        .replace_all(latex, |c: &Captures<'_>| {
            let letter = c.get(1).or_else(|| c.get(2)).map_or("", |m| m.as_str());
            let after = c[3].trim();
            format!("{letter} {}", if after == "}" { "" } else { after })
        })
        .into_owned();
    let even = new.matches('{').count() == new.matches('}').count();
    if new != latex && even && by.signs(&new).is_some() {
        new
    } else {
        latex.to_string()
    }
}

static WITHOUT: LazyLock<Regex> = LazyLock::new(|| re(r"\\(?:left|right)\s*\."));
static SIDE: LazyLock<Regex> = LazyLock::new(|| re(r"\\(?:left|right|middle)([^a-zA-Z]|$)"));

/// LaTeX without paired brackets. In print a bracket may stand alone, but LaTeX wants `\right` for
/// every `\left`.
#[must_use]
pub fn halves(latex: &str) -> String {
    let s = WITHOUT.replace_all(latex, "");
    SIDE.replace_all(&s, |c: &Captures<'_>| c[1].trim().to_string())
        .into_owned()
}
