//! Ordered UV stamps. Only destination addresses wrap; each source is a finite patch.
use crate::mathlib::Math as _;
use crate::{
    Error, Field, Node, Regions, Run, StampBlend, StampFilter, StampValue,
    field::{Filter, Pixels, catmull_rom, random},
    minify::{Patch, Source, axis, taps},
    parallel,
    pbr::Value,
};
use std::collections::HashMap;

mod adjust;
mod packed;

#[derive(Debug, Clone)]
pub(crate) struct Stamp {
    // Cell-space centers keep shared edges exact even on odd-size targets.
    center: [f64; 2],
    // UV-to-cell scale; legacy scatter and path stamps use the whole tile.
    cells: [u32; 2],
    side: f64,
    /// Width and height as shares of the side.
    stretch: [f64; 2],
    /// Mirrored left to right and top to bottom.
    flip: [bool; 2],
    sin: f64,
    cos: f64,
    choice: f64,
    /// Factor on the values of the pattern.
    level: f64,
    /// Candidate index. Thinning and a larger count leave it alone.
    id: u32,
    /// Column and row, or place along a ring and ring.
    place: [u32; 2],
    /// How many columns, rows and candidates the layout has.
    series: [u32; 3],
    /// Moves count in cells of this many per tile, whatever `cells` says.
    unit: [u32; 2],
}

/// Sine and cosine, exact for quarter turns.
pub(crate) fn turn(degrees: f64) -> (f64, f64) {
    match degrees.rem_euclid(360.) {
        0. => (0., 1.),
        90. => (1., 0.),
        180. => (0., -1.),
        270. => (-1., 0.),
        angle => angle.to_radians().m_sin_cos(),
    }
}

impl Stamp {
    /// An upright stamp on the whole tile. Layouts fill in the rest.
    fn new(id: u32, center: [f64; 2], side: f64, series: [u32; 3]) -> Self {
        Self {
            center,
            cells: [1, 1],
            side,
            stretch: [1.; 2],
            flip: [false; 2],
            sin: 0.,
            cos: 1.,
            choice: 0.,
            level: 1.,
            id,
            place: [id, 0],
            series,
            unit: [1, 1],
        }
    }
    /// The same in a cell of a grid, with the center in cells.
    fn in_grid(id: u32, center: [f64; 2], side: f64, counts: [u32; 2]) -> Self {
        let [columns, rows] = counts;
        Self {
            cells: counts,
            unit: counts,
            place: [id % columns, id / columns],
            ..Self::new(id, center, side, [columns, rows, columns * rows])
        }
    }
    pub(crate) fn id(&self) -> u32 {
        self.id
    }
    /// Radians clockwise.
    pub(crate) fn angle(&self) -> f64 {
        self.sin.m_atan2(self.cos)
    }
    /// Middle and sides in tiles.
    pub(crate) fn footprint(&self) -> ([f64; 2], [f64; 2]) {
        let part = |values: [f64; 2]| [0, 1].map(|c| values[c] / f64::from(self.cells[c]));
        (part(self.center), part(self.stretch.map(|s| s * self.side)))
    }
    pub(crate) fn variant(&self, count: usize) -> usize {
        ((self.choice * count as f64) as usize).min(count - 1)
    }
    /// Brightness left to this stamp, on a lane of its own. The variant draw stands in for
    /// the layout seed.
    fn strength(&self, vary: f32) -> f64 {
        let lane = self.choice.to_bits() ^ 0x5374_616d_7056_6172;
        self.level * (1. - f64::from(vary) * f64::from(random(lane, u64::from(self.id))))
    }
}

/// Keeps region identities apart from the draws a layout makes with the same seed.
const IDENTITY: u64 = 1 << 32;
/// Key of the region that shows a stamp.
pub(crate) fn identity(id: u32) -> u64 {
    IDENTITY | u64::from(id)
}

/// A side from `min` to `max`. A graph that sets only the largest may go below the smallest.
fn between(min: f32, max: f32, share: f64) -> f64 {
    let [low, high] = [min.min(max), max].map(f64::from);
    low + (high - low) * share
}

