//! Which of its meanings an abbreviation has in a paper
//! (docs/design/meanings-2026-12-23.md, section 5): the paper's own definition, else the one long
//! form that stands in it, else the words around it. When none clearly wins there is no meaning.

use std::collections::{BTreeMap, BTreeSet};

use crate::abbreviations::{self, Definition, definable, key};
use crate::senses::{LOOSE, SENSES, Sense};

/// Bytes looked at on each side of the abbreviation.
const NEAR: usize = 160;
/// What a cue word counts: near the abbreviation, in the title and abstract, elsewhere.
const WEIGHTS: (u32, u32, u32) = (3, 2, 1);
/// Cue words far from the abbreviation count for no more than this together.
const FAR_MOST: u32 = 3;
/// Taken only with this many points: two cues in the title or near.
const ENOUGH: u32 = 4;
/// And only with so many times the points of the second.
const AHEAD: u32 = 2;

/// How a meaning was told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// The text defines it, or writes it out.
    Text,
    /// The words around it.
    Cues,
}

/// What an abbreviation stands for in a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meaning {
    /// The abbreviation.
    pub short: String,
    /// The words it stands for.
    pub long: String,
    /// Where it is used so, when it is of the list.
    pub field: Option<&'static str>,
    /// How it was told.
    pub told: Told,
    /// Where the text says it, else where the abbreviation first stands (byte).
    pub at: usize,
}

/// Whether an abbreviation means one thing only in papers, so that nothing has to tell it
/// ("LSTM"). The others need the paper's own words: what the words around them tell is a guess.
#[must_use]
pub fn plain_to_all(short: &str) -> bool {
    let mut of = senses(short);
    of.next().is_some_and(|s| s.cues.is_empty()) && of.next().is_none()
}

/// The meanings of the list an abbreviation can have.
pub fn senses(short: &str) -> impl Iterator<Item = &'static Sense> {
    let k = key(short);
    SENSES.iter().filter(move |s| s.short == k)
}

/// A name to compare written-out forms by: whatever the case, the hyphens and the plural.
#[must_use]
pub fn long_key(long: &str) -> String {
    plain(long).trim().to_string()
}

/// Its words folded, in the singular, with one space around each.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push(' ');
    for w in crate::fold(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        out.push_str(one(w));
        out.push(' ');
    }
    out
}

/// A word without the "s" of a plural.
fn one(w: &str) -> &str {
    let kept = w.len() <= 3 || ["ss", "us", "is", "ics"].iter().any(|e| w.ends_with(e));
    if kept {
        w
    } else {
        w.strip_suffix('s').unwrap_or(w)
    }
}

fn stands(plain: &str, words: &str) -> bool {
    !words.is_empty() && plain.contains(&format!(" {words} "))
}

/// Where each abbreviation of a text stands, by its [`key`].
fn uses(text: &str) -> BTreeMap<String, Vec<usize>> {
    let mut out: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut at = 0;
    for w in text.split(|c: char| !(c.is_alphanumeric() || c == '-')) {
        if let Some(a) = definable(w) {
            out.entry(key(&a)).or_default().push(at);
        }
        at += w.len();
        at += text[at..].chars().next().map_or(0, char::len_utf8);
    }
    out
}

/// "H2(Ω)", "H2 norm": a space of functions, not a gas.
fn of_functions(text: &str, at: usize, short: &str) -> bool {
    let rest = &text[(at + short.len()).min(text.len())..];
    rest.strip_prefix('(').is_some_and(|r| {
        r.split_once(')').is_some_and(|(i, _)| {
            i.chars().count() <= 6 && i.starts_with(|c: char| !c.is_numeric())
        })
    })
}

