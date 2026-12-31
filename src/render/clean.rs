//! Takes the noise that is left out of a picture. Every pixel becomes a mean of those around
//! it whose neighborhoods look alike, measured against the noise itself: where the light has
//! settled nothing is alike enough to blur, and nothing changes.
//!
//! Non-local means with the noise known, after F. Rousselle, C. Knaus and M. Zwicker,
//! Adaptive Rendering with Non-Local Means Filtering, 2012. Two halves of the samples each
//! choose the weights of the other, so that a spark does not vouch for itself.
use super::film::Film;
use crate::{Error, model::vector::V, parallel};

/// Pixels to each side that are looked at, and of the patches that are compared.
const REACH: usize = 7;
const PATCH: usize = 2;
const TILE: usize = 48;

/// The picture in light, row by row.
pub(super) fn clean(film: &Film) -> Result<Vec<V>, Error> {
    let [w, h] = film.size;
    let tiles = [w.div_ceil(TILE), h.div_ceil(TILE)];
    let mut done: Vec<Vec<V>> = vec![vec![]; tiles[0] * tiles[1]];
    parallel::rows(&mut done, 1, 1, |first, band| {
        for (i, out) in band.iter_mut().enumerate() {
            let at = first + i;
            *out = tile(film, [at % tiles[0] * TILE, at / tiles[0] * TILE]);
        }
        Ok(())
    })?;
    let mut out = vec![[0.; 3]; w * h];
    for (i, tile) in done.iter().enumerate() {
        let [x0, y0] = [i % tiles[0] * TILE, i / tiles[0] * TILE];
        let wide = TILE.min(w - x0);
        for (y, row) in tile.chunks_exact(wide).enumerate() {
            out[(y0 + y) * w + x0..][..wide].copy_from_slice(row);
        }
    }
    Ok(out)
}

/// What is known around one tile.
struct Window {
    size: [usize; 2],
    /// Both halves without the color of the surface, and how far they are from settled.
    half: [Vec<V>; 2],
    noise: Vec<V>,
    guide: Vec<[f32; 7]>,
}

fn tile(film: &Film, [x0, y0]: [usize; 2]) -> Vec<V> {
    const EDGE: usize = REACH + PATCH + 1;
    let [w, h] = film.size;
    let (wide, high) = (TILE.min(w - x0), TILE.min(h - y0));
    let size = [wide + 2 * EDGE, high + 2 * EDGE];
    let count = size[0] * size[1];
    // Beyond the picture its border goes on.
    let from = |i: usize| {
        let x = (x0 + i % size[0]).saturating_sub(EDGE).min(w - 1);
        let y = (y0 + i / size[0]).saturating_sub(EDGE).min(h - 1);
        y * w + x
    };
    let mut window = Window {
        size,
        half: [Vec::with_capacity(count), Vec::with_capacity(count)],
        noise: Vec::with_capacity(count),
        guide: Vec::with_capacity(count),
    };
    let mut raw = Vec::with_capacity(count);
    for i in 0..count {
        let texel = &film.texels[from(i)];
        let color = texel.color(film.samples);
        let pair = texel.halves(film.samples);
        let pair = pair.map(|half| -> V { std::array::from_fn(|c| half[c] / color[c]) });
        window.half[0].push(pair[0]);
        window.half[1].push(pair[1]);
        raw.push(std::array::from_fn(|c| {
            let gap = pair[0][c] - pair[1][c];
            0.5 * gap * gap
        }));
        window.guide.push(texel.guide(film.samples));
    }
    // One pair of numbers says little about the noise, the pixels around it say more.
    let calm = |i: usize| -> V {
        let (x, y) = (i % size[0], i / size[0]);
        let mut sum = [0.; 3];
        let mut n = 0.;
        for y in y.saturating_sub(2)..(y + 3).min(size[1]) {
            for x in x.saturating_sub(2)..(x + 3).min(size[0]) {
                let v: V = raw[y * size[0] + x];
                sum = std::array::from_fn(|c| sum[c] + v[c]);
                n += 1.;
            }
        }
        sum.map(|s| s / n)
    };
    window.noise = (0..count).map(calm).collect();
    let halves = [0, 1].map(|k| window.filter(k, [wide, high], EDGE));
    (0..wide * high)
        .map(|i| {
            let at = (i / wide + EDGE) * size[0] + i % wide + EDGE;
            let color = film.texels[from(at)].color(film.samples);
            std::array::from_fn(|c| 0.5 * (halves[0][i][c] + halves[1][i][c]) * color[c])
        })
        .collect()
}

