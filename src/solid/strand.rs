//! Many thin strands on a ground: hair, wool, straw, grass.
use super::pile::{Onto, Piece, Pile, SIDE};
use crate::mathlib::Math as _;
use crate::{Error, Field, field::random, parallel};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// Points of all strands together.
const MOST: f64 = 12e6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fibers {
    pub count: u32,
    /// Longest strand and its width, in tile widths.
    pub length: f32,
    pub width: f32,
    pub seed: u64,
    /// Height of the ground where its map is 1, in tile widths.
    pub scale: f32,
    pub degrees: f32,
    /// 0 for one direction, 1 for any.
    pub spread: f32,
    /// 0 lies on the ground, 1 stands on it.
    pub stand: f32,
    /// How far a standing strand sinks back towards its tip.
    pub droop: f32,
    pub curl: f32,
    pub kink: f32,
    /// How strongly tips and roots gather around the middle of their clump.
    pub clump: f32,
    pub bundle: f32,
    /// Distance between clumps, in tile widths.
    pub clumps: f32,
    /// 1 sets the clumps on an even grid.
    pub even: f32,
    /// Turns that a strand makes around its clump.
    pub twist: f32,
    pub vary: f32,
    pub taper: f32,
    /// Thickness of the layer that lying strands fill, in tile widths.
    pub depth: f32,
    /// 0 follows the ground, 1 lies straight across its hollows.
    pub stiff: f32,
}
impl Fibers {
    pub(crate) fn numbers(&self) -> Vec<f32> {
        let mut all = vec![
            self.length,
            self.width,
            self.scale,
            self.degrees,
            self.twist,
        ];
        all.extend(self.shares());
        all.extend([self.clumps, self.depth]);
        all
    }
    /// Settings from 0 to 1.
    pub(crate) fn shares(&self) -> [f32; 11] {
        [
            self.spread,
            self.stand,
            self.droop,
            self.curl,
            self.kink,
            self.clump,
            self.bundle,
            self.even,
            self.vary,
            self.taper,
            self.stiff,
        ]
    }
    /// Points along a strand, whatever size is rendered.
    fn points(&self) -> usize {
        let bends =
            1. + 1.5 * f64::from(self.curl.max(self.kink)) + 3. * f64::from(self.twist).abs();
        ((f64::from(self.length) / 0.012 * bends).ceil() as usize).clamp(6, 72)
    }
}

/// Gray maps that steer strands at their roots.
pub(super) struct Maps<'a> {
    pub density: Option<&'a Field>,
    pub flow: Option<&'a Field>,
    pub long: Option<&'a Field>,
}

struct Strand {
    /// x, y and z in tiles, and the radius.
    points: Vec<[f32; 4]>,
    clump: f32,
    rows: [f32; 2],
}

/// Smooth noise along a line, from -1 to 1.
fn sway(seed: u64, at: f64) -> f64 {
    let cell = at.floor();
    let f = at - cell;
    let value = |k: f64| f64::from(random(seed, k as i64 as u64)) * 2. - 1.;
    value(cell) + (value(cell + 1.) - value(cell)) * f * f * (3. - 2. * f)
}

impl Fibers {
    /// The middle of the clump that a root belongs to, near the root, and its number.
    fn center(&self, root: [f64; 2]) -> ([f64; 2], u64) {
        let n = (1. / f64::from(self.clumps)).round().max(1.);
        let loose = 1. - f64::from(self.even);
        let cell = root.map(|c| (c * n).floor());
        let mut best = (f64::INFINITY, root, 0);
        for j in -1..=1 {
            for i in -1..=1 {
                let at = [cell[0] + f64::from(i), cell[1] + f64::from(j)];
                let [x, y] = at.map(|c| c.rem_euclid(n) as u64);
                let id = y << 32 | x;
                let place: [f64; 2] = std::array::from_fn(|c| {
                    let shift = f64::from(random(self.seed ^ 0x636c, id * 4 + c as u64)) - 0.5;
                    (at[c] + 0.5 + shift * loose * 0.95) / n
                });
                let far = (place[0] - root[0]).m_hypot(place[1] - root[1]);
                if far < best.0 {
                    best = (far, place, id);
                }
            }
        }
        (best.1, best.2)
    }

