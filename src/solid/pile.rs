//! Drops pieces one after the other and draws the pile from above.
use super::{
    PilePlan, Solid, Turn, V3, apply, around, dot,
    form::{Clip, Mesh, ceil, floor},
    parallel, then,
};
use crate::mathlib::Math as _;
use crate::{Error, Field, field::random, scatter::Stamp};
use std::f64::consts::TAU;

/// Cells per side of the grid on which pieces come to rest, whatever size is rendered, so
/// that a pile looks the same at every size.
pub(super) const SIDE: usize = 512;
/// Pieces whose rest shapes are made at a time.
const GROUP: usize = 512;
/// Texels between the points of a mesh.
const STEP: f64 = 1.4;
/// Cells between the points of a shape that comes to rest.
const REST: f64 = 2.5;
/// Most tiles that the pieces of one pile may cover together.
const COVER: f64 = 64.;
/// Most samples across a tile. Large pictures get fewer per texel.
const MOST_SAMPLES: usize = 6144;
/// Points that are held at a time.
const BATCH: f64 = 6e6;

/// What decides where pieces come to rest. It is worked out at one size, whatever size is
/// drawn: where one piece lies decides where the next ones do, so that the last bit of a
/// ground made for another size would end in another pile.
pub(super) struct Still<'a> {
    pub stamps: &'a [Stamp],
    pub solids: Vec<&'a Solid>,
    /// Nothing where the pile below has come to rest already.
    pub onto: Option<Onto<'a>>,
}

pub(super) enum Onto<'a> {
    Ground(&'a Field),
    Pile(&'a Pile),
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Piece {
    pub key: u64,
    pub variant: u32,
    pub layer: u32,
}
#[derive(Debug)]
pub(crate) struct Pile {
    /// Samples across and down, `samples` times as many as texels.
    pub(super) fine: [usize; 2],
    samples: usize,
    /// In tile widths, one for each sample like the next two.
    pub(super) height: Vec<f32>,
    /// 0 for the ground, else 1 more than the index of a piece.
    pub(super) labels: Vec<u32>,
    places: Vec<[u16; 3]>,
    pub(super) pieces: Vec<Piece>,
    pub(super) top: Vec<f32>,
    pub(super) layers: u32,
}

/// One sample of the picture from above.
pub(super) struct Sample<'a> {
    height: &'a mut f32,
    label: &'a mut u32,
    place: &'a mut [u16; 3],
}
impl Sample<'_> {
    fn takes(&self, z: f64) -> bool {
        // A flat sheet on flat ground is on top of it.
        z as f32 + 1e-6 >= *self.height
    }
    /// Show a piece that is not below what is there.
    pub(super) fn put(&mut self, z: f64, label: u32, place: [f64; 3]) {
        if self.takes(z) {
            *self.height = z as f32;
            *self.label = label;
            *self.place = place.map(|c| (c.clamp(0., 1.) * 65535.).round() as u16);
        }
    }
}

/// Where a piece lies, in tiles.
#[derive(Clone, Copy)]
struct Pose {
    center: [f64; 2],
    size: V3,
    turn: Turn,
    lift: f64,
    variant: usize,
    id: u32,
}
impl Pose {
    fn put(&self, p: V3) -> V3 {
        let [x, y, z] = apply(&self.turn, p);
        [
            self.center[0] + x * self.size[0],
            self.center[1] + y * self.size[1],
            self.lift + z * self.size[2],
        ]
    }
}

fn filled<T: Clone>(len: usize, value: T) -> Result<Vec<T>, Error> {
    let mut out = Vec::new();
    out.try_reserve_exact(len)
        .map_err(|_| Error::InvalidExtent)?;
    out.resize(len, value);
    Ok(out)
}

