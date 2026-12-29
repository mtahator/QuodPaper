//! A paper's profile (design §16.2, E3): paragraphs, equations, method mentions, terms and
//! sources, from what the facade gathered ([`PaperText`]). Pure: vectors are added by the facade.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use ep_connections_contract::PaperId;
use ep_connections_contract::profile::{
    EquationFrom, Mention, PROFILE_VERSION, PaperText, ParagraphRole, Profile, ProfileEquation,
    SourceKey, TextParagraph, Usage,
};
use ep_text::{abbreviations::right_after, ids, sentences, statements};

use crate::names::{self, is_stop, key};
use crate::signature::{self, Family};
use crate::usage::{self, Says, Tally};

/// Names the engine already knows (registry and packs), by key.
#[derive(Debug, Default, Clone)]
pub struct KnownNames {
    keys: HashMap<String, String>,
    /// The first words of each key, one or more but not all of them.
    begins: HashSet<String>,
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
        if self.keys.contains_key(&kk) {
            return;
        }
        for (at, _) in kk.match_indices(' ') {
            self.begins.insert(kk[..at].to_owned());
        }
        self.keys.insert(kk, name.to_owned());
    }

    /// Add names another holds and this one does not.
    pub(crate) fn extend(&mut self, other: Self) {
        self.longest = self.longest.max(other.longest);
        self.begins.extend(other.begins);
        for (k, name) in other.keys {
            self.keys.entry(k).or_insert(name);
        }
    }

    /// The longest name that begins with token `i` of a sentence: its number of tokens and its key.
    fn longest_at(&self, sentence: &str, toks: &[Token<'_>], i: usize) -> Option<(usize, String)> {
        let mut read = names::Reader::default();
        let mut from = toks[i].start;
        let mut hit = None;
        for (n, t) in toks[i..].iter().take(self.longest).enumerate() {
            // A token never ends with an apostrophe, so the text can be cut here.
            read.read(&sentence[from..t.end]);
            from = t.end;
            let k = read.key();
            // No name begins with these words: none is found by reading on.
            if k.rsplit_once(' ')
                .is_some_and(|(begin, _)| !self.begins.contains(begin))
            {
                break;
            }
            if self.keys.contains_key(&k) {
                hit = Some((n + 1, k));
            }
        }
        hit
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

/// Equations a text may name, with their usual form (design §16.2 item 3, §19.2). The names of
/// one row are one equation as different fields call it: a text that names any of them gives
/// the same form, so a paper on groundwater and a paper on heat conduction meet in it.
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
        &[
            "poisson equation",
            "poisson s equation",
            "poisson problem",
            "pressure poisson equation",
        ],
        r"\nabla^2 u = f",
    ),
    (
        &["darcy flow", "darcy equation", "darcy flow equation"],
        r"- \nabla \cdot (k \nabla p) = f",
    ),
    (
        &["helmholtz equation", "reduced wave equation"],
        r"\nabla^2 u + k^2 u = 0",
    ),
    (
        &[
            "screened poisson equation",
            "modified helmholtz equation",
            "debye huckel equation",
            "linearized poisson boltzmann equation",
        ],
        r"\nabla^2 u - k^2 u = 0",
    ),
    (
        &["time independent schrodinger equation"],
        r"- \frac{\hbar^2}{2m} \nabla^2 \psi + V \psi = E \psi",
    ),
    (
        &[
            "heat equation",
            "heat conduction equation",
            "diffusion equation",
            "heat diffusion equation",
            "fourier heat equation",
            "thermal diffusion equation",
            "transient heat conduction",
            "unsteady heat conduction",
            "fick s second law",
            "groundwater flow equation",
        ],
        r"\frac{\partial u}{\partial t} = \alpha \nabla^2 u",
    ),
    (
        &[
            "steady heat conduction",
            "steady state heat conduction",
            "steady heat equation",
            "steady state heat equation",
        ],
        r"\nabla^2 u + q = 0",
    ),
    (
        &[
            "wave equation",
            "acoustic wave equation",
            "d alembert equation",
        ],
        r"\frac{\partial^2 u}{\partial t^2} = c^2 \nabla^2 u",
    ),
    (
        &[
            "schrodinger equation",
            "time dependent schrodinger equation",
        ],
        r"i \hbar \frac{\partial \psi}{\partial t} = - \frac{\hbar^2}{2m} \nabla^2 \psi",
    ),
    (
        &[
            "nonlinear schrodinger equation",
            "gross pitaevskii equation",
        ],
        r"i \hbar \frac{\partial \psi}{\partial t} = - \frac{\hbar^2}{2m} \nabla^2 \psi + g |\psi|^2 \psi",
    ),
    (
        &[
            "advection diffusion equation",
            "convection diffusion equation",
            "advection dispersion equation",
            "convection dispersion equation",
            "drift diffusion equation",
        ],
        r"\frac{\partial u}{\partial t} + \mathbf{v} \cdot \nabla u = D \nabla^2 u",
    ),
    (
        &["burgers equation", "viscous burgers equation"],
        r"\frac{\partial u}{\partial t} + u \frac{\partial u}{\partial x} = \nu \frac{\partial^2 u}{\partial x^2}",
    ),
    (
        &[
            "navier stokes equation",
            "incompressible navier stokes equation",
        ],
        r"\frac{\partial \mathbf{u}}{\partial t} + (\mathbf{u} \cdot \nabla) \mathbf{u} = - \nabla p + \nu \nabla^2 \mathbf{u}",
    ),
    (
        &["stokes equation", "stokes flow", "creeping flow"],
        r"- \nabla p + \mu \nabla^2 \mathbf{u} = 0",
    ),
    // Design §20.8: equations the evaluation's papers solve that had no name here.
    (
        &["allen cahn equation"],
        r"\frac{\partial u}{\partial t} = \epsilon^2 \nabla^2 u - u^3 + u",
    ),
    (
        &["cahn hilliard equation"],
        r"\frac{\partial c}{\partial t} = D \nabla^2 (c^3 - c - \gamma \nabla^2 c)",
    ),
    (
        &[
            "oberbeck boussinesq equation",
            "boussinesq approximation",
            "boussinesq equation of convection",
        ],
        r"\frac{\partial \mathbf{u}}{\partial t} + (\mathbf{u} \cdot \nabla) \mathbf{u} = - \nabla p + \nu \nabla^2 \mathbf{u} + g \beta T",
    ),
    (
        &["hamilton jacobi bellman equation", "hjb equation"],
        r"\frac{\partial V}{\partial t} + H(x, \nabla V) = 0",
    ),
    (
        &[
            "fokker planck equation",
            "kolmogorov forward equation",
            "smoluchowski equation",
        ],
        r"\frac{\partial p}{\partial t} = - \nabla \cdot (\mu p) + D \nabla^2 p",
    ),
    (
        &["korteweg de vries equation", "kdv equation"],
        r"\frac{\partial u}{\partial t} + 6 u \frac{\partial u}{\partial x} + \frac{\partial^3 u}{\partial x^3} = 0",
    ),
    (
        &[
            "compressible euler equation",
            "incompressible euler equation",
        ],
        r"\frac{\partial \mathbf{u}}{\partial t} + (\mathbf{u} \cdot \nabla) \mathbf{u} = - \nabla p",
    ),
    (
        &["maxwell equation", "maxwell s equation"],
        r"\nabla \times \mathbf{E} = - \frac{\partial \mathbf{B}}{\partial t}",
    ),
];

