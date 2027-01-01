//! Where each region lies as a whole, and operations that go by it. A piece that others
//! hide in part, or that crosses the edge of the tile, is one piece here.
use super::{RegionColors, RegionFit, RegionLay, RegionNumber, RegionSteer, Regions};
use crate::mathlib::Math as _;
use crate::{
    Error, Field, StampFilter,
    field::random,
    minify::{Patch, Source},
    parallel,
    stone::neighbors,
};

/// Spawning workers costs more than painting below this size.
const GRAIN: usize = 64 * 1024;

/// One region: its box in texels, counted along itself, so that an edge of the tile does
/// not cut it. An axis that the region circles has no ends; the tile stands in for it.
#[derive(Debug, Clone, Copy)]
struct Piece {
    low: [i64; 2],
    size: [i64; 2],
    /// Mean position of its texels, as a share of the tile.
    middle: [f64; 2],
}

pub(crate) struct Places {
    /// Position of every texel, in the frame of its region.
    at: Vec<[i32; 2]>,
    pieces: Vec<Piece>,
}

/// A connected part, before the parts of one region are brought together.
struct Part {
    label: u32,
    texels: std::ops::Range<usize>,
    low: [i64; 2],
    high: [i64; 2],
    sum: [i64; 2],
    winds: [bool; 2],
}

impl Regions {
    /// Neighbors in one region, with the step that leads to each.
    fn around(&self, i: usize) -> impl Iterator<Item = (usize, [i32; 2])> {
        const STEPS: [[i32; 2]; 4] = [[-1, 0], [1, 0], [0, -1], [0, 1]];
        const CORNERS: [[i32; 2]; 4] = [[-1, -1], [1, -1], [-1, 1], [1, 1]];
        let (w, n) = (self.dims[0] as usize, self.labels.len());
        let near = neighbors(i, w, n);
        let sides = |j| neighbors(j, w, n);
        let corners = [
            sides(near[2])[0],
            sides(near[2])[1],
            sides(near[3])[0],
            sides(near[3])[1],
        ];
        let count = if self.diagonal { 8 } else { 4 };
        let all = near.into_iter().zip(STEPS);
        all.chain(corners.into_iter().zip(CORNERS)).take(count)
    }

