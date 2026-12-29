//! The groups of the library map and their levels (docs/design/plan-0.3.2.md, *Groups of the map*).
//!
//! Papers on one subject are all alike: the same words, and vectors that point nearly one way.
//! What they share is taken out before they are compared, for the whole map and again inside each
//! group: that is what lets a library on one subject fall into parts, and a part into its own.
//! Each group is cut by itself, so the groups of a finer level always lie inside one of the
//! coarser. A cut counts only when it stands clearly apart; without one there are no groups.
//! Pure and deterministic.

use std::collections::{BTreeMap, HashMap};

/// Most groups of the broad level.
const MOST: usize = 12;
/// Most parts one group falls into.
const MOST_PARTS: usize = 8;
/// Cuts with at most this many pieces, the small ones among them, are weighed.
const PIECES: usize = 80;
/// Papers a part of a group has at least.
const LEAST_PART: usize = 3;
/// A group with fewer papers is not cut again.
const CUT_AGAIN: usize = 8;
/// The mean silhouette from which a cut stands apart. Measured on made-up libraries: papers of one
/// topic, cut at random, reach 0.04; true parts begin at 0.05 and are mostly above 0.1.
const APART: f64 = 0.045;
/// By how much more a cut of few papers must stand apart: this divided by their number, as chance
/// parts few papers more easily than many.
const FEW: f64 = 0.6;
/// The share of the nearest papers that are of a paper's own group, above chance.
const AGREE: f64 = 0.5;
/// The share of the papers the groups of a cut hold at least; and the parts of a group.
const HOLDS: (f64, f64) = (0.6, 0.7);
/// How much a strong connection shortens the distance of two papers.
const PULL: f64 = 0.25;

/// Papers as members of a group.
pub(crate) type Group = Vec<usize>;

/// What is known of the papers of a map to group them by.
pub(crate) struct About {
    /// The words of their titles and openings, counted; empty when there are none to read.
    pub(crate) words: Vec<BTreeMap<String, f64>>,
    /// The vector of what each is about, when all but a few have one made by one model.
    pub(crate) meaning: Vec<Option<Vec<f64>>>,
    /// How strongly two of them are connected (0–1), the smaller index first.
    pub(crate) links: HashMap<(usize, usize), f64>,
}

/// The cosine of two unit word vectors.
fn word_cosine(a: &BTreeMap<&str, f64>, b: &BTreeMap<&str, f64>) -> f64 {
    let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    small
        .iter()
        .filter_map(|(k, x)| large.get(k).map(|y| x * y))
        .sum()
}

#[allow(clippy::cast_precision_loss)] // paper counts
fn count(n: usize) -> f64 {
    n as f64
}

fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return 0.5;
    }
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// Likeness (0–1) of every two members by one thing known of them; none when it is not known.
type Likeness = Vec<Vec<Option<f64>>>;

fn likeness<T>(of: &[Option<T>], like: impl Fn(&T, &T) -> f64) -> Likeness {
    let n = of.len();
    let mut out = vec![vec![None; n]; n];
    for i in 0..n {
        for j in i + 1..n {
            if let (Some(a), Some(b)) = (&of[i], &of[j]) {
                let x = Some(like(a, b).clamp(0.0, 1.0));
                out[i][j] = x;
                out[j][i] = x;
            }
        }
    }
    out
}

impl About {
    /// How alike the words of the members are: rare words among *them* count most, one that all
    /// of them use counts nothing.
    fn by_words(&self, members: &[usize]) -> Likeness {
        let mut used: BTreeMap<&str, usize> = BTreeMap::new();
        for k in members.iter().flat_map(|&i| self.words[i].keys()) {
            *used.entry(k.as_str()).or_default() += 1;
        }
        let n = count(members.len());
        let vectors: Vec<Option<BTreeMap<&str, f64>>> = members
            .iter()
            .map(|&i| {
                let words = &self.words[i];
                if words.is_empty() {
                    return None;
                }
                let mut v: BTreeMap<&str, f64> = words
                    .iter()
                    .filter_map(|(k, x)| {
                        let of = used.get(k.as_str()).copied().unwrap_or(0);
                        let rare = ((1.0 + n) / (1.0 + count(of))).ln();
                        (of >= 2 && rare > 0.0)
                            .then(|| (k.as_str(), (1.0 + x.ln().max(0.0)) * rare))
                    })
                    .collect();
                let long = v.values().map(|x| x * x).sum::<f64>().sqrt();
                if long > 1e-12 {
                    for x in v.values_mut() {
                        *x /= long;
                    }
                }
                Some(v)
            })
            .collect();
        likeness(&vectors, word_cosine)
    }

