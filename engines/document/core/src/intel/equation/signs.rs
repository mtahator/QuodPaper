//! The signs of a formula: those the PDF holds and those our LaTeX draws, made comparable.

use std::collections::BTreeMap;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use super::tree::Node;

/// How often each sign occurs.
pub type Bag = BTreeMap<char, i32>;

/// What is in `a` and not in `b`.
#[must_use]
pub fn minus(a: &Bag, b: &Bag) -> Bag {
    a.iter()
        .filter_map(|(c, n)| {
            let left = n - b.get(c).copied().unwrap_or(0);
            (left > 0).then_some((*c, left))
        })
        .collect()
}

/// How many signs there are.
#[must_use]
pub fn total(b: &Bag) -> i32 {
    b.values().sum()
}

pub(super) fn count(it: impl IntoIterator<Item = char>) -> Bag {
    let mut b = Bag::new();
    for c in it {
        *b.entry(c).or_default() += 1;
    }
    b
}

/// Signs that are written in several ways, in one of them.
fn one(c: char) -> Option<&'static str> {
    Some(match c {
        '−' | '–' => "-",
        '∗' | '⋆' => "*",
        '′' | '’' => "'",
        '∣' => "|",
        '‖' | '∥' => "||",
        '⟨' | '〈' => "<",
        '⟩' | '〉' => ">",
        '⋅' => ".",
        '˙' | '\u{307}' => "·",
        '∼' | '˜' | '\u{303}' => "~",
        '‾' | 'ˉ' | '\u{304}' => "¯",
        'ˆ' | '\u{302}' => "^",
        '△' | '∆' => "Δ",
        '\u{2126}' => "Ω",
        '\u{b5}' => "μ",
        '⟶' => "→",
        '⟵' => "←",
        '⇒' => "⟹",
        '⇔' => "⟺",
        '…' | '⋯' => "...",
        'ϕ' => "φ",
        'ϵ' => "ε",
        'ϱ' => "ρ",
        'ϑ' => "θ",
        'ϖ' => "π",
        'ı' => "i",
        'ȷ' => "j",
        '\u{2061}' | '\u{2063}' | '\u{200b}' => "",
        '≔' => ":=",
        '≕' => "=:",
        '∖' => "\\",
        '⊺' => "⊤",
        '\u{338}' => "/",
        _ => return None,
    })
}

fn ones(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match one(c) {
            Some(x) => out.push_str(x),
            None => out.push(c),
        }
    }
    out
}

/// Text without letter styles, spaces and the many ways to write one sign.
#[must_use]
pub fn plain(s: &str) -> String {
    let s: String = ones(s).nfkc().collect();
    ones(&s).chars().filter(|c| !c.is_whitespace()).collect()
}

/// Letters, digits and the signs that are counted, of any text.
#[must_use]
pub fn bag(s: &str) -> Bag {
    let mut out = Bag::new();
    for c in plain(s).chars() {
        let (c, n) = match c {
            '⟹' | '⟺' | '⟸' | '≅' | '≠' | '≇' | '⊨' => ('=', 1),
            '∬' => ('∫', 2),
            '∭' => ('∫', 3),
            '≃' => continue,
            '∏' => ('Π', 1),
            '∑' => ('Σ', 1),
            c => (c, 1),
        };
        if c.is_alphanumeric() || "()+=∂∇∫∈≤≥±×†∞".contains(c) {
            *out.entry(c).or_default() += n;
        }
    }
    out
}

/// The text of a drawn formula, sign after sign.
#[must_use]
pub fn shown(m: &Node) -> String {
    let mut out = String::new();
    m.each(&mut |n| {
        if n.holds_signs() {
            out.push_str(&n.text);
        }
    });
    out
}

/// The characters the PDF itself holds for a formula.
#[derive(Clone, Debug)]
pub struct Text {
    pub(super) held: Bag,
    /// How many of them are counted.
    pub n: i32,
}

impl Text {
    /// From the characters as the PDF has them.
    #[must_use]
    pub fn new(chars: &str) -> Self {
        let held = bag(chars);
        let n = total(&held);
        Self { held, n }
    }

    /// Signs of the PDF we do not draw, and signs we draw that the PDF does not hold.
    #[must_use]
    pub fn diff(&self, m: &Node) -> (Bag, Bag) {
        let ours = bag(&shown(m));
        let (mut a, mut b) = (minus(&self.held, &ours), minus(&ours, &self.held));
        // Tall signs lie in many PDFs under a letter's name.
        for (big, letters) in [
            ('∫', ['Z', 'R']),
            ('Σ', ['X', 'P']),
            ('Π', ['Y', 'Q']),
            ('(', ['\0', '\0']),
        ] {
            for l in letters {
                let n = a
                    .get(&l)
                    .copied()
                    .unwrap_or(0)
                    .min(b.get(&big).copied().unwrap_or(0));
                if n > 0 {
                    a.entry(l).and_modify(|x| *x -= n);
                    b.entry(big).and_modify(|x| *x -= n);
                }
            }
        }
        a.retain(|_, n| *n > 0);
        b.retain(|_, n| *n > 0);
        (a, b)
    }

