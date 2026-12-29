//! Letter styles: what the font names of the PDF say, and what our LaTeX says. A font that is not
//! known says nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;

use super::signs::{Bag, count, plain};
use super::tree::Node;

/// The style of a letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Style {
    /// Upright.
    Upright,
    /// Italic.
    Italic,
    /// Bold and upright.
    Bold,
    /// Bold and italic.
    BoldItalic,
    /// Calligraphic (`\mathcal`).
    Calligraphic,
    /// Bold calligraphic.
    BoldCalligraphic,
    /// Script (`\mathscr`, the rsfs fonts).
    Script,
    /// Blackboard bold.
    Double,
    /// Fraktur.
    Fraktur,
    /// Bold fraktur.
    BoldFraktur,
    /// Without serifs.
    Sans,
    /// Bold, without serifs.
    BoldSans,
    /// Typewriter.
    Mono,
    /// A letter that exists in one style only (ℓ, ℏ).
    Own,
    /// Not known.
    Unknown,
}

use Style::{
    Bold, BoldCalligraphic, BoldFraktur, BoldItalic, BoldSans, Calligraphic, Double, Fraktur,
    Italic, Mono, Own, Sans, Script, Unknown, Upright,
};

impl Style {
    fn is_bold(self) -> bool {
        matches!(
            self,
            Bold | BoldItalic | BoldCalligraphic | BoldFraktur | BoldSans
        )
    }
}

/// Fonts by the beginning of their name; the first that fits counts.
static NAMES: LazyLock<Vec<(Regex, Style)>> = LazyLock::new(|| {
    [
        (r"^(rsfs|mathrsfs)", Script),
        (r"^(cmbsy|txbsys?[0-9]*$)", BoldCalligraphic),
        (
            r"^(cmsy|txsys?[0-9]*$|pxsys?[0-9]*$|lmmathsymbols|newtxsy)",
            Calligraphic,
        ),
        (r"^(msbm|txsyb|pxsyb|bbold|bbm|dsrom|dsserif)", Double),
        (r"^(eusb)", BoldCalligraphic),
        (r"^(eusm)", Calligraphic),
        (r"^(pazomathblackboard)", Double),
        (r"^(pazomath-bolditalic)", BoldItalic),
        (r"^(pazomath-italic)", Italic),
        (r"^(eufb)", BoldFraktur),
        (r"^(eufm)", Fraktur),
        (r"^(cmssbx|cmssdc)", BoldSans),
        (r"^(cmss|helvetica|arial|nimbussan)", Sans),
        (r"^(cmtt|courier|nimbusmon)", Mono),
        (
            r"^(cmmib|lmmathitalic.*bold|txbmi[0-9]*$|rtxbmi|rntxbmi|newtxbmi|libertinemathbmi)",
            BoldItalic,
        ),
        (
            r"^(cmmi|cmti|lmmathitalic|rtxmi|rntxmi|txmi$|newtxmi|libertinemathmi|pxmi)",
            Italic,
        ),
        (r"^(cmbxti)", BoldItalic),
        (r"^(cmbx|cmb[0-9]|rtxb$|txb$)", Bold),
        (r"^(cmr|rtxr|txr$|pxr$|sfrm)", Upright),
        (r"^(standardsyml-slant|standardsymbolsl-slant)", Italic),
        (r"^(standardsyml|standardsymbolsl|symbol)", Upright),
    ]
    .into_iter()
    .filter_map(|(r, s)| Some((Regex::new(r).ok()?, s)))
    .collect()
});

fn re(r: &str) -> Regex {
    Regex::new(r).unwrap_or_else(|_| unreachable!())
}

/// Letters of these fonts are tall signs.
static BIG: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(cmex|lmmathextension|n?txb?ex|pxex|esint|tex-mathx|mathx|yhmath|euex)")
});
/// Fonts of txfonts and newtx that hold several alphabets: read from their own tables, they have
/// upright Greek, Fraktur, blackboard letters, a few slanted ones and signs (`txmia`), or
/// blackboard capitals and signs (`txsym`).
static MIXED: LazyLock<Regex> = LazyLock::new(|| re(r"^(txb?mia([0-9]*|x|stbb)|txb?sym)$"));
/// Text fonts that name their style themselves.
static ROMAN: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"^(nimbusrom|times|texgyretermes|linlibertine|stix|lmroman|texgyrepagella|palatino|urwpalladio|newtxr|xits)",
    )
});
static HEAVY: LazyLock<Regex> = LazyLock::new(|| re(r"bold|medi([^u]|u[^m]|u?$)|black|heavy"));
static SLANTED: LazyLock<Regex> = LazyLock::new(|| re(r"ital|obli|slant"));

