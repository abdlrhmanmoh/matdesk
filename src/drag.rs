//! Pictures pulled along a line: `extend` and the directional blur beyond its plain form.
use crate::{Error, Extend, Falloff, Field, Node, RgbField, Run, Smear, parallel, pbr::Value};

const GRAIN: usize = 16 * 1024;

/// Sine and cosine, exact for quarter turns.
fn heading(degrees: f32) -> [f64; 2] {
    let (sin, cos) = crate::scatter::turn(f64::from(degrees));
    [cos, sin]
}

/// Channels per texel, `N` of them.
type Plane<const N: usize> = Vec<[f32; N]>;

pub(crate) fn evaluate(node: &Node, run: &Run) -> Result<Value, Error> {
    let gray = |key: &String| run.get(key).unwrap();
    match node {
        Node::Extend {
            input,
            map,
            mask,
            plan,
        } => {
            let (map, mask) = (map.as_ref().map(gray), mask.as_ref().map(gray));
            if let Some(field) = run.get(input) {
                let dims = field.dimensions();
                let source = field.pixels().iter().map(|&x| [x]).collect();
                extend(dims, source, |[x]| x, map, mask, plan)
            } else {
                let picture = run.color(input).unwrap();
                let source = picture.pixels().iter().copied().collect();
                let bright = |[r, g, b]: [f32; 3]| r.max(g).max(b);
                extend(picture.dimensions(), source, bright, map, mask, plan)
            }
        }
        Node::Smear {
            input, map, plan, ..
        } => {
            let map = map.as_ref().map(gray);
            let filter = node.filter();
            if let Some(field) = run.get(input) {
                let read = |u, v| Ok([field.sample_with(u, v, filter)?]);
                value(
                    field.dimensions(),
                    smear(field.dimensions(), read, map, plan)?,
                )
            } else {
                let picture = run.color(input).unwrap();
                let read = |u, v| picture.sample_with(u, v, filter);
                value(
                    picture.dimensions(),
                    smear(picture.dimensions(), read, map, plan)?,
                )
            }
        }
        _ => unreachable!("not a drag operation"),
    }
}

/// A gray or color value from one or three channels.
fn value<const N: usize>([w, h]: [u32; 2], out: Plane<N>) -> Result<Value, Error> {
    Ok(if N == 1 {
        Value::Gray(Field::new(w, h, out.into_iter().map(|x| x[0]).collect())?)
    } else {
        Value::Color(RgbField::generate(w, h, |i| {
            std::array::from_fn(|c| out[i][c])
        })?)
    })
}

/// Mean of evenly spaced taps to both sides, or of those behind each texel alone, which
/// moves everything ahead.
pub(crate) fn smear<const N: usize>(
    [w, h]: [u32; 2],
    read: impl Fn(f64, f64) -> Result<[f32; N], Error> + Sync,
    map: Option<&Field>,
    plan: &Smear,
) -> Result<Plane<N>, Error> {
    let [dx, dy] = heading(plan.degrees);
    let n = f64::from(plan.samples);
    let step = f64::from(plan.radius) * f64::from(w.min(h)) / n;
    let map = map.map(Field::pixels);
    let mut out = vec![[0.; N]; w as usize * h as usize];
    parallel::rows(&mut out, w as usize, GRAIN, |first, band| {
        for (k, out) in band.iter_mut().enumerate() {
            let i = first * w as usize + k;
            let x = (i % w as usize) as f64 + 0.5;
            let y = (i / w as usize) as f64 + 0.5;
            let step = step * map.map_or(1., |m| f64::from(m[i].clamp(0., 1.)));
            let tap = |t: f64| {
                let [u, v] = [(x - t * dx) / f64::from(w), (y - t * dy) / f64::from(h)];
                read(u, v).map(|c| c.map(f64::from))
            };
            let mut sum = tap(0.)?;
            let mut add = |t: f64| -> Result<(), Error> {
                let more = tap(t)?;
                sum = std::array::from_fn(|c| sum[c] + more[c]);
                Ok(())
            };
            for j in 1..=plan.samples {
                add(f64::from(j) * step)?;
                if !plan.one_way {
                    add(-f64::from(j) * step)?;
                }
            }
            let taps = if plan.one_way { n + 1. } else { 2. * n + 1. };
            *out = sum.map(|x| (x / taps) as f32);
        }
        Ok(())
    })?;
    Ok(out)
}

