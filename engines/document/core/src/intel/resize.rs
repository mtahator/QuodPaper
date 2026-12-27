//! Resizing grey pictures exactly as Pillow does, so that the formula model sees what its reference
//! implementation saw.

use super::formula::Gray;

/// Resampling filters, as the reference's image library (Pillow) has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// Straight lines between pixels.
    Bilinear,
    /// Sharper.
    Lanczos,
}

impl Filter {
    fn support(self) -> f64 {
        match self {
            Self::Bilinear => 1.0,
            Self::Lanczos => 3.0,
        }
    }

    fn weight(self, x: f64) -> f64 {
        let sinc = |x: f64| {
            if x == 0.0 {
                1.0
            } else {
                let px = x * std::f64::consts::PI;
                px.sin() / px
            }
        };
        match self {
            Self::Bilinear => (1.0 - x.abs()).max(0.0),
            Self::Lanczos if x.abs() < 3.0 => sinc(x) * sinc(x / 3.0),
            Self::Lanczos => 0.0,
        }
    }
}

/// Fixed-point precision of Pillow's 8-bit resampling.
const PRECISION_BITS: u32 = 32 - 8 - 2;

/// Pillow's coefficients for one axis: for each output pixel, the first input pixel and the
/// fixed-point weights (`precompute_coeffs` + `normalize_coeffs_8bpc`), so results match it.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn coeffs(in_size: u32, out_size: u32, f: Filter) -> Vec<(usize, Vec<i64>)> {
    let scale = f64::from(in_size) / f64::from(out_size);
    let filterscale = scale.max(1.0);
    let support = f.support() * filterscale;
    (0..out_size)
        .map(|xx| {
            let center = (f64::from(xx) + 0.5) * scale;
            let ss = 1.0 / filterscale;
            let xmin = ((center - support + 0.5) as i64).max(0);
            let xmax = ((center + support + 0.5) as i64).min(i64::from(in_size)) - xmin;
            let k: Vec<f64> = (0..xmax.max(0))
                .map(|x| f.weight(((x + xmin) as f64 - center + 0.5) * ss))
                .collect();
            let ww: f64 = k.iter().sum();
            let k = k
                .iter()
                .map(|&w| {
                    let w = if ww == 0.0 { w } else { w / ww };
                    let v = w * f64::from(1u32 << PRECISION_BITS);
                    (if v < 0.0 { v - 0.5 } else { v + 0.5 }) as i64
                })
                .collect();
            (xmin as usize, k)
        })
        .collect()
}

fn clip8(ss: i64) -> u8 {
    u8::try_from((ss >> PRECISION_BITS).clamp(0, 255)).unwrap_or(255)
}

/// Resize as Pillow does (`Image.resize` with BILINEAR or LANCZOS on an 8-bit grey image):
/// horizontal pass, then vertical, each rounded to 8 bits.
#[allow(clippy::many_single_char_names)] // image, size, filter and weights, as in Pillow
#[must_use]
pub fn resize(g: &Gray, w: u32, h: u32, f: Filter) -> Gray {
    let (w, h) = (w.max(1), h.max(1));
    let mut cur = g.clone();
    if w != cur.width {
        let k = coeffs(cur.width, w, f);
        let mut data = Vec::with_capacity((w * cur.height) as usize);
        for y in 0..cur.height {
            let row = &cur.data[(y * cur.width) as usize..((y + 1) * cur.width) as usize];
            for (xmin, ks) in &k {
                let mut ss: i64 = 1 << (PRECISION_BITS - 1);
                for (i, kv) in ks.iter().enumerate() {
                    ss += i64::from(row[xmin + i]) * kv;
                }
                data.push(clip8(ss));
            }
        }
        cur = Gray {
            width: w,
            height: cur.height,
            data,
        };
    }
    if h != cur.height {
        let k = coeffs(cur.height, h, f);
        let mut data = Vec::with_capacity((cur.width * h) as usize);
        for (ymin, ks) in &k {
            for x in 0..cur.width {
                let mut ss: i64 = 1 << (PRECISION_BITS - 1);
                for (i, kv) in ks.iter().enumerate() {
                    let y = u32::try_from(ymin + i).unwrap_or(0);
                    ss += i64::from(cur.data[(y * cur.width + x) as usize]) * kv;
                }
                data.push(clip8(ss));
            }
        }
        cur = Gray {
            width: cur.width,
            height: h,
            data,
        };
    }
    cur
}