    /// How alike the members' meaning is once what they share is taken out: the more of them, the
    /// surer their mean is that.
    fn by_meaning(&self, members: &[usize]) -> Likeness {
        let known: Vec<&Vec<f64>> = members
            .iter()
            .filter_map(|&i| self.meaning[i].as_ref())
            .collect();
        let mut shared = vec![0.0; known.first().map_or(0, |v| v.len())];
        for v in &known {
            for (s, x) in shared.iter_mut().zip(*v) {
                *s += x / (count(known.len()) + 2.0);
            }
        }
        let own: Vec<Option<Vec<f64>>> = members
            .iter()
            .map(|&i| {
                let v = self.meaning[i].as_ref()?;
                let v: Vec<f64> = v.iter().zip(&shared).map(|(x, s)| x - s).collect();
                let long = v.iter().map(|x| x * x).sum::<f64>().sqrt();
                (long > 1e-9).then(|| v.into_iter().map(|x| x / long).collect())
            })
            .collect();
        likeness(&own, |a, b| a.iter().zip(b).map(|(x, y)| x * y).sum())
    }

    /// Distances (0–1) between the members: how unlike their words are and how unlike their
    /// meaning, half each when both are known; shorter by a strong connection. A pair of which
    /// nothing is known is as far as most are.
    pub(crate) fn distances(&self, members: &[usize]) -> Vec<Vec<f64>> {
        self.apart(members, &self.by_words(members))
    }

    fn apart(&self, members: &[usize], words: &Likeness) -> Vec<Vec<f64>> {
        let n = members.len();
        let meaning = self.by_meaning(members);
        let mut d = vec![vec![0.0; n]; n];
        let mut known = Vec::new();
        for i in 0..n {
            for j in i + 1..n {
                let far = match (words[i][j], meaning[i][j]) {
                    (Some(w), Some(m)) => 1.0 - f64::midpoint(w, m),
                    (Some(x), None) | (None, Some(x)) => 1.0 - x,
                    (None, None) => {
                        d[i][j] = f64::NAN;
                        continue;
                    }
                };
                d[i][j] = far;
                known.push(far);
            }
        }
        let most = median(known);
        for i in 0..n {
            for j in i + 1..n {
                let (a, b) = (members[i], members[j]);
                let link = self.links.get(&(a.min(b), a.max(b))).copied();
                let (far, pull) = if d[i][j].is_nan() {
                    (most, 2.0 * PULL)
                } else {
                    (d[i][j], PULL)
                };
                let far = far * pull.mul_add(-link.unwrap_or(0.0), 1.0);
                d[i][j] = far;
                d[j][i] = far;
            }
        }
        d
    }

    /// The groups the members fall into, by their place among them; none when no cut stands apart.
    fn cut(&self, members: &[usize], least: usize, most: usize, holds: f64) -> Vec<Group> {
        let n = members.len();
        let words = self.by_words(members);
        let d = self.apart(members, &words);
        // One group beside papers that are alone is a finding in a small library only.
        let fewest = if n < CUT_AGAIN { 1 } else { 2 };
        let mut best: Option<(f64, Vec<Group>)> = None;
        for_each_cut(&d, |pieces| {
            let mut groups = 0;
            // A piece too small for a group is papers alone.
            let mut parts: Vec<Group> = Vec::new();
            for p in pieces {
                if p.len() >= least {
                    groups += 1;
                    parts.push(p.clone());
                } else {
                    parts.extend(p.iter().map(|&i| vec![i]));
                }
            }
            if groups < fewest || groups > most {
                return;
            }
            let s = silhouette(&d, &parts);
            if best.as_ref().is_none_or(|(x, _)| s > x + 1e-9) {
                parts.retain(|p| p.len() >= least);
                best = Some((s, parts));
            }
        });
        let Some((s, groups)) = best else {
            return Vec::new();
        };
        if s < APART + FEW / count(n) || agreement(&d, &groups) < AGREE {
            return Vec::new();
        }
        let groups = told_by_words(&words, groups, least);
        let held: usize = groups.iter().map(Vec::len).sum();
        if groups.len() < fewest || count(held) < holds * count(n) {
            return Vec::new();
        }
        groups
            .into_iter()
            .map(|g| g.into_iter().map(|i| members[i]).collect())
            .collect()
    }

