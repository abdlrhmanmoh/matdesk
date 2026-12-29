//! Immutable, decoded bitmap sources. File I/O belongs to the caller.
use crate::{Error, Field, Kind, RgbField, field::Filter, pbr::Value, srgb_to_linear};
use std::{fmt, sync::Arc};

#[derive(PartialEq)]
enum Plane {
    Gray(Field),
    Color(RgbField),
}

/// A snapshot of unsigned samples with explicit reconstruction and transfer.
/// Constructors accept tightly packed row-major data, with no alpha channel.
#[derive(Clone)]
pub struct Bitmap {
    plane: Arc<Plane>,
    filter: Filter,
}

impl PartialEq for Bitmap {
    fn eq(&self, other: &Self) -> bool {
        self.filter == other.filter
            && (Arc::ptr_eq(&self.plane, &other.plane) || self.plane == other.plane)
    }
}

// Node debug text is used for hashing. Avoid formatting an entire raster;
// exact equality still compares all decoded samples on a collision.
impl fmt::Debug for Bitmap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bitmap")
            .field("kind", &self.kind())
            .field("size", &self.dimensions())
            .field("filter", &self.filter)
            .finish()
    }
}

impl Bitmap {
    pub fn gray8(w: u32, h: u32, data: &[u8], filter: Filter) -> Result<Self, Error> {
        Self::gray(w, h, data, filter, |v| f32::from(v) / 255.)
    }
    pub fn gray16(w: u32, h: u32, data: &[u16], filter: Filter) -> Result<Self, Error> {
        Self::gray(w, h, data, filter, |v| f32::from(v) / 65535.)
    }
    fn gray<T: Copy>(
        w: u32,
        h: u32,
        data: &[T],
        filter: Filter,
        decode: impl Fn(T) -> f32,
    ) -> Result<Self, Error> {
        if u64::from(w) * u64::from(h) != data.len() as u64 {
            return Err(Error::WrongLength);
        }
        let plane = Field::generate(w, h, |i| decode(data[i]))?;
        Ok(Self {
            plane: Arc::new(Plane::Gray(plane)),
            filter,
        })
    }
    /// Set `srgb` for pigment; leave it false for packed linear data.
    pub fn rgb8(w: u32, h: u32, data: &[u8], srgb: bool, filter: Filter) -> Result<Self, Error> {
        if (u64::from(w) * u64::from(h)).checked_mul(3) != Some(data.len() as u64) {
            return Err(Error::WrongLength);
        }
        let plane = RgbField::generate(w, h, |i| {
            std::array::from_fn(|j| {
                let x = f32::from(data[3 * i + j]) / 255.;
                if srgb { srgb_to_linear(x) } else { x }
            })
        })?;
        Ok(Self {
            plane: Arc::new(Plane::Color(plane)),
            filter,
        })
    }
    pub fn kind(&self) -> Kind {
        match self.plane.as_ref() {
            Plane::Gray(_) => Kind::Gray,
            Plane::Color(_) => Kind::Color,
        }
    }
    pub fn dimensions(&self) -> [u32; 2] {
        match self.plane.as_ref() {
            Plane::Gray(f) => f.dimensions(),
            Plane::Color(f) => f.dimensions(),
        }
    }
    pub(crate) fn render(&self, w: u32, h: u32) -> Result<Value, Error> {
        let aligned = self.dimensions() == [w, h];
        let uv = |i: usize| {
            (
                ((i % w as usize) as f64 + 0.5) / f64::from(w),
                ((i / w as usize) as f64 + 0.5) / f64::from(h),
            )
        };
        match self.plane.as_ref() {
            Plane::Gray(f) => Ok(Value::Gray(Field::parallel(w, h, |i| {
                if aligned {
                    return f.pixels()[i];
                }
                let (u, v) = uv(i);
                f.sample_with(u, v, self.filter)
                    .expect("finite texel centers")
            })?)),
            Plane::Color(f) => Ok(Value::Color(RgbField::parallel(w, h, |i| {
                if aligned {
                    return f.pixels()[i];
                }
                let (u, v) = uv(i);
                f.sample_with(u, v, self.filter)
                    .expect("finite texel centers")
            })?)),
        }
    }
}
