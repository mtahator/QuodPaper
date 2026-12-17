//! A paper's profile (design §16.2, E3): paragraphs, equations, method mentions, terms and
//! sources, from what the facade gathered ([`PaperText`]). Pure: vectors are added by the facade.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use ep_connections_contract::PaperId;
use ep_connections_contract::profile::{
    EquationFrom, Mention, PROFILE_VERSION, PaperText, ParagraphRole, Profile, ProfileEquation,
    SourceKey, TextParagraph,
};

use crate::names::{self, is_stop, key};
use crate::signature::{self, Family};

/// Names the engine already knows (registry and packs), by key.
#[derive(Debug, Default, Clone)]
pub struct KnownNames {
    keys: HashMap<String, String>,
    longest: usize,
}

impl KnownNames {
    /// From names (any spelling); each is kept under its key.
    #[must_use]
    pub fn new<'a>(names: impl IntoIterator<Item = &'a str>) -> Self {
        let mut k = Self::default();
        for n in names {
            k.add(n);
        }
        k
    }

    /// Add one name.
    pub fn add(&mut self, name: &str) {
        let kk = key(name);
        let n = kk.split(' ').count();
        // One-word names are too loose to find in running text ("filter", "kriging" is fine
        // but rare); they are kept only when long and specific.
        if kk.is_empty() || (n == 1 && kk.len() < 7) {
            return;
        }
        self.longest = self.longest.max(n);
        self.keys.entry(kk).or_insert_with(|| name.to_owned());
    }

    /// How many names.
    #[must_use]
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// No names.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    fn get(&self, k: &str) -> Option<&String> {
        self.keys.get(k)
    }
}

/// Last words of a method name (design §16.2).
const HEADS: &[&str] = &[
    "method",
    "algorithm",
    "decomposition",
    "analysis",
    "filter",
    "transform",
    "transformation",
    "regression",
    "sampling",
    "sampler",
    "scheme",
    "annealing",
    "propagation",
    "backpropagation",
    "estimator",
    "expansion",
    "iteration",
    "solver",
    "quadrature",
    "interpolation",
    "kriging",
    "network",
    "process",
    "descent",
    "programming",
    "simulation",
    "machine",
    "differentiation",
    "factorization",
    "factorisation",
    "elimination",
    "integration",
    "approximation",
    "technique",
    "procedure",
    "formulation",
    "optimization",
    "optimisation",
    "carlo",
    "boltzmann",
    "clustering",
    "learning",
    "model",
];

/// Modifiers that do not make a method name ("a novel numerical method" is no name).
const GENERIC: &[&str] = &[
    "new",
    "novel",
    "proposed",
    "present",
    "our",
    "this",
    "that",
    "same",
    "following",
    "above",
    "simple",
    "standard",
    "classical",
    "classic",
    "traditional",
    "conventional",
    "existing",
    "popular",
    "common",
    "numerical",
    "efficient",
    "robust",
    "accurate",
    "fast",
    "general",
    "different",
    "other",
    "various",
    "several",
    "many",
    "such",
    "previous",
    "current",
    "known",
    "modified",
    "improved",
    "alternative",
    "specific",
    "particular",
    "original",
    "main",
    "basic",
    "typical",
    "suitable",
    "appropriate",
    "statistical",
    "computational",
    "iterative",
    "analytical",
    "analytic",
    "data",
    "mathematical",
    "physical",
    "theoretical",
    "experimental",
    "linear",
    "nonlinear",
    "full",
    "whole",
    "first",
    "second",
    "final",
    "overall",
    "entire",
    "global",
    "local",
    "further",
    "detailed",
    "careful",
    "sensitivity",
    "error",
    "performance",
    "convergence",
    "stability",
    "parameter",
    "regression",
    "machine",
    "deep",
    "neural",
];

