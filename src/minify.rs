//! Box-averaged copies of a finite patch, made at the sizes that stamps need.
use crate::mathlib::Math as _;
use crate::{Error, field::Pixels, parallel};
use std::collections::HashMap;

/// Pattern samples and an optional mask.
pub(crate) type Source<'a, T> = (Pixels<'a, T>, Option<Pixels<'a, f32>>);

/// Interleaved channels: the pattern times its mask, then the mask.
struct Level {
    dims: [u32; 2],
    data: Vec<f32>,
}

/// A source with its smaller copies, keyed by halvings per axis. Averaging the pattern
/// times its mask keeps texels outside the mask from bleeding into its edge.
pub(crate) struct Patch<'a, T, const N: usize> {
    dims: [u32; 2],
    source: Source<'a, T>,
    split: fn(T) -> [f32; N],
    levels: HashMap<[u32; 2], Level>,
    /// Whether the patch goes on with its other edge.
    repeats: bool,
}

/// Offsets of the taps that cover what a prepared copy leaves of a footprint, two a side.
/// `step` is the patch UV per output texel.
pub(crate) fn taps(rest: [f64; 2], step: [f64; 2]) -> Vec<[f64; 2]> {
    if rest == [0.; 2] {
        return vec![[0.; 2]];
    }
    let [u, v] = [0, 1].map(|a: usize| 0.25 * rest[a] * step[a]);
    vec![[-u, -v], [u, -v], [-u, v], [u, v]]
}

/// Bilinear position with clamp-to-edge addressing.
pub(crate) fn axis(uv: f64, n: u32) -> (usize, usize, f64) {
    let p = (uv * n as f64 - 0.5).clamp(0., (n - 1) as f64);
    let a = p as usize;
    (a, (a + 1).min(n as usize - 1), p - a as f64)
}

/// The same with the other edge as the neighbor.
fn ring(uv: f64, n: u32) -> (usize, usize, f64) {
    let p = crate::turn(uv) * f64::from(n) - 0.5;
    let (n, a) = (i64::from(n), p.floor() as i64);
    let wrap = |i: i64| crate::wrap(i, n) as usize;
    (wrap(a), wrap(a + 1), p - p.floor())
}

impl<'a, T: Copy + Sync, const N: usize> Patch<'a, T, N> {
    pub fn new(dims: [u32; 2], source: Source<'a, T>, split: fn(T) -> [f32; N]) -> Self {
        Self {
            dims,
            source,
            split,
            levels: HashMap::new(),
            repeats: false,
        }
    }
    pub fn repeating(self) -> Self {
        Self {
            repeats: true,
            ..self
        }
    }
    fn uniform(&self) -> bool {
        let mask = self.source.1.as_ref();
        self.source.0.uniform().is_some() && mask.is_none_or(|m| m.uniform().is_some())
    }
    /// Choose the copy for a footprint of `spread` source texels per axis. Returns its key
    /// and how much of the footprint is left to cover with several taps.
    pub fn prepare(&mut self, spread: [f64; 2]) -> Result<([u32; 2], [f64; 2]), Error> {
        if self.uniform() {
            return Ok(([0; 2], [0.; 2]));
        }
        let key: [u32; 2] = std::array::from_fn(|a| {
            let limit = self.dims[a].ilog2();
            (spread[a].max(1.).m_log2() as u32).min(limit)
        });
        let dims: [u32; 2] = std::array::from_fn(|a| self.dims[a] >> key[a]);
        if key != [0; 2] && !self.levels.contains_key(&key) {
            self.levels.insert(key, self.reduce(dims)?);
        }
        // Each tap already spans one texel of the copy.
        let rest = std::array::from_fn(|a| {
            let left = spread[a] * f64::from(dims[a]) / f64::from(self.dims[a]);
            if left > 1. {
                (1. - left.m_powi(-2)).sqrt()
            } else {
                0.
            }
        });
        Ok((key, rest))
    }
    fn texel(&self, i: usize) -> ([f32; N], f32) {
        let alpha = self.source.1.map_or(1., |m| m[i].clamp(0., 1.));
        ((self.split)(self.source.0[i]).map(|x| x * alpha), alpha)
    }
    fn reduce(&self, [lw, lh]: [u32; 2]) -> Result<Level, Error> {
        const GRAIN: usize = 1024;
        let [w, h] = self.dims.map(|n| n as usize);
        let c = N + 1;
        let across = spans(w, lw as usize);
        let down = spans(h, lh as usize);
        let stride = lw as usize * c;
        let mut data = vec![0.; lh as usize * stride];
        parallel::rows(&mut data, stride, GRAIN, |first, band| {
            let mut line = vec![0_f64; w * c];
            for (row, spans) in band.chunks_exact_mut(stride).zip(&down[first..]) {
                line.fill(0.);
                for &(y, weight) in spans {
                    for (x, sums) in line.chunks_exact_mut(c).enumerate() {
                        let (color, alpha) = self.texel(y * w + x);
                        for j in 0..N {
                            sums[j] += weight * f64::from(color[j]);
                        }
                        sums[N] += weight * f64::from(alpha);
                    }
                }
                for (out, spans) in row.chunks_exact_mut(c).zip(&across) {
                    for (j, out) in out.iter_mut().enumerate() {
                        let shares = spans.iter().map(|&(x, k)| k * line[x * c + j]);
                        *out = shares.sum::<f64>() as f32;
                    }
                }
            }
            Ok(())
        })?;
        Ok(Level {
            dims: [lw, lh],
            data,
        })
    }
    /// Pattern times mask, and the mask, averaged over bilinear taps of a prepared copy.
    pub fn sample(&self, key: [u32; 2], uv: [f64; 2], taps: &[[f64; 2]]) -> ([f64; N], f64) {
        match self.levels.get(&key) {
            Some(level) => average(level.dims, uv, taps, self.repeats, |i| {
                let texel = &level.data[i * (N + 1)..][..N + 1];
                (std::array::from_fn(|j| texel[j]), texel[N])
            }),
            None => average(self.dims, uv, taps, self.repeats, |i| self.texel(i)),
        }
    }
}

