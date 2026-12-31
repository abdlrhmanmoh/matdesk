use crate::mathlib::Math as _;
use crate::{Error, Extremum, Field, field::Filter};

/// A symmetric line has period 180 degrees. Measure angle and distance in texels.
pub(super) fn line(
    src: &Field,
    radius: f32,
    degrees: f32,
    samples: u8,
    extrema: Option<Extremum>,
    filter: Filter,
) -> Result<Field, Error> {
    let [w, h] = src.dimensions();
    if radius == 0. {
        return Field::pointwise(w, h, [src.pixels()], |[a]| a);
    }
    let n = f64::from(samples);
    let step = f64::from(radius) * f64::from(w.min(h)) / n;
    let (dy, dx) = match degrees % 180. {
        0. => (0., step),
        90. => (step, 0.),
        angle => {
            let (s, c) = f64::from(angle).to_radians().m_sin_cos();
            (s * step, c * step)
        }
    };
    let center = src.pixels();
    Field::parallel(w, h, |i| {
        let x = (i % w as usize) as f64 + 0.5;
        let y = (i / w as usize) as f64 + 0.5;
        let mut acc = f64::from(center[i]);
        for j in 1..=samples {
            for t in [-f64::from(j), f64::from(j)] {
                let tap = src
                    .sample_with(
                        (x + t * dx) / f64::from(w),
                        (y + t * dy) / f64::from(h),
                        filter,
                    )
                    .expect("finite line tap");
                acc = match extrema {
                    Some(Extremum::Min) => acc.min(f64::from(tap)),
                    Some(Extremum::Max) => acc.max(f64::from(tap)),
                    None => acc + f64::from(tap),
                };
            }
        }
        if extrema.is_none() {
            acc /= 2. * n + 1.;
        }
        acc as f32
    })
}

/// Integrate the coordinates, not the image. Both velocities see the same point.
pub(super) fn flow(
    src: &Field,
    x: &Field,
    y: &Field,
    amount: f32,
    steps: u8,
    filter: Filter,
) -> Result<Field, Error> {
    let [w, h] = src.dimensions();
    if amount == 0. {
        return Field::pointwise(w, h, [src.pixels()], |[a]| a);
    }
    let dt = f64::from(amount) / f64::from(steps);
    let (xs, ys) = (x.pixels(), y.pixels());
    Field::parallel(w, h, |i| {
        let mut u = ((i % w as usize) as f64 + 0.5) / f64::from(w);
        let mut v = ((i / w as usize) as f64 + 0.5) / f64::from(h);
        let (mut dx, mut dy) = (xs[i], ys[i]);
        if dx == 0. && dy == 0. {
            return src.pixels()[i];
        }
        for _ in 1..steps {
            u = crate::turn(u + dt * f64::from(dx));
            v = crate::turn(v + dt * f64::from(dy));
            dx = x.sample(u, v).expect("finite flow position");
            dy = y.sample(u, v).expect("finite flow position");
        }
        src.sample_with(u + dt * f64::from(dx), v + dt * f64::from(dy), filter)
            .expect("finite source position")
    })
}
