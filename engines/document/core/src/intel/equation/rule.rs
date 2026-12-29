//! May a reading be called sure? Decided without a language model: the signs must be the PDF's own,
//! and every part must stand where the print has it.

use ep_types::PageRect;

use super::super::formula::Gray;
use super::levels;
use super::order;
use super::parts::{Look, changed_over, likeness, look, median, pair};
use super::pixels::trim;
use super::shape::loose;
use super::signs::{
    self, SMALL, Text, accents, accents_off, others, points, printed_accents, shown, small,
};
use super::style;
use super::tidy::{tidy, undot};
use super::tree::Node;

/// A formula as it is drawn.
#[derive(Clone, Debug)]
pub struct Drawn {
    /// Its signs and how they stand (`MathML`).
    pub signs: Node,
    /// Its picture, dark on white.
    pub picture: Gray,
}

/// Port: draws LaTeX, to compare it with the print. Nothing when it cannot be drawn.
pub trait Drawer {
    /// The signs of the formula alone.
    fn signs(&self, latex: &str) -> Option<Node>;
    /// The signs and the picture.
    fn draw(&self, latex: &str) -> Option<Drawn>;
}

/// A character of the formula, as the PDF holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Printed {
    /// The character.
    pub sign: char,
    /// Its font size.
    pub size: f32,
    /// The name of its font.
    pub font: String,
    /// Its box on the page.
    pub rect: Option<PageRect>,
}

/// Why a reading is not sure; [`Why::Same`] when it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Why {
    /// Signs and picture agree: the reading is sure.
    Same,
    /// The page has no text of its own (a scan).
    NoText,
    /// The LaTeX cannot be drawn.
    NotDrawable,
    /// Too few characters, or too many others, to tell.
    NoMeasure,
    /// Not as many points.
    Points,
    /// Letters, digits or common signs differ.
    Letters,
    /// Accents, or signs on another level.
    Places,
    /// Rarer signs differ.
    OtherSigns,
    /// Commas, bars, arrows differ.
    SmallSigns,
    /// Bold, script, italic … differ.
    Styles,
    /// The other shape of a letter (ε and ϵ).
    Shapes,
    /// A part of the picture has no partner.
    Partner,
    /// A part stands elsewhere.
    Elsewhere,
    /// A part looks different.
    Looks,
    /// Two signs are in each other's place (2/3 and 3/2 hold the same signs).
    ChangedOver,
    /// A letter may have its other shape.
    Twin,
}

/// What the rule says of a reading.
#[derive(Clone, Debug)]
pub struct Verdict {
    /// The LaTeX, tidied (drawn the same).
    pub latex: String,
    /// Sure, or why not.
    pub why: Why,
    /// How it is drawn, when it can be.
    pub drawn: Option<Drawn>,
}

impl Verdict {
    /// Whether the reading is sure.
    #[must_use]
    pub fn sure(&self) -> bool {
        self.why == Why::Same
    }
}

/// The printed formula: its picture and what the PDF holds of it.
pub struct Print {
    /// The picture, without the equation number.
    pub picture: Gray,
    /// The characters, without spaces and without the number; none for a scan.
    pub chars: Vec<Printed>,
    /// The characters as text.
    pub text: String,
    pub(super) signs: Text,
    pub(super) levels: Option<levels::Levels>,
    styles: style::Styles,
    order: Vec<char>,
    pub(super) look: Look,
    /// Where the characters stand in the picture, without the pieces of tall signs.
    pub(super) boxes: Vec<(char, [f32; 4])>,
}

impl Print {
    /// Take the print apart, once for all readings of it.
    #[must_use]
    pub fn new(picture: Gray, chars: Vec<Printed>) -> Self {
        let text: String = chars.iter().map(|c| c.sign).collect();
        let sized: Vec<(char, f32)> = chars.iter().map(|c| (c.sign, c.size)).collect();
        Self {
            look: look(&picture),
            boxes: Vec::new(),
            signs: Text::new(&text),
            levels: levels::printed(&sized),
            styles: style::printed(chars.iter().map(|c| (c.sign, c.font.as_str()))),
            order: order::printed(&chars),
            picture,
            chars,
            text,
        }
    }

