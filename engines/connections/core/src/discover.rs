//! Where the works of a walk of references and citations sit (design §18.3): close in meaning
//! and in the citation graph is close in space; groups named by the words their titles share.

use std::collections::{BTreeSet, HashMap};

use ep_connections_contract::work::{CiteLink, DiscoverCluster, WorkKind};

use crate::map::{groups, len, pair_median, place, sub};
use crate::names;

/// Most groups drawn.
pub const MAX_CLUSTERS: usize = 8;
/// Each kept work is linked to this many of its nearest.
pub const NEAREST: usize = 3;
/// Two works less alike than this are not linked.
pub const LINK_AT: f64 = 0.35;

/// What the layout needs of one work.
#[derive(Debug, Clone, Default)]
pub struct Walked {
    /// Its title.
    pub title: String,
    /// Its meaning, a unit vector, when it was embedded.
    pub vector: Option<Vec<f32>>,
}

/// Places, the group of each work, and the groups.
#[derive(Debug, Clone, Default)]
pub struct Layout {
    /// One place per work, in the unit ball.
    pub at: Vec<[f32; 3]>,
    /// The group of each work.
    pub cluster: Vec<Option<usize>>,
    /// The groups.
    pub clusters: Vec<DiscoverCluster>,
}

/// Each work with its neighbours in the walk (cited or citing), itself included.
fn neighbours(n: usize, links: &[CiteLink]) -> Vec<BTreeSet<usize>> {
    let mut out: Vec<BTreeSet<usize>> = (0..n).map(|i| BTreeSet::from([i])).collect();
    for l in links.iter().filter(|l| l.from < n && l.to < n) {
        out[l.from].insert(l.to);
        out[l.to].insert(l.from);
    }
    out
}

#[allow(clippy::cast_precision_loss)] // set sizes
fn jaccard(a: &BTreeSet<usize>, b: &BTreeSet<usize>) -> f64 {
    let both = a.intersection(b).count();
    let any = a.len() + b.len() - both;
    if any == 0 {
        0.0
    } else {
        both as f64 / any as f64
    }
}

fn cosine(a: &[f32], b: &[f32]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| f64::from(*x) * f64::from(*y))
        .sum()
}

/// How alike two works are: 0.6 × meaning + 0.4 × shared neighbours (bibliographic coupling
/// and co-citation within the walk). Without both vectors, meaning counts as 0.3.
#[must_use]
pub fn similarity(a: &Walked, b: &Walked, na: &BTreeSet<usize>, nb: &BTreeSet<usize>) -> f64 {
    let meaning = match (&a.vector, &b.vector) {
        (Some(x), Some(y)) => cosine(x, y).clamp(0.0, 1.0),
        _ => 0.3,
    };
    0.6 * meaning + 0.4 * jaccard(na, nb)
}

/// The words of a title worth naming a group by.
fn title_words(t: &str) -> BTreeSet<String> {
    names::words(t)
        .into_iter()
        .filter(|w| w.len() > 2 && !names::is_stop(w) && !w.chars().all(|c| c.is_ascii_digit()))
        .collect()
}

/// A group's name: its two words found in most of its titles, rare in the walk first.
#[allow(clippy::cast_precision_loss)] // counts
fn cluster_name(group: &[usize], words: &[BTreeSet<String>]) -> String {
    let n = words.len().max(1) as f64;
    let mut df: HashMap<&str, usize> = HashMap::new();
    for ws in words {
        for w in ws {
            *df.entry(w.as_str()).or_default() += 1;
        }
    }
    let mut here: HashMap<&str, usize> = HashMap::new();
    for &i in group {
        for w in &words[i] {
            *here.entry(w.as_str()).or_default() += 1;
        }
    }
    let mut scored: Vec<(f64, &str)> = here
        .into_iter()
        .filter(|(_, c)| *c >= 2)
        .map(|(w, c)| (c as f64 * (1.0 + (n / df[w] as f64).ln()), w))
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
    let named: Vec<String> = scored
        .iter()
        .take(2)
        .map(|(_, w)| {
            let mut c = w.chars();
            c.next()
                .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        })
        .collect();
    if named.is_empty() {
        "Works".into()
    } else {
        named.join(" · ")
    }
}

