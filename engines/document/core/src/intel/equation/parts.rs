//! Cuts a picture of a formula into its parts and pairs them with the parts of another picture.

#![allow(
    clippy::many_single_char_names,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)] // boxes and ratios of small pictures

use super::super::formula::Gray;
use super::pixels::{Pix, blur, ink_resized, islands};

/// A sign with the pieces it is made of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// Its box.
    pub rect: Pix,
    /// How many islands of ink it has.
    pub pieces: usize,
}

/// A picture cut into parts, in reading order.
#[derive(Clone, Debug)]
pub struct Look {
    /// Height of an ordinary letter.
    pub letter: f64,
    /// The parts.
    pub parts: Vec<Part>,
    faces: Vec<Face>,
}

/// What a part looks like, whatever its size, and its size in letters.
#[derive(Clone, Debug)]
struct Face {
    ink: Vec<f32>,
    height: f64,
    width: f64,
}

/// The value below which `q` of the sorted values lie, between two of them if need be.
fn quantile(sorted: &[f64], q: f64) -> f64 {
    let at = q * (sorted.len() - 1) as f64;
    let i = at.floor() as usize;
    let next = sorted[(i + 1).min(sorted.len() - 1)];
    sorted[i] + (next - sorted[i]) * (at - at.floor())
}

/// The middle value.
#[must_use]
pub fn median(v: &[f64]) -> f64 {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    if v.is_empty() { 0.0 } else { quantile(&v, 0.5) }
}

fn w(b: &Pix) -> f64 {
    f64::from(b[2] - b[0])
}
fn h(b: &Pix) -> f64 {
    f64::from(b[3] - b[1])
}
fn shared(a: &Pix, b: &Pix) -> f64 {
    f64::from(a[2].min(b[2]) - a[0].max(b[0]))
}

fn letter_height(b: &[Pix]) -> f64 {
    let mut v: Vec<f64> = b
        .iter()
        .filter(|b| b[3] - b[1] > 6 && b[2] - b[0] < 4 * (b[3] - b[1]))
        .map(h)
        .collect();
    v.sort_by(f64::total_cmp);
    if v.is_empty() {
        20.0
    } else {
        quantile(&v, 0.6)
    }
}

fn root(p: &[usize], mut i: usize) -> usize {
    while p[i] != i {
        i = p[i];
    }
    i
}

/// Dot of i, accents, bars of = and of ≤ belong to their sign.
fn parts(g: &Gray) -> (Vec<Part>, f64) {
    let mut b = islands(g);
    let letter = letter_height(&b);
    b.sort_by_key(|b| b[1]);
    let n = b.len();
    let mut p: Vec<usize> = (0..n).collect();
    // A fraction line has something above and below.
    let bar: Vec<bool> = (0..n)
        .map(|i| {
            let me = &b[i];
            if h(me) > 0.16 * letter || w(me) < 0.35 * letter {
                return false;
            }
            // The short line of a small fraction has whole signs above and below, no dots or bars.
            let least = if w(me) < 0.7 * letter {
                0.4 * letter
            } else {
                0.0
            };
            let near = |c: &Pix, gap: i32| {
                f64::from(gap) < 0.7 * letter
                    && h(c) >= least
                    && shared(me, c) > 0.6 * w(c)
                    && !(h(c) < 0.16 * letter && (w(c) - w(me)).abs() < 0.15 * w(me))
            };
            let rest = || {
                b.iter()
                    .enumerate()
                    .filter(move |(j, _)| *j != i)
                    .map(|x| x.1)
            };
            rest().any(|c| c[3] <= me[1] + 1 && near(c, me[1] - c[3]))
                && rest().any(|c| c[1] >= me[3] - 1 && near(c, c[1] - me[3]))
        })
        .collect();
    for i in 0..n {
        for j in 0..n {
            if i == j || bar[i] || bar[j] {
                continue;
            }
            let (a, c) = (&b[i], &b[j]); // a above c
            let gap = f64::from(c[1] - a[3]);
            let (narrow, wide) = (w(a).min(w(c)), w(a).max(w(c)));
            // The bars of = are as wide as each other; they may stand a little further apart.
            let equals = h(a).max(h(c)) < 0.16 * letter && narrow > 0.85 * wide;
            // The dot of an italic j stands beside its stem rather than over it.
            let dot = h(a).max(w(a)) < 0.25 * letter;
            let over = if dot { 0.2 } else { 0.55 };
            if a[1] > c[1]
                || gap > if equals { 0.42 } else { 0.3 } * letter
                || shared(a, c) < over * narrow
            {
                continue;
            }
            if gap < 0.0 {
                // One inside the other.
                if shared(a, c) > 0.9 * narrow
                    && h(a).min(h(c)) < 0.5 * letter
                    && wide < 1.6 * letter
                    && h(a).max(h(c)) < 1.6 * letter
                {
                    let (x, y) = (root(&p, i), root(&p, j));
                    p[x] = y;
                }
                continue;
            }
            let little = h(a) < 0.42 * letter && w(a) < 2.2 * w(c).max(0.3 * letter) && w(a) > 0.0;
            let ratio = w(a) / w(c).max(1.0);
            let flat = h(c) < 0.25 * letter && w(c) < 1.5 * letter && 0.5 < ratio && ratio < 2.0;
            if (little
                && h(c) < 2.2 * letter
                && gap < 0.28 * letter
                && w(c) < 1.8 * letter
                && !(h(c) < 0.42 * letter && h(a) >= 0.25 * letter && gap > 0.12 * letter))
                || (flat && gap < 0.28 * letter && h(a) < 1.1 * letter)
                || (equals && gap >= 0.0 && wide < 1.5 * letter)
            {
                let (x, y) = (root(&p, i), root(&p, j));
                p[x] = y;
            }
        }
    }
    let mut groups: Vec<(usize, Part)> = Vec::new();
    for (i, x) in b.iter().enumerate() {
        let r = root(&p, i);
        match groups.iter_mut().find(|g| g.0 == r) {
            Some((_, g)) => {
                g.rect = [
                    g.rect[0].min(x[0]),
                    g.rect[1].min(x[1]),
                    g.rect[2].max(x[2]),
                    g.rect[3].max(x[3]),
                ];
                g.pieces += 1;
            }
            None => groups.push((
                r,
                Part {
                    rect: *x,
                    pieces: 1,
                },
            )),
        }
    }
    (groups.into_iter().map(|g| g.1).collect(), letter)
}

