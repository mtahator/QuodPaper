//! *Likely right*: a model saw no difference, and the characters of the PDF agree (ADR-019). Less
//! than a proof, more than a word of the model. Measured on made-up equations with one fault each:
//! asked alone, the comparison let 10 of 56 faults of structure pass, the correction 4, both 2; what
//! is checked here without a model is against those two.

use std::sync::LazyLock;

use regex::Regex;

use super::super::formula::Gray;
use super::super::resize::{Filter, resize};
use super::correct::{Part, Seer, looked_again};
use super::levels;
use super::order;
use super::parts::{Look, look};
use super::pixels::trim;
use super::rule::{Drawer, Print, signs_differ};
use super::tree::Node;

const QUESTION: &str = r#"You compare two pictures of one formula. A is printed in a paper. B is drawn from LaTeX that a program read from A, so B may hold a small mistake, or none.
Go from left to right, sign by sign. Look for: a letter, digit or sign that is another one, missing or extra; plus and minus; an index or exponent that is missing, another, or on the other level; an accent, bar or prime that is missing; how far a root reaches; what stands above and below a fraction line.
No difference: font, slant, weight, size, spacing, line thickness.
A stands above B in one picture, at the same size.
Judge what you see, not what the formula should be. Answer only with JSON: {"differences": ["A has ..., B has ..."], "same": true or false}"#;

/// Whether the characters of the PDF agree with a drawing: signs, their order, levels and accents,
/// and what stands under each root. Free, and asked before the model.
#[must_use]
pub fn agrees(print: &Print, drawn: &Node) -> bool {
    let sizes: Vec<_> = print.chars.iter().map(|c| (c.sign, c.size)).collect();
    !print.chars.is_empty()
        && levels::far(levels::printed_short(&sizes).as_ref(), &levels::ours(drawn)) == 0
        && signs_differ(print, drawn).is_none()
        && under_roots(drawn).is_some_and(|ours| {
            ours.is_empty() || printed_roots(&print.look, &print.boxes) == Some(ours)
        })
}

fn sorted(mut v: Vec<char>) -> Vec<char> {
    v.sort_unstable();
    v
}

/// The letters and digits under each root of a drawing.
fn under_roots(m: &Node) -> Option<Vec<Vec<char>>> {
    let mut out = Vec::new();
    let mut whole = true;
    m.each(&mut |n| match n.tag.as_str() {
        "msqrt" => out.push(sorted(
            n.kids.iter().flat_map(|k| order::ours(k, false)).collect(),
        )),
        "mroot" => match n.kids.first() {
            Some(k) => out.push(sorted(order::ours(k, false))),
            None => whole = false,
        },
        _ => {}
    });
    out.sort();
    whole.then_some(out)
}

/// The same of the print: the line of a root hangs together with its sign, so the box of that ink
/// tells how far the root reaches. Nothing when the line of a root is not found.
fn printed_roots(p: &Look, boxes: &[(char, [f32; 4])]) -> Option<Vec<Vec<char>>> {
    let middle = |b: &[f32; 4]| {
        (
            f64::from(f32::midpoint(b[0], b[2])),
            f64::from(f32::midpoint(b[1], b[3])),
        )
    };
    let holds = |r: &[f64; 4], (x, y): (f64, f64)| x > r[0] && x < r[2] && y > r[1] && y < r[3];
    let mut out = Vec::new();
    for (_, sign) in boxes.iter().filter(|b| b.0 == '√') {
        let end = f64::from(sign[2]);
        let ink = p
            .parts
            .iter()
            .map(|part| part.rect.map(f64::from))
            .filter(|r| holds(r, middle(sign)) && r[2] > end + 0.3 * p.letter)
            .min_by(|a, b| (a[2] - a[0]).total_cmp(&(b[2] - b[0])))?;
        let under = [end - 0.2 * p.letter, ink[1], ink[2], ink[3]];
        out.push(sorted(
            boxes
                .iter()
                .filter(|b| holds(&under, middle(&b.1)))
                .flat_map(|b| order::letters(&b.0.to_string()))
                .collect(),
        ));
    }
    out.sort();
    Some(out)
}

/// Whether a reading earns the mark. What is free comes first; then the look for differences, when
/// the last one was not at this LaTeX (`same`); then a question of its own, whole against whole.
///
/// # Errors
/// The model could not be asked.
pub fn earned(
    print: &Print,
    latex: &str,
    same: bool,
    by: &(dyn Drawer + Sync),
    seer: &dyn Seer,
) -> Result<bool, String> {
    let Some(drawn) = by.draw(latex) else {
        return Ok(false);
    };
    Ok(agrees(print, &drawn.signs)
        && (same || looked_again(print, latex, by, seer)?)
        && seen_the_same(print, &drawn.picture, seer)?)
}

/// Show the model page and drawing in one picture and ask whether they are the same.
///
/// # Errors
/// The model could not be asked.
fn seen_the_same(print: &Print, drawn: &Gray, seer: &dyn Seer) -> Result<bool, String> {
    let picture = Part::Picture(one_above_the_other(&print.picture, drawn));
    Ok(says_same(&seer.ask(QUESTION, &[picture])?))
}