/// Names that hold a name of [`NAMED`] and are another equation: read, they keep the shorter
/// name from being taken ("reaction–diffusion equation" is not the diffusion equation).
const NOT_NAMED: &[&str] = &[
    "reaction diffusion equation",
    "fractional diffusion equation",
    "anomalous diffusion equation",
    "nonlinear diffusion equation",
    "stochastic heat equation",
    "nonlinear wave equation",
    "shallow water wave equation",
];

/// The usual LaTeX of the equations a text names.
#[must_use]
pub fn named_forms() -> Vec<(&'static str, &'static str)> {
    NAMED
        .iter()
        .flat_map(|(names, latex)| names.iter().map(move |n| (*n, *latex)))
        .collect()
}

/// The equations a sentence names, each with the name as the table writes it and its usual
/// form. The longest name wins where names overlap ("Navier–Stokes equations" is not also
/// "Stokes equations"); "equations" reads as "equation".
#[must_use]
pub fn named_in(sentence: &str) -> Vec<(&'static str, &'static str)> {
    let words: Vec<String> = names::words(sentence)
        .into_iter()
        .map(|w| {
            if w == "equations" {
                "equation".to_owned()
            } else {
                w
            }
        })
        .collect();
    // Every name found: (first word, words, name, form).
    let mut found: Vec<(usize, usize, &'static str, Option<&'static str>)> = Vec::new();
    let all = NAMED
        .iter()
        .flat_map(|(ns, latex)| ns.iter().map(move |n| (*n, Some(*latex))))
        .chain(NOT_NAMED.iter().map(|n| (*n, None)));
    for (name, latex) in all {
        // A possessive is not a word of the text ("Fick's" reads as "fick").
        let parts: Vec<&str> = name.split(' ').filter(|p| *p != "s").collect();
        if parts.len() > words.len() {
            continue;
        }
        for at in 0..=words.len() - parts.len() {
            if parts.iter().zip(&words[at..]).all(|(p, w)| p == w) {
                found.push((at, parts.len(), name, latex));
            }
        }
    }
    let inside = |x: &(usize, usize, &str, Option<&str>),
                  y: &(usize, usize, &str, Option<&str>)| {
        y.1 > x.1 && y.0 <= x.0 && x.0 + x.1 <= y.0 + y.1
    };
    let mut out: Vec<(&'static str, &'static str)> = Vec::new();
    for f in &found {
        if found.iter().any(|g| inside(f, g)) {
            continue;
        }
        if let Some(latex) = f.3
            && !out.iter().any(|(n, _)| *n == f.2)
        {
            out.push((f.2, latex));
        }
    }
    out
}