/// Words that end a name to the left: determiners, prepositions, verbs that come before one.
fn stops_name(w: &str) -> bool {
    is_stop(w)
        || matches!(
            w,
            "apply"
                | "applies"
                | "applied"
                | "employ"
                | "employs"
                | "employed"
                | "adopt"
                | "adopted"
                | "adopts"
                | "called"
                | "named"
                | "termed"
                | "known"
                | "implement"
                | "implemented"
                | "implements"
                | "solve"
                | "solved"
                | "solves"
                | "perform"
                | "performed"
                | "performs"
                | "combine"
                | "combined"
                | "compare"
                | "compared"
                | "develop"
                | "developed"
                | "introduce"
                | "introduced"
                | "describe"
                | "described"
                | "discuss"
                | "discussed"
                | "review"
                | "reviewed"
                | "propose"
                | "consider"
                | "considered"
                | "follow"
                | "followed"
                | "standard"
                | "follows"
                | "including"
                | "include"
                | "includes"
                | "choose"
                | "select"
                | "similar"
                | "change"
                | "introduction"
                | "conclusion"
                | "summary"
                | "abstract"
                | "chapter"
                | "appendix"
                | "whose"
                | "any"
                | "each"
                | "every"
                | "both"
                | "either"
                | "neither"
                | "via"
                | "like"
                | "unlike"
                | "versus"
                | "than"
                | "towards"
                | "toward"
                | "make"
                | "makes"
                | "made"
                | "give"
                | "gives"
                | "gave"
                | "based"
                | "require"
                | "requires"
                | "required"
                | "need"
                | "needs"
                | "needed"
                | "allow"
                | "allows"
        )
}

/// Equations a text may name, with their usual form (design §16.2, item 3).
const NAMED: &[(&[&str], &str)] = &[
    (
        &[
            "laplace equation",
            "laplace s equation",
            "equation of laplace",
        ],
        r"\nabla^2 u = 0",
    ),
    (
        &["poisson equation", "poisson s equation"],
        r"\nabla^2 u = f",
    ),
    (&["helmholtz equation"], r"\nabla^2 u + k^2 u = 0"),
    (
        &[
            "heat equation",
            "heat conduction equation",
            "diffusion equation",
            "heat diffusion equation",
            "fourier heat equation",
        ],
        r"\frac{\partial u}{\partial t} = \alpha \nabla^2 u",
    ),
    (
        &[
            "steady heat conduction",
            "steady state heat conduction",
            "steady heat equation",
        ],
        r"\nabla^2 u + q = 0",
    ),
    (
        &["wave equation"],
        r"\frac{\partial^2 u}{\partial t^2} = c^2 \nabla^2 u",
    ),
    (
        &["schrodinger equation"],
        r"i \hbar \frac{\partial \psi}{\partial t} = - \frac{\hbar^2}{2m} \nabla^2 \psi",
    ),
];

/// The usual LaTeX of the equations a text names.
#[must_use]
pub fn named_forms() -> Vec<(&'static str, &'static str)> {
    NAMED
        .iter()
        .flat_map(|(names, latex)| names.iter().map(move |n| (*n, *latex)))
        .collect()
}

/// The sentences of a text, as byte ranges, word for word. A full stop after a common
/// abbreviation ("e.g.", "et al.", "Eq.", "Fig.") or an initial does not end a sentence.
#[must_use]
pub fn sentences(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if (c == b'.' || c == b'?' || c == b'!')
            && b.get(i + 1) == Some(&b' ')
            && b.get(i + 2)
                .is_some_and(|n| n.is_ascii_uppercase() || *n == b'(' || *n == b'[')
        {
            let before = &text[start..i];
            let last = before
                .rsplit(|ch: char| ch.is_whitespace())
                .next()
                .unwrap_or("");
            let abbrev = matches!(
                last.to_ascii_lowercase().as_str(),
                "e.g"
                    | "i.e"
                    | "al"
                    | "eq"
                    | "eqs"
                    | "fig"
                    | "figs"
                    | "ref"
                    | "refs"
                    | "sec"
                    | "vs"
                    | "cf"
                    | "no"
                    | "approx"
                    | "resp"
                    | "etc"
                    | "dr"
                    | "prof"
            ) || (last.len() == 1 && last.chars().all(|ch| ch.is_ascii_uppercase()));
            if !abbrev {
                out.push((start, i + 1));
                start = i + 2;
            }
        }
        i += 1;
    }
    if start < text.len() {
        let rest = text[start..].trim_end();
        if !rest.is_empty() {
            out.push((start, start + rest.len()));
        }
    }
    out
}