/// The parts cut at white gaps of at least `least` along an axis (0 across, 1 down).
fn cut(a: &[Part], axis: usize, least: f64) -> Vec<Vec<Part>> {
    let mut s = a.to_vec();
    s.sort_by_key(|x| x.rect[axis]);
    let mut out: Vec<Vec<Part>> = Vec::new();
    let mut end = 0;
    for x in s {
        let (from, to) = (x.rect[axis], x.rect[axis + 2]);
        match out.last_mut() {
            Some(l) if f64::from(from - end) < least => l.push(x),
            _ => out.push(vec![x]),
        }
        end = if out.len() == 1 && out[0].len() == 1 {
            to
        } else {
            end.max(to)
        };
    }
    out
}

/// Reading order, by cutting at white gaps.
fn order(a: Vec<Part>, letter: f64, top: bool) -> Vec<Part> {
    if a.len() < 2 {
        return a;
    }
    let all = |l: Vec<Vec<Part>>| {
        l.into_iter()
            .flat_map(|x| order(x, letter, false))
            .collect()
    };
    if top {
        let l = cut(&a, 1, 0.45 * letter);
        if l.len() > 1 && l.iter().all(|x| x.len() > 2) {
            return all(l);
        }
    }
    for axis in [0, 1] {
        let l = cut(&a, axis, 1.0);
        if l.len() > 1 {
            return all(l);
        }
    }
    let mut a = a;
    a.sort_by_key(|x| (x.rect[0], x.rect[1]));
    a
}

const FACE: usize = 26;
fn face(g: &Gray, b: Pix, letter: f64) -> Face {
    let (bw, bh) = (w(&b), h(&b));
    let f = 22.0 / bw.max(bh);
    let nw = (bw * f).round_ties_even().max(1.0) as usize;
    let nh = (bh * f).round_ties_even().max(1.0) as usize;
    let ink = ink_resized(g, b, nw, nh);
    let mut z = vec![0f32; FACE * FACE];
    let (x0, y0) = ((FACE - nw) / 2, (FACE - nh) / 2);
    for y in 0..nh {
        let to = (y0 + y) * FACE + x0;
        z[to..to + nw].copy_from_slice(&ink[y * nw..(y + 1) * nw]);
    }
    let mut z = blur(&z, FACE, FACE, 1.3);
    let mean = z.iter().sum::<f32>() / z.len() as f32;
    for v in &mut z {
        *v -= mean;
    }
    let long = z.iter().map(|v| v * v).sum::<f32>().sqrt() + 1e-6;
    for v in &mut z {
        *v /= long;
    }
    Face {
        ink: z,
        height: bh / letter,
        width: bw / letter,
    }
}

fn like(p: &Face, q: &Face) -> f64 {
    let s: f32 = p.ink.iter().zip(&q.ink).map(|(a, b)| a * b).sum();
    let r = |a: f64, b: f64| ((a + 0.12) / (b + 0.12)).ln().abs();
    f64::from(s) - 0.35 * (r(p.height, q.height) + r(p.width, q.width)).min(2.0)
}

