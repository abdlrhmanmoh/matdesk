//! Yarn in the loops of a knitted fabric. Each loop is the same curve through space, a wave
//! that leans back over itself and dips through the loop of the next row. Seen from one side
//! its legs lie on top and make the V of a knit stitch, from the other its head and foot make
//! the ridges of a purl stitch. The curve is that of F. Peirce, 1947, with the waves of
//! S. Vassiliadis and others, 2007.
use crate::{Error, Field, mathlib::Math as _};
use std::f64::consts::TAU;

/// What `knit_loops` reports about the yarn on top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnitOutput {
    Height,
    /// From -1 to 1 across the yarn.
    Across,
    /// Way along the yarn, one for every stitch.
    Along,
    /// Whole number of the row that the yarn belongs to, and of its stitch.
    Row,
    Stitch,
}

/// How the yarn lies, in widths of a stitch. All but the gauge are shares.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loops {
    /// Height of a row.
    pub gauge: f32,
    /// Width of the yarn.
    pub yarn: f32,
    /// How far the head of a loop is wider than its foot.
    pub bow: f32,
    /// Height of a loop in rows: more than one, so that it reaches through its neighbors.
    pub reach: f32,
    /// How far the yarn goes forward and back.
    pub deep: f32,
    /// How far the foot of a loop stands out over its head, as shingles do.
    pub lean: f32,
}

const PARTS: usize = 40;
const CELLS: usize = 24;
#[derive(Clone, Copy)]
struct Part {
    /// Start, and way to the end: across, down and towards the eye.
    from: [f64; 3],
    way: [f64; 3],
    square: f64,
    /// Place of the loop beside the cell.
    stitch: i32,
    row: i32,
    /// Which part of the loop it is.
    at: usize,
}
/// One loop, its way from 0 to 1.
#[derive(Clone, Copy)]
struct Curve {
    bow: f64,
    tall: f64,
    deep: f64,
    lean: f64,
}
impl Curve {
    fn at(self, t: f64) -> [f64; 3] {
        let (twice, once) = (2. * TAU * t, TAU * t);
        [
            t + self.bow * twice.m_sin(),
            -self.tall * once.m_cos(),
            -self.deep * twice.m_cos() - self.lean * once.m_cos(),
        ]
    }
    /// The nearest place on the curve itself, from one that is nearly right.
    fn nearest(self, [x, y]: [f64; 2], mut t: f64) -> f64 {
        for _ in 0..3 {
            let (s2, c2) = (2. * TAU * t).m_sin_cos();
            let (s1, c1) = (TAU * t).m_sin_cos();
            let off = [x - t - self.bow * s2, y + self.tall * c1];
            let pace = [1. + 2. * TAU * self.bow * c2, self.tall * TAU * s1];
            let turn = [
                -(4. * TAU * TAU) * self.bow * s2,
                self.tall * TAU * TAU * c1,
            ];
            let miss = off[0] * pace[0] + off[1] * pace[1];
            let rate = pace[0] * pace[0] + pace[1] * pace[1] - off[0] * turn[0] - off[1] * turn[1];
            if rate > 1e-3 {
                t += (miss / rate).clamp(-1. / PARTS as f64, 1. / PARTS as f64);
            }
        }
        t
    }
}
/// The parts of loops that come near each place of a cell of one stitch and row.
struct Table {
    near: Vec<Vec<Part>>,
    curve: Curve,
    gauge: f64,
    radius: f64,
    deep: f64,
}
impl Table {
    fn new(loops: Loops) -> Self {
        let [gauge, radius, bow, reach, deep, lean] = [
            loops.gauge,
            0.5 * loops.yarn,
            loops.bow,
            loops.reach,
            loops.deep,
            loops.lean,
        ]
        .map(f64::from);
        let curve = Curve {
            bow,
            tall: 0.5 * reach * gauge,
            deep,
            lean,
        };
        let point = |i: usize| curve.at(i as f64 / PARTS as f64);
        let size = 1. / CELLS as f64;
        // Half the diagonal of a small square.
        let slack = radius + 0.5 * size * 1_f64.m_hypot(gauge);
        let (far, tall) = (2 + bow as i32, 2 + reach as i32);
        let mut near = vec![vec![]; CELLS * CELLS];
        for (row, stitch) in (-tall..=tall).flat_map(|r| (-far..=far).map(move |s| (r, s))) {
            for at in 0..PARTS {
                let [a, b] = [point(at), point(at + 1)];
                let from = [
                    a[0] + f64::from(stitch),
                    a[1] + (f64::from(row) + 0.5) * gauge,
                    a[2],
                ];
                let way = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let part = Part {
                    from,
                    way,
                    square: way[0] * way[0] + way[1] * way[1],
                    stitch,
                    row,
                    at,
                };
                for (i, list) in near.iter_mut().enumerate() {
                    let middle = [
                        ((i % CELLS) as f64 + 0.5) * size,
                        ((i / CELLS) as f64 + 0.5) * size * gauge,
                    ];
                    if part.beside(middle).1 < slack * slack {
                        list.push(part);
                    }
                }
            }
        }
        Self {
            near,
            curve,
            gauge,
            radius,
            deep: deep + lean,
        }
    }
}
impl Part {
    /// Share of the way along it and squared distance of the nearest place.
    fn beside(&self, [x, y]: [f64; 2]) -> (f64, f64) {
        let to = [x - self.from[0], y - self.from[1]];
        let t = (to[0] * self.way[0] + to[1] * self.way[1]) / self.square.max(1e-12);
        let t = t.clamp(0., 1.);
        let off = [to[0] - t * self.way[0], to[1] - t * self.way[1]];
        (t, off[0] * off[0] + off[1] * off[1])
    }
}

