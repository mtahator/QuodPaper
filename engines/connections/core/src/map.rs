//! The library map (design §17): papers placed in 3D by what they are about, pulled together by
//! their connections, grouped into fields (the clouds) named by what they share, and the methods
//! and equations two papers or more share. Pure and deterministic: the same papers give the same
//! map.
//!
//! What a paper is about is told by the words of its title and its opening paragraphs (§17.5):
//! measured on a library of 22 papers in six topics, their fields matched the person's own
//! folders, where the mean of 40 paragraph vectors put fifteen papers in one field.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use ep_connections_contract::profile::{ParagraphRole, Profile};
use ep_connections_contract::work::{
    LevelName, LibraryMap, MapField, MapLevel, MapMark, MapPaper, MarkKind, MarkUse,
};
use ep_connections_contract::{Edge, EdgeKind, PaperId};

use crate::fuse;
use crate::groups;
use crate::names::{self, is_stop};
use crate::profile::comparable;
use crate::registry::Registry;

/// The version of the map's rules: a kept map is made anew when it changes.
pub const MAP_VERSION: u32 = 3;

/// At most this many method and equation marks.
pub const MAX_MARKS: usize = 16;

/// Cuts with at most this many groups are weighed for the fields.
const MOST_GROUPS: usize = 40;

/// A cut whose mean silhouette is not above this has no fields: the papers form no groups.
const LEAST_SILHOUETTE: f64 = 0.02;

/// How much nearer papers of one finer group are placed, for each level it is a group of.
const NEARER: f64 = 0.65;

/// Words that tell no method or topic apart: a name made of them only ("training process",
/// "baseline model", "network model") is no mark and names no field.
const GENERIC: &[&str] = &[
    "algorithm",
    "analysis",
    "application",
    "approach",
    "approximate",
    "approximation",
    "baseline",
    "classical",
    "common",
    "comparative",
    "computational",
    "conventional",
    "data",
    "existing",
    "experiment",
    "forward",
    "framework",
    "function",
    "general",
    "integration",
    "inverse",
    "iteration",
    "learning",
    "loss",
    "method",
    "model",
    "network",
    "novel",
    "numerical",
    "optimal",
    "optimisation",
    "optimization",
    "parameter",
    "performance",
    "problem",
    "procedure",
    "process",
    "proposed",
    "result",
    "scheme",
    "simple",
    "simulation",
    "solver",
    "standard",
    "step",
    "study",
    "system",
    "task",
    "technique",
    "traditional",
    "train",
    "trained",
    "training",
    "universal",
    "update",
];

/// Words for the way any study is done and written up, whatever its subject: a name made of them
/// and of [`GENERIC`] ones only says what kind of paper it is, or which part of one ("narrative
/// review", "search strategy", "animal model", "supplementary method").
const STUDY: &[&str] = &[
    "animal",
    "clinical",
    "descriptive",
    "experimental",
    "human",
    "literature",
    "mouse",
    "murine",
    "narrative",
    "patient",
    "protocol",
    "qualitative",
    "quantitative",
    "rat",
    "review",
    "search",
    "strategy",
    "supplementary",
    "supplemental",
    "systematic",
];

/// Parts of any paper and tasks of any author, whose words alone say more elsewhere.
const PARTS: &[&str] = &[
    "data collection",
    "data curation",
    "data extraction",
    "data synthesis",
    "eligibility criteria",
    "experimental design",
    "formal analysis",
    "funding acquisition",
    "inclusion criteria",
    "original draft",
    "project administration",
    "quality assessment",
    "sample collection",
    "sample preparation",
    "statistical analysis",
    "statistical method",
    "statistical test",
    "study design",
    "study selection",
    "writing original",
    "writing review",
];

/// Whether a name tells no method or topic apart: every word of it is [`GENERIC`] or of the way
/// any study is done ([`STUDY`]), or it is a part of any paper ([`PARTS`]).
pub(crate) fn generic(name: &str) -> bool {
    let w: Vec<String> = names::words(name)
        .iter()
        .map(|x| names::singular(x))
        .collect();
    !w.is_empty()
        && (w
            .iter()
            .all(|x| GENERIC.contains(&x.as_str()) || STUDY.contains(&x.as_str()))
            || PARTS.contains(&w.join(" ").as_str()))
}

/// Opening paragraphs read for a paper's topic: at most this many, and this many characters.
const OPENING: usize = 3;
const OPENING_CHARS: usize = 2500;

/// The words of a text as `(key, as written)`: the key lower case and singular; stop words,
/// short words and numbers out, and `None` in their place, so no phrase is made across them.
pub(crate) fn keyed_words(text: &str) -> Vec<Option<(String, String)>> {
    let mut out = Vec::new();
    for raw in
        text.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’' || c == '\u{ad}'))
    {
        if raw.is_empty() {
            continue;
        }
        let key: String = names::words(raw).concat();
        let key = names::singular(&key);
        let good = key.chars().count() >= 3
            && !is_stop(&key)
            && !key.chars().any(|c| c.is_ascii_digit())
            && !key.ends_with("ly");
        out.push(good.then(|| (key, raw.trim_matches(['\'', '’']).to_owned())));
    }
    out
}

/// Words and two-word phrases of a text, counted with `weight`.
fn count_words(text: &str, weight: f64, into: &mut BTreeMap<String, f64>) {
    let w = keyed_words(text);
    for (i, x) in w.iter().enumerate() {
        let Some((k, _)) = x else { continue };
        *into.entry(k.clone()).or_default() += weight;
        if let Some(Some((k2, _))) = w.get(i + 1) {
            *into.entry(format!("{k} {k2}")).or_default() += weight;
        }
    }
}