    /// The parts of a group, or the group itself.
    fn parts(&self, g: &Group) -> Vec<Group> {
        let parts = if g.len() < CUT_AGAIN {
            Vec::new()
        } else {
            self.cut(g, LEAST_PART, MOST_PARTS, HOLDS.1)
        };
        if parts.is_empty() {
            vec![g.clone()]
        } else {
            parts
        }
    }

    /// The levels of groups, the broad one first: one to three that differ, or none. Every group
    /// of a level lies inside one of the level before; a paper in none fits nowhere. Groups are in
    /// the order of their first paper.
    pub(crate) fn levels(&self) -> Vec<Vec<Group>> {
        let n = self.words.len();
        let all: Group = (0..n).collect();
        let least = (n / 40).max(2);
        let mut broad = Vec::new();
        let mut todo = if n < 3 {
            Vec::new()
        } else {
            self.cut(&all, least, MOST, HOLDS.0)
        };
        // One that still holds more than a third of all is cut once more.
        while let Some(g) = todo.pop() {
            let parts = if g.len() * 3 > n && n >= 3 * CUT_AGAIN {
                self.cut(&g, least.max(LEAST_PART), MOST, HOLDS.1)
            } else {
                Vec::new()
            };
            if parts.is_empty() {
                broad.push(g);
            } else {
                todo.extend(parts);
            }
        }
        if broad.is_empty() {
            return Vec::new();
        }
        let mut levels = vec![broad];
        for _ in 0..2 {
            let above = levels.last().map_or(&[][..], Vec::as_slice);
            let finer: Vec<Group> = above.iter().flat_map(|g| self.parts(g)).collect();
            // One that divides next to nothing more is no level of its own.
            if finer.len() * 5 < above.len() * 6 {
                break;
            }
            levels.push(finer);
        }
        for level in &mut levels {
            level.sort_unstable();
        }
        levels
    }
}

/// Average-link groups (Lance–Williams) of papers at distances `d`: `see` is shown every cut of
/// them from [`PIECES`] pieces to two.
#[allow(clippy::needless_range_loop)] // a symmetric matrix, by index
pub(crate) fn for_each_cut(d: &[Vec<f64>], mut see: impl FnMut(&[Group])) {
    let n = d.len();
    let mut groups: Vec<Group> = (0..n).map(|i| vec![i]).collect();
    let mut far: Vec<Vec<f64>> = d.to_vec();
    let mut live: Vec<usize> = (0..n).collect();
    while live.len() > 2 {
        let mut near: Option<(f64, usize, usize)> = None;
        for (at, &a) in live.iter().enumerate() {
            for &b in &live[at + 1..] {
                if near.is_none_or(|(x, _, _)| far[a][b] < x) {
                    near = Some((far[a][b], a, b));
                }
            }
        }
        let Some((_, a, b)) = near else { return };
        let (of_a, of_b) = (count(groups[a].len()), count(groups[b].len()));
        live.retain(|&g| g != b);
        for &c in live.iter().filter(|&&c| c != a) {
            let mean = of_a.mul_add(far[a][c], of_b * far[b][c]) / (of_a + of_b);
            far[a][c] = mean;
            far[c][a] = mean;
        }
        let moved = std::mem::take(&mut groups[b]);
        groups[a].extend(moved);
        groups[a].sort_unstable();
        if live.len() <= PIECES {
            let pieces: Vec<Group> = live.iter().map(|&g| groups[g].clone()).collect();
            see(&pieces);
        }
    }
}

