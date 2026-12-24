//! Chemical formulas in one spelling: `CO₂`, `CO_2`, `$\mathrm{CO}_{2}$` and the "CO 2" a PDF
//! gives for a lowered figure are `CO2`, and "carbon dioxide" names the same thing.
//!
//! The list holds only formulas that mean one thing. `H2`, `N2` and `O2` are left out: in
//! mathematics `H²` is a space of functions and `N 2` a square.

use std::ops::Range;

/// Formulas and the names they go by. A new one needs a figure in it and one meaning only.
const COMMON: &[(&str, &[&str])] = &[
    ("CO2", &["carbon dioxide"]),
    ("H2O", &[]), // "water" is an everyday word: it stays itself.
    ("CH4", &["methane"]),
    ("N2O", &["nitrous oxide"]),
    ("NO2", &["nitrogen dioxide"]),
    ("SO2", &["sulfur dioxide", "sulphur dioxide"]),
    ("SO3", &["sulfur trioxide", "sulphur trioxide"]),
    ("NH3", &["ammonia"]),
    ("H2S", &["hydrogen sulfide", "hydrogen sulphide"]),
    ("H2O2", &["hydrogen peroxide"]),
    ("H2SO4", &["sulfuric acid", "sulphuric acid"]),
    ("HNO3", &["nitric acid"]),
    ("H3PO4", &["phosphoric acid"]),
    ("CaCO3", &["calcium carbonate"]),
    ("Na2CO3", &["sodium carbonate"]),
    ("NaHCO3", &["sodium bicarbonate"]),
    ("SiO2", &["silicon dioxide"]),
    ("TiO2", &["titanium dioxide"]),
    ("ZrO2", &["zirconium dioxide"]),
    ("Al2O3", &["aluminium oxide", "aluminum oxide"]),
    ("Fe2O3", &["iron(iii) oxide", "ferric oxide"]),
    ("Fe3O4", &["magnetite"]),
    ("SF6", &["sulfur hexafluoride", "sulphur hexafluoride"]),
    ("C2H4", &["ethylene"]),
    ("C2H6", &["ethane"]),
    ("C3H8", &["propane"]),
];

/// What may stand after a figure that counts something: "CO 2 ppm" is two ppm of CO.
const UNITS: &[&str] = &["%", "ppm", "ppb", "mg", "kg", "g", "mol", "vol"];

/// Things that have a number, one or several: "Case NO 2" is the second case. In small letters
/// ("in this case NO 2 is formed") the gas is meant.
const NUMBERED: &[&str] = &[
    "appendix",
    "article",
    "batch",
    "bus",
    "case",
    "chapter",
    "contract",
    "equation",
    "experiment",
    "fig",
    "figure",
    "grant",
    "item",
    "paper",
    "patent",
    "phase",
    "project",
    "question",
    "run",
    "scenario",
    "section",
    "series",
    "specimen",
    "stage",
    "step",
    "table",
    "vol",
    "volume",
];
/// The same, but common before the gas too ("we model NO 2"): only in a heading in capitals.
const NUMBERED_IN_CAPITALS: &[&str] = &[
    "group", "model", "order", "part", "plant", "reactor", "report", "sample", "site", "station",
    "test", "type", "unit", "well",
];
/// Words after the gas that no number has.
const OF_A_GAS: &[&str] = &[
    "absorption",
    "adsorption",
    "column",
    "concentration",
    "concentrations",
    "emission",
    "emissions",
    "exposure",
    "flux",
    "formation",
    "gas",
    "level",
    "levels",
    "pollution",
    "reduction",
    "removal",
    "sensor",
    "sensors",
];

