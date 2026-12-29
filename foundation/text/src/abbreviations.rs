//! Abbreviations and what the paper itself says they stand for (P1.M5.UND.1,
//! docs/design/meanings-2026-12-23.md): "precessing vortex core (PVC)", "PVC (precessing vortex
//! core)", "hydrogen (H2)". The letters must fit the words (Schwartz and Hearst 2003), so a wrong
//! expansion is never made up. The one finder of all engines.

use crate::formulas;

/// Bytes looked at around a bracket.
const AROUND: usize = 240;

/// Gases of one letter. Another capital with a figure is a number of a list, not an abbreviation:
/// "hypothesis (H1)", "indicators (I2)".
const GASES: &[(&str, &str)] = &[
    ("H2", "hydrogen"),
    ("N2", "nitrogen"),
    ("O2", "oxygen"),
    ("O3", "ozone"),
];

/// A place where a text says what an abbreviation stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Definition {
    /// The abbreviation, without the "s" of a plural.
    pub short: String,
    /// As it is written there ("PINNs").
    pub written: String,
    /// The words it stands for.
    pub long: String,
    /// Where the abbreviation stands (byte).
    pub at: usize,
}

/// One spelling of an abbreviation: "`CfD`" and "`CFDs`" are "CFD", "H₂" is "H2".
#[must_use]
pub fn key(short: &str) -> String {
    let s = short.trim();
    let s = s
        .strip_suffix('s')
        .filter(|one| one.chars().any(char::is_uppercase))
        .unwrap_or(s);
    s.chars()
        .map(formulas::figure)
        .flat_map(char::to_uppercase)
        .collect()
}

/// What a paper may define in brackets: an [`abbreviation`], one with few capitals ("`DeepONet`"),
/// or a capital with a figure ("H2"). Wider than [`abbreviation`], so only the paper's own
/// definition makes it one. Without the "s" of a plural.
#[must_use]
pub fn definable(word: &str) -> Option<String> {
    let mut s = word.trim().to_string();
    // The lowered figure of "H 2".
    if let Some((letters, figure)) = s.split_once(' ')
        && letters.chars().count() <= 4
        && (1..=3).contains(&figure.len())
        && figure.chars().all(|c| c.is_ascii_digit())
    {
        s = format!("{letters}{figure}");
    }
    let fits = |s: &str| {
        let count = |f: fn(char) -> bool| s.chars().filter(|c| f(*c)).count();
        let (upper, letters) = (count(char::is_uppercase), count(char::is_alphabetic));
        (2..=10).contains(&s.chars().count())
            && s.starts_with(|c: char| c.is_ascii_alphabetic() || c.is_uppercase())
            && s.chars()
                .all(|c| (c.is_alphanumeric() && !drawn(c)) || c == '-')
            && (upper >= 2 || (upper == 1 && letters == 1 && !s.contains('-')))
    };
    if let Some(one) = s.strip_suffix('s')
        && fits(one)
    {
        return Some(one.to_string());
    }
    fits(&s).then_some(s)
}

/// A letter of mathematics ("𝐸").
fn drawn(c: char) -> bool {
    ('\u{1D400}'..='\u{1D7FF}').contains(&c)
}

/// Every place of a text that says what an abbreviation stands for.
#[must_use]
pub fn definitions(text: &str) -> Vec<Definition> {
    let mut out = vec![];
    for (open, _) in text.match_indices(['(', '[']) {
        let before = &text[text.floor_char_boundary(open.saturating_sub(AROUND))..open];
        let inside = &text[open + 1..text.ceil_char_boundary((open + 1 + AROUND).min(text.len()))];
        // "precessing vortex core (PVC)", "(PVCs)", "(PVC, see below)".
        if let Some(end) = inside.find([')', ']', ',', ';'])
            && let Some(short) = definable(&inside[..end])
            && let Some(long) = {
                let listed = in_a_list(&inside[end..]);
                words_for(&short, before)
                    .filter(|w| !listed || fit(&short, w) == Some((0, 0)))
                    .or_else(|| one_word(&short, before).filter(|_| !listed))
            }
        {
            out.push(Definition {
                short,
                written: inside[..end].trim().to_string(),
                long,
                at: open + 1 + (end - inside[..end].trim_start().len()),
            });
            continue;
        }
        // "PVC (precessing vortex core)".
        let head = before.trim_end();
        let from = head
            .rfind(|c: char| !(c.is_alphanumeric() || c == '-'))
            .map_or(0, |i| {
                i + head[i..].chars().next().map_or(1, char::len_utf8)
            });
        if text[open..].starts_with('(')
            && let Some(end) = inside.find(')')
            && let Some(short) = definable(&head[from..])
            && let Some(long) = all_of(&short, &inside[..end])
        {
            out.push(Definition {
                short,
                written: head[from..].to_string(),
                long,
                at: open - (before.len() - from),
            });
        }
    }
    out
}

