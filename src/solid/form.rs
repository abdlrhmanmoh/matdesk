//! The shapes of single pieces, as sheets of points in a box around the origin. x and y
//! run from -0.5 to 0.5 like the tile, z is up.
use super::{SolidShape, Turn, V3, apply, around, dot};
use crate::mathlib::Math as _;
use crate::{Error, Field, field::random};
use std::{
    f64::consts::{PI, TAU},
    sync::Arc,
};

/// Cells per side of the distance map of a cut outline.
const MAP: usize = 256;
/// Faces of a cut piece reach this far over its walls, so that no gap opens at the rim.
const EDGE: f64 = 0.004;

#[derive(Debug)]
pub(crate) struct Solid {
    parts: Vec<Part>,
}
#[derive(Debug, Clone)]
struct Part {
    form: Arc<Form>,
    seed: u64,
    turn: Turn,
    size: f64,
    shift: V3,
}
#[derive(Debug)]
struct Form {
    shape: SolidShape,
    outline: Option<Outline>,
    /// Signed distance to a cut outline, positive inside.
    inside: Vec<f32>,
}
pub(crate) enum From {
    Mask,
    Path,
}
#[derive(Debug)]
pub(crate) enum Outline {
    /// Outline, and relief on top of the sheet.
    Mask(Field, Option<Field>),
    Line(Vec<[f64; 2]>),
}

/// A point of a piece, and its place on the piece before that was turned.
#[derive(Debug, Clone, Copy)]
pub(super) struct Point {
    pub at: V3,
    pub place: [f32; 3],
}
/// Largest whole number that is not above `x`. Where a processor may lack the instruction,
/// the one of the standard library is a call.
pub(super) fn floor(x: f64) -> i64 {
    let whole = x as i64;
    whole - i64::from(whole as f64 > x)
}
/// Smallest whole number that is not below `x`.
pub(super) fn ceil(x: f64) -> i64 {
    let whole = x as i64;
    whole + i64::from((whole as f64) < x)
}
/// Rows of points with faces between neighbors.
pub(super) struct Mesh<'a> {
    pub columns: usize,
    pub points: Vec<Point>,
    pub clip: Clip<'a>,
}
/// What of a mesh is really there.
#[derive(Clone, Copy)]
pub(super) enum Clip<'a> {
    All,
    Mask(&'a Field),
    Map(&'a [f32]),
}
impl Clip<'_> {
    pub fn keeps(&self, place: [f32; 3]) -> bool {
        match self {
            Self::All => true,
            Self::Mask(mask) => clamped(mask, place) > 0.5,
            Self::Map(map) => lookup(map, [0, 1].map(|c| f64::from(place[c]) - 0.5)) > -EDGE,
        }
    }
}

pub(super) fn between<const N: usize>(
    dims: [u32; 2],
    place: [f32; 3],
    read: impl Fn(usize, usize) -> [f32; N],
) -> [f32; N] {
    let [(x0, x1, fx), (y0, y1, fy)] = [0, 1].map(|c| {
        let last = f64::from(dims[c] - 1);
        let at = (f64::from(place[c]) * f64::from(dims[c]) - 0.5).clamp(0., last);
        let low = at.floor();
        (
            low as usize,
            (low + 1.).min(last) as usize,
            (at - low) as f32,
        )
    });
    let corners = [read(x0, y0), read(x1, y0), read(x0, y1), read(x1, y1)];
    std::array::from_fn(|c| {
        let [a, b, d, e] = corners.map(|k| k[c]);
        (a * (1. - fx) + b * fx) * (1. - fy) + (d * (1. - fx) + e * fx) * fy
    })
}
/// A field at a place of a piece, repeating its edge.
pub(super) fn clamped(field: &Field, place: [f32; 3]) -> f32 {
    let pixels = field.pixels();
    if let Some(value) = pixels.uniform() {
        return value;
    }
    let [w, h] = field.dimensions();
    let [value] = between([w, h], place, |x, y| [pixels[y * w as usize + x]]);
    value
}
fn lookup(map: &[f32], p: [f64; 2]) -> f64 {
    let place = [(p[0] + 0.5) as f32, (p[1] + 0.5) as f32, 0.];
    let [value] = between([MAP as u32; 2], place, |x, y| [map[y * MAP + x]]);
    f64::from(value)
}