/// Whether the "NO 2" at these characters is "number 2": it counts what stands before it.
fn is_a_number(c: &[(usize, char)], from: usize, end: usize) -> bool {
    if !c[from..end].iter().map(|x| x.1).eq("NO 2".chars()) {
        return false;
    }
    let space = c[..from].iter().rev().take_while(|x| x.1 == ' ').count();
    let mut before: Vec<char> = c[..from - space]
        .iter()
        .rev()
        .map(|x| x.1)
        .take_while(|x| x.is_alphanumeric())
        .collect();
    before.reverse();
    let before: String = before.into_iter().collect();
    let after: String = c[end..]
        .iter()
        .map(|x| x.1)
        .skip_while(|x| *x == ' ')
        .take_while(|x| x.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    let low = before.to_lowercase();
    let one = low.strip_suffix('s').unwrap_or(&low);
    let of = |list: &[&str]| list.contains(&low.as_str()) || list.contains(&one);
    let counts = before.starts_with(char::is_uppercase)
        && (of(NUMBERED) || (before == before.to_uppercase() && of(NUMBERED_IN_CAPITALS)));
    counts && !OF_A_GAS.contains(&after.as_str())
}

/// The formulas of the list in a text: where each stands (bytes) and its one spelling.
#[must_use]
pub fn find(text: &str) -> Vec<(Range<usize>, &'static str)> {
    let c: Vec<(usize, char)> = text.char_indices().collect();
    let byte = |i: usize| c.get(i).map_or(text.len(), |x| x.0);
    let (mut out, mut i) = (vec![], 0);
    while i < c.len() {
        let best = if c[i].1.is_ascii_uppercase() && starts(&c, i) {
            COMMON
                .iter()
                .filter_map(|(f, _)| Some((written(&c, i, f)?, *f)))
                .max_by_key(|x| x.0)
                .filter(|(end, _)| !is_a_number(&c, i, *end))
        } else {
            None
        };
        if let Some((end, f)) = best {
            out.push((byte(i)..byte(end), f));
            i = end;
        } else {
            i += 1;
        }
    }
    out
}

/// The name of a formula of the list, when `text` ends with it: "methane" before "(CH4)".
#[must_use]
pub fn name_before<'a>(formula: &str, text: &'a str) -> Option<&'a str> {
    let formula: String = formula.chars().map(figure).collect();
    let (_, names) = COMMON.iter().find(|(f, _)| *f == formula)?;
    names.iter().find_map(|n| {
        let at = text.len().checked_sub(n.len())?;
        let end = text.get(at..)?;
        (end.eq_ignore_ascii_case(n) && !text[..at].ends_with(char::is_alphanumeric)).then_some(end)
    })
}

/// The text with its formulas in one spelling.
#[must_use]
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, f) in find(text) {
        out.push_str(&text[from..at.start]);
        out.push_str(f);
        from = at.end;
    }
    out.push_str(&text[from..]);
    out
}

/// The text in lower case with its formulas in one spelling, their names too: "Carbon dioxide
/// emissions" and "CO₂ emissions" are both "co2 emissions".
#[must_use]
pub fn named(text: &str) -> String {
    let mut out = plain(text).to_lowercase();
    for (f, names) in COMMON {
        for name in *names {
            if out.contains(name) {
                out = replaced(&out, name, &f.to_lowercase());
            }
        }
    }
    out
}

/// `name` as a whole word replaced by `with`.
fn replaced(text: &str, name: &str, with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, _) in text.match_indices(name) {
        let end = at + name.len();
        let within = text[..at].ends_with(char::is_alphanumeric)
            || text[end..].starts_with(char::is_alphanumeric);
        if !within {
            out.push_str(&text[from..at]);
            out.push_str(with);
            from = end;
        }
    }
    out.push_str(&text[from..]);
    out
}

/// A formula starts a word, or follows its unit: `GtCO2`, `tCO2`.
fn starts(c: &[(usize, char)], i: usize) -> bool {
    let word: String = c[..i]
        .iter()
        .rev()
        .take(4)
        .map(|x| x.1)
        .take_while(|x| x.is_alphanumeric())
        .collect();
    let word: String = word.chars().rev().collect();
    matches!(word.as_str(), "" | "t" | "g" | "kg" | "Mt" | "Gt" | "kt")
}

