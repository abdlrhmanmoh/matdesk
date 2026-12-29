//! Ordered UV stamps. Only destination addresses wrap; each source is a finite patch.
use crate::{
    Error, Field, Node, Run,
    field::{Pixels, random},
    pbr::Value,
};

#[derive(Debug)]
pub(crate) struct Stamp {
    center: [f64; 2],
    side: f64,
    sin: f64,
    cos: f64,
    choice: f64,
}

impl Node {
    pub(crate) fn scatter(&self, w: u32, h: u32, run: &Run) -> Result<Value, Error> {
        match self {
            Self::ScatterLayout {
                seed,
                count,
                min,
                max,
                degrees,
                density,
            } => {
                if w == 0 || h == 0 {
                    return Err(Error::InvalidExtent);
                }
                let density = density.as_ref().map(|k| run.get(k).unwrap());
                let mut stamps = Vec::new();
                for i in 0..*count {
                    // Independent lanes keep surviving candidates fixed under thinning.
                    let draw = |lane: u64| random(*seed, u64::from(i) * 8 + lane) as f64;
                    let center = [draw(0), draw(1)];
                    if let Some(d) = density
                        && draw(2) >= d.sample(center[0], center[1])?.clamp(0., 1.) as f64
                    {
                        continue;
                    }
                    let side = *min as f64 + (*max as f64 - *min as f64) * draw(3);
                    let (sin, cos) = (*degrees as f64 * draw(4)).to_radians().sin_cos();
                    stamps.push(Stamp {
                        center,
                        side,
                        sin,
                        cos,
                        choice: draw(5),
                    });
                }
                Ok(Value::Layout([w, h], stamps))
            }
            Self::CurveLayout {
                path,
                seed,
                count,
                min,
                max,
                align,
            } => {
                let path = run.path(path);
                let stamps = (0..*count)
                    .map(|i| {
                        // Same size and choice lanes as scatter_layout.
                        let draw = |lane: u64| random(*seed, u64::from(i) * 8 + lane) as f64;
                        let fraction = match (path.closed, *count) {
                            (true, n) => f64::from(i) / f64::from(n),
                            (false, 1) => 0.5,
                            (false, n) => f64::from(i) / f64::from(n - 1),
                        };
                        let (center, tangent) = path.at(fraction);
                        let [cos, sin] = if *align == 1 { tangent } else { [1., 0.] };
                        Stamp {
                            center,
                            side: *min as f64 + (*max as f64 - *min as f64) * draw(3),
                            sin,
                            cos,
                            choice: draw(5),
                        }
                    })
                    .collect();
                Ok(Value::Layout([w, h], stamps))
            }
            Self::Splatter {
                layout,
                background,
                patterns,
            } => {
                let Value::Layout(_, stamps) = run.fields[layout.as_str()].as_ref() else {
                    unreachable!()
                };
                let gray = |name: &str| run.get(name).unwrap().pixels();
                if let Some(field) = run.get(background) {
                    let sources: Vec<_> = patterns
                        .iter()
                        .map(|(p, m)| (gray(p), m.as_deref().map(gray)))
                        .collect();
                    let mut output = field.pixels().to_vec();
                    raster([w, h], stamps, &sources, &mut output, |x| [x], |[x]| x);
                    Ok(Value::Gray(Field::new(w, h, output)?))
                } else {
                    let color = |name: &str| run.color(name).unwrap().pixels();
                    let sources: Vec<_> = patterns
                        .iter()
                        .map(|(p, m)| (color(p), m.as_deref().map(gray)))
                        .collect();
                    let mut output = run.color(background).unwrap().clone();
                    raster([w, h], stamps, &sources, output.pixels_mut(), |c| c, |c| c);
                    Ok(Value::Color(output))
                }
            }
            _ => unreachable!(),
        }
    }
}

// Bilinear taps with clamp-to-edge addressing, shared by coverage and data.
fn axis(uv: f64, n: u32) -> (usize, usize, f64) {
    let p = (uv * n as f64 - 0.5).clamp(0., (n - 1) as f64);
    let a = p as usize;
    (a, (a + 1).min(n as usize - 1), p - a as f64)
}
fn mix(a: f64, b: f64, t: f64) -> f64 {
    a * (1. - t) + b * t
}