/// The twelve edges of a cube, four of them twice, each in four ways of its signs.
const EDGES: [V3; 32] = {
    let mut all = [[0.; 3]; 32];
    let mut k = 0;
    while k < 32 {
        let axis = (k & 7) % 3;
        all[k][axis] = if k & 8 == 0 { 1. } else { -1. };
        all[k][(axis + 1) % 3] = if k & 16 == 0 { 1. } else { -1. };
        k += 1;
    }
    all
};
/// The cell that a layer of noise was asked about last, and the edges at its corners.
/// Neighboring points mostly lie in the same one.
#[derive(Clone, Copy)]
struct Near {
    seed: u64,
    cell: V3,
    edges: [u8; 8],
}
impl Default for Near {
    fn default() -> Self {
        Self {
            seed: 0,
            cell: [f64::NAN; 3],
            edges: [0; 8],
        }
    }
}
impl Near {
    fn turn_to(&mut self, seed: u64, cell: V3) {
        const MIX: u64 = 0x9e37_79b9_7f4a_7c15;
        let whole = cell.map(|c| c as i64 as u64);
        let key = |key: u64, c: usize, step: usize| {
            (key ^ whole[c].wrapping_add(step as u64)).wrapping_mul(MIX) ^ key >> 29
        };
        let start = seed.wrapping_mul(MIX);
        for x in 0..2 {
            let along = key(0, 0, x);
            for y in 0..2 {
                let flat = key(along, 1, y);
                for z in 0..2 {
                    // As `random` has it, before it becomes a fraction.
                    let draw = key(flat, 2, z).wrapping_add(start);
                    let draw = (draw ^ (draw >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                    let draw = (draw ^ (draw >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
                    let bits = (draw ^ (draw >> 31)) >> 40;
                    self.edges[x | y << 1 | z << 2] = (bits & 7 | bits >> 1 & 24) as u8;
                }
            }
        }
        (self.seed, self.cell) = (seed, cell);
    }
    /// Smooth noise in space from -1 to 1. Most of the time that a pile takes goes here.
    fn noise(&mut self, seed: u64, p: V3) -> f64 {
        let cell = p.map(|x| floor(x) as f64);
        if cell != self.cell || seed != self.seed {
            self.turn_to(seed, cell);
        }
        let f: V3 = std::array::from_fn(|c| p[c] - cell[c]);
        let t = f.map(|x| x * x * x * (x * (x * 6. - 15.) + 10.));
        let near = [f, f.map(|x| x - 1.)];
        let corner = |i: usize| {
            let edge = &EDGES[usize::from(self.edges[i] & 31)];
            let away = |c: usize| edge[c] * near[i >> c & 1][c];
            away(0) + away(1) + away(2)
        };
        let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
        let side = |k: usize| {
            mix(
                mix(corner(k), corner(k + 1), t[0]),
                mix(corner(k + 2), corner(k + 3), t[0]),
                t[1],
            )
        };
        mix(side(0), side(4), t[2])
    }
}
/// Noise at a place on its own.
fn noise(seed: u64, p: V3) -> f64 {
    Near::default().noise(seed, p)
}
/// Most layers that one surface asks for.
const LAYERS: usize = 8;
type Memory = [Near; LAYERS];
/// Layers finer than `least` cycles of `p` are left out, since nothing could show them.
fn layered(memory: &mut Memory, seed: u64, p: V3, octaves: usize, keep: f64, least: f64) -> f64 {
    let (mut sum, mut share, mut size) = (0., 1., 1.);
    for (octave, near) in memory.iter_mut().enumerate().take(octaves) {
        if size > least {
            break;
        }
        sum += share * near.noise(seed.wrapping_add(octave as u64 * 977), p.map(|x| x * size));
        share *= keep;
        size *= 2.03;
    }
    sum
}

/// Random numbers of one piece.
#[derive(Clone, Copy)]
struct Draw(u64);
impl Draw {
    fn new(seed: u64, piece: u64) -> Self {
        let bits = |lane: u64| {
            (f64::from(random(seed ^ 0x70_6965_6365, piece * 2 + lane)) * 16_777_216.) as u64
        };
        Self(bits(0) << 24 | bits(1))
    }
    fn at(&self, lane: u64) -> f64 {
        f64::from(random(self.0, lane))
    }
    fn either(&self, lane: u64) -> f64 {
        self.at(lane) * 2. - 1.
    }
}

impl Solid {
    pub(crate) fn new(
        shape: SolidShape,
        seed: u64,
        outline: impl FnOnce(From) -> Result<Outline, Error>,
    ) -> Result<Self, Error> {
        let outline = match shape {
            SolidShape::Stone { .. } | SolidShape::Rod { .. } => None,
            SolidShape::Sheet { .. } => Some(outline(From::Mask)?),
            SolidShape::Turned | SolidShape::Cut { .. } => Some(outline(From::Path)?),
        };
        let inside = match (&shape, &outline) {
            (SolidShape::Cut { hole, .. }, Some(Outline::Line(points))) => distance(points, *hole),
            _ => Vec::new(),
        };
        Ok(Self {
            parts: vec![Part {
                form: Arc::new(Form {
                    shape,
                    outline,
                    inside,
                }),
                seed,
                turn: around([0., 0., 1.], 0.),
                size: 1.,
                shift: [0.; 3],
            }],
        })
    }
    /// The second solid moved by x, y and z, scaled, and laid over by degrees around x.
    pub(crate) fn join(a: &Self, b: &Self, place: [f32; 5]) -> Self {
        let [x, y, z, size, degrees] = place.map(f64::from);
        let over = around([1., 0., 0.], degrees.to_radians());
        let mut parts = a.parts.clone();
        parts.extend(b.parts.iter().map(|part| {
            let moved = apply(&over, part.shift.map(|c| c * size));
            Part {
                form: Arc::clone(&part.form),
                seed: part.seed,
                turn: super::then(&part.turn, &over),
                size: part.size * size,
                shift: [moved[0] + x, moved[1] + y, moved[2] + z],
            }
        }));
        Self { parts }
    }
    pub(crate) fn buffer_bytes(&self) -> usize {
        let form = |form: &Form| {
            let outline = match &form.outline {
                Some(Outline::Mask(a, b)) => {
                    a.buffer_bytes() + b.as_ref().map_or(0, Field::buffer_bytes)
                }
                Some(Outline::Line(points)) => points.capacity() * size_of::<[f64; 2]>(),
                None => 0,
            };
            outline + form.inside.capacity() * size_of::<f32>()
        };
        self.parts.iter().map(|part| form(&part.form)).sum()
    }
    /// One piece as meshes with points about `step` apart.
    pub(super) fn meshes(&self, piece: u64, step: f64) -> Vec<Mesh<'_>> {
        let mut all = Vec::new();
        for part in &self.parts {
            let start = all.len();
            let step = step / part.size;
            part.form
                .meshes(Draw::new(part.seed, piece), step, &mut all);
            for point in all[start..].iter_mut().flat_map(|mesh| &mut mesh.points) {
                let at = apply(&part.turn, point.at.map(|c| c * part.size));
                point.at = std::array::from_fn(|c| at[c] + part.shift[c]);
            }
        }
        all
    }
}

fn steps(length: f64, step: f64, least: usize) -> usize {
    ((length / step).ceil() as usize).clamp(least, 6000)
}
fn grid<'a>(
    [columns, rows]: [usize; 2],
    clip: Clip<'a>,
    mut at: impl FnMut(f64, f64) -> Point,
) -> Mesh<'a> {
    let mut points = Vec::with_capacity((columns + 1) * (rows + 1));
    for j in 0..=rows {
        for i in 0..=columns {
            points.push(at(i as f64 / columns as f64, j as f64 / rows as f64));
        }
    }
    Mesh {
        columns: columns + 1,
        points,
        clip,
    }
}

impl Form {
    fn meshes<'a>(&'a self, draw: Draw, step: f64, out: &mut Vec<Mesh<'a>>) {
        match (self.shape, &self.outline) {
            (shape @ SolidShape::Stone { .. }, _) => stone(shape, draw, step, out),
            (shape @ SolidShape::Rod { .. }, _) => rod(shape, draw, step, out),
            (shape @ SolidShape::Sheet { .. }, Some(Outline::Mask(mask, relief))) => {
                sheet(shape, draw, step, (mask, relief.as_ref()), out);
            }
            (SolidShape::Turned, Some(Outline::Line(points))) => turned(points, step, out),
            (SolidShape::Cut { thick, bevel, hole }, Some(Outline::Line(points))) => {
                let size = [thick, bevel, hole].map(f64::from);
                cut(points, &self.inside, size, step, out);
            }
            _ => unreachable!("outline made with the shape"),
        }
    }
}

