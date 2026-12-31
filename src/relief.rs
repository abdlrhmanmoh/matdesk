//! Relief measured over a chosen radius, and marks that run one way across the surface.
//! Distances are fractions of the physical tile height, like the `normal` scale.
use crate::mathlib::Math as _;
use crate::{Error, Field, Node, material::pass};
use std::f64::consts::TAU;

impl Node {
    pub(crate) fn relief<'a>(&self, get: impl Fn(&str) -> &'a Field) -> Result<Field, Error> {
        match self {
            Self::Convexity {
                input,
                radius,
                scale,
                aspect,
            } => convexity(get(input), *radius, *scale, *aspect),
            Self::Occlusion {
                input,
                radius,
                scale,
                aspect,
            } => occlusion(get(input), *radius, *scale, *aspect),
            Self::Streak {
                input,
                length,
                degrees,
            } => streak(get(input), *length, *degrees),
            _ => unreachable!("not a relief operation"),
        }
    }
}

/// Gaussian with one physical radius on both axes. Wide tiles need fewer texels per unit.
pub(crate) fn soften(src: &Field, radius: f64, aspect: f32) -> Result<Field, Error> {
    let across = (radius / f64::from(aspect)).min(0.25) as f32;
    pass(&pass(src, across, true)?, radius as f32, false)
}

/// Difference of two blurs at two sizes. The smaller blur drops grain much finer than the
/// radius, so only bends about that wide are left.
fn convexity(src: &Field, radius: f32, scale: f32, aspect: f32) -> Result<Field, Error> {
    let [w, h] = src.dimensions();
    let radius = f64::from(radius);
    let blurs = [1., 0.5, 0.25, 0.125].map(|k| soften(src, radius * k, aspect));
    let [r1, r2, r4, r8] = blurs;
    let (r1, r2, r4, r8) = (r1?, r2?, r4?, r8?);
    // Slope change over the radius; a right-angled ridge gives about .8 per size.
    let gain = f64::from(scale) / radius;
    let inputs = [r1.pixels(), r2.pixels(), r4.pixels(), r8.pixels()];
    Field::pointwise(w, h, inputs, |[a, b, c, d]| {
        let [a, b, c, d] = [a, b, c, d].map(f64::from);
        let bend = gain * ((c - a) + 2. * (d - b));
        (0.5 + 0.5 * bend / (1. + bend * bend).sqrt()) as f32
    })
}

/// A fixed offset in texels, split into whole steps and bilinear weights.
#[derive(Clone, Copy)]
struct Tap {
    x: usize,
    y: i64,
    fx: f32,
    fy: f32,
}

impl Tap {
    fn new(dx: f64, dy: f64, w: u32) -> Self {
        // Exact axis offsets must not pick up a trace of the next texel.
        let snap = |v: f64| {
            if (v - v.round()).abs() < 1e-6 {
                v.round()
            } else {
                v
            }
        };
        let (dx, dy) = (snap(dx), snap(dy));
        Self {
            x: (dx.floor() as i64).rem_euclid(i64::from(w)) as usize,
            y: dy.floor() as i64,
            fx: (dx - dx.floor()) as f32,
            fy: (dy - dy.floor()) as f32,
        }
    }
    /// The whole row `y` of `src` seen through this offset, wrapped. `spare` holds two
    /// shifted source rows, so that the arithmetic runs over plain slices.
    fn row(&self, src: &[f32], w: usize, y: usize, spare: &mut Vec<f32>, out: &mut [f32]) {
        let h = (src.len() / w) as i64;
        spare.clear();
        for row in [y as i64 + self.y, y as i64 + self.y + 1] {
            let line = &src[row.rem_euclid(h) as usize * w..][..w];
            spare.extend_from_slice(&line[self.x..]);
            spare.extend_from_slice(&line[..self.x]);
            spare.push(line[self.x]);
        }
        let (top, bottom) = spare.split_at(w + 1);
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let pairs = top.windows(2).zip(bottom.windows(2));
        for (out, (top, bottom)) in out.iter_mut().zip(pairs) {
            let upper = mix(top[0], top[1], self.fx);
            let lower = mix(bottom[0], bottom[1], self.fx);
            *out = mix(upper, lower, self.fy);
        }
    }
}

