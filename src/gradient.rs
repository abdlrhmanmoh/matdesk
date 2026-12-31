//! Tileable gradient noise. Integer UV combinations preserve both tile periods.
use crate::mathlib::Math as _;
use crate::{Error, Field, field::random};
use std::sync::LazyLock;

static DIRECTIONS: LazyLock<[[f64; 2]; 32]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let (s, c) = (std::f64::consts::TAU * i as f64 / 32.).m_sin_cos();
        [c, s]
    })
});

#[inline(always)]
fn layer(seed: u64, [w, h]: [u32; 2], u: f64, v: f64) -> f64 {
    let x = u * w as f64;
    let y = v * h as f64;
    let (i, j) = (x.floor() as i64, y.floor() as i64);
    let (dx, dy) = (x - i as f64, y - j as f64);
    let dot = |a: i64, b: i64| {
        let col = crate::wrap(i + a, w as i64) as u64;
        let row = crate::wrap(j + b, h as i64) as u64;
        let [gx, gy] = DIRECTIONS[(random(seed, col << 32 | row) * 32.) as usize];
        gx * (dx - a as f64) + gy * (dy - b as f64)
    };
    let mix = |a: f64, b: f64, t: f64| a + (b - a) * t * t * t * (10. + t * (6. * t - 15.));
    mix(
        mix(dot(0, 0), dot(1, 0), dx),
        mix(dot(0, 1), dot(1, 1), dx),
        dy,
    )
}

pub(crate) fn render(
    w: u32,
    h: u32,
    seed: u64,
    periods: [u32; 2],
    octaves: u8,
) -> Result<Field, Error> {
    Field::parallel(w, h, |i| {
        let u = ((i % w as usize) as f64 + 0.5) / w as f64;
        let v = ((i / w as usize) as f64 + 0.5) / h as f64;
        let mut sum = 0.;
        for n in 0..octaves {
            let (x, y) = if n % 2 == 0 { (u, v) } else { (u + v, v - u) };
            sum += layer(seed.wrapping_add(n as u64), periods.map(|p| p << n), x, y)
                / (1u32 << n) as f64;
        }
        (0.5 + 0.65 * sum).clamp(0., 1.) as f32
    })
}

#[test]
fn periodic_on_both_axes() {
    for (x, y) in [(-0.01, 0.74), (0., 0.), (0.23, 0.999)] {
        let f = |u, v| layer(47, [17, 9], u, v);
        assert!((f(x, y) - f(x + 1., y)).abs() < 1e-12);
        assert!((f(x, y) - f(x, y - 1.)).abs() < 1e-12);
    }
}