fn stone(shape: SolidShape, draw: Draw, step: f64, out: &mut Vec<Mesh>) {
    let SolidShape::Stone {
        faces,
        soft,
        rough,
        lumps,
        long,
        flat,
    } = shape
    else {
        unreachable!()
    };
    let [soft, rough, lumps, long, flat] = [soft, rough, lumps, long, flat].map(f64::from);
    // Planes that cut the ball, spread evenly with some chance.
    let golden = PI * (3. - 5f64.sqrt());
    let spin = draw.at(1) * TAU;
    let planes: Vec<(V3, f64)> = (0..u64::from(faces))
        .map(|k| {
            let z = 1. - 2. * (k as f64 + 0.5) / f64::from(faces);
            let angle = golden * k as f64 + spin;
            let ring = (1. - z * z).sqrt();
            let n = [
                ring * angle.m_cos() + draw.either(10 + k * 4) * 0.55,
                ring * angle.m_sin() + draw.either(11 + k * 4) * 0.55,
                z + draw.either(12 + k * 4) * 0.55,
            ];
            let length = dot(n, n).sqrt().max(1e-6);
            (n.map(|c| c / length), 0.58 + 0.34 * draw.at(13 + k * 4))
        })
        .collect();
    // Where planes meet, a small number rounds the edge.
    let sharp = 4. + 90. * (1. - soft).m_powi(3);
    let sides = [
        1.,
        1. - long * (0.25 + 0.4 * draw.at(2)),
        (1. - flat * 0.85) * (0.8 + 0.3 * draw.at(3)),
    ];
    let offset = [4, 5, 6].map(|lane| draw.at(lane) * 64.);
    let seed = draw.0;
    let n = steps(0.95, step, 5);
    // Cells of the grain are a tenth of the box wide.
    let fine = 0.1 / (1.5 * step);
    // Even angles keep the points of a cube face evenly apart on the ball.
    let slopes: Vec<f64> = (0..=n)
        .map(|i| ((i as f64 / n as f64 - 0.5) * PI / 2.).m_tan())
        .collect();
    let (mut lumpy, mut grain) = (Memory::default(), Memory::default());
    for face in 0..6 {
        out.push(grid([n, n], Clip::All, |s, t| {
            let [a, b] = [s, t].map(|x| slopes[(x * n as f64).round() as usize]);
            let axis = face / 2;
            let mut d = [0.; 3];
            d[axis] = if face % 2 == 0 { 1. } else { -1. };
            d[(axis + 1) % 3] = a;
            d[(axis + 2) % 3] = b;
            let length = dot(d, d).sqrt();
            let d = d.map(|c| c / length);
            let mut sum = (-sharp).m_exp();
            for (n, h) in &planes {
                let c = dot(*n, d);
                if c > 0.05 {
                    sum += (-sharp * h / c).m_exp();
                }
            }
            let mut r = (-sum.m_ln() / sharp).min(1.);
            let q: V3 = std::array::from_fn(|c| d[c] * r + offset[c]);
            r += lumps * 0.3 * layered(&mut lumpy, seed, q.map(|x| x * 1.6), 2, 0.4, 1e9);
            if rough > 0. {
                r +=
                    rough * 0.085 * layered(&mut grain, seed ^ 5, q.map(|x| x * 5.), 7, 0.56, fine);
            }
            let at: V3 = std::array::from_fn(|c| d[c] * r * 0.5 * sides[c]);
            Point {
                at,
                place: at.map(|c| (c + 0.5) as f32),
            }
        }));
    }
}