/// An equation family as a reader names it (`navier_stokes` → "Navier–Stokes equations").
#[must_use]
pub fn equation_title(family: &str) -> String {
    match family {
        "laplace" => "Laplace's equation",
        "poisson" => "Poisson's equation",
        "helmholtz" => "Helmholtz equation",
        "diffusion" => "Heat (diffusion) equation",
        "wave" => "Wave equation",
        "advection_diffusion" => "Advection–diffusion equation",
        "burgers" => "Burgers' equation",
        "navier_stokes" => "Navier–Stokes equations",
        "stokes" => "Stokes equations",
        "schrodinger" => "Schrödinger equation",
        "ode_ivp" => "Initial value problem",
        "eigenproblem" => "Eigenvalue problem",
        "linear_system" => "Linear system",
        "least_squares" => "Least-squares problem",
        _ => "Equation of the same form",
    }
    .to_owned()
}

/// Surnames and their like in equation names, as they are written.
const PROPER: &[(&str, &str)] = &[
    ("navier stokes", "Navier–Stokes"),
    ("debye huckel", "Debye–Hückel"),
    ("gross pitaevskii", "Gross–Pitaevskii"),
    ("poisson boltzmann", "Poisson–Boltzmann"),
    ("d alembert", "d'Alembert"),
    ("schrodinger", "Schrödinger"),
    ("laplace", "Laplace"),
    ("poisson", "Poisson"),
    ("helmholtz", "Helmholtz"),
    ("fourier", "Fourier"),
    ("fick", "Fick"),
    ("darcy", "Darcy"),
    ("stokes", "Stokes"),
    ("burgers", "Burgers"),
];