/// The name without the mark of a subset (`ABCDEF+`) and without spaces, in small letters.
fn bare(name: &str) -> String {
    let b = name.as_bytes();
    let cut = if b.len() > 7 && b[6] == b'+' && b[..6].iter().all(u8::is_ascii_uppercase) {
        7
    } else {
        0
    };
    name[cut..].replace(' ', "").to_lowercase()
}

/// Whether a font holds tall signs under the names of letters.
#[must_use]
pub fn tall(name: &str) -> bool {
    BIG.is_match(&bare(name))
}

/// The style a font stands for; nothing when its name does not tell.
#[must_use]
pub fn of_font(name: &str) -> Option<Style> {
    let n = bare(name);
    if let Some((_, s)) = NAMES.iter().find(|(r, _)| r.is_match(&n)) {
        return Some(*s);
    }
    ROMAN
        .is_match(&n)
        .then(|| match (HEAVY.is_match(&n), SLANTED.is_match(&n)) {
            (false, false) => Upright,
            (false, true) => Italic,
            (true, false) => Bold,
            (true, true) => BoldItalic,
        })
}

/// The style of one character of a font with several alphabets. Told are only the letters whose
/// shape its table leaves no doubt of. Not the small Greek ones: they are upright there, and LaTeX
/// has them slanted. Nor letters under a plain name: in older versions `A` is a Fraktur letter.
fn in_mixed(font: &str, c: char) -> Option<Style> {
    let bold = font.starts_with("txb");
    let upright = if bold { Bold } else { Upright };
    if c == 'ℏ' {
        return Some(upright);
    }
    if font.ends_with("sym") {
        return (c.is_ascii_uppercase() && !bold).then_some(Double);
    }
    let name = plain(&c.to_string());
    let mut letters = name.chars();
    match (letters.next()?, letters.next()) {
        ('Γ' | 'Δ' | 'Θ' | 'Λ' | 'Ξ' | 'Π' | 'Σ' | 'Υ' | 'Φ' | 'Ψ' | 'Ω' | '∇', None) => {
            Some(upright)
        }
        (d, None) if d.is_ascii_alphabetic() => of_char(c),
        _ => None,
    }
}

/// The style of a printed character: by itself, or by its font.
fn of_print(c: char, font: &str) -> Option<Style> {
    let n = bare(font);
    if MIXED.is_match(&n) {
        return in_mixed(&n, c);
    }
    of_char(c).or_else(|| of_font(font))
}

/// A math letter of Unicode carries its style itself.
fn of_char(c: char) -> Option<Style> {
    Some(match c {
        '\u{1d400}'..='\u{1d433}' | '\u{1d6a8}'..='\u{1d6e1}' | '\u{1d7ca}'..='\u{1d7d7}' => Bold,
        '\u{1d434}'..='\u{1d467}' | '\u{1d6a4}'..='\u{1d6a5}' | '\u{1d6e2}'..='\u{1d71b}' => Italic,
        '\u{1d468}'..='\u{1d49b}' | '\u{1d71c}'..='\u{1d755}' => BoldItalic,
        '\u{1d49c}'..='\u{1d4cf}' | 'ℬ' | 'ℰ' | 'ℱ' | 'ℋ' | 'ℐ' | 'ℒ' | 'ℳ' | 'ℛ' | '℘' => {
            Calligraphic
        }
        '\u{1d4d0}'..='\u{1d503}' => BoldCalligraphic,
        '\u{1d504}'..='\u{1d537}' | 'ℭ' | 'ℌ' | 'ℑ' | 'ℜ' | 'ℨ' => Fraktur,
        '\u{1d56c}'..='\u{1d59f}' => BoldFraktur,
        '\u{1d538}'..='\u{1d56b}'
        | '\u{1d7d8}'..='\u{1d7e1}'
        | 'ℂ'
        | 'ℍ'
        | 'ℕ'
        | 'ℙ'
        | 'ℚ'
        | 'ℝ'
        | 'ℤ' => Double,
        '\u{1d5a0}'..='\u{1d66f}' | '\u{1d756}'..='\u{1d7c9}' | '\u{1d7e2}'..='\u{1d7f5}' => Sans,
        '\u{1d670}'..='\u{1d6a3}' | '\u{1d7f6}'..='\u{1d7ff}' => Mono,
        _ => return None,
    })
}

/// Letters of one style only.
const ONLY: &str = "ℓℏℵℶℷℸð℘ıȷ";

/// The style as far as it can differ for this letter.
fn kind(c: char, s: Option<Style>, ours: bool) -> Style {
    let Some(s) = s else {
        return Unknown;
    };
    if matches!(s, Calligraphic | BoldCalligraphic | Script | Double)
        && !(c.is_ascii_uppercase() || (s == Double && matches!(c, '1' | 'k')))
    {
        // The other signs of these fonts.
        return if c.is_alphabetic() { Italic } else { Upright };
    }
    if c == '∂' {
        return if s.is_bold() { Bold } else { Italic };
    }
    if matches!(c, 'α'..='ω' | 'ϵ' | 'ϕ' | 'ϑ' | 'ϱ' | 'ϖ') {
        // A small Greek letter: slanted, or bold and slanted.
        return match s {
            Bold if ours => Bold,
            Bold | BoldItalic => BoldItalic,
            _ => Italic,
        };
    }
    s
}

