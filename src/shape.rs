//! Shapes with a relief of their own, for stamps and masks. Edges are averaged over the
//! texel; the inside is read at its center.
use crate::mathlib::Math as _;
use crate::{Error, Field};
use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outline {
    Disc,
    Square,
    Capsule,
    Polygon,
    Star,
    Cross,
    Crescent,
    Drop,
}

/// How height runs from the edge to the middle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Top {
    Flat,
    Slope,
    Dome,
    Parabola,
    Bell,
    /// From left to right.
    Wedge,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub outline: Outline,
    pub top: Top,
    pub size: f32,
    pub stretch: [f32; 2],
    pub degrees: f32,
    pub center: [f32; 2],
    /// Corners of a polygon or star; 0 is 6 and 5.
    pub sides: u32,
    /// Waist of a star, arms of a cross, thickness of a capsule or crescent.
    pub inner: f32,
    /// Share of the outline that is cut out of the middle.
    pub hollow: f32,
    /// Share of the way to the middle over which the edge rises.
    pub soft: f32,
    /// Give the coverage instead of the height.
    pub mask: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CubeOutput {
    Shade,
    Mask,
    /// 1/3 on top, 2/3 on the left side, 1 on the right one, 0 around.
    Face,
    U,
    V,
    /// How far the surface comes towards the viewer.
    Height,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cube {
    /// Turn around the upright axis.
    pub degrees: f32,
    /// How far from above it is seen: 0 level, 90 straight down.
    pub tilt: f32,
    pub size: f32,
    pub bevel: f32,
    pub roll: f32,
    pub center: [f32; 2],
    /// Top, left and right: shade at the upper edge, and what is added to the lower one.
    pub shades: [f32; 3],
    pub ramps: [f32; 3],
    pub output: CubeOutput,
}

/// Points per side of a texel that an edge crosses.
const FINE: usize = 8;

/// Read a picture whose edges are sharp. `at` gives a value and which part of it a point
/// belongs to; texels where the parts differ are averaged.
fn render(
    [w, h]: [u32; 2],
    blend: bool,
    at: impl Fn([f64; 2]) -> (f64, u32) + Sync,
) -> Result<Field, Error> {
    let size = [f64::from(w), f64::from(h)];
    Field::parallel(w, h, |i| {
        let texel = [(i % w as usize) as f64, (i / w as usize) as f64];
        let point = |dx: f64, dy: f64| at([(texel[0] + dx) / size[0], (texel[1] + dy) / size[1]]);
        let (value, part) = point(0.5, 0.5);
        if !blend {
            return value as f32;
        }
        let edges = [0., 0.5, 1.];
        let mut around = edges.iter().flat_map(|&y| edges.map(|x| (x, y)));
        if around.all(|(x, y)| point(x, y).1 == part) {
            return value as f32;
        }
        let fine = FINE as f64;
        let sum: f64 = (0..FINE * FINE)
            .map(|k| {
                let [x, y] = [k % FINE, k / FINE].map(|n| (n as f64 + 0.5) / fine);
                point(x, y).0
            })
            .sum();
        (sum / (fine * fine)) as f32
    })
}

/// Offsets to the copies of a point that a shape of this reach can cover.
fn copies(point: [f64; 2], center: [f32; 2], reach: f64) -> impl Iterator<Item = [f64; 2]> {
    let near: [f64; 2] = std::array::from_fn(|a| {
        let d = point[a] - f64::from(center[a]);
        d - d.round()
    });
    let far = (reach - 0.5).ceil().max(0.) as i32;
    (-far..=far).flat_map(move |y| {
        (-far..=far).map(move |x| [near[0] + f64::from(x), near[1] + f64::from(y)])
    })
}

impl Shape {
    pub(crate) fn render(&self, w: u32, h: u32) -> Result<Field, Error> {
        let (sin, cos) = crate::scatter::turn(f64::from(self.degrees));
        let radius = f64::from(self.size) / 2.;
        let stretch = self.stretch.map(f64::from);
        let reach = radius * stretch[0].max(stretch[1]) * std::f64::consts::SQRT_2;
        render([w, h], true, |point| {
            let mut best = (0., 0);
            for [x, y] in copies(point, self.center, reach) {
                // Turning the shape clockwise reads it counterclockwise.
                let p = [
                    (cos * x + sin * y) / radius / stretch[0],
                    (cos * y - sin * x) / radius / stretch[1],
                ];
                let rise = 1. - self.gauge(p);
                if let Some(height) = self.height(p, rise)
                    && (best.1 == 0 || height > best.0)
                {
                    best = (if self.mask { 1. } else { height }, 1);
                }
            }
            best
        })
    }

    /// 0 in the middle and 1 on the outline, straight in between.
    fn gauge(&self, [x, y]: [f64; 2]) -> f64 {
        let inner = f64::from(self.inner);
        // Angle from straight up, folded into half a corner.
        let fold = |n: u32| {
            let half = PI / f64::from(n);
            let turn = x.m_atan2(-y).rem_euclid(2. * half);
            (x.m_hypot(y), turn.min(2. * half - turn), half)
        };
        let sides = |other| if self.sides == 0 { other } else { self.sides };
        match self.outline {
            Outline::Disc => x.m_hypot(y),
            Outline::Square => x.abs().max(y.abs()),
            Outline::Capsule => (x.abs() - (1. - inner)).max(0.).m_hypot(y) / inner,
            Outline::Polygon => {
                let (r, turn, half) = fold(sides(6));
                r * (half - turn).m_cos() / half.m_cos()
            }
            Outline::Star => {
                let (r, turn, half) = fold(sides(5));
                let (s, c) = half.m_sin_cos();
                // The straight edge from the tip to the waist.
                let (across, along) = turn.m_sin_cos();
                r * (across * (1. - inner * c) / (inner * s) + along)
            }
            Outline::Cross => {
                let (x, y) = (x.abs(), y.abs());
                x.max(y / inner).min(y.max(x / inner))
            }
            Outline::Crescent => {
                let thick = 1.4 * inner;
                let bite = (1. - thick / 2.).max(0.85);
                let from = thick - 1. + bite;
                let rise = (1. - x.m_hypot(y)).min((x - from).m_hypot(y) - bite);
                1. - rise / (thick / 2.)
            }
            Outline::Drop => {
                // A ball at the bottom under a cone with its tip at the top.
                const BALL: f64 = 0.6;
                let (across, up) = (x.abs(), 1. - BALL - y);
                let tall = 2. - BALL;
                let b = BALL / tall;
                let a = (1. - b * b).sqrt();
                let k = a * up - b * across;
                let out = if k < 0. {
                    across.m_hypot(up) - BALL
                } else if k > a * tall {
                    across.m_hypot(up - tall)
                } else {
                    a * across + b * up - BALL
                };
                1. + out / BALL
            }
        }
    }

    /// Height where the point is on the shape. `rise` is 0 on the outline, 1 in the middle.
    fn height(&self, [x, _]: [f64; 2], rise: f64) -> Option<f64> {
        let wall = 1. - f64::from(self.hollow);
        if rise < 0. || rise > wall {
            return None;
        }
        // Across the wall of a hollow shape, up and down again.
        let rise = if wall < 1. {
            1. - (2. * rise / wall - 1.).abs()
        } else {
            rise
        };
        let t = 1. - rise;
        let height = match self.top {
            Top::Flat => 1.,
            Top::Slope => rise,
            Top::Dome => (1. - t * t).max(0.).sqrt(),
            Top::Parabola => 1. - t * t,
            Top::Bell => {
                let end = (-4.5_f64).m_exp();
                ((-4.5 * t * t).m_exp() - end) / (1. - end)
            }
            Top::Wedge => ((x + 1.) / 2.).clamp(0., 1.),
        };
        let soft = f64::from(self.soft);
        let edge = if soft > 0. { (rise / soft).min(1.) } else { 1. };
        Some(height * edge * edge * (3. - 2. * edge))
    }
}

/// Where a line of sight meets the cube: face, place on it, distance and what each face
/// adds to the shade.
struct Hit {
    face: u32,
    uv: [f64; 2],
    near: f64,
    parts: [f64; 3],
    /// Way from the upper to the lower edge of each face.
    down: [f64; 3],
}

impl Cube {
    pub(crate) fn render(&self, w: u32, h: u32) -> Result<Field, Error> {
        let (roll_sin, roll_cos) = crate::scatter::turn(f64::from(self.roll));
        // The ball around the cube is as wide as `size`, so no turn leaves it.
        let half = f64::from(self.size) / 2. / 3_f64.sqrt();
        let view = View::new(self);
        let exact = matches!(
            self.output,
            CubeOutput::Face | CubeOutput::U | CubeOutput::V
        );
        render([w, h], !exact, |point| {
            let mut best: (f64, u32) = (0., 0);
            for [x, y] in copies(point, self.center, half * 3_f64.sqrt()) {
                let p = [roll_cos * x + roll_sin * y, roll_cos * y - roll_sin * x];
                let Some(hit) = view.meet(p.map(|x| x / half)) else {
                    continue;
                };
                let value = match self.output {
                    CubeOutput::Shade => (0..3)
                        .map(|k| {
                            let ramp = f64::from(self.ramps[k]) * hit.down[k];
                            hit.parts[k] * (f64::from(self.shades[k]) + ramp)
                        })
                        .sum(),
                    CubeOutput::Mask => 1.,
                    CubeOutput::Face => f64::from(hit.face) / 3.,
                    CubeOutput::U => hit.uv[0],
                    CubeOutput::V => hit.uv[1],
                    CubeOutput::Height => (0.5 + hit.near / 2. / 3_f64.sqrt()).clamp(0., 1.),
                };
                best = (value, hit.face);
            }
            best
        })
    }
}

/// The cube from -1 to 1 on its own axes: up, and towards the left and right sides.
struct View {
    /// Rows: screen right, screen down and towards the viewer, in cube axes.
    right: [f64; 3],
    down: [f64; 3],
    near: [f64; 3],
    bevel: f64,
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl View {
    fn new(cube: &Cube) -> Self {
        // The two sides in view, whichever quarter the cube is turned to.
        let turn = f64::from(cube.degrees).rem_euclid(90.).to_radians();
        let (ts, tc) = f64::from(cube.tilt).to_radians().m_sin_cos();
        // Normals of the left and right side on the ground, x to the right and y away.
        let left = [-(PI / 2. - turn).m_sin(), -(PI / 2. - turn).m_cos()];
        let right = [turn.m_sin(), -turn.m_cos()];
        let axis = |up: f64, [x, y]: [f64; 2]| {
            // Screen right, down and near of a direction in space.
            [x, -y * ts - up * tc, up * ts - y * tc]
        };
        let axes = [axis(1., [0., 0.]), axis(0., left), axis(0., right)];
        let row = |a: usize| [axes[0][a], axes[1][a], axes[2][a]];
        Self {
            right: row(0),
            down: row(1),
            near: row(2),
            bevel: f64::from(cube.bevel).min(0.999),
        }
    }

    fn meet(&self, [x, y]: [f64; 2]) -> Option<Hit> {
        let from: [f64; 3] = std::array::from_fn(|a| x * self.right[a] + y * self.down[a]);
        let at = |t: f64| -> [f64; 3] { std::array::from_fn(|a| from[a] + t * self.near[a]) };
        // Slabs: the last way in from the viewer's side.
        let (mut enter, mut leave, mut first) = (f64::INFINITY, f64::NEG_INFINITY, 0);
        for a in 0..3 {
            if self.near[a].abs() < 1e-9 {
                if from[a].abs() > 1. {
                    return None;
                }
                continue;
            }
            let ends = [1., -1.].map(|s| (s - from[a]) / self.near[a]);
            let (front, back) = (ends[0].max(ends[1]), ends[0].min(ends[1]));
            if front < enter {
                (enter, first) = (front, a);
            }
            leave = leave.max(back);
        }
        if enter < leave {
            return None;
        }
        let mut parts = [0.; 3];
        parts[first] = 1.;
        let mut t = enter;
        if self.bevel > 0. {
            // Walk to the rounded box. Its distance is exact outside, so steps are safe.
            let core = 1. - self.bevel;
            let out = |p: [f64; 3]| p.map(|x| (x.abs() - core).max(0.));
            let mut found = false;
            for _ in 0..64 {
                let o = out(at(t));
                let gap = dot(o, o).sqrt() - self.bevel;
                if gap < 1e-4 {
                    found = true;
                    break;
                }
                t -= gap;
                if t < leave {
                    break;
                }
            }
            if !found {
                return None;
            }
            let o = out(at(t));
            let total = dot(o, o).max(1e-12);
            parts = o.map(|x| x * x / total);
            first = (0..3)
                .max_by(|&a, &b| parts[a].total_cmp(&parts[b]))
                .unwrap_or(0);
        }
        let [up, left, right] = at(t).map(|x| x.clamp(-1., 1.));
        let share = |x: f64| (1. + x) / 2.;
        let down = [share(left), share(-up), share(-up)];
        let across = if first == 2 { -left } else { right };
        Some(Hit {
            face: first as u32 + 1,
            uv: [share(across), down[first]],
            near: t,
            parts,
            down,
        })
    }
}