    pub(crate) fn places(&self) -> Places {
        let dims = self.dims.map(i64::from);
        let w = dims[0] as usize;
        let mut at = vec![[i32::MIN; 2]; self.labels.len()];
        let mut order: Vec<u32> = Vec::new();
        let mut parts = Vec::new();
        for (start, &label) in self.labels.iter().enumerate() {
            if label == 0 || at[start][0] != i32::MIN {
                continue;
            }
            let from = order.len();
            at[start] = [(start % w) as i32, (start / w) as i32];
            order.push(start as u32);
            let (mut low, mut high) = (at[start], at[start]);
            let (mut sum, mut winds, mut head) = ([0; 2], [false; 2], from);
            while head < order.len() {
                let i = order[head] as usize;
                head += 1;
                let here = at[i];
                for a in 0..2 {
                    low[a] = low[a].min(here[a]);
                    high[a] = high[a].max(here[a]);
                    sum[a] += i64::from(here[a]);
                }
                for (j, step) in self.around(i) {
                    if self.labels[j] != label {
                        continue;
                    }
                    let next = [here[0] + step[0], here[1] + step[1]];
                    if at[j][0] == i32::MIN {
                        at[j] = next;
                        order.push(j as u32);
                    } else {
                        for a in 0..2 {
                            winds[a] |= at[j][a] != next[a];
                        }
                    }
                }
            }
            parts.push(Part {
                label,
                texels: from..order.len(),
                low: low.map(i64::from),
                high: high.map(i64::from),
                sum,
                winds,
            });
        }
        // The largest part of each region stays; the others join it by the shortest way.
        let mut main: Vec<Option<usize>> = vec![None; self.count()];
        for (k, part) in parts.iter().enumerate() {
            let best = &mut main[part.label as usize - 1];
            if best.is_none_or(|b| parts[b].texels.len() < part.texels.len()) {
                *best = Some(k);
            }
        }
        struct Whole {
            low: [i64; 2],
            high: [i64; 2],
            sum: [i64; 2],
            area: i64,
            winds: [bool; 2],
        }
        let mut wholes: Vec<_> = main
            .iter()
            .map(|_| Whole {
                low: [i64::MAX; 2],
                high: [i64::MIN; 2],
                sum: [0; 2],
                area: 0,
                winds: [false; 2],
            })
            .collect();
        for part in &parts {
            let region = part.label as usize - 1;
            let anchor = &parts[main[region].expect("every label has a part")];
            let area = part.texels.len() as i64;
            let shift: [i64; 2] = std::array::from_fn(|a| {
                let center = |p: &Part| p.sum[a] as f64 / p.texels.len() as f64;
                let tiles = (center(anchor) - center(part)) / dims[a] as f64;
                tiles.round() as i64 * dims[a]
            });
            if shift != [0; 2] {
                for &i in &order[part.texels.clone()] {
                    for a in 0..2 {
                        at[i as usize][a] += shift[a] as i32;
                    }
                }
            }
            let whole = &mut wholes[region];
            whole.area += area;
            for a in 0..2 {
                whole.low[a] = whole.low[a].min(part.low[a] + shift[a]);
                whole.high[a] = whole.high[a].max(part.high[a] + shift[a]);
                whole.sum[a] += part.sum[a] + shift[a] * area;
                whole.winds[a] |= part.winds[a];
            }
        }
        let pieces: Vec<_> = wholes
            .iter()
            .map(|r| {
                let or = |a: usize, own: i64, tile: i64| if r.winds[a] { tile } else { own };
                Piece {
                    low: std::array::from_fn(|a| or(a, r.low[a], 0)),
                    size: std::array::from_fn(|a| or(a, r.high[a] - r.low[a] + 1, dims[a])),
                    middle: std::array::from_fn(|a| {
                        if r.winds[a] {
                            return 0.5;
                        }
                        let mean = r.sum[a] as f64 / r.area as f64 + 0.5;
                        (mean / dims[a] as f64).rem_euclid(1.)
                    }),
                }
            })
            .collect();
        if wholes.iter().any(|r| r.winds != [false; 2]) {
            for (i, at) in at
                .iter_mut()
                .enumerate()
                .filter(|(i, _)| self.labels[*i] != 0)
            {
                let winds = wholes[self.labels[i] as usize - 1].winds;
                for (a, tile) in [i % w, i / w].into_iter().enumerate() {
                    if winds[a] {
                        at[a] = tile as i32;
                    }
                }
            }
        }
        Places { at, pieces }
    }

    /// Mean of a gray map over each region, or a value where there is no map.
    fn means(&self, map: Option<&Field>, other: f64) -> Vec<f64> {
        let Some(map) = map else {
            return vec![other; self.count()];
        };
        let pixels = map.pixels();
        let mut sums = vec![(0., 0_u32); self.count()];
        for (i, &label) in self.labels.iter().enumerate().filter(|(_, l)| **l != 0) {
            let (sum, n) = &mut sums[label as usize - 1];
            *sum += f64::from(pixels[i]);
            *n += 1;
        }
        sums.iter().map(|&(sum, n)| sum / f64::from(n)).collect()
    }

    /// Random numbers of each region, independent of its neighbors and of the raster.
    fn draws<const N: usize>(&self, seed: u64) -> Vec<[f64; N]> {
        const LANES: u64 = 0x5265_6769_6f6e;
        let of = |&key: &u64| {
            std::array::from_fn(|lane| {
                let lane = LANES + lane as u64;
                f64::from(random(seed ^ lane.wrapping_mul(0x9e37_79b9_7f4a_7c15), key))
            })
        };
        self.keys.iter().map(of).collect()
    }

    /// Paint every texel of every region from its label index and place, others zero.
    fn draw<const N: usize>(
        &self,
        places: Option<&Places>,
        paint: impl Fn(usize, [i32; 2]) -> Result<[f64; N], Error> + Sync,
    ) -> Result<Vec<[f32; N]>, Error> {
        let mut out = vec![[0.; N]; self.labels.len()];
        let w = self.dims[0] as usize;
        parallel::rows(&mut out, w, GRAIN, |first, band| {
            for (out, i) in band.iter_mut().zip(first * w..) {
                if self.labels[i] != 0 {
                    let at = places.map_or([0; 2], |p| p.at[i]);
                    *out = paint(self.labels[i] as usize - 1, at)?.map(|x| x as f32);
                }
            }
            Ok(())
        })?;
        Ok(out)
    }

