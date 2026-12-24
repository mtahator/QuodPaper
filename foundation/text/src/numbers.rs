//! The numbers a text names, each in one spelling, so that what a model says can be compared with
//! what it was shown.

use std::collections::HashSet;
use std::ops::Range;

/// A number in a text.
#[derive(Debug, Clone, PartialEq)]
pub struct Number {
    /// In one spelling (see [`numbers`]).
    pub spelled: String,
    /// What it is worth; `None` for a name with two points ("2.7.10").
    pub value: Option<f64>,
    /// Where it stands (bytes), its power of ten included, its sign not.
    pub at: Range<usize>,
}

/// The numbers of a text, in order, in one spelling: `1,234.50` → `1234.5`, `0,25` → `0.25`,
/// `25′000` → `25000`, `6.99 × 10⁻³` and `6.99E-03` → `6.99e-3`, `۲۵` → `25`, `53%` → `53`.
///
/// Digits that belong to a name (`CO2`, `L2`, `x_1`) are no numbers. A sign is not part of the
/// number: whether a dash is a minus cannot be told from the text of a PDF.
#[must_use]
pub fn numbers(text: &str) -> Vec<String> {
    scan(text).into_iter().map(|n| n.spelled).collect()
}

/// The numbers of a text with their values and places.
#[must_use]
pub fn scan(text: &str) -> Vec<Number> {
    let at: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    let byte = |i: usize| at.get(i).copied().unwrap_or(text.len());
    let mut c: Vec<char> = text.chars().map(western).collect();
    marks_of_thousands(&mut c);
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    // "CO 2" and "CO_{2}" name a gas, not a two.
    let formulas = crate::formulas::find(text);
    let (mut out, mut i) = (vec![], 0);
    while i < c.len() {
        if !digit(i) || formulas.iter().any(|(f, _)| f.contains(&at[i])) {
            i += 1;
            continue;
        }
        let start = i;
        while digit(i) || (matches!(c.get(i), Some('.' | ',')) && digit(i + 1)) {
            i += 1;
        }
        if start > 0 && names(c[start - 1]) {
            continue;
        }
        let body: String = c[start..i].iter().collect();
        let mut from = start;
        let first = out.len();
        for (part, len) in spelled(&body) {
            out.push(Number {
                value: part.parse().ok(),
                spelled: part,
                at: byte(from)..byte(from + len),
            });
            from += len + 1;
        }
        if let Some((power, end)) = exponent(&c, i) {
            i = end;
            if out.len() > first
                && let Some(last) = out.last_mut()
            {
                last.at.end = byte(end);
                if power != 0 {
                    last.spelled = format!("{}e{power}", last.spelled);
                    last.value = last.spelled.parse().ok();
                }
            }
        }
    }
    out
}

/// The numbers of `said` that `source` does not name, in order.
#[must_use]
pub fn missing(said: &str, source: &str) -> Vec<String> {
    let have: HashSet<String> = numbers(source).into_iter().collect();
    numbers(said)
        .into_iter()
        .filter(|n| !have.contains(n))
        .collect()
}

/// Whether digits after it are part of a name ("CO2", `x_1`). Persian, Chinese and other scripts
/// without capitals write a number against its word: there it is a number.
fn names(before: char) -> bool {
    before == '_'
        || (before.is_alphabetic()
            && !matches!(before, '\u{0590}'..='\u{1cff}' | '\u{2e80}'..='\u{d7ff}' | '\u{f900}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}'))
}

/// Persian and Arabic digits as 0–9, their decimal sign as a point.
fn western(c: char) -> char {
    let base = match c {
        '\u{06f0}'..='\u{06f9}' => 0x06f0,
        '\u{0660}'..='\u{0669}' => 0x0660,
        '\u{066b}' => return '.',
        '\u{066c}' => return ',',
        _ => return c,
    };
    char::from_digit(u32::from(c) - base, 10).unwrap_or(c)
}