/// Paint a number of each stamp on its piece.
pub(crate) fn read(stamps: &[Stamp], pieces: &Regions, what: StampValue) -> Result<Field, Error> {
    let keys = stamps.iter().map(|s| IDENTITY | u64::from(s.id));
    let known: HashMap<_, _> = keys.zip(adjust::value(stamps, what)).collect();
    pieces.paint_keys(|key| known.get(&key).copied().unwrap_or(0.))
}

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
                            choice: f64::from(random(*seed, u64::from(i) * 64 + 32)),
                            ..Stamp::in_grid(i, center, f64::from(side), *counts)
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
                    let (sin, cos) = turn(angle);
                    stamps.push(Stamp {
                        sin,
                        cos,
                        choice: draw(5),
                        ..Stamp::in_grid(i, center, side, *counts)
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
                    let side = between(*min, *max, draw(3));
                    let (sin, cos) = (*degrees as f64 * draw(4)).to_radians().m_sin_cos();
                    stamps.push(Stamp {
                        sin,
                        cos,
                        choice: draw(5),
                        ..Stamp::new(i, center, side, [*count, 1, *count])
                    });
                }
                Ok(Value::Layout(stamps))
            }
            Self::PackedLayout {
                seed,
                count,
                min,
                max,
                degrees,
                gap,
                small,
                tight,
                density,
                size_map,
            } => {
                if w == 0 || h == 0 {
                    return Err(Error::InvalidExtent);
                }
                let [density, size] =
                    [density, size_map].map(|key| key.as_ref().map(|k| run.get(k).unwrap()));
                let at = |map: Option<&Field>, [x, y]: [f64; 2]| match map {
                    None => Ok(1.),
                    Some(map) => Ok(f64::from(map.sample(x, y)?.clamp(0., 1.))),
                };
                let plan = packed::Plan {
                    seed: *seed,
                    count: *count,
                    min: *min,
                    max: *max,
                    degrees: *degrees,
                    gap: *gap,
                    small: *small,
                    tight: *tight,
                };
                Ok(Value::Layout(plan.stamps(|center| {
                    Ok([at(density, center)?, at(size, center)?])
                })?))
            }
            Self::CurveLayout {
                path,
                seed,
                count,
                min,
                max,
                align,
                along,
            } => {
                let path = run.path(path);
                let [from, to] = along.part.map(f64::from);
                let closed = path.closed && along.part == [0., 1.];
                let length = (to - from) * path.length();
                // Whole gaps: a loop closes evenly, and an open end leaves half the rest.
                let (count, start, gap) = if along.step > 0. {
                    let gaps = length / f64::from(along.step);
                    let most = f64::from(*count);
                    if path.returns() && along.part == [0., 1.] {
                        let n = gaps.round().clamp(1., most);
                        (n as u32, 0., 1. / n)
                    } else {
                        let n = (gaps + 1e-6).floor().min(most - 1.);
                        (n as u32 + 1, (1. - n / gaps).max(0.) / 2., 1. / gaps)
                    }
                } else {
                    (*count, 0., 0.)
                };
                let stamps = (0..count)
                    .map(|i| {
                        // Same size and choice lanes as scatter_layout.
                        let draw = |lane: u64| random(*seed, u64::from(i) * 8 + lane) as f64;
                        let share = match (closed, count) {
                            _ if along.step > 0. => (start + f64::from(i) * gap).min(1.),
                            (true, n) => f64::from(i) / f64::from(n),
                            (false, 1) => 0.5,
                            (false, n) => f64::from(i) / f64::from(n - 1),
                        };
                        let (mut center, tangent) = path.at(from + (to - from) * share);
                        let [mut cos, mut sin] = if *align == 1 { tangent } else { [1., 0.] };
                        let mut side = between(*min, *max, draw(3));
                        if along.scale != [1.; 2] {
                            let [a, b] = along.scale.map(f64::from);
                            side *= a + (b - a) * share;
                        }
                        if along.side != 0. || along.random_side != 0. {
                            let away = f64::from(along.side)
                                + f64::from(along.random_side) * (2. * draw(0) - 1.);
                            center[0] -= tangent[1] * away;
                            center[1] += tangent[0] * away;
                        }
                        if along.random_turn != 0. {
                            let (s, c) = turn(f64::from(along.random_turn) * (2. * draw(4) - 1.));
                            (cos, sin) = (cos * c - sin * s, cos * s + sin * c);
                        }
                        Stamp {
                            sin,
                            cos,
                            choice: draw(5),
                            ..Stamp::new(i, center, side, [count, 1, count])
                        }
                    })
                    .filter(|stamp| stamp.side > 0.)
                    .collect();
                Ok(Value::Layout(stamps))
            }
            Self::RingLayout {
                rings,
                count,
                size,
                radius: [inner, outer],
                even,
                stagger,
                spiral,
                twist,
                start,
                arc,
                upright,
                seed,
            } => {
                let reach = |ring: u32| {
                    let step = f64::from(ring) / f64::from((*rings).max(2) - 1);
                    match *rings {
                        1 => f64::from(*outer),
                        _ => mix(f64::from(*inner), f64::from(*outer), step),
                    }
                };
                // The outer ring holds `count`; the others less by their radius if asked.
                let held = |ring: u32| {
                    let fair = reach(ring) / f64::from(*outer).max(1e-9);
                    let n = f64::from(*count) * mix(1., fair, f64::from(*even));
                    (n.round() as u32).max(1)
                };
                let total = (0..*rings).map(held).sum();
                let mut stamps: Vec<Stamp> = Vec::new();
                for ring in 0..*rings {
                    let n = held(ring);
                    // A full ring closes on itself, an arc has a stamp at both ends.
                    let gaps = if *arc < 360. { (n - 1).max(1) } else { n };
                    let offset = f64::from(ring % 2) * f64::from(*stagger);
                    for k in 0..n {
                        let id = stamps.len() as u32;
                        let along = (f64::from(k) + offset) / f64::from(gaps);
                        let angle = f64::from(*start)
                            + f64::from(*arc) * along
                            + f64::from(*twist) * f64::from(ring) / f64::from(*rings);
                        // Zero is up and the angle grows clockwise.
                        let (sin, cos) = turn(angle);
                        // On a spiral every turn starts where the last one ended.
                        let wound =
                            (f64::from(ring) + f64::from(k) / f64::from(n)) / f64::from(*rings);
                        let wound = mix(f64::from(*inner), f64::from(*outer), wound);
                        let radius = mix(reach(ring), wound, f64::from(*spiral));
                        let center =
                            [0.5 + radius * sin, 0.5 - radius * cos].map(|x| x.rem_euclid(1.));
                        let (sin, cos) = if *upright { (0., 1.) } else { (sin, cos) };
                        stamps.push(Stamp {
                            sin,
                            cos,
                            choice: f64::from(random(*seed, u64::from(id) * 8 + 5)),
                            place: [k, ring],
                            series: [n, *rings, total],
                            ..Stamp::new(id, center, f64::from(*size), [1; 3])
                        });
                    }
                }
                Ok(Value::Layout(stamps))
            }
            Self::AdjustLayout {
                layout,
                map,
                slope,
                seed,
                change,
            } => {
                let map = map.as_ref().map(|k| run.get(k).unwrap());
                let slope = slope.as_ref().map(|k| run.get(k).unwrap());
                adjust::apply(run.layout(layout), change, *seed, map, slope).map(Value::Layout)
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
        let above = match (vary, stamps[stamp].level) {
            (0., 1.) => above,
            _ => above.map(|x| x * stamps[stamp].strength(vary)),
        };
        *out = join(std::array::from_fn(|j| {
            (match blend {
                StampBlend::Over => below[j] * (1. - alpha) + above[j],
                StampBlend::Max => below[j] * (1. - alpha) + above[j].max(below[j] * alpha),
                StampBlend::Add => below[j] + above[j],
                StampBlend::Min => below[j] * (1. - alpha) + above[j].min(below[j] * alpha),
                StampBlend::Subtract => below[j] - above[j],
            }) as f32
        }));
    };
    raster(dims, stamps, sources, filter, split, output, paint)
}