/// A paper's opening: its abstract, else the start of its introduction, else its first
/// paragraphs; at most [`OPENING`] paragraphs and [`OPENING_CHARS`] characters, paragraphs
/// apart by a full stop so no phrase runs across two.
#[must_use]
pub fn opening_text(p: &Profile) -> String {
    let of = |role: ParagraphRole| -> Vec<&str> {
        p.paragraphs
            .iter()
            .filter(|x| x.role == role)
            .take(OPENING)
            .map(|x| x.text.as_str())
            .collect()
    };
    let mut opening = of(ParagraphRole::Abstract);
    if opening.is_empty() {
        opening = of(ParagraphRole::Introduction);
    }
    if opening.is_empty() {
        opening = p
            .paragraphs
            .iter()
            .take(OPENING)
            .map(|x| x.text.as_str())
            .collect();
    }
    let mut out = String::new();
    for t in opening {
        let left = OPENING_CHARS.saturating_sub(out.chars().count());
        if left == 0 {
            break;
        }
        if !out.is_empty() {
            out.push_str(" . ");
        }
        out.extend(t.chars().take(left));
    }
    out
}

/// What a paper is about, as counted words: its title three times, and its opening.
fn topic_words(p: &Profile) -> BTreeMap<String, f64> {
    let mut c = BTreeMap::new();
    if let Some(t) = &p.title {
        count_words(t, 3.0, &mut c);
    }
    count_words(&opening_text(p), 1.0, &mut c);
    c
}

/// The paragraphs of a paper's opening ([`opening_text`]) that have a vector.
fn opening_vectors(p: &Profile) -> Vec<usize> {
    let of = |role: Option<ParagraphRole>| -> Vec<usize> {
        p.paragraphs
            .iter()
            .enumerate()
            .filter(|(_, x)| role.is_none_or(|r| x.role == r))
            .map(|(i, _)| i)
            .take(OPENING)
            .collect()
    };
    [
        Some(ParagraphRole::Abstract),
        Some(ParagraphRole::Introduction),
        None,
    ]
    .into_iter()
    .map(of)
    .find(|v| !v.is_empty())
    .unwrap_or_default()
    .into_iter()
    .filter(|&i| p.vectors.get(i).is_some_and(|v| !v.is_empty()))
    .collect()
}

/// What the papers are grouped by: the words of their titles and openings, the meaning of those
/// same openings, and their links. References two papers share say what they read, not what they
/// are about: links of these alone do not count. The meaning counts when one model read nearly
/// all of them; some with and some without one would part by that.
fn about(profiles: &[Profile], links: HashMap<(usize, usize), f64>) -> groups::About {
    let vectors: Vec<Option<Vec<f64>>> = profiles
        .iter()
        .map(|p| mean_of(p, &opening_vectors(p)).or_else(|| meaning_vector(p)))
        .collect();
    let alike = |a: &Profile| {
        (profiles.iter().zip(&vectors))
            .filter(|(b, v)| v.is_some() && comparable(a, b))
            .count()
    };
    let model = (profiles.iter().zip(&vectors))
        .filter(|(_, v)| v.is_some())
        .map(|(p, _)| (alike(p), p))
        .reduce(|x, y| if y.0 > x.0 { y } else { x })
        .filter(|(n, _)| n * 10 >= profiles.len() * 9)
        .map(|(_, p)| p);
    groups::About {
        words: profiles.iter().map(topic_words).collect(),
        meaning: (profiles.iter().zip(vectors))
            .map(|(p, v)| v.filter(|_| model.is_some_and(|m| comparable(m, p))))
            .collect(),
        links,
    }
}

/// A paper's meaning vector: the unit mean of its telling paragraphs.
#[must_use]
pub fn meaning_vector(p: &Profile) -> Option<Vec<f64>> {
    mean_of(p, &fuse::telling(p))
}

/// The unit mean of these paragraphs' vectors.
pub(crate) fn mean_of(p: &Profile, idx: &[usize]) -> Option<Vec<f64>> {
    let first = p.vectors.get(*idx.first()?)?;
    let mut v = vec![0.0f64; first.len()];
    for &i in idx {
        for (a, b) in v.iter_mut().zip(&p.vectors[i]) {
            *a += f64::from(*b);
        }
    }
    let n = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    (n > 1e-12).then(|| v.into_iter().map(|x| x / n).collect())
}

/// Classical multidimensional scaling into three dimensions (power iteration with deflation).
#[allow(clippy::cast_precision_loss, clippy::needless_range_loop)] // small matrices, by index
#[allow(clippy::many_single_char_names)] // the letters of the method
fn mds(d: &[Vec<f64>]) -> Vec<[f64; 3]> {
    let n = d.len();
    let mut out = vec![[0.0; 3]; n];
    if n < 2 {
        return out;
    }
    // B = -1/2 J D² J.
    let sq: Vec<Vec<f64>> = d
        .iter()
        .map(|r| r.iter().map(|x| x * x).collect())
        .collect();
    let row: Vec<f64> = sq
        .iter()
        .map(|r| r.iter().sum::<f64>() / n as f64)
        .collect();
    let all = row.iter().sum::<f64>() / n as f64;
    let mut b = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..n {
            b[i][j] = -0.5 * (sq[i][j] - row[i] - row[j] + all);
        }
    }
    for k in 0..3 {
        // A fixed start: the same papers give the same axes.
        let mut v: Vec<f64> = (0..n)
            .map(|i| ((i * (k + 3) + 1) as f64).sin() + 0.1 * (k as f64 + 1.0))
            .collect();
        let mut lambda = 0.0;
        for _ in 0..300 {
            let mut w = vec![0.0; n];
            for i in 0..n {
                w[i] = (0..n).map(|j| b[i][j] * v[j]).sum();
            }
            let norm = w.iter().map(|x| x * x).sum::<f64>().sqrt();
            if norm < 1e-12 {
                break;
            }
            lambda = norm;
            v = w.into_iter().map(|x| x / norm).collect();
        }
        // The sign of an axis is free: make the largest part positive.
        let big = v
            .iter()
            .copied()
            .fold(0.0f64, |a, x| if x.abs() > a.abs() { x } else { a });
        if big < 0.0 {
            for x in &mut v {
                *x = -*x;
            }
        }
        let scale = lambda.max(0.0).sqrt();
        for i in 0..n {
            out[i][k] = v[i] * scale;
        }
        for i in 0..n {
            for j in 0..n {
                b[i][j] -= lambda * v[i] * v[j];
            }
        }
    }
    out
}