/// "25′000" and "1'234'567" with commas. "5′30″" stays minutes and seconds.
fn marks_of_thousands(c: &mut [char]) {
    let digit = |c: &[char], i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    for i in 1..c.len() {
        let three = (i + 1..i + 4).all(|k| digit(c, k)) && !digit(c, i + 4);
        // One to three digits before it, or a group that was joined already.
        let before = c[..i].iter().rev().take_while(|x| x.is_ascii_digit());
        if matches!(c[i], '\'' | '’' | '′') && three && (1..=3).contains(&before.count()) {
            c[i] = ',';
        }
    }
}

/// Digits with points and commas as numbers in one spelling, each with its length as written.
fn spelled(s: &str) -> Vec<(String, usize)> {
    let commas = s.matches(',').count();
    // Commas before groups of three digits group them ("1,234.5").
    let whole = s.split('.').next().unwrap_or(s);
    let grouped = commas > 0
        && whole.matches(',').count() == commas
        && whole
            .split(',')
            .enumerate()
            .all(|(k, p)| if k == 0 { p.len() <= 3 } else { p.len() == 3 });
    if commas == 0 || grouped {
        return vec![(one(&s.replace(',', "")), s.len())];
    }
    if commas == 1 && !s.contains('.') {
        // One comma otherwise is a decimal comma.
        return vec![(one(&s.replace(',', ".")), s.len())];
    }
    // A list without spaces ("[3,4,12]").
    s.split(',').map(|p| (one(p), p.len())).collect()
}

/// Without the zeros that say nothing. A name with two points ("2.7.10") stays as written.
fn one(n: &str) -> String {
    let n = match n.matches('.').count() {
        1 => n.trim_end_matches('0').trim_end_matches('.'),
        _ => n,
    };
    let n = n.trim_start_matches('0');
    if n.is_empty() || n.starts_with('.') {
        format!("0{n}")
    } else {
        n.to_string()
    }
}

/// A power of ten that starts at `i`: `e-3`, `× 10^{-3}`, `·10⁻³`. Its value and where it ends.
fn exponent(c: &[char], i: usize) -> Option<(i32, usize)> {
    if matches!(c.get(i), Some('e' | 'E')) {
        let (n, end) = signed(c, i + 1, false)?;
        // "3e5a" is a name.
        return (!c.get(end).is_some_and(|x| x.is_alphabetic())).then_some((n, end));
    }
    let skip = |mut k: usize| {
        while matches!(c.get(k), Some(' ' | '\u{a0}' | '\u{2009}' | '\u{202f}')) {
            k += 1;
        }
        k
    };
    let k = skip(i);
    let k = match c.get(k) {
        Some('×' | '·' | '⋅' | '*') => k + 1,
        Some('\\') if c[k..].starts_with(&['\\', 't', 'i', 'm', 'e', 's']) => k + 6,
        _ => return None,
    };
    let k = skip(k);
    if c.get(k) != Some(&'1') || c.get(k + 1) != Some(&'0') {
        return None;
    }
    let k = k + 2;
    match c.get(k) {
        Some('^') if c.get(k + 1) == Some(&'{') => {
            let (n, end) = signed(c, k + 2, false)?;
            (c.get(end) == Some(&'}')).then_some((n, end + 1))
        }
        Some('^') => signed(c, k + 1, false),
        // A PDF loses the raised position, but a sign after "10" still says what it was.
        Some('-' | '\u{2212}' | '\u{2013}') => signed(c, k, false),
        _ => signed(c, k, true),
    }
}