    /// Say where the characters stand: `place` gives the box of the page in points of the picture.
    #[must_use]
    pub fn placed(mut self, place: impl Fn(&PageRect) -> [f32; 4]) -> Self {
        self.boxes = self
            .chars
            .iter()
            .filter(|c| c.sign == '√' || !style::tall(&c.font))
            .filter_map(|c| Some((c.sign, place(c.rect.as_ref()?))))
            .collect();
        self
    }

    /// How far the signs of a drawing are from those of the PDF: letters, accents and levels.
    #[must_use]
    pub fn far(&self, m: &Node) -> i32 {
        self.signs.far(m)
            + accents_off(&accents(m), &printed_accents(&self.text))
            + levels::far(self.levels.as_ref(), &levels::ours(m))
    }

    /// Whether the characters of the PDF are a measure for this drawing.
    #[must_use]
    pub fn good(&self, m: &Node) -> bool {
        self.signs.good(m)
    }

    /// How alike the print and a drawing are, part by part, 0 to 1.
    #[must_use]
    pub fn alike(&self, picture: &Gray) -> f64 {
        let q = look(&trim(picture, 6));
        #[allow(clippy::cast_precision_loss)] // a few hundred parts
        let n = self.look.parts.len().max(q.parts.len()).max(1) as f64;
        likeness(&self.look, &q) / n
    }
}

fn hundredths(v: f64) -> f64 {
    (v * 100.0).round_ties_even() / 100.0
}

/// Two parts may fit each other's place a little better by chance: letters of two fonts differ.
/// Measured on made-up equations: at most 0.13 for right LaTeX, 0.40 and more for exchanged signs.
const CHANGED: f64 = 0.25;

/// Judge one reading.
#[must_use]
pub fn judge(print: &Print, latex: &str, by: &dyn Drawer) -> Verdict {
    let no = |why| Verdict {
        latex: latex.to_string(),
        why,
        drawn: None,
    };
    if latex.trim().is_empty() || by.signs(latex).is_none() {
        return no(if print.chars.is_empty() {
            Why::NoText
        } else {
            Why::NotDrawable
        });
    }
    let mut now = tidy(latex, by);
    let Some(mut drawn) = by.draw(&now) else {
        return no(Why::NotDrawable);
    };
    let plain = undot(&now, &drawn, &print.signs, &print.text, by);
    if plain != now
        && let Some(d) = by.draw(&plain)
    {
        now = plain;
        drawn = d;
    }
    let why = why(print, &now, &drawn, by);
    Verdict {
        latex: now,
        why,
        drawn: Some(drawn),
    }
}

fn why(print: &Print, latex: &str, drawn: &Drawn, by: &dyn Drawer) -> Why {
    if print.chars.is_empty() {
        return Why::NoText;
    }
    signs_differ(print, &drawn.signs)
        .or_else(|| styles_differ(print, latex, &drawn.signs))
        .or_else(|| picture_differs(print, latex, drawn, by))
        .unwrap_or(Why::Same)
}

/// The signs, their order and their levels against the PDF.
pub(super) fn signs_differ(print: &Print, m: &Node) -> Option<Why> {
    if !print.signs.good(m) {
        return Some(Why::NoMeasure);
    }
    let ours = shown(m);
    if points(&print.text) != points(&ours) {
        return Some(Why::Points);
    }
    let (missing, extra) = print.signs.diff(m);
    // Tall signs come in odd pieces; the picture decides them.
    if !missing.is_empty() || extra.keys().any(|c| !"()∫ΣΠ".contains(*c)) {
        return Some(Why::Letters);
    }
    // One bracket too many is no odd piece: it is ink from beside the formula.
    let count = |c| ours.matches(c).count();
    if !extra.is_empty() && count('(') != count(')') {
        return Some(Why::Letters);
    }
    if accents_off(&accents(m), &printed_accents(&print.text)) > 0
        || levels::far(print.levels.as_ref(), &levels::ours(m)) > 0
    {
        return Some(Why::Places);
    }
    if order::off(&print.order, m) {
        return Some(Why::ChangedOver);
    }
    let mut roots = 0;
    m.each(&mut |n| roots += usize::from(n.tag == "msqrt" || n.tag == "mroot"));
    if others(&print.text) != others(&(ours.clone() + &"√".repeat(roots))) {
        return Some(Why::OtherSigns);
    }
    let (a, b) = (small(&print.text), small(&ours));
    if SMALL
        .chars()
        .filter(|c| *c != '|')
        .any(|c| a.get(&c) != b.get(&c))
    {
        return Some(Why::SmallSigns);
    }
    None
}