/// A token of a sentence: its text as written, its byte range, and its lower-case form.
#[derive(Debug, Clone)]
struct Token<'a> {
    text: &'a str,
    start: usize,
    end: usize,
    low: String,
}

fn tokens(s: &str) -> Vec<Token<'_>> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in s.char_indices() {
        let part = c.is_alphanumeric() || matches!(c, '-' | '–' | '\'' | '’' | '\u{ad}');
        match (part, start) {
            (true, None) => start = Some(i),
            (false, Some(st)) => {
                push_token(&mut out, s, st, i);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(st) = start {
        push_token(&mut out, s, st, s.len());
    }
    out
}

fn push_token<'a>(out: &mut Vec<Token<'a>>, s: &'a str, st: usize, mut end: usize) {
    // Trailing apostrophes and dashes are not part of the word.
    while end > st && s[..end].ends_with(['-', '\'', '’', '–']) {
        end -= s[..end].chars().next_back().map_or(1, char::len_utf8);
    }
    if end > st {
        let text = &s[st..end];
        out.push(Token {
            text,
            start: st,
            end,
            low: names::words(text).join(" "),
        });
    }
}

/// A mention found in one sentence.
#[derive(Debug, Clone)]
struct Found {
    name: String,
    key: String,
    short: Option<String>,
    start: usize,
    end: usize,
    /// Found as a known name (registry or packs), not by its shape.
    known: bool,
}

/// A method name in a sentence, by byte range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// Start in the sentence.
    pub start: usize,
    /// End in the sentence.
    pub end: usize,
    /// The name as written.
    pub name: String,
}

/// Method names in one sentence: known names first, then names by their shape.
#[must_use]
pub fn name_spans(sentence: &str, known: &KnownNames) -> Vec<Span> {
    let toks = tokens(sentence);
    let mut found = Vec::new();
    known_mentions(sentence, &toks, known, &mut found);
    shape_mentions(sentence, &toks, &mut found);
    let mut out: Vec<Span> = Vec::new();
    for f in found {
        if out.iter().any(|s| s.start < f.end && f.start < s.end) {
            continue;
        }
        out.push(Span {
            start: f.start,
            end: f.end,
            name: f.name,
        });
    }
    out.sort_by_key(|s| s.start);
    out
}

/// An abbreviation right after the token range: "(POD)" or "(PODs)", whose letters start the
/// name's words.
fn abbreviation(sentence: &str, after: usize, name: &str) -> Option<String> {
    let rest = sentence[after..].trim_start();
    let inner = rest.strip_prefix('(')?;
    let close = inner.find(')')?;
    let ab = inner[..close].trim();
    let ab = ab.strip_suffix('s').unwrap_or(ab);
    if ab.len() < 2
        || ab.len() > 8
        || !ab.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        || ab.chars().filter(char::is_ascii_uppercase).count() < 2
    {
        return None;
    }
    let initials: String = names::words(name)
        .iter()
        .filter_map(|w| w.chars().next())
        .collect();
    let letters: String = ab
        .chars()
        .filter(char::is_ascii_alphabetic)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    // Every letter of the abbreviation in order among the name's letters, the first matching.
    let first_ok = initials.chars().next() == letters.chars().next();
    let mut it = names::words(name).join("");
    let mut ok = first_ok;
    for l in letters.chars() {
        match it.find(l) {
            Some(p) => it = it[p + 1..].to_owned(),
            None => ok = false,
        }
    }
    ok.then(|| ab.to_owned())
}