    pub(super) fn gray(&self, out: Vec<[f32; 1]>) -> Result<Field, Error> {
        let [w, h] = self.dims;
        Field::new(w, h, out.into_iter().map(|[x]| x).collect())
    }

    /// A ramp across each region, turned and tilted for each one apart.
    pub(crate) fn tilt(
        &self,
        steer: &RegionSteer,
        map: Option<&Field>,
        slope: Option<&Field>,
    ) -> Result<Field, Error> {
        let places = self.places();
        let draws = self.draws::<1>(steer.seed);
        let (maps, slopes) = (self.means(map, 0.), self.means(slope, 1.));
        let short = f64::from(self.dims[0].min(self.dims[1]));
        // Offset and the ramp's growth per texel, for each region.
        let ramps: Vec<[f64; 3]> = places
            .pieces
            .iter()
            .enumerate()
            .map(|(k, piece)| {
                let angle = f64::from(steer.degrees)
                    + f64::from(steer.random) * (draws[k][0] - 0.5)
                    + f64::from(steer.map_degrees) * maps[k];
                let (dy, dx) = angle.to_radians().m_sin_cos();
                let grow: [f64; 2] = if steer.even {
                    [dx / short, dy / short]
                } else {
                    let span = dx.abs() + dy.abs();
                    [
                        dx / span / piece.size[0] as f64,
                        dy / span / piece.size[1] as f64,
                    ]
                };
                let [gx, gy] = grow.map(|g| g * slopes[k]);
                let center = |a: usize| piece.low[a] as f64 + piece.size[a] as f64 / 2. - 0.5;
                [0.5 - gx * center(0) - gy * center(1), gx, gy]
            })
            .collect();
        let out = self.draw(Some(&places), |k, [x, y]| {
            let [offset, gx, gy] = ramps[k];
            Ok([offset + gx * f64::from(x) + gy * f64::from(y)])
        })?;
        self.gray(out)
    }

    /// The value of a picture at the middle of each region.
    pub(crate) fn middles<const N: usize>(
        &self,
        read: impl Fn(f64, f64) -> Result<[f32; N], Error>,
    ) -> Result<Vec<[f32; N]>, Error> {
        let places = self.places();
        let values: Vec<_> = places
            .pieces
            .iter()
            .map(|p| read(p.middle[0], p.middle[1]))
            .collect::<Result<_, _>>()?;
        self.draw(None, |k, _| Ok(values[k].map(f64::from)))
    }

    /// The mean of a color over each region.
    fn color_means(&self, color: impl Fn(usize) -> [f32; 3]) -> Vec<[f64; 3]> {
        let mut sums = vec![([0.; 3], 0_u32); self.count()];
        for (i, &label) in self.labels.iter().enumerate().filter(|(_, l)| **l != 0) {
            let (sum, n) = &mut sums[label as usize - 1];
            for (sum, x) in sum.iter_mut().zip(color(i)) {
                *sum += f64::from(x);
            }
            *n += 1;
        }
        let mean = |(sum, n): ([f64; 3], u32)| sum.map(|x| x / f64::from(n));
        sums.into_iter().map(mean).collect()
    }

    pub(crate) fn mean_color(
        &self,
        color: impl Fn(usize) -> [f32; 3],
    ) -> Result<Vec<[f32; 3]>, Error> {
        let means = self.color_means(color);
        self.draw(None, |k, _| Ok(means[k]))
    }

    /// Regions in reading order of their middles, which no resolution changes.
    fn ranks(&self) -> Vec<usize> {
        let mut order: Vec<_> = (0..self.count()).collect();
        let cells = 1 << 32;
        order.sort_by_key(|&k| (self.keys[k] % cells, self.keys[k] / cells));
        let mut ranks = vec![0; order.len()];
        for (rank, k) in order.into_iter().enumerate() {
            ranks[k] = rank;
        }
        ranks
    }