fn re(r: &str) -> Regex {
    Regex::new(r).unwrap_or_else(|_| unreachable!())
}

/// Only a clear yes with nothing named counts.
fn says_same(said: &str) -> bool {
    static SAME: LazyLock<Regex> = LazyLock::new(|| re(r#""same"\s*:\s*(\w+)"#));
    static NAMED: LazyLock<Regex> = LazyLock::new(|| re(r#""differences"\s*:\s*(\[\s*\])?"#));
    let same: Vec<_> = SAME.captures_iter(said).map(|c| c[1].to_owned()).collect();
    same == ["true"] && NAMED.captures_iter(said).all(|c| c.get(1).is_some())
}

/// Height of an ordinary letter in the picture that is sent.
const LETTER: f64 = 44.0;
/// Widest picture that is sent.
const WIDE: f64 = 2000.0;
/// Room of a label above its formula.
const LABEL: usize = 38;

/// The whole formula at one size, never sign by sign: the page above our drawing, with their names.
fn one_above_the_other(print: &Gray, drawn: &Gray) -> Gray {
    let (above, below) = (trim(print, 0), trim(drawn, 0));
    let area = |g: &Gray| f64::from(g.width.max(1)) * f64::from(g.height.max(1));
    let by = (LETTER / look(&above).letter).min(WIDE / f64::from(above.width.max(1)));
    let same = (area(&above) / area(&below)).sqrt() * by;
    let rows = [
        ("A (page)", sized(&above, by)),
        ("B (ours)", sized(&below, same)),
    ];
    let width = rows
        .iter()
        .map(|r| r.1.width as usize)
        .max()
        .unwrap_or(0)
        .max(150)
        + 24;
    let mut data = vec![255u8; width * 10];
    for (name, g) in &rows {
        let from = data.len();
        let (gw, gh) = (g.width as usize, g.height as usize);
        data.resize(from + width * (LABEL + gh + 22), 255);
        write(&mut data[from..], width, name);
        for y in 0..gh {
            let to = from + (LABEL + y) * width + 12;
            data[to..to + gw].copy_from_slice(&g.data[y * gw..(y + 1) * gw]);
        }
    }
    Gray {
        width: u32::try_from(width).unwrap_or(0),
        height: u32::try_from(data.len() / width).unwrap_or(0),
        data,
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // positive, bounded
fn sized(g: &Gray, k: f64) -> Gray {
    let of = |v: u32| ((f64::from(v) * k).round() as u32).max(1);
    resize(g, of(g.width), of(g.height), Filter::Lanczos)
}

/// The letters of the two labels, five points wide, one number for a row.
const LETTERS: [(char, [u8; 9]); 12] = [
    ('A', [14, 17, 17, 31, 17, 17, 17, 0, 0]),
    ('B', [30, 17, 17, 30, 17, 17, 30, 0, 0]),
    ('(', [2, 4, 8, 8, 8, 4, 2, 0, 0]),
    (')', [8, 4, 2, 2, 2, 4, 8, 0, 0]),
    ('p', [0, 0, 30, 17, 17, 17, 30, 16, 16]),
    ('a', [0, 0, 14, 1, 15, 17, 15, 0, 0]),
    ('g', [0, 0, 15, 17, 17, 17, 15, 1, 14]),
    ('e', [0, 0, 14, 17, 31, 16, 14, 0, 0]),
    ('o', [0, 0, 14, 17, 17, 17, 14, 0, 0]),
    ('u', [0, 0, 17, 17, 17, 17, 15, 0, 0]),
    ('r', [0, 0, 22, 25, 16, 16, 16, 0, 0]),
    ('s', [0, 0, 15, 16, 14, 1, 30, 0, 0]),
];

fn write(to: &mut [u8], width: usize, name: &str) {
    const DOT: usize = 2;
    for (i, c) in name.chars().enumerate() {
        let Some((_, rows)) = LETTERS.iter().find(|l| l.0 == c) else {
            continue;
        };
        for (y, row) in rows.iter().enumerate() {
            for x in (0..5).filter(|x| row & (16 >> x) != 0) {
                for dy in 0..DOT {
                    let at = (8 + y * DOT + dy) * width + 14 + i * 6 * DOT + x * DOT;
                    to[at..at + DOT].fill(110);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tree::read;
    use super::*;

    #[test]
    fn only_a_clear_yes_counts() {
        assert!(says_same(r#"{"differences": [], "same": true}"#));
        assert!(says_same("```json\n{\"same\": true}\n```"));
        for no in [
            r#"{"differences": [], "same": false}"#,
            r#"{"differences": ["A has +, B has -"], "same": true}"#,
            r#"{"differences": "none", "same": "true"}"#,
            "SAME",
            "",
        ] {
            assert!(!says_same(no), "{no}");
        }
    }

    fn filled(w: usize, h: usize, boxes: &[[usize; 4]]) -> Gray {
        let mut data = vec![255u8; w * h];
        for b in boxes {
            for y in b[1]..b[3] {
                data[y * w + b[0]..y * w + b[2]].fill(0);
            }
        }
        Gray {
            width: u32::try_from(w).unwrap(),
            height: u32::try_from(h).unwrap(),
            data,
        }
    }

    #[test]
    fn a_root_that_reaches_less_far_is_noticed() {
        // √ with a line over b and c, and x after it; or a line over all three.
        let print = |end: usize| {
            look(&filled(
                200,
                60,
                &[
                    [10, 8, 18, 44],
                    [10, 8, end, 11],
                    [30, 20, 45, 44],
                    [60, 20, 75, 44],
                    [100, 20, 115, 44],
                ],
            ))
        };
        let boxes = [
            ('√', [8.0, 8.0, 18.0, 44.0]),
            ('b', [30.0, 20.0, 45.0, 44.0]),
            ('c', [60.0, 20.0, 75.0, 44.0]),
            ('x', [100.0, 20.0, 115.0, 44.0]),
        ];
        let ours = |s: &str| under_roots(&read(s).unwrap());
        let two = ours("<math><msqrt><mi>b</mi><mi>c</mi></msqrt><mi>x</mi></math>");
        let all = ours("<math><msqrt><mi>b</mi><mi>c</mi><mi>x</mi></msqrt></math>");
        assert_eq!(printed_roots(&print(80), &boxes), two);
        assert_eq!(printed_roots(&print(120), &boxes), all);
        assert_ne!(two, all);
        // A root whose line is not found says nothing.
        assert_eq!(printed_roots(&print(18), &boxes), None);
    }

    #[test]
    fn page_and_drawing_stand_in_one_picture_at_one_size() {
        let a = filled(
            300,
            80,
            &[[20, 20, 40, 60], [60, 20, 80, 60], [120, 20, 140, 60]],
        );
        let b = filled(
            150,
            40,
            &[[10, 10, 20, 30], [30, 10, 40, 30], [60, 10, 70, 30]],
        );
        let g = one_above_the_other(&a, &b);
        assert_eq!(g.data.len(), (g.width * g.height) as usize);
        let rows: Vec<usize> = g
            .data
            .chunks(g.width as usize)
            .map(|r| r.iter().filter(|v| **v < 60).count())
            .collect();
        let high = |from: usize, to: usize| rows[from..to].iter().filter(|n| **n > 20).count();
        let half = rows.len() / 2;
        assert!(high(0, half).abs_diff(high(half, rows.len())) <= 2);
    }
    /// e^i(kx) in print: the signs with their sizes.
    fn exponent() -> Print {
        let chars = [
            ('e', 10.0),
            ('i', 7.0),
            ('(', 10.0),
            ('k', 10.0),
            ('x', 10.0),
            (')', 10.0),
        ];
        let chars = chars.map(|(sign, size)| super::super::rule::Printed {
            sign,
            size,
            font: "CMMI10".into(),
            rect: None,
        });
        Print::new(filled(200, 60, &[[10, 20, 30, 44]]), chars.to_vec())
    }

    const SHORT: &str =
        "<math><msup><mi>e</mi><mi>i</mi></msup><mo>(</mo><mi>k</mi><mi>x</mi><mo>)</mo></math>";
    const LONG: &str = "<math><msup><mi>e</mi><mrow><mi>i</mi><mo>(</mo><mi>k</mi><mi>x</mi><mo>)</mo></mrow></msup></math>";

    #[test]
    fn an_exponent_that_reaches_too_far_is_noticed() {
        assert!(agrees(&exponent(), &read(SHORT).unwrap()));
        assert!(!agrees(&exponent(), &read(LONG).unwrap()));
        let none = Print::new(filled(200, 60, &[[10, 20, 30, 44]]), Vec::new());
        assert!(!agrees(&none, &read(SHORT).unwrap()), "no text layer");
    }

    #[test]
    fn what_is_free_comes_before_the_questions() {
        struct Draws;
        impl Drawer for Draws {
            fn signs(&self, latex: &str) -> Option<Node> {
                read(latex)
            }
            fn draw(&self, latex: &str) -> Option<super::super::rule::Drawn> {
                Some(super::super::rule::Drawn {
                    signs: read(latex)?,
                    picture: filled(200, 60, &[[10, 20, 30, 44]]),
                })
            }
        }
        struct Says(&'static str, std::sync::Mutex<usize>);
        impl Seer for Says {
            fn ask(&self, system: &str, _: &[Part]) -> Result<String, String> {
                *self.1.lock().unwrap() += 1;
                Ok(if system == QUESTION { self.0 } else { "SAME" }.into())
            }
        }
        let go = |latex: &str, same: bool, said: &'static str| {
            let seer = Says(said, std::sync::Mutex::new(0));
            let is = earned(&exponent(), latex, same, &Draws, &seer).unwrap();
            let asked = *seer.1.lock().unwrap();
            (is, asked)
        };
        let yes = r#"{"differences": [], "same": true}"#;
        assert_eq!(go(SHORT, true, yes), (true, 1));
        assert_eq!(go(SHORT, false, yes), (true, 2), "looked at once more");
        assert_eq!(go(LONG, false, yes), (false, 0), "nothing is asked");
        assert_eq!(go(SHORT, true, "They look the same."), (false, 1));
    }
}
