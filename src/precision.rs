//! Bit depth of a step, as an option that every call takes. Steps hand on 32-bit floats
//! unless asked otherwise. This is the only place that rounds them.
use crate::{Error, Field, Kind, Pixels, RgbField, linear_to_srgb, pbr::Value, srgb_to_linear};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Depth {
    /// 256 levels from 0 to 1.
    Eight,
    /// 65,536 levels from 0 to 1.
    Sixteen,
    /// Floats without limits, as every step works by default.
    Full,
}
impl Depth {
    pub fn new(bits: u64) -> Option<Self> {
        match bits {
            8 => Some(Self::Eight),
            16 => Some(Self::Sixteen),
            32 => Some(Self::Full),
            _ => None,
        }
    }
    pub fn bits(self) -> u32 {
        match self {
            Self::Eight => 8,
            Self::Sixteen => 16,
            Self::Full => 32,
        }
    }
    /// The nearest depth that a PNG file has.
    pub fn in_file(self) -> Self {
        self.min(Self::Sixteen)
    }
    /// Highest level of an integer depth.
    fn top(self) -> f32 {
        match self {
            Self::Eight => 255.,
            _ => 65535.,
        }
    }
    /// Level of `x`, exactly as a file of this depth stores it.
    pub(crate) fn level(self, x: f32) -> u16 {
        (x.clamp(0., 1.) * self.top()).round() as u16
    }
    fn round(self, x: f32) -> f32 {
        f32::from(self.level(x)) / self.top()
    }
}

/// Kinds that hold numbers per texel and so have a depth.
pub(crate) fn applies(kind: Kind) -> bool {
    matches!(kind, Kind::Gray | Kind::Color | Kind::Normal)
}

/// The value as it comes back from a file of that depth: colors through the sRGB curve,
/// packed `data` as is, normals mapped to 0..1 and made unit length again.
pub(crate) fn round(value: &Value, depth: Depth, data: bool) -> Result<Value, Error> {
    let triples = |f: &RgbField, at: &(dyn Fn([f32; 3]) -> [f32; 3] + Sync)| {
        let [w, h] = f.dimensions();
        RgbField::pointwise(w, h, [f.pixels()], [], |[p], []| at(p))
    };
    Ok(match value {
        Value::Gray(f) => {
            let [w, h] = f.dimensions();
            Value::Gray(Field::pointwise(w, h, [f.pixels()], |[x]| depth.round(x))?)
        }
        Value::Color(f) if data => Value::Color(triples(f, &|p| p.map(|x| depth.round(x)))?),
        Value::Color(f) => Value::Color(triples(f, &|p| {
            p.map(|x| srgb_to_linear(depth.round(linear_to_srgb(x))))
        })?),
        Value::Normal(f) => Value::Normal(triples(f, &|p| {
            crate::pbr::decode_normal(p.map(|x| depth.round(0.5 + 0.5 * x)))
        })?),
        _ => unreachable!("kind checked on insert"),
    })
}

/// Share of samples that an integer depth cuts off.
pub(crate) fn outside(value: &Value) -> f64 {
    fn share<T: Copy>(pixels: Pixels<T>, out: impl Fn(T) -> bool) -> f64 {
        let n = pixels.iter().filter(|x| out(**x)).count();
        n as f64 / pixels.iter().len().max(1) as f64
    }
    let out = |x: f32| !(-0.002..=1.002).contains(&x);
    match value {
        Value::Gray(f) => share(f.pixels(), out),
        Value::Color(f) => share(f.pixels(), |p| p.into_iter().any(out)),
        _ => 0.,
    }
}