impl Falloff {
    /// Strength left at a share of the way.
    fn at(self, share: f64) -> f64 {
        let left = (1. - share).clamp(0., 1.);
        match self {
            Self::None => 1.,
            Self::Linear => left,
            Self::Smooth => left * left * (3. - 2. * left),
        }
    }
}

/// The largest weight near each block, so that empty stretches cost one look.
struct Bounds {
    dims: [usize; 2],
    counts: [usize; 2],
    max: Vec<f32>,
}

/// Taps judged at once. They stay within half a block of the one in their middle.
const STRETCH: usize = Bounds::SIDE - 2;

impl Bounds {
    const SIDE: usize = 16;

    fn new([w, h]: [usize; 2], weight: &[f32]) -> Self {
        let counts = [w, h].map(|n| (n / Self::SIDE).max(1));
        let [cols, rows] = counts;
        let mut own = vec![0_f32; cols * rows];
        for (y, row) in weight.chunks_exact(w).enumerate() {
            let line = y * rows / h * cols;
            for (x, &value) in row.iter().enumerate() {
                let block = &mut own[line + x * cols / w];
                *block = block.max(value);
            }
        }
        let max = (0..own.len())
            .map(|i| {
                let near = |i: usize, n: usize| [(i + n - 1) % n, i, (i + 1) % n];
                near(i / cols, rows)
                    .into_iter()
                    .flat_map(|y| near(i % cols, cols).map(|x| own[y * cols + x]))
                    .fold(0., f32::max)
            })
            .collect();
        Self {
            dims: [w, h],
            counts,
            max,
        }
    }
    fn near(&self, [x, y]: [usize; 2]) -> f64 {
        let ([w, h], [cols, rows]) = (self.dims, self.counts);
        f64::from(self.max[y * rows / h * cols + x * cols / w])
    }
}

