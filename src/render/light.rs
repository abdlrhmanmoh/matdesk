//! Where light comes from: lamps, which are glowing rectangles, and the sky around.
use super::surface::bright;
use crate::mathlib::Math as _;
use crate::model::vector::{V, add, cross, dot, length, mul, sub, unit};
use std::f32::consts::{PI, TAU};

/// A soft box in front of the scene.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lamp {
    /// Around the thing in degrees, 0 from the front, 90 from its right.
    pub yaw: f32,
    /// Height in degrees, 90 from straight above.
    pub pitch: f32,
    /// From the middle of the picture, in meters; 0 fits the thing.
    pub distance: f32,
    /// Width and height in meters; 0 fits the distance.
    pub size: [f32; 2],
    /// 1 makes a white surface that faces it just white.
    pub strength: f32,
    /// Color as a temperature: 3000 a warm bulb, 5500 noon, 8000 shade.
    pub kelvin: f32,
}
impl Default for Lamp {
    fn default() -> Self {
        Self {
            yaw: -45.,
            pitch: 45.,
            distance: 0.,
            size: [0.; 2],
            strength: 2.,
            kelvin: 5500.,
        }
    }
}

/// Light around the scene.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Sky {
    /// Soft gray, brighter above.
    #[default]
    Studio,
    /// Blue without a sun; a far lamp is one.
    Day,
    Overcast,
    /// Low warm light on one side.
    Evening,
    None,
    /// A picture of a whole surrounding.
    Picture(std::sync::Arc<Panorama>),
}
impl Sky {
    pub const NAMES: [&str; 5] = ["studio", "day", "overcast", "evening", "none"];
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "studio" => Self::Studio,
            "day" => Self::Day,
            "overcast" => Self::Overcast,
            "evening" => Self::Evening,
            "none" => Self::None,
            _ => return None,
        })
    }
    fn light(&self, way: V) -> V {
        let mix = |a: V, b: V, t: f32| -> V { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t) };
        let smooth = |low: f32, high: f32, x: f32| {
            let t = ((x - low) / (high - low)).clamp(0., 1.);
            t * t * (3. - 2. * t)
        };
        let up = way[1];
        match self {
            Self::None => [0.; 3],
            Self::Studio => mix(
                [0.08, 0.077, 0.074],
                [0.36, 0.372, 0.39],
                smooth(-0.6, 0.9, up),
            ),
            Self::Overcast => {
                let sky = (1. + 2. * up.max(0.)) / 3.;
                mix(
                    [0.16, 0.15, 0.14],
                    [sky, sky, 1.04 * sky],
                    smooth(-0.04, 0.04, up),
                )
            }
            Self::Day => {
                let high = 1. - (1. - up.max(0.)).m_powi(4);
                let sky = mix([0.62, 0.74, 0.9], [0.11, 0.24, 0.58], high);
                mix([0.2, 0.18, 0.155], sky, smooth(-0.03, 0.03, up))
            }
            Self::Evening => {
                let high = 1. - (1. - up.max(0.)).m_powi(3);
                let side =
                    0.5 + 0.5 * way[0] / (way[0] * way[0] + way[2] * way[2]).max(1e-9).sqrt();
                let low = mix([0.2, 0.2, 0.32], [1.3, 0.62, 0.28], side * side * side);
                let sky = mix(low, [0.07, 0.1, 0.22], high);
                mix([0.06, 0.05, 0.05], sky, smooth(-0.03, 0.03, up))
            }
            Self::Picture(p) => p.light(way),
        }
    }
}

