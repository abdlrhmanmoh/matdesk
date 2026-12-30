//! Tileable noise without lattice alignment. Every cell holds one jittered feature point,
//! so nothing lines up with the axes. Only the hash key wraps, never the geometry.
use crate::{Error, Field};
use std::f64::consts::TAU;

/// How `fractal` folds each layer before adding it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FractalStyle {
    /// Signed layers around .5.
    Smooth,
    /// Absolute layers: round lumps with sharp creases.
    Billow,
    /// Inverted absolute layers: sharp crests that carry their own fine detail.
    Ridged,
}

/// What `voronoi` reports about the feature points around a texel, in cell units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoronoiOutput {
    /// Distance to the nearest point.
    Near,
    /// Distance to the second nearest point.
    Second,
    /// Second minus nearest: zero on borders.
    Gap,
    /// Exact distance to the border between the two cells around a texel.
    Border,
    /// Nearest distance with rounded creases instead of sharp borders.
    Smooth,
    /// One random value per cell in [0,1).
    Shade,
    /// A randomly tilted plane per cell, for crystals and hammered faces.
    Facet,
}

impl crate::Node {
    pub(crate) fn organic(&self, w: u32, h: u32) -> Result<Field, Error> {
        match *self {
            Self::Fractal {
                seed,
                periods,
                octaves,
                roughness,
                style,
            } => fractal(w, h, seed, periods, octaves, roughness, style),
            Self::Voronoi {
                seed,
                periods,
                jitter,
                output,
            } => voronoi(w, h, seed, periods, jitter, output),
            _ => unreachable!("not an organic operation"),
        }
    }
}