fn put(out: &mut Styles, c: char, s: Option<Style>, script: Style, ours: bool) {
    if ONLY.contains(c) {
        let k = match s {
            None => Unknown,
            Some(s) if s.is_bold() => Bold,
            Some(_) => Own,
        };
        out.entry(c).or_default().push(k);
        return;
    }
    // Small letters of these alphabets are printed under their own names only.
    let own_name = !c.is_ascii()
        && plain(&c.to_string())
            .chars()
            .all(|d| d.is_ascii_lowercase());
    let small = matches!(s, Some(Double | Calligraphic | BoldCalligraphic));
    let s = s.filter(|_| ours || !small || !own_name || matches!(c, '𝕜'));
    for d in plain(&c.to_string()).chars() {
        if d == '∇' {
            out.entry(d).or_default().push(match s {
                None => Unknown,
                Some(s) if s.is_bold() => Bold,
                Some(_) => Upright,
            });
        } else if d.is_alphanumeric() || d == '∂' {
            let s = if s == Some(Calligraphic) {
                Some(script)
            } else {
                s
            };
            out.entry(d).or_default().push(kind(d, s, ours));
        }
    }
}

/// For every letter the styles it stands in, in the order of the text.
pub type Styles = BTreeMap<char, Vec<Style>>;

/// The styles the letters are printed in: characters with their fonts.
#[must_use]
pub fn printed<'a>(chars: impl IntoIterator<Item = (char, &'a str)>) -> Styles {
    let mut out = Styles::new();
    for (c, f) in chars {
        if !BIG.is_match(&bare(f)) {
            put(&mut out, c, of_print(c, f), Calligraphic, false);
        }
    }
    out
}

/// The styles in our LaTeX. `MathML` names both script alphabets alike, so the LaTeX tells which
/// one it is.
#[must_use]
pub fn ours(m: &Node, latex: &str) -> Styles {
    static CAL: LazyLock<Regex> = LazyLock::new(|| re(r"\\(mathcal|cal)([^a-zA-Z]|$)"));
    let script = match (latex.contains("\\mathscr"), CAL.is_match(latex)) {
        (true, true) => Unknown,
        (true, false) => Script,
        (false, _) => Calligraphic,
    };
    let mut out = Styles::new();
    m.each(&mut |n| {
        let x = n.text.trim();
        if !n.holds_signs() || x.is_empty() {
            return;
        }
        let v = match n.attr("mathvariant") {
            Some("normal") => Upright,
            Some("italic") => Italic,
            Some("bold") => Bold,
            Some("bold-italic") => BoldItalic,
            Some("script") => Calligraphic,
            Some("bold-script") => BoldCalligraphic,
            Some("double-struck") => Double,
            Some("fraktur") => Fraktur,
            Some("bold-fraktur") => BoldFraktur,
            Some("sans-serif" | "sans-serif-italic") => Sans,
            Some("bold-sans-serif") => BoldSans,
            Some("monospace") => Mono,
            _ if n.tag == "mi" && x.chars().count() == 1 => Italic,
            _ => Upright,
        };
        for c in n.text.chars() {
            put(&mut out, c, of_char(c).or(Some(v)), script, true);
        }
    });
    out
}

/// Whether a letter stands in another style than the printed one. A printed letter in a font that
/// is not known says nothing and is left out: bold and plain are not told apart there. Where it is
/// our LaTeX that does not tell (both script alphabets at once), nothing is proven.
#[must_use]
pub fn off(print: &Styles, ours: &Styles) -> bool {
    let none = Vec::new();
    let letters: BTreeSet<char> = print.keys().chain(ours.keys()).copied().collect();
    letters.into_iter().any(|c| {
        let a = print.get(&c).unwrap_or(&none);
        let b = ours.get(&c).unwrap_or(&none);
        if a.contains(&Unknown) {
            a.len() == b.len() && a.iter().zip(b).any(|(a, b)| *a != Unknown && a != b)
        } else {
            b.contains(&Unknown) || a != b
        }
    })
}

/// Letters of which the PDF holds the other shape (ε and ϵ, θ and ϑ …).
#[must_use]
pub fn shapes_off(chars: &str, shown: &str) -> bool {
    let f = |s: &str| -> Bag {
        count(
            s.chars()
                .map(|c| match c {
                    '∗' => '*',
                    '∊' => 'ϵ',
                    c => c,
                })
                .filter(|c| "εϵθϑρϱπϖσςκϰ*⋆".contains(*c)),
        )
    };
    f(chars) != f(shown)
}