/// Linear light in every direction, from a Radiance `.hdr` file.
pub struct Panorama {
    size: [usize; 2],
    texels: Vec<V>,
    name: String,
}
impl PartialEq for Panorama {
    fn eq(&self, other: &Self) -> bool {
        self.size == other.size && self.texels == other.texels
    }
}
impl std::fmt::Debug for Panorama {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}
impl Panorama {
    pub fn read(path: &std::path::Path) -> Result<Self, String> {
        let data = std::fs::read(path).map_err(|e| e.to_string())?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        Self::parse(&data, &name)
    }
    /// The format of G. Ward: a head of text, then rows of a shared exponent and three
    /// numbers, each row packed by itself.
    pub fn parse(data: &[u8], name: &str) -> Result<Self, String> {
        const DAMAGED: &str = "the .hdr file is damaged";
        if !data.starts_with(b"#?") {
            return Err("a sky picture is a Radiance .hdr file; convert .exr first".into());
        }
        let mut at = 0;
        let mut line = || -> Result<&[u8], String> {
            let rest = &data[at..];
            let end = rest.iter().position(|b| *b == b'\n').ok_or(DAMAGED)?;
            at += end + 1;
            Ok(&rest[..end])
        };
        while !line()?.is_empty() {}
        let size = std::str::from_utf8(line()?).map_err(|_| DAMAGED)?;
        let size: Vec<&str> = size.split_whitespace().collect();
        let ["-Y", h, "+X", w] = size[..] else {
            return Err("this .hdr file is turned or mirrored; save it the usual way".into());
        };
        let side = |n: &str| n.parse().ok().filter(|n| (8..=16384).contains(n));
        let (w, h): (usize, usize) = side(w).zip(side(h)).ok_or(DAMAGED)?;
        let mut rest = data[at..].iter().copied();
        let mut next = || rest.next().ok_or(DAMAGED);
        let mut texels = Vec::with_capacity(w * h);
        let mut row = vec![[0_u8; 4]; w];
        for _ in 0..h {
            let first = [next()?, next()?, next()?, next()?];
            if first[..2] != [2, 2] || (usize::from(first[2]) << 8 | usize::from(first[3])) != w {
                // Plain texels.
                row[0] = first;
                for texel in &mut row[1..] {
                    *texel = [next()?, next()?, next()?, next()?];
                }
            } else {
                for channel in 0..4 {
                    let mut x = 0;
                    while x < w {
                        let n = usize::from(next()?);
                        let (run, value) = match n > 128 {
                            true => (n - 128, Some(next()?)),
                            false => (n, None),
                        };
                        if run == 0 || x + run > w {
                            return Err(DAMAGED.into());
                        }
                        for texel in &mut row[x..x + run] {
                            texel[channel] = value.map_or_else(&mut next, Ok)?;
                        }
                        x += run;
                    }
                }
            }
            texels.extend(row.iter().map(|[r, g, b, e]| {
                let scale = match e {
                    0 => 0.,
                    e => 2_f32.m_powi(i32::from(*e) - 136),
                };
                [r, g, b].map(|x| f32::from(*x) * scale)
            }));
        }
        Ok(Self {
            size: [w, h],
            texels,
            name: name.into(),
        })
    }
    fn light(&self, way: V) -> V {
        let [w, h] = self.size;
        let [u, v] = place(way);
        let (x, y) = (u * w as f32 - 0.5, v * h as f32 - 0.5);
        let (i, j) = (x.floor(), y.floor());
        let at = |i: i64, j: i64| {
            let i = i.rem_euclid(w as i64) as usize;
            self.texels[j.clamp(0, h as i64 - 1) as usize * w + i]
        };
        let (s, t) = (x - i, y - j);
        let (i, j) = (i as i64, j as i64);
        let row = |j| add(mul(at(i, j), 1. - s), mul(at(i + 1, j), s));
        add(mul(row(j), 1. - t), mul(row(j + 1), t))
    }
}
/// Where a direction lies on a panorama, its middle in front.
fn place([x, y, z]: V) -> [f32; 2] {
    let u = 0.5 + x.m_atan2(-z) / TAU;
    [u, y.clamp(-1., 1.).m_acos() / PI]
}
fn direction([u, v]: [f32; 2]) -> V {
    let (s, c) = ((u - 0.5) * TAU).m_sin_cos();
    let (r, y) = (v * PI).m_sin_cos();
    [r * s, y, -r * c]
}

