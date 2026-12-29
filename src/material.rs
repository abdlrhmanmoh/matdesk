use crate::{Error, Field, Node};

impl Node {
    // Every f32 parameter, so that content identity can tell signed zeros apart.
    pub(crate) fn parameters(&self) -> Vec<f32> {
        use Node::*;
        match self {
            Path { points, .. } => points.as_flattened().to_vec(),
            Stroke { width, .. } => vec![*width],
            CurveLayout { min, max, .. } => vec![*min, *max],
            ScatterLayout {
                min, max, degrees, ..
            } => vec![*min, *max, *degrees],
            Rgb([r, g, b]) => vec![*r, *g, *b],
            Normal { scale, .. } | Ao { scale, .. } | Curvature { scale, .. } => vec![*scale],
            Cells { jitter, .. } => vec![*jitter],
            Distance { cap, .. } => vec![*cap],
            AdvancedBevel {
                radius, smoothing, ..
            } => vec![*radius, *smoothing],
            Bevel { radius, .. } | SlopeExtrema { radius, .. } | SlopeBlur { radius, .. } => {
                vec![*radius]
            }
            HistogramScan {
                position, width, ..
            } => vec![*position, *width],
            Constant(x) => vec![*x],
            Clamp { min, max, .. } => vec![*min, *max],
            Circle {
                center: [x, y],
                radius: r,
            } => vec![*x, *y, *r],
            RoundedBox {
                center: [x, y],
                size: [w, h],
                radius: r,
            } => vec![*x, *y, *w, *h, *r],
            Levels {
                black,
                white,
                gamma,
                ..
            } => vec![*black, *white, *gamma],
            Blur { sigma, .. } => vec![*sigma],
            Warp { amount, .. } | SlopeWarp { amount, .. } => vec![*amount],
            DirectionalWarp {
                amount, degrees, ..
            } => vec![*amount, *degrees],
            Smoothstep { low, high, .. } => vec![*low, *high],
            Remap {
                from_min,
                from_max,
                to_min,
                to_max,
                ..
            } => vec![*from_min, *from_max, *to_min, *to_max],
            HistogramRange { low, high, .. } => vec![*low, *high],
            HistogramSelect {
                position, width, ..
            } => vec![*position, *width],
            Curve { points, .. } => points.to_vec(),
            GradientStops { stops, .. } => stops.iter().map(|(p, _)| *p).collect(),
            Transform2D {
                tx,
                ty,
                degrees,
                sx,
                sy,
                ..
            } => vec![*tx, *ty, *degrees, *sx, *sy],
            Translate { x, y, .. } => vec![*x, *y],
            Rotate {
                degrees, center, ..
            } => vec![*degrees, center[0], center[1]],
            Scale { factor, center, .. } => {
                vec![factor[0], factor[1], center[0], center[1]]
            }
            Skew { amount, .. } => vec![*amount],
            Polar { center, .. } | Cartesian { center, .. } => vec![center[0], center[1]],
            Tile { offset, .. } => vec![offset[0], offset[1]],
            Crop { origin, size, .. } => vec![origin[0], origin[1], size[0], size[1]],
            Splatter { .. }
            | GradientMap { .. }
            | Noise(_)
            | Gradient
            | NearestSource { .. }
            | EdgeDetect { .. }
            | FloodFill { .. }
            | RegionRandom { .. }
            | Fbm { .. }
            | Blend { .. }
            | Copy(_)
            | Input(_)
            | Socket(..)
            | Invert(_)
            | Subtract(..)
            | Add(..)
            | Multiply(..)
            | Unary { .. }
            | Binary { .. }
            | Quantize { .. }
            | AutoLevels { .. }
            | Grayscale { .. }
            | Mirror { .. }
            | Symmetry { .. }
            | BlendMode { .. } => vec![],
        }
    }
    pub(crate) fn validate_material(&self) -> Result<(), Error> {
        use crate::constraints::{
            AT_MOST_ONE, BLEND_MODES, BLUR_SIGMA, CELL_PERIODS, CURVE_LAYOUT_COUNT, DEGREES,
            FBM_OCTAVES, GRADIENT_STOPS_COUNT, LAYOUT_BUDGET, MIRROR_AXES, NONNEGATIVE,
            PATH_COORDS, PATH_POINTS_COUNT, POSITIVE, QUANTIZE_STEPS, REPEATS, RESAMPLE_CODES,
            SCATTER_COUNT, SKEW_AXES, SLOPE_RADIUS, SLOPE_SAMPLES, SLOPE_WARP_AMOUNT,
            UNIT_INTERVAL,
        };
        use Node::*;
        if !self.parameters().into_iter().all(f32::is_finite) {
            return Err(Error::NonFinite);
        }
        let issue = match *self {
            _ if self
                .resample()
                .is_some_and(|mode| !RESAMPLE_CODES.contains(mode as f64)) =>
            {
                "resample must be 0..=2"
            }
            Smoothstep { low, high, .. } if low > high => "smoothstep low <= high",
            Remap {
                from_min, from_max, ..
            } if from_min == from_max => "remap input endpoints must differ",
            Quantize { steps, .. } if !QUANTIZE_STEPS.contains(steps as f64) => {
                "quantize steps 2..=1024"
            }
            HistogramRange { low, high, .. } if low >= high => "histogram_range low < high",
            HistogramSelect { width, .. } if !NONNEGATIVE.contains(width as f64) => {
                "histogram_select width must be nonnegative"
            }
            Curve { points, .. }
                if !UNIT_INTERVAL.contains(points[0] as f64)
                    || !UNIT_INTERVAL.contains(points[2] as f64)
                    || points[0] > points[2] =>
            {
                "curve handle x values must satisfy 0 <= x1 <= x2 <= 1"
            }
            Transform2D { sx, sy, .. } if sx == 0. || sy == 0. => {
                "transform2d scale factors must be nonzero"
            }
            Scale { factor, .. } if factor[0] == 0. || factor[1] == 0. => {
                "scale factors must be nonzero"
            }
            Mirror { axis, .. } if !MIRROR_AXES.contains(axis as f64) => "mirror axis 0..=2",
            Symmetry { repeats, .. } | Tile { repeats, .. }
                if repeats.iter().any(|&n| !REPEATS.contains(n as f64)) =>
            {
                "symmetry and tile repeats must be 1..=64"
            }
            Skew { axis, .. } if !SKEW_AXES.contains(axis as f64) => "skew axis 0 or 1",
            Crop { size, .. } if size.iter().any(|&s| !POSITIVE.contains(s as f64)) => {
                "crop width and height must be positive"
            }
            BlendMode { mode, .. } if !BLEND_MODES.contains(mode as f64) => {
                "blend_mode mode 0..=11"
            }
            Path { closed, smooth, .. }
                if !UNIT_INTERVAL.contains(closed as f64)
                    || !UNIT_INTERVAL.contains(smooth as f64) =>
            {
                "path closed and smooth must be 0 or 1"
            }
            Path { ref points, .. }
                if !PATH_POINTS_COUNT.contains(points.len() as f64)
                    || points
                        .as_flattened()
                        .iter()
                        .any(|&x| !PATH_COORDS.contains(x as f64)) =>
            {
                "path needs 2..=64 points with coordinates in -1..=2"
            }
            Path { ref points, .. } if points.iter().all(|p| p == &points[0]) => {
                "path length must be positive"
            }
            Stroke { width, .. } if !POSITIVE.contains(width as f64) => {
                "stroke width must be positive"
            }
            CurveLayout { align, .. } if !UNIT_INTERVAL.contains(align as f64) => {
                "curve_layout align must be 0 or 1"
            }
            CurveLayout {
                count, min, max, ..
            } if !CURVE_LAYOUT_COUNT.contains(count as f64)
                || !POSITIVE.contains(min as f64)
                || min > max
                || !AT_MOST_ONE.contains(max as f64)
                || count as f64 * (max as f64).powi(2) > LAYOUT_BUDGET =>
            {
                "curve_layout: count 1..=65536, 0 < min <= max <= 1, count * max² <= 64"
            }
            ScatterLayout {
                count,
                min,
                max,
                degrees,
                ..
            } if !SCATTER_COUNT.contains(count as f64)
                || !POSITIVE.contains(min as f64)
                || min > max
                || !AT_MOST_ONE.contains(max as f64)
                || !DEGREES.contains(degrees as f64)
                || count as f64 * (max as f64).powi(2) > LAYOUT_BUDGET =>
            {
                "scatter_layout: count <= 65536, 0 < min <= max <= 1, degrees 0..360, count * max² <= 64"
            }
            Normal { scale, .. } | Ao { scale, .. } | Curvature { scale, .. }
                if !NONNEGATIVE.contains(scale as f64) =>
            {
                "scale must be nonnegative"
            }
            Cells {
                periods, jitter, ..
            } if periods.iter().any(|&n| !CELL_PERIODS.contains(n as f64))
                || !UNIT_INTERVAL.contains(jitter as f64) =>
            {
                "cells periods 1..=1024 and jitter 0..=1"
            }
            AdvancedBevel { smoothing, .. } if !UNIT_INTERVAL.contains(smoothing as f64) => {
                "bevel smoothing must be 0..=1"
            }
            Distance { cap, .. }
            | Bevel { radius: cap, .. }
            | AdvancedBevel { radius: cap, .. }
                if !POSITIVE.contains(cap as f64) =>
            {
                "distance cap and bevel radius must be positive"
            }
            HistogramScan { width, .. } if !NONNEGATIVE.contains(width as f64) => {
                "histogram width must be nonnegative"
            }
            SlopeWarp { amount, .. } if !SLOPE_WARP_AMOUNT.contains(amount as f64) => {
                "slope warp amount -0.25..=0.25"
            }
            SlopeExtrema {
                radius, samples, ..
            }
            | SlopeBlur {
                radius, samples, ..
            } if !SLOPE_RADIUS.contains(radius as f64)
                || !SLOPE_SAMPLES.contains(samples as f64) =>
            {
                "slope radius 0..=0.25 and samples 1..=32"
            }
            Circle { radius, .. } if !POSITIVE.contains(radius as f64) => "circle radius > 0",
            RoundedBox {
                size: [w, h],
                radius: r,
                ..
            } if !POSITIVE.contains(w as f64)
                || !POSITIVE.contains(h as f64)
                || !NONNEGATIVE.contains(r as f64)
                || r > w.min(h) * 0.5 =>
            {
                "positive box size; radius in 0..=half short side"
            }
            Fbm {
                periods, octaves, ..
            } if !FBM_OCTAVES.contains(octaves as f64)
                || periods.iter().any(|&p| !POSITIVE.contains(p as f64))
                || periods.iter().any(|&p| p > u32::MAX >> (octaves - 1)) =>
            {
                "fbm needs 1..=16 octaves and positive u32 periods at every octave"
            }
            Levels {
                black,
                white,
                gamma,
                ..
            } if black >= white || !POSITIVE.contains(gamma as f64) => {
                "levels black < white, gamma > 0"
            }
            Blur { sigma, .. } if !BLUR_SIGMA.contains(sigma as f64) => "blur sigma in 0..=0.25",
            GradientStops { ref stops, .. }
                if !GRADIENT_STOPS_COUNT.contains(stops.len() as f64)
                    || stops
                        .iter()
                        .any(|&(p, _)| !UNIT_INTERVAL.contains(p as f64))
                    || stops.windows(2).any(|w| w[0].0 >= w[1].0) =>
            {
                "gradient_stops needs 2..=64 strictly increasing positions in 0..=1"
            }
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
                Field::parallel(w, h, |i| {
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
                Field::parallel(w, h, |i| {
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
                Field::parallel(w, h, |i| {
                    ((a[i] as f64 - lo) / span).clamp(0., 1.).powf(exponent) as f32
                })
            }
            Blend { a, b, mask } => {
                let (a, b, m) = (get(a).pixels(), get(b).pixels(), get(mask).pixels());
                Field::pointwise(w, h, [a, b, m], |[a, b, m]| {
                    let t = m.clamp(0., 1.) as f64;
                    (a as f64 * (1. - t) + b as f64 * t) as f32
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
                Field::parallel(w, h, |i| {
                    let (u, v) = center_uv(i);
                    src.sample(u + k * sx * x[i] as f64, v + k * sy * y[i] as f64)
                        .expect("finite offsets")
                })
            }
            _ => unreachable!("not a material operation"),
        }
    }
}

mod blur;

fn pass(src: &Field, sigma: f32, horizontal: bool) -> Result<Field, Error> {
    let [w, h] = src.dimensions();
    let (n, stride) = if horizontal { (w, 1) } else { (h, w as usize) };
    let s = sigma as f64 * n as f64;
    if s == 0. || n == 1 {
        return Field::new(w, h, src.pixels().to_vec());
    }
    let pixels = &src.pixels().to_slice();
    let radius = (3. * s).ceil() as i64;
    let weights: Vec<_> = (-radius..=radius)
        .map(|j| (-0.5 * (j as f64 / s).powi(2)).exp())
        .collect();
    let sum: f64 = weights.iter().sum();
    if radius > 64 {
        return blur::convolve(src, horizontal, &weights, sum);
    }
    Field::parallel(w, h, |i| {
        let pos = i / stride % n as usize;
        let base = i - pos * stride;
        let mut idx = (pos as i64 - radius).rem_euclid(n as i64) as usize;
        let mut value = 0.;
        for weight in &weights {
            value += weight * pixels[base + idx * stride] as f64;
            idx += 1;
            if idx == n as usize {
                idx = 0;
            }
        }
        (value / sum) as f32
    })
}