fn sheet<'a>(
    shape: SolidShape,
    draw: Draw,
    step: f64,
    (mask, relief): (&'a Field, Option<&Field>),
    out: &mut Vec<Mesh<'a>>,
) {
    let SolidShape::Sheet {
        curl,
        cup,
        fold,
        twist,
        wave,
        thick,
    } = shape
    else {
        unreachable!()
    };
    // Every piece bends by its own share, some the other way.
    let own = |value: f32, lane: u64| {
        let share = 0.25 + 1.1 * draw.at(lane);
        let side = if draw.at(lane + 1) < 0.2 { -0.7 } else { 1. };
        f64::from(value) * share * side
    };
    let curl = own(curl, 20) * PI;
    let cup = own(cup, 22) * PI;
    let fold = own(fold, 24);
    let twist = own(twist, 26) * PI * if draw.at(28) < 0.5 { 1. } else { -1. };
    let (wave, thick) = (f64::from(wave), f64::from(thick));
    // Along and up on an arc of this many radians per length.
    let arc = |bend: f64, s: f64| {
        if bend.abs() < 1e-4 {
            return (s, 0., 0.);
        }
        let angle = bend * s;
        (angle.m_sin() / bend, (1. - angle.m_cos()) / bend, angle)
    };
    let offset = [30, 31].map(|lane| draw.at(lane) * 64.);
    let n = steps(1.1, step, 6);
    let mut waves = Memory::default();
    out.push(grid([n, n], Clip::Mask(mask), |s, t| {
        let place = [s as f32, t as f32, 0.5];
        let (x, y) = (s - 0.5, t - 0.5);
        // The tip bends more than the middle.
        let (along, lift, angle) = arc(curl * (0.6 + 1.6 * y * y), y);
        let (across, rise, _) = arc(cup * (1. - 0.5 * y), x);
        let mut up = rise + fold * (x * x + 0.0016).sqrt() * 0.8;
        if wave > 0. {
            let p = [x * 3.2 + offset[0], y * 3.2 + offset[1], 0.5];
            up += wave
                * 0.22
                * layered(&mut waves, draw.0, p, 3, 0.5, 1e9)
                * (0.35 + 2.6 * (x * x + y * y));
        }
        if let Some(relief) = relief {
            up += thick * f64::from(clamped(relief, place));
        }
        let (sin, cos) = (twist * y).m_sin_cos();
        let (across, up) = (across * cos - up * sin, across * sin + up * cos);
        let (sin, cos) = angle.m_sin_cos();
        Point {
            at: [across, along - up * sin, lift + up * cos],
            place,
        }
    }));
}