/// Cut a picture into its parts.
#[must_use]
pub fn look(g: &Gray) -> Look {
    let (a, letter) = parts(g);
    let parts = order(a, letter, true);
    let faces = parts.iter().map(|x| face(g, x.rect, letter)).collect();
    Look {
        letter,
        parts,
        faces,
    }
}

/// The best run of pairs in reading order: for each part of `p` its partner in `q` and how alike
/// they are, and how many parts of `q` are left over.
#[must_use]
#[allow(clippy::float_cmp)] // the same number, copied
pub fn pair(p: &Look, q: &Look) -> (Vec<Option<(usize, f64)>>, usize) {
    let (n, m) = (p.parts.len(), q.parts.len());
    let s: Vec<Vec<f64>> = p
        .faces
        .iter()
        .map(|a| q.faces.iter().map(|b| like(a, b)).collect())
        .collect();
    let mut d = vec![vec![0f64; m + 1]; n + 1];
    for i in 1..=n {
        for j in 1..=m {
            d[i][j] = d[i - 1][j]
                .max(d[i][j - 1])
                .max(d[i - 1][j - 1] + s[i - 1][j - 1] - 0.12);
        }
    }
    let (mut i, mut j) = (n, m);
    let mut out = vec![None; n];
    let mut paired = 0;
    while i > 0 && j > 0 {
        if d[i][j] == d[i - 1][j] {
            i -= 1;
        } else if d[i][j] == d[i][j - 1] {
            j -= 1;
        } else {
            out[i - 1] = Some((j - 1, s[i - 1][j - 1]));
            paired += 1;
            i -= 1;
            j -= 1;
        }
    }
    (out, m - paired)
}

/// How much better two parts of `q` would fit `p` with their places changed over, at most. Shape
/// alone counts, so a letter in an index and one on the line can be told apart too. Above nothing
/// when two signs of a formula stand in each other's place: such a formula has all the right signs.
#[must_use]
pub fn changed_over(p: &Look, q: &Look, pairs: &[(usize, usize)]) -> f64 {
    let shape = |i: usize, j: usize| -> f64 {
        let (a, b) = (&p.faces[i].ink, &q.faces[j].ink);
        f64::from(a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>())
    };
    let own: Vec<f64> = pairs.iter().map(|&(i, j)| shape(i, j)).collect();
    let mut most = 0.0f64;
    for (a, &(i, j)) in pairs.iter().enumerate() {
        for (b, &(k, l)) in pairs.iter().enumerate().skip(a + 1) {
            most = most.max(shape(i, l) + shape(k, j) - own[a] - own[b]);
        }
    }
    most
}

/// How alike two pictures are, part by part.
#[must_use]
pub fn likeness(p: &Look, q: &Look) -> f64 {
    pair(p, q).0.iter().flatten().map(|x| x.1).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(boxes: &[[usize; 4]]) -> Gray {
        let (w, h) = (200, 80);
        let mut data = vec![255u8; w * h];
        for b in boxes {
            for y in b[1]..b[3] {
                data[y * w + b[0]..y * w + b[2]].fill(0);
            }
        }
        Gray {
            width: 200,
            height: 80,
            data,
        }
    }

    #[test]
    fn signs_of_several_pieces_are_one_part() {
        let letters = [[10, 20, 25, 44], [150, 20, 165, 44], [170, 20, 185, 44]];
        // The bars of =, a little far apart.
        let mut b = letters.to_vec();
        b.extend([[60, 27, 84, 29], [60, 37, 84, 39]]);
        assert_eq!(look(&picture(&b)).parts.len(), 4);
        // A dot beside the stem it belongs to.
        let mut b = letters.to_vec();
        b.extend([[68, 20, 72, 24], [60, 27, 69, 48]]);
        assert_eq!(look(&picture(&b)).parts.len(), 4);
        // A small fraction: two digits and a line.
        let mut b = letters.to_vec();
        b.extend([[62, 14, 70, 28], [60, 31, 72, 33], [62, 36, 70, 50]]);
        assert_eq!(look(&picture(&b)).parts.len(), 6);
    }

    #[test]
    fn signs_in_each_others_place_are_noticed() {
        // A tall bar and a wide one, apart and not in each other's place.
        let right = look(&picture(&[[10, 10, 16, 40], [40, 20, 70, 30]]));
        let turned = look(&picture(&[[10, 20, 40, 30], [64, 10, 70, 40]]));
        let pairs = [(0, 0), (1, 1)];
        assert!(changed_over(&right, &right, &pairs) < 0.01);
        assert!(changed_over(&right, &turned, &pairs) > 0.4);
    }
}