    /// How many signs differ.
    #[must_use]
    pub fn far(&self, m: &Node) -> i32 {
        let (a, b) = self.diff(m);
        total(&a) + total(&b)
    }

    /// Whether these characters are a measure for our LaTeX: enough of them, and mostly the same.
    /// Of a short formula every one must be the same.
    #[must_use]
    pub fn good(&self, m: &Node) -> bool {
        if self.n < 8 {
            return self.n >= 3 && self.far(m) == 0;
        }
        let ours = bag(&shown(m));
        f64::from(self.same(&ours)) >= 0.8 * f64::from(self.n.max(total(&ours)))
    }

    fn same(&self, ours: &Bag) -> i32 {
        self.held
            .iter()
            .map(|(c, n)| *n.min(ours.get(c).unwrap_or(&0)))
            .sum()
    }

    /// The part of the signs that are in both, 0 to 1.
    #[must_use]
    pub fn over(&self, m: &Node) -> f64 {
        let ours = bag(&shown(m));
        f64::from(self.same(&ours)) / f64::from(1.max(self.n).max(total(&ours)))
    }
}

/// The accent a mark stands for.
fn accent(c: char) -> Option<&'static str> {
    Some(match c {
        '˙' | '\u{307}' => "dot",
        '¨' | '\u{308}' => "two dots",
        'ˆ' | '\u{302}' | '^' => "hat",
        '˜' | '\u{303}' | '~' => "tilde",
        '\u{20d7}' | '→' => "arrow",
        'ˇ' | '\u{30c}' => "caron",
        '˘' | '\u{306}' => "breve",
        '´' | '\u{301}' => "acute",
        '`' | '\u{300}' => "grave",
        _ => return None,
    })
}

/// How often each accent occurs.
pub type Accents = BTreeMap<&'static str, i32>;

/// The accents of a drawn formula.
#[must_use]
pub fn accents(m: &Node) -> Accents {
    let mut out = Accents::new();
    m.each(&mut |n| {
        if n.tag == "mover" && n.kids.len() == 2 && n.attr("accent") == Some("true") {
            let mut mark = n.kids[1].text.trim().chars();
            if let (Some(c), None) = (mark.next(), mark.next())
                && let Some(a) = accent(c)
            {
                *out.entry(a).or_default() += 1;
            }
        }
    });
    out
}

/// The accents the PDF holds as characters of their own.
#[must_use]
pub fn printed_accents(chars: &str) -> Accents {
    let mut out = Accents::new();
    for c in chars.chars().filter(|c| !matches!(c, '→' | '~' | '^')) {
        if let Some(a) = accent(c) {
            *out.entry(a).or_default() += 1;
        }
    }
    out
}

/// How many accents differ.
#[must_use]
pub fn accents_off(a: &Accents, b: &Accents) -> i32 {
    let of = |x: &Accents, k: &str| x.get(k).copied().unwrap_or(0);
    a.keys()
        .filter(|k| !b.contains_key(*k))
        .chain(b.keys())
        .map(|k| (of(a, k) - of(b, k)).abs())
        .sum()
}

/// Every point on the line, so that two are not taken for three.
#[must_use]
pub fn points(s: &str) -> i32 {
    s.chars()
        .map(|c| match c {
            '…' | '⋯' | '⋮' | '⋱' => 3,
            '.' | '·' | '⋅' => 1,
            _ => 0,
        })
        .sum()
}

/// Small signs the bag leaves out.
pub(super) const SMALL: &str = ",;↓↑←→*|";

pub(super) fn small(s: &str) -> Bag {
    count(plain(s).chars().filter(|c| SMALL.contains(*c)))
}

/// All other signs. Tall signs come in odd pieces; accents, primes and points have their own checks.
pub(super) fn others(s: &str) -> Bag {
    // The ring of a composition has two codes.
    let s = plain(s).replace('◦', "∘");
    count(s.chars().filter(|c| {
        !c.is_alphanumeric()
            && !"()∫ΣΠ∑∏~^¯→ˆ˜¨ˇ`´'\"…⋯⋮⋱.·⋅".contains(*c)
            && !is_combining_mark(*c)
            && !no_sign(*c)
    }))
}

/// Control and format characters, private ones, and characters that stand for nothing.
fn no_sign(c: char) -> bool {
    c.is_control()
        || c.is_whitespace()
        || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{e000}'..='\u{f8ff}' | '\u{feff}' | '\u{fff0}'..='\u{fffb}'
            | '\u{fffe}' | '\u{ffff}' | '\u{f0000}'..='\u{10ffff}')
}
