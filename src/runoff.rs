//! Drops that run over a height field: down a wall or a slope, around what sticks out,
//! slowly over ledges, into the low places of a floor.
use crate::mathlib::Math as _;
use crate::{
    Error, Field, Node, Run,
    field::random,
    pbr::{RgbField, Value},
    relief::soften,
};

/// Cells per side of the grid that carries the water, whatever size is rendered, so that
/// the paths stay the same.
const SIDE: usize = 1024;
const CELL: f64 = 1. / SIDE as f64;
/// Step of a drop in cells.
const STRIDE: f64 = 0.75;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Runoff {
    pub scale: f32,
    pub seed: u64,
    pub count: u32,
    /// Way of a drop until a third of it is left, in tile heights.
    pub length: f32,
    /// Size of a drop in tile heights. Finer relief does not steer it.
    pub drop: f32,
    /// 1 for a wall, 0 for a level floor.
    pub fall: f32,
    /// Direction of the fall, clockwise from right.
    pub degrees: f32,
    /// How strongly drops follow the way of earlier ones.
    pub join: f32,
    pub aspect: f32,
}

pub(crate) fn evaluate(node: &Node, w: u32, h: u32, run: &Run) -> Result<Value, Error> {
    let Node::Runoff {
        input,
        source,
        plan,
    } = node
    else {
        unreachable!("not a run of water")
    };
    // The way of a drop hangs on every bit of the ground, so that is made at one size.
    let run = run.still.as_deref().unwrap_or(run);
    let source = source.as_deref().map(|key| run.get(key).unwrap());
    let maps = plan.maps(run.get(input).unwrap(), source)?;
    RgbField::parallel(w, h, |i| {
        let [x, y] = [i % w as usize, i / w as usize];
        let at = |i: usize, n: u32| (i as f64 + 0.5) / f64::from(n) * SIDE as f64 - 0.5;
        let (x, y) = (at(x, w), at(y, h));
        std::array::from_fn(|c| read(&maps[c], x, y) as f32)
    })
    .map(Value::Color)
}

/// Bilinear value on the wrapped grid, with cell centers on whole numbers.
fn read(grid: &[f32], x: f64, y: f64) -> f64 {
    let (i, j) = (x.floor(), y.floor());
    let (fx, fy) = (x - i, y - j);
    let wrap = |v: f64| (v as i64).rem_euclid(SIDE as i64) as usize;
    let ([x0, x1], [y0, y1]) = ([wrap(i), wrap(i + 1.)], [wrap(j), wrap(j + 1.)]);
    let at = |x: usize, y: usize| f64::from(grid[y * SIDE + x]);
    (at(x0, y0) * (1. - fx) + at(x1, y0) * fx) * (1. - fy)
        + (at(x0, y1) * (1. - fx) + at(x1, y1) * fx) * fy
}
fn add(grid: &mut [f32], x: f64, y: f64, value: f64) {
    let (i, j) = (x.floor(), y.floor());
    let (fx, fy) = (x - i, y - j);
    let wrap = |v: f64| (v as i64).rem_euclid(SIDE as i64) as usize;
    let ([x0, x1], [y0, y1]) = ([wrap(i), wrap(i + 1.)], [wrap(j), wrap(j + 1.)]);
    for (x, y, share) in [
        (x0, y0, (1. - fx) * (1. - fy)),
        (x1, y0, fx * (1. - fy)),
        (x0, y1, (1. - fx) * fy),
        (x1, y1, fx * fy),
    ] {
        grid[y * SIDE + x] += (value * share) as f32;
    }
}