impl Pile {
    pub(crate) fn buffer_bytes(&self) -> usize {
        (self.height.capacity() + self.labels.capacity() + self.top.capacity()) * 4
            + self.places.capacity() * size_of::<[u16; 3]>()
            + self.pieces.capacity() * size_of::<Piece>()
    }
    pub(crate) fn count(&self) -> usize {
        self.pieces.len()
    }
    /// The height that a share of the tile lies below, and nearly the highest one. Both
    /// come from the grid on which pieces rest, so they are the same at every size.
    pub(super) fn levels(&self, share: f64) -> (f64, f64) {
        let mut heights = self.top.clone();
        let mut at = |share: f64| {
            let place = ((heights.len() - 1) as f64 * share).round() as usize;
            f64::from(*heights.select_nth_unstable_by(place, f32::total_cmp).1)
        };
        (at(share), at(0.999))
    }
    pub(super) fn place(&self, i: usize) -> [f32; 3] {
        self.places[i].map(|c| f32::from(c) / 65535.)
    }

    /// The ground, or an earlier pile, before anything falls on it.
    pub(super) fn over(
        dims: [u32; 2],
        onto: Onto,
        scale: f32,
        samples: u32,
    ) -> Result<Self, Error> {
        let [w, h] = dims.map(|n| n as usize);
        let most = (MOST_SAMPLES / w.max(h)).max(1);
        let below = match &onto {
            Onto::Pile(below) => below.samples,
            Onto::Ground(_) => 1,
        };
        let samples = (samples as usize).min(most).max(below);
        let fine = [w * samples, h * samples];
        let len = fine[0] * fine[1];
        // Every sample of the coarser picture stands for several.
        let spread = |step: usize| {
            move |i: usize| i / fine[0] / step * (fine[0] / step) + i % fine[0] / step
        };
        Ok(match onto {
            Onto::Pile(below) => {
                let from = spread(samples / below.samples);
                if !samples.is_multiple_of(below.samples) {
                    return Err(Error::InvalidParameter(
                        "samples must be a multiple of those of the pile below",
                    ));
                }
                Self {
                    fine,
                    samples,
                    height: (0..len).map(|i| below.height[from(i)]).collect(),
                    labels: (0..len).map(|i| below.labels[from(i)]).collect(),
                    places: (0..len).map(|i| below.places[from(i)]).collect(),
                    pieces: below.pieces.clone(),
                    top: below.top.clone(),
                    layers: below.layers + 1,
                }
            }
            Onto::Ground(ground) => {
                let from = spread(samples);
                let pixels = ground.pixels();
                Self {
                    fine,
                    samples,
                    height: (0..len).map(|i| pixels[from(i)] * scale).collect(),
                    labels: filled(len, 0)?,
                    places: filled(len, [0; 3])?,
                    pieces: Vec::new(),
                    top: raised(ground, scale),
                    layers: 0,
                }
            }
        })
    }
    /// Draw on bands of rows side by side.
    pub(super) fn paint(
        &mut self,
        run: impl Fn(usize, &mut [Sample]) -> Result<(), Error> + Sync,
    ) -> Result<(), Error> {
        let mut samples: Vec<Sample> = self
            .height
            .iter_mut()
            .zip(&mut self.labels)
            .zip(&mut self.places)
            .map(|((height, label), place)| Sample {
                height,
                label,
                place,
            })
            .collect();
        parallel::rows(&mut samples, self.fine[0], 64 * 1024, run)
    }
    /// The samples of one texel.
    pub(super) fn under(&self, i: usize) -> impl Iterator<Item = usize> + use<> {
        let (n, across) = (self.samples, self.fine[0]);
        let texels = across / n;
        let start = i / texels * n * across + i % texels * n;
        (0..n * n).map(move |k| start + k / n * across + k % n)
    }
    /// The sample nearest to the middle of a texel.
    pub(super) fn middle(&self, i: usize) -> usize {
        let n = self.samples;
        self.under(i).nth(n / 2 * n + n / 2).unwrap_or(0)
    }