/// Where the formula `f` written at `i` ends.
fn written(text: &[(usize, char)], i: usize, formula: &str) -> Option<usize> {
    let at = |k: usize| text.get(k).map(|x| x.1);
    let (mut k, mut spaced, mut open, mut before) = (i, false, 0, ' ');
    for want in formula.chars() {
        // Marks and one space may stand where a figure begins or ends.
        if want.is_ascii_digit() || before.is_ascii_digit() {
            while let Some(x) = at(k).filter(|x| matches!(x, '_' | '{' | '}' | '$')) {
                match x {
                    '{' => open += 1,
                    '}' => open -= 1,
                    _ => {}
                }
                k += 1;
            }
            if matches!(at(k), Some(' ' | '\u{a0}' | '\u{2009}' | '\u{202f}')) {
                spaced = true;
                k += 1;
            }
        }
        if at(k).map(figure) != Some(want) {
            return None;
        }
        before = want;
        k += 1;
    }
    while open > 0 && at(k) == Some('}') {
        open -= 1;
        k += 1;
    }
    let rest = || text[k..].iter().map(|x| x.1);
    // "CO2e" and "CO2eq" are CO2 with a word to it.
    let ends = match at(k) {
        Some('.' | ',') => !at(k + 1).is_some_and(|x| x.is_ascii_digit()),
        Some('e') => {
            let word: String = rest().take_while(|x| x.is_alphanumeric()).collect();
            matches!(word.as_str(), "e" | "eq")
        }
        Some(x) => !x.is_alphanumeric(),
        None => true,
    };
    let counts = spaced && {
        let word: String = rest()
            .skip_while(|x| *x == ' ')
            .take_while(|x| x.is_alphanumeric() || *x == '%')
            .collect();
        UNITS.contains(&word.as_str())
    };
    (ends && !counts).then_some(k)
}

/// A lowered figure as a plain one.
pub(crate) fn figure(x: char) -> char {
    match x {
        '\u{2080}'..='\u{2089}' => char::from_digit(u32::from(x) - 0x2080, 10).unwrap_or(x),
        _ => x,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spellings_of_one_formula_meet() {
        for t in [
            "CO2",
            "CO₂",
            "CO 2",
            "CO_2",
            "CO_{2}",
            "CO$_2$",
            "CO\u{2009}2",
            "CO$_{2}$",
        ] {
            let said = plain(&format!("the {t} emissions"));
            assert_eq!(said.replace('$', ""), "the CO2 emissions", "{t}");
        }
        assert_eq!(plain("H₂O, H 2 O and H_2O"), "H2O, H2O and H2O");
        assert_eq!(
            plain("6.0 GtCO₂ yr⁻¹, 3 tCO 2, CO₂e"),
            "6.0 GtCO2 yr⁻¹, 3 tCO2, CO2e"
        );
        assert_eq!(plain("H2SO4 and Al₂O₃"), "H2SO4 and Al2O3");
    }

    #[test]
    fn what_is_no_formula_stays() {
        for t in [
            "CO 2.5 ppm",
            "CO 25",
            "CO 2 ppm",
            "in H 2 (D)",
            "N 2 points",
            "ECO2 and CO2x",
            "CO and 2",
            "é CO",
        ] {
            assert_eq!(plain(t), t);
        }
    }

    #[test]
    fn a_number_of_a_thing_is_no_gas() {
        for t in [
            "CASE NO 2",
            "Case NO 2: a long beam",
            "see TABLE NO 2 and Figure NO 2",
            "REPORT NO 2, 1953",
            "(Specimen NO 2)",
            "PHASE NO 2",
            "Bus NO 2 of the grid",
            "CASES NO 2 AND 3",
        ] {
            assert_eq!(plain(t), t);
        }
        // The gas, as a PDF gives it, also after a word that can count.
        for (t, gas) in [
            ("the NO 2 emissions", "the NO2 emissions"),
            ("we model NO 2 and SO 2", "we model NO2 and SO2"),
            ("they report NO 2 levels", "they report NO2 levels"),
            (
                "in each case NO 2 concentrations",
                "in each case NO2 concentrations",
            ),
            ("TEST NO 2 EMISSIONS", "TEST NO2 EMISSIONS"),
            ("in this case NO 2 is formed", "in this case NO2 is formed"),
            ("In case NO 2 was measured", "In case NO2 was measured"),
            ("in each step NO 2 decreases", "in each step NO2 decreases"),
            ("Case NO₂", "Case NO2"),
        ] {
            assert_eq!(plain(t), gas);
        }
    }

    #[test]
    fn names_are_their_formulas() {
        assert_eq!(named("Carbon dioxide emissions"), "co2 emissions");
        assert_eq!(named("CO₂ and Methane"), "co2 and ch4");
        assert_eq!(named("methanes, polyethylene"), "methanes, polyethylene");
    }
}