    fn strand(&self, index: u32, maps: &Maps, ground: &[f32]) -> Result<Option<Strand>, Error> {
        let draw = |lane: u64| {
            f64::from(random(
                self.seed ^ 0x6861_6972,
                u64::from(index) * 16 + lane,
            ))
        };
        let either = |lane: u64| draw(lane) * 2. - 1.;
        // An even sequence with some chance, so that no bald spots are left.
        let step = 0.5 / f64::from(self.count).sqrt();
        let i = f64::from(index) + 0.5;
        let root = [0.754_877_666_246_693, 0.569_840_290_998_053]
            .into_iter()
            .enumerate()
            .map(|(c, g)| (i * g + either(c as u64) * step).rem_euclid(1.))
            .collect::<Vec<_>>();
        let root = [root[0], root[1]];
        let read = |map: Option<&Field>, plain: f64| match map {
            Some(map) => map.sample(root[0], root[1]).map(f64::from),
            None => Ok(plain),
        };
        if draw(2) >= read(maps.density, 1.)? {
            return Ok(None);
        }
        let long = read(maps.long, 1.)?.clamp(0., 1.);
        let length = f64::from(self.length) * long * (1. - f64::from(self.vary) * draw(3));
        if length < 1e-5 {
            return Ok(None);
        }
        let [
            spread,
            stand,
            droop,
            curl,
            kink,
            clump,
            bundle,
            _,
            _,
            taper,
            stiff,
        ] = self.shares().map(f64::from);
        let (center, id) = self.center(root);
        let shared = |lane: u64| f64::from(random(self.seed ^ 0x7368, id * 8 + lane)) * 2. - 1.;
        // Strands of a clump go the same way as far as they hold together.
        let own = either(4) * (1. - clump) + shared(0) * clump;
        let start =
            f64::from(self.degrees).to_radians() + read(maps.flow, 0.)? * TAU + own * spread * PI;
        let bow = (either(5) * (1. - clump) + shared(1) * clump) * curl * PI * 1.6;
        let rise = stand * FRAC_PI_2 * (0.8 + 0.2 * draw(6));
        let away = [root[0] - center[0], root[1] - center[1]];
        let lift = f64::from(self.depth) * draw(7);
        let phase = draw(8) * 64.;
        // No two strands are quite as thick.
        let thick = 0.36 + 0.28 * draw(9);
        let lane = self.seed ^ (u64::from(index) << 20) ^ 0x6b69;
        let n = self.points();
        let part = length / n as f64;
        let (mut way, mut up) = ([0.; 2], 0.);
        let mut points: Vec<[f32; 4]> = Vec::with_capacity(n + 1);
        let mut rises = Vec::with_capacity(n + 1);
        let mut rows = [f32::INFINITY, f32::NEG_INFINITY];
        let level = |x: f64, y: f64| {
            let wrap = |v: f64| ((v * SIDE as f64).floor() as i64).rem_euclid(SIDE as i64) as usize;
            f64::from(ground[wrap(y) * SIDE + wrap(x)])
        };
        for k in 0..=n {
            let s = k as f64 / n as f64;
            let hold = (1. - bundle) * (1. - clump * s.m_powf(1.2));
            let (sin, cos) = (f64::from(self.twist) * TAU * s).m_sin_cos();
            let [ax, ay] = away.map(|c| c * hold);
            let x = center[0] + ax * cos - ay * sin + way[0];
            let y = center[1] + ax * sin + ay * cos + way[1];
            let z = level(x, y);
            let radius = f64::from(self.width) * thick * (1. - taper * s * s);
            points.push([x, y, z, radius].map(|v| v as f32));
            rises.push(lift + up);
            rows = [
                rows[0].min((y - radius) as f32),
                rows[1].max((y + radius) as f32),
            ];
            let wiggle = sway(lane, phase + s * 7.) * 1.3 + sway(lane ^ 1, phase + s * 17.) * 0.7;
            let angle = start + bow * s + wiggle * kink;
            let tilt = rise * (1. - droop * 1.6 * s);
            let (sin, cos) = tilt.m_sin_cos();
            way[0] += angle.m_cos() * cos * part;
            way[1] += angle.m_sin() * cos * part;
            up = (up + sin * part).max(0.);
        }
        // A stiff strand lies on a straight line through the ground below it, raised half
        // of the way to where it would only touch.
        let middle = n as f64 / 2.;
        let (mut mean, mut slope, mut spread) = (0., 0., 0.);
        for (k, point) in points.iter().enumerate() {
            let (off, z) = (k as f64 - middle, f64::from(point[2]));
            mean += z / (n + 1) as f64;
            slope += z * off;
            spread += off * off;
        }
        let line = |k: usize| mean + slope / spread * (k as f64 - middle);
        let over = points.iter().enumerate();
        let over = over.fold(0f64, |most, (k, p)| most.max(f64::from(p[2]) - line(k)));
        for (k, (point, rise)) in points.iter_mut().zip(rises).enumerate() {
            let ground = f64::from(point[2]);
            let straight = line(k) + over * 0.5;
            point[2] = (ground + (straight - ground) * stiff + rise) as f32;
        }
        Ok(Some(Strand {
            points,
            clump: (shared(2) * 0.5 + 0.5) as f32,
            rows,
        }))
    }
}

