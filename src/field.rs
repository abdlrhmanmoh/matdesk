use crate::{Error, wrap_texel};
use std::{borrow::Cow, num::NonZeroU32};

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

/// Read-only row-major texels. A uniform plane keeps a single value, so there is no
/// general `&[T]`: index, iterate, or copy with `to_vec`. Indexing past the end panics
/// unless the plane is uniform; use `get` for a checked read.
#[derive(Clone, Copy)]
pub struct Pixels<'a, T> {
    data: &'a [T],
    /// Zero for uniform planes, so every index reads the one stored value.
    mask: usize,
    len: usize,
}

impl<'a, T: Copy> Pixels<'a, T> {
    /// `data` holds either every texel or one value for all of them.
    pub(crate) fn new(data: &'a [T], len: usize) -> Self {
        debug_assert!(data.len() == len || data.len() == 1);
        Self {
            data,
            mask: if data.len() == 1 { 0 } else { usize::MAX },
            len,
        }
    }
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    /// The value shared by every texel, if the plane is stored that way.
    pub fn uniform(&self) -> Option<T> {
        (self.mask == 0).then(|| self.data[0])
    }
    pub fn get(&self, i: usize) -> Option<&'a T> {
        (i < self.len).then(|| &self.data[i & self.mask])
    }
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &'a T> + DoubleEndedIterator + use<'a, T> {
        let Self { data, mask, len } = *self;
        (0..len).map(move |i| &data[i & mask])
    }
    pub fn to_vec(&self) -> Vec<T> {
        self.to_slice().into_owned()
    }
    fn repeat(self, n: usize) -> Vec<T> {
        self.uniform().map_or(vec![], |value| vec![value; n])
    }
    fn block<'b>(self, start: usize, n: usize, repeat: &'b [T]) -> &'b [T]
    where
        'a: 'b,
    {
        if self.mask == 0 {
            &repeat[..n]
        } else {
            &self.data[start..start + n]
        }
    }
    /// Contiguous rows, allocating only for uniform planes.
    pub(crate) fn to_slice(self) -> Cow<'a, [T]> {
        match self.uniform() {
            Some(value) => Cow::Owned(vec![value; self.len]),
            None => Cow::Borrowed(self.data),
        }
    }
}

impl<T> std::ops::Index<usize> for Pixels<'_, T> {
    type Output = T;
    #[inline]
    fn index(&self, i: usize) -> &T {
        debug_assert!(i < self.len);
        &self.data[i & self.mask]
    }
}

impl<T: Copy + std::fmt::Debug> std::fmt::Debug for Pixels<'_, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<T: Copy + PartialEq> PartialEq for Pixels<'_, T> {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.iter().eq(other.iter())
    }
}
impl<T: Copy + PartialEq, S: AsRef<[T]>> PartialEq<S> for Pixels<'_, T> {
    fn eq(&self, other: &S) -> bool {
        self.len == other.as_ref().len() && self.iter().eq(other.as_ref())
    }
}

/// Fill one plane from the same texel of every input. Inputs are read as plain blocks,
/// repeating uniform values, so mixing the two costs nothing per texel.
pub(crate) fn pointwise<
    A: Copy + Sync,
    B: Copy + Sync,
    T: Copy + Default + Send,
    const M: usize,
    const N: usize,
>(
    len: usize,
    a: [Pixels<A>; M],
    b: [Pixels<B>; N],
    finite: impl Fn(&T) -> bool + Sync,
    at: impl Fn([A; M], [B; N]) -> T + Sync,
) -> Result<Vec<T>, Error> {
    /// Spawning workers costs more than serial arithmetic below this size.
    const PARALLEL_MIN: usize = 512 * 512;
    if len >= PARALLEL_MIN && crate::parallel::workers() > 1 {
        pointwise_parallel(len, a, b, finite, at)
    } else {
        pointwise_serial(len, a, b, finite, at)
    }
}