/// How a stamp reads its variant: a prepared copy and tap offsets, or the plain source.
type Reading = Option<([u32; 2], Vec<[f64; 2]>)>;

/// Stamps smaller than a texel, grown to one a side, with the share of each that is left.
fn seen([w, h]: [u32; 2], stamps: &[Stamp]) -> (Vec<Stamp>, Vec<f64>) {
    /// Texels a side. A little more than one, so that a middle always lies inside.
    const LEAST: f64 = 1.5;
    let grown = |stamp: &Stamp| {
        let [nx, ny] = stamp.cells.map(f64::from);
        let along = [
            (stamp.cos * f64::from(w) / nx).m_hypot(stamp.sin * f64::from(h) / ny),
            (stamp.sin * f64::from(w) / nx).m_hypot(stamp.cos * f64::from(h) / ny),
        ];
        let mut out = stamp.clone();
        let mut left = 1.;
        for a in 0..2 {
            let texels = along[a] * stamp.side * stamp.stretch[a];
            if texels > 0. && texels < LEAST {
                out.stretch[a] *= LEAST / texels;
                left *= texels / LEAST;
            }
        }
        (out, left)
    };
    stamps.iter().map(grown).unzip()
}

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
    let (grown, left) = match filter {
        StampFilter::Fine => seen([w, h], stamps),
        _ => (Vec::new(), Vec::new()),
    };
    let stamps = match filter {
        StampFilter::Fine => &grown,
        _ => stamps,
    };
    let variant = |stamp: &Stamp| {
        ((stamp.choice * sources.len() as f64) as usize).min(sources.len().saturating_sub(1))
    };
    let mut patches: Vec<_> = sources
        .iter()
        .map(|&source| Patch::new([w, h], source, split))
        .collect();
    let mut readings: Vec<Reading> = Vec::new();
    for stamp in stamps {
        if !matches!(filter, StampFilter::Area | StampFilter::Fine) {
            readings.push(None);
            continue;
        }
        let [nx, ny] = stamp.cells.map(f64::from);
        // Pattern UV passed per output texel, along x and along y.
        let along_x = [stamp.cos, stamp.sin].map(|k| k * nx / f64::from(w) / stamp.side);
        let along_y = [stamp.sin, stamp.cos].map(|k| k * ny / f64::from(h) / stamp.side);
        let step = [0, 1].map(|a: usize| along_x[a].m_hypot(along_y[a]) / stamp.stretch[a]);
        let spread = [step[0] * f64::from(w), step[1] * f64::from(h)];
        let (key, rest) = patches[variant(stamp)].prepare(spread)?;
        readings.push(Some((key, taps(rest, step))));
    }
    let patches = &patches;
    parallel::rows(output, stride, GRAIN, |first, band| {
        let rows = first..first + band.len() / stride;
        for (index, (stamp, reading)) in stamps.iter().zip(&readings).enumerate() {
            let Stamp {
                center: [cx, cy],
                cells,
                side,
                stretch: [sx, sy],
                flip: [flip_u, flip_v],
                sin,
                cos,
                ..
            } = *stamp;
            let variant = variant(stamp);
            let (pattern, mask) = sources[variant];
            // Rotate in cell space; a rectangular grid then stretches to tile UV.
            let [nx, ny] = cells.map(f64::from);
            let [rx, ry] = if sx == sy {
                [0.5 * side * sx * (sin.abs() + cos.abs()); 2]
            } else {
                [
                    sx * cos.abs() + sy * sin.abs(),
                    sx * sin.abs() + sy * cos.abs(),
                ]
                .map(|r| 0.5 * side * r)
            };
            let bounds = |c: f64, n: u32, r: f64| {
                ((c - r) * n as f64).floor() as i64..((c + r) * n as f64).ceil() as i64
            };
            for y in bounds(cy / ny, h, ry / ny) {
                let row = crate::wrap(y, h as i64) as usize;
                if !rows.contains(&row) {
                    continue;
                }
                let row = (row - rows.start) * stride;
                let dy = (y as f64 + 0.5) * ny / h as f64 - cy;
                for x in bounds(cx / nx, w, rx / nx) {
                    let dx = (x as f64 + 0.5) * nx / w as f64 - cx;
                    let u = (dx * cos + dy * sin) / side / sx + 0.5;
                    let v = (dy * cos - dx * sin) / side / sy + 0.5;
                    if !(0.0..1.).contains(&u) || !(0.0..1.).contains(&v) {
                        continue;
                    }
                    // Mirrored after the test, so that neighbors still share every edge.
                    let u = if flip_u { 1. - u } else { u };
                    let v = if flip_v { 1. - v } else { v };
                    let out = &mut band[row + crate::wrap(x, w as i64) as usize];
                    if let Some((key, taps)) = reading {
                        let (color, alpha) = patches[variant].sample(*key, [u, v], taps);
                        if alpha > 0. {
                            match left.get(index) {
                                Some(&k) => {
                                    paint(out, index, color.map(|x| x * k), (alpha * k).min(1.));
                                }
                                None => paint(out, index, color, alpha.min(1.)),
                            }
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
            choice,
            ..Stamp::new(0, [0., 0.], 0.5, [1; 3])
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