/// A table name as it is shown: "fick s second law" → "Fick's second law", "navier stokes
/// equation" → "Navier–Stokes equation".
#[must_use]
pub fn shown_name(name: &str) -> String {
    // Whole words only; a name already put right is not found again ("stokes" in
    // "Navier–Stokes" is written with a capital by then).
    let mut padded = format!(" {name} ");
    for (plain, proper) in PROPER {
        padded = padded.replace(&format!(" {plain} "), &format!(" {proper} "));
    }
    let name = padded.trim();
    let mut out = String::new();
    for (i, w) in name.split(' ').enumerate() {
        if w == "s" && i > 0 {
            out.push_str("'s");
            continue;
        }
        if i > 0 {
            out.push(' ');
        }
        if i == 0 {
            let mut c = w.chars();
            if let Some(h) = c.next() {
                out.extend(h.to_uppercase());
                out.push_str(c.as_str());
            }
        } else {
            out.push_str(w);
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

/// Words that carry a name on past its head word ("scientific machine learning" is no
/// "scientific machine").
const GOES_ON: &[&str] = &[
    "learning",
    "translation",
    "intelligence",
    "vision",
    "readable",
];

fn shape_mentions(sentence: &str, toks: &[Token<'_>], out: &mut Vec<Found>) {
    for (i, t) in toks.iter().enumerate() {
        let head = names::singular(&t.low);
        if !HEADS.contains(&head.as_str()) {
            continue;
        }
        // "machine learning", "machine translation": the name goes on past the head.
        if toks.get(i + 1).is_some_and(|n| {
            GOES_ON.contains(&n.low.as_str()) && sentence[t.end..n.start].trim().is_empty()
        }) {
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
        let short = right_after(&sentence[t.end..], name);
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
        match known.longest_at(sentence, toks, i) {
            Some((n, k)) => {
                // A leading word the key drops ("the") is not part of the name.
                let last = i + n - 1;
                let mut first = i;
                while first < last && key(&sentence[toks[first + 1].start..toks[last].end]) == k {
                    first += 1;
                }
                let span = &sentence[toks[first].start..toks[last].end];
                let short = right_after(&sentence[toks[last].end..], span);
                out.push(Found {
                    name: span.to_owned(),
                    key: k,
                    short,
                    start: toks[first].start,
                    end: toks[last].end,
                    known: true,
                });
                i += n;
            }
            None => i += 1,
        }
    }
}

/// Abbreviations seen before, or told: under the name of the method when it is known.
fn short_mentions(
    toks: &[Token<'_>],
    shorts: &BTreeMap<String, String>,
    told: &[(String, String)],
    found: &mut Vec<Found>,
) {
    for t in toks {
        let Some(k) = shorts.get(t.text) else {
            continue;
        };
        let name = told.iter().find(|(_, name)| key(name) == *k);
        found.push(Found {
            name: name.map_or(t.text, |(_, name)| name).to_owned(),
            key: k.clone(),
            short: name.map(|(short, _)| short.clone()),
            start: t.start,
            end: t.end,
            known: false,
        });
    }
}

/// The abbreviations that stand for a known method, with its name.
#[must_use]
pub fn method_meanings(meanings: &[(String, String)], known: &KnownNames) -> Vec<(String, String)> {
    meanings
        .iter()
        .filter_map(|(short, long)| Some((short.clone(), known.get(&key(long))?.clone())))
        .collect()
}

/// Whether the paper uses what it names: by its title, then by what all sentences say together.
fn used(m: &Mention, title: &str, tally: Option<Tally>) -> Usage {
    if names::spaced(title).contains(&names::spaced(&m.key)) {
        return Usage::Used;
    }
    tally.map_or(Usage::Unclear, Tally::usage)
}

/// Mentions of methods in a paper's paragraphs (design §16.2).
#[must_use]
pub fn mentions(text: &PaperText, known: &KnownNames) -> Vec<Mention> {
    let mut by_key: BTreeMap<String, Mention> = BTreeMap::new();
    // What an abbreviation stands for in this paper, when that is a known method: it is found by
    // the abbreviation alone, under its name.
    let told = method_meanings(&text.meanings, known);
    let mut shorts: BTreeMap<String, String> = told
        .iter()
        .flat_map(|(s, name)| [s.clone(), format!("{s}s")].map(|s| (s, key(name))))
        .collect();
    let mut known_keys: BTreeSet<String> = BTreeSet::new();
    // How good each name's quote is so far, and what its sentences say together. The page-one
    // header (the title run into the authors) is the worst quote (design §20.7), then a table read
    // as text; the best one says that the paper does it.
    let mut read: BTreeMap<String, (_, Tally)> = BTreeMap::new();
    let title_key = text.title.as_deref().map(names::key).unwrap_or_default();
    for p in &text.paragraphs {
        if p.role == ParagraphRole::Other && p.section.to_lowercase().contains("reference") {
            continue;
        }
        for at in sentences(&p.text) {
            let sentence = &p.text[at];
            // A reference entry inside a paragraph names journals, not methods.
            if bibliography_like(sentence) {
                continue;
            }
            let toks = tokens(sentence);
            let mut found = Vec::new();
            known_mentions(sentence, &toks, known, &mut found);
            shape_mentions(sentence, &toks, &mut found);
            short_mentions(&toks, &shorts, &told, &mut found);
            let cites = cites_in(sentence, p, text);
            let header = is_front_matter(sentence)
                || (title_key.split(' ').count() >= 3
                    && names::key(sentence).contains(title_key.as_str()));
            let numbers = crate::fuse::mostly_numbers(sentence);
            let says = usage::says(sentence, p.role, !cites.is_empty());
            let good = (!header, !numbers, says == Says::Done, rank(p.role));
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
                let page = page_of(p);
                let (was, tally) = read
                    .entry(f.key.clone())
                    .or_insert_with(|| (good, Tally::default()));
                if header || numbers {
                    tally.unread();
                } else {
                    tally.add(says, p.role);
                }
                let better = good > *was;
                *was = good.max(*was);
                if let Some(m) = by_key.get_mut(&f.key) {
                    m.count += 1;
                    if m.short.is_none() {
                        m.short.clone_from(&f.short);
                    }
                    if better {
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
                } else {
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
                            usage: Usage::Unclear,
                            own: false,
                        },
                    );
                }
            }
        }
    }
    let mut v: Vec<Mention> = by_key
        .into_values()
        .filter(|m| known_keys.contains(&m.key) || sure_shape(m))
        .filter(|m| !crate::map::generic(&m.name))
        .collect();
    for m in &mut v {
        m.usage = used(m, &title_key, read.remove(&m.key).map(|(_, tally)| tally));
    }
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

/// What is expanded in a method called an expansion.
const EXPANDED: &[&str] = &[
    "series",
    "taylor",
    "fourier",
    "loeve",
    "loève",
    "chaos",
    "polynomial",
    "asymptotic",
    "perturbation",
    "basis",
    "mode",
    "modal",
    "multipole",
    "eigenfunction",
    "laurent",
    "edgeworth",
    "virial",
    "cluster",
    "harmonic",
    "wavelet",
    "chebyshev",
    "function",
    "query",
    "gradient",
];

/// A name found by its shape only is kept when the text gives its abbreviation, or names it
/// again: twice with a strong head, three times otherwise.
fn sure_shape(m: &Mention) -> bool {
    let mut from_end = m.key.rsplit(' ');
    let head = from_end.next().unwrap_or("");
    // Towns, farms and markets expand too.
    if head == "expansion"
        && m.short.is_none()
        && !from_end.next().is_some_and(|w| EXPANDED.contains(&w))
    {
        return false;
    }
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
fn page_of(p: &TextParagraph) -> u32 {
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
        enhanced: false,
        edited: false,
        confirmed: false,
    })
}

/// The equations of a paper: its formulas, and those it names in a sentence (design §16.2).
/// One per normal form and source, the first kept, a proven one before one that is not. One given
/// only once joins no papers (`fuse::central`): when it is a formula that is not proven that gives
/// it again, this one is kept, so that a link says what it rests on. A line of the text that looks
/// like an equation is not one of them: its levels and fractions are lost, so nobody knows what is
/// printed.
#[must_use]
pub fn equations(text: &PaperText) -> Vec<ProfileEquation> {
    let mut out: Vec<ProfileEquation> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut keep = |e: ProfileEquation, out: &mut Vec<ProfileEquation>| {
        if seen.insert((e.hash.clone(), e.from as u8)) {
            out.push(e);
        } else if let Some(o) = out
            .iter_mut()
            .find(|o| o.hash == e.hash && o.from == e.from)
        {
            let count = o.count + e.count;
            if (e.enhanced || e.edited || e.confirmed) && o.count == 1 {
                // Two that are not proven, by a model and by the person: it rests on both.
                *o = ProfileEquation {
                    enhanced: o.enhanced || e.enhanced,
                    edited: o.edited || e.edited,
                    confirmed: o.confirmed || e.confirmed,
                    ..e
                };
            }
            o.count = count;
        }
    };
    let (proven, open): (Vec<_>, Vec<_>) =
        (text.formulas.iter()).partition(|f| !f.enhanced && !f.edited && !f.confirmed);
    for f in proven.into_iter().chain(open) {
        if let Some(mut e) = signed(f.page, EquationFrom::Formula, &f.latex, &f.latex) {
            (e.enhanced, e.edited, e.confirmed) = (f.enhanced, f.edited, f.confirmed);
            keep(e, &mut out);
        }
    }
    // A named equation keeps its best sentence: from the method or the abstract before the
    // introduction, short, and not the title block.
    let mut named: BTreeMap<String, (i32, ProfileEquation)> = BTreeMap::new();
    for p in &text.paragraphs {
        for at in sentences(&p.text) {
            let sentence = &p.text[at];
            if is_front_matter(sentence) {
                continue;
            }
            for (_, latex) in named_in(sentence) {
                if let Some(mut eq) = signed(p.pages[0], EquationFrom::Named, latex, sentence) {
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

/// A DOI as a key (`doi:…`, in the one spelling of [`ids::doi`]); `None` when it is no DOI.
#[must_use]
pub fn doi_key(doi: &str) -> Option<String> {
    ids::doi(doi).map(|d| format!("doi:{d}"))
}

/// An arXiv id as a key (`arxiv:…`, without its version); `None` when it is no arXiv id.
#[must_use]
pub fn arxiv_key(id: &str) -> Option<String> {
    ids::arxiv(id).map(|a| format!("arxiv:{a}"))
}

/// Are two embedding models the same, whatever their path or extension? Vectors of one model
/// only compare with each other.
#[must_use]
pub fn same_embedder(a: &str, b: &str) -> bool {
    let stem = |s: &str| {
        let s = s.rsplit(['/', '\\']).next().unwrap_or(s).to_lowercase();
        s.strip_suffix(".gguf").map(str::to_owned).unwrap_or(s)
    };
    stem(a) == stem(b)
}

/// Were the vectors of two profiles made by one model?
pub(crate) fn comparable(a: &Profile, b: &Profile) -> bool {
    match (&a.embedder, &b.embedder) {
        (Some(x), Some(y)) => same_embedder(x, y),
        (None, None) => true,
        _ => false,
    }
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
            let id = r
                .doi
                .as_deref()
                .and_then(doi_key)
                .or_else(|| r.arxiv.as_deref().and_then(arxiv_key));
            let key = if let Some(k) = id {
                k
            } else {
                let k = title_key(r.title.as_deref()?);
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

/// Does a text read as a bibliography (design §20.4): years, "et al.", page ranges, volumes and
/// DOIs in most of its lines; at least six such signs in a hundred words, and two in all. A
/// paragraph that cites a work or two in passing does not.
#[must_use]
pub fn bibliography_like(text: &str) -> bool {
    let toks: Vec<&str> = text.split_whitespace().collect();
    if toks.len() < 6 {
        return false;
    }
    let mut signs = 0usize;
    for (i, t) in toks.iter().enumerate() {
        let core = t.trim_matches(|c: char| !c.is_alphanumeric());
        let year = core.len() == 4
            && core.chars().all(|c| c.is_ascii_digit())
            && (core.starts_with("19") || core.starts_with("20"));
        let digits = |x: &str| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit());
        let range = core.split(['–', '-']).collect::<Vec<_>>().as_slice().len() == 2
            && core.split(['–', '-']).all(digits);
        let lower = core.to_lowercase();
        let marker = matches!(lower.as_str(), "vol" | "pp" | "doi" | "proc" | "arxiv")
            || (lower == "al" && i > 0 && toks[i - 1].eq_ignore_ascii_case("et"));
        if year || range || marker {
            signs += 1;
        }
    }
    signs >= 2 && signs * 100 >= toks.len() * 6
}

/// The paragraphs that are the paper's own text: no bibliography ([`bibliography_like`]), and
/// nothing a journal prints around it, with a heading of its own or without one
/// ([`ep_text::statements`]: who wrote which part, funding, where the data are).
fn own_paragraphs(all: &[TextParagraph]) -> Vec<TextParagraph> {
    all.iter()
        .enumerate()
        .filter(|(_, p)| !bibliography_like(&p.text) && !statements::is_heading(&p.section))
        .filter_map(
            |(i, p)| match statements::without(&p.text, 2 * i >= all.len()) {
                Some(text) if text.is_empty() => None,
                Some(text) => Some(TextParagraph { text, ..p.clone() }),
                None => Some(p.clone()),
            },
        )
        .collect()
}

/// The profile of a paper, without vectors (the facade adds them), of its own text only
/// ([`own_paragraphs`]).
#[must_use]
pub fn profile(text: &PaperText, known: &KnownNames, made_ms: i64) -> Profile {
    let own_text = PaperText {
        paragraphs: own_paragraphs(&text.paragraphs),
        ..text.clone()
    };
    let text = &own_text;
    let mut own_keys = Vec::new();
    own_keys.extend(text.doi.as_deref().and_then(doi_key));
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
        equations: equations(text),
        mentions: mentions(text, known),
        terms: terms(text),
        sources: sources(text),
        markers: text.markers.clone(),
        references: text.references.clone(),
        formulas: text.formulas.clone(),
        left_out: 0,
        meanings: text.meanings.clone(),
        said: None,
        made_ms,
    }
}

/// The profile version since which only formulas are kept that may be used.
const CHECKED: u32 = 6;

/// Read the kept profile again with every name now known: its mentions, equations and keys (so
/// that profiles kept from before give the keys of today). The methods a model read as the
/// paper's own stay so.
pub fn relearn(p: &mut Profile, known: &KnownNames) {
    // Formulas of an older profile were kept without a look at their check.
    if p.version < CHECKED {
        p.left_out += p.formulas.len();
        p.formulas.clear();
    }
    let text = p.text();
    let own: Vec<Mention> = p.mentions.iter().filter(|m| m.own).cloned().collect();
    p.mentions = mentions(&text, known);
    for m in own {
        crate::own::take(&mut p.mentions, m);
    }
    crate::own::read(p);
    p.equations = equations(&text);
    p.sources = sources(&text);
    // The paper's DOI is not in the kept text: the kept key is put in today's spelling.
    for k in &mut p.own_keys {
        if let Some(d) = k.strip_prefix("doi:").and_then(doi_key) {
            *k = d;
        }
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