/// `x` counts stitches and `y` rows, growing downward. `purl` turns the fabric around.
pub(crate) fn loops(
    x: &Field,
    y: &Field,
    purl: Option<&Field>,
    loops: Loops,
    output: KnitOutput,
) -> Result<Field, Error> {
    let table = &Table::new(loops);
    let (r2, lift) = (table.radius * table.radius, table.deep);
    let full = 2. * table.deep + table.radius;
    let [w, h] = x.dimensions();
    let [x, y] = &[x, y].map(|f| f.pixels().to_slice());
    let purl = purl.map(|f| f.pixels().to_slice());
    let purl = purl.as_deref();
    Field::parallel(w, h, |i| {
        let (x, y) = (f64::from(x[i]), f64::from(y[i]));
        let side = 1. - 2. * f64::from(purl.map_or(0., |p| p[i].clamp(0., 1.)));
        let (stitch, row) = (x.floor(), y.floor());
        let at = [x - stitch, (y - row) * table.gauge];
        let cell = |t: f64| ((t * CELLS as f64) as usize).min(CELLS - 1);
        let list = &table.near[cell(y - row) * CELLS + cell(x - stitch)];
        let mut best: Option<(f64, &Part, f64)> = None;
        for part in list {
            let (t, far) = part.beside(at);
            if far >= r2 {
                continue;
            }
            let height = side * (part.from[2] + t * part.way[2]) + (r2 - far).sqrt();
            if best.is_none_or(|b| height > b.0) {
                best = Some((height, part, t));
            }
        }
        let Some((_, part, t)) = best else {
            // Nothing lies here. Numbers go on as if a loop did.
            return match output {
                KnitOutput::Row => row as f32,
                KnitOutput::Stitch => stitch as f32,
                KnitOutput::Along => x as f32,
                _ => 0.,
            };
        };
        let own = [
            at[0] - f64::from(part.stitch),
            at[1] - (f64::from(part.row) + 0.5) * table.gauge,
        ];
        let t = table
            .curve
            .nearest(own, (part.at as f64 + t) / PARTS as f64);
        let on = table.curve.at(t);
        let off = [own[0] - on[0], own[1] - on[1]];
        let far = off[0] * off[0] + off[1] * off[1];
        let height = side * on[2] + (r2 - far).max(0.).sqrt();
        (match output {
            KnitOutput::Height => ((height + lift) / full).clamp(0., 1.),
            KnitOutput::Across => {
                let [ahead, behind] = [1e-4, -1e-4].map(|d| table.curve.at(t + d));
                let way = [ahead[0] - behind[0], ahead[1] - behind[1]];
                let turn = off[0] * way[1] - off[1] * way[0];
                (far.sqrt() / table.radius).min(1.).copysign(turn)
            }
            KnitOutput::Along => stitch + f64::from(part.stitch) + t,
            KnitOutput::Row => row + f64::from(part.row),
            KnitOutput::Stitch => stitch + f64::from(part.stitch),
        }) as f32
    })
}