/// Lay out a walk (design §18.3). Deterministic: the same works and links give the same places.
#[must_use]
#[allow(clippy::cast_possible_truncation)] // places fit f32
pub fn layout(works: &[Walked], links: &[CiteLink], near: &[(usize, usize, f64)]) -> Layout {
    let n = works.len();
    if n == 0 {
        return Layout::default();
    }
    let around = neighbours(n, links);
    let mut d = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in i + 1..n {
            let s = similarity(&works[i], &works[j], &around[i], &around[j]);
            let v = (1.0 - s).clamp(0.05, 1.0);
            d[i][j] = v;
            d[j][i] = v;
        }
    }
    let mut strength: HashMap<(usize, usize), f64> = HashMap::new();
    // Pulled by the links of meaning; without them, by who cites whom.
    if near.is_empty() {
        for l in links
            .iter()
            .filter(|l| l.from < n && l.to < n && l.from != l.to)
        {
            strength.insert((l.from.min(l.to), l.from.max(l.to)), 0.5);
        }
    }
    for &(a, b, s) in near.iter().filter(|(a, b, _)| *a < n && *b < n && a != b) {
        strength.insert((a.min(b), a.max(b)), s);
    }
    let placed = place(&d, &strength);
    let at: Vec<[f32; 3]> = placed
        .iter()
        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
        .collect();

    let titles: Vec<BTreeSet<String>> = works.iter().map(|w| title_words(&w.title)).collect();
    let mut gs: Vec<Vec<usize>> = if n < 4 {
        Vec::new()
    } else {
        groups(&d, pair_median(&d))
            .into_iter()
            .filter(|g| g.len() >= 3)
            .collect()
    };
    gs.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
    gs.truncate(MAX_CLUSTERS);
    let mut cluster = vec![None; n];
    let mut clusters = Vec::new();
    for g in gs {
        #[allow(clippy::cast_precision_loss)] // group sizes
        let share = 1.0 / g.len() as f64;
        let mut c = [0.0; 3];
        for &i in &g {
            for k in 0..3 {
                c[k] += placed[i][k] * share;
            }
        }
        let radius = g
            .iter()
            .map(|&i| len(sub(placed[i], c)))
            .fold(0.0f64, f64::max)
            + 0.1;
        for &i in &g {
            cluster[i] = Some(clusters.len());
        }
        clusters.push(DiscoverCluster {
            name: cluster_name(&g, &titles),
            works: g,
            centre: [c[0] as f32, c[1] as f32, c[2] as f32],
            radius: radius as f32,
        });
    }
    Layout {
        at,
        cluster,
        clusters,
    }
}

/// A walk narrowed to its most meaningful works (design §18.7).
#[derive(Debug, Clone, Default)]
pub struct Arranged {
    /// The works kept, as indexes into the walk; the paper (index 0) first, then the most alike.
    pub kept: Vec<usize>,
    /// How alike each kept work is to the paper, in the order of `kept`.
    pub to_paper: Vec<f64>,
    /// Who cites whom among the kept, in kept indexes.
    pub links: Vec<CiteLink>,
    /// Each kept work with its nearest, in kept indexes: (a, b, similarity), a < b.
    pub near: Vec<(usize, usize, f64)>,
    /// Places and groups, in kept indexes.
    pub layout: Layout,
}

/// Keep the paper and the `keep` works most alike to it, link each to its nearest, lay them out.
#[must_use]
pub fn arrange(works: &[Walked], links: &[CiteLink], keep: usize) -> Arranged {
    let n = works.len();
    if n == 0 {
        return Arranged::default();
    }
    let around = neighbours(n, links);
    let to0: Vec<f64> = (0..n)
        .map(|i| {
            if i == 0 {
                1.0
            } else {
                similarity(&works[0], &works[i], &around[0], &around[i])
            }
        })
        .collect();
    let mut order: Vec<usize> = (1..n).collect();
    order.sort_by(|a, b| to0[*b].total_cmp(&to0[*a]).then(a.cmp(b)));
    order.truncate(keep);
    let mut kept = vec![0];
    kept.extend(order);
    let at: HashMap<usize, usize> = kept.iter().enumerate().map(|(k, i)| (*i, k)).collect();
    let kept_links: Vec<CiteLink> = links
        .iter()
        .filter_map(|l| {
            Some(CiteLink {
                from: *at.get(&l.from)?,
                to: *at.get(&l.to)?,
            })
        })
        .collect();
    let m = kept.len();
    let mut pairs: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut near = Vec::new();
    for a in 0..m {
        let mut best: Vec<(f64, usize)> = (0..m)
            .filter(|b| *b != a)
            .map(|b| {
                (
                    similarity(
                        &works[kept[a]],
                        &works[kept[b]],
                        &around[kept[a]],
                        &around[kept[b]],
                    ),
                    b,
                )
            })
            .filter(|(s, _)| *s >= LINK_AT)
            .collect();
        best.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)));
        for (s, b) in best.into_iter().take(NEAREST) {
            if pairs.insert((a.min(b), a.max(b))) {
                near.push((a.min(b), a.max(b), s));
            }
        }
    }
    let kept_works: Vec<Walked> = kept.iter().map(|i| works[*i].clone()).collect();
    let layout = layout(&kept_works, &kept_links, &near);
    Arranged {
        to_paper: kept.iter().map(|i| to0[*i]).collect(),
        kept,
        links: kept_links,
        near,
        layout,
    }
}