/// Cells of the sky that are chosen by how bright they are.
const CELLS: [usize; 2] = [256, 128];

/// The sky with what it takes to look for its bright places.
pub(super) struct Around {
    sky: Sky,
    turn: [f32; 2],
    strength: f32,
    /// Sum of all cells up to each, by row, and of all rows; from 0 to 1.
    cells: Vec<f32>,
    rows: Vec<f32>,
    /// Mean light from all around.
    pub level: f32,
}
impl Around {
    pub fn new(sky: Sky, turn: f32, strength: f32) -> Self {
        let [w, h] = CELLS;
        let (s, c) = turn.to_radians().m_sin_cos();
        let mut around = Self {
            sky,
            turn: [s, c],
            strength,
            cells: Vec::with_capacity(w * h),
            rows: Vec::with_capacity(h),
            level: 0.,
        };
        let fine = match &around.sky {
            Sky::Picture(p) => p.size[0].div_ceil(w).clamp(1, 32),
            _ => 1,
        };
        let mut all = 0.;
        for y in 0..h {
            let start = around.cells.len();
            let mut sum = 0.;
            for x in 0..w {
                let mut light = 0.;
                for k in 0..fine * fine {
                    let at = [x * fine + k % fine, y * fine + k / fine];
                    let u = (at[0] as f32 + 0.5) / (w * fine) as f32;
                    let v = (at[1] as f32 + 0.5) / (h * fine) as f32;
                    // The sky as it lies in its picture: turned only when it is read.
                    light += bright(around.sky.light(direction([u, v])));
                }
                sum += light / (fine * fine) as f32;
                around.cells.push(sum);
            }
            for cell in &mut around.cells[start..] {
                *cell = if sum > 0. { *cell / sum } else { 0. };
            }
            all += sum * (PI * (y as f32 + 0.5) / h as f32).m_sin();
            around.rows.push(all);
        }
        for row in &mut around.rows {
            *row = if all > 0. { *row / all } else { 0. };
        }
        around.level = strength * all * PI / 2. / (w * h) as f32;
        around
    }
    fn turned(&self, [x, y, z]: V, back: f32) -> V {
        let [s, c] = [self.turn[0] * back, self.turn[1]];
        [c * x + s * z, y, c * z - s * x]
    }
    pub fn light(&self, way: V) -> V {
        mul(self.sky.light(self.turned(way, -1.)), self.strength)
    }
    pub fn dark(&self) -> bool {
        self.level <= 0.
    }
    /// How likely `choose` takes this direction.
    pub fn density(&self, way: V) -> f32 {
        if self.dark() {
            return 0.;
        }
        let [w, h] = CELLS;
        let [u, v] = place(self.turned(way, -1.));
        let x = ((u * w as f32) as usize).min(w - 1);
        let y = ((v * h as f32) as usize).min(h - 1);
        let step = |list: &[f32], i: usize| list[i] - if i > 0 { list[i - 1] } else { 0. };
        let chance = step(&self.cells[y * w..(y + 1) * w], x) * step(&self.rows, y);
        let sin = (v * PI).m_sin().max(1e-4);
        chance * (w * h) as f32 / (TAU * PI * sin)
    }
    pub fn choose(&self, [a, b]: [f32; 2]) -> V {
        let [w, h] = CELLS;
        let find = |list: &[f32], x: f32| {
            let i = list.partition_point(|sum| *sum <= x).min(list.len() - 1);
            let low = if i > 0 { list[i - 1] } else { 0. };
            (i, ((x - low) / (list[i] - low).max(1e-12)).clamp(0., 1.))
        };
        let (y, t) = find(&self.rows, b);
        let (x, s) = find(&self.cells[y * w..(y + 1) * w], a);
        let way = direction([(x as f32 + s) / w as f32, (y as f32 + t) / h as f32]);
        self.turned(way, 1.)
    }
}