fn shape_mentions(sentence: &str, toks: &[Token<'_>], out: &mut Vec<Found>) {
    for (i, t) in toks.iter().enumerate() {
        let head = names::singular(&t.low);
        if !HEADS.contains(&head.as_str()) {
            continue;
        }
        // Walk left over modifiers.
        let mut j = i;
        while j > 0 && i - j < 4 {
            let w = &toks[j - 1];
            if stops_name(&w.low)
                || w.low.starts_with(|c: char| c.is_ascii_digit())
                || (w.low.ends_with("ly") && w.low.len() > 4)
                || !sentence[w.end..toks[j].start].trim().is_empty()
            {
                break;
            }
            j -= 1;
        }
        if j == i {
            continue;
        }
        // Drop generic modifiers at the left edge.
        while j < i && GENERIC.contains(&toks[j].low.as_str()) {
            j += 1;
        }
        if j == i {
            continue;
        }
        let name = sentence[toks[j].start..t.end].replace('\u{ad}', "");
        let name = name.as_str();
        let k = key(name);
        if k.split(' ').count() < 2 {
            continue;
        }
        let short = abbreviation(sentence, t.end, name);
        out.push(Found {
            name: name.to_owned(),
            key: k,
            short,
            start: toks[j].start,
            end: t.end,
            known: false,
        });
    }
}

fn known_mentions(sentence: &str, toks: &[Token<'_>], known: &KnownNames, out: &mut Vec<Found>) {
    if known.is_empty() {
        return;
    }
    let mut i = 0;
    while i < toks.len() {
        let mut hit = None;
        for n in (1..=known.longest.min(toks.len() - i)).rev() {
            let span = &sentence[toks[i].start..toks[i + n - 1].end];
            let k = key(span);
            if known.get(&k).is_some() {
                hit = Some((n, span, k));
                break;
            }
        }
        match hit {
            Some((n, span, k)) => {
                let short = abbreviation(sentence, toks[i + n - 1].end, span);
                out.push(Found {
                    name: span.to_owned(),
                    key: k,
                    short,
                    start: toks[i].start,
                    end: toks[i + n - 1].end,
                    known: true,
                });
                i += n;
            }
            None => i += 1,
        }
    }
}

/// Mentions of methods in a paper's paragraphs (design §16.2).
#[must_use]
pub fn mentions(text: &PaperText, known: &KnownNames) -> Vec<Mention> {
    let mut by_key: BTreeMap<String, Mention> = BTreeMap::new();
    let mut shorts: BTreeMap<String, String> = BTreeMap::new();
    let mut known_keys: BTreeSet<String> = BTreeSet::new();
    for p in &text.paragraphs {
        if p.role == ParagraphRole::Other && p.section.to_lowercase().contains("reference") {
            continue;
        }
        for (s, e) in sentences(&p.text) {
            let sentence = &p.text[s..e];
            let toks = tokens(sentence);
            let mut found = Vec::new();
            known_mentions(sentence, &toks, known, &mut found);
            shape_mentions(sentence, &toks, &mut found);
            // Abbreviations seen before.
            for t in &toks {
                if let Some(k) = shorts.get(t.text) {
                    found.push(Found {
                        name: t.text.to_owned(),
                        key: k.clone(),
                        short: None,
                        start: t.start,
                        end: t.end,
                        known: false,
                    });
                }
            }
            let cites = cites_in(sentence, p, text);
            let mut seen = BTreeSet::new();
            for f in found {
                if !seen.insert(f.key.clone()) {
                    continue;
                }
                if f.known {
                    known_keys.insert(f.key.clone());
                }
                if let Some(sh) = &f.short {
                    shorts.entry(sh.clone()).or_insert_with(|| f.key.clone());
                }
                let page = page_of(p, s, e);
                let better = |m: &Mention| rank(p.role) > rank(m.role);
                match by_key.get_mut(&f.key) {
                    Some(m) => {
                        m.count += 1;
                        if m.short.is_none() {
                            m.short.clone_from(&f.short);
                        }
                        if better(m) {
                            sentence.clone_into(&mut m.quote);
                            m.page = page;
                            m.paragraph = p.n;
                            m.role = p.role;
                        }
                        // Every sentence that names it may cite its source.
                        for c in &cites {
                            if !m.cites.contains(c) {
                                m.cites.push(*c);
                            }
                        }
                    }
                    None => {
                        by_key.insert(
                            f.key.clone(),
                            Mention {
                                name: f.name,
                                key: f.key,
                                short: f.short,
                                page,
                                paragraph: p.n,
                                role: p.role,
                                quote: sentence.to_owned(),
                                cites: cites.clone(),
                                count: 1,
                            },
                        );
                    }
                }
            }
        }
    }
    let mut v: Vec<Mention> = by_key
        .into_values()
        .filter(|m| known_keys.contains(&m.key) || sure_shape(m))
        .collect();
    v.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(&b.key)));
    v
}