fn average<const N: usize>(
    [w, h]: [u32; 2],
    [u, v]: [f64; 2],
    taps: &[[f64; 2]],
    repeats: bool,
    texel: impl Fn(usize) -> ([f32; N], f32),
) -> ([f64; N], f64) {
    let share = 1. / taps.len() as f64;
    let (mut color, mut alpha) = ([0.; N], 0.);
    let axis = if repeats { ring } else { axis };
    for [du, dv] in taps {
        let (l, r, tx) = axis(u + du, w);
        let (t, b, ty) = axis(v + dv, h);
        let (t, b) = (t * w as usize, b * w as usize);
        for (i, k) in [
            (t + l, (1. - tx) * (1. - ty)),
            (t + r, tx * (1. - ty)),
            (b + l, (1. - tx) * ty),
            (b + r, tx * ty),
        ] {
            let (c, a) = texel(i);
            for j in 0..N {
                color[j] += share * k * f64::from(c[j]);
            }
            alpha += share * k * f64::from(a);
        }
    }
    (color, alpha)
}

/// For each of `m` equal parts of `n` texels, the texels it covers and their shares.
fn spans(n: usize, m: usize) -> Vec<Vec<(usize, f64)>> {
    let step = n as f64 / m as f64;
    (0..m)
        .map(|j| {
            let (from, to) = (j as f64 * step, (j + 1) as f64 * step);
            let last = (to.ceil() as usize).min(n);
            (from as usize..last)
                .map(|i| {
                    let covered = to.min((i + 1) as f64) - from.max(i as f64);
                    (i, covered.max(0.) / step)
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_keep_the_average_at_uneven_sizes() {
        let dims = [23, 17];
        let pixels: Vec<f32> = (0..23 * 17).map(|i| ((i * 37) % 101) as f32).collect();
        let mean = pixels.iter().map(|&x| f64::from(x)).sum::<f64>() / pixels.len() as f64;
        let mut patch = Patch::new(dims, (Pixels::new(&pixels, 23 * 17), None), |x| [x]);
        for (spread, key, size) in [([2.1, 1.], [1, 0], 11 * 17), ([900., 900.], [4, 4], 1)] {
            assert_eq!(patch.prepare(spread).unwrap().0, key);
            let data = &patch.levels[&key].data;
            assert_eq!(data.len(), size * 2);
            let sum: f64 = data
                .as_chunks::<2>()
                .0
                .iter()
                .map(|t| f64::from(t[0]))
                .sum();
            assert!((sum / size as f64 - mean).abs() < 1e-4, "{key:?}");
            assert!(
                data.as_chunks::<2>()
                    .0
                    .iter()
                    .all(|t| (t[1] - 1.).abs() < 1e-6)
            );
        }
    }

    #[test]
    fn texels_outside_the_mask_do_not_bleed() {
        // The pattern is 1 wherever the mask is, and garbage elsewhere.
        let mask: Vec<f32> = (0..64).map(|i| f32::from(i % 3 == 0)).collect();
        let pattern: Vec<f32> = mask
            .iter()
            .map(|&m| if m == 1. { 1. } else { 9. })
            .collect();
        let source = (Pixels::new(&pattern, 64), Some(Pixels::new(&mask, 64)));
        let mut patch = Patch::new([8, 8], source, |x| [x]);
        for spread in [[1., 1.], [2., 2.], [5., 3.]] {
            let (key, _) = patch.prepare(spread).unwrap();
            let ([color], alpha) = patch.sample(key, [0.41, 0.63], &[[0.; 2]]);
            assert!(alpha > 0. && (color / alpha - 1.).abs() < 1e-6);
        }
    }

    #[test]
    fn a_source_drawn_at_its_own_size_is_untouched() {
        let pixels: Vec<f32> = (0..35).map(|i| i as f32).collect();
        let mut patch = Patch::new([7, 5], (Pixels::new(&pixels, 35), None), |x| [x]);
        assert_eq!(patch.prepare([1., 1.]).unwrap(), ([0; 2], [0.; 2]));
        for (i, x) in pixels.iter().enumerate() {
            let at = [((i % 7) as f64 + 0.5) / 7., ((i / 7) as f64 + 0.5) / 5.];
            let ([color], alpha) = patch.sample([0; 2], at, &[[0.; 2]]);
            assert!((color - f64::from(*x)).abs() < 1e-5 && (alpha - 1.).abs() < 1e-9);
        }
    }
}