fn pointwise_serial<A: Copy, B: Copy, T, const M: usize, const N: usize>(
    len: usize,
    a: [Pixels<A>; M],
    b: [Pixels<B>; N],
    finite: impl Fn(&T) -> bool,
    at: impl Fn([A; M], [B; N]) -> T,
) -> Result<Vec<T>, Error> {
    const BLOCK: usize = 1024;
    let mut out = Vec::new();
    out.try_reserve_exact(len)
        .map_err(|_| Error::InvalidExtent)?;
    let repeat_a = a.map(|p| p.repeat(BLOCK.min(len)));
    let repeat_b = b.map(|p| p.repeat(BLOCK.min(len)));
    for start in (0..len).step_by(BLOCK) {
        let n = BLOCK.min(len - start);
        let a: [&[A]; M] = std::array::from_fn(|k| a[k].block(start, n, &repeat_a[k]));
        let b: [&[B]; N] = std::array::from_fn(|k| b[k].block(start, n, &repeat_b[k]));
        out.extend((0..n).map(|i| at(a.map(|x| x[i]), b.map(|x| x[i]))));
        if !out[start..].iter().all(&finite) {
            return Err(Error::NonFinite);
        }
    }
    Ok(out)
}

fn pointwise_parallel<
    A: Copy + Sync,
    B: Copy + Sync,
    T: Copy + Default + Send,
    const M: usize,
    const N: usize,
>(
    len: usize,
    a: [Pixels<A>; M],
    b: [Pixels<B>; N],
    finite: impl Fn(&T) -> bool + Sync,
    at: impl Fn([A; M], [B; N]) -> T + Sync,
) -> Result<Vec<T>, Error> {
    const BLOCK: usize = 1024;
    let mut out = Vec::new();
    out.try_reserve_exact(len)
        .map_err(|_| Error::InvalidExtent)?;
    out.resize(len, T::default());
    let repeat_a = a.map(|p| p.repeat(BLOCK.min(len)));
    let repeat_b = b.map(|p| p.repeat(BLOCK.min(len)));
    crate::parallel::rows(&mut out, 1, 1, |start, chunk| {
        for offset in (0..chunk.len()).step_by(BLOCK) {
            let n = BLOCK.min(chunk.len() - offset);
            let base = start + offset;
            let a: [&[A]; M] = std::array::from_fn(|k| a[k].block(base, n, &repeat_a[k]));
            let b: [&[B]; N] = std::array::from_fn(|k| b[k].block(base, n, &repeat_b[k]));
            for i in 0..n {
                chunk[offset + i] = at(a.map(|x| x[i]), b.map(|x| x[i]));
            }
            if !chunk[offset..offset + n].iter().all(&finite) {
                return Err(Error::NonFinite);
            }
        }
        Ok(())
    })?;
    Ok(out)
}

/// Finite row-major grayscale values; not restricted to [0, 1].
#[derive(Debug, Clone)]
pub struct Field {
    dims: Size,
    /// One value stands for a uniform field.
    data: Vec<f32>,
}

impl PartialEq for Field {
    fn eq(&self, other: &Self) -> bool {
        self.dims == other.dims && self.pixels() == other.pixels()
    }
}

