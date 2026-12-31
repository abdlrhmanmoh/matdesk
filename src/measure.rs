//! Figures of a picture: its color, and how much its lightness varies at three sizes.
use crate::mathlib::Math as _;
use crate::srgb_to_linear;
use std::fmt;

/// Side of the picture that repetition is read from.
const COARSE: usize = 64;
/// The broadest shapes: up to this many waves over the tile, in any direction.
const BROAD: f64 = 3.5;

/// How much of a tile's color sits in shapes so broad that the eye finds them again in
/// every repeat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Repetition {
    /// Spread of the color (CIELAB, lightness from 0 to 100) in one to three waves per tile.
    pub broad: f64,
    /// Where those shapes stand out most, in tile fractions from the top left.
    pub at: [f64; 2],
}

impl Repetition {
    /// Measure one tile given as packed RGB rows.
    pub fn new([w, h]: [usize; 2], rgb: &[u8]) -> Self {
        assert!(w > 0 && h > 0 && rgb.len() == 3 * w * h, "packed RGB rows");
        let (columns, rows) = (COARSE.min(w), COARSE.min(h));
        let mut cells = vec![([0f64; 3], 0f64); columns * rows];
        for (i, texel) in rgb.as_chunks::<3>().0.iter().enumerate() {
            let (sum, count) = &mut cells[i / w * rows / h * columns + i % w * columns / w];
            for c in 0..3 {
                sum[c] += f64::from(srgb_to_linear(f32::from(texel[c]) / 255.));
            }
            *count += 1.;
        }
        let colors: Vec<[f64; 3]> = (cells.iter())
            .map(|(sum, count)| lab(sum.map(|v| v / count)))
            .collect();
        let turn = |i: usize, n: usize| std::f64::consts::TAU * i as f64 / n as f64;
        let mut broad = vec![[0f64; 3]; colors.len()];
        let most = BROAD as i32;
        // One of each pair of opposite waves; the other holds the same.
        for (kx, ky) in (0..=most).flat_map(|y| (-most..=most).map(move |x| (x, y))) {
            if (ky, kx) <= (0, 0) || f64::from(kx * kx + ky * ky).sqrt() > BROAD {
                continue;
            }
            // Waves finer than the cells of a very small picture cannot be told.
            if 2 * kx.unsigned_abs() as usize >= columns || 2 * ky as usize >= rows {
                continue;
            }
            let phase = |i: usize| {
                f64::from(kx) * turn(i % columns, columns) + f64::from(ky) * turn(i / columns, rows)
            };
            let mut wave = [[0f64; 2]; 3];
            for (i, color) in colors.iter().enumerate() {
                let (sin, cos) = phase(i).m_sin_cos();
                for c in 0..3 {
                    wave[c][0] += color[c] * cos * 2. / colors.len() as f64;
                    wave[c][1] += color[c] * sin * 2. / colors.len() as f64;
                }
            }
            for (i, value) in broad.iter_mut().enumerate() {
                let (sin, cos) = phase(i).m_sin_cos();
                for c in 0..3 {
                    value[c] += wave[c][0] * cos + wave[c][1] * sin;
                }
            }
        }
        let far: Vec<f64> = (broad.iter())
            .map(|v| v.iter().map(|x| x * x).sum())
            .collect();
        let (most, _) = (far.iter().enumerate())
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap();
        Self {
            broad: (far.iter().sum::<f64>() / far.len() as f64).sqrt(),
            at: [
                ((most % columns) as f64 + 0.5) / columns as f64,
                ((most / columns) as f64 + 0.5) / rows as f64,
            ],
        }
    }
}

/// Rows of the finest grid, and of the two that separate fine, middle and coarse.
const ROWS: [usize; 3] = [512, 128, 16];

#[derive(Clone, Debug, PartialEq)]
pub struct Measure {
    /// Mean color in sRGB from 0 to 255.
    pub mean: [f64; 3],
    /// The gray that 1 % of the picture stays below, the middle one, and the one that
    /// 1 % is above, in sRGB from 0 to 255.
    pub grays: [f64; 3],
    /// Mean distance of a color from gray, 0 to 1.
    pub saturation: f64,
    /// Spread of the lightness, which runs from 0 to 100, in parts smaller than 1/128 of
    /// the height, up to 1/16 of it, and larger. The first is not a number below 128 rows.
    pub contrast: [f64; 3],
    /// Mean lightness, green to red and blue to yellow (CIELAB).
    lab: [f64; 3],
}

