#[cfg(test)]
mod tests;

use crate::{
    Error, Field, Node, RgbField,
    field::{Filter, random},
    pbr::Value,
};

impl Node {
    pub(crate) fn stone<'a>(
        &self,
        w: u32,
        h: u32,
        get: impl Fn(&str) -> &'a Field,
    ) -> Result<Field, Error> {
        use Node::*;
        match self {
            Cells {
                seed,
                periods,
                jitter,
            } => cells(w, h, *seed, *periods, *jitter),
            Distance { input, cap } => distance(get(input), *cap, false),
            LineDistance { input, cap } => line_distance(get(input), *cap),
            Bevel { input, radius } => distance(get(input), *radius, true),
            AdvancedBevel {
                input,
                radius,
                side,
                profile,
                smoothing,
                width_map,
            } => bevel(
                get(input),
                *radius,
                *side,
                *profile,
                *smoothing,
                width_map.as_deref().map(get),
            ),
            HistogramScan {
                input,
                position,
                width,
            } => {
                let a = get(input).pixels();
                Field::pointwise(w, h, [a], |[a]| {
                    if *width == 0. {
                        f32::from(a > *position)
                    } else {
                        ((a as f64 - *position as f64) / *width as f64 + 0.5).clamp(0., 1.) as f32
                    }
                })
            }
            EdgeDetect { input } => {
                let a = &get(input).pixels().to_slice();
                Field::parallel(w, h, |i| {
                    neighbors(i, w as usize, a.len())
                        .into_iter()
                        .map(|j| (a[i] - a[j]).abs())
                        .fold(0., f32::max)
                })
            }
            AxialEdges {
                input,
                width,
                tolerance,
            } => {
                let a = get(input).pixels().to_slice();
                Field::parallel(w, h, |i| {
                    let mut best = 0_f32;
                    let mut rays = [i; 4];
                    for _ in 0..*width {
                        for (direction, j) in rays.iter_mut().enumerate() {
                            *j = neighbors(*j, w as usize, a.len())[direction];
                            best = best.max((a[i] - a[*j]).abs());
                        }
                    }
                    if best > *tolerance { best } else { 0. }
                })
            }
            SlopeBlur {
                input,
                guide,
                radius,
                samples,
                ..
            } => slope(
                get(input),
                get(guide),
                *radius,
                *samples,
                Reduction::Mean,
                self.filter(),
            ),
            SlopeExtrema {
                input,
                guide,
                radius,
                samples,
                mode,
                ..
            } => slope(
                get(input),
                get(guide),
                *radius,
                *samples,
                match mode {
                    crate::Extremum::Min => Reduction::Min,
                    crate::Extremum::Max => Reduction::Max,
                },
                self.filter(),
            ),
            SlopeWarp {
                input,
                guide,
                amount,
                ..
            } => slope(
                get(input),
                get(guide),
                *amount,
                1,
                Reduction::Warp,
                self.filter(),
            ),
            _ => unreachable!("not a stone operation"),
        }
    }
}

enum Reduction {
    Mean,
    Min,
    Max,
    Warp,
}

fn slope(
    src: &Field,
    guide: &Field,
    amount: f32,
    samples: u8,
    reduction: Reduction,
    filter: Filter,
) -> Result<Field, Error> {
    let [w, h] = src.dimensions();
    let g = guide.pixels();
    let n = samples as usize;
    let radius = amount.abs() as f64 * w.min(h) as f64;
    Field::parallel(w, h, |i| {
        let center = src.pixels()[i];
        let [l, r, t, b] = neighbors(i, w as usize, g.len());
        let dx = (g[r] as f64 - g[l] as f64) * 0.5;
        let dy = (g[b] as f64 - g[t] as f64) * 0.5;
        let len = (dx * dx + dy * dy).sqrt();
        if len == 0. || radius == 0. {
            return center;
        }
        // A unit change across one radius reaches full displacement.
        let step = radius * (len * radius).min(1.) / (len * n as f64);
        let x = (i % w as usize) as f64 + 0.5;
        let y = (i / w as usize) as f64 + 0.5;
        let mut value = center as f64;
        for k in 1..=n {
            let d = (k as f64 * step).copysign(amount as f64);
            let tap = src
                .sample_with((x + d * dx) / w as f64, (y + d * dy) / h as f64, filter)
                .expect("bounded offset") as f64;
            value = match reduction {
                Reduction::Mean => value + tap,
                Reduction::Min => value.min(tap),
                Reduction::Max => value.max(tap),
                Reduction::Warp => tap,
            };
        }
        if matches!(reduction, Reduction::Mean) {
            value /= (n + 1) as f64;
        }
        value as f32
    })
}