impl Runoff {
    /// Where water ran, where it stood and where it dried, each from 0 to 1.
    fn maps(&self, height: &Field, source: Option<&Field>) -> Result<[Vec<f32>; 3], Error> {
        let ground = Field::parallel(SIDE as u32, SIDE as u32, |i| {
            let [u, v] = [i % SIDE, i / SIDE].map(|n| (n as f64 + 0.5) * CELL);
            area(height, u, v)
        })?;
        let sigma = f64::from(self.drop) * 0.5;
        let ground = soften(&ground, sigma, self.aspect)?;
        let aspect = f64::from(self.aspect);
        let force = self.force(&ground);
        let mut ran = vec![0f32; SIDE * SIDE];
        let (mut stood, mut dried) = (ran.clone(), ran.clone());
        let (length, join) = (f64::from(self.length), f64::from(self.join));
        let fall = f64::from(self.fall);
        let (sin, cos) = crate::scatter::turn(f64::from(self.degrees));
        // Every drop starts somewhere, more of them where the source is strong.
        let springs = match source {
            None => None,
            Some(source) => {
                let mut sum = 0.;
                let mut sums = Vec::with_capacity(SIDE * SIDE);
                for i in 0..SIDE * SIDE {
                    let [u, v] = [i % SIDE, i / SIDE].map(|n| (n as f64 + 0.5) * CELL);
                    sum += f64::from(source.sample(u, v)?.clamp(0., 1.));
                    sums.push(sum);
                }
                Some(sums)
            }
        };
        // The longest way after which nothing is left.
        let steps = (6. * length / (CELL * STRIDE)).ceil().min(40_000.) as usize;
        for n in 0..self.count {
            let draw = |lane: u64| f64::from(random(self.seed, u64::from(n) * 8 + lane));
            let [mut x, mut y] = match &springs {
                None => [draw(0), draw(1)].map(|c| c * SIDE as f64 - 0.5),
                Some(sums) => {
                    let total = sums[sums.len() - 1];
                    if total <= 0. {
                        break;
                    }
                    let cell = sums.partition_point(|sum| *sum <= draw(0) * total);
                    let cell = cell.min(sums.len() - 1);
                    [
                        (cell % SIDE) as f64 + draw(1) - 0.5,
                        (cell / SIDE) as f64 + draw(2) - 0.5,
                    ]
                }
            };
            // Big drops get further. Their dirt goes with them.
            let mut water = 0.2 + 1.8 * draw(3) * draw(4);
            let reach = length * (0.15 + 2. * draw(6).m_powf(2.2));
            let (mut dirt, mut drift) = (0., draw(5) - 0.5);
            let mut way = [cos * fall, sin * fall];
            let (mut waited, mut spill) = (0., 0);
            for step in 0..steps {
                // Standing water levels the ground, and what is held too long spills over.
                let full = read(&stood, x, y);
                let level = if spill > 0 { 1. } else { full / (full + 90.) };
                let [px, py] = [0, 1].map(|c| {
                    let steer = read(&force[c], x, y);
                    steer + ([cos, sin][c] * fall - steer) * level
                });
                // On a floor a full place sends the next drop further.
                let [px, py] = if fall < 1. {
                    let rise = |dx: f64, dy: f64| {
                        read(&stood, x + dx, y + dy) - read(&stood, x - dx, y - dy)
                    };
                    let push = 0.03 * (1. - fall);
                    let pool = |rise: f64| rise / (4. + rise.abs());
                    [
                        px - push * 6. * pool(rise(3. / aspect, 0.)),
                        py - push * 6. * pool(rise(0., 3.)),
                    ]
                } else {
                    [px, py]
                };
                spill -= i32::from(spill > 0);
                // Wet ground pulls: look a little ahead on both sides.
                let long = way[0].m_hypot(way[1]).max(1e-6);
                let [dx, dy] = way.map(|c| c / long);
                let ahead = [x + 2.5 * dx / aspect, y + 2.5 * dy];
                let side = [-dy * 2. / aspect, dx * 2.];
                let wet = |s: f64| {
                    let film = read(&ran, ahead[0] + s * side[0], ahead[1] + s * side[1]);
                    film / (film + 1.5)
                };
                let pull = join * 1.6 * (wet(1.) - wet(-1.)) * fall.max(px.m_hypot(py)).min(1.);
                drift = drift * 0.97
                    + (random(self.seed ^ 0x5bd1, (u64::from(n) << 20) + step as u64) as f64 - 0.5)
                        * 0.035;
                let turn = pull + drift * fall;
                let speed = px.m_hypot(py);
                way = [
                    way[0] * 0.55 + 0.45 * (px - dy * turn),
                    way[1] * 0.55 + 0.45 * (py + dx * turn),
                ];
                let long = way[0].m_hypot(way[1]);
                // Slow water stands, and more of it dries in the same place.
                let slow = (0.12 / (speed + 0.02)).min(4.);
                add(&mut ran, x, y, water * STRIDE);
                add(&mut stood, x, y, water * slow * STRIDE);
                let lost = water * (CELL * STRIDE / reach) * (0.6 + slow);
                water -= lost;
                dirt += 0.02 * STRIDE;
                // The last of a drop leaves most of it.
                let left = dirt * (lost / (water + lost)).min(1.) * (0.3 + 0.12 / (water + 0.05));
                dirt -= left;
                add(&mut dried, x, y, left);
                // Held where the ground is level or a ledge stops it.
                let held = long < 0.05 || speed < 0.05 / (0.3 + water);
                waited = if held { waited + 1. } else { waited * 0.9 };
                if water < 0.04 {
                    break;
                }
                if waited > 8. {
                    add(&mut stood, x, y, water * 8.);
                    if fall < 0.2 {
                        break;
                    }
                    (waited, spill) = (0., 14);
                    water *= 0.8;
                    way = [cos * fall, sin * fall];
                }
                let long = long.max(1e-6);
                x += STRIDE * way[0] / long / aspect;
                y += STRIDE * way[1] / long;
            }
            add(&mut stood, x, y, water * 40.);
            add(&mut dried, x, y, dirt * 0.06);
        }
        // Standing water spreads around the place where it came to rest. One drop leaves a
        // faint line, ten in the same way a full stream.
        let side = SIDE as u32;
        let soft = |grid: Vec<f32>, wide: f32, full: f32| -> Result<Vec<f32>, Error> {
            let sigma = (self.drop * wide).max(0.0012);
            let full = full / (sigma * SIDE as f32);
            let field = soften(
                &Field::new(side, side, grid)?,
                f64::from(sigma),
                self.aspect,
            )?;
            let share = |v: &f32| 1. - (-v.max(0.) / full).m_exp();
            Ok(field.pixels().iter().map(share).collect())
        };
        Ok([
            soft(ran, 0.4, 0.6)?,
            soft(stood, 0.7, 1.5)?,
            soft(dried, 0.45, 0.08)?,
        ])
    }

