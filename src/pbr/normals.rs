use crate::mathlib::Math as _;
use crate::{Error, Field, RgbField, stone::neighbors};

fn unit(v: [f64; 3]) -> [f32; 3] {
    let [x, y, z] = v;
    let len = (x * x + y * y + z * z).sqrt();
    if len == 0. {
        [0., 0., 1.]
    } else {
        v.map(|x| (x / len) as f32)
    }
}

pub(crate) fn mix(a: [f32; 3], b: [f32; 3], mask: f32) -> [f32; 3] {
    if mask <= 0. || a == b {
        return a;
    }
    if mask >= 1. {
        return b;
    }
    let t = f64::from(mask);
    unit(std::array::from_fn(|i| {
        (1. - t) * f64::from(a[i]) + t * f64::from(b[i])
    }))
}

pub(crate) fn encode([x, y, z]: [f32; 3], flip: bool) -> [f32; 3] {
    [x, if flip { -y } else { y }, z].map(|v| v * 0.5 + 0.5)
}

pub(crate) fn decode(rgb: [f32; 3], flip: bool) -> [f32; 3] {
    let [x, y, z] = rgb.map(|v| 2. * f64::from(v.clamp(0., 1.)) - 1.);
    unit([x, if flip { -y } else { y }, z])
}

/// Rotate in the plane spanned by +Z and the base. The perpendicular
/// horizontal component is fixed. Avoid dividing by 1+z near the south pole.
pub(crate) fn combine(base: [f32; 3], detail: [f32; 3]) -> [f32; 3] {
    let [x, y, z] = base.map(f64::from);
    let [a, b, c] = detail.map(f64::from);
    let radius = x.m_hypot(y);
    if radius == 0. {
        // At -Z choose the half-turn about +X.
        return if z < 0. {
            [detail[0], -detail[1], -detail[2]]
        } else {
            detail
        };
    }
    let (u, v) = (x / radius, y / radius);
    let parallel = a * u + b * v;
    let delta = (z - 1.) * parallel + radius * c;
    unit([a + u * delta, b + v * delta, z * c - radius * parallel])
}

pub(super) fn sobel(height: &Field, scale: f32, aspect: f64) -> Result<RgbField, Error> {
    let [w, h] = height.dimensions();
    let p = height.pixels();
    let at = |i| f64::from(p[i]);
    RgbField::parallel(w, h, |i| {
        let around = |j| neighbors(j, w as usize, p.len());
        let [l, r, t, b] = around(i);
        let [tl, tr, _, _] = around(t);
        let [bl, br, _, _] = around(b);
        let dx = (at(tl) - at(tr)) + 2. * (at(l) - at(r)) + (at(bl) - at(br));
        let dy = (at(bl) - at(tl)) + 2. * (at(b) - at(t)) + (at(br) - at(tr));
        let k = f64::from(scale) / 8.;
        unit([dx * f64::from(w) * k / aspect, dy * f64::from(h) * k, 1.])
    })
}