    /// Width and height of the box of every region, in shares of the tile.
    pub(crate) fn sizes(&self) -> Vec<[f64; 2]> {
        let places = self.places();
        let share = |p: &Piece| [0, 1].map(|a| p.size[a] as f64 / f64::from(self.dims[a]));
        places.pieces.iter().map(share).collect()
    }
    pub(crate) fn number(&self, what: RegionNumber) -> Result<Field, Error> {
        use RegionNumber::*;
        let values: Vec<f64> = match what {
            Index => self.ranks().iter().map(|&r| r as f64 + 1.).collect(),
            Order => {
                let last = self.count().saturating_sub(1).max(1) as f64;
                self.ranks().iter().map(|&r| r as f64 / last).collect()
            }
            X | Y | Width | Height => {
                let axis = usize::from(matches!(what, Y | Height));
                let side = f64::from(self.dims[axis]);
                let places = self.places();
                let of = |p: &Piece| match what {
                    X | Y => p.middle[axis],
                    _ => p.size[axis] as f64 / side,
                };
                places.pieces.iter().map(of).collect()
            }
        };
        self.gray(self.draw(None, |k, _| Ok([values[k]]))?)
    }

    /// Random colors around that of a picture on each region, in the hue circle of its
    /// sRGB form.
    pub(crate) fn colors(
        &self,
        plan: &RegionColors,
        base: impl Fn(usize) -> [f32; 3],
    ) -> Result<Vec<[f32; 3]>, Error> {
        let draws = self.draws::<3>(plan.seed);
        let means = self.color_means(base);
        let spread = |x: f32, amount: f32, draw: f64| {
            (x * (1. + amount * (2. * draw as f32 - 1.))).clamp(0., 1.)
        };
        let colors: Vec<_> = draws
            .iter()
            .zip(&means)
            .map(|(d, mean)| {
                let [h, s, v] = to_hsv(mean.map(|x| crate::linear_to_srgb(x as f32)));
                let hue = (h + plan.hue * (d[0] as f32 - 0.5)).rem_euclid(1.);
                let color = from_hsv([
                    hue,
                    spread(s, plan.saturation, d[1]),
                    spread(v, plan.brightness, d[2]),
                ]);
                color.map(crate::srgb_to_linear)
            })
            .collect();
        self.draw(None, |k, _| Ok(colors[k].map(f64::from)))
    }