pub(crate) fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn len(a: [f64; 3]) -> f64 {
    a.iter().map(|x| x * x).sum::<f64>().sqrt()
}

/// Pull connected papers together, keep all a little apart, stay near the MDS places.
#[allow(clippy::needless_range_loop)] // i and j are papers and indexes
#[allow(clippy::many_single_char_names)] // the letters of the method
fn refine(start: &[[f64; 3]], strength: &HashMap<(usize, usize), f64>) -> Vec<[f64; 3]> {
    let n = start.len();
    let spread = start
        .iter()
        .map(|p| len(*p))
        .fold(0.0f64, f64::max)
        .max(1e-6);
    let gap = spread * 0.12;
    let mut x: Vec<[f64; 3]> = start.to_vec();
    for step in 0..200 {
        let rate = 0.05 * (1.0 - f64::from(step) / 200.0);
        let mut f = vec![[0.0; 3]; n];
        for i in 0..n {
            for j in i + 1..n {
                let d = sub(x[j], x[i]);
                let l = len(d).max(1e-9);
                let mut pull = 0.0;
                if let Some(s) = strength.get(&(i, j)) {
                    pull += s * l;
                }
                if l < gap {
                    pull -= (gap - l) * 2.0;
                }
                for k in 0..3 {
                    f[i][k] += pull * d[k] / l;
                    f[j][k] -= pull * d[k] / l;
                }
            }
            for k in 0..3 {
                f[i][k] += 0.3 * (start[i][k] - x[i][k]);
            }
        }
        for i in 0..n {
            for k in 0..3 {
                x[i][k] += rate * f[i][k];
            }
        }
    }
    x
}

/// Places on a plane, in the unit disc (radius 0.9), for distances `d` (design §17.5): MDS on
/// two axes, then stress majorisation (SMACOF), which draws every pair toward its distance as
/// well as a plane allows, papers of one group (`group`) a quarter nearer and of two groups a
/// sixth farther, so groups do not cover each other; then two papers on top of each other are
/// pushed apart, and the whole is centred and scaled like [`place`]. Not the 3D places seen
/// from one side: those hide what the third axis kept apart.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::needless_range_loop
)] // counts and an index into them; a matrix by index
#[allow(clippy::many_single_char_names)] // the letters of the method
pub(crate) fn place_flat(d: &[Vec<f64>], group: &[Option<usize>]) -> Vec<[f64; 2]> {
    let n = d.len();
    if n < 2 {
        return vec![[0.0, 0.0]; n];
    }
    let target: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            (0..n)
                .map(|j| {
                    let k = match (
                        group.get(i).copied().flatten(),
                        group.get(j).copied().flatten(),
                    ) {
                        _ if i == j => 0.0,
                        (Some(a), Some(b)) if a == b => 0.75,
                        (Some(_), Some(_)) => 1.15,
                        _ => 1.0,
                    };
                    d[i][j] * k
                })
                .collect()
        })
        .collect();
    // A fixed start, a hair apart so no two begin on one point.
    let mut x: Vec<[f64; 2]> = mds(&target)
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let a = i as f64 * 2.399;
            [p[0] + 1e-3 * a.cos(), p[1] + 1e-3 * a.sin()]
        })
        .collect();
    let dist = |a: [f64; 2], b: [f64; 2]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
    // The Guttman transform with unit weights: x_i ← (1/n) Σ_j t_ij / |x_i − x_j| · (x_i − x_j).
    for _ in 0..200 {
        let mut next = vec![[0.0; 2]; n];
        for i in 0..n {
            for j in 0..n {
                let l = dist(x[i], x[j]);
                if i != j && l > 1e-12 {
                    let b = target[i][j] / l;
                    next[i][0] += b * (x[i][0] - x[j][0]);
                    next[i][1] += b * (x[i][1] - x[j][1]);
                }
            }
            next[i][0] /= n as f64;
            next[i][1] /= n as f64;
        }
        x = next;
    }
    // No two on top of each other.
    let spread = x
        .iter()
        .map(|p| p[0].hypot(p[1]))
        .fold(0.0f64, f64::max)
        .max(1e-6);
    let gap = spread * 0.08;
    for _ in 0..60 {
        for i in 0..n {
            for j in i + 1..n {
                let l = dist(x[i], x[j]);
                if l < gap {
                    let (ux, uy) = if l > 1e-12 {
                        ((x[j][0] - x[i][0]) / l, (x[j][1] - x[i][1]) / l)
                    } else {
                        let a = (i * 7 + j) as f64;
                        (a.cos(), a.sin())
                    };
                    let push = (gap - l) / 2.0;
                    x[i][0] -= ux * push;
                    x[i][1] -= uy * push;
                    x[j][0] += ux * push;
                    x[j][1] += uy * push;
                }
            }
        }
    }
    let c = [
        x.iter().map(|p| p[0]).sum::<f64>() / n as f64,
        x.iter().map(|p| p[1]).sum::<f64>() / n as f64,
    ];
    let mut reach: Vec<f64> = x.iter().map(|p| (p[0] - c[0]).hypot(p[1] - c[1])).collect();
    reach.sort_by(f64::total_cmp);
    let most = reach[((n - 1) as f64 * 0.9).round() as usize];
    let scale = if most > 1e-9 { 0.75 / most } else { 1.0 };
    x.iter()
        .map(|p| {
            let q = [(p[0] - c[0]) * scale, (p[1] - c[1]) * scale];
            let l = q[0].hypot(q[1]);
            if l > 0.9 {
                [q[0] * 0.9 / l, q[1] * 0.9 / l]
            } else {
                q
            }
        })
        .collect()
}