impl Measure {
    /// Measure packed RGB rows. Pictures to compare need the same `rows`, at most the
    /// height of the lower one.
    pub fn new([w, h]: [usize; 2], rgb: &[u8], rows: usize) -> Self {
        assert!(w > 0 && h > 0 && rgb.len() == 3 * w * h, "packed RGB rows");
        let count = (w * h) as f64;
        let linear: Vec<f64> = (0..256)
            .map(|v| f64::from(srgb_to_linear(v as f32 / 255.)))
            .collect();
        let (mut mean, mut light, mut saturation) = ([0.; 3], [0.; 3], 0.);
        let mut histogram = [0u32; 1024];
        let mut lightness = Vec::with_capacity(w * h);
        for texel in rgb.as_chunks::<3>().0 {
            let color = texel.map(|v| linear[usize::from(v)]);
            for c in 0..3 {
                mean[c] += f64::from(texel[c]) / count;
                light[c] += color[c] / count;
            }
            let (low, high) = (texel.iter().min().unwrap(), texel.iter().max().unwrap());
            saturation += f64::from(high - low) / f64::from(*high).max(1.) / count;
            let y = 0.2126 * color[0] + 0.7152 * color[1] + 0.0722 * color[2];
            let gray = f64::from(crate::linear_to_srgb(y as f32));
            histogram[(gray * 1023.).round() as usize] += 1;
            lightness.push(lab_lightness(y) as f32);
        }
        let at = |share: f64| {
            let (mut sum, wanted) = (0u32, (share * count) as u32);
            let found = histogram.iter().position(|n| {
                sum += n;
                sum > wanted
            });
            found.unwrap_or(1023) as f64 / 1023. * 255.
        };
        let rows = rows.min(h).max(1);
        let mut last = Grid {
            size: [w, h],
            values: lightness,
        };
        let spread: Vec<f64> = ROWS
            .iter()
            .map(|n| {
                last = last.reduce((*n).min(rows));
                last.variance()
            })
            .collect();
        let contrast = [spread[0] - spread[1], spread[1] - spread[2], spread[2]];
        let mut contrast = contrast.map(|v| v.max(0.).sqrt());
        if rows <= ROWS[1] {
            // Too few rows to tell fine from middle.
            contrast[0] = f64::NAN;
        }
        Self {
            mean,
            grays: [at(0.01), at(0.5), at(0.99)],
            saturation,
            contrast,
            lab: lab(light),
        }
    }

    /// What differs most from `other`, in words, the largest first. Empty when nothing
    /// would be seen.
    pub fn differences(&self, other: &Self) -> Vec<String> {
        let mut found: Vec<(f64, String)> = vec![];
        let [light, red, yellow] = [0, 1, 2].map(|i| self.lab[i] - other.lab[i]);
        let mut shift = |by: f64, unit: f64, [less, more]: [&str; 2]| {
            let word = if by < 0. { less } else { more };
            found.push((by.abs() / unit, format!("{word} by {:.0}", by.abs())));
        };
        shift(light, 4., ["darker", "lighter"]);
        shift(red, 3., ["greener", "redder"]);
        shift(yellow, 3., ["bluer", "yellower"]);
        for (i, name) in ["fine", "middle", "coarse"].iter().enumerate() {
            // Below 0.5 a spread is not seen, so that little of it counts as none.
            let ratio = (self.contrast[i] + 0.5) / (other.contrast[i] + 0.5);
            let (a, b) = (self.contrast[i], other.contrast[i]);
            if ratio.is_nan() {
                continue;
            }
            let word = if ratio < 1. { "less" } else { "more" };
            found.push((
                ratio.m_ln().abs() / 0.22,
                format!("{word} {name} contrast, {a:.1} against {b:.1}"),
            ));
        }
        found.retain(|(weight, _)| *weight >= 1.);
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        found.into_iter().map(|(_, text)| text).collect()
    }
}

impl fmt::Display for Measure {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [r, g, b] = self.mean;
        let [low, middle, high] = self.grays;
        let [fine, mid, coarse] = self.contrast;
        let fine = match fine.is_nan() {
            true => "unknown (too few rows)".to_owned(),
            false => format!("{fine:.1}"),
        };
        write!(
            f,
            "mean srgb({r:.0},{g:.0},{b:.0}), grays {low:.0} to {high:.0} around {middle:.0}, saturation {:.2}, contrast fine {fine} middle {mid:.1} coarse {coarse:.1}",
            self.saturation
        )
    }
}

