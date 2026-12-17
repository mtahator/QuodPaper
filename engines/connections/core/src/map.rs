//! The library map (design §17): papers placed in 3D by meaning, pulled together by their
//! connections, grouped into fields (the clouds) named by what they share, and the methods and
//! equations two papers or more share. Pure and deterministic: the same papers give the same map.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use ep_connections_contract::profile::Profile;
use ep_connections_contract::work::{LibraryMap, MapField, MapMark, MapPaper, MarkKind, MarkUse};
use ep_connections_contract::{Edge, PaperId};

use crate::fuse;
use crate::registry::Registry;

/// At most this many method and equation marks.
pub const MAX_MARKS: usize = 16;

/// A paper's meaning vector: the unit mean of its telling paragraphs.
#[must_use]
pub fn meaning_vector(p: &Profile) -> Option<Vec<f64>> {
    let idx = fuse::telling(p);
    let first = p.vectors.get(*idx.first()?)?;
    let mut v = vec![0.0f64; first.len()];
    for &i in &idx {
        for (a, b) in v.iter_mut().zip(&p.vectors[i]) {
            *a += f64::from(*b);
        }
    }
    let n = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    (n > 1e-12).then(|| v.into_iter().map(|x| x / n).collect())
}

fn cosine(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return 1.0;
    }
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// Distances between the papers: cosine distance of their meaning; for a paper without
/// vectors, shorter by its connections, else the median.
#[allow(clippy::needless_range_loop)] // a symmetric matrix, filled by index
fn distances(profiles: &[Profile], strength: &HashMap<(usize, usize), f64>) -> Vec<Vec<f64>> {
    let n = profiles.len();
    let vecs: Vec<Option<Vec<f64>>> = profiles.iter().map(meaning_vector).collect();
    let mut d = vec![vec![0.0; n]; n];
    let mut known = Vec::new();
    for i in 0..n {
        for j in i + 1..n {
            if let (Some(a), Some(b)) = (&vecs[i], &vecs[j])
                && profiles[i].embedder == profiles[j].embedder
            {
                let x = (1.0 - cosine(a, b)).clamp(0.0, 2.0);
                d[i][j] = x;
                d[j][i] = x;
                known.push(x);
            } else {
                d[i][j] = f64::NAN;
            }
        }
    }
    let mid = median(known);
    for i in 0..n {
        for j in i + 1..n {
            if d[i][j].is_nan() {
                let s = strength.get(&(i, j)).copied().unwrap_or(0.0);
                let x = mid * 0.6f64.mul_add(-s, 1.0);
                d[i][j] = x;
                d[j][i] = x;
            }
        }
    }
    d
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

/// Places in the unit ball (radius 0.9) for distances `d`, pulled by `strength`: MDS, then the
/// force layout, centred and scaled.
#[allow(clippy::cast_precision_loss)] // counts
pub(crate) fn place(d: &[Vec<f64>], strength: &HashMap<(usize, usize), f64>) -> Vec<[f64; 3]> {
    let n = d.len();
    let places = refine(&mds(d), strength);
    let mut centre = [0.0; 3];
    for p in &places {
        for k in 0..3 {
            centre[k] += p[k] / n.max(1) as f64;
        }
    }
    let reach = places
        .iter()
        .map(|p| len(sub(*p, centre)))
        .fold(0.0f64, f64::max);
    let scale = if reach > 1e-9 { 0.9 / reach } else { 1.0 };
    places
        .iter()
        .map(|p| {
            let q = sub(*p, centre);
            [q[0] * scale, q[1] * scale, q[2] * scale]
        })
        .collect()
}

/// The median distance of all pairs.
pub(crate) fn pair_median(d: &[Vec<f64>]) -> f64 {
    let n = d.len();
    median(
        (0..n)
            .flat_map(|i| (i + 1..n).map(move |j| (i, j)))
            .map(|(i, j)| d[i][j])
            .collect(),
    )
}

/// Average-link groups, merged while their mean distance is under `limit`.
pub(crate) fn groups(d: &[Vec<f64>], limit: f64) -> Vec<Vec<usize>> {
    let mut g: Vec<Vec<usize>> = (0..d.len()).map(|i| vec![i]).collect();
    loop {
        let mut best: Option<(f64, usize, usize)> = None;
        for a in 0..g.len() {
            for b in a + 1..g.len() {
                let mut s = 0.0;
                for &i in &g[a] {
                    for &j in &g[b] {
                        s += d[i][j];
                    }
                }
                #[allow(clippy::cast_precision_loss)] // group sizes
                let m = s / (g[a].len() * g[b].len()) as f64;
                if m < limit && best.is_none_or(|(x, _, _)| m < x) {
                    best = Some((m, a, b));
                }
            }
        }
        let Some((_, a, b)) = best else { break };
        let moved = g.remove(b);
        g[a].extend(moved);
        g[a].sort_unstable();
    }
    g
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
fn family_title(f: &str) -> String {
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

/// The name of a field: its shared method, else its shared equation, else its shared terms.
fn field_name(
    members: &[usize],
    profiles: &[Profile],
    uses: &[BTreeMap<String, ep_connections_contract::MethodUse>],
    reg: &Registry,
    idf: &HashMap<String, f64>,
) -> (String, String) {
    let inside: BTreeSet<usize> = members.iter().copied().collect();
    #[allow(clippy::cast_precision_loss)] // paper counts
    let share = |count: usize, of: usize| count as f64 / of.max(1) as f64;
    let outside = profiles.len() - members.len();
    // A method most of its papers use, and few others.
    let mut count: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (i, u) in uses.iter().enumerate() {
        for id in u.keys() {
            let e = count.entry(id.as_str()).or_default();
            if inside.contains(&i) {
                e.0 += 1;
            } else {
                e.1 += 1;
            }
        }
    }
    let best = count
        .iter()
        .filter(|(id, (a, _))| share(*a, members.len()) > 0.5 && !one_word(reg, id))
        .map(|(id, (a, b))| (share(*a, members.len()) - share(*b, outside), *id))
        .max_by(|x, y| x.0.total_cmp(&y.0).then_with(|| y.1.cmp(x.1)));
    if let Some((s, id)) = best
        && s > 0.25
        && let Some(i) = reg.by_id(id)
    {
        return (reg.node(i).name.clone(), "method".into());
    }
    // An equation family that at least two of its papers give.
    let mut fam: BTreeMap<String, usize> = BTreeMap::new();
    for &i in members {
        for f in families(&profiles[i]).into_keys() {
            *fam.entry(f).or_default() += 1;
        }
    }
    if let Some((f, _)) = fam
        .into_iter()
        .filter(|(_, c)| *c >= 2)
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
    {
        return (family_title(&f), "equation".into());
    }
    // The two strongest terms most of its papers share.
    let mut terms: BTreeMap<&str, usize> = BTreeMap::new();
    for &i in members {
        for (t, _) in &profiles[i].terms {
            *terms.entry(t.as_str()).or_default() += 1;
        }
    }
    let mut ranked: Vec<(f64, &str)> = terms
        .into_iter()
        .filter(|(_, c)| share(*c, members.len()) > 0.5)
        .map(|(t, c)| {
            #[allow(clippy::cast_precision_loss)] // paper counts
            let w = c as f64 * idf.get(t).copied().unwrap_or(0.0);
            (w, t)
        })
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    let name = ranked
        .iter()
        .take(2)
        .map(|x| x.1)
        .collect::<Vec<_>>()
        .join(" · ");
    (
        if name.is_empty() { "—".into() } else { name },
        "terms".into(),
    )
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
    let d = distances(profiles, &strength);
    let placed = place(&d, &strength);
    let f32s = |p: [f64; 3]| [p[0] as f32, p[1] as f32, p[2] as f32];

    // Fields.
    let limit = pair_median(&d);
    let uses = node_uses(profiles, reg);
    let idf = fuse::term_idf(all);
    let mut field_of = vec![None; profiles.len()];
    let mut fields = Vec::new();
    for g in groups(&d, limit).into_iter().filter(|g| g.len() >= 2) {
        let (name, named_by) = field_name(&g, profiles, &uses, reg, &idf);
        #[allow(clippy::cast_precision_loss)] // group sizes
        let mut c = [0.0; 3];
        for &i in &g {
            for k in 0..3 {
                #[allow(clippy::cast_precision_loss)] // group sizes
                let share = 1.0 / g.len() as f64;
                c[k] += placed[i][k] * share;
            }
        }
        let radius = g
            .iter()
            .map(|&i| len(sub(placed[i], c)))
            .fold(0.0f64, f64::max)
            + 0.12;
        for &i in &g {
            field_of[i] = Some(fields.len());
        }
        fields.push(MapField {
            name,
            named_by,
            papers: g,
            centre: f32s(c),
            radius: radius as f32,
        });
    }

    // Marks: methods and equations two papers or more of the map share.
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
    let mut candidates: Vec<(f64, MapMark)> = Vec::new();
    let mut by_node: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, u) in uses.iter().enumerate() {
        for id in u.keys() {
            by_node.entry(id.as_str()).or_default().push(i);
        }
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
        let outside = library_count
            .get(*id)
            .copied()
            .unwrap_or(0)
            .saturating_sub(papers.len());
        #[allow(clippy::cast_precision_loss)] // counts
        let score = papers.len() as f64 / (1.0 + outside as f64);
        let mark = MapMark {
            kind: MarkKind::Method,
            id: (*id).to_owned(),
            name: node.name.clone(),
            names: node.names.iter().map(|x| x.name.clone()).collect(),
            uses: papers
                .iter()
                .map(|&p| {
                    let u = &uses[p][*id];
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
        #[allow(clippy::cast_precision_loss)] // counts
        candidates.push((papers.len() as f64 + 0.5, mark));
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
                placed_by_meaning: !p.vectors.is_empty(),
            })
            .collect(),
        edges: kept,
        fields,
        marks,
        not_profiled: Vec::new(),
    }
}

#[cfg(test)]
mod tests;