/// The field over its slope. Of the steps around a texel the second steepest counts, so that
/// neither the fold at the line itself nor a jump between two pieces misleads it.
fn line_distance(field: &Field, cap: f32) -> Result<Field, Error> {
    let [w, h] = field.dimensions();
    let a = &field.pixels().to_slice();
    let [wide, high] = [w as usize, h as usize];
    let unit = w.min(h) as f32;
    Field::parallel(w, h, |i| {
        let (x, y) = (i % wide, i / wide);
        let slope = |line: [usize; 5]| {
            let mut steps = [0, 1, 2, 3].map(|k| (a[line[k]] - a[line[k + 1]]).abs());
            steps.sort_by(f32::total_cmp);
            steps[2]
        };
        let across = slope(
            [-2, -1, 0, 1, 2].map(|d| y * wide + (x as i64 + d).rem_euclid(wide as i64) as usize),
        );
        let down = slope(
            [-2, -1, 0, 1, 2].map(|d| (y as i64 + d).rem_euclid(high as i64) as usize * wide + x),
        );
        let rise = across.hypot(down) * unit;
        match a[i].abs() {
            0. => 0.,
            value => (value / rise.max(f32::MIN_POSITIVE)).min(cap),
        }
    })
}
pub(crate) fn neighbors(i: usize, w: usize, len: usize) -> [usize; 4] {
    let x = i % w;
    [
        if x == 0 { i + w - 1 } else { i - 1 },
        if x + 1 == w { i - x } else { i + 1 },
        if i < w { i + len - w } else { i - w },
        if i + w >= len { i + w - len } else { i + w },
    ]
}

// Nearest seed in each circular row, followed by the lower envelope of
// squared-distance parabolas in each column. Only the central period is read.
fn periodic_edt(src: &Field, inside: bool, mut sites: Option<&mut [usize]>) -> Vec<f64> {
    let [width, height] = src.dimensions();
    let (w, h) = (width as usize, height as usize);
    let mut d = vec![f64::INFINITY; src.pixels().len()];
    let pixels = src.pixels().to_slice();
    for (row, out) in pixels.chunks_exact(w).zip(d.chunks_exact_mut(w)) {
        let seed = |v: &f32| (*v > 0.5) != inside;
        let Some(last) = row.iter().rposition(seed) else {
            continue;
        };
        let mut gap = w - last;
        for (v, x) in row.iter().zip(out.iter_mut()) {
            if seed(v) {
                gap = 0;
            }
            *x = gap as f64;
            gap += 1;
        }
        gap = row.iter().position(seed).unwrap() + 1;
        // Keep the signed horizontal displacement until the column pass.
        // Equal gaps choose the positive (rightward) displacement.
        for x in out.iter_mut().rev() {
            if *x == 0. {
                gap = 0;
            }
            *x = if gap as f64 <= *x { gap as f64 } else { -*x };
            gap += 1;
        }
    }
    let mut hull: Vec<(f64, f64, f64, usize)> = Vec::new(); // center, cost, start, site
    for x in 0..w {
        hull.clear();
        for j in 0..3 * h {
            let row = (j % h) * w;
            let dx = d[row + x];
            if !dx.is_finite() {
                continue;
            }
            let cost = dx.powi(2);
            let y = j as f64 - h as f64;
            let mut start = f64::NEG_INFINITY;
            while let Some(&(p, c, s, _)) = hull.last() {
                start = 0.5 * (y + p + (cost - c) / (y - p));
                if start > s {
                    break;
                }
                hull.pop();
            }
            let site = if sites.is_some() {
                row + (x as i64 + dx as i64).rem_euclid(w as i64) as usize
            } else {
                0
            };
            hull.push((y, cost, start, site));
        }
        if hull.is_empty() {
            continue;
        }
        let mut k = 0;
        for y in 0..h {
            while k + 1 < hull.len() && hull[k + 1].2 <= y as f64 {
                k += 1;
            }
            // The inclusive crossing above selects the larger unwrapped
            // row (downward) on ties, even across the periodic seam.
            let (p, c, _, site) = hull[k];
            if let Some(indices) = &mut sites {
                indices[y * w + x] = site;
            }
            d[y * w + x] = c + (y as f64 - p).powi(2);
        }
    }
    d
}