/// A whole number with an optional sign at `i`; `raised`: in superscript characters.
fn signed(c: &[char], i: usize, raised: bool) -> Option<(i32, usize)> {
    let value = |x: char| -> Option<i32> {
        let d = if raised {
            match x {
                '\u{b9}' => 1,
                '\u{b2}' => 2,
                '\u{b3}' => 3,
                '\u{2070}' | '\u{2074}'..='\u{2079}' => u32::from(x) - 0x2070,
                _ => return None,
            }
        } else {
            x.to_digit(10)?
        };
        i32::try_from(d).ok()
    };
    let (minus, mut k) = match c.get(i) {
        Some('-' | '\u{2212}' | '\u{2013}') if !raised => (true, i + 1),
        Some('+') if !raised => (false, i + 1),
        Some('\u{207b}') if raised => (true, i + 1),
        Some('\u{207a}') if raised => (false, i + 1),
        _ => (false, i),
    };
    let from = k;
    let mut n = 0i32;
    while let Some(d) = c.get(k).copied().and_then(value) {
        n = n.saturating_mul(10).saturating_add(d);
        k += 1;
    }
    (k > from).then_some((if minus { -n } else { n }, k))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spellings_of_one_number_meet() {
        for (text, wanted) in [
            ("1,234.50 and 1234.5", vec!["1234.5", "1234.5"]),
            ("0,25 = 0.250 = .25", vec!["0.25", "0.25", "25"]),
            ("007 and 0 and 0.0", vec!["7", "0", "0"]),
            ("10 of 100", vec!["10", "100"]),
            ("53% of 31K", vec!["53", "31"]),
            ("refs [3,4,12]", vec!["3", "4", "12"]),
            ("1,234,567", vec!["1234567"]),
            ("دمای ۲۵ درجه، ۳٫۵", vec!["25", "3.5"]),
            ("STAR 2.7.10", vec!["2.7.10"]),
            ("in 2019, then", vec!["2019"]),
            ("25′000 of 1'234’567", vec!["25000", "1234567"]),
            ("5′30″ and '100'", vec!["5", "30", "100"]),
        ] {
            assert_eq!(numbers(text), wanted, "{text}");
        }
    }

    #[test]
    fn powers_of_ten_are_part_of_the_number() {
        for t in [
            "6.99e-3",
            "6.99E-03",
            "6.99 × 10^-3",
            "6.99 × 10^{-3}",
            "6.99·10⁻³",
            "6.99 \\times 10^{-3}",
            "6.99 × 10\u{2212}3",
            "6.99e\u{2212}3",
        ] {
            assert_eq!(numbers(t), ["6.99e-3"], "{t}");
        }
        assert_eq!(numbers("1e+3 5e0"), ["1e3", "5"]);
        assert_eq!(numbers("a 3 × 10 grid"), ["3", "10"]);
        assert_eq!(numbers("5 eggs"), ["5"]);
        assert_eq!(
            missing("the error is 6.99", "an error of 6.99e-3"),
            ["6.99"]
        );
    }

    #[test]
    fn a_number_has_its_value_and_its_place() {
        let t = "é 1,234.5 of [3,14,15] at ۳٫۵ × 10^{-2}!";
        let n = scan(t);
        let places: Vec<&str> = n.iter().map(|n| &t[n.at.clone()]).collect();
        assert_eq!(places, ["1,234.5", "3", "14", "15", "۳٫۵ × 10^{-2}"]);
        let values: Vec<f64> = n.iter().filter_map(|n| n.value).collect();
        assert_eq!(values, [1234.5, 3.0, 14.0, 15.0, 0.035]);
        assert_eq!(scan("2.7.10")[0].value, None);
    }

    #[test]
    fn digits_against_a_word_without_capitals_are_numbers() {
        assert_eq!(numbers("提高了35%，دمای۲۵"), ["35", "25"]);
    }

    #[test]
    fn digits_of_names_are_no_numbers() {
        assert_eq!(numbers("CO2, L2, x_1 and H2O").len(), 0);
        assert_eq!(numbers("CO 2, CO_{2} and H₂O at 3 GtCO 2"), ["3"]);
        assert_eq!(numbers("CASE NO 2 emits NO 2"), ["2"]);
        assert_eq!(missing("It fell to 31 K.", "31K"), Vec::<String>::new());
        assert_eq!(missing("It fell by 47 %.", "31 K"), ["47"]);
    }
}