/// Words that say what kind of work it is, as word beginnings (design §18.7).
const KIND_CUES: [(WorkKind, &[&str]); 6] = [
    (
        WorkKind::Simulation,
        &[
            "simulat",
            "numerical",
            "computational",
            "cfd ",
            "les ",
            "dns ",
            "rans ",
            "solver",
            "finite element",
            "finite volume",
            "finite difference",
            "discreti",
            "mesh",
            "monte carlo",
            "large eddy",
            "direct numerical",
        ],
    ),
    (
        WorkKind::Experimental,
        &[
            "experiment",
            "measurement",
            "measured",
            "wind tunnel",
            "laboratory",
            "piv ",
            "hot wire",
            "test rig",
            "specimen",
            "water tunnel",
            "flume",
            "trial",
        ],
    ),
    (
        WorkKind::Theoretical,
        &[
            "theory",
            "theoretical",
            "analytical",
            "analytic",
            "proof",
            "theorem",
            "asymptotic",
            "closed form",
            "derivation",
            "lemma",
            "stability analysis",
        ],
    ),
    (
        WorkKind::Review,
        &[
            "review",
            "survey",
            "overview",
            "state of the art",
            "perspective",
            "meta analys",
            "synthesis",
            "tutorial",
            "revisited",
        ],
    ),
    (
        WorkKind::Field,
        &[
            "field study",
            "field data",
            "field measurement",
            "field experiment",
            "observation",
            "observed",
            "inventor",
            "in situ",
            "remote sensing",
            "satellite",
            "monitoring",
            "census",
            "plots",
        ],
    ),
    (
        WorkKind::Data,
        &[
            "dataset",
            "data set",
            "database",
            "software",
            "toolkit",
            "toolbox",
            "open source",
            "package",
            "benchmark",
            "library for",
            "platform",
        ],
    ),
];

/// Sentences describing each kind, in the order of `KIND_CUES`, for comparing meanings.
pub const KIND_SENTENCES: [&str; 6] = [
    "A numerical simulation study using computational models, solvers and meshes.",
    "An experimental study with laboratory measurements, a wind tunnel or test specimens.",
    "A theoretical study with analytical derivations, proofs and closed-form results.",
    "A review article surveying and summarising the literature of a field.",
    "A field study with observations, monitoring, inventories or remote sensing data.",
    "A dataset, a software package or a tool made available to others.",
];

fn count_cue(padded: &str, cue: &str) -> usize {
    padded.matches(&format!(" {cue}")).count()
}

/// The kind of a work from its title and abstract; `meaning` is the cosine of the work with each
/// of `KIND_SENTENCES`, when there is a model.
#[must_use]
#[allow(clippy::cast_precision_loss)] // counts
pub fn work_kind(title: &str, abstract_text: &str, meaning: Option<&[f64]>) -> WorkKind {
    let t = format!(" {} ", names::words(title).join(" "));
    let a = format!(" {} ", names::words(abstract_text).join(" "));
    let mut scores: Vec<f64> = KIND_CUES
        .iter()
        .map(|(_, cues)| {
            cues.iter()
                .map(|c| 2.0 * count_cue(&t, c) as f64 + count_cue(&a, c).min(4) as f64)
                .sum()
        })
        .collect();
    if let Some(m) = meaning.filter(|m| m.len() == scores.len()) {
        #[allow(clippy::cast_precision_loss)] // six kinds
        let mean = m.iter().sum::<f64>() / m.len() as f64;
        for (s, c) in scores.iter_mut().zip(m) {
            *s += 12.0 * (c - mean);
        }
    }
    let (best, score) =
        scores.iter().enumerate().fold(
            (0, f64::MIN),
            |b, (i, s)| if *s > b.1 { (i, *s) } else { b },
        );
    if score >= 1.0 {
        KIND_CUES[best].0
    } else {
        WorkKind::Other
    }
}

/// The key two records of one work share: its DOI, else its arXiv id, else its OpenAlex id,
/// else its title's words.
#[must_use]
pub fn work_key(
    doi: Option<&str>,
    arxiv: Option<&str>,
    openalex: Option<&str>,
    title: &str,
) -> String {
    if let Some(d) = doi.filter(|d| !d.is_empty()) {
        return format!("doi:{}", d.trim().to_lowercase());
    }
    if let Some(a) = arxiv.filter(|a| !a.is_empty()) {
        let a = a.trim().to_lowercase();
        let a = a.split('v').next().unwrap_or(&a).to_string();
        return format!("arxiv:{a}");
    }
    if let Some(o) = openalex.filter(|o| !o.is_empty()) {
        return format!("openalex:{}", o.trim().to_lowercase());
    }
    format!("title:{}", names::words(title).join(" "))
}

#[cfg(test)]
mod tests;