/// A lamp in its place.
pub(super) struct Panel {
    middle: V,
    /// Half sides.
    sides: [V; 2],
    /// Where it shines.
    ahead: V,
    area: f32,
    pub light: V,
    pub strength: f32,
}
impl Panel {
    pub fn new(lamp: &Lamp, target: V, usual: f32) -> Self {
        let (sy, cy) = lamp.yaw.to_radians().m_sin_cos();
        let (sx, cx) = lamp.pitch.to_radians().m_sin_cos();
        let from = [sy * cx, sx, cy * cx];
        let far = if lamp.distance > 0. {
            lamp.distance
        } else {
            usual
        };
        let size = lamp.size.map(|s| if s > 0. { s } else { 0.6 * far });
        let right = match cx.abs() < 1e-3 {
            true => [cy, 0., -sy],
            false => unit([from[2], 0., -from[0]]),
        };
        let area = size[0] * size[1];
        // As bright at the target as a disc of this size.
        let disc = area / PI;
        let light = lamp.strength * (far * far + disc) / disc;
        Self {
            middle: add(target, mul(from, far)),
            sides: [
                mul(right, 0.5 * size[0]),
                mul(cross(from, right), 0.5 * size[1]),
            ],
            ahead: mul(from, -1.),
            area,
            light: mul(warmth(lamp.kelvin), light),
            strength: lamp.strength,
        }
    }
    /// A place on it: the way there, how far, and how likely among all directions.
    pub fn choose(&self, from: V, [a, b]: [f32; 2]) -> Option<(V, f32, f32)> {
        let on = add(
            self.middle,
            add(
                mul(self.sides[0], 2. * a - 1.),
                mul(self.sides[1], 2. * b - 1.),
            ),
        );
        let way = sub(on, from);
        let far = length(way);
        let way = mul(way, 1. / far.max(1e-20));
        let facing = -dot(way, self.ahead);
        (facing > 1e-4).then(|| (way, far, far * far / (facing * self.area)))
    }
    /// How far away a ray meets it, and how likely `choose` takes that direction.
    pub fn met(&self, from: V, way: V) -> Option<(f32, f32)> {
        let facing = -dot(way, self.ahead);
        if facing <= 1e-4 {
            return None;
        }
        let far = -dot(sub(self.middle, from), self.ahead) / facing;
        let on = sub(add(from, mul(way, far)), self.middle);
        let inside = |s: V| dot(on, s).abs() <= dot(s, s);
        (far > 0. && self.sides.into_iter().all(inside))
            .then(|| (far, far * far / (facing * self.area)))
    }
}

/// Color of a glowing body, as bright as white. The curve of Kim and others, 2002.
fn warmth(kelvin: f32) -> V {
    let t = 1000. / kelvin.clamp(1700., 20000.);
    let cubic = |[a, b, c, d]: V4, x: f32| ((a * x + b) * x + c) * x + d;
    let x = match kelvin < 4000. {
        true => cubic([-0.266_123_9, -0.234_358_9, 0.877_695_6, 0.179_910], t),
        false => cubic([-3.025_846_9, 2.107_037_9, 0.222_634_7, 0.240_390], t),
    };
    let y = match kelvin {
        k if k < 2222. => cubic([-1.106_381_4, -1.348_110_2, 2.185_558_3, -0.202_196_83], x),
        k if k < 4000. => cubic([-0.954_947_6, -1.374_185_9, 2.091_37, -0.167_488_67], x),
        _ => cubic([3.081_758, -5.873_387, 3.751_13, -0.370_014_83], x),
    };
    let (x, z) = (x / y, (1. - x - y) / y);
    [
        3.240_97 * x - 1.537_383 - 0.498_611 * z,
        -0.969_244 * x + 1.875_968 + 0.041_555 * z,
        0.055_63 * x - 0.203_977 + 1.056_972 * z,
    ]
    .map(|c| c.max(0.))
}
type V4 = [f32; 4];

#[cfg(test)]
mod tests {
    use super::super::random::Dice;
    use super::*;