    /// What pulls a drop at each cell: gravity along the surface.
    fn force(&self, ground: &Field) -> [Vec<f32>; 2] {
        let pixels = ground.pixels();
        let (sin, cos) = crate::scatter::turn(f64::from(self.degrees));
        let fall = f64::from(self.fall).clamp(0., 1.);
        // Gravity in the frame of the tile: along it and into it.
        let into = (1. - fall * fall).sqrt();
        let along = [cos * fall, sin * fall];
        let slope = f64::from(self.scale) * SIDE as f64 / 2.;
        let mut force = [vec![0f32; SIDE * SIDE], vec![0f32; SIDE * SIDE]];
        for y in 0..SIDE {
            for x in 0..SIDE {
                let at = |x: usize, y: usize| f64::from(pixels[y % SIDE * SIDE + x % SIDE]);
                let hx = (at(x + 1, y) - at(x + SIDE - 1, y)) * slope / f64::from(self.aspect);
                let hy = (at(x, y + 1) - at(x, y + SIDE - 1)) * slope;
                // n = (-hx, -hy, 1) / |n|; what is left of g beside its part along n.
                let size = hx * hx + hy * hy + 1.;
                let press = (-hx * along[0] - hy * along[1] - into) / size;
                force[0][y * SIDE + x] = (along[0] + press * hx) as f32;
                force[1][y * SIDE + x] = (along[1] + press * hy) as f32;
            }
        }
        force
    }
}

/// Mean of a field over one cell of the grid.
fn area(field: &Field, u: f64, v: f64) -> f32 {
    let [w, h] = field.dimensions();
    let [nx, ny] = [w, h].map(|n| (n as usize / SIDE).clamp(1, 8));
    let mut sum = 0.;
    for j in 0..ny {
        for i in 0..nx {
            let at = |i: usize, n: usize| ((i as f64 + 0.5) / n as f64 - 0.5) * CELL;
            sum += field.sample(u + at(i, nx), v + at(j, ny)).unwrap_or(0.);
        }
    }
    sum / (nx * ny) as f32
}