/// The same LaTeX with one letter in its other shape, for letters whose shape the PDF does not
/// tell for sure.
#[must_use]
pub fn twins(latex: &str, chars: &[(char, &str)]) -> Vec<String> {
    let sure = chars
        .iter()
        .filter(|c| matches!(c.0, 'ε' | 'ϵ'))
        .all(|c| bare(c.1).starts_with("cm"));
    let mut pairs = vec![("\\phi", "\\varphi")];
    if !sure {
        pairs.push(("\\epsilon", "\\varepsilon"));
    }
    let mut out = Vec::new();
    for (a, b) in pairs {
        for (at, _) in latex.match_indices('\\') {
            for (this, other) in [(a, b), (b, a)] {
                if let Some(rest) = latex[at..].strip_prefix(this)
                    && !rest.starts_with(|c: char| c.is_ascii_alphabetic())
                {
                    out.push(format!("{}{other}{rest}", &latex[..at]));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_tells_its_style_or_nothing() {
        for (name, style) in [
            ("CMMI10", Some(Italic)),
            ("ABCDEF+CMR7", Some(Upright)),
            ("CMSY10", Some(Calligraphic)),
            ("RSFS10", Some(Script)),
            ("MSBM10", Some(Double)),
            ("CMMIB10", Some(BoldItalic)),
            ("NimbusRomNo9L-Medi", Some(Bold)),
            ("NimbusRomNo9L-MediItal", Some(BoldItalic)),
            ("TimesNewRomanPS-ItalicMT", Some(Italic)),
            ("STIXTwoMedium", Some(Upright)),
            ("Foo", None),
        ] {
            assert_eq!(of_font(name), style, "{name}");
        }
    }

    #[test]
    fn the_fonts_of_newtx_are_known_by_name_or_by_character() {
        for (name, style) in [
            ("ABCDEF+rntxmi7", Some(Italic)),
            ("rntxbmi", Some(BoldItalic)),
            ("NewTXMI5", Some(Italic)),
            ("NewTXBMI", Some(BoldItalic)),
            ("txsys", Some(Calligraphic)),
            ("txbsys", Some(BoldCalligraphic)),
            ("txbsy7", Some(BoldCalligraphic)),
            // These hold several alphabets: the name says nothing.
            ("txmiaX", None),
            ("txmia", None),
            ("txbmiaX", None),
            ("txsym", None),
        ] {
            assert_eq!(of_font(name), style, "{name}");
        }
        for (c, font, style) in [
            ('Δ', "ABCDEF+txmiaX", Upright),
            ('Σ', "txmia7", Upright),
            ('𝚫', "txbmiaX", Bold),
            ('𝔄', "txmiaX", Fraktur),
            ('ℝ', "txmiaX", Double),
            ('𝑤', "txmiaX", Italic),
            ('ℝ', "txmiaSTbb", Double),
            ('R', "txsym", Double),
            // Upright small letters, an upright ∂, and names that may be another alphabet.
            ('α', "txmiaX", Unknown),
            ('𝛂', "txbmiaX", Unknown),
            ('∂', "txmiaX", Unknown),
            ('A', "txmia", Unknown),
            ('k', "txsym", Unknown),
            ('R', "txbsym", Unknown),
            // A small blackboard letter is no slanted one.
            ('𝕒', "txmiaX", Unknown),
        ] {
            let got = printed([(c, font)]);
            assert_eq!(got.into_values().next(), Some(vec![style]), "{c} {font}");
        }
        // Signs have no style, whatever font they are from.
        assert!(printed([('=', "txmiaX"), ('+', "Foo")]).is_empty());
        assert!(tall("txbexs") && tall("ntxexmods") && !tall("txmiaX"));
    }

    #[test]
    fn a_letter_of_an_unknown_font_is_left_out() {
        let of = |v: &[Style]| Styles::from([('a', v.to_vec())]);
        assert!(!off(&of(&[Unknown]), &of(&[Bold])));
        assert!(!off(&of(&[Unknown, Bold]), &of(&[Italic, Bold])));
        assert!(off(&of(&[Unknown, Bold]), &of(&[Italic, Italic])));
        assert!(off(&of(&[Italic]), &of(&[Bold])));
        // Our own LaTeX leaves it open: not proven.
        assert!(off(&of(&[Script]), &of(&[Unknown])));
    }

    #[test]
    fn both_shapes_of_a_letter_are_tried() {
        let t = twins(r"\phi+\varphi_{\phiX}", &[]);
        assert_eq!(t, [r"\varphi+\varphi_{\phiX}", r"\phi+\phi_{\phiX}"]);
    }
}