/// What the abbreviations of a text stand for: each meaning once, where it is first given. One
/// abbreviation can have two ("PL": petal length, piecewise linear).
#[must_use]
pub fn meanings(text: &str) -> Vec<Definition> {
    let all = definitions(text);
    let mut out: Vec<Definition> = vec![];
    for d in &all {
        let k = key(&d.short);
        if !out
            .iter()
            .any(|o| key(&o.short) == k && alike(&in_full(&o.long, &all), &in_full(&d.long, &all)))
        {
            out.push(d.clone());
        }
    }
    out
}

/// What `abbr` stands for by the first of the definitions that is of it. "CFD" is what the paper
/// writes "CFD", and "`CfD`" only when it has no other.
#[must_use]
pub fn meaning_of(abbr: &str, found: &[Definition]) -> Option<String> {
    let of: Vec<&Definition> = found
        .iter()
        .filter(|d| key(&d.short) == key(abbr))
        .collect();
    let first = of.iter().find(|d| d.short == abbr).or(of.first())?;
    let all: Vec<String> = of.iter().map(|d| d.long.clone()).collect();
    Some(best_written(&first.long, &all))
}

/// The words with the abbreviations in them written out ("randomized QMC").
fn in_full(long: &str, all: &[Definition]) -> String {
    let mut s = long.to_string();
    // "Meshfree VPINN" → "Meshfree variational PINN" → …
    for _ in 0..2 {
        s = s
            .split([' ', '-'])
            .map(|w| {
                abbreviation(w)
                    .and_then(|a| all.iter().find(|d| key(&d.short) == key(a)))
                    .map_or(w, |d| d.long.as_str())
            })
            .collect::<Vec<_>>()
            .join(" ");
    }
    s
}

/// Whether two written-out forms of one abbreviation are the same words: whatever the case, the
/// hyphens, the number or the ending ("scramble", "scrambling").
fn alike(a: &str, b: &str) -> bool {
    if says(a, b) || says(b, a) {
        return true;
    }
    let words = |s: &str| -> Vec<Vec<char>> {
        crate::fold(s)
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(|w| w.chars().collect())
            .collect()
    };
    let (a, b) = (words(a), words(b));
    a.len() == b.len()
        && a.iter().zip(&b).all(|(x, y)| {
            let same = x.iter().zip(y).take_while(|(p, q)| p == q).count();
            x == y || (same >= 4 && 5 * same >= 3 * x.len().max(y.len()))
        })
}

/// The abbreviation a text gives right after a `name` it is known to belong to: "(POD)", "(PODs)".
/// The letters stand in the name in their order, the first at its beginning.
#[must_use]
pub fn right_after(rest: &str, name: &str) -> Option<String> {
    let inside = rest.trim_start().strip_prefix('(')?;
    let short = definable(&inside[..inside.find([')', ',', ';'])?])?;
    if short.chars().filter(|c| c.is_uppercase()).count() < 2 {
        return None;
    }
    let name = crate::fold(name);
    // Of a name of several words the letters are its words', not any that stand in it.
    if name.split_whitespace().count() > 1
        && fit(&short, &name).is_none_or(|(m, i)| m > 1 || (m == 1 && i > 1))
    {
        return None;
    }
    let mut left = name.chars().filter(|c| c.is_alphanumeric()).peekable();
    let mut letters = short
        .chars()
        .filter(|c| c.is_alphabetic())
        .flat_map(char::to_lowercase)
        .peekable();
    (left.peek() == letters.peek() && letters.all(|l| left.any(|c| c == l))).then_some(short)
}