/// Every texel shows the strongest one behind it that reaches so far. The line is walked in
/// whole steps of its longer axis, so each tap mixes two texels and not four, and a last tap
/// at the exact length gives the front the edge that the shape has.
fn extend<const N: usize>(
    dims: [u32; 2],
    mut source: Plane<N>,
    bright: fn([f32; N]) -> f32,
    map: Option<&Field>,
    mask: Option<&Field>,
    plan: &Extend,
) -> Result<Value, Error> {
    let [w, h] = dims.map(|n| n as usize);
    let weight: Vec<f32> = match mask {
        Some(mask) => {
            let mask = mask.pixels();
            for (i, texel) in source.iter_mut().enumerate() {
                *texel = texel.map(|x| x * mask[i].clamp(0., 1.));
            }
            mask.iter().map(|m| m.clamp(0., 1.)).collect()
        }
        None => source.iter().map(|&texel| bright(texel).max(0.)).collect(),
    };
    let reach = f64::from(plan.length) * w.min(h) as f64;
    let bounds = Bounds::new([w, h], &weight);
    let map = map.map(Field::pixels);
    let [dx, dy] = heading(plan.degrees);
    // Texels back along each axis per tap, and the length of a tap.
    let across = dx.abs() >= dy.abs();
    let pace = 1. / if across { dx.abs() } else { dy.abs() };
    let back = [-dx * pace, -dy * pace];
    let last = if map.is_some() { reach + 0.5 } else { reach };
    let count = if reach > 0. {
        (last / pace).ceil() as usize
    } else {
        1
    };
    let ring = |x: i64, n: usize| crate::wrap(x, n as i64) as usize;

    let steps: Vec<_> = (0..count)
        .map(|k| {
            let at = back.map(|b| k as f64 * b);
            let (long, side) = if across {
                (at[0], at[1])
            } else {
                (at[1], at[0])
            };
            let (long, low) = (long.round() as i64, side.floor());
            let apart = |n: i64| if across { [long, n] } else { [n, long] };
            Step {
                texels: [0, 1].map(|n| {
                    let [x, y] = apart(low as i64 + n);
                    [ring(x, w), ring(y, h)]
                }),
                part: side - low,
            }
        })
        .collect();

    // What the texels of a tap at some distance give, if it beats the best so far.
    let offer = |t: f64, taps: &[(usize, f64)], best: &mut Best<N>| {
        let mix = |of: &dyn Fn(usize) -> f32| -> f64 {
            taps.iter().map(|&(i, k)| k * f64::from(of(i))).sum()
        };
        let strength = mix(&|i| weight[i]);
        if strength <= best.strength {
            return;
        }
        let (own, cover) = match map {
            Some(m) => {
                let own = reach * mix(&|i| m[i].clamp(0., 1.));
                (own, (own - t + 0.5).clamp(0., 1.))
            }
            None => (reach, 1.),
        };
        let share = (t / own.max(1e-9)).min(1.);
        let fade = plan.falloff.at(share) * cover;
        if strength * fade > best.strength {
            *best = Best {
                strength: strength * fade,
                share,
                color: std::array::from_fn(|c| fade * mix(&|i| source[i][c])),
            };
        }
    };
    let mut out = vec![([0_f32; N], 0_f32); w * h];
    parallel::rows(&mut out, w, GRAIN, |first, band| {
        for (k, out) in band.iter_mut().enumerate() {
            let i = first * w + k;
            let (x, y) = ((i % w) as i64, (i / w) as i64);
            let strength = f64::from(weight[i]);
            let mut best = Best {
                strength,
                share: if strength > 0. { 0. } else { 1. },
                color: source[i].map(f64::from),
            };
            let mut from = 1;
            while from < count {
                let to = (from + STRETCH).min(count);
                // No later tap can be stronger than the strongest nearby, faded this far.
                let middle = (from + to) as f64 / 2.;
                let near = bounds.near([
                    ring(x + (middle * back[0]).round() as i64, w),
                    ring(y + (middle * back[1]).round() as i64, h),
                ]);
                let fade = plan.falloff.at((from as f64 * pace / last).min(1.));
                if near * fade > best.strength {
                    for (step, k) in steps[from..to].iter().zip(from..) {
                        let taps = step.texels([x as usize, y as usize], [w, h]);
                        let [(a, far), (b, close)] = taps;
                        let strength = f64::from(weight[a]) * far + f64::from(weight[b]) * close;
                        if strength > best.strength {
                            offer(k as f64 * pace, &taps, &mut best);
                        }
                    }
                }
                from = to;
            }
            if reach > 0. && map.is_none() {
                let at = [x as f64 - reach * dx, y as f64 - reach * dy];
                let [lx, ly] = at.map(f64::floor);
                let [fx, fy] = [at[0] - lx, at[1] - ly];
                let tap = |a: f64, b: f64, k: f64| {
                    (ring((ly + b) as i64, h) * w + ring((lx + a) as i64, w), k)
                };
                let taps = [
                    tap(0., 0., (1. - fx) * (1. - fy)),
                    tap(1., 0., fx * (1. - fy)),
                    tap(0., 1., (1. - fx) * fy),
                    tap(1., 1., fx * fy),
                ];
                offer(reach, &taps, &mut best);
            }
            *out = (best.color.map(|x| x as f32), best.share as f32);
        }
        Ok(())
    })?;
    if plan.distance {
        let shares = out.into_iter().map(|(_, share)| share).collect();
        return Ok(Value::Gray(Field::new(dims[0], dims[1], shares)?));
    }
    value(dims, out.into_iter().map(|(color, _)| color).collect())
}

/// The two texels of a tap, as offsets of less than a tile, and the share of the second.
struct Step {
    texels: [[usize; 2]; 2],
    part: f64,
}

impl Step {
    #[inline]
    fn texels(&self, [x, y]: [usize; 2], [w, h]: [usize; 2]) -> [(usize, f64); 2] {
        let at = |[dx, dy]: [usize; 2]| {
            let (x, y) = (x + dx, y + dy);
            let x = if x < w { x } else { x - w };
            (if y < h { y } else { y - h }) * w + x
        };
        let [a, b] = self.texels;
        [(at(a), 1. - self.part), (at(b), self.part)]
    }
}

/// The strongest texel found so far, how far along its run it was found, and its color.
struct Best<const N: usize> {
    strength: f64,
    share: f64,
    color: [f64; N],
}
