//! Where the works of a walk of references and citations sit (design §18.3): close in meaning
//! and in the citation graph is close in space; groups named by the words their titles share.

use std::collections::{BTreeSet, HashMap};

use ep_connections_contract::work::{CiteLink, DiscoverCluster};

use crate::map::{groups, len, pair_median, place, sub};
use crate::names;

/// Most groups drawn.
pub const MAX_CLUSTERS: usize = 8;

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
pub fn layout(works: &[Walked], links: &[CiteLink]) -> Layout {
    let n = works.len();
    if n == 0 {
        return Layout::default();
    }
    let near = neighbours(n, links);
    let mut d = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in i + 1..n {
            let s = similarity(&works[i], &works[j], &near[i], &near[j]);
            let v = (1.0 - s).clamp(0.05, 1.0);
            d[i][j] = v;
            d[j][i] = v;
        }
    }
    let mut strength: HashMap<(usize, usize), f64> = HashMap::new();
    for l in links
        .iter()
        .filter(|l| l.from < n && l.to < n && l.from != l.to)
    {
        strength.insert((l.from.min(l.to), l.from.max(l.to)), 0.5);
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