/// The abbreviation a selection is, without the "s" of a plural ("`PINNs`" → "PINN"); `None` for
/// anything else.
#[must_use]
pub fn abbreviation(selection: &str) -> Option<&str> {
    let s = selection
        .trim()
        .trim_matches(|c: char| !c.is_alphanumeric());
    let s = match s.strip_suffix('s') {
        Some(one) if one.ends_with(|c: char| c.is_uppercase()) => one,
        _ => s,
    };
    let (mut letters, mut upper) = (0, 0);
    for c in s.chars() {
        if c.is_alphabetic() {
            letters += 1;
            upper += usize::from(c.is_uppercase());
        } else if !(c.is_numeric() || c == '-') {
            return None;
        }
    }
    let begins = s.starts_with(char::is_alphabetic);
    (begins && (2..=10).contains(&s.chars().count()) && upper >= 2 && 2 * upper >= letters)
        .then_some(s)
}

/// The abbreviations of a text, each once, in the order they stand; at most `most`.
#[must_use]
pub fn all(text: &str, most: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in text.split(|c: char| !(c.is_alphanumeric() || c == '-')) {
        if out.len() == most {
            break;
        }
        if let Some(a) = abbreviation(w)
            && !out.iter().any(|o| o == a)
        {
            out.push(a.to_string());
        }
    }
    out
}

/// An answer in which the abbreviations stand for what the paper says (`known`: abbreviation and
/// words): other words that spell one are replaced; a sentence that says it stands for something
/// else is left out. How many were left out, and whether anything changed.
#[must_use]
pub fn faithful(answer: &str, known: &[(String, String)]) -> (String, u32, bool) {
    let (mut kept, mut left, mut changed) = (String::new(), 0, false);
    for s in crate::sentences_whole(answer) {
        if let Some(t) = known
            .iter()
            .try_fold(s.to_string(), |s, (abbr, words)| expanded(&s, abbr, words))
        {
            changed |= t != s;
            kept.push_str(&t);
        } else {
            left += 1;
            changed = true;
        }
    }
    (kept.trim().to_string(), left, changed)
}

/// A sentence in which `abbr` is `words`; none when it says something else that cannot be replaced.
fn expanded(sentence: &str, abbr: &str, words: &str) -> Option<String> {
    let mut s = sentence.to_string();
    for at in places(sentence, abbr).into_iter().rev() {
        let (before, rest) = (&sentence[..at], &sentence[at + abbr.len()..]);
        let after = rest.strip_prefix('s').unwrap_or(rest);
        if let Some(b) = before.strip_suffix('(')
            && after.starts_with(')')
        {
            // "stimulated scattering (SS)".
            match words_for(abbr, b) {
                Some(w) if says(&w, words) || says(words, &w) => {}
                Some(w) => {
                    let b = b.trim_end();
                    s.replace_range(b.strip_suffix(w.as_str())?.len()..b.len(), words);
                }
                None if says(sentence, words) => {}
                None => return None,
            }
        } else if let Some(inside) = after
            .trim_start()
            .strip_prefix('(')
            .and_then(|r| r.split_once(')'))
            .map(|(i, _)| i)
        {
            // "SS (stimulated scattering)".
            if words_for(abbr, inside).is_some_and(|w| w.len() == inside.trim().len())
                && !says(inside, words)
                && !says(words, inside)
            {
                let from = sentence.len() - after.len() + after.find('(')? + 1;
                s.replace_range(from..from + inside.len(), words);
            }
        } else if after.trim_start().starts_with("stands for") && !says(sentence, words) {
            return None;
        }
    }
    Some(s)
}

/// Where `abbr` stands as a word.
fn places(text: &str, abbr: &str) -> Vec<usize> {
    let word = |c: char| c.is_alphanumeric() || c == '-';
    text.match_indices(abbr)
        .map(|(i, _)| i)
        .filter(|i| {
            let after = &text[i + abbr.len()..];
            !text[..*i].ends_with(word)
                && !after.strip_prefix('s').unwrap_or(after).starts_with(word)
        })
        .collect()
}

/// The words of a bracket, when all of them are what `abbr` stands for.
fn all_of(abbr: &str, inside: &str) -> Option<String> {
    let inside = crate::squash(bare(inside));
    words_for(abbr, &inside).filter(|w| w.len() == inside.len())
}

/// Without the quotes and marks around it.
fn bare(s: &str) -> &str {
    s.trim_matches(|c: char| !c.is_alphanumeric())
}