/// Places in the unit ball (radius 0.9) for distances `d`, pulled by `strength`: MDS, then the
/// force layout, centred and scaled so that nine papers in ten lie within 0.75 of the centre. A
/// paper far from all others stays on the rim (0.9) in its direction, and does not shrink the
/// rest into a knot.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)] // counts and an index into them
pub(crate) fn place(d: &[Vec<f64>], strength: &HashMap<(usize, usize), f64>) -> Vec<[f64; 3]> {
    let n = d.len();
    let places = refine(&mds(d), strength);
    let mut centre = [0.0; 3];
    for p in &places {
        for k in 0..3 {
            centre[k] += p[k] / n.max(1) as f64;
        }
    }
    let mut reach: Vec<f64> = places.iter().map(|p| len(sub(*p, centre))).collect();
    reach.sort_by(f64::total_cmp);
    let most = reach
        .get(((reach.len().saturating_sub(1)) as f64 * 0.9).round() as usize)
        .copied()
        .unwrap_or(0.0);
    let scale = if most > 1e-9 { 0.75 / most } else { 1.0 };
    places
        .iter()
        .map(|p| {
            let q = sub(*p, centre);
            let q = [q[0] * scale, q[1] * scale, q[2] * scale];
            let l = len(q);
            if l > 0.9 {
                [q[0] * 0.9 / l, q[1] * 0.9 / l, q[2] * 0.9 / l]
            } else {
                q
            }
        })
        .collect()
}

/// The fields of papers at distances `d`: average-link groups (Lance–Williams), cut where the
/// mean silhouette is best, between two groups and one fewer than the papers; on a tie the finer
/// cut. Groups are in the order of their first paper; papers alone are groups of one. With no
/// cut above [`LEAST_SILHOUETTE`], every paper is alone.
pub(crate) fn fields_of(d: &[Vec<f64>]) -> Vec<Vec<usize>> {
    fields_cut(d, 1)
}

/// As [`fields_of`], weighing only cuts with two groups or more of at least `least` papers (so
/// that a cut peeling off a few odd papers one by one does not win).
#[allow(clippy::cast_precision_loss, clippy::needless_range_loop)] // sizes; a matrix by index
#[allow(clippy::many_single_char_names)] // the letters of the method
pub(crate) fn fields_cut(d: &[Vec<f64>], least: usize) -> Vec<Vec<usize>> {
    let n = d.len();
    let alone = || (0..n).map(|i| vec![i]).collect::<Vec<_>>();
    if n < 3 {
        return alone();
    }
    let mut best: Option<(f64, Vec<Vec<usize>>)> = None;
    groups::for_each_cut(d, |parts| {
        if parts.len() > MOST_GROUPS || parts.iter().filter(|p| p.len() >= least).count() < 2 {
            return;
        }
        let s = groups::silhouette(d, parts);
        if best.as_ref().is_none_or(|(x, _)| s > x + 1e-9) {
            best = Some((s, parts.to_vec()));
        }
    });
    match best {
        Some((s, mut parts)) if s > LEAST_SILHOUETTE => {
            parts.sort_by_key(|p| p.first().copied().unwrap_or(usize::MAX));
            parts
        }
        _ => alone(),
    }
}

/// The method uses of each paper, by node id.
fn node_uses(
    profiles: &[Profile],
    reg: &Registry,
) -> Vec<BTreeMap<String, ep_connections_contract::MethodUse>> {
    profiles
        .iter()
        .map(|p| {
            let mut m = BTreeMap::new();
            for u in reg.uses(p) {
                m.entry(u.node.clone()).or_insert(u);
            }
            m
        })
        .collect()
}

/// Whether a node name is one general word (a topic more often than a method).
fn one_word(reg: &Registry, id: &str) -> bool {
    reg.by_id(id).is_some_and(|i| {
        let n = reg.node(i);
        !n.name.contains(' ') && n.shorts.is_empty()
    })
}

/// Equation families each paper gives centrally.
fn families(p: &Profile) -> BTreeMap<String, &ep_connections_contract::profile::ProfileEquation> {
    let mut m = BTreeMap::new();
    for e in &p.equations {
        if e.family != "unknown" && fuse::central(p, e) >= 0.5 {
            m.entry(e.family.clone()).or_insert(e);
        }
    }
    m
}

/// How an equation family reads.
pub(crate) fn family_title(f: &str) -> String {
    let mut c = f.chars();
    let head: String = c
        .next()
        .map(|x| x.to_uppercase().collect())
        .unwrap_or_default();
    let name = format!("{head}{}", c.as_str()).replace('_', " ");
    if name.ends_with("equation") || name.ends_with("equations") {
        name
    } else {
        format!("{name} equation")
    }
}