    pub(super) fn new(
        dims: [u32; 2],
        still: &Still,
        onto: Onto,
        solids: &[&Solid],
        plan: &PilePlan,
    ) -> Result<Self, Error> {
        let stamps = still.stamps;
        let area = |stamp: &Stamp| {
            let (_, [x, y]) = stamp.footprint();
            x * y
        };
        if stamps.iter().map(area).sum::<f64>() > COVER {
            return Err(Error::InvalidParameter(
                "pile: the pieces cover the tile more than 64 times; use fewer or smaller ones",
            ));
        }
        let mut pile = Self::over(dims, onto, plan.scale, plan.samples)?;
        match &still.onto {
            Some(Onto::Ground(ground)) => pile.top = raised(ground, plan.scale),
            Some(Onto::Pile(below)) => pile.top.clone_from(&below.top),
            None => {}
        }
        let mut poses = Vec::with_capacity(stamps.len());
        for group in stamps.chunks(GROUP) {
            // Shapes can be made side by side, but pieces fall one after the other.
            let mut shapes: Vec<(Vec<Mesh>, Turn)> = Vec::new();
            shapes.resize_with(group.len(), || (Vec::new(), Turn::default()));
            parallel::rows(&mut shapes, 1, 4, |start, chunk| {
                for (stamp, out) in group[start..].iter().zip(chunk) {
                    let (_, size) = stamp.footprint();
                    let step = (REST / (size[0].max(size[1]) * SIDE as f64)).min(0.12);
                    let solid = still.solids[stamp.variant(solids.len())];
                    let meshes = solid.meshes(piece(plan.seed, stamp.id()), step);
                    let turn = leaning(stamp, &meshes, plan);
                    *out = (meshes, turn);
                }
                Ok(())
            })?;
            for (stamp, (meshes, turn)) in group.iter().zip(shapes) {
                let variant = stamp.variant(solids.len());
                poses.push(rest(stamp, &mut pile.top, meshes, turn, variant, plan));
            }
        }
        let first = pile.pieces.len() as u32 + 1;
        pile.pieces.extend(poses.iter().map(|pose| Piece {
            key: crate::scatter::identity(pose.id) ^ u64::from(pile.layers) << 40,
            variant: pose.variant as u32,
            layer: pile.layers,
        }));
        pile.draw(first, &poses, solids, plan.seed)?;
        Ok(pile)
    }

    fn draw(
        &mut self,
        first: u32,
        poses: &[Pose],
        solids: &[&Solid],
        seed: u64,
    ) -> Result<(), Error> {
        let [w, h] = self.fine;
        let step = |pose: &Pose| {
            let wide = (pose.size[0] * w as f64).max(pose.size[1] * h as f64);
            STEP / wide.max(1e-9)
        };
        let mut done = 0;
        while done < poses.len() {
            // About six points per texel that a piece covers.
            let (mut points, mut end) = (0., done);
            while end < poses.len() && (end == done || points < BATCH) {
                points += 6. / step(&poses[end]).m_powi(2);
                end += 1;
            }
            let mut meshes: Vec<Vec<Mesh>> = Vec::new();
            meshes.resize_with(end - done, Vec::new);
            parallel::rows(&mut meshes, 1, 1, |start, chunk| {
                for (k, out) in chunk.iter_mut().enumerate() {
                    let pose = &poses[done + start + k];
                    *out = solids[pose.variant].meshes(piece(seed, pose.id), step(pose));
                    for point in out.iter_mut().flat_map(|mesh| &mut mesh.points) {
                        let [x, y, z] = pose.put(point.at);
                        point.at = [x * w as f64, y * h as f64, z];
                    }
                }
                Ok(())
            })?;
            let boxes: Vec<_> = meshes
                .iter()
                .map(|all| {
                    all.iter()
                        .flat_map(|mesh| &mesh.points)
                        .fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], p| {
                            [a.min(p.at[1]), b.max(p.at[1])]
                        })
                })
                .collect();
            self.paint(|start, band| {
                let rows = start as i64..(start + band.len() / w) as i64;
                for (k, all) in meshes.iter().enumerate() {
                    let label = first + (done + k) as u32;
                    let [low, high] = boxes[k].map(|y| y.floor() as i64);
                    let tall = h as i64;
                    // Copies of the piece on the tiles above and below reach in as well.
                    for tile in low.div_euclid(tall)..=high.div_euclid(tall) {
                        let shift = tile * tall;
                        if high < rows.start + shift || low > rows.end + shift {
                            continue;
                        }
                        let seen = rows.start + shift..rows.end + shift;
                        for mesh in all {
                            let mut rows = Rows {
                                band: &mut *band,
                                width: w,
                                first: seen.start,
                                label,
                            };
                            raster(mesh, Some(&seen), &mut rows);
                        }
                    }
                }
                Ok(())
            })?;
            done = end;
        }
        Ok(())
    }
}