/// The last words of `text` that `abbr` stands for: every letter in order, the first one at the
/// beginning of a word. Figures count when the words have them ("`UMAP-2`"), else not ("GWP100").
fn words_for(abbr: &str, text: &str) -> Option<String> {
    let text = text.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '”' | '’'));
    let short: Vec<char> = abbr
        .chars()
        .map(formulas::figure)
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    let letters: Vec<char> = short
        .iter()
        .copied()
        .filter(|c| c.is_alphabetic())
        .collect();
    if letters.len() < short.len() {
        if let Some(name) = formulas::name_before(abbr, text) {
            return Some(name.to_string());
        }
        if letters.len() == 1 {
            return gas(abbr, text);
        }
    }
    // At least so many letters begin a word: half of them, or half of the capitals ("DeepONet").
    let capitals = abbr.chars().filter(|c| c.is_uppercase()).count();
    let found = spelled(&short, capitals, text)
        .or_else(|| (letters.len() < short.len()).then(|| spelled(&letters, capitals, text))?)?;
    // A word is not told by itself ("FNO (FNO-FT)").
    let own = |w: &str| key(w) == key(abbr);
    if found.split([' ', '-']).any(own) {
        return None;
    }
    // The number of a page or a line that a break put between the words.
    let number = |w: &&str| w.chars().all(|c| c.is_ascii_digit());
    Some(
        if letters.len() == short.len() && found.split(' ').any(|w| number(&w)) {
            let words: Vec<&str> = found.split(' ').filter(|w| !number(w)).collect();
            words.join(" ")
        } else {
            found
        },
    )
}

/// The word before "(H2)": "hydrogen".
fn gas(abbr: &str, text: &str) -> Option<String> {
    let (_, name) = GASES.iter().find(|(f, _)| *f == key(abbr))?;
    let word = text.rsplit(|c: char| !c.is_alphanumeric()).next()?;
    word.eq_ignore_ascii_case(name).then(|| word.to_string())
}

fn spelled(short: &[char], capitals: usize, text: &str) -> Option<String> {
    let long: Vec<char> = text.chars().collect();
    let begins = |i: usize| i == 0 || !long[i - 1].is_alphanumeric();
    let mut at = long.len();
    for (n, c) in short.iter().enumerate().rev() {
        loop {
            at = at.checked_sub(1)?;
            // A definition stands in one sentence, and is words, not mathematics.
            if matches!(long[at], '.' | ';' | '(' | ')' | ':')
                || matches!(
                    long[at],
                    '=' | '+' | '−' | '<' | '>' | '\u{2190}'..='\u{22FF}'
                )
                || long[at].is_control() && !long[at].is_whitespace()
            {
                return None;
            }
            if long[at].to_lowercase().eq([*c]) && (n > 0 || begins(at)) {
                break;
            }
        }
    }
    let found: String = long[at..].iter().collect();
    let words = found
        .split(|c: char| c.is_whitespace() || c == '-')
        .filter(|w| !w.is_empty())
        .count();
    let most = (short.len() + 5).min(2 * short.len());
    let squashed = crate::squash(&found);
    // Words are longer than their letters, and more than one; most letters begin a word, each
    // letter once, or every word begins with one ("hyperparameter optimization", HPOPT).
    let mut left = short.to_vec();
    let (mut all, mut first) = (0, 0);
    for c in squashed
        .split(|c: char| !c.is_alphanumeric())
        .filter_map(|w| w.chars().next())
        .flat_map(char::to_lowercase)
    {
        all += 1;
        if let Some(i) = left.iter().position(|l| *l == c) {
            left.remove(i);
            first += 1;
        }
    }
    (words >= 2
        && words <= most
        && tight(short, &squashed)
        && (2 * first >= short.len().min(capitals.max(2)) || first == all)
        && squashed.len() > short.len() + 2)
        .then_some(squashed)
}

/// Words that give a name no letter of their own.
const SMALL: &[&str] = &[
    "a", "an", "and", "as", "at", "by", "for", "from", "in", "into", "of", "on", "or", "the", "to",
    "via", "with",
];

/// Whether what follows an abbreviation in a bracket is another one: "(CAT, SOD, `GPx`)".
fn in_a_list(rest: &str) -> bool {
    rest.strip_prefix([',', ';']).is_some_and(|r| {
        let next = r.split([',', ';', ')', ']']).next().unwrap_or_default();
        definable(next).is_some_and(|n| n.chars().filter(|c| c.is_uppercase()).count() >= 2)
    })
}