/// A name as it reads best: a word of five letters or more written all in capitals ("FOUNDATION
/// MODEL") gets small letters after its first; abbreviations ("PDE", "LES") stay.
pub(crate) fn readable(name: &str) -> String {
    // A pack page's title tells its field in brackets ("Neural network (machine learning)"):
    // a name on the map is the name alone.
    let name = match name.find(" (") {
        Some(i) if name.ends_with(')') && i > 0 => &name[..i],
        _ => name,
    };
    name.split(' ')
        .map(|w| {
            let letters = w.chars().filter(|c| c.is_alphabetic()).count();
            if letters >= 5 && !w.chars().any(char::is_lowercase) {
                let mut c = w.chars();
                c.next()
                    .map_or_else(String::new, |f| f.to_string() + &c.as_str().to_lowercase())
            } else {
                w.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A name with its spaces and hyphens out, for names a PDF ran together (`PhysicsInformed
/// Neural Networks` is `Physics-Informed Neural Networks`).
fn squashed(name: &str) -> String {
    names::key(name).replace(' ', "")
}

/// Whether a text (as [`names::spaced`]) names a method: one of its names or abbreviations is there.
fn names_method(text: &str, node: &crate::registry::Node) -> bool {
    std::iter::once(&node.name)
        .chain(node.names.iter().map(|n| &n.name))
        .chain(node.shorts.iter())
        .any(|n| {
            let k = names::spaced(n);
            k.trim().chars().count() >= 2 && text.contains(&k)
        })
}

/// The words and phrases of two and three words of a text, by key, as first written.
pub(crate) fn phrases(text: &str) -> BTreeMap<String, String> {
    let w = keyed_words(text);
    let mut out = BTreeMap::new();
    for (i, x) in w.iter().enumerate() {
        let Some((k, s)) = x else { continue };
        out.entry(k.clone()).or_insert_with(|| s.clone());
        if let Some(Some((k2, s2))) = w.get(i + 1) {
            out.entry(format!("{k} {k2}"))
                .or_insert_with(|| format!("{s} {s2}"));
            if let Some(Some((k3, s3))) = w.get(i + 2) {
                out.entry(format!("{k} {k2} {k3}"))
                    .or_insert_with(|| format!("{s} {s2} {s3}"));
            }
        }
    }
    out
}

/// How many papers of a group share a phrase that names it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shared {
    /// More than half of them.
    Most,
    /// A fifth of them and at least three, more than twice as often as the others do: for a group
    /// so large or so wide that no phrase is in most of its papers.
    Some,
}

/// The phrases of `texts` (one per paper) that the papers `members` share and few others of
/// `among` do, best first: `(score, as written)`, the score the share inside less the share
/// outside, a phrase of two words weighing 1.3 times a word, of three 1.5 times. Generic phrases
/// are out.
#[allow(clippy::cast_precision_loss)] // paper counts
pub(crate) fn shared_phrases(
    members: &[usize],
    among: &[usize],
    texts: &[BTreeMap<String, String>],
    by: Shared,
) -> Vec<(f64, String)> {
    let inside: BTreeSet<usize> = members.iter().copied().collect();
    let share = |count: usize, of: usize| count as f64 / of.max(1) as f64;
    let outside = among.len().saturating_sub(members.len());
    let mut count: BTreeMap<&str, (usize, usize, Option<&str>)> = BTreeMap::new();
    for &i in among {
        for (k, s) in &texts[i] {
            let e = count.entry(k.as_str()).or_default();
            if inside.contains(&i) {
                e.0 += 1;
                e.2.get_or_insert(s.as_str());
            } else {
                e.1 += 1;
            }
        }
    }
    let mut ranked: Vec<(f64, String)> = count
        .into_iter()
        .filter(|(k, _)| !generic(k))
        .filter_map(|(k, (a, b, s))| {
            let weight = match k.matches(' ').count() {
                0 => 1.0,
                1 => 1.3,
                _ => 1.5,
            };
            let (own, others) = (share(a, members.len()), share(b, outside));
            let score = (own - others) * weight;
            let names = match by {
                Shared::Most => own > 0.5 && score > 0.25,
                Shared::Some => a >= 3 && own >= 0.2 && own > 2.0 * others,
            };
            names.then(|| (score, s.unwrap_or(k).to_owned()))
        })
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    ranked
}

/// The methods that could name a field, best first: `(name, presented)` for each method more
/// than half of its papers use and few others of `among`, not generic and not `taken`. A method its papers
/// present (in a title or an opening) ranks higher the more of them do.
fn field_methods(
    members: &[usize],
    among: &[usize],
    profiles: &[Profile],
    uses: &[BTreeMap<String, ep_connections_contract::MethodUse>],
    reg: &Registry,
    taken: &BTreeSet<String>,
) -> Vec<(String, bool)> {
    let inside: BTreeSet<usize> = members.iter().copied().collect();
    #[allow(clippy::cast_precision_loss)] // paper counts
    let share = |count: usize, of: usize| count as f64 / of.max(1) as f64;
    let outside = among.len().saturating_sub(members.len());
    let mut count: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for &i in among {
        for id in uses[i].keys() {
            let e = count.entry(id.as_str()).or_default();
            if inside.contains(&i) {
                e.0 += 1;
            } else {
                e.1 += 1;
            }
        }
    }
    let fronts: Vec<String> = members
        .iter()
        .map(|&i| {
            let p = &profiles[i];
            names::spaced(&format!(
                "{} . {}",
                p.title.as_deref().unwrap_or(""),
                opening_text(p)
            ))
        })
        .collect();
    let mut methods: Vec<(f64, String, bool)> = count
        .iter()
        .filter(|(id, (a, _))| share(*a, members.len()) > 0.5 && !one_word(reg, id))
        .filter_map(|(id, (a, b))| {
            let node = reg.node(reg.by_id(id)?);
            let name = readable(&node.name);
            let shown = fronts.iter().filter(|f| names_method(f, node)).count();
            let s = share(*a, members.len()) - share(*b, outside);
            (s > 0.25 && !generic(&name) && !taken.contains(&name.to_lowercase()))
                .then(|| (s + share(shown, members.len()), name, shown > 0))
        })
        .collect();
    methods.sort_by(|x, y| y.0.total_cmp(&x.0).then_with(|| x.1.cmp(&y.1)));
    methods
        .into_iter()
        .map(|(_, n, shown)| (n, shown))
        .collect()
}

/// The phrases of the papers' titles, and those of their titles and openings.
struct Texts {
    titles: Vec<BTreeMap<String, String>>,
    openings: Vec<BTreeMap<String, String>>,
}

impl Texts {
    fn of(profiles: &[Profile]) -> Self {
        let title = |p: &Profile| phrases(p.title.as_deref().unwrap_or(""));
        Self {
            titles: profiles.iter().map(title).collect(),
            openings: profiles
                .iter()
                .map(|p| {
                    let mut m = phrases(&opening_text(p));
                    for (k, v) in title(p) {
                        m.entry(k).or_insert(v);
                    }
                    m
                })
                .collect(),
        }
    }
}

/// The name of a field, and what gave it (design §17.5): a method its papers present (`method`),
/// else an equation family two of its papers or more give (`equation`), else the words most of
/// their titles share (`title`), else a method they use though none presents it (`method`), else
/// the two-word phrases most of their openings share, else some of them (`terms`). What names it
/// sets it apart from the other papers of `among`, the group it lies in. A name another field took
/// (`taken`, lower case) is passed over.
fn field_name(
    members: &[usize],
    among: &[usize],
    profiles: &[Profile],
    texts: &Texts,
    uses: &[BTreeMap<String, ep_connections_contract::MethodUse>],
    reg: &Registry,
    taken: &BTreeSet<String>,
) -> (String, String) {
    let free = |name: &str| !taken.contains(&readable(name).to_lowercase());
    let methods = field_methods(members, among, profiles, uses, reg, taken);
    let method = |presented: bool| {
        methods
            .iter()
            .find(|m| m.1 == presented)
            .map(|(n, _)| (n.clone(), "method".to_owned()))
    };
    if let Some(named) = method(true) {
        return named;
    }
    // An equation family two of its papers or more give, a third of them, and few others.
    let mut fam: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for &i in among {
        for f in families(&profiles[i]).into_keys() {
            let e = fam.entry(f).or_default();
            if members.contains(&i) {
                e.0 += 1;
            } else {
                e.1 += 1;
            }
        }
    }
    let others = among.len().saturating_sub(members.len());
    let mut fams: Vec<(String, usize)> = fam
        .into_iter()
        .filter(|(_, (a, b))| {
            *a >= 2 && a * 3 >= members.len() && a * others > 2 * b * members.len() || others == 0
        })
        .map(|(f, (a, _))| (f, a))
        .collect();
    fams.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if let Some((f, _)) = fams.into_iter().find(|(f, _)| free(&family_title(f))) {
        return (family_title(&f), "equation".into());
    }
    if let Some((_, name)) = shared_phrases(members, among, &texts.titles, Shared::Most)
        .into_iter()
        .find(|(_, n)| free(n))
    {
        return (readable(&name), "title".into());
    }
    if let Some(named) = method(false) {
        return named;
    }
    // Two-word phrases only: a word alone from a text is as often a verb as a topic. Two of
    // them, the second not part of the first.
    let two = |phrases: Vec<(f64, String)>| {
        let mut name = String::new();
        for (_, n) in phrases
            .iter()
            .filter(|(_, n)| n.contains(' ') && free(n))
            .take(4)
        {
            let low = n.to_lowercase();
            if name.is_empty() {
                name = readable(n);
            } else if !name.to_lowercase().contains(&low) && !low.contains(&name.to_lowercase()) {
                name = format!("{name} · {}", readable(n));
                break;
            }
        }
        name
    };
    let of = |texts, by| two(shared_phrases(members, among, texts, by));
    let name = [
        (&texts.openings, Shared::Most),
        (&texts.titles, Shared::Some),
        (&texts.openings, Shared::Some),
    ]
    .into_iter()
    .map(|(texts, by)| of(texts, by))
    .find(|n| !n.is_empty() && free(n))
    .or_else(|| {
        // No phrase at all: the two most telling words are more than nothing.
        [
            (&texts.titles, Shared::Some),
            (&texts.openings, Shared::Most),
            (&texts.openings, Shared::Some),
        ]
        .into_iter()
        .map(|(texts, by)| {
            let words: Vec<String> = shared_phrases(members, among, texts, by)
                .into_iter()
                .filter(|(_, n)| !n.contains(' ') && n.chars().count() > 4)
                .take(2)
                .map(|(_, n)| readable(&n))
                .collect();
            words.join(" · ")
        })
        .find(|n| !n.is_empty() && free(n))
    })
    .unwrap_or_default();
    (
        if name.is_empty() { "—".into() } else { name },
        "terms".into(),
    )
}

/// The groups of every level as fields, named and with their place. A group is named by what sets
/// it apart from the others of the group it lies in; no two fields that differ have one name.
fn name_levels(
    levels: &[Vec<groups::Group>],
    profiles: &[Profile],
    uses: &[BTreeMap<String, ep_connections_contract::MethodUse>],
    reg: &Registry,
    placed: &[[f64; 3]],
) -> Vec<Vec<MapField>> {
    let all: Vec<usize> = (0..profiles.len()).collect();
    let texts = Texts::of(profiles);
    let mut taken = BTreeSet::new();
    let mut out: Vec<Vec<MapField>> = Vec::new();
    for level in levels {
        let fields = level
            .iter()
            .map(|g| {
                let above = out.last().and_then(|fields: &Vec<MapField>| {
                    let at = fields.iter().position(|f| f.papers.contains(&g[0]))?;
                    Some((at, &fields[at]))
                });
                // The same group as a level before: the same name.
                let same = above.filter(|(_, f)| f.papers == *g);
                let (name, named_by) = if let Some((_, f)) = same {
                    (f.name.clone(), f.named_by.clone())
                } else {
                    let among = above.map_or(all.as_slice(), |(_, f)| f.papers.as_slice());
                    field_name(g, among, profiles, &texts, uses, reg, &taken)
                };
                taken.insert(name.to_lowercase());
                let (centre, radius) = cloud(g, placed);
                MapField {
                    name,
                    named_by,
                    about: None,
                    papers: g.clone(),
                    within: above.map(|(at, _)| at),
                    centre,
                    radius,
                }
            })
            .collect();
        out.push(fields);
    }
    out
}

/// The centre and the radius of the cloud around these papers.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // places and sizes
fn cloud(papers: &[usize], placed: &[[f64; 3]]) -> ([f32; 3], f32) {
    let mut c = [0.0; 3];
    for &i in papers {
        for (c, x) in c.iter_mut().zip(placed[i]) {
            *c += x / papers.len() as f64;
        }
    }
    let far = papers
        .iter()
        .map(|&i| len(sub(placed[i], c)))
        .fold(0.0f64, f64::max);
    (c.map(|x| x as f32), (far + 0.12) as f32)
}

/// The map of `profiles` (the papers asked for, profiled), with `all` the library's profiles
/// (for how common a method is outside the map) and the stored edges.
#[must_use]
#[allow(clippy::too_many_lines, clippy::cast_possible_truncation)] // one pass; places as f32
pub fn library_map(
    profiles: &[Profile],
    all: &[Profile],
    reg: &Registry,
    edges: &[Edge],
) -> LibraryMap {
    let at: HashMap<PaperId, usize> = profiles
        .iter()
        .enumerate()
        .map(|(i, p)| (p.paper, i))
        .collect();
    let kept: Vec<Edge> = edges
        .iter()
        .filter(|e| at.contains_key(&e.a) && at.contains_key(&e.b))
        .cloned()
        .collect();
    let mut strength: HashMap<(usize, usize), f64> = HashMap::new();
    for e in &kept {
        let (i, j) = (at[&e.a], at[&e.b]);
        let k = (i.min(j), i.max(j));
        let s = strength.entry(k).or_insert(0.0);
        *s = s.max(e.confidence);
    }
    let mut telling = HashMap::new();
    for e in kept.iter().filter(|e| e.kind != EdgeKind::SharedSource) {
        let (i, j) = (at[&e.a], at[&e.b]);
        let s: &mut f64 = telling.entry((i.min(j), i.max(j))).or_default();
        *s = s.max(e.confidence);
    }
    let about = about(profiles, telling);
    let levels = about.levels();
    let mut d = about.distances(&(0..profiles.len()).collect::<Vec<_>>());
    // Papers of one finer group stand nearer, so that it is one place on the map: the places are
    // the same at every level.
    for g in levels.iter().skip(1).flatten() {
        for &i in g {
            for &j in g {
                d[i][j] *= NEARER;
            }
        }
    }
    let placed = place(&d, &strength);
    let f32s = |p: [f64; 3]| [p[0] as f32, p[1] as f32, p[2] as f32];

    // Fields: the broad level, and the finer ones inside it.
    let uses = node_uses(profiles, reg);
    let mut named = name_levels(&levels, profiles, &uses, reg, &placed);
    let mut field_of = vec![None; profiles.len()];
    let fields = if named.is_empty() {
        Vec::new()
    } else {
        named.remove(0)
    };
    for (n, f) in fields.iter().enumerate() {
        for &i in &f.papers {
            field_of[i] = Some(n);
        }
    }
    let finer = named
        .into_iter()
        .rev()
        .zip([LevelName::Detailed, LevelName::Medium])
        .map(|(fields, name)| MapLevel { name, fields })
        .rev()
        .collect();

    let flat = place_flat(&d, &field_of);

    // Marks: methods and equations two papers or more of the map share, those that join
    // fields first (§17.5).
    let mut library_count: BTreeMap<String, usize> = BTreeMap::new();
    for p in all {
        for u in reg
            .uses(p)
            .into_iter()
            .map(|u| u.node)
            .collect::<BTreeSet<_>>()
        {
            *library_count.entry(u).or_default() += 1;
        }
    }
    // How a mark used by `papers` ranks: by the fields it joins (a paper in no field counts as
    // its own), then by how few papers of the library outside the map use it, then by its
    // papers; one that more than half of a map of six papers or more uses tells them not apart
    // and comes last.
    let n_papers = profiles.len();
    let rank = |papers: &[usize], outside: usize| -> f64 {
        let joined: BTreeSet<(bool, usize)> = papers
            .iter()
            .map(|&p| field_of[p].map_or((false, p), |f| (true, f)))
            .collect();
        #[allow(clippy::cast_precision_loss)] // counts
        let score =
            joined.len() as f64 + 0.5 / (1.0 + outside as f64) + 0.1 * papers.len().min(5) as f64;
        if n_papers >= 6 && papers.len() * 2 > n_papers {
            score / 100.0
        } else {
            score
        }
    };
    let mut candidates: Vec<(f64, MapMark)> = Vec::new();
    // One mark per method, whatever way the PDFs ran its words together: the nodes whose names
    // squash alike are one, under the node most papers use.
    let mut alike: BTreeMap<String, BTreeMap<&str, BTreeSet<usize>>> = BTreeMap::new();
    for (i, u) in uses.iter().enumerate() {
        for id in u.keys() {
            let Some(n) = reg.by_id(id) else { continue };
            alike
                .entry(squashed(&reg.node(n).name))
                .or_default()
                .entry(id.as_str())
                .or_default()
                .insert(i);
        }
    }
    let mut by_node: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    let mut use_of: HashMap<(&str, usize), &ep_connections_contract::MethodUse> = HashMap::new();
    for ids in alike.values() {
        let Some((head, _)) = ids
            .iter()
            .max_by(|a, b| a.1.len().cmp(&b.1.len()).then_with(|| b.0.cmp(a.0)))
        else {
            continue;
        };
        let mut papers = BTreeSet::new();
        for (id, ps) in ids {
            for &p in ps {
                if papers.insert(p) {
                    use_of.insert((*head, p), &uses[p][*id]);
                }
            }
        }
        by_node.insert(head, papers.into_iter().collect());
    }
    let place_of = |papers: &[usize], salt: usize| -> [f32; 3] {
        let mut c = [0.0; 3];
        for &i in papers {
            for k in 0..3 {
                #[allow(clippy::cast_precision_loss)] // counts
                let share = 1.0 / papers.len() as f64;
                c[k] += placed[i][k] * share;
            }
        }
        // A little off the papers, the same way each time.
        #[allow(clippy::cast_precision_loss)] // small salt
        let a = salt as f64 * 2.399;
        let off = [
            a.cos() * 0.08,
            a.sin() * 0.08,
            (f64::from(u8::try_from(salt % 3).unwrap_or(1)) - 1.0) * 0.06,
        ];
        f32s([c[0] + off[0], c[1] + off[1], c[2] + off[2]])
    };
    for (id, papers) in &by_node {
        if papers.len() < 2 || one_word(reg, id) {
            continue;
        }
        let Some(i) = reg.by_id(id) else { continue };
        let node = reg.method_node(i);
        if generic(&node.name) {
            continue;
        }
        let outside = library_count
            .get(*id)
            .copied()
            .unwrap_or(0)
            .saturating_sub(papers.len());
        let score = rank(papers, outside);
        let mark = MapMark {
            kind: MarkKind::Method,
            id: (*id).to_owned(),
            name: readable(&node.name),
            names: node.names.iter().map(|x| x.name.clone()).collect(),
            uses: papers
                .iter()
                .map(|&p| {
                    let u = use_of[&(*id, p)];
                    MarkUse {
                        paper: p,
                        as_written: u.name_here.clone(),
                        page: u.page,
                        quote: u.quote.clone(),
                    }
                })
                .collect(),
            at: [0.0; 3],
        };
        candidates.push((score, mark));
    }
    let fams: Vec<BTreeMap<String, &ep_connections_contract::profile::ProfileEquation>> =
        profiles.iter().map(families).collect();
    let mut by_family: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, f) in fams.iter().enumerate() {
        for k in f.keys() {
            by_family.entry(k.as_str()).or_default().push(i);
        }
    }
    for (f, papers) in &by_family {
        if papers.len() < 2 {
            continue;
        }
        let mark = MapMark {
            kind: MarkKind::Equation,
            id: format!("equation:{f}"),
            name: family_title(f),
            names: vec![family_title(f)],
            uses: papers
                .iter()
                .map(|&p| {
                    let e = fams[p][*f];
                    MarkUse {
                        paper: p,
                        as_written: e.latex.clone(),
                        page: e.page,
                        quote: e.quote.clone(),
                    }
                })
                .collect(),
            at: [0.0; 3],
        };
        // An equation a few papers share says much: it comes first among equals.
        candidates.push((rank(papers, 0) + 0.25, mark));
    }
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    let marks: Vec<MapMark> = candidates
        .into_iter()
        .take(MAX_MARKS)
        .enumerate()
        .map(|(salt, (_, mut m))| {
            let ps: Vec<usize> = m.uses.iter().map(|u| u.paper).collect();
            m.at = place_of(&ps, salt);
            m
        })
        .collect();

    LibraryMap {
        papers: profiles
            .iter()
            .enumerate()
            .map(|(i, p)| MapPaper {
                paper: p.paper,
                at: f32s(placed[i]),
                field: field_of[i],
                flat: [flat[i][0] as f32, flat[i][1] as f32],
                placed_by_meaning: !about.words[i].is_empty() || !p.vectors.is_empty(),
            })
            .collect(),
        edges: kept,
        fields,
        finer,
        marks,
        not_profiled: Vec::new(),
        proven: profiles.iter().map(Profile::proven).sum(),
        enhanced: profiles.iter().map(Profile::enhanced).sum(),
        edited: profiles.iter().map(Profile::edited).sum(),
        confirmed: profiles.iter().map(Profile::confirmed).sum(),
        left_out: profiles.iter().map(|p| p.left_out).sum(),
    }
}

#[cfg(test)]
mod tests;