pub(crate) fn nearest_source(mask: &Field, source: &Value) -> Result<Value, Error> {
    let [w, h] = mask.dimensions();
    let mut sites = vec![usize::MAX; mask.pixels().len()];
    periodic_edt(mask, false, Some(&mut sites));
    Ok(match source {
        Value::Gray(f) => Value::Gray(Field::generate(w, h, |i| {
            f.pixels().get(sites[i]).copied().unwrap_or_default()
        })?),
        Value::Color(f) => Value::Color(RgbField::generate(w, h, |i| {
            f.pixels().get(sites[i]).copied().unwrap_or_default()
        })?),
        _ => unreachable!("validated nearest_source"),
    })
}

fn distance(src: &Field, cap: f32, inside: bool) -> Result<Field, Error> {
    let [width, height] = src.dimensions();
    let d = periodic_edt(src, inside, None);
    let scale = width.min(height) as f64;
    Field::generate(width, height, |i| {
        let v = (d[i].sqrt() / scale).min(cap as f64);
        if inside {
            let t = v / cap as f64;
            (t * t * (3. - 2. * t)) as f32
        } else {
            v as f32
        }
    })
}

fn bevel(
    mask: &Field,
    radius: f32,
    side: crate::BevelSide,
    profile: crate::BevelProfile,
    smoothing: f32,
    width_map: Option<&Field>,
) -> Result<Field, Error> {
    use crate::BevelProfile::*;
    let [w, h] = mask.dimensions();
    let inward = side == crate::BevelSide::Inward;
    let d = periodic_edt(mask, inward, None);
    let scale = w.min(h) as f64;
    let smooth = |t: f64| t * t * (3. - 2. * t);
    Field::parallel(w, h, |i| {
        let factor = width_map.map_or(1., |map| map.pixels()[i].clamp(0., 1.));
        if factor == 0. {
            return f32::from(mask.pixels()[i] > 0.5);
        }
        let width = radius as f64 * factor as f64;
        let progress = (d[i].sqrt() / scale).min(width) / width;
        // Orient every profile from low ground to the high plateau.
        let t = if inward { progress } else { 1. - progress };
        let y = match profile {
            Linear => t,
            Round => (t * (2. - t)).sqrt(),
            Smooth => smooth(t),
            Concave => t * t,
            Convex => t * (2. - t),
        };
        (y + smoothing as f64 * (smooth(y) - y)) as f32
    })
}

fn cells(w: u32, h: u32, seed: u64, [nx, ny]: [u32; 2], jitter: f32) -> Result<Field, Error> {
    if w == 0 || h == 0 {
        return Err(Error::InvalidExtent);
    }
    // Padded sites: wrap only the random key, never the geometry.
    let stride = nx as usize + 10;
    let mut sites = Vec::with_capacity(stride * (ny as usize + 10));
    for y in -5..ny as i64 + 5 {
        for x in -5..nx as i64 + 5 {
            let key = y.rem_euclid(ny as i64) as u64 * nx as u64 + x.rem_euclid(nx as i64) as u64;
            let offset = |k| 0.5 + (random(seed, k) as f64 - 0.5) * jitter as f64;
            sites.push((x as f64 + offset(2 * key), y as f64 + offset(2 * key + 1)));
        }
    }
    Field::parallel(w, h, |i| {
        let x = ((i % w as usize) as f64 + 0.5) * nx as f64 / w as f64;
        let y = ((i / w as usize) as f64 + 0.5) * ny as f64 / h as f64;
        let center = (y as usize + 5) * stride + x as usize + 5;
        let sites = &sites;
        let square = |r: usize| {
            (center - r * stride..=center + r * stride)
                .step_by(stride)
                .flat_map(move |row| &sites[row - r..=row + r])
        };
        let dist = |(u, v): (f64, f64)| (u - x).powi(2) + (v - y).powi(2);
        // Own site <= sqrt(2); sites beyond the 5x5 square are >= 2 away.
        let mut a = sites[center];
        let mut best = dist(a);
        for &b in square(2) {
            let d = dist(b);
            if d < best {
                best = d;
                a = b;
            }
        }
        let mut edge = f64::INFINITY;
        for r in 2..=5 {
            for &b in square(r) {
                let sep = (a.0 - b.0).powi(2) + (a.1 - b.1).powi(2);
                if sep > 0. {
                    edge = edge.min((dist(b) - best) / (2. * sep.sqrt()));
                }
            }
            // Outside sites cannot bisect closer than (r - |p-a|)/2.
            // Everywhere the covering radius is sqrt(2), so even 5 suffices.
            if best.sqrt() + 2. * edge <= r as f64 {
                break;
            }
        }
        edge as f32
    })
}
