use crate::{Error, wrap_texel};
use std::num::NonZeroU32;

type Size = [NonZeroU32; 2];

fn size([w, h]: [u32; 2]) -> Option<Size> {
    Some([NonZeroU32::new(w)?, NonZeroU32::new(h)?])
}

fn layout(width: u32, height: u32) -> Result<(Size, usize), Error> {
    let dims = size([width, height]).ok_or(Error::InvalidExtent)?;
    let len = (width as usize)
        .checked_mul(height as usize)
        .ok_or(Error::InvalidExtent)?;
    std::alloc::Layout::array::<f32>(len).map_err(|_| Error::InvalidExtent)?;
    Ok((dims, len))
}

/// Finite row-major grayscale values; not restricted to [0, 1].
#[derive(Debug, PartialEq)]
pub struct Field {
    dims: Size,
    pixels: Vec<f32>,
    pub(crate) labels: Option<Vec<u32>>,
}

impl Field {
    pub(crate) fn buffer_bytes(&self) -> usize {
        self.pixels.capacity() * size_of::<f32>()
            + self
                .labels
                .as_ref()
                .map_or(0, |v| v.capacity() * size_of::<u32>())
    }
    pub fn new(width: u32, height: u32, pixels: Vec<f32>) -> Result<Self, Error> {
        let (dims, len) = layout(width, height)?;
        if len != pixels.len() {
            return Err(Error::WrongLength);
        }
        if !pixels.iter().all(|x| x.is_finite()) {
            return Err(Error::NonFinite);
        }
        Ok(Self {
            dims,
            pixels,
            labels: None,
        })
    }
    /// Exact component labels for flood fill (including aliases), zero for background.
    pub fn labels(&self) -> Option<&[u32]> {
        self.labels.as_deref()
    }
    pub fn dimensions(&self) -> [u32; 2] {
        self.dims.map(NonZeroU32::get)
    }
    pub fn pixels(&self) -> &[f32] {
        &self.pixels
    }

    pub(crate) fn generate(
        width: u32,
        height: u32,
        mut pixel: impl FnMut(usize) -> f32,
    ) -> Result<Self, Error> {
        let (dims, len) = layout(width, height)?;
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(len)
            .map_err(|_| Error::InvalidExtent)?;
        for i in 0..len {
            let value = pixel(i);
            if !value.is_finite() {
                return Err(Error::NonFinite);
            }
            pixels.push(value);
        }
        Ok(Self {
            dims,
            pixels,
            labels: None,
        })
    }

    /// `generate` for expensive pure kernels, spread over worker threads.
    pub(crate) fn parallel(
        width: u32,
        height: u32,
        pixel: impl Fn(usize) -> f32 + Sync,
    ) -> Result<Self, Error> {
        let (dims, len) = layout(width, height)?;
        Ok(Self {
            dims,
            pixels: crate::parallel::pixels(len, |x| x.is_finite(), pixel)?,
            labels: None,
        })
    }

    /// Periodic bilinear lookup. Texel (x,y) is centered at ((x+.5)/width,(y+.5)/height).
    pub fn sample(&self, u: f64, v: f64) -> Result<f32, Error> {
        interpolate(self.dims, u, v, Grid::Texels, |x, y| {
            self.pixels[y as usize * self.dims[0].get() as usize + x as usize]
        })
    }

    pub(crate) fn sample_with(&self, u: f64, v: f64, filter: Filter) -> Result<f32, Error> {
        match filter {
            Filter::Bilinear => self.sample(u, v),
            Filter::Nearest => Ok(self.pixels[nearest(self.dimensions(), u, v)?]),
            Filter::Bicubic => {
                bicubic(self.dimensions(), u, v, |i| [self.pixels[i]]).map(|[value]| value)
            }
        }
    }
}

/// Periodic reconstruction filter. All variants share the texel-center convention.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Filter {
    Bilinear,
    Nearest,
    Bicubic,
}

/// Row-major index of the closest wrapped texel center. Exact ties, common when tiling
/// or cropping, go right/down; the tolerance keeps rounding error from splitting them.
pub(crate) fn nearest([w, h]: [u32; 2], u: f64, v: f64) -> Result<usize, Error> {
    if !u.is_finite() || !v.is_finite() {
        return Err(Error::NonFinite);
    }
    let axis = |uv: f64, n: u32| {
        let i = (uv.rem_euclid(1.0) * f64::from(n) + 1e-9).floor() as i64;
        i.rem_euclid(i64::from(n)) as usize
    };
    Ok(axis(v, h) * w as usize + axis(u, w))
}