/// SplitMix64 finalizer: 64 independent bits for each wrapped cell.
fn hash(seed: u64, col: u64, row: u64) -> u64 {
    let mut z = (col << 32 | row).wrapping_add(seed.wrapping_mul(0x9e3779b97f4a7c15));
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

/// One of four 16-bit draws from a hash, in [0,1).
fn draw(bits: u64, lane: u32) -> f64 {
    ((bits >> (16 * lane)) & 0xffff) as f64 / 65536.
}

/// Directions at 16-bit steps would cost a sine per point; 256 are indistinguishable.
struct Directions([[f64; 2]; 256]);

impl Directions {
    fn new() -> Self {
        Self(std::array::from_fn(|i| {
            let (s, c) = (TAU * i as f64 / 256.).sin_cos();
            [c, s]
        }))
    }
    fn at(&self, bits: u64) -> [f64; 2] {
        self.0[(bits >> 56) as usize]
    }
}

/// The nine points around one cell. Texels of that cell share them.
#[derive(Clone)]
struct Bumps {
    cell: Option<[i64; 2]>,
    /// Column and row of each point, and its place in that cell.
    at: [[f64; 9]; 2],
    place: [[f64; 9]; 2],
    slope: [[f64; 9]; 2],
    lift: [f64; 9],
}

impl Bumps {
    const NONE: Self = Self {
        cell: None,
        at: [[0.; 9]; 2],
        place: [[0.; 9]; 2],
        slope: [[0.; 9]; 2],
        lift: [0.; 9],
    };
    fn gather(&mut self, seed: u64, [w, h]: [u32; 2], [i, j]: [i64; 2], directions: &Directions) {
        self.cell = Some([i, j]);
        let mut n = 0;
        for b in j - 1..=j + 1 {
            let row = b.rem_euclid(i64::from(h)) as u64;
            for a in i - 1..=i + 1 {
                let bits = hash(seed, a.rem_euclid(i64::from(w)) as u64, row);
                let [gx, gy] = directions.at(bits);
                (self.at[0][n], self.at[1][n]) = (a as f64, b as f64);
                (self.place[0][n], self.place[1][n]) = (draw(bits, 0), draw(bits, 1));
                (self.slope[0][n], self.slope[1][n]) = (gx, gy);
                self.lift[n] = 0.55 * (draw(bits, 2) - 0.5);
                n += 1;
            }
        }
    }
    /// Signed layer: smooth bumps with random slopes, each fading out one cell away.
    fn layer(&mut self, seed: u64, size: [u32; 2], u: f64, v: f64, d: &Directions) -> f64 {
        let (x, y) = (u * f64::from(size[0]), v * f64::from(size[1]));
        let cell = [x.floor() as i64, y.floor() as i64];
        if self.cell != Some(cell) {
            self.gather(seed, size, cell, d);
        }
        // All nine at once; the sum keeps their order, so that it never changes.
        let bump: [f64; 9] = std::array::from_fn(|n| {
            let dx = x - self.at[0][n] - self.place[0][n];
            let dy = y - self.at[1][n] - self.place[1][n];
            let fade = 1. - dx * dx - dy * dy;
            let fade = if fade > 0. { fade } else { 0. };
            fade * fade * fade * (self.slope[0][n] * dx + self.slope[1][n] * dy + self.lift[n])
        });
        bump.iter().fold(0., |sum, bump| sum + bump)
    }
}

/// Bend the last quarter below `limit` so that peaks stay rounded instead of clipping flat.
fn soften(x: f64, limit: f64) -> f64 {
    let (knee, room) = (0.75 * limit, 0.25 * limit);
    if x <= knee {
        x
    } else {
        knee + room * ((x - knee) / room).tanh()
    }
}

/// Standard deviation of one signed layer, measured over many seeds.
const LAYER_DEVIATION: f64 = 0.198;

fn fractal(
    w: u32,
    h: u32,
    seed: u64,
    periods: [u32; 2],
    octaves: u8,
    roughness: f32,
    style: FractalStyle,
) -> Result<Field, Error> {
    let directions = &Directions::new();
    let gain = f64::from(roughness);
    // Weights come from the request alone, so every size shares one tone range.
    let weights = (0..octaves).map(|n| gain.powi(n.into()));
    let total: f64 = weights.clone().sum();
    let energy = weights.clone().map(|a| a * a).sum::<f64>().sqrt();
    let mut layers = Vec::new();
    for (n, weight) in weights.enumerate() {
        let cycles = periods.map(|p| p << n);
        // Cells below two texels only alias. Fade them out from four texels down.
        let rate = (f64::from(cycles[0]) / f64::from(w)).max(f64::from(cycles[1]) / f64::from(h));
        let kept = ((0.5 - rate) * 4.).clamp(0., 1.);
        if n == 0 || kept > 0. {
            let kept = if n == 0 { 1. } else { kept };
            layers.push((seed.wrapping_add(n as u64), cycles, weight * kept));
        }
    }
    let layers = &layers;
    let memory = || vec![Bumps::NONE; layers.len()];
    Field::scan(w, h, memory, |bumps, i| {
        let u = ((i % w as usize) as f64 + 0.5) / f64::from(w);
        let v = ((i / w as usize) as f64 + 0.5) / f64::from(h);
        let mut sum = 0.;
        let mut carry = 1.;
        for (&(seed, cycles, weight), bumps) in layers.iter().zip(bumps) {
            // About one in a hundred texels lies beyond 1.
            let n = bumps.layer(seed, cycles, u, v, directions) / (LAYER_DEVIATION * 2.6);
            sum += weight
                * match style {
                    FractalStyle::Smooth => n,
                    FractalStyle::Billow => n.abs(),
                    FractalStyle::Ridged => {
                        // Falls off without ever going flat between crests.
                        let crest = (-3. * n.abs()).exp() * carry;
                        carry = (crest * 2.).min(1.);
                        crest
                    }
                };
        }
        (match style {
            FractalStyle::Smooth => {
                let v = 0.44 * sum / energy;
                0.5 + soften(v.abs(), 0.5).copysign(v)
            }
            FractalStyle::Billow => soften(1.25 * sum / total, 1.),
            FractalStyle::Ridged => soften(1.25 * sum / total, 1.),
        }) as f32
    })
}

/// The points in the 25 cells around one cell. Texels of that cell share them.
struct Sites {
    cell: Option<[i64; 2]>,
    at: [[i64; 2]; 25],
    /// How far each point lies from the middle of its cell.
    moved: [[f64; 2]; 25],
    bits: [u64; 25],
}

impl Sites {
    const NONE: Self = Self {
        cell: None,
        at: [[0; 2]; 25],
        moved: [[0.; 2]; 25],
        bits: [0; 25],
    };
    fn around(&mut self, cell: [i64; 2], seed: u64, periods: [u32; 2], jitter: f64) -> &Self {
        if self.cell == Some(cell) {
            return self;
        }
        self.cell = Some(cell);
        let mut n = 0;
        for b in cell[1] - 2..=cell[1] + 2 {
            let key = b.rem_euclid(i64::from(periods[1])) as u64;
            for a in cell[0] - 2..=cell[0] + 2 {
                let bits = hash(seed, a.rem_euclid(i64::from(periods[0])) as u64, key);
                self.at[n] = [a, b];
                self.moved[n] = [0, 1].map(|lane| (draw(bits, lane) - 0.5) * jitter);
                self.bits[n] = bits;
                n += 1;
            }
        }
        self
    }
    /// From each point to a place.
    fn offsets(&self, x: f64, y: f64) -> [[f64; 2]; 25] {
        std::array::from_fn(|n| {
            let ([a, b], [mx, my]) = (self.at[n], self.moved[n]);
            [x - a as f64 - 0.5 - mx, y - b as f64 - 0.5 - my]
        })
    }
}

fn voronoi(
    w: u32,
    h: u32,
    seed: u64,
    periods: [u32; 2],
    jitter: f32,
    output: VoronoiOutput,
) -> Result<Field, Error> {
    let directions = &Directions::new();
    let jitter = f64::from(jitter);
    let [nx, ny] = periods.map(f64::from);
    let memory = || [Sites::NONE, Sites::NONE];
    Field::scan(w, h, memory, |[here, there], i| {
        let x = ((i % w as usize) as f64 + 0.5) * nx / f64::from(w);
        let y = ((i / w as usize) as f64 + 0.5) * ny / f64::from(h);
        let (mut near, mut second) = (f64::INFINITY, f64::INFINITY);
        let (mut owner, mut offset) = (0, [0.; 2]);
        let mut soft = 0.;
        // Points two cells away can still be second nearest, never those beyond.
        let sites = here.around([x.floor() as i64, y.floor() as i64], seed, periods, jitter);
        for (n, [dx, dy]) in sites.offsets(x, y).into_iter().enumerate() {
            let d = dx * dx + dy * dy;
            if d < near {
                second = near;
                (near, owner, offset) = (d, n, [dx, dy]);
            } else if d < second {
                second = d;
            }
            if output == VoronoiOutput::Smooth {
                soft += (d + 1e-12).powi(-3);
            }
        }
        let bits = sites.bits[owner];
        let mut border = || {
            // Half planes between the owner and every point around it.
            let mut edge = f64::INFINITY;
            let sites = there.around(sites.at[owner], seed, periods, jitter);
            for [dx, dy] in sites.offsets(x, y) {
                let apart = (dx - offset[0]).hypot(dy - offset[1]);
                if apart > 0. {
                    edge = edge.min((dx * dx + dy * dy - near) / (2. * apart));
                }
            }
            edge.max(0.)
        };
        let shade = || ((bits >> 32) as u32 >> 8) as f64 / f64::from(1 << 24);
        (match output {
            VoronoiOutput::Near => near.sqrt(),
            VoronoiOutput::Second => second.sqrt(),
            VoronoiOutput::Gap => second.sqrt() - near.sqrt(),
            VoronoiOutput::Border => border(),
            VoronoiOutput::Smooth => soft.powf(-1. / 6.),
            VoronoiOutput::Shade => shade(),
            VoronoiOutput::Facet => {
                // The tilt reuses position bits, so it is independent of the shade.
                let [gx, gy] = directions.at(bits << 40);
                (0.5 + 0.5 * (gx * offset[0] + gy * offset[1]) + 0.3 * (shade() - 0.5))
                    .clamp(0., 1.)
            }
        }) as f32
    })
}