/// The meaning of the list the words of a text tell, when one is clearly ahead and a word of its
/// own stands near the abbreviation or in the heading, not only words every field uses ([`LOOSE`]).
/// `heading` is its title and abstract, or its beginning.
fn by_cues(short: &str, text: &str, places: &[usize], heading: &str) -> Option<&'static Sense> {
    let of: Vec<&'static Sense> = senses(short).collect();
    if let [only] = of[..]
        && only.cues.is_empty()
    {
        return Some(only);
    }
    let near: String = places
        .iter()
        .map(|&at| {
            let from = text.floor_char_boundary(at.saturating_sub(NEAR));
            let to = text.ceil_char_boundary((at + NEAR).min(text.len()));
            plain(&text[from..to])
        })
        .collect();
    let (heading, all) = (plain(heading), plain(text));
    let maths = places.iter().any(|&at| of_functions(text, at, short));
    let mut scored: Vec<(u32, bool, &'static Sense)> = of
        .into_iter()
        .map(|s| {
            let (mut points, mut far, mut own) = (0, 0, false);
            for cue in s.cues {
                let loose = LOOSE.contains(cue);
                let cue = &long_key(cue);
                if stands(&near, cue) {
                    points += WEIGHTS.0;
                    own |= !loose;
                } else if stands(&heading, cue) {
                    points += WEIGHTS.1;
                    own |= !loose;
                } else if stands(&all, cue) {
                    far += WEIGHTS.2;
                }
            }
            if maths && s.field == "mathematics" {
                points += 2 * ENOUGH;
                own = true;
            }
            (points + far.min(FAR_MOST), own, s)
        })
        .collect();
    scored.sort_by_key(|(p, _, _)| std::cmp::Reverse(*p));
    let (best, own, sense) = *scored.first()?;
    let second = scored.get(1).map_or(0, |(p, _, _)| *p);
    (own && best >= ENOUGH && best >= AHEAD * second).then_some(sense)
}