/// Fill rows on the workers, then reject values that are not finite.
fn by_rows(w: u32, h: u32, fill: impl Fn(usize, &mut [f32]) + Sync) -> Result<Field, Error> {
    let len = (w as usize)
        .checked_mul(h as usize)
        .ok_or(Error::InvalidExtent)?;
    let mut out = Vec::new();
    out.try_reserve_exact(len)
        .map_err(|_| Error::InvalidExtent)?;
    out.resize(len, 0.);
    crate::parallel::rows(&mut out, w as usize, 16 * 1024, |first, band| {
        for (k, row) in band.chunks_exact_mut(w as usize).enumerate() {
            fill(first + k, row);
        }
        Ok(())
    })?;
    Field::new(w, h, out)
}

/// Open sky above each texel, from the steepest obstacle in sixteen directions.
fn occlusion(src: &Field, radius: f32, scale: f32, aspect: f32) -> Result<Field, Error> {
    const DIRECTIONS: usize = 16;
    const GROWTH: f64 = 1.6;
    let [w, h] = src.dimensions();
    let radius = f64::from(radius);
    // Far taps skip texels, so they read a height averaged over the gap they leave.
    let texel = (1. / f64::from(h)).max(f64::from(aspect) / f64::from(w));
    let mut rings = Vec::new();
    let mut reach = radius;
    while reach > texel && rings.len() < 16 {
        rings.push((reach, soften(src, reach * 0.12, aspect)?));
        reach /= GROWTH;
    }
    rings.push((texel.min(radius), soften(src, 0., aspect)?));
    let center = &src.pixels().to_slice();
    let rings: Vec<_> = rings
        .iter()
        .map(|(reach, blurred)| {
            // Obstacles fade in from the full radius, so the shadow ends softly.
            let near = 1. - (reach / (radius * 1.15)).m_powi(2);
            let gain = (f64::from(scale) * near / reach) as f32;
            let taps: [Tap; DIRECTIONS] = std::array::from_fn(|k| {
                let (s, c) = (TAU * (k as f64 + 0.5) / DIRECTIONS as f64).m_sin_cos();
                let dx = reach * c / f64::from(aspect) * f64::from(w);
                Tap::new(dx, reach * s * f64::from(h), w)
            });
            (blurred.pixels().to_slice(), gain, taps)
        })
        .collect();
    by_rows(w, h, |y, out| {
        let w = w as usize;
        let own = &center[y * w..][..w];
        let (mut line, mut spare) = (vec![0.; w], Vec::new());
        let mut slope = vec![0_f32; w];
        for k in 0..DIRECTIONS {
            slope.fill(0.);
            for (height, gain, taps) in &rings {
                taps[k].row(height, w, y, &mut spare, &mut line);
                for ((slope, z), own) in slope.iter_mut().zip(&line).zip(own) {
                    *slope = slope.max((z - own) * gain);
                }
            }
            // Cosine-weighted share of this slice of sky above the horizon.
            for (out, slope) in out.iter_mut().zip(&slope) {
                *out += 1. / (1. + slope * slope) / DIRECTIONS as f32;
            }
        }
        for out in out {
            *out = out.min(1.);
        }
    })
}

/// Drag bright marks one way, losing 1 of brightness per `length`. The loss is linear, so
/// short steps followed by long ones reach every distance exactly.
fn streak(src: &Field, length: f32, degrees: f32) -> Result<Field, Error> {
    let [w, h] = src.dimensions();
    let reach = f64::from(length) * f64::from(w.min(h));
    let (s, c) = match degrees % 360. {
        0. => (0., 1.),
        90. => (1., 0.),
        180. => (0., -1.),
        270. => (-1., 0.),
        angle => f64::from(angle).to_radians().m_sin_cos(),
    };
    let short = reach.sqrt().ceil().max(1.);
    let long = (reach / short).ceil();
    let drag = |src: &Field, step: f64, count: f64| {
        let pixels = &src.pixels().to_slice();
        let taps: Vec<_> = (1..count as usize)
            .map(|k| k as f64 * step)
            .map(|d| (Tap::new(-d * c, -d * s, w), (d / reach) as f32))
            .collect();
        by_rows(w, h, |y, out| {
            let (mut line, mut spare) = (vec![0.; w as usize], Vec::new());
            out.copy_from_slice(&pixels[y * w as usize..][..w as usize]);
            for (tap, loss) in &taps {
                tap.row(pixels, w as usize, y, &mut spare, &mut line);
                for (out, value) in out.iter_mut().zip(&line) {
                    *out = out.max(value - loss);
                }
            }
        })
    };
    drag(&drag(src, 1., short)?, short, long + 1.)
}