/// A tube along a bent line, thinner towards its end.
struct Tube {
    seed: u64,
    from: V3,
    /// Direction, and two sides of it.
    frame: [V3; 3],
    length: f64,
    radius: [f64; 2],
    bend: f64,
    knots: f64,
    rough: f64,
}
impl Tube {
    fn middle(&self, s: f64) -> V3 {
        // Nothing bends at the start, so that a shoot stays on its branch.
        let free = (s * 3.).min(1.);
        let sway = [1, 2].map(|k| {
            let lane = self.seed ^ (k * 31);
            let bow = noise(lane, [s * 1.3 + 0.37, 0.5, 0.21]) * 1.2;
            let kink = noise(lane ^ 9, [s * 5. + 0.11, 0.3, 0.7]) * 0.22;
            (bow + kink) * self.bend * self.length * free
        });
        let [along, a, b] = self.frame;
        std::array::from_fn(|c| {
            self.from[c] + along[c] * s * self.length + a[c] * sway[0] + b[c] * sway[1]
        })
    }
    fn thickness(&self, s: f64) -> f64 {
        let plain = self.radius[0] + (self.radius[1] - self.radius[0]) * s;
        let knot = noise(self.seed ^ 77, [s * 9., 0.4, 0.6]).max(0.).m_powi(2) * 3.;
        plain * (1. + self.knots * knot)
    }
    fn mesh<'a>(&self, step: f64) -> Mesh<'a> {
        let wide = self.radius[0].max(self.radius[1]);
        let rows = steps(self.length, step, 8) + 2;
        let columns = steps(TAU * wide, step, 8);
        let [_, a, b] = self.frame;
        let mut bumps = Memory::default();
        // All points of a row share the place along the tube.
        let mut ring = (f64::NAN, 0., [0.; 3]);
        grid([columns, rows], Clip::All, |t, row| {
            let row = (row * rows as f64).round();
            let s = ((row - 1.) / (rows - 2) as f64).clamp(0., 1.);
            // The first and last rows close the ends.
            let open = if row == 0. || row == rows as f64 {
                0.
            } else {
                1.
            };
            let (sin, cos) = (t * TAU).m_sin_cos();
            if s != ring.0 {
                ring = (s, self.thickness(s), self.middle(s));
            }
            let (_, mut r, m) = ring;
            if self.rough > 0. {
                let bark = [cos * 2.2, sin * 2.2, s * self.length / wide * 0.35];
                r *= 1.
                    + self.rough
                        * 0.5
                        * layered(
                            &mut bumps,
                            self.seed ^ 3,
                            bark,
                            5,
                            0.55,
                            wide * 0.45 / (1.5 * step),
                        );
            }
            Point {
                at: std::array::from_fn(|c| m[c] + open * r * (a[c] * cos + b[c] * sin)),
                place: [s as f32, t as f32, open as f32],
            }
        })
    }
}
fn rod(shape: SolidShape, draw: Draw, step: f64, out: &mut Vec<Mesh>) {
    let SolidShape::Rod {
        thin,
        bend,
        taper,
        knots,
        shoots,
        rough,
    } = shape
    else {
        unreachable!()
    };
    let [thin, bend, taper, knots, rough] = [thin, bend, taper, knots, rough].map(f64::from);
    let radius = thin * 0.5;
    let stem = Tube {
        seed: draw.0,
        from: [-0.5, 0., 0.],
        frame: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        length: 1.,
        radius: [radius, radius * (1. - taper * 0.9)],
        bend,
        knots,
        rough,
    };
    out.push(stem.mesh(step));
    for k in 0..u64::from(shoots) {
        let own = |lane: u64| draw.at(100 + k * 8 + lane);
        let s = (k as f64 + 0.3 + 0.6 * own(0)) / f64::from(shoots) * 0.75 + 0.12;
        // Shoots change sides and point ahead, most of them near the ground.
        let side = if (k + (draw.at(99) * 2.) as u64).is_multiple_of(2) {
            1.
        } else {
            -1.
        };
        let angle = side * (0.5 + 0.5 * own(1));
        let lift = (own(2) - 0.5) * 0.7;
        let along = [
            angle.m_cos() * lift.m_cos(),
            angle.m_sin() * lift.m_cos(),
            lift.m_sin(),
        ];
        let a = [-angle.m_sin(), angle.m_cos(), 0.];
        let b = [
            -angle.m_cos() * lift.m_sin(),
            -angle.m_sin() * lift.m_sin(),
            lift.m_cos(),
        ];
        let thick = stem.thickness(s) * (0.45 + 0.25 * own(3));
        let tube = Tube {
            seed: draw.0 ^ ((k + 1) * 7919),
            from: stem.middle(s),
            frame: [along, a, b],
            length: (0.12 + 0.3 * own(4)) * (1.15 - s * 0.7),
            radius: [thick, thick * (1. - taper * 0.8)],
            bend,
            knots,
            rough,
        };
        out.push(tube.mesh(step));
    }
}

