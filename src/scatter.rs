//! Ordered UV stamps. Only destination addresses wrap; each source is a finite patch.
use crate::{Error, Field, Node, Run, field::random, pbr::Value};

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
                let samples = |name: &str| match run.fields[name].as_ref() {
                    Value::Gray(f) => f.pixels(),
                    Value::Color(f) => f.pixels().as_flattened(),
                    _ => unreachable!(),
                };
                let sources: Vec<_> = patterns
                    .iter()
                    .map(|(p, m)| (samples(p), m.as_deref().map(samples)))
                    .collect();
                if let Some(field) = run.get(background) {
                    let mut output = field.pixels().to_vec();
                    raster::<1>([w, h], stamps, &sources, &mut output);
                    Ok(Value::Gray(Field::new(w, h, output)?))
                } else {
                    let mut output = run.color(background).unwrap().clone();
                    raster::<3>(
                        [w, h],
                        stamps,
                        &sources,
                        output.pixels_mut().as_flattened_mut(),
                    );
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

type Source<'a> = (&'a [f32], Option<&'a [f32]>);
fn raster<const N: usize>(
    [w, h]: [u32; 2],
    stamps: &[Stamp],
    sources: &[Source],
    output: &mut [f32],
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
                let sample = |data: &[f32], channels: usize, j: usize| {
                    let at = |x: usize, y: usize| data[(y * stride + x) * channels + j] as f64;
                    mix(mix(at(l, t), at(r, t), tx), mix(at(l, b), at(r, b), tx), ty)
                };
                let alpha = mask.map_or(1., |m| sample(m, 1, 0).clamp(0., 1.));
                if alpha == 0. {
                    continue;
                }
                let i = (row + x.rem_euclid(w as i64) as usize) * N;
                for j in 0..N {
                    output[i + j] = mix(output[i + j] as f64, sample(pattern, N, j), alpha) as f32;
                }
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
        raster::<1>([16, 8], &[corner(0.)], &[(&source, None)], &mut out);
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
        let sources: [Source; 2] = [
            (&[1.; 16], Some(&[0.5; 16])),
            (&[0.; 16], Some(&[0.25; 16])),
        ];
        let mut out = [0.; 16];
        raster::<1>([4, 4], &[corner(0.), corner(0.9)], &sources, &mut out);
        for i in [0, 3, 12, 15] {
            assert_eq!(out[i], 0.375);
        }
        assert_eq!(out[5], 0.);
    }
}