/// The number that shapes one piece.
fn piece(seed: u64, id: u32) -> u64 {
    seed.rotate_left(32) ^ u64::from(id)
}

/// The ground on the grid where pieces come to rest, in tile widths.
fn raised(ground: &Field, scale: f32) -> Vec<f32> {
    coarse(ground).into_iter().map(|x| x * scale).collect()
}

/// Mean of a field in each cell of the grid.
fn coarse(field: &Field) -> Vec<f32> {
    let [w, h] = field.dimensions().map(|n| n as usize);
    let pixels = field.pixels();
    if let Some(value) = pixels.uniform() {
        return vec![value; SIDE * SIDE];
    }
    let span = |i: usize, n: usize| {
        let first = i * n / SIDE;
        first..((i + 1) * n).div_ceil(SIDE).max(first + 1)
    };
    let mut out = Vec::with_capacity(SIDE * SIDE);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (mut sum, mut count) = (0., 0.);
            for j in span(y, h) {
                for i in span(x, w) {
                    sum += pixels[j * w + i];
                    count += 1.;
                }
            }
            out.push(sum / count);
        }
    }
    out
}

/// How a piece lies on level ground: the turn in the tile, half of the pieces over, then a
/// random tilt. It needs nothing of the pile, so pieces can do this side by side.
fn leaning(stamp: &Stamp, meshes: &[Mesh], plan: &PilePlan) -> Turn {
    let id = stamp.id();
    let draw = |lane: u64| f64::from(random(plan.seed ^ 0x7265_7374, u64::from(id) * 16 + lane));
    let mut turn = around([0., 0., 1.], stamp.angle());
    if draw(3) < f64::from(plan.flip) {
        turn = then(&around([1., 0., 0.], TAU / 2.), &turn);
    }
    // Of some random tilts it keeps the one whose middle lies lowest over its base.
    let tries = 1 + (f64::from(plan.steady) * 23.).round() as u64;
    let points = || meshes.iter().flat_map(|mesh| &mesh.points);
    let thin = (points().count() / 400).max(1);
    let mut best = (f64::INFINITY, turn);
    for k in 0..tries {
        let lane = |i: u64| {
            f64::from(random(
                plan.seed ^ 0x7469_6c74,
                u64::from(id) * 64 + k * 2 + i,
            ))
        };
        let way = lane(0) * TAU;
        // Every side is as likely as any other when all are allowed.
        let most = f64::from(plan.tilt).to_radians();
        let tilt = (1. - lane(1) * (1. - most.m_cos())).m_acos();
        let next = then(&turn, &around([way.m_cos(), way.m_sin(), 0.], tilt));
        if tries == 1 {
            best.1 = next;
            break;
        }
        let (mut low, mut sum, mut count) = (f64::INFINITY, 0., 0.);
        for point in points().step_by(thin) {
            let z = dot(next[2], point.at);
            low = low.min(z);
            sum += z;
            count += 1.;
        }
        let over = sum / count - low;
        if over < best.0 {
            best = (over, next);
        }
    }
    best.1
}

