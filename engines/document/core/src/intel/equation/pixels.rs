//! Small picture work for comparing two drawings: islands of ink, resizing, blurring.

#![allow(
    clippy::many_single_char_names,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)] // coordinates and weights of small pictures

use super::super::formula::Gray;

/// A box in pixels: left, top, right, bottom (the last two just outside).
pub type Pix = [i32; 4];

/// The boxes of all islands of ink (touching pixels, also over corners) of four pixels or more.
#[must_use]
pub fn islands(g: &Gray) -> Vec<Pix> {
    let (w, h) = (g.width as usize, g.height as usize);
    let mut seen = vec![false; w * h];
    let mut out = Vec::new();
    let mut todo = Vec::new();
    for start in 0..w * h {
        if seen[start] || g.data[start] >= 150 {
            continue;
        }
        seen[start] = true;
        todo.push(start);
        let (mut b, mut n) = ([i32::MAX, i32::MAX, 0, 0], 0);
        while let Some(i) = todo.pop() {
            let (x, y) = ((i % w) as i32, (i / w) as i32);
            b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
            n += 1;
            for ny in (y - 1).max(0)..=(y + 1).min(h as i32 - 1) {
                for nx in (x - 1).max(0)..=(x + 1).min(w as i32 - 1) {
                    let j = ny as usize * w + nx as usize;
                    if !seen[j] && g.data[j] < 150 {
                        seen[j] = true;
                        todo.push(j);
                    }
                }
            }
        }
        if n >= 4 {
            out.push(b);
        }
    }
    out
}

/// The picture without its blank edges, with a small margin.
#[must_use]
pub fn trim(g: &Gray, margin: u32) -> Gray {
    let blank = Gray {
        width: 20,
        height: 20,
        data: vec![255; 400],
    };
    let w = g.width as usize;
    if w == 0 {
        return blank;
    }
    let (mut x0, mut x1, mut y0, mut y1) = (usize::MAX, 0, usize::MAX, 0);
    for (y, row) in g.data.chunks_exact(w).enumerate() {
        if let Some(a) = row.iter().position(|p| *p < 160) {
            let b = row.iter().rposition(|p| *p < 160).unwrap_or(a);
            x0 = x0.min(a);
            x1 = x1.max(b + 1);
            y0 = y0.min(y);
            y1 = y + 1;
        }
    }
    if x1 == 0 {
        return blank;
    }
    let m = margin as usize;
    let (nw, nh) = (x1 - x0 + 2 * m, y1 - y0 + 2 * m);
    let mut data = vec![255u8; nw * nh];
    for y in y0..y1 {
        let to = (y - y0 + m) * nw + m;
        data[to..to + x1 - x0].copy_from_slice(&g.data[y * w + x0..y * w + x1]);
    }
    Gray {
        width: u32::try_from(nw).unwrap_or(0),
        height: u32::try_from(nh).unwrap_or(0),
        data,
    }
}

/// Which source pixels one pixel of the result is made of, and how much of each.
type Weights = Vec<Vec<(usize, f32)>>;

/// Shrinking takes the mean over the area of a pixel.
fn area(from: usize, to: usize) -> Weights {
    let scale = from as f64 / to as f64;
    (0..to)
        .map(|d| {
            let a = d as f64 * scale;
            let b = a + scale;
            let cell = scale.min(from as f64 - a);
            let (s1, s2) = (a.ceil(), (b.floor()).min(from as f64));
            let s1 = s1.min(s2);
            let mut w = Vec::new();
            if s1 - a > 1e-3 {
                w.push((s1 as usize - 1, ((s1 - a) / cell) as f32));
            }
            for s in s1 as usize..s2 as usize {
                w.push((s, (1.0 / cell) as f32));
            }
            if b - s2 > 1e-3 && (s2 as usize) < from {
                w.push((s2 as usize, ((b - s2).min(1.0).min(cell) / cell) as f32));
            }
            w
        })
        .collect()
}

/// Enlarging keeps every pixel's area and mixes two only where they meet.
fn spread(from: usize, to: usize) -> Weights {
    let scale = from as f64 / to as f64;
    let inv = to as f64 / from as f64;
    (0..to)
        .map(|d| {
            let s = (d as f64 * scale).floor();
            let f = ((d + 1) as f64 - (s + 1.0) * inv) as f32;
            let f = if f <= 0.0 { 0.0 } else { f - f.floor() };
            let s = s as usize;
            if s + 1 >= from {
                vec![(from - 1, 1.0)]
            } else {
                vec![(s, 1.0 - f), (s + 1, f)]
            }
        })
        .collect()
}

/// The part `b` of the picture as ink (0 is paper), resized.
#[must_use]
pub fn ink_resized(g: &Gray, b: Pix, w: usize, h: usize) -> Vec<f32> {
    let (x0, y0) = (b[0] as usize, b[1] as usize);
    let (sw, sh) = ((b[2] - b[0]) as usize, (b[3] - b[1]) as usize);
    let shrink = sw >= w && sh >= h;
    let of = |from, to| {
        if shrink {
            area(from, to)
        } else {
            spread(from, to)
        }
    };
    let (wx, wy) = (of(sw, w), of(sh, h));
    let mut rows = vec![0f32; sh * w];
    for y in 0..sh {
        let row = &g.data[(y0 + y) * g.width as usize + x0..];
        for (x, ws) in wx.iter().enumerate() {
            rows[y * w + x] = ws.iter().map(|(i, k)| f32::from(255 - row[*i]) * k).sum();
        }
    }
    let mut out = vec![0f32; w * h];
    for (y, ws) in wy.iter().enumerate() {
        for x in 0..w {
            let v: f32 = ws.iter().map(|(i, k)| rows[i * w + x] * k).sum();
            out[y * w + x] = v.round_ties_even().clamp(0.0, 255.0);
        }
    }
    out
}

/// Gaussian blur of a `w` × `h` picture; the edges are mirrored.
#[must_use]
pub fn blur(a: &[f32], w: usize, h: usize, sigma: f64) -> Vec<f32> {
    let r = (((sigma * 8.0 + 1.0).round_ties_even() as usize) | 1) / 2;
    let mut k: Vec<f64> = (0..=2 * r)
        .map(|i| {
            let x = i as f64 - r as f64;
            (-x * x / (2.0 * sigma * sigma)).exp()
        })
        .collect();
    let sum: f64 = k.iter().sum();
    for v in &mut k {
        *v /= sum;
    }
    let mirror = |i: isize, n: usize| -> usize {
        let last = n as isize - 1;
        if last == 0 {
            return 0;
        }
        let mut i = i;
        while i < 0 || i > last {
            i = if i < 0 { -i } else { 2 * last - i };
        }
        i as usize
    };
    let at = |x: usize, d: usize, n: usize| mirror(x as isize + d as isize - r as isize, n);
    let mut tmp = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            tmp[y * w + x] = k
                .iter()
                .enumerate()
                .map(|(d, v)| *v as f32 * a[y * w + at(x, d, w)])
                .sum();
        }
    }
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            out[y * w + x] = k
                .iter()
                .enumerate()
                .map(|(d, v)| *v as f32 * tmp[at(y, d, h) * w + x])
                .sum();
        }
    }
    out
}