/// The styles and shapes of the letters against the PDF.
fn styles_differ(print: &Print, latex: &str, m: &Node) -> Option<Why> {
    if style::off(&print.styles, &style::ours(m, latex)) {
        return Some(Why::Styles);
    }
    style::shapes_off(&print.text, &shown(m)).then_some(Why::Shapes)
}

/// The parts of the drawing against the parts of the print.
fn picture_differs(print: &Print, latex: &str, drawn: &Drawn, by: &dyn Drawer) -> Option<Why> {
    let (p, q) = (&print.look, look(&trim(&drawn.picture, 6)));
    let (pairs, left) = pair(p, &q);
    let same: Vec<(usize, usize, f64)> = pairs
        .iter()
        .enumerate()
        .filter_map(|(i, x)| x.map(|(j, s)| (i, j, s)))
        .collect();
    if same.len() < pairs.len()
        || left > 0
        || same
            .iter()
            .any(|(i, j, _)| p.parts[*i].pieces != q.parts[*j].pieces)
    {
        return Some(Why::Partner);
    }
    if same.len() > 3 {
        let middle = |b: [i32; 4], letter: f64| f64::from(b[1] + b[3]) / 2.0 / letter;
        let d: Vec<f64> = same
            .iter()
            .map(|(i, j, _)| {
                middle(p.parts[*i].rect, p.letter) - middle(q.parts[*j].rect, q.letter)
            })
            .collect();
        let common = median(&d);
        let most = d.iter().map(|x| (x - common).abs()).fold(0.0, f64::max);
        if hundredths(most) >= 0.3 {
            return Some(Why::Elsewhere);
        }
    }
    let least = same.iter().map(|x| x.2).fold(f64::INFINITY, f64::min);
    if same.is_empty() || hundredths(least) < 0.4 {
        return Some(Why::Looks);
    }
    let pairs: Vec<(usize, usize)> = same.iter().map(|x| (x.0, x.1)).collect();
    if changed_over(p, &q, &pairs) > CHANGED {
        return Some(Why::ChangedOver);
    }
    let fonts: Vec<(char, &str)> = print
        .chars
        .iter()
        .map(|c| (c.sign, c.font.as_str()))
        .collect();
    let twins = style::twins(latex, &fonts);
    if twins.is_empty() {
        return None;
    }
    let ours = likeness(p, &q);
    let best = twins
        .iter()
        .filter_map(|t| by.draw(t))
        .map(|d| likeness(p, &look(&trim(&d.picture, 6))))
        .fold(f64::NEG_INFINITY, f64::max);
    // A twin that could not be drawn leaves the question open.
    (best == f64::NEG_INFINITY || hundredths(ours - best) < 0.05).then_some(Why::Twin)
}

/// Whether two drawings are the same formula.
#[must_use]
pub fn same_formula(a: &Node, b: &Node) -> bool {
    loose(a) == loose(b)
}

