//! Ordered UV stamps. Only destination addresses wrap; each source is a finite patch.
use crate::{
    Error, Field, Node, Regions, Run, StampBlend, StampFilter,
    field::{Filter, Pixels, catmull_rom, random},
    minify::{Patch, Source, axis},
    parallel,
    pbr::Value,
};

#[derive(Debug)]
pub(crate) struct Stamp {
    // Cell-space centers keep shared edges exact even on odd-size targets.
    center: [f64; 2],
    // UV-to-cell scale; legacy scatter and path stamps use the whole tile.
    cells: [u32; 2],
    side: f64,
    sin: f64,
    cos: f64,
    choice: f64,
    /// Candidate index. Thinning and a larger count leave it alone.
    id: u32,
}

impl Stamp {
    /// Brightness left to this stamp, on a lane of its own. The variant draw stands in for
    /// the layout seed.
    fn strength(&self, vary: f32) -> f64 {
        let lane = self.choice.to_bits() ^ 0x5374_616d_7056_6172;
        1. - f64::from(vary) * f64::from(random(lane, u64::from(self.id)))
    }
}

/// Keeps region identities apart from the draws a layout makes with the same seed.
const IDENTITY: u64 = 1 << 32;

impl Node {
    pub(crate) fn scatter(&self, w: u32, h: u32, run: &Run) -> Result<Value, Error> {
        match self {
            Self::PatternProcessor {
                input,
                counts,
                seed,
                program,
            } => {
                let field = run.get(input).unwrap();
                let [cols, rows] = *counts;
                let mut stamps = Vec::new();
                for i in 0..cols * rows {
                    let center = [f64::from(i % cols) + 0.5, f64::from(i / cols) + 0.5];
                    let uv = [center[0] / f64::from(cols), center[1] / f64::from(rows)];
                    let side = crate::processor::execute(
                        field,
                        uv,
                        *seed,
                        u64::from(i),
                        program,
                        Filter::Bilinear,
                    )?
                    .clamp(0., 1.);
                    if side > 0. {
                        stamps.push(Stamp {
                            center,
                            cells: *counts,
                            side: f64::from(side),
                            sin: 0.,
                            cos: 1.,
                            choice: f64::from(random(*seed, u64::from(i) * 64 + 32)),
                            id: i,
                        });
                    }
                }
                Ok(Value::Layout(stamps))
            }
            Self::GridLayout {
                counts,
                seed,
                stagger,
                jitter,
                scale,
                degrees,
                density,
                size_map,
                rotation_map,
            } => {
                if w == 0 || h == 0 {
                    return Err(Error::InvalidExtent);
                }
                let map = |name: &Option<String>| name.as_deref().map(|k| run.get(k).unwrap());
                let (density, size, rotation) = (map(density), map(size_map), map(rotation_map));
                let [cols, rows] = *counts;
                let mut stamps = Vec::new();
                for i in 0..cols * rows {
                    let draw = |lane: u64| f64::from(random(*seed, u64::from(i) * 8 + lane));
                    let row = i / cols;
                    let offset = f64::from(row % 2) * f64::from(*stagger);
                    let x =
                        f64::from(i % cols) + 0.5 + offset + f64::from(*jitter) * (draw(0) - 0.5);
                    let y = f64::from(row) + 0.5 + f64::from(*jitter) * (draw(1) - 0.5);
                    let center = [x.rem_euclid(f64::from(cols)), y];
                    let u = center[0] / f64::from(cols);
                    let v = center[1] / f64::from(rows);
                    let sample = |field: Option<&Field>| -> Result<f64, Error> {
                        match field {
                            Some(f) => Ok(f64::from(f.sample(u, v)?.clamp(0., 1.))),
                            None => Ok(1.),
                        }
                    };
                    if draw(2) >= sample(density)? {
                        continue;
                    }
                    let side = f64::from(*scale) * sample(size)?;
                    if side == 0. {
                        continue;
                    }
                    let angle = f64::from(*degrees) * sample(rotation)?;
                    let (sin, cos) = match angle {
                        0. | 360. => (0., 1.),
                        90. => (1., 0.),
                        180. => (0., -1.),
                        270. => (-1., 0.),
                        _ => angle.to_radians().sin_cos(),
                    };
                    stamps.push(Stamp {
                        center,
                        cells: *counts,
                        side,
                        sin,
                        cos,
                        choice: draw(5),
                        id: i,
                    });
                }
                Ok(Value::Layout(stamps))
            }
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
                        cells: [1, 1],
                        side,
                        sin,
                        cos,
                        choice: draw(5),
                        id: i,
                    });
                }
                Ok(Value::Layout(stamps))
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
                            cells: [1, 1],
                            side: *min as f64 + (*max as f64 - *min as f64) * draw(3),
                            sin,
                            cos,
                            choice: draw(5),
                            id: i,
                        }
                    })
                    .collect();
                Ok(Value::Layout(stamps))
            }
            Self::Splatter {
                layout,
                background,
                patterns,
                filter,
                blend,
                vary,
            } => {
                let style = (*filter, *blend, *vary);
                let stamps = run.layout(layout);
                let gray = |name: &str| run.get(name).unwrap().pixels();
                if let Some(field) = run.get(background) {
                    let sources: Vec<_> = patterns
                        .iter()
                        .map(|(p, m)| (gray(p), m.as_deref().map(gray)))
                        .collect();
                    let mut output = field.pixels().to_vec();
                    composite(
                        [w, h],
                        stamps,
                        &sources,
                        style,
                        &mut output,
                        |x| [x],
                        |[x]| x,
                    )?;
                    Ok(Value::Gray(Field::new(w, h, output)?))
                } else {
                    let color = |name: &str| run.color(name).unwrap().pixels();
                    let sources: Vec<_> = patterns
                        .iter()
                        .map(|(p, m)| (color(p), m.as_deref().map(gray)))
                        .collect();
                    let mut output = run.color(background).unwrap().clone();
                    let pixels = output.pixels_mut();
                    composite([w, h], stamps, &sources, style, pixels, |c| c, |c| c)?;
                    Ok(Value::Color(output))
                }
            }
            Self::StampTops {
                layout,
                patterns,
                filter,
                vary,
            } => {
                let stamps = run.layout(layout);
                let gray = |name: &str| run.get(name).unwrap().pixels();
                let sources: Vec<_> = patterns
                    .iter()
                    .map(|(p, m)| (gray(p), m.as_deref().map(gray)))
                    .collect();
                let size = (w as usize).saturating_mul(h as usize);
                let mut top = Vec::new();
                top.try_reserve_exact(size)
                    .map_err(|_| Error::InvalidExtent)?;
                top.resize(size, (0_u32, f32::NEG_INFINITY));
                let paint = |out: &mut (u32, f32), stamp: usize, [height]: [f64; 1], alpha| {
                    let height = (height / alpha * stamps[stamp].strength(*vary)) as f32;
                    if alpha > 0.5 && height >= out.1 {
                        *out = (stamp as u32 + 1, height);
                    }
                };
                raster([w, h], stamps, &sources, *filter, |x| [x], &mut top, paint)?;
                let top = top.into_iter().map(|(stamp, _)| stamp).collect();
                let key = |stamp: u32| IDENTITY | u64::from(stamps[stamp as usize - 1].id);
                Ok(Value::Region(Regions::label([w, h], top, key)))
            }
            Self::StampRegions {
                layout,
                masks,
                filter,
            } => {
                let stamps = run.layout(layout);
                // Masks can be constant, so nothing has allocated a plane of this size yet.
                let size = (w as usize).saturating_mul(h as usize);
                let mut top = Vec::new();
                top.try_reserve_exact(size)
                    .map_err(|_| Error::InvalidExtent)?;
                top.resize(size, 0);
                let nothing = Pixels::new(&[()], size);
                let sources: Vec<_> = masks
                    .iter()
                    .map(|m| (nothing, m.as_deref().map(|m| run.get(m).unwrap().pixels())))
                    .collect();
                let paint = |out: &mut u32, stamp, []: [f64; 0], alpha| {
                    if alpha > 0.5 {
                        *out = stamp as u32 + 1;
                    }
                };
                raster([w, h], stamps, &sources, *filter, |()| [], &mut top, paint)?;
                let key = |stamp: u32| IDENTITY | u64::from(stamps[stamp as usize - 1].id);
                Ok(Value::Region(Regions::label([w, h], top, key)))
            }
            _ => unreachable!(),
        }
    }
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a * (1. - t) + b * t
}