impl Field {
    /// Heap bytes actually held.
    pub(crate) fn buffer_bytes(&self) -> usize {
        self.data.capacity() * size_of::<f32>()
    }
    pub fn new(width: u32, height: u32, pixels: Vec<f32>) -> Result<Self, Error> {
        let (dims, len) = layout(width, height)?;
        if len != pixels.len() {
            return Err(Error::WrongLength);
        }
        if !pixels.iter().all(|x| x.is_finite()) {
            return Err(Error::NonFinite);
        }
        Ok(Self { dims, data: pixels })
    }
    /// The same value at every texel, without storing a plane.
    pub fn constant(width: u32, height: u32, value: f32) -> Result<Self, Error> {
        if !value.is_finite() {
            return Err(Error::NonFinite);
        }
        Ok(Self {
            dims: layout(width, height)?.0,
            data: vec![value],
        })
    }
    /// Finite values that a kernel has checked.
    pub(crate) fn finished(dims: [u32; 2], data: Vec<f32>) -> Self {
        let dims = size(dims).expect("nonempty domain");
        Self { dims, data }
    }
    /// Every texel, or one value for all of them.
    pub(crate) fn stored(&self) -> &[f32] {
        &self.data
    }
    pub fn dimensions(&self) -> [u32; 2] {
        self.dims.map(NonZeroU32::get)
    }
    pub fn pixels(&self) -> Pixels<'_, f32> {
        let [w, h] = self.dimensions();
        Pixels::new(&self.data, w as usize * h as usize)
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
        Ok(Self { dims, data: pixels })
    }

    /// `generate` for arithmetic on the same texel of each input.
    pub(crate) fn pointwise<const N: usize>(
        width: u32,
        height: u32,
        inputs: [Pixels<f32>; N],
        at: impl Fn([f32; N]) -> f32 + Sync,
    ) -> Result<Self, Error> {
        let (dims, len) = layout(width, height)?;
        let none: [Pixels<f32>; 0] = [];
        Ok(Self {
            dims,
            data: pointwise(len, inputs, none, |x: &f32| x.is_finite(), |x, []| at(x))?,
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
            data: crate::parallel::pixels(len, |x| x.is_finite(), pixel)?,
        })
    }

    /// Like `parallel`, with a memory for what neighbors share.
    pub(crate) fn scan<S>(
        width: u32,
        height: u32,
        memory: impl Fn() -> S + Sync,
        pixel: impl Fn(&mut S, usize) -> f32 + Sync,
    ) -> Result<Self, Error> {
        let (dims, len) = layout(width, height)?;
        Ok(Self {
            dims,
            data: crate::parallel::pixels_with(len, |x| x.is_finite(), memory, pixel)?,
        })
    }

    /// Periodic bilinear lookup. Texel (x,y) is centered at ((x+.5)/width,(y+.5)/height).
    pub fn sample(&self, u: f64, v: f64) -> Result<f32, Error> {
        let pixels = self.pixels();
        interpolate(self.dims, u, v, Grid::Texels, |x, y| {
            pixels[y as usize * self.dims[0].get() as usize + x as usize]
        })
    }

    pub(crate) fn sample_with(&self, u: f64, v: f64, filter: Filter) -> Result<f32, Error> {
        match filter {
            Filter::Bilinear => self.sample(u, v),
            Filter::Nearest => Ok(self.pixels()[nearest(self.dimensions(), u, v)?]),
            Filter::Bicubic => {
                let pixels = self.pixels();
                bicubic(self.dimensions(), u, v, |i| [pixels[i]]).map(|[value]| value)
            }
        }
    }
}

/// Periodic reconstruction filter. All variants share the texel-center convention.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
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

/// Weights of the four texels around a place that is `t` past the second.
pub(crate) fn catmull_rom(t: f64) -> [f64; 4] {
    [
        ((-0.5 * t + 1.0) * t - 0.5) * t,
        (1.5 * t - 2.5) * t * t + 1.0,
        ((-1.5 * t + 2.0) * t + 0.5) * t,
        (0.5 * t - 0.5) * t * t,
    ]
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
        (index, catmull_rom(t))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EngineConfig;

    #[test]
    fn parallel_pointwise_matches_serial_and_reports_non_finite() {
        let (width, height) = (512, 512);
        let field = Field::generate(width, height, |i| i as f32 * 0.25).unwrap();
        let run = |threads| {
            EngineConfig::new(threads)
                .run(|| Field::pointwise(width, height, [field.pixels()], |[a]| a * 2. + 1.))
                .unwrap()
        };
        let one = run(1);
        let many = run(4);
        assert_eq!(one, many);
        let bad = EngineConfig::new(4)
            .run(|| {
                Field::pointwise(width, height, [field.pixels()], |[a]| {
                    if a == 1234. { f32::NAN } else { a }
                })
            })
            .unwrap_err();
        assert_eq!(bad, Error::NonFinite);
    }
}