/// How well letters fit the words they are said to stand for, the first at the beginning of the
/// first: how many words that count give no letter, and how many letters stand inside a word.
/// The best way to put them, words before letters. None when they do not fit at all.
fn fit(abbr: &str, words: &str) -> Option<(usize, usize)> {
    let short: Vec<char> = abbr
        .chars()
        .map(formulas::figure)
        .filter(|c| c.is_alphabetic())
        .flat_map(char::to_lowercase)
        .collect();
    fit_letters(&short, words)
}

fn fit_letters(short: &[char], words: &str) -> Option<(usize, usize)> {
    let words = words.to_lowercase();
    // For each number of letters placed: the least (words without a letter, letters inside).
    let mut best: Vec<Option<(usize, usize)>> = vec![None; short.len() + 1];
    best[0] = Some((0, 0));
    // The parts of "X-ray" are one word here: it is told when one of them is.
    for (nth, word) in words.split_whitespace().enumerate() {
        let counts = nth == 0
            || (!SMALL.contains(&word.trim_matches(|c: char| !c.is_alphanumeric()))
                && word.chars().filter(|c| c.is_alphabetic()).count() > 1);
        // With a letter of this word placed, and without one.
        let mut with: Vec<Option<(usize, usize)>> = vec![None; short.len() + 1];
        let mut before = ' ';
        for c in word.chars() {
            for n in (0..short.len()).rev() {
                if short[n] != c {
                    continue;
                }
                let inside = usize::from(before.is_alphanumeric());
                let from = [best[n], with[n]].into_iter().flatten().min();
                if let Some((missed, inner)) = from
                    && (n > 0 || (nth == 0 && inside == 0))
                {
                    let now = (missed, inner + inside);
                    with[n + 1] = Some(with[n + 1].map_or(now, |w| w.min(now)));
                }
            }
            before = c;
        }
        for (b, w) in best.iter_mut().zip(with) {
            let without = b.map(|(m, i)| (m + usize::from(counts), i));
            *b = [without, w].into_iter().flatten().min();
        }
    }
    best[short.len()]
}

/// Whether the words are what the letters stand for, and do not just hold them: every word that
/// counts gives a letter, or nearly all letters begin a word ("Fourier transform infrared
/// spectroscopy", FTIR). Of a list each word gives one, and none is an abbreviation itself.
fn tight(short: &[char], words: &str) -> bool {
    let letters: Vec<char> = short
        .iter()
        .copied()
        .filter(|c| c.is_alphabetic())
        .collect();
    let Some((missed, inner)) = fit_letters(&letters, words) else {
        return false;
    };
    if words.contains([',', '/']) {
        return (missed, inner) == (0, 0)
            && !words
                .split(|c: char| !c.is_alphanumeric())
                .any(|w| abbreviation(w).is_some());
    }
    match missed {
        0 => true,
        1 => 4 * inner <= letters.len(),
        _ => inner == 0 && 3 * missed <= letters.len(),
    }
}

/// One long word that holds all the letters, right before the bracket: "peroxidase (POD)".
fn one_word(abbr: &str, before: &str) -> Option<String> {
    let word = before
        .trim_end()
        .rsplit(|c: char| !c.is_alphanumeric())
        .next()?;
    let letters = abbr.chars().filter(|c| c.is_uppercase()).count();
    (letters == abbr.chars().count()
        && letters >= 2
        && word.chars().count() >= 7.max(3 * letters - 1)
        && !word.ends_with("ly")
        && word.chars().skip(1).all(char::is_lowercase)
        && fit(abbr, word).is_some())
    .then(|| word.to_string())
}

/// The best written of the same words: a line that ends in "physics-" gives "physicsinformed" at one
/// place and "physics-informed" at another. `first` is the one that counts.
#[must_use]
pub fn best_written(first: &str, others: &[String]) -> String {
    let parts = |s: &str| {
        s.split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .count()
    };
    others
        .iter()
        .filter(|o| says(o, first) && says(first, o))
        .fold(
            first,
            |best, o| {
                if parts(o) > parts(best) { o } else { best }
            },
        )
        .to_string()
}