/// Heads that name a method on their own; the others ("model", "analysis", "technique") need
/// more before a phrase counts as a name.
const STRONG_HEADS: &[&str] = &[
    "method",
    "algorithm",
    "decomposition",
    "filter",
    "transform",
    "regression",
    "scheme",
    "expansion",
    "quadrature",
    "kriging",
    "annealing",
    "backpropagation",
    "sampler",
    "factorization",
    "factorisation",
    "elimination",
    "descent",
    "carlo",
    "boltzmann",
];

/// A name found by its shape only is kept when the text gives its abbreviation, or names it
/// again: twice with a strong head, three times otherwise.
fn sure_shape(m: &Mention) -> bool {
    let head = m.key.rsplit(' ').next().unwrap_or("");
    m.short.is_some() || m.count >= 3 || (m.count >= 2 && STRONG_HEADS.contains(&head))
}

/// How much a paragraph's role says about the paper's own method.
fn rank(r: ParagraphRole) -> u8 {
    match r {
        ParagraphRole::Method => 5,
        ParagraphRole::Abstract => 4,
        ParagraphRole::Data | ParagraphRole::Results => 3,
        ParagraphRole::Conclusion | ParagraphRole::Discussion => 2,
        ParagraphRole::Introduction | ParagraphRole::Other => 1,
        ParagraphRole::Background => 0,
    }
}

/// The page of a sentence: the paragraph's first page (its pages span when it crosses one).
fn page_of(p: &TextParagraph, _s: usize, _e: usize) -> u32 {
    p.pages[0]
}

/// Reference entries cited in a sentence: markers of the paragraph's pages whose text is in it.
fn cites_in(sentence: &str, p: &TextParagraph, text: &PaperText) -> Vec<u32> {
    let mut out = BTreeSet::new();
    for m in &text.markers {
        if m.page < p.pages[0] || m.page > p.pages[1] || m.text.trim().is_empty() {
            continue;
        }
        if sentence.contains(m.text.trim()) {
            out.extend(m.entries.iter().copied());
        }
    }
    out.into_iter().collect()
}

/// Family name as the contract writes it.
#[must_use]
pub fn family_name(f: Family) -> &'static str {
    match f {
        Family::Laplace => "laplace",
        Family::Poisson => "poisson",
        Family::Helmholtz => "helmholtz",
        Family::Diffusion => "diffusion",
        Family::Wave => "wave",
        Family::AdvectionDiffusion => "advection_diffusion",
        Family::Burgers => "burgers",
        Family::NavierStokes => "navier_stokes",
        Family::Stokes => "stokes",
        Family::Schrodinger => "schrodinger",
        Family::OdeIvp => "ode_ivp",
        Family::Eigenproblem => "eigenproblem",
        Family::LinearSystem => "linear_system",
        Family::LeastSquares => "least_squares",
        Family::Unknown => "unknown",
    }
}

/// A sentence of the title block: affiliations, addresses, e-mail.
fn is_front_matter(s: &str) -> bool {
    let l = s.to_lowercase();
    s.contains('@')
        || l.contains("university")
        || l.contains("corresponding author")
        || l.contains("department of")
        || l.contains("institute")
}

/// Does a line of text read as an equation: an `=` and an operator sign.
#[must_use]
pub fn looks_like_equation(line: &str) -> bool {
    let has_eq = line.contains('=');
    let ops = ['∂', '∇', 'Δ', '∆', '²', '∫', '∑'];
    has_eq && line.chars().any(|c| ops.contains(&c)) && line.len() < 200
}

/// The equation of a line without what follows it: "−∆u = g in Ω, (1)" → "−∆u = g".
#[must_use]
pub fn equation_part(line: &str) -> String {
    // The PDF's minus and increment signs are the maths ones.
    let mut s = line.trim().replace('−', "-").replace('∆', "Δ");
    for cut in [
        " in ", " on ", " for ", " where ", " with ", " at ", ",", ";", " (",
    ] {
        if let Some(eq) = s.find('=')
            && let Some(p) = s[eq..].find(cut)
        {
            s.truncate(eq + p);
        }
    }
    s.trim_end_matches(['.', ' ']).to_owned()
}