/// The number of counted signs in a drawing.
#[must_use]
pub fn length(m: &Node) -> i32 {
    signs::total(&signs::bag(&shown(m)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Knows a few formulas; the picture has one bar per sign.
    struct Few;
    impl Drawer for Few {
        fn signs(&self, latex: &str) -> Option<Node> {
            let row = |s: &str| {
                let k: String = s
                    .split_whitespace()
                    .map(|c| match c.strip_prefix("\\mathcal") {
                        Some(c) => format!("<mi mathvariant=\"script\">{c}</mi>"),
                        // As KaTeX has it: Greek capitals are upright.
                        None if c == "Δ" => format!("<mi mathvariant=\"normal\">{c}</mi>"),
                        None if c.chars().all(char::is_alphabetic) => format!("<mi>{c}</mi>"),
                        None => format!("<mo>{c}</mo>"),
                    })
                    .collect();
                super::super::tree::read(&format!("<math><mrow>{k}</mrow></math>"))
            };
            (!latex.contains("\\bad")).then(|| row(latex)).flatten()
        }
        fn draw(&self, latex: &str) -> Option<Drawn> {
            Some(Drawn {
                signs: self.signs(latex)?,
                picture: bars(latex.split_whitespace().count()),
            })
        }
    }

    fn bars(n: usize) -> Gray {
        let w = 20 * n + 10;
        let mut data = vec![255u8; w * 40];
        for y in 8..32 {
            for i in 0..n {
                data[y * w + 10 + 20 * i..y * w + 20 + 20 * i].fill(0);
            }
        }
        Gray {
            width: u32::try_from(w).unwrap_or(0),
            height: 40,
            data,
        }
    }

    fn print(text: &str, font: &str) -> Print {
        let chars = text
            .chars()
            .map(|sign| Printed {
                sign,
                size: 10.0,
                font: font.into(),
                rect: None,
            })
            .collect::<Vec<_>>();
        Print::new(bars(chars.len()), chars)
    }

    #[test]
    fn only_the_same_signs_in_the_same_picture_are_sure() {
        let p = print("abcdefgh", "CMMI10");
        assert_eq!(judge(&p, "a b c d e f g h", &Few).why, Why::Same);
        assert_eq!(judge(&p, "a b c d e f g k", &Few).why, Why::Letters);
        assert_eq!(judge(&p, "\\bad", &Few).why, Why::NotDrawable);
        let mut wider = print("abcdefgh", "CMMI10");
        wider.look = look(&bars(9));
        assert_eq!(judge(&wider, "a b c d e f g h", &Few).why, Why::Partner);
    }

    #[test]
    fn short_formulas_need_every_sign() {
        let p = print("abc", "CMMI10");
        assert_eq!(judge(&p, "a b c", &Few).why, Why::Same);
        assert_eq!(judge(&p, "a b", &Few).why, Why::NoMeasure);
        let two = print("ab", "CMMI10");
        assert_eq!(judge(&two, "a b", &Few).why, Why::NoMeasure);
    }

    #[test]
    fn a_bracket_too_many_is_ink_from_beside() {
        let p = print("abcdefgh", "CMMI10");
        assert_eq!(judge(&p, "a b c d e f g h (", &Few).why, Why::Letters);
        // Tall brackets may be missing among the characters: the picture decides.
        assert_ne!(judge(&p, "( a b c d e f g h )", &Few).why, Why::Letters);
    }

    #[test]
    fn an_equation_in_the_fonts_of_newtx_can_be_sure() {
        let of = |font_of_delta: &str| {
            let sign = |sign, font: &str| Printed {
                sign,
                size: 10.0,
                font: font.into(),
                rect: None,
            };
            let chars = vec![
                sign('Δ', font_of_delta),
                sign('𝑞', "ABCDEF+NewTXMI"),
                sign('=', "ABCDEF+txmiaX"),
                sign('∑', "ABCDEF+txexs"),
                // Its other shape; no sign of its own.
                sign('\u{fe01}', "ABCDEF+txexs"),
                sign('𝑘', "ABCDEF+NewTXMI"),
                sign('𝑥', "ABCDEF+NewTXMI"),
                sign('𝑏', "ABCDEF+NewTXMI"),
            ];
            judge(&Print::new(bars(7), chars), "Δ q = ∑ k x b", &Few).why
        };
        assert_eq!(of("ABCDEF+txmiaX"), Why::Same);
        // An upright letter is not taken for a slanted one; a font nobody knows says nothing.
        assert_eq!(of("ABCDEF+NewTXMI"), Why::Styles);
        assert_eq!(of("ABCDEF+txmiaY"), Why::Same);
    }

    #[test]
    fn a_scan_is_never_sure_and_an_unknown_font_may_be() {
        let scan = Print::new(bars(8), Vec::new());
        assert_eq!(judge(&scan, "a b c d e f g h", &Few).why, Why::NoText);
        let p = print("abcdefgh", "T3Font_1");
        assert_eq!(judge(&p, "a b c d e f g h", &Few).why, Why::Same);
        // The other checks stay.
        assert_eq!(judge(&p, "a b c d e f h g", &Few).why, Why::ChangedOver);
        assert_eq!(judge(&p, "a b c d e f g k", &Few).why, Why::Letters);
    }
}