/// Points along a line, at most `step` apart and at every corner, with their share of it.
fn along(points: &[[f64; 2]], step: f64) -> Vec<([f64; 2], f64)> {
    let far = |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]).m_hypot(b[1] - a[1]);
    let total: f64 = points.windows(2).map(|p| far(p[0], p[1])).sum();
    let mut out = vec![(points[0], 0.)];
    let mut done = 0.;
    for pair in points.windows(2) {
        let length = far(pair[0], pair[1]);
        let n = steps(length, step, 1);
        for k in 1..=n {
            let t = k as f64 / n as f64;
            let at = std::array::from_fn(|c| pair[0][c] + (pair[1][c] - pair[0][c]) * t);
            out.push((at, (done + length * t) / total));
        }
        done += length;
    }
    out
}
fn turned(points: &[[f64; 2]], step: f64, out: &mut Vec<Mesh>) {
    let line = along(points, step);
    let wide = points.iter().fold(0f64, |w, p| w.max((p[0] - 0.5).abs()));
    let rows = line.len() - 1;
    out.push(grid(
        [steps(TAU * wide, step, 12), rows],
        Clip::All,
        |t, row| {
            let ([x, y], share) = line[(row * rows as f64).round() as usize];
            let (sin, cos) = (t * TAU).m_sin_cos();
            let r = (x - 0.5).abs();
            Point {
                at: [r * cos, r * sin, 0.5 - y],
                place: [share as f32, t as f32, (r * 2.) as f32],
            }
        },
    ));
}
fn cut<'a>(
    points: &[[f64; 2]],
    inside: &'a [f32],
    [thick, bevel, hole]: [f64; 3],
    step: f64,
    out: &mut Vec<Mesh<'a>>,
) {
    let half = thick * 0.5;
    let bevel = (bevel * half).min(half);
    let place = |at: V3| at.map(|c| (c + 0.5) as f32);
    let line = along(points, step);
    let columns = line.len() - 1;
    let tall = half - bevel;
    out.push(grid(
        [columns, steps(tall * 2., step, 1)],
        Clip::All,
        |s, t| {
            let [x, y] = line[(s * columns as f64).round() as usize].0;
            let at = [x - 0.5, y - 0.5, tall * (1. - 2. * t)];
            Point {
                at,
                place: place(at),
            }
        },
    ));
    if hole > 0. {
        let size = [steps(PI * hole, step, 12), steps(tall * 2., step, 1)];
        out.push(grid(size, Clip::All, |s, t| {
            let (sin, cos) = (s * TAU).m_sin_cos();
            let at = [cos * hole * 0.5, sin * hole * 0.5, tall * (1. - 2. * t)];
            Point {
                at,
                place: place(at),
            }
        }));
    }
    let n = steps(1., step, 6);
    for side in [1., -1.] {
        out.push(grid([n, n], Clip::Map(inside), |s, t| {
            let (x, y) = (s - 0.5, t - 0.5);
            // The bevel goes on past the rim, so that it always meets the wall.
            let round = if bevel > 0. {
                let left = (1. - lookup(inside, [x, y]) / bevel).clamp(0., 1.5);
                bevel * left * left
            } else {
                0.
            };
            let at = [x, y, side * (half - round)];
            Point {
                at,
                place: place(at),
            }
        }));
    }
}
/// Signed distance to a closed line with a round hole in the middle of the tile, positive
/// inside.
fn distance(points: &[[f64; 2]], hole: f32) -> Vec<f32> {
    let cell = |i: usize| (i as f64 + 0.5) / MAP as f64;
    let mut map = Vec::with_capacity(MAP * MAP);
    for i in 0..MAP * MAP {
        let (x, y) = (cell(i % MAP), cell(i / MAP));
        let (mut near, mut odd) = (f64::INFINITY, false);
        for k in 0..points.len() {
            let ([ax, ay], [bx, by]) = (points[k], points[(k + 1) % points.len()]);
            let (dx, dy) = (bx - ax, by - ay);
            let square = dx * dx + dy * dy;
            let t = if square > 0. {
                (((x - ax) * dx + (y - ay) * dy) / square).clamp(0., 1.)
            } else {
                0.
            };
            near = near.min((x - ax - dx * t).m_hypot(y - ay - dy * t));
            if (ay > y) != (by > y) && x < ax + (y - ay) / dy * dx {
                odd = !odd;
            }
        }
        let mut inside = if odd { near } else { -near };
        if hole > 0. {
            inside = inside.min((x - 0.5).m_hypot(y - 0.5) - f64::from(hole) * 0.5);
        }
        map.push(inside as f32);
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same noise, one corner at a time.
    fn plain(seed: u64, p: V3) -> f64 {
        let cell = p.map(f64::floor);
        let f: V3 = std::array::from_fn(|c| p[c] - cell[c]);
        let t = f.map(|x| x * x * x * (x * (x * 6. - 15.) + 10.));
        let corner = |i: usize| {
            let step = [i & 1, i >> 1 & 1, i >> 2 & 1].map(|k| k as f64);
            let key = (0..3).fold(0u64, |key, c| {
                (key ^ (cell[c] + step[c]) as i64 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
                    ^ key >> 29
            });
            let draw = (f64::from(random(seed, key)) * 16_777_216.) as u32;
            // The twelve edges of a cube, four of them twice.
            let away: V3 = std::array::from_fn(|c| f[c] - step[c]);
            let axis = [0, 1, 2, 0, 1, 2, 0, 1][(draw & 7) as usize];
            let sign = |bit: u32| if draw >> bit & 1 == 0 { 1. } else { -1. };
            sign(4) * away[axis] + sign(5) * away[(axis + 1) % 3]
        };
        let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
        let side = |k: usize| {
            mix(
                mix(corner(k), corner(k + 1), t[0]),
                mix(corner(k + 2), corner(k + 3), t[0]),
                t[1],
            )
        };
        mix(side(0), side(4), t[2])
    }
    #[test]
    fn quick_noise_keeps_every_bit() {
        let mut near = Near::default();
        for k in 0..20_000 {
            let at = |lane: u64| (f64::from(random(3, k * 4 + lane)) - 0.5) * 300.;
            let p = [at(0), at(1), at(2)];
            let seed = (k % 7) * 0x1234_5678_9abc;
            assert_eq!(near.noise(seed, p), plain(seed, p), "{p:?}");
        }
        assert_eq!(near.noise(1, [2., 3., -4.]), plain(1, [2., 3., -4.]));
    }
}