impl Pile {
    pub(super) fn grow(
        dims: [u32; 2],
        onto: Onto,
        plan: &Fibers,
        maps: &Maps,
        samples: u32,
    ) -> Result<Self, Error> {
        if f64::from(plan.count) * plan.points() as f64 > MOST {
            return Err(Error::InvalidParameter(
                "fibers: too many long strands; use fewer or shorter ones",
            ));
        }
        let mut pile = Self::over(dims, onto, plan.scale, samples)?;
        let mut strands: Vec<Option<Strand>> = Vec::new();
        strands
            .try_reserve_exact(plan.count as usize)
            .map_err(|_| Error::InvalidExtent)?;
        strands.resize_with(plan.count as usize, || None);
        let ground = &pile.top;
        parallel::rows(&mut strands, 1, 512, |first, chunk| {
            for (k, out) in chunk.iter_mut().enumerate() {
                *out = plan.strand((first + k) as u32, maps, ground)?;
            }
            Ok(())
        })?;
        let first = pile.pieces.len() as u32 + 1;
        pile.pieces.extend((0..plan.count).map(|id| Piece {
            key: crate::scatter::identity(id) ^ u64::from(pile.layers) << 40,
            variant: 0,
            layer: pile.layers,
        }));
        let wrap = |v: f32| ((v * SIDE as f32).floor() as i64).rem_euclid(SIDE as i64) as usize;
        for [x, y, z, radius] in strands.iter().flatten().flat_map(|s| &s.points) {
            let top = &mut pile.top[wrap(*y) * SIDE + wrap(*x)];
            *top = top.max(z + radius);
        }
        let [w, h] = pile.fine;
        let (wide, tall) = (w as f64, h as f64);
        // Nothing thinner than a sample, or strands would break into dots.
        let least = 0.55 / wide.min(tall);
        pile.paint(|start, band| {
            let rows = start as f64..(start + band.len() / w) as f64;
            for (k, strand) in strands.iter().enumerate() {
                let Some(strand) = strand else { continue };
                let label = first + k as u32;
                let [low, high] = strand.rows.map(f64::from);
                for tile in (low - least).floor() as i64..=(high + least).floor() as i64 {
                    // This copy of the strand reaches in from the tile above or below.
                    let shift = tile as f64;
                    if (high - shift + least) * tall < rows.start
                        || (low - shift - least) * tall > rows.end
                    {
                        continue;
                    }
                    let last = (strand.points.len() - 1) as f64;
                    for (part, pair) in strand.points.windows(2).enumerate() {
                        let [a, b] = [pair[0], pair[1]].map(|p| p.map(f64::from));
                        let (ay, by) = (a[1] - shift, b[1] - shift);
                        let reach = a[3].max(b[3]).max(least);
                        let from =
                            ((ay.min(by) - reach) * tall - 0.5).ceil().max(rows.start) as i64;
                        let to = ((ay.max(by) + reach) * tall - 0.5)
                            .floor()
                            .min(rows.end - 1.) as i64;
                        if from > to {
                            continue;
                        }
                        let (dx, dy) = (b[0] - a[0], by - ay);
                        let square = (dx * dx + dy * dy).max(1e-18);
                        let left = ((a[0].min(b[0]) - reach) * wide - 0.5).ceil() as i64;
                        let right = ((a[0].max(b[0]) + reach) * wide - 0.5).floor() as i64;
                        for y in from..=to {
                            let py = (y as f64 + 0.5) / tall - ay;
                            for x in left..=right {
                                let px = (x as f64 + 0.5) / wide - a[0];
                                let t = ((px * dx + py * dy) / square).clamp(0., 1.);
                                let far = (px - dx * t).m_hypot(py - dy * t);
                                let radius = a[3] + (b[3] - a[3]) * t;
                                let drawn = radius.max(least);
                                if far > drawn {
                                    continue;
                                }
                                let share = far / drawn;
                                let z =
                                    a[2] + (b[2] - a[2]) * t + radius * (1. - share * share).sqrt();
                                let side = if px * dy - py * dx > 0. {
                                    share
                                } else {
                                    -share
                                };
                                let along = (part as f64 + t) / last;
                                let place = [along, 0.5 + 0.5 * side, f64::from(strand.clump)];
                                let row = (y - rows.start as i64) as usize * w;
                                band[row + crate::wrap(x, w as i64) as usize].put(z, label, place);
                            }
                        }
                    }
                }
            }
            Ok(())
        })?;
        Ok(pile)
    }
}