/// Let a piece fall on the pile. `turn` is how it lies on level ground.
fn rest(
    stamp: &Stamp,
    top: &mut [f32],
    mut meshes: Vec<Mesh>,
    mut turn: Turn,
    variant: usize,
    plan: &PilePlan,
) -> Pose {
    let id = stamp.id();
    let draw = |lane: u64| f64::from(random(plan.seed ^ 0x7265_7374, u64::from(id) * 16 + lane));
    let (mut center, size) = stamp.footprint();
    let wide = size[0].max(size[1]);
    let read = |top: &[f32], x: f64, y: f64| {
        let wrap = |v: f64| ((v * SIDE as f64).floor() as i64).rem_euclid(SIDE as i64) as usize;
        f64::from(top[wrap(y) * SIDE + wrap(x)])
    };
    // Rings of places under the piece.
    let under = |center: [f64; 2]| {
        (0..25).map(move |k| {
            let r = 0.42 * (f64::from(k) / 24.).sqrt();
            let (sin, cos) = (f64::from(k) * 2.4).m_sin_cos();
            let (x, y) = (r * cos * size[0], r * sin * size[1]);
            (x, y, center[0] + x, center[1] + y)
        })
    };
    if plan.settle > 0. {
        let level = |c: [f64; 2]| under(c).map(|(_, _, x, y)| read(top, x, y)).sum::<f64>();
        let mut best = level(center);
        // Half its size at a time, as long as it still gets lower.
        let rounds = (f64::from(plan.settle) * 2.).ceil() as u32;
        let stride = f64::from(plan.settle) / f64::from(rounds);
        for round in 0..rounds {
            let start = center;
            for k in 0..12 {
                let r = stride * (f64::from(k % 3) + 1.) / 3.;
                let turn = f64::from(k) / 12. + draw(5) + f64::from(round) * 0.38;
                let (sin, cos) = (TAU * turn).m_sin_cos();
                let there = [start[0] + r * cos * size[0], start[1] + r * sin * size[1]];
                let value = level(there);
                if value < best {
                    (best, center) = (value, there);
                }
            }
            if center == start {
                break;
            }
        }
    }
    // Plane through the ground below.
    let (mut mean, mut slope, mut spread) = (0., [0.; 2], [0.; 2]);
    for (dx, dy, x, y) in under(center) {
        let z = read(top, x, y);
        mean += z / 25.;
        slope[0] += z * dx;
        slope[1] += z * dy;
        spread[0] += dx * dx;
        spread[1] += dy * dy;
    }
    let lean = f64::from(plan.lean);
    let [gx, gy] = [0, 1].map(|c| (slope[c] / spread[c].max(1e-12) * lean).clamp(-2., 2.));
    let steep = gx.m_hypot(gy);
    if steep > 1e-6 {
        turn = then(
            &turn,
            &around([gy / steep, -gx / steep, 0.], -steep.m_atan()),
        );
    }
    let mut pose = Pose {
        center,
        size: [size[0], size[1], wide],
        turn,
        lift: 0.,
        variant,
        id,
    };
    // Lowest and highest place of the piece in every cell that it covers.
    let mut range = [i64::MAX, i64::MIN, i64::MAX, i64::MIN];
    for point in meshes.iter_mut().flat_map(|mesh| &mut mesh.points) {
        let [x, y, z] = pose.put(point.at);
        point.at = [x * SIDE as f64, y * SIDE as f64, z];
        let [x, y] = [point.at[0], point.at[1]].map(|c| c.floor() as i64);
        range = [
            range[0].min(x),
            range[1].max(x),
            range[2].min(y),
            range[3].max(y),
        ];
    }
    let [x0, x1, y0, y1] = range;
    let columns = (x1 - x0 + 1) as usize;
    let mut cells = Cells {
        corner: [x0, y0],
        columns,
        range: vec![[f32::INFINITY, f32::NEG_INFINITY]; columns * (y1 - y0 + 1) as usize],
    };
    for mesh in &meshes {
        raster(mesh, None, &mut cells);
    }
    let cells = cells.range;
    let index = |i: usize| {
        let wrap = |v: i64| crate::wrap(v, SIDE as i64) as usize;
        wrap(y0 + (i / columns) as i64) * SIDE + wrap(x0 + (i % columns) as i64)
    };
    // It falls until the wanted share of its footprint is in the ground.
    let covered = || cells.iter().enumerate().filter(|(_, c)| c[0] <= c[1]);
    let mut gaps: Vec<f32> = covered().map(|(i, c)| c[0] - top[index(i)]).collect();
    if gaps.is_empty() {
        pose.lift = mean;
        return pose;
    }
    let deep = ((gaps.len() - 1) as f64 * f64::from(plan.sink)).round() as usize;
    let (_, fall, _) = gaps.select_nth_unstable_by(deep, f32::total_cmp);
    let fall = *fall;
    pose.lift = -f64::from(fall);
    for (i, cell) in covered() {
        let place = &mut top[index(i)];
        *place = place.max(cell[1] - fall);
    }
    pose
}