fn signed(page: u32, from: EquationFrom, latex: &str, quote: &str) -> Option<ProfileEquation> {
    let s = signature::sign(latex).ok()?;
    // A form without any operator (`f = c`) says nothing.
    if s.family == Family::Unknown && !s.normal.contains('(') {
        return None;
    }
    Some(ProfileEquation {
        page,
        from,
        latex: latex.to_owned(),
        quote: quote.to_owned(),
        normal: s.normal,
        hash: s.hash,
        family: family_name(s.family).to_owned(),
        count: 1,
        role: ParagraphRole::Other,
    })
}

/// The equations of a paper: formulas with LaTeX, lines that read as one, and named ones
/// (design §16.2). One per normal form and source, the first kept.
#[must_use]
pub fn equations(text: &PaperText, lines: &[(u32, String)]) -> Vec<ProfileEquation> {
    let mut out: Vec<ProfileEquation> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut keep = |e: ProfileEquation, out: &mut Vec<ProfileEquation>| {
        if seen.insert((e.hash.clone(), e.from as u8)) {
            out.push(e);
        } else if let Some(o) = out
            .iter_mut()
            .find(|o| o.hash == e.hash && o.from == e.from)
        {
            o.count += e.count;
        }
    };
    for f in &text.formulas {
        if let Some(e) = signed(f.page, EquationFrom::Formula, &f.latex, &f.latex) {
            keep(e, &mut out);
        }
    }
    for (page, line) in lines {
        if looks_like_equation(line)
            && let Some(e) = signed(*page, EquationFrom::Text, &equation_part(line), line.trim())
        {
            keep(e, &mut out);
        }
    }
    // A named equation keeps its best sentence: from the method or the abstract before the
    // introduction, short, and not the title block.
    let forms = named_forms();
    let mut named: BTreeMap<String, (i32, ProfileEquation)> = BTreeMap::new();
    for p in &text.paragraphs {
        for (s, e) in sentences(&p.text) {
            let sentence = &p.text[s..e];
            if is_front_matter(sentence) {
                continue;
            }
            let k = format!(" {} ", names::words(sentence).join(" "));
            for (name, latex) in &forms {
                if k.contains(&format!(" {name} "))
                    && let Some(mut eq) = signed(p.pages[0], EquationFrom::Named, latex, sentence)
                {
                    eq.role = p.role;
                    let mut score = i32::from(rank(p.role)) * 10;
                    if sentence.len() > 400 {
                        score -= 30;
                    }
                    if p.n == 0 {
                        score -= 20;
                    }
                    match named.get_mut(&eq.hash) {
                        Some((b, kept)) => {
                            kept.count += 1;
                            if score > *b {
                                let count = kept.count;
                                *kept = eq;
                                kept.count = count;
                                *b = score;
                            }
                        }
                        None => {
                            named.insert(eq.hash.clone(), (score, eq));
                        }
                    }
                }
            }
        }
    }
    for (_, (_, eq)) in named {
        keep(eq, &mut out);
    }
    out
}

/// Term counts of a paper: words of 4 letters or more and two-word phrases, stop words out;
/// the 400 most frequent.
#[must_use]
pub fn terms(text: &PaperText) -> Vec<(String, u32)> {
    let mut c: HashMap<String, u32> = HashMap::new();
    for p in &text.paragraphs {
        if p.section.to_lowercase().contains("reference") {
            continue;
        }
        let w: Vec<String> = names::words(&p.text)
            .into_iter()
            .map(|w| names::singular(&w))
            .collect();
        for (i, x) in w.iter().enumerate() {
            let good =
                |t: &str| t.len() >= 4 && !is_stop(t) && !t.chars().any(|c| c.is_ascii_digit());
            if !good(x) {
                continue;
            }
            *c.entry(x.clone()).or_default() += 1;
            if let Some(y) = w.get(i + 1)
                && good(y)
            {
                *c.entry(format!("{x} {y}")).or_default() += 1;
            }
        }
    }
    let mut v: Vec<(String, u32)> = c.into_iter().filter(|(_, n)| *n >= 2).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v.truncate(400);
    v
}

