use crate::{
    Error, Field, Node, Run,
    field::{Filter, bicubic, nearest},
};
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Path,
    Layout,
    Gray,
    Color,
    Normal,
}
#[derive(Debug)]
pub(crate) enum Value {
    Path(crate::path::PathData),
    Layout([u32; 2], Vec<crate::scatter::Stamp>),
    Gray(Field),
    Color(RgbField),
    Normal(RgbField),
}
impl Value {
    pub(crate) fn buffer_bytes(&self) -> usize {
        match self {
            Self::Path(p) => p.buffer_bytes(),
            Self::Layout(_, stamps) => stamps.capacity() * size_of::<crate::scatter::Stamp>(),
            Self::Gray(f) => f.buffer_bytes(),
            Self::Color(f) | Self::Normal(f) => f.pixels.capacity() * size_of::<[f32; 3]>(),
        }
    }
    /// Whether a cached value can serve this resolution. Paths serve every one.
    pub fn fits(&self, dims: [u32; 2]) -> bool {
        match self {
            Self::Path(_) => true,
            Self::Layout(d, _) => *d == dims,
            Self::Gray(f) => f.dimensions() == dims,
            Self::Color(f) | Self::Normal(f) => f.dimensions() == dims,
        }
    }
    pub fn gray(&self) -> Option<&Field> {
        if let Self::Gray(f) = self {
            Some(f)
        } else {
            None
        }
    }
    pub fn color(&self) -> Option<&RgbField> {
        if let Self::Color(f) = self {
            Some(f)
        } else {
            None
        }
    }
    pub fn normal(&self) -> Option<&RgbField> {
        if let Self::Normal(f) = self {
            Some(f)
        } else {
            None
        }
    }
}
/// Row-major finite triples: linear RGB or signed XYZ, distinguished by Run accessor.
#[derive(Debug, Clone, PartialEq)]
pub struct RgbField {
    dims: [u32; 2],
    pixels: Vec<[f32; 3]>,
}
impl RgbField {
    pub fn dimensions(&self) -> [u32; 2] {
        self.dims
    }
    pub fn pixels(&self) -> &[[f32; 3]] {
        &self.pixels
    }
    pub(crate) fn pixels_mut(&mut self) -> &mut [[f32; 3]] {
        &mut self.pixels
    }
    /// Periodic bilinear lookup, matching `Field::sample` texel centers.
    pub fn sample(&self, u: f64, v: f64) -> Result<[f32; 3], Error> {
        if !u.is_finite() || !v.is_finite() {
            return Err(Error::NonFinite);
        }
        let axis = |uv: f64, n: u32| {
            let p = uv.rem_euclid(1.0) * f64::from(n) - 0.5;
            let i = p.floor() as i64;
            let wrap = |k: i64| k.rem_euclid(i64::from(n)) as u32;
            (wrap(i), wrap(i + 1), p - p.floor())
        };
        let [w, h] = self.dims;
        let (x0, x1, tx) = axis(u, w);
        let (y0, y1, ty) = axis(v, h);
        let at = |x: u32, y: u32| self.pixels[y as usize * w as usize + x as usize];
        Ok(std::array::from_fn(|j| {
            let row = |y| f64::from(at(x0, y)[j]) * (1. - tx) + f64::from(at(x1, y)[j]) * tx;
            (row(y0) * (1. - ty) + row(y1) * ty) as f32
        }))
    }
    pub(crate) fn sample_with(&self, u: f64, v: f64, filter: Filter) -> Result<[f32; 3], Error> {
        match filter {
            Filter::Bilinear => self.sample(u, v),
            Filter::Nearest => Ok(self.pixels[nearest(self.dims, u, v)?]),
            Filter::Bicubic => bicubic(self.dims, u, v, |i| self.pixels[i]),
        }
    }
    pub(crate) fn generate(w: u32, h: u32, at: impl Fn(usize) -> [f32; 3]) -> Result<Self, Error> {
        let n = (w as usize)
            .checked_mul(h as usize)
            .filter(|n| *n > 0)
            .ok_or(Error::InvalidExtent)?;
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(n)
            .map_err(|_| Error::InvalidExtent)?;
        for i in 0..n {
            let p = at(i);
            if !p.into_iter().all(f32::is_finite) {
                return Err(Error::NonFinite);
            }
            pixels.push(p)
        }
        Ok(Self {
            dims: [w, h],
            pixels,
        })
    }
}
impl RgbField {
    /// `generate` for expensive pure kernels, spread over worker threads.
    pub(crate) fn parallel(
        w: u32,
        h: u32,
        at: impl Fn(usize) -> [f32; 3] + Sync,
    ) -> Result<Self, Error> {
        let n = (w as usize)
            .checked_mul(h as usize)
            .filter(|n| *n > 0)
            .ok_or(Error::InvalidExtent)?;
        let finite = |p: &[f32; 3]| p.iter().all(|x| x.is_finite());
        Ok(Self {
            dims: [w, h],
            pixels: crate::parallel::pixels(n, finite, at)?,
        })
    }
}
impl Node {
    pub(crate) fn kind(&self, k: impl Fn(&str) -> Kind) -> Result<Kind, Error> {
        use Kind::*;
        match self {
            Self::Path { .. } => Ok(Path),
            Self::Stroke { path, .. } if k(path) == Path => Ok(Gray),
            Self::CurveLayout { path, .. } if k(path) == Path => Ok(Layout),
            Self::Stroke { .. } | Self::CurveLayout { .. } => Err(Error::InvalidParameter(
                "stroke and curve_layout expect a path input",
            )),
            Self::ScatterLayout { density, .. }
                if density.as_ref().is_none_or(|d| k(d) == Gray) =>
            {
                Ok(Layout)
            }
            Self::Splatter {
                layout,
                background,
                patterns,
            } if k(layout) == Layout
                && matches!(k(background), Gray | Color)
                && (1..=16).contains(&patterns.len())
                && patterns.iter().all(|(p, m)| {
                    k(p) == k(background) && m.as_ref().is_none_or(|m| k(m) == Gray)
                }) =>
            {
                Ok(k(background))
            }
            Self::ScatterLayout { .. } | Self::Splatter { .. } => Err(Error::InvalidParameter(
                "expected layout, matching Gray or Color background and 1..16 patterns; masks and density must be Gray",
            )),
            Self::NearestSource { mask, source }
                if k(mask) == Gray && matches!(k(source), Gray | Color) =>
            {
                Ok(k(source))
            }
            Self::NearestSource { .. } => Err(Error::InvalidParameter(
                "nearest_source expects a gray mask and gray or color source",
            )),
            Self::Copy(a) => Ok(k(a)),
            Self::Input(kind) | Self::Socket(_, kind) => Ok(*kind),
            Self::Rgb(_) => Ok(Color),
            Self::GradientMap {
                low: a,
                high: b,
                input: mask,
            }
            | Self::Blend { a, b, mask }
                if k(a) == Color && k(b) == Color && k(mask) == Gray =>
            {
                Ok(Color)
            }
            Self::Normal { input, .. } if k(input) == Gray => Ok(Normal),
            Self::GradientMap { .. } | Self::Normal { .. } => Err(Error::InvalidParameter(
                "expected scalar input and RGB gradient endpoints",
            )),
            Self::Grayscale { input } if k(input) == Color => Ok(Gray),
            Self::Grayscale { .. } => {
                Err(Error::InvalidParameter("grayscale expects a color input"))
            }
            Self::GradientStops { input, stops }
                if k(input) == Gray
                    && stops.len() >= 2
                    && stops.iter().all(|(_, color)| k(color) == Color) =>
            {
                Ok(Color)
            }
            Self::GradientStops { .. } => Err(Error::InvalidParameter(
                "gradient_stops expects gray input and color stop fields",
            )),
            Self::Unary { .. }
            | Self::Binary { .. }
            | Self::Smoothstep { .. }
            | Self::Remap { .. }
            | Self::Quantize { .. }
            | Self::AutoLevels { .. }
            | Self::HistogramRange { .. }
            | Self::HistogramSelect { .. }
            | Self::Curve { .. }
                if self.inputs().all(|x| k(x) == Gray) =>
            {
                Ok(Gray)
            }
            Self::Unary { .. }
            | Self::Binary { .. }
            | Self::Smoothstep { .. }
            | Self::Remap { .. }
            | Self::Quantize { .. }
            | Self::AutoLevels { .. }
            | Self::HistogramRange { .. }
            | Self::HistogramSelect { .. }
            | Self::Curve { .. } => Err(Error::InvalidParameter(
                "math and adjustment inputs must be gray",
            )),
            Self::Transform2D { input, .. }
            | Self::Translate { input, .. }
            | Self::Rotate { input, .. }
            | Self::Scale { input, .. }
            | Self::Mirror { input, .. }
            | Self::Symmetry { input, .. }
            | Self::Skew { input, .. }
            | Self::Polar { input, .. }
            | Self::Cartesian { input, .. }
            | Self::Tile { input, .. }
            | Self::Crop { input, .. }
                if matches!(k(input), Gray | Color) =>
            {
                Ok(k(input))
            }
            Self::Transform2D { .. }
            | Self::Translate { .. }
            | Self::Rotate { .. }
            | Self::Scale { .. }
            | Self::Mirror { .. }
            | Self::Symmetry { .. }
            | Self::Skew { .. }
            | Self::Polar { .. }
            | Self::Cartesian { .. }
            | Self::Tile { .. }
            | Self::Crop { .. } => Err(Error::InvalidParameter(
                "transformation expects a gray or color input",
            )),
            Self::BlendMode { a, b, mask, .. }
                if k(a) == k(b) && matches!(k(a), Gray | Color) && k(mask) == Gray =>
            {
                Ok(k(a))
            }
            Self::BlendMode { .. } => Err(Error::InvalidParameter(
                "blend_mode expects matching gray or color inputs and a gray mask",
            )),
            _ if self.inputs().all(|x| k(x) == Gray) => Ok(Gray),
            _ => Err(Error::InvalidParameter(
                "expected scalar inputs or two colors and scalar blend mask",
            )),
        }
    }
    pub(crate) fn rgb_value(&self, w: u32, h: u32, run: &Run) -> Result<Value, Error> {
        let field = match self {
            Self::Rgb(c) => RgbField::generate(w, h, |_| *c)?,
            Self::GradientMap {
                low: a,
                high: b,
                input: mask,
            }
            | Self::Blend { a, b, mask } => {
                let a = run.color(a).unwrap().pixels();
                let b = run.color(b).unwrap().pixels();
                let m = run.get(mask).unwrap().pixels();
                RgbField::generate(w, h, |i| {
                    let t = m[i].clamp(0., 1.) as f64;
                    std::array::from_fn(|j| (a[i][j] as f64 * (1. - t) + b[i][j] as f64 * t) as f32)
                })?
            }
            Self::Normal { input, scale } => {
                let f = run.get(input).unwrap();
                return Ok(Value::Normal(RgbField::parallel(w, h, |i| {
                    let [l, r, u, d] = neighbors(f, i, 1, 1);
                    let x = (l - r) * w as f64 * 0.5 * *scale as f64;
                    let y = (d - u) * h as f64 * 0.5 * *scale as f64;
                    let len = (x * x + y * y + 1.).sqrt();
                    [x, y, 1.].map(|v| (v / len) as f32)
                })?));
            }
            _ => unreachable!(),
        };
        Ok(Value::Color(field))
    }
}
fn neighbors(f: &Field, i: usize, dx: usize, dy: usize) -> [f64; 4] {
    let [w, h] = f.dimensions().map(|x| x as usize);
    let (x, y) = (i % w, i / w);
    let p = f.pixels();
    [
        i - x + (x + w - dx) % w,
        i - x + (x + dx) % w,
        ((y + h - dy) % h) * w + x,
        ((y + dy) % h) * w + x,
    ]
    .map(|j| p[j] as f64)
}
pub(crate) fn relief(f: &Field, scale: f32, ao: bool) -> Result<Field, Error> {
    let [w, h] = f.dimensions();
    let s = scale as f64;
    let steps = [128, 64, 32, 16].map(|div| ((w / div).max(1) as usize, (h / div).max(1) as usize));
    Field::parallel(w, h, |i| {
        let c = f.pixels()[i] as f64;
        if !ao {
            let [l, r, u, d] = neighbors(f, i, 1, 1);
            return (0.5
                + s * ((2. * c - l - r) * (w as f64).powi(2)
                    + (2. * c - u - d) * (h as f64).powi(2)))
            .clamp(0., 1.) as f32;
        }
        let mut slopes = [0_f64; 4];
        for (dx, dy) in steps {
            for (j, z) in neighbors(f, i, dx, dy).into_iter().enumerate() {
                let rate = if j < 2 {
                    w as f64 / dx as f64
                } else {
                    h as f64 / dy as f64
                };
                slopes[j] = slopes[j].max((z - c) * rate * s)
            }
        }
        (1. - slopes
            .into_iter()
            .map(|x| x / (1. + x * x).sqrt())
            .sum::<f64>()
            / 4.) as f32
    })
}
pub fn linear_to_srgb(x: f32) -> f32 {
    if x <= 0.0031308 {
        12.92 * x
    } else {
        1.055 * x.powf(1. / 2.4) - 0.055
    }
}
pub fn srgb_to_linear(x: f32) -> f32 {
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}
/// Linear preview of a plane, viewed along +Z with a fixed upper-left light.
pub fn shade(base: [f32; 3], n: [f32; 3], ao: f32, roughness: f32, metallic: f32) -> [f32; 3] {
    let dot = |v: [f32; 3]| (v[0] * n[0] + v[1] * n[1] + v[2] * n[2]).clamp(0., 1.);
    let nl = dot([-0.6, 0.48, 0.64]);
    let nh = dot([-0.3313, 0.265, 0.90554]);
    let r = roughness.clamp(0.05, 1.);
    let m = metallic.clamp(0., 1.);
    let a = ao.clamp(0., 1.);
    let power = 2. / r.powi(4);
    let spec = (power + 2.) / 8. * nh.powf(power);
    base.map(|x| {
        let c = x.clamp(0., 1.);
        let f = 0.04 * (1. - m) + m * c;
        a * (0.23 * c + 1.18 * nl * (c * (1. - m) + spec * f))
    })
}