    /// Lay patterns on the regions, each placed for its own region.
    pub(crate) fn fit<T: Copy + Send + Sync, const N: usize>(
        &self,
        plan: &RegionFit,
        maps: [Option<&Field>; 6],
        sources: &[Source<T>],
        read: impl Fn(usize, f64, f64) -> Result<[f32; N], Error> + Sync,
        split: fn(T) -> [f32; N],
    ) -> Result<Vec<[f32; N]>, Error> {
        let places = self.places();
        let draws = self.draws::<8>(plan.seed);
        let [turn, scale, shift_x, shift_y, pick, lift] = maps;
        let turns = self.means(turn, 0.);
        let scales = self.means(scale, 1.);
        let shifts = [self.means(shift_x, 0.), self.means(shift_y, 0.)];
        let picks = pick.map(|p| self.means(Some(p), 0.));
        let lifts = self.means(lift, 0.);
        let dims = self.dims.map(f64::from);
        let short = dims[0].min(dims[1]);

        struct Lay {
            variant: usize,
            /// Pattern UV: `uv + grow * texel`.
            uv: [f64; 2],
            grow: [[f64; 2]; 2],
            dim: f64,
            lift: f64,
            key: [u32; 2],
            taps: Vec<[f64; 2]>,
        }
        let mut patches: Vec<_> = sources
            .iter()
            .map(|&source| Patch::new(self.dims, source, split).repeating())
            .collect();
        let mut lays = Vec::with_capacity(self.count());
        for (k, piece) in places.pieces.iter().enumerate() {
            let d = &draws[k];
            let angle = turns[k] + f64::from(plan.random_turn) * (d[0] - 0.5);
            let (sin, cos) = crate::scatter::turn(angle);
            // Turning the pattern clockwise reads it counterclockwise.
            let spin = |[x, y]: [f64; 2]| [cos * x + sin * y, cos * y - sin * x];
            let size = (scales[k] * (1. - f64::from(plan.random_scale) * d[1])).max(1e-3);
            let across = [
                piece.size[0] as f64 / dims[0],
                piece.size[1] as f64 / dims[1],
            ];
            // Pattern UV that a step of one texel along x or y passes.
            let step = |texel: [f64; 2]| {
                let uv = match plan.fit {
                    // The box becomes the unit square, which then turns.
                    RegionLay::Box => spin([
                        texel[0] / piece.size[0] as f64,
                        texel[1] / piece.size[1] as f64,
                    ]),
                    // Turn in place first, so that nothing is skewed on a wide tile.
                    RegionLay::Cover | RegionLay::Tile => {
                        let side = match plan.fit {
                            RegionLay::Tile => 1.,
                            _ => across[0].max(across[1]),
                        };
                        let [x, y] = spin(texel.map(|t| t / short));
                        [x * short / dims[0] / side, y * short / dims[1] / side]
                    }
                };
                uv.map(|x| x / size)
            };
            let flip: [f64; 2] = std::array::from_fn(|a| {
                if plan.flip[a] && d[6 + a] < 0.5 {
                    -1.
                } else {
                    1.
                }
            });
            let (x, y) = (step([1., 0.]), step([0., 1.]));
            let grow: [[f64; 2]; 2] = std::array::from_fn(|a| [x[a] * flip[a], y[a] * flip[a]]);
            let center = |a: usize| piece.low[a] as f64 + piece.size[a] as f64 / 2. - 0.5;
            let mut uv: [f64; 2] = std::array::from_fn(|a| {
                let loose = f64::from(plan.random_shift) * (d[2 + a] - 0.5);
                0.5 - shifts[a][k] - loose - grow[a][0] * center(0) - grow[a][1] * center(1)
            });
            if plan.fit == RegionLay::Tile && angle == 0. && size == 1. {
                // Moved by whole texels, the pattern stays as sharp as it is.
                uv = [0, 1].map(|a: usize| ((uv[a] * dims[a]).floor() + 0.5) / dims[a]);
            }
            let count = sources.len();
            let share = picks.as_ref().map_or(d[5], |p| p[k].clamp(0., 1.));
            let variant = ((share * count as f64) as usize).min(count - 1);
            let pace = [0, 1].map(|a: usize| grow[a][0].m_hypot(grow[a][1]));
            let (key, taps) = if plan.filter == StampFilter::Area {
                let spread = std::array::from_fn(|a| pace[a] * dims[a]);
                let (key, rest) = patches[variant].prepare(spread)?;
                (key, crate::minify::taps(rest, pace))
            } else {
                ([0; 2], Vec::new())
            };
            lays.push(Lay {
                variant,
                uv,
                grow,
                dim: 1. - f64::from(plan.vary) * d[4],
                lift: lifts[k],
                key,
                taps,
            });
        }
        let patches = &patches;
        self.draw(Some(&places), |k, at| {
            let lay = &lays[k];
            let at = at.map(f64::from);
            let [u, v] =
                [0, 1].map(|a: usize| lay.uv[a] + lay.grow[a][0] * at[0] + lay.grow[a][1] * at[1]);
            let value = if plan.filter == StampFilter::Area {
                let uv = [u.rem_euclid(1.), v.rem_euclid(1.)];
                patches[lay.variant].sample(lay.key, uv, &lay.taps).0
            } else {
                read(lay.variant, u, v)?.map(f64::from)
            };
            Ok(value.map(|x| x * lay.dim + lay.lift))
        })
    }
}

/// Hue, saturation and value, each 0..=1.
fn to_hsv([r, g, b]: [f32; 3]) -> [f32; 3] {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let range = max - min;
    let hue = if range <= 0. {
        0.
    } else if max == r {
        ((g - b) / range).rem_euclid(6.)
    } else if max == g {
        (b - r) / range + 2.
    } else {
        (r - g) / range + 4.
    };
    [hue / 6., if max > 0. { range / max } else { 0. }, max]
}

fn from_hsv([h, s, v]: [f32; 3]) -> [f32; 3] {
    [5., 3., 1.].map(|n: f32| {
        let k = (n + h * 6.).rem_euclid(6.);
        v - v * s * k.min(4. - k).clamp(0., 1.)
    })
}