/// A DOI as a key: lower case, without a resolver prefix.
#[must_use]
pub fn doi_key(doi: &str) -> String {
    let d = doi.trim().to_lowercase();
    let d = d
        .trim_start_matches("https://doi.org/")
        .trim_start_matches("http://dx.doi.org/")
        .trim_start_matches("doi:");
    format!("doi:{}", d.trim_end_matches('.'))
}

/// A title as a key: its words, stop words out.
#[must_use]
pub fn title_key(title: &str) -> String {
    let w: Vec<String> = names::words(title)
        .into_iter()
        .filter(|w| !is_stop(w))
        .collect();
    format!("title:{}", w.join(" "))
}

/// The reference entries as source keys: the DOI, else the arXiv id, else the title.
#[must_use]
pub fn sources(text: &PaperText) -> Vec<SourceKey> {
    let mut v: Vec<SourceKey> = text
        .references
        .iter()
        .filter_map(|r| {
            let key = if let Some(d) = r.doi.as_deref().filter(|d| !d.is_empty()) {
                doi_key(d)
            } else if let Some(a) = r.arxiv.as_deref().filter(|a| !a.is_empty()) {
                format!(
                    "arxiv:{}",
                    a.trim().to_lowercase().split('v').next().unwrap_or("")
                )
            } else {
                let t = r.title.as_deref()?;
                let k = title_key(t);
                if k.split(' ').count() < 3 {
                    return None;
                }
                k
            };
            Some(SourceKey {
                key,
                index: r.index,
            })
        })
        .collect();
    v.sort();
    v.dedup_by(|a, b| a.key == b.key);
    v
}

/// The profile of a paper, without vectors (the facade adds them).
#[must_use]
pub fn profile(
    text: &PaperText,
    lines: &[(u32, String)],
    known: &KnownNames,
    made_ms: i64,
) -> Profile {
    let mut own_keys = Vec::new();
    if let Some(d) = text.doi.as_deref().filter(|d| !d.is_empty()) {
        own_keys.push(doi_key(d));
    }
    if let Some(t) = text.title.as_deref() {
        let k = title_key(t);
        if k.split(' ').count() >= 3 {
            own_keys.push(k);
        }
    }
    Profile {
        paper: text.paper,
        version: PROFILE_VERSION,
        title: text.title.clone(),
        own_keys,
        paragraphs: text.paragraphs.clone(),
        vectors: Vec::new(),
        embedder: None,
        equations: equations(text, lines),
        mentions: mentions(text, known),
        terms: terms(text),
        sources: sources(text),
        markers: text.markers.clone(),
        references: text.references.clone(),
        lines: lines
            .iter()
            .filter(|(_, l)| looks_like_equation(l))
            .cloned()
            .collect(),
        formulas: text.formulas.clone(),
        made_ms,
    }
}

/// The role of a section from its heading and the Knowledge role name (`method`,
/// `introduction`, …), for the facade.
#[must_use]
pub fn role_of(knowledge_role: &str, heading: &str, n: u32) -> ParagraphRole {
    let h = heading.to_lowercase();
    if h.contains("abstract") || (n == 0 && knowledge_role == "other" && h.is_empty()) {
        return ParagraphRole::Abstract;
    }
    match knowledge_role {
        "introduction" => ParagraphRole::Introduction,
        "background" => ParagraphRole::Background,
        "method" => ParagraphRole::Method,
        "data" => ParagraphRole::Data,
        "results" => ParagraphRole::Results,
        "discussion" => ParagraphRole::Discussion,
        "conclusion" => ParagraphRole::Conclusion,
        _ => {
            let m = [
                "method",
                "model",
                "formulation",
                "theory",
                "algorithm",
                "approach",
                "governing",
                "numerical",
                "problem",
            ];
            if m.iter().any(|w| h.contains(w)) {
                ParagraphRole::Method
            } else if h.contains("related work")
                || h.contains("background")
                || h.contains("literature")
            {
                ParagraphRole::Background
            } else {
                ParagraphRole::Other
            }
        }
    }
}

/// A paper id for tests and tools.
#[must_use]
pub fn paper(n: u128) -> PaperId {
    PaperId::from_uuid(uuid::Uuid::from_u128(n))
}

#[cfg(test)]
mod tests;