/// Separable Catmull-Rom (a = -0.5) over 4x4 wrapped texels. The result is unclamped
/// and can overshoot the source range.
pub(crate) fn bicubic<const N: usize>(
    [w, h]: [u32; 2],
    u: f64,
    v: f64,
    at: impl Fn(usize) -> [f32; N],
) -> Result<[f32; N], Error> {
    if !u.is_finite() || !v.is_finite() {
        return Err(Error::NonFinite);
    }
    let axis = |uv: f64, n: u32| {
        let p = uv.rem_euclid(1.0) * f64::from(n) - 0.5;
        let (i, t) = (p.floor() as i64, p - p.floor());
        let index: [usize; 4] =
            std::array::from_fn(|k| (i - 1 + k as i64).rem_euclid(i64::from(n)) as usize);
        let weight = [
            ((-0.5 * t + 1.0) * t - 0.5) * t,
            (1.5 * t - 2.5) * t * t + 1.0,
            ((-1.5 * t + 2.0) * t + 0.5) * t,
            (0.5 * t - 0.5) * t * t,
        ];
        (index, weight)
    };
    let (xs, wx) = axis(u, w);
    let (ys, wy) = axis(v, h);
    let mut sum = [0.0f64; N];
    for (y, wy) in ys.into_iter().zip(wy) {
        for (x, wx) in xs.into_iter().zip(wx) {
            for (total, value) in sum.iter_mut().zip(at(y * w as usize + x)) {
                *total += wy * wx * f64::from(value);
            }
        }
    }
    Ok(sum.map(|value| value as f32))
}

enum Grid {
    Texels,
    Lattice,
}

fn interpolate(
    dims: Size,
    u: f64,
    v: f64,
    grid: Grid,
    at: impl Fn(u32, u32) -> f32,
) -> Result<f32, Error> {
    if !u.is_finite() || !v.is_finite() {
        return Err(Error::NonFinite);
    }
    let axis = |uv: f64, n: NonZeroU32| {
        let offset = match grid {
            Grid::Texels => 0.5,
            Grid::Lattice => 0.0,
        };
        let p = uv.rem_euclid(1.0) * f64::from(n.get()) - offset;
        let i = p.floor() as i64;
        let t = p - p.floor();
        let weight = if matches!(grid, Grid::Lattice) {
            t * t * (3.0 - 2.0 * t)
        } else {
            t
        };
        (wrap_texel(i, n), wrap_texel(i + 1, n), weight)
    };
    let (x0, x1, tx) = axis(u, dims[0]);
    let (y0, y1, ty) = axis(v, dims[1]);
    let row = |y| f64::from(at(x0, y)) * (1.0 - tx) + f64::from(at(x1, y)) * tx;
    Ok((row(y0) * (1.0 - ty) + row(y1) * ty) as f32)
}

/// Periodic value noise with integer lattice periods per UV tile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Noise {
    seed: u64,
    periods: Size,
}
impl Noise {
    pub fn new(seed: u64, periods: [u32; 2]) -> Result<Self, Error> {
        Ok(Self {
            seed,
            periods: size(periods).ok_or(Error::InvalidPeriod)?,
        })
    }
    pub fn sample(&self, u: f64, v: f64) -> Result<f32, Error> {
        interpolate(self.periods, u, v, Grid::Lattice, |x, y| {
            // SplitMix64 finalizer on a seeded, packed lattice coordinate.
            random(self.seed, (u64::from(y) << 32) | u64::from(x))
        })
    }
}
pub(crate) fn random(seed: u64, key: u64) -> f32 {
    let mut z = key.wrapping_add(seed.wrapping_mul(0x9e3779b97f4a7c15));
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    ((z ^ (z >> 31)) >> 40) as f32 / 16777216.0
}
impl Noise {
    pub fn render(&self, width: u32, height: u32) -> Result<Field, Error> {
        Field::parallel(width, height, |i| {
            let x = i % width as usize;
            let y = i / width as usize;
            self.sample(
                (x as f64 + 0.5) / f64::from(width),
                (y as f64 + 0.5) / f64::from(height),
            )
            .expect("finite texel centers")
        })
    }
}