    fn any(dice: &mut Dice) -> V {
        let [a, b] = dice.pair();
        let z = 1. - 2. * b;
        let (s, c) = (TAU * a).m_sin_cos();
        let r = (1. - z * z).max(0.).sqrt();
        [r * s, z, r * c]
    }
    #[test]
    fn the_sky_is_looked_for_where_it_is_bright() {
        for (sky, turn) in [(Sky::Studio, 0.), (Sky::Evening, 70.), (Sky::Day, 0.)] {
            let around = Around::new(sky, turn, 1.5);
            let (mut chances, mut chosen, mut plain) = (0., 0., 0.);
            const N: u32 = 1 << 14;
            for i in 0..N {
                let way = any(&mut Dice::new(3, i));
                chances += around.density(way) * 4. * PI;
                plain += bright(around.light(way)) * 4. * PI;
                let way = around.choose(Dice::new(4, i).pair());
                assert!((length(way) - 1.).abs() < 1e-4);
                chosen += bright(around.light(way)) / around.density(way);
            }
            let [chances, chosen, plain] = [chances, chosen, plain].map(|x| x / N as f32);
            assert!((chances - 1.).abs() < 0.01, "{chances}");
            assert!((chosen / plain - 1.).abs() < 0.02, "{chosen} {plain}");
            assert!((around.level * 4. * PI / plain - 1.).abs() < 0.02);
        }
    }
    #[test]
    fn a_lamp_of_strength_one_makes_white_white() {
        for size in [0.2, 1., 3.] {
            let lamp = Lamp {
                strength: 1.,
                size: [size; 2],
                kelvin: 6500.,
                ..Lamp::default()
            };
            let panel = Panel::new(&lamp, [1., 2., 3.], 2.);
            let mut sum = 0.;
            for i in 0..1024 {
                let (way, far, chance) =
                    panel.choose([1., 2., 3.], Dice::new(1, i).pair()).unwrap();
                let met = panel.met([1., 2., 3.], way).unwrap();
                assert!((met.0 / far - 1.).abs() < 1e-3 && (met.1 / chance - 1.).abs() < 1e-3);
                sum += bright(panel.light) * -dot(way, panel.ahead) / chance / PI / 1024.;
            }
            assert!((sum - 1.).abs() < 0.03, "{size}: {sum}");
        }
    }
    #[test]
    fn warm_lamps_are_red_and_cold_ones_blue() {
        let [r, g, b] = warmth(6500.);
        assert!((r - 1.).abs() < 0.06 && (g - 1.).abs() < 0.06 && (b - 1.).abs() < 0.06);
        let [r, _, b] = warmth(3000.);
        assert!(r > 3. * b);
        for kelvin in [1700., 2221., 2223., 3999., 4001., 9000., 20000.] {
            assert!((bright(warmth(kelvin)) - 1.).abs() < 0.02, "{kelvin}");
        }
    }
    #[test]
    fn a_panorama_is_read_packed_and_plain() {
        let head = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 8 +X 8\n";
        let mut plain = head.to_vec();
        let mut packed = head.to_vec();
        for y in 0..8_u8 {
            packed.extend([2, 2, 0, 8]);
            for value in [128, 64, 10 * y, 129] {
                packed.extend([128 + 5, value, 3, value, value, value]);
            }
            plain.extend([128, 64, 10 * y, 129].repeat(8));
        }
        let [a, b] = [plain, packed].map(|d| Panorama::parse(&d, "a.hdr").unwrap());
        assert_eq!(a, b);
        assert_eq!(a.texels[0], [1., 0.5, 0.]);
        assert!(a.light([0., -1., 0.])[2] > a.light([0., 1., 0.])[2]);
        assert!(Panorama::parse(&head[..], "a.hdr").is_err());
        assert!(Panorama::parse(b"nothing", "a.hdr").is_err());
        // In front is the middle of the picture.
        let [u, v] = place([0., 0., -1.]);
        assert!((u - 0.5).abs() < 1e-6 && (v - 0.5).abs() < 1e-6);
        let way = unit([0.3, 0.5, 0.7]);
        assert!(length(sub(direction(place(way)), way)) < 1e-5);
    }
}