/// Combine each stamp with the ones before it.
fn composite<T: Copy + Send + Sync, const N: usize>(
    dims: [u32; 2],
    stamps: &[Stamp],
    sources: &[Source<T>],
    (filter, blend, vary): (StampFilter, StampBlend, f32),
    output: &mut [T],
    split: fn(T) -> [f32; N],
    join: fn([f32; N]) -> T,
) -> Result<(), Error> {
    let paint = |out: &mut T, stamp: usize, above: [f64; N], alpha: f64| {
        let below = split(*out).map(f64::from);
        let above = match vary {
            0. => above,
            vary => above.map(|x| x * stamps[stamp].strength(vary)),
        };
        *out = join(std::array::from_fn(|j| {
            (match blend {
                StampBlend::Over => below[j] * (1. - alpha) + above[j],
                StampBlend::Max => below[j] * (1. - alpha) + above[j].max(below[j] * alpha),
                StampBlend::Add => below[j] + above[j],
            }) as f32
        }));
    };
    raster(dims, stamps, sources, filter, split, output, paint)
}

/// How a stamp reads its variant: a prepared copy and tap offsets, or the plain source.
type Reading = Option<([u32; 2], Vec<[f64; 2]>)>;

/// Catmull-Rom weights of the texels around a place in a finite patch, repeating its edge.
fn sixteen(uv: [f64; 2], dims: [u32; 2]) -> [(usize, f64); 16] {
    let [(xs, wx), (ys, wy)] = [0, 1].map(|a: usize| {
        let p = uv[a] * f64::from(dims[a]) - 0.5;
        let last = f64::from(dims[a] - 1);
        let near: [usize; 4] =
            std::array::from_fn(|k| (p.floor() - 1. + k as f64).clamp(0., last) as usize);
        (near, catmull_rom(p - p.floor()))
    });
    std::array::from_fn(|k| {
        let (x, y) = (k % 4, k / 4);
        (ys[y] * dims[0] as usize + xs[x], wx[x] * wy[y])
    })
}