impl Window {
    /// One half of the picture, with weights from the other.
    fn filter(&self, half: usize, [wide, high]: [usize; 2], edge: usize) -> Vec<V> {
        let [w, _] = self.size;
        let (mine, other) = (&self.half[half], &self.half[1 - half]);
        let mut sum = vec![[0.; 4]; wide * high];
        // Patches reach over the tile, and so do the differences.
        let (pw, ph) = (wide + 2 * PATCH, high + 2 * PATCH);
        let mut gaps = vec![0.; pw * ph];
        let mut lines = vec![0.; pw * ph];
        const SIDE: isize = REACH as isize;
        for dy in -SIDE..=SIDE {
            for dx in -SIDE..=SIDE {
                let shift = dy * w as isize + dx;
                for (i, gap) in gaps.iter_mut().enumerate() {
                    let p = (i / pw + edge - PATCH) * w + i % pw + edge - PATCH;
                    let q = (p as isize + shift) as usize;
                    let mut all = 0.;
                    for c in 0..3 {
                        let (a, b) = (self.noise[p][c], self.noise[q][c]);
                        let d = other[p][c] - other[q][c];
                        // What noise alone would give counts for nothing.
                        all += (d * d - (a + a.min(b))) / (1e-5 + 0.3 * (a + b));
                    }
                    *gap = all / 3.;
                }
                // The mean over each patch, first along rows, then down.
                for (row, line) in gaps.chunks_exact(pw).zip(lines.chunks_exact_mut(pw)) {
                    for x in PATCH..pw - PATCH {
                        line[x] = row[x - PATCH..=x + PATCH].iter().sum();
                    }
                }
                for y in 0..high {
                    for x in 0..wide {
                        let i = y * wide + x;
                        let at = y * pw + x + PATCH;
                        let patch: f32 = (0..=2 * PATCH).map(|k| lines[at + k * pw]).sum();
                        const TEXELS: f32 = ((2 * PATCH + 1) * (2 * PATCH + 1)) as f32;
                        let gap = (patch / TEXELS).max(0.);
                        if gap > 6. {
                            continue;
                        }
                        let p = (y + edge) * w + x + edge;
                        let q = (p as isize + shift) as usize;
                        let apart = gap + unlike(&self.guide[p], &self.guide[q]);
                        if apart > 6. {
                            continue;
                        }
                        // Falls like a bell, without calling for one.
                        let weight = (1. - apart / 6.) * (1. - apart / 6.);
                        let weight = weight * weight;
                        let v = mine[q];
                        for c in 0..3 {
                            sum[i][c] += weight * v[c];
                        }
                        sum[i][3] += weight;
                    }
                }
            }
        }
        // A pixel is always like itself.
        sum.iter()
            .map(|[r, g, b, n]| [r / n, g / n, b / n])
            .collect()
    }
}
/// How different two surfaces are: normal, color, distance.
fn unlike(a: &[f32; 7], b: &[f32; 7]) -> f32 {
    let far = |range: std::ops::Range<usize>, scale: f32| {
        let sum: f32 = range.map(|i| (a[i] - b[i]) * (a[i] - b[i])).sum();
        sum * scale
    };
    let depth = (a[6] - b[6]) / a[6].min(b[6]).max(1e-6);
    far(0..3, 60.) + far(3..6, 2000.) + 400. * depth * depth
}