type Source<'a, T> = (Pixels<'a, T>, Option<Pixels<'a, f32>>);
fn raster<T: Copy, const N: usize>(
    [w, h]: [u32; 2],
    stamps: &[Stamp],
    sources: &[Source<T>],
    output: &mut [T],
    split: impl Fn(T) -> [f32; N],
    join: impl Fn([f32; N]) -> T,
) {
    let stride = w as usize;
    for stamp in stamps {
        let Stamp {
            center: [cx, cy],
            side,
            sin,
            cos,
            choice,
        } = *stamp;
        let (pattern, mask) = sources[(choice * sources.len() as f64) as usize];
        // Walk the unwrapped rotated square's bounding box once, including corners.
        let r = 0.5 * side * (sin.abs() + cos.abs());
        let bounds = |c: f64, n: u32| {
            ((c - r) * n as f64).floor() as i64..((c + r) * n as f64).ceil() as i64
        };
        for y in bounds(cy, h) {
            let dy = (y as f64 + 0.5) / h as f64 - cy;
            let row = y.rem_euclid(h as i64) as usize * stride;
            for x in bounds(cx, w) {
                let dx = (x as f64 + 0.5) / w as f64 - cx;
                let u = (dx * cos + dy * sin) / side + 0.5;
                let v = (dy * cos - dx * sin) / side + 0.5;
                if !(0.0..1.).contains(&u) || !(0.0..1.).contains(&v) {
                    continue;
                }
                let (l, r, tx) = axis(u, w);
                let (t, b, ty) = axis(v, h);
                let taps = [
                    t * stride + l,
                    t * stride + r,
                    b * stride + l,
                    b * stride + r,
                ];
                let blend = |[lt, rt, lb, rb]: [f32; 4]| {
                    let [lt, rt, lb, rb] = [lt, rt, lb, rb].map(f64::from);
                    mix(mix(lt, rt, tx), mix(lb, rb, tx), ty)
                };
                let alpha = mask.map_or(1., |m| blend(taps.map(|i| m[i])).clamp(0., 1.));
                if alpha == 0. {
                    continue;
                }
                let out = &mut output[row + x.rem_euclid(w as i64) as usize];
                let below = split(*out);
                let above = taps.map(|i| split(pattern[i]));
                *out = join(std::array::from_fn(|j| {
                    mix(below[j] as f64, blend(above.map(|p| p[j])), alpha) as f32
                }));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corner(choice: f64) -> Stamp {
        Stamp {
            center: [0., 0.],
            side: 0.5,
            sin: 0.,
            cos: 1.,
            choice,
        }
    }
    #[test]
    fn wrapped_corner_matches_unwrapped_source_on_rectangular_domain() {
        let source: Vec<_> = (0..128).map(|i| i as f32).collect();
        let mut out = [-1.; 128];
        let source = Pixels::new(&source, 128);
        raster(
            [16, 8],
            &[corner(0.)],
            &[(source, None)],
            &mut out,
            |x| [x],
            |[x]| x,
        );
        for y in 0..8 {
            for x in 0..16 {
                let dx = (x + 8) % 16;
                let dy = (y + 4) % 8;
                let expected = if (4..12).contains(&dx) && (2..6).contains(&dy) {
                    ((dy - 2) * 32 + (dx - 4) * 2) as f32 + 8.5
                } else {
                    -1.
                };
                assert_eq!(out[y * 16 + x], expected);
            }
        }
    }
    #[test]
    fn later_variants_composite_over_earlier_ones_once() {
        let uniform = |x| Pixels::new(x, 16);
        let sources: [Source<f32>; 2] = [
            (uniform(&[1.]), Some(uniform(&[0.5]))),
            (uniform(&[0.; 16]), Some(uniform(&[0.25; 16]))),
        ];
        let mut out = [0.; 16];
        let stamps = [corner(0.), corner(0.9)];
        raster([4, 4], &stamps, &sources, &mut out, |x| [x], |[x]| x);
        for i in [0, 3, 12, 15] {
            assert_eq!(out[i], 0.375);
        }
        assert_eq!(out[5], 0.);
    }
}