/// What a mesh is drawn on.
trait Canvas {
    /// Whether a point of this height would show. Asked first, because the place on the piece
    /// takes longer to work out.
    fn takes(&self, x: i64, y: i64, z: f64) -> bool;
    fn paint(&mut self, x: i64, y: i64, z: f64, place: [f32; 3]);
}
/// Rows of a tile, `first` being the number of the top one.
struct Rows<'a, 'b> {
    band: &'a mut [Sample<'b>],
    width: usize,
    first: i64,
    label: u32,
}
impl Rows<'_, '_> {
    fn at(&self, x: i64, y: i64) -> usize {
        let x = crate::wrap(x, self.width as i64) as usize;
        (y - self.first) as usize * self.width + x
    }
}
impl Canvas for Rows<'_, '_> {
    fn takes(&self, x: i64, y: i64, z: f64) -> bool {
        self.band[self.at(x, y)].takes(z)
    }
    fn paint(&mut self, x: i64, y: i64, z: f64, place: [f32; 3]) {
        let at = self.at(x, y);
        self.band[at].put(z, self.label, place.map(f64::from));
    }
}
/// Lowest and highest place of a piece in each cell of a box.
struct Cells {
    corner: [i64; 2],
    columns: usize,
    range: Vec<[f32; 2]>,
}
impl Canvas for Cells {
    fn takes(&self, _: i64, _: i64, _: f64) -> bool {
        true
    }
    fn paint(&mut self, x: i64, y: i64, z: f64, _: [f32; 3]) {
        let [x0, y0] = self.corner;
        let cell = &mut self.range[(y - y0) as usize * self.columns + (x - x0) as usize];
        *cell = [cell[0].min(z as f32), cell[1].max(z as f32)];
    }
}

/// Every texel center that a mesh covers, with the height and the place on the piece.
fn raster(mesh: &Mesh, rows: Option<&std::ops::Range<i64>>, canvas: &mut impl Canvas) {
    let n = mesh.columns;
    let whole = matches!(mesh.clip, Clip::All);
    for j in 0..mesh.points.len() / n - 1 {
        for i in 0..n - 1 {
            let at = |i: usize, j: usize| &mesh.points[j * n + i];
            let [a, b, c, d] = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
            for [p, q, r] in [[a, b, c], [a, c, d]] {
                let [y0, y1] = [f64::min, f64::max].map(|f| f(f(p.at[1], q.at[1]), r.at[1]));
                let mut lines = ceil(y0 - 0.5)..floor(y1 - 0.5) + 1;
                if let Some(rows) = rows {
                    lines = lines.start.max(rows.start)..lines.end.min(rows.end);
                }
                if lines.is_empty() {
                    continue;
                }
                let [x0, x1] = [f64::min, f64::max].map(|f| f(f(p.at[0], q.at[0]), r.at[0]));
                let columns = ceil(x0 - 0.5)..floor(x1 - 0.5) + 1;
                let [ux, uy] = [q.at[0] - p.at[0], q.at[1] - p.at[1]];
                let [vx, vy] = [r.at[0] - p.at[0], r.at[1] - p.at[1]];
                let area = ux * vy - uy * vx;
                if columns.is_empty() || area.abs() < 1e-12 {
                    continue;
                }
                for y in lines {
                    let dy = y as f64 + 0.5 - p.at[1];
                    for x in columns.clone() {
                        let dx = x as f64 + 0.5 - p.at[0];
                        let s = (dx * vy - dy * vx) / area;
                        let t = (ux * dy - uy * dx) / area;
                        // Neighbors share their edges, with a little to spare.
                        if s < -1e-9 || t < -1e-9 || s + t > 1. + 1e-9 {
                            continue;
                        }
                        let weights = [1. - s - t, s, t];
                        let z = dot(weights, [p.at[2], q.at[2], r.at[2]]);
                        if !canvas.takes(x, y, z) {
                            continue;
                        }
                        let place = std::array::from_fn(|c| {
                            let [a, b, d] = [p, q, r].map(|k| f64::from(k.place[c]));
                            dot(weights, [a, b, d]) as f32
                        });
                        if whole || mesh.clip.keeps(place) {
                            canvas.paint(x, y, z, place);
                        }
                    }
                }
            }
        }
    }
}