/// What the abbreviations of a text stand for, each meaning once. An abbreviation has two only
/// when the text itself gives two. `others`: what they stand for in other papers, taken only when
/// those very words stand in this text.
#[must_use]
pub fn of_text(text: &str, heading: &str, others: &[(String, String)]) -> Vec<Meaning> {
    let defined = abbreviations::meanings(text);
    let mut out: Vec<Meaning> = defined.iter().map(|d| given(d, &defined)).collect();
    let known: BTreeSet<String> = defined.iter().map(|d| key(&d.short)).collect();
    let mut all: Option<String> = None;
    for (short, places) in uses(text) {
        if known.contains(&short) {
            continue;
        }
        let mut can: Vec<(String, Option<&'static str>)> = senses(&short)
            .map(|s| (s.long.to_string(), Some(s.field)))
            .collect();
        for (_, long) in others.iter().filter(|(s, _)| key(s) == short) {
            if !can.iter().any(|(l, _)| long_key(l) == long_key(long)) {
                can.push((long.clone(), None));
            }
        }
        if can.is_empty() {
            continue;
        }
        let plain = all.get_or_insert_with(|| plain(text));
        let written: Vec<_> = can
            .iter()
            .filter(|(l, _)| stands(plain, &long_key(l)))
            .collect();
        let (long, field, told) = match written[..] {
            [(long, field)] => (long.clone(), *field, Told::Text),
            [] => match by_cues(&short, text, &places, heading) {
                Some(s) => (s.long.to_string(), Some(s.field), Told::Cues),
                None => continue,
            },
            _ => continue,
        };
        out.push(Meaning {
            short,
            long,
            field,
            told,
            at: places[0],
        });
    }
    out.sort_by_key(|m| m.at);
    out
}

fn given(d: &Definition, all: &[Definition]) -> Meaning {
    let same: Vec<String> = all
        .iter()
        .filter(|o| o.short == d.short)
        .map(|o| o.long.clone())
        .collect();
    // A word cut at the end of a line ("differ- ential") is written as the list writes it.
    let known = senses(&d.short).find(|s| letters(s.long) == letters(&d.long));
    let long = known.map_or_else(
        || abbreviations::best_written(&d.long, &same),
        |s| s.long.to_string(),
    );
    let field = known.map(|s| s.field);
    Meaning {
        short: d.short.clone(),
        long,
        field,
        told: Told::Text,
        at: d.at,
    }
}

/// The letters of a written-out form, without the "s" of a plural.
fn letters(long: &str) -> String {
    let l: String = crate::fold(long)
        .chars()
        .filter(|c| c.is_alphabetic())
        .collect();
    l.strip_suffix('s').map_or(l.clone(), str::to_string)
}

/// The abbreviations of a text that none of its meanings tell, by their [`key`].
#[must_use]
pub fn unknown(text: &str, of: &[Meaning]) -> Vec<String> {
    let known: BTreeSet<String> = of.iter().map(|m| key(&m.short)).collect();
    uses(text)
        .into_keys()
        .filter(|k| !known.contains(k))
        .collect()
}

/// Whether the words of a written-out form stand in a text, whatever the case, the hyphens and
/// the plural.
#[must_use]
pub fn written_in(text: &str, long: &str) -> bool {
    stands(&plain(text), &long_key(long))
}

/// Which of the written-out forms stand in a text; the text is read once for all of them.
#[must_use]
pub fn which_written_in(text: &str, longs: &[String]) -> Vec<bool> {
    let text = plain(text);
    longs.iter().map(|l| stands(&text, &long_key(l))).collect()
}

/// The one meaning of an abbreviation among those of a text; none when it has two.
#[must_use]
pub fn only<'a>(short: &str, of: &'a [Meaning]) -> Option<&'a Meaning> {
    let mut found = of.iter().filter(|m| key(&m.short) == key(short));
    let first = found.next()?;
    found
        .all(|m| long_key(&m.long) == long_key(&first.long))
        .then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn long(short: &str, text: &str) -> Option<String> {
        only(short, &of_text(text, text, &[])).map(|m| m.long.clone())
    }

    #[test]
    fn the_list_is_well_formed() {
        for s in SENSES {
            assert_eq!(key(s.short), s.short);
            for c in s.cues {
                assert_eq!(c.to_lowercase(), *c, "{}: {c}", s.short);
            }
            // Without cues it has no other meaning.
            assert!(
                !s.cues.is_empty() || senses(s.short).count() == 1,
                "{}",
                s.short
            );
        }
    }

    /// The cases of section 8 of the design, and their like.
    #[test]
    fn a_meaning_is_chosen_by_what_the_text_says() {
        let cases: &[(&str, &str, Option<&str>)] = &[
            (
                "MPC",
                "MPC of a building: the controller tracks a setpoint over a horizon.",
                Some("model predictive control"),
            ),
            (
                "MPC",
                "Efficient MPC protocols secure against a malicious adversary.",
                Some("multi-party computation"),
            ),
            (
                "MPC",
                "MPC simulations of a colloidal suspension in a mesoscopic solvent.",
                Some("multi-particle collision dynamics"),
            ),
            ("MPC", "We study MPC and report results.", None),
            (
                "MPC",
                "Privacy of a controller: secure MPC with encryption for feedback control.",
                None,
            ),
            (
                "CFD",
                "CFD auctions set a strike price in the electricity market.",
                Some("contract for difference"),
            ),
            (
                "CFD",
                "CFD of the turbulent wake on a fine mesh.",
                Some("computational fluid dynamics"),
            ),
            (
                "CfD",
                "Each CfD pays the wholesale price less the strike price.",
                Some("contract for difference"),
            ),
            (
                "CFD",
                "Our CFD (contract for difference) is priced. CFD of a turbulent flow is not meant.",
                Some("contract for difference"),
            ),
            (
                "LES",
                "LES of a turbulent channel flow at high Reynolds number",
                Some("large eddy simulation"),
            ),
            ("LES", "Étude des effets: LES RÉSULTATS", None),
            (
                "DES",
                "DES of patient arrival in a hospital queue",
                Some("discrete event simulation"),
            ),
            (
                "H2",
                "1.2 kg H2 from electrolysis with a fuel cell",
                Some("hydrogen"),
            ),
            (
                "H2",
                "u lies in H2(Ω) and the bound holds",
                Some("Sobolev space"),
            ),
            (
                "PINN",
                "A PINN is trained.",
                Some("physics-informed neural network"),
            ),
            (
                "PCA",
                "PCA after surgery lowered pain and opioid use.",
                Some("patient-controlled analgesia"),
            ),
            (
                "PCA",
                "PCA of the dataset keeps most variance.",
                Some("principal component analysis"),
            ),
            ("QQQ", "The QQQ is large.", None),
        ];
        for (short, text, want) in cases {
            assert_eq!(long(short, text).as_deref(), *want, "{short}: {text}");
        }
    }

    /// The right meaning may not be on the list: words of every field do not choose one that is.
    #[test]
    fn everyday_words_do_not_choose_a_meaning() {
        for (short, text) in [
            (
                "POD",
                "Enzymes: POD (nmole). Leaf extracts on a fresh weight basis; flow of nitrogen; the mode \
                 of action; decomposition of peroxide; an orthogonal design.",
            ),
            (
                "PCA",
                "PCA, a phenolic of the root: each component of the data and its clustering.",
            ),
            ("GP", "GP of the population: health data and practice."),
            ("SEM", "Values are the mean and SEM of the surface area."),
            ("EM", "EM of the resolution and the wave."),
            ("ROM", "ROM of the joint storage and memory of a patient."),
            ("SOC", "SOC of the cell and the organic crop."),
            (
                "PIV",
                "PIV infection: the flow and velocity of a measurement.",
            ),
            ("LCA", "LCA of the environmental emission inventory."),
        ] {
            assert_eq!(long(short, text), None, "{short}: {text}");
        }
        assert_eq!(
            long(
                "POD",
                "POD of the flow: the snapshots of a turbulent wake give each mode."
            )
            .as_deref(),
            Some("proper orthogonal decomposition")
        );
    }

    #[test]
    fn every_meaning_with_cues_has_words_of_its_own() {
        for s in SENSES.iter().filter(|s| !s.cues.is_empty()) {
            let own = s.cues.iter().filter(|c| !LOOSE.contains(c)).count();
            assert!(own >= 1, "{} {}", s.short, s.long);
        }
        for w in LOOSE {
            assert!(
                SENSES.iter().any(|s| s.cues.contains(w)),
                "{w} is no cue of the list"
            );
        }
        assert!(plain_to_all("LSTM") && plain_to_all("PINNs"));
        assert!(!plain_to_all("POD") && !plain_to_all("QQQ"));
    }

    #[test]
    fn a_long_form_that_stands_in_the_paper_is_the_meaning() {
        let text = "Multi-party computation protects data. MPC is slow.";
        assert_eq!(
            long("MPC", text).as_deref(),
            Some("multi-party computation")
        );
        // Both stand there: the words do not tell which.
        let both = "Model predictive control and multi-party computation meet. MPC is slow.";
        assert_eq!(long("MPC", both), None);
        // What another paper defines counts only when its words stand here.
        let others = [("QRX".to_string(), "quiet river index".to_string())];
        let said = |t: &str| only("QRX", &of_text(t, "", &others)).map(|m| m.long.clone());
        assert_eq!(
            said("The QRX, a quiet-river index, rose.").as_deref(),
            Some("quiet river index")
        );
        assert_eq!(said("The QRX rose."), None);
    }

    #[test]
    fn two_meanings_the_paper_gives_are_both_kept() {
        let text = "Petal length (PL) is measured. A piecewise linear (PL) fit follows.";
        let all = of_text(text, "", &[]);
        assert_eq!(all.len(), 2);
        assert_eq!(only("PL", &all), None);
    }

    #[test]
    fn one_meaning_whatever_the_hyphen_and_the_plural() {
        assert_eq!(
            long_key("physics-informed neural network"),
            long_key("Physics Informed Neural Networks")
        );
        assert_ne!(
            long_key("model predictive control"),
            long_key("multi-party computation")
        );
    }
}