/// The same words, whatever the case, the hyphens or the number ("networks" and "Network").
#[must_use]
pub fn says(text: &str, words: &str) -> bool {
    let fold = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let words = fold(words);
    fold(text).contains(words.strip_suffix('s').unwrap_or(&words))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the text around `abbr` defines it as.
    fn defined(abbr: &str, before: &str, after: &str) -> Option<String> {
        definitions(&format!("{before}{abbr}{after}"))
            .into_iter()
            .find(|d| d.short == abbr)
            .map(|d| d.long)
    }

    #[test]
    fn what_is_an_abbreviation() {
        for (s, a) in [
            ("PVC", "PVC"),
            (" PINNs ", "PINN"),
            ("(LES)", "LES"),
            ("SCPINN", "SCPINN"),
            ("UMAP-2", "UMAP-2"),
            ("DeepONet", ""),
            ("policy", ""),
            ("MDP model", ""),
            ("A", ""),
            ("3D", ""),
        ] {
            assert_eq!(abbreviation(s).unwrap_or_default(), a, "{s}");
        }
    }

    #[test]
    fn the_words_before_the_brackets() {
        for (abbr, before, words) in [
            (
                "PVC",
                "forms a precessing vortex core (",
                "precessing vortex core",
            ),
            (
                "SCPINN",
                "we propose the strongly-constrained physics-informed neural network (",
                "strongly-constrained physics-informed neural network",
            ),
            (
                "MDP",
                "modelled as a Markov Decision  Process (",
                "Markov Decision Process",
            ),
            (
                "FFT",
                "with the fast Fourier transform (",
                "fast Fourier transform",
            ),
            (
                "CRM",
                "the NASA Common Research Model (",
                "Common Research Model",
            ),
        ] {
            assert_eq!(
                defined(abbr, before, ") of").as_deref(),
                Some(words),
                "{abbr}"
            );
        }
        assert_eq!(
            defined("PINN", "physics-informed neural networks (", "s) are").as_deref(),
            Some("physics-informed neural networks")
        );
    }

    #[test]
    fn the_words_in_the_brackets() {
        assert_eq!(
            defined("LES", "compared with ", " (large eddy simulation) and").as_deref(),
            Some("large eddy simulation")
        );
        assert_eq!(
            defined("LES", "the ", " (see the large eddy simulation)"),
            None
        );
        assert_eq!(defined("LES", "the ", " (Smith et al., 2020)"), None);
    }

    #[test]
    fn abbreviations_of_a_text() {
        assert_eq!(
            all("The SS and SFS (see PINNs, SS) of Fig. 3 in 2D", 9),
            ["SS", "SFS", "PINN"]
        );
        assert_eq!(all("AB CD EF", 2), ["AB", "CD"]);
    }

    #[test]
    fn an_answer_says_what_the_paper_says() {
        let known = [
            ("SS".to_string(), "self-steepening".to_string()),
            (
                "SFS".to_string(),
                "Raman soliton self-frequency shift".to_string(),
            ),
            ("PVC".to_string(), "precessing vortex core".to_string()),
        ];
        let right = "It has self-steepening (SS). The SS grows (see Fig. 3).";
        assert_eq!(faithful(right, &known), (right.to_string(), 0, false));
        assert_eq!(
            faithful("It has stimulated scattering (SS) and loss.", &known),
            ("It has self-steepening (SS) and loss.".to_string(), 0, true)
        );
        assert_eq!(
            faithful("SS (stimulated scattering) grows.", &known).0,
            "SS (self-steepening) grows."
        );
        assert_eq!(
            faithful(
                "It falls. It has stimulated four-wave mixing (SFS).",
                &known
            ),
            ("It falls.".to_string(), 1, true),
            "letters that do not fit cannot be replaced"
        );
        assert_eq!(
            faithful("PVC stands for a strong vortex.", &known),
            (String::new(), 1, true)
        );
        for same in [
            "The Precessing Vortex Cores (PVCs) are strong.",
            "PVC (see Fig. 2) is strong.",
            "The CLASS (see above) is SS.",
            "PVC stands for precessing vortex core.",
        ] {
            assert_eq!(faithful(same, &known), (same.to_string(), 0, false));
        }
    }

    #[test]
    fn nothing_is_made_up() {
        assert_eq!(defined("PVC", "the pressure was low (", ") and"), None);
        assert_eq!(defined("PVC", "see the flow. Core (", ")"), None);
        assert_eq!(defined("PVC", "the PVC is", " strong"), None);
        assert_eq!(defined("SI", "units are used (", ")"), None);
    }

    #[test]
    fn a_word_broken_at_a_line_is_written_whole() {
        let seen = [
            "physicsinformed neural networks".to_string(),
            "physics-informed neural networks".to_string(),
            "partially informed neural networks".to_string(),
        ];
        assert_eq!(best_written(&seen[0], &seen), seen[1]);
        assert_eq!(best_written(&seen[2], &seen), seen[2]);
        assert_eq!(best_written("Gaussian process", &[]), "Gaussian process");
    }

    #[test]
    fn the_same_words_in_another_form() {
        assert!(says(
            "FNO stands for Fourier Neural Operator.",
            "Fourier neural operators"
        ));
        assert!(!says(
            "FNO stands for a network.",
            "Fourier neural operators"
        ));
    }

    fn found(text: &str) -> Vec<(String, String)> {
        meanings(text)
            .into_iter()
            .map(|d| (d.short, d.long))
            .collect()
    }

    #[test]
    fn a_capital_with_a_figure_is_defined_by_the_paper_only() {
        for (text, short, long) in [
            ("We burn hydrogen (H2) with air.", "H2", "hydrogen"),
            ("We burn hydrogen (H 2 ) with air.", "H2", "hydrogen"),
            ("We burn H₂ (hydrogen) with air.", "H₂", "hydrogen"),
            (
                "Much carbon dioxide (CO2) is made.",
                "CO2",
                "carbon dioxide",
            ),
            ("Much methane (CH4) is made.", "CH4", "methane"),
            (
                "the global warming potential (GWP100) of it",
                "GWP100",
                "global warming potential",
            ),
        ] {
            assert_eq!(found(text), [(short.to_string(), long.to_string())]);
        }
        for text in [
            "as before (H2)",
            "the space H2 is large",
            "it is high (H2) there",
            "our second hypothesis (H2) holds",
            "the indicators (I2) grow",
        ] {
            assert_eq!(found(text), [], "{text}");
        }
    }

    #[test]
    fn capitals_in_the_middle_of_a_word() {
        let t = "A deep operator network (DeepONet) and scientific machine learning (sciML). \
                 With hyperparameter optimization (HPOPT). A contract for difference (CfD).";
        let got: Vec<String> = found(t).into_iter().map(|x| x.1).collect();
        assert_eq!(
            got,
            [
                "deep operator network",
                "scientific machine learning",
                "hyperparameter optimization",
                "contract for difference"
            ]
        );
    }

    #[test]
    fn each_meaning_once_and_both_when_there_are_two() {
        let t = "The petal length (PL) is short. A piecewise linear (PL) fit. Petal Lengths (PLs). \
                 Quasi-Monte Carlo (QMC), randomized QMC (RQMC), Randomized Quasi-Monte Carlo (RQMC). \
                 Nested uniform scramble (NUS), nested uniform scrambling (NUS).";
        assert_eq!(
            found(t),
            [
                ("PL", "petal length"),
                ("PL", "piecewise linear"),
                ("QMC", "Quasi-Monte Carlo"),
                ("RQMC", "randomized QMC"),
                ("NUS", "Nested uniform scramble"),
            ]
            .map(|(a, b)| (a.to_string(), b.to_string()))
        );
        let two = "A contract for difference (CfD) pays. Computational fluid dynamics (CFD) runs. \
                   Contracts for difference (CFDs) pay.";
        assert_eq!(found(two).len(), 2);
        assert_eq!(
            found("A linear matrix 21 scrambling (LMS) and linear matrix scrambling (LMS)."),
            [("LMS".to_string(), "linear matrix scrambling".to_string())]
        );
    }

    #[test]
    fn the_spelling_the_paper_uses_comes_first() {
        let both = definitions(
            "A contract for difference (CfD) pays. Computational fluid dynamics (CFD) runs.",
        );
        let of = |abbr: &str, found: &[Definition]| meaning_of(abbr, found).unwrap_or_default();
        assert_eq!(of("CFD", &both), "Computational fluid dynamics");
        assert_eq!(of("CfD", &both), "contract for difference");
        assert_eq!(of("CFD", &both[..1]), "contract for difference");
        assert_eq!(of("LES", &both), "");
    }

    #[test]
    fn one_spelling_of_an_abbreviation() {
        for (a, b) in [("CfD", "CFD"), ("PINNs", "PINN"), ("H₂", "H2")] {
            assert_eq!(key(a), key(b));
        }
        assert_ne!(key("LES"), key("LE"));
    }

    #[test]
    fn a_list_and_words_that_only_hold_the_letters_define_nothing() {
        for text in [
            "Changes in antioxidant biomarkers (CAT, SOD, GPx) were seen.",
            "Changes in antioxidant biomarkers (CAT) were seen.",
            "Changes in activity (CAT, SOD) were seen.",
            "We measured GST, CAT, SOD, glutathione (GSH) here.",
            "The rate of loans, taxes and interest (RTI) rose.",
            "A set of filters, pumps and tanks (SPT) is used.",
        ] {
            assert_eq!(found(text), [], "{text}");
        }
    }

    #[test]
    fn a_list_whose_every_word_gives_its_letter_defines() {
        for (text, long) in [
            (
                "The strengths, weaknesses, opportunities and threats (SWOT) are listed.",
                "strengths, weaknesses, opportunities and threats",
            ),
            (
                "Data are Findable, Accessible, Interoperable and Reusable (FAIR).",
                "Findable, Accessible, Interoperable and Reusable",
            ),
            (
                "the activity of superoxide dismutase (SOD, EC 1.15.1.1) rose",
                "superoxide dismutase",
            ),
        ] {
            assert_eq!(
                found(text).first().map(|d| d.1.as_str()),
                Some(long),
                "{text}"
            );
        }
    }

    #[test]
    fn names_with_a_word_that_gives_no_letter_stay_found() {
        for (short, long) in [
            ("CMIP6", "Coupled Model Intercomparison Project Phase 6"),
            ("RCT", "randomized controlled clinical trial"),
            ("FTIR", "Fourier transform infrared spectroscopy"),
            ("XPS", "X-ray photoelectron spectroscopy"),
            ("EDS", "energy-dispersive X-ray spectroscopy"),
            ("DNA", "deoxyribonucleic acid"),
            ("ELISA", "enzyme-linked immunosorbent assay"),
            (
                "STROBE",
                "Strengthening the Reporting of Observational Studies in Epidemiology",
            ),
            (
                "PRISMA",
                "Preferred Reporting Items for Systematic Reviews and Meta-Analyses",
            ),
            ("GDP", "gross domestic product"),
        ] {
            let text = format!("with {long} ({short}) as before");
            assert_eq!(found(&text), [(short.to_string(), long.to_string())]);
        }
    }

    #[test]
    fn one_word_can_hold_all_the_letters() {
        for (short, long) in [
            ("POD", "peroxidase"),
            ("CAT", "catalase"),
            ("MDA", "malondialdehyde"),
            ("PV", "photovoltaics"),
        ] {
            let text = format!("the activity of {long} ({short}) rose");
            assert_eq!(found(&text), [(short.to_string(), long.to_string())]);
        }
        for text in [
            "it rose significantly (SG) there",
            "a protein (PRT) there",
            "the temperature (TPR, CAT, SOD) there",
            "a photograph (PH2) there",
        ] {
            assert_eq!(found(text), [], "{text}");
        }
    }

    #[test]
    fn mathematics_and_the_word_itself_define_nothing() {
        for text in [
            "with FNO (FNO-FT) as before",
            "factors here. FAO (factors for Swedish conditions) gives",
            "the uNN ∈ V NN such (uNN) that",
            "K, F = holds by (KFh)",
            "see it (Smith et al., 2020)",
        ] {
            assert_eq!(found(text), [], "{text}");
        }
    }

    #[test]
    fn the_abbreviation_right_after_a_known_name() {
        for (rest, name, short) in [
            (" (POD) of", "proper orthogonal decomposition", "POD"),
            (" (PODs)", "proper orthogonal decomposition", "POD"),
            (" (DeepONet)", "deep operator network", "DeepONet"),
            (" (AE)", "autoencoder", "AE"),
            (" (RL)", "deep reinforcement learning", ""),
            (" (M2)", "model of heat", ""),
            (" and (POD)", "proper orthogonal decomposition", ""),
        ] {
            assert_eq!(right_after(rest, name).unwrap_or_default(), short, "{rest}");
        }
    }
}
