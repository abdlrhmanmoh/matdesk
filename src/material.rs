use crate::{Error, Field, Node};

impl Node {
    // Include signed zero in the session identity, even for uniform parameters.
    pub(crate) fn parameters(&self) -> [f32; 5] {
        use Node::*;
        match *self {
            ScatterLayout {
                min, max, degrees, ..
            } => [min, max, degrees, 0., 0.],
            Rgb([r, g, b]) => [r, g, b, 0., 0.],
            Normal { scale, .. } | Ao { scale, .. } | Curvature { scale, .. } => {
                [scale, 0., 0., 0., 0.]
            }
            Cells { jitter, .. } => [jitter, 0., 0., 0., 0.],
            Distance { cap, .. } => [cap, 0., 0., 0., 0.],
            Bevel { radius, .. } | SlopeBlur { radius, .. } => [radius, 0., 0., 0., 0.],
            HistogramScan {
                position, width, ..
            } => [position, width, 0., 0., 0.],
            Constant(x) => [x, 0., 0., 0., 0.],
            Clamp { min, max, .. } => [min, max, 0., 0., 0.],
            Circle {
                center: [x, y],
                radius: r,
            } => [x, y, r, 0., 0.],
            RoundedBox {
                center: [x, y],
                size: [w, h],
                radius: r,
            } => [x, y, w, h, r],
            Levels {
                black,
                white,
                gamma,
                ..
            } => [black, white, gamma, 0., 0.],
            Blur { sigma, .. } => [sigma, 0., 0., 0., 0.],
            Warp { amount, .. } => [amount, 0., 0., 0., 0.],
            DirectionalWarp {
                amount, degrees, ..
            } => [amount, degrees, 0., 0., 0.],
            _ => [0.; 5],
        }
    }
    pub(crate) fn validate_material(&self) -> Result<(), Error> {
        use Node::*;
        if !self.parameters().into_iter().all(f32::is_finite) {
            return Err(Error::NonFinite);
        }
        let issue = match *self {
            ScatterLayout {
                count,
                min,
                max,
                degrees,
                ..
            } if count > 65536
                || min <= 0.
                || min > max
                || max > 1.
                || !(0.0..=360.).contains(&degrees)
                || count as f64 * (max as f64).powi(2) > 64. =>
            {
                "scatter_layout: count <= 65536, 0 < min <= max <= 1, degrees 0..360, count * max² <= 64"
            }
            Normal { scale, .. } | Ao { scale, .. } | Curvature { scale, .. } if scale < 0. => {
                "scale must be nonnegative"
            }
            Cells {
                periods, jitter, ..
            } if periods.iter().any(|n| !(1..=1024).contains(n))
                || !(0.0..=1.0).contains(&jitter) =>
            {
                "cells periods 1..=1024 and jitter 0..=1"
            }
            Distance { cap, .. } | Bevel { radius: cap, .. } if cap <= 0. => {
                "distance cap and bevel radius must be positive"
            }
            HistogramScan { width, .. } if width < 0. => "histogram width must be nonnegative",
            SlopeBlur {
                radius, samples, ..
            } if !(0.0..=0.25).contains(&radius) || !(1..=32).contains(&samples) => {
                "slope radius 0..=0.25 and samples 1..=32"
            }
            Circle { radius, .. } if radius <= 0. => "circle radius > 0",
            RoundedBox {
                size: [w, h],
                radius: r,
                ..
            } if w <= 0. || h <= 0. || r < 0. || r > w.min(h) * 0.5 => {
                "positive box size; radius in 0..=half short side"
            }
            Fbm {
                periods, octaves, ..
            } if !(1..=16).contains(&octaves)
                || periods.contains(&0)
                || periods.iter().any(|&p| p > u32::MAX >> (octaves - 1)) =>
            {
                "fbm needs 1..=16 octaves and positive u32 periods at every octave"
            }
            Levels {
                black,
                white,
                gamma,
                ..
            } if black >= white || gamma <= 0. => "levels black < white, gamma > 0",
            Blur { sigma, .. } if !(0.0..=0.25).contains(&sigma) => "blur sigma in 0..=0.25",
            _ => return Ok(()),
        };
        Err(Error::InvalidParameter(issue))
    }
    pub(crate) fn material<'a>(
        &self,
        w: u32,
        h: u32,
        get: impl Fn(&str) -> &'a Field,
    ) -> Result<Field, Error> {
        use Node::*;
        let uv = |i: usize| ((i % w as usize) as f64 + 0.5, (i / w as usize) as f64 + 0.5);
        let center_uv = |i| {
            let (x, y) = uv(i);
            (x / w as f64, y / h as f64)
        };
        match self {
            Circle { center, radius } | RoundedBox { center, radius, .. } => {
                let r = *radius as f64;
                let delta = |u: f64, c: f32| {
                    ((u - (c as f64).rem_euclid(1.) + 0.5).rem_euclid(1.) - 0.5).abs()
                };
                Field::generate(w, h, |i| {
                    let (u, v) = center_uv(i);
                    let (x, y) = (delta(u, center[0]), delta(v, center[1]));
                    if let RoundedBox { size, .. } = self {
                        let x = x - size[0] as f64 * 0.5 + r;
                        let y = y - size[1] as f64 * 0.5 + r;
                        (x.max(0.).hypot(y.max(0.)) + x.max(y).min(0.) - r) as f32
                    } else {
                        (x.hypot(y) - r) as f32
                    }
                })
            }
            Fbm {
                seed,
                periods,
                octaves,
            } => {
                let layers = (0..*octaves)
                    .map(|j| {
                        crate::Noise::new(seed.wrapping_add(j.into()), periods.map(|p| p << j))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let norm = 2. - 2f32.powi(1 - i32::from(*octaves));
                Field::generate(w, h, |i| {
                    let (u, v) = center_uv(i);
                    layers
                        .iter()
                        .rev()
                        .fold(0., |s, n| s * 0.5 + n.sample(u, v).expect("finite centers"))
                        / norm
                })
            }
            Levels {
                input,
                black,
                white,
                gamma,
            } => {
                let a = get(input).pixels();
                let lo = *black as f64;
                let span = *white as f64 - lo;
                let exponent = 1. / *gamma as f64;
                Field::generate(w, h, |i| {
                    ((a[i] as f64 - lo) / span).clamp(0., 1.).powf(exponent) as f32
                })
            }
            Blend { a, b, mask } => {
                let (a, b, m) = (get(a).pixels(), get(b).pixels(), get(mask).pixels());
                Field::generate(w, h, |i| {
                    let t = m[i].clamp(0., 1.) as f64;
                    (a[i] as f64 * (1. - t) + b[i] as f64 * t) as f32
                })
            }
            Blur { input, sigma } => {
                let tmp = pass(get(input), *sigma, true)?;
                pass(&tmp, *sigma, false)
            }
            Warp { input, amount, .. } | DirectionalWarp { input, amount, .. } => {
                let src = get(input);
                let (x, y, sx, sy) = if let DirectionalWarp { map, degrees, .. } = self {
                    let (sin, cos) = (*degrees as f64).to_radians().sin_cos();
                    (map, map, cos, sin)
                } else if let Warp { x, y, .. } = self {
                    (x, y, 1., 1.)
                } else {
                    unreachable!()
                };
                let (x, y) = (get(x).pixels(), get(y).pixels());
                let k = *amount as f64;
                Field::generate(w, h, |i| {
                    let (u, v) = center_uv(i);
                    src.sample(u + k * sx * x[i] as f64, v + k * sy * y[i] as f64)
                        .expect("finite offsets")
                })
            }
            _ => unreachable!("not a material operation"),
        }
    }
}

fn pass(src: &Field, sigma: f32, horizontal: bool) -> Result<Field, Error> {
    let [w, h] = src.dimensions();
    let (n, stride) = if horizontal { (w, 1) } else { (h, w as usize) };
    let s = sigma as f64 * n as f64;
    if s == 0. || n == 1 {
        return Field::new(w, h, src.pixels().to_vec());
    }
    let radius = (3. * s).ceil() as i64;
    let weights: Vec<_> = (-radius..=radius)
        .map(|j| (-0.5 * (j as f64 / s).powi(2)).exp())
        .collect();
    let sum: f64 = weights.iter().sum();
    Field::generate(w, h, |i| {
        let pos = i / stride % n as usize;
        let base = i - pos * stride;
        let mut idx = (pos as i64 - radius).rem_euclid(n as i64) as usize;
        let mut value = 0.;
        for weight in &weights {
            value += weight * src.pixels()[base + idx * stride] as f64;
            idx += 1;
            if idx == n as usize {
                idx = 0;
            }
        }
        (value / sum) as f32
    })
}