/// The mean silhouette of a cut: for each paper in a group of two or more, how much nearer it is
/// to its own group than to the next (−1 to 1); a paper alone counts 0.
pub(crate) fn silhouette(d: &[Vec<f64>], parts: &[Group]) -> f64 {
    let mean = |i: usize, p: &[usize]| -> f64 {
        let others = p.iter().filter(|&&j| j != i);
        others.clone().map(|&j| d[i][j]).sum::<f64>() / count(others.count().max(1))
    };
    let mut total = 0.0;
    for (at, own) in parts.iter().enumerate().filter(|(_, p)| p.len() > 1) {
        for &i in own {
            let inside = mean(i, own);
            let next = parts
                .iter()
                .enumerate()
                .filter(|(g, _)| *g != at)
                .map(|(_, p)| mean(i, p))
                .fold(f64::INFINITY, f64::min);
            let larger = inside.max(next);
            if larger > 1e-12 && next.is_finite() {
                total += (next - inside) / larger;
            }
        }
    }
    total / count(d.len().max(1))
}

/// How far the nearest papers of each paper in a group are of that group too: 1 when all are, 0
/// when no more than by chance.
fn agreement(d: &[Vec<f64>], groups: &[Group]) -> f64 {
    let n = d.len();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a small number
    let looked = ((count(n).sqrt() * 0.75).round() as usize).clamp(2, 10);
    let (mut sum, mut papers) = (0.0, 0);
    for g in groups.iter().filter(|g| g.len() < n) {
        let chance = count(g.len() - 1) / count(n - 1);
        for &i in g {
            let mut near: Vec<usize> = (0..n).filter(|&j| j != i).collect();
            near.sort_by(|&a, &b| d[i][a].total_cmp(&d[i][b]).then(a.cmp(&b)));
            near.truncate(looked.min(g.len() - 1));
            let own = near.iter().filter(|j| g.binary_search(j).is_ok()).count();
            sum += (count(own) / count(near.len()) - chance) / (1.0 - chance);
            papers += 1;
        }
    }
    if papers == 0 {
        return 0.0;
    }
    sum / f64::from(papers)
}

/// The groups whose papers share words of their own, each without the papers that do not. Papers
/// that are only alike in being none of the others (each on something else) make no group, and one
/// on something else stays in none. All stay when there are no words to read.
fn told_by_words(words: &Likeness, groups: Vec<Group>, least: usize) -> Vec<Group> {
    // How much more alike a paper is to its group than to the others.
    let own = |i: usize, g: &Group| -> Option<f64> {
        let mut sums = [(0.0, 0); 2];
        for (j, x) in words[i].iter().enumerate() {
            if let Some(x) = x {
                let sum = &mut sums[usize::from(g.binary_search(&j).is_ok())];
                sum.0 += x;
                sum.1 += 1;
            }
        }
        let [outside, inside] = sums.map(|(s, n)| (n > 0).then(|| s / f64::from(n)));
        Some(inside? - outside?)
    };
    let of: Vec<Vec<Option<f64>>> = groups
        .iter()
        .map(|g| g.iter().map(|&i| own(i, g)).collect())
        .collect();
    let usual = median(of.iter().flatten().flatten().copied().collect());
    let tells = |x: f64, share: f64| x > 0.0 && x >= share * usual;
    groups
        .into_iter()
        .zip(of)
        .filter(|(_, of)| {
            let known: Vec<f64> = of.iter().flatten().copied().collect();
            known.is_empty() || tells(known.iter().sum::<f64>() / count(known.len()), 1.0 / 3.0)
        })
        .map(|(g, of)| {
            (g.into_iter().zip(of))
                .filter(|(_, x)| x.is_none_or(|x| tells(x, 0.2)))
                .map(|(i, _)| i)
                .collect::<Group>()
        })
        .filter(|g| g.len() >= least)
        .collect()
}
