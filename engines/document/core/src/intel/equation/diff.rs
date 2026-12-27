//! Where two sequences part, as Python's `difflib.SequenceMatcher` finds it (the measurements of the
//! spike were made with it).

use std::collections::HashMap;
use std::hash::Hash;

/// The equal blocks of `a` and `b`: start in `a`, start in `b`, length.
#[allow(clippy::many_single_char_names)] // the names of the algorithm
fn blocks<T: Eq + Hash>(a: &[T], b: &[T]) -> Vec<(usize, usize, usize)> {
    let mut places: HashMap<&T, Vec<usize>> = HashMap::new();
    for (j, x) in b.iter().enumerate() {
        places.entry(x).or_default().push(j);
    }
    let longest = |(a0, a1, b0, b1): (usize, usize, usize, usize)| {
        let mut best = (a0, b0, 0);
        let mut ends: HashMap<usize, usize> = HashMap::new();
        for (i, x) in a.iter().enumerate().take(a1).skip(a0) {
            let mut now = HashMap::new();
            for &j in places.get(x).map_or(&[][..], Vec::as_slice) {
                if j < b0 {
                    continue;
                }
                if j >= b1 {
                    break;
                }
                let n = 1 + j
                    .checked_sub(1)
                    .and_then(|j| ends.get(&j))
                    .copied()
                    .unwrap_or(0);
                now.insert(j, n);
                if n > best.2 {
                    best = (i + 1 - n, j + 1 - n, n);
                }
            }
            ends = now;
        }
        best
    };
    let mut todo = vec![(0, a.len(), 0, b.len())];
    let mut out = Vec::new();
    while let Some(part) = todo.pop() {
        let (i, j, n) = longest(part);
        if n > 0 {
            out.push((i, j, n));
            todo.push((part.0, i, part.2, j));
            todo.push((i + n, part.1, j + n, part.3));
        }
    }
    out.sort_unstable();
    out
}

/// How alike two sequences are, 0 to 1.
#[must_use]
pub fn ratio<T: Eq + Hash>(a: &[T], b: &[T]) -> f64 {
    let all = a.len() + b.len();
    if all == 0 {
        return 1.0;
    }
    let same: usize = blocks(a, b).iter().map(|x| x.2).sum();
    #[allow(clippy::cast_precision_loss)] // short sequences
    let r = 2.0 * same as f64 / all as f64;
    r
}

/// The places where they differ: from and to in `a`, from and to in `b`.
#[must_use]
pub fn gaps<T: Eq + Hash>(a: &[T], b: &[T]) -> Vec<[usize; 4]> {
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    for (x, y, n) in blocks(a, b).into_iter().chain([(a.len(), b.len(), 0)]) {
        if i < x || j < y {
            out.push([i, x, j, y]);
        }
        (i, j) = (x + n, y + n);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_difflib() {
        let c = |s: &str| s.chars().collect::<Vec<_>>();
        // SequenceMatcher(None, "qabxcd", "abycdf").get_opcodes() and .ratio()
        assert_eq!(
            gaps(&c("qabxcd"), &c("abycdf")),
            [[0, 1, 0, 0], [3, 4, 2, 3], [6, 6, 5, 6]]
        );
        assert!((ratio(&c("abcd"), &c("bcde")) - 0.75).abs() < 1e-9);
        assert_eq!(gaps(&c("same"), &c("same")).len(), 0);
    }
}