/// Call `paint` for every texel that a stamp covers, in stamp order, with the stamp, the
/// pattern times its mask, and the mask. Bands of rows are independent.
fn raster<T: Copy + Send + Sync, O: Send, const N: usize>(
    [w, h]: [u32; 2],
    stamps: &[Stamp],
    sources: &[Source<T>],
    filter: StampFilter,
    split: fn(T) -> [f32; N],
    output: &mut [O],
    paint: impl Fn(&mut O, usize, [f64; N], f64) + Sync,
) -> Result<(), Error> {
    /// Spawning workers costs more than stamping below this size.
    const GRAIN: usize = 64 * 1024;
    let stride = w as usize;
    let variant = |stamp: &Stamp| (stamp.choice * sources.len() as f64) as usize;
    let mut patches: Vec<_> = sources
        .iter()
        .map(|&source| Patch::new([w, h], source, split))
        .collect();
    let mut readings: Vec<Reading> = Vec::new();
    for stamp in stamps {
        if filter != StampFilter::Area {
            readings.push(None);
            continue;
        }
        let [nx, ny] = stamp.cells.map(f64::from);
        // Pattern UV passed per output texel, along x and along y.
        let along_x = [stamp.cos, stamp.sin].map(|k| k * nx / f64::from(w) / stamp.side);
        let along_y = [stamp.sin, stamp.cos].map(|k| k * ny / f64::from(h) / stamp.side);
        let step = [0, 1].map(|a: usize| along_x[a].hypot(along_y[a]));
        let spread = [step[0] * f64::from(w), step[1] * f64::from(h)];
        let (key, rest) = patches[variant(stamp)].prepare(spread)?;
        // Two taps a side cover what the copy leaves, in the stamp's own axes.
        let [u, v] = [0, 1].map(|a: usize| 0.25 * rest[a] * step[a]);
        let taps = if rest == [0.; 2] {
            vec![[0.; 2]]
        } else {
            vec![[-u, -v], [u, -v], [-u, v], [u, v]]
        };
        readings.push(Some((key, taps)));
    }
    let patches = &patches;
    parallel::rows(output, stride, GRAIN, |first, band| {
        let rows = first..first + band.len() / stride;
        for (index, (stamp, reading)) in stamps.iter().zip(&readings).enumerate() {
            let Stamp {
                center: [cx, cy],
                cells,
                side,
                sin,
                cos,
                ..
            } = *stamp;
            let variant = variant(stamp);
            let (pattern, mask) = sources[variant];
            // Rotate in cell space; a rectangular grid then stretches to tile UV.
            let [nx, ny] = cells.map(f64::from);
            let r = 0.5 * side * (sin.abs() + cos.abs());
            let bounds = |c: f64, n: u32, r: f64| {
                ((c - r) * n as f64).floor() as i64..((c + r) * n as f64).ceil() as i64
            };
            for y in bounds(cy / ny, h, r / ny) {
                let row = y.rem_euclid(h as i64) as usize;
                if !rows.contains(&row) {
                    continue;
                }
                let row = (row - rows.start) * stride;
                let dy = (y as f64 + 0.5) * ny / h as f64 - cy;
                for x in bounds(cx / nx, w, r / nx) {
                    let dx = (x as f64 + 0.5) * nx / w as f64 - cx;
                    let u = (dx * cos + dy * sin) / side + 0.5;
                    let v = (dy * cos - dx * sin) / side + 0.5;
                    if !(0.0..1.).contains(&u) || !(0.0..1.).contains(&v) {
                        continue;
                    }
                    let out = &mut band[row + x.rem_euclid(w as i64) as usize];
                    if let Some((key, taps)) = reading {
                        let (color, alpha) = patches[variant].sample(*key, [u, v], taps);
                        if alpha > 0. {
                            paint(out, index, color, alpha.min(1.));
                        }
                        continue;
                    }
                    if filter == StampFilter::Nearest {
                        // Ties go right and down, as in the transforms.
                        let [x, y] = [(u, w), (v, h)].map(|(at, n)| {
                            ((at * f64::from(n) + 1e-9) as usize).min(n as usize - 1)
                        });
                        let i = y * stride + x;
                        let alpha = mask.map_or(1., |m| f64::from(m[i]).clamp(0., 1.));
                        if alpha > 0. {
                            let color = split(pattern[i]).map(|x| f64::from(x) * alpha);
                            paint(out, index, color, alpha);
                        }
                        continue;
                    }
                    if filter == StampFilter::Bicubic {
                        let taps = sixteen([u, v], [w, h]);
                        let alpha = mask.map_or(1., |m| {
                            let sum = taps.iter().map(|&(i, k)| k * f64::from(m[i]));
                            sum.sum::<f64>().clamp(0., 1.)
                        });
                        if alpha > 0. {
                            let mut color = [0.; N];
                            for &(i, k) in &taps {
                                for (sum, x) in color.iter_mut().zip(split(pattern[i])) {
                                    *sum += k * f64::from(x) * alpha;
                                }
                            }
                            paint(out, index, color, alpha);
                        }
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
                    let above = taps.map(|i| split(pattern[i]));
                    let color = std::array::from_fn(|j| blend(above.map(|p| p[j])) * alpha);
                    paint(out, index, color, alpha);
                }
            }
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corner(choice: f64) -> Stamp {
        Stamp {
            center: [0., 0.],
            cells: [1, 1],
            side: 0.5,
            sin: 0.,
            cos: 1.,
            choice,
            id: 0,
        }
    }
    #[test]
    fn wrapped_corner_matches_unwrapped_source_on_rectangular_domain() {
        let source: Vec<_> = (0..128).map(|i| i as f32).collect();
        let mut out = [-1.; 128];
        let source = Pixels::new(&source, 128);
        composite(
            [16, 8],
            &[corner(0.)],
            &[(source, None)],
            (StampFilter::Bilinear, StampBlend::Over, 0.),
            &mut out,
            |x| [x],
            |[x]| x,
        )
        .unwrap();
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
        let filter = (StampFilter::Bilinear, StampBlend::Over, 0.);
        composite(
            [4, 4],
            &stamps,
            &sources,
            filter,
            &mut out,
            |x| [x],
            |[x]| x,
        )
        .unwrap();
        for i in [0, 3, 12, 15] {
            assert_eq!(out[i], 0.375);
        }
        assert_eq!(out[5], 0.);
    }
}