fn lab_curve(t: f64) -> f64 {
    if t > 216. / 24389. {
        t.m_cbrt()
    } else {
        (24389. / 27. * t + 16.) / 116.
    }
}
fn lab_lightness(y: f64) -> f64 {
    116. * lab_curve(y) - 16.
}
fn lab([r, g, b]: [f64; 3]) -> [f64; 3] {
    // Linear sRGB to XYZ, each over the D65 white.
    let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.9505;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.089;
    let [fx, fy, fz] = [x, y, z].map(lab_curve);
    [116. * fy - 16., 500. * (fx - fy), 200. * (fy - fz)]
}

struct Grid {
    size: [usize; 2],
    values: Vec<f32>,
}
impl Grid {
    /// Average into `rows` rows and as many columns as keep the proportions.
    fn reduce(&self, rows: usize) -> Self {
        let [w, h] = self.size;
        let rows = rows.min(h);
        let columns = ((w * rows) as f64 / h as f64).round().clamp(1., w as f64) as usize;
        let start = |i: usize, from: usize, to: usize| i * from / to;
        let mut values = Vec::with_capacity(columns * rows);
        for y in 0..rows {
            let lines = start(y, h, rows)..start(y + 1, h, rows);
            for x in 0..columns {
                let across = start(x, w, columns)..start(x + 1, w, columns);
                let count = (lines.len() * across.len()) as f32;
                let line = |y: usize| self.values[y * w..][across.clone()].iter().sum::<f32>();
                values.push(lines.clone().map(line).sum::<f32>() / count);
            }
        }
        Self {
            size: [columns, rows],
            values,
        }
    }
    fn variance(&self) -> f64 {
        let count = self.values.len() as f64;
        let mean = self.values.iter().map(|v| f64::from(*v)).sum::<f64>() / count;
        let square = |v: &f32| (f64::from(*v) - mean).m_powi(2);
        self.values.iter().map(square).sum::<f64>() / count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(value: impl Fn(usize, usize) -> [u8; 3]) -> Measure {
        let rgb: Vec<u8> = (0..512 * 512)
            .flat_map(|i| value(i % 512, i / 512))
            .collect();
        Measure::new([512, 512], &rgb, 512)
    }
    #[test]
    fn contrast_is_told_by_its_size() {
        let board = |cell: usize| {
            picture(|x, y| {
                [if (x / cell + y / cell).is_multiple_of(2) {
                    90
                } else {
                    140
                }; 3]
            })
            .contrast
        };
        let [fine, middle, coarse] = board(1);
        assert!(fine > 8. && middle < 0.1 && coarse < 0.1);
        let [fine, middle, coarse] = board(8);
        assert!(fine < 0.1 && middle > 8. && coarse < 0.1);
        let [fine, middle, coarse] = board(128);
        assert!(fine < 0.1 && middle < 0.1 && coarse > 8.);
    }
    #[test]
    fn broad_shapes_count_as_repetition() {
        let tile = |waves: f64| {
            let rgb: Vec<u8> = (0..256 * 128)
                .flat_map(|i| {
                    let x = (i % 256) as f64 / 256.;
                    [(120. + 40. * (x * waves * std::f64::consts::TAU).m_sin()) as u8; 3]
                })
                .collect();
            Repetition::new([256, 128], &rgb)
        };
        // The same contrast shows in one wave and hides in eight.
        assert!(tile(1.).broad > 8. && tile(3.).broad > 8.);
        assert!(tile(8.).broad < 0.3);
        assert!(((tile(1.).at[0] - 0.25).abs()).min((tile(1.).at[0] - 0.75).abs()) < 0.03);
        assert!(Repetition::new([1, 1], &[9; 3]).broad == 0.);
    }
    #[test]
    fn color_and_differences_are_named() {
        let (a, b) = (picture(|_, _| [150, 100, 60]), picture(|_, _| [100; 3]));
        assert_eq!(a.mean.map(f64::round), [150., 100., 60.]);
        assert!((a.saturation - 0.6).abs() < 1e-6 && b.saturation == 0.);
        assert!((b.grays[1] - 100.).abs() < 0.3);
        assert!(a.differences(&b)[0].starts_with("yellower"));
        assert!(a.differences(&a).is_empty());
    }
}
