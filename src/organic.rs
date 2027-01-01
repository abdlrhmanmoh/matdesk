//! Tileable noise without lattice alignment. Every cell holds one jittered feature point,
//! so nothing lines up with the axes. Only the hash key wraps, never the geometry.
use crate::mathlib::Math as _;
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
    /// Whole number of the cell: row times columns plus column, the same at every size.
    Id,
    /// Place beside the point of the cell.
    X,
    Y,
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
            let (s, c) = (TAU * i as f64 / 256.).m_sin_cos();
            [c, s]
        }))
    }
    fn at(&self, bits: u64) -> [f64; 2] {
        self.0[(bits >> 56) as usize]
    }
}

/// Cells narrower than this many texels are worked off texel by texel.
const SPAN: usize = 8;

/// Runs of texels in one row that lie in the same cell, with that cell's column.
#[inline(always)]
fn cells(xs: &[f64], mut run: impl FnMut(i64, std::ops::Range<usize>)) {
    let mut start = 0;
    while start < xs.len() {
        let column = xs[start].floor();
        let mut end = start + 1;
        while end < xs.len() && xs[end].floor() == column {
            end += 1;
        }
        run(column as i64, start..end);
        start = end;
    }
}

/// One feature point: its place in its cell and the bump around it.
#[derive(Clone, Copy)]
struct Bump {
    place: [f64; 2],
    slope: [f64; 2],
    lift: f64,
}

/// One layer of bumps with the points of the three cell rows around a row of texels.
struct Bumps {
    seed: u64,
    cells: [u32; 2],
    weight: f64,
    row: Option<i64>,
    points: Vec<Bump>,
}

impl Bumps {
    #[inline(always)]
    fn gather(&mut self, row: i64, directions: &Directions) {
        if self.row == Some(row) {
            return;
        }
        self.row = Some(row);
        self.points.clear();
        for b in row - 1..=row + 1 {
            let b = b.rem_euclid(i64::from(self.cells[1])) as u64;
            for a in 0..u64::from(self.cells[0]) {
                let bits = hash(self.seed, a, b);
                self.points.push(Bump {
                    place: [draw(bits, 0), draw(bits, 1)],
                    slope: directions.at(bits),
                    lift: 0.55 * (draw(bits, 2) - 0.5),
                });
            }
        }
    }
    /// Signed layer: smooth bumps with random slopes, each fading out one cell away.
    /// The nine around a texel are always added in the same order.
    #[inline(always)]
    fn layer(&mut self, xs: &[f64], v: f64, directions: &Directions, out: &mut [f64]) {
        let y = v * f64::from(self.cells[1]);
        let row = y.floor() as i64;
        self.gather(row, directions);
        let columns = self.cells[0] as usize;
        let points = &self.points;
        let point =
            |k: usize, a: i64| points[k * columns + crate::wrap(a, columns as i64) as usize];
        cells(xs, |column, span| {
            let (xs, out) = (&xs[span.clone()], &mut out[span]);
            let around = |n: usize| {
                let (k, a) = (n / 3, column - 1 + (n % 3) as i64);
                (a as f64, (row - 1 + k as i64) as f64, point(k, a))
            };
            if xs.len() >= SPAN {
                out.fill(0.);
                for n in 0..9 {
                    let (a, b, p) = around(n);
                    let dy = y - b - p.place[1];
                    for (out, x) in out.iter_mut().zip(xs) {
                        *out += bump(x - a - p.place[0], dy, p.slope, p.lift);
                    }
                }
                return;
            }
            // Side by side, so that all nine are worked out at once.
            let mut place = [[0.; 9]; 2];
            let mut slope = [[0.; 9]; 2];
            let (mut at, mut lift) = ([0.; 9], [0.; 9]);
            for n in 0..9 {
                let (a, b, p) = around(n);
                at[n] = a;
                place[0][n] = p.place[0];
                place[1][n] = y - b - p.place[1];
                (slope[0][n], slope[1][n]) = (p.slope[0], p.slope[1]);
                lift[n] = p.lift;
            }
            for (out, x) in out.iter_mut().zip(xs) {
                let bumps: [f64; 9] = std::array::from_fn(|n| {
                    let dx = x - at[n] - place[0][n];
                    bump(dx, place[1][n], [slope[0][n], slope[1][n]], lift[n])
                });
                *out = bumps.iter().fold(0., |sum, bump| sum + bump);
            }
        });
    }
}

#[inline(always)]
fn bump(dx: f64, dy: f64, slope: [f64; 2], lift: f64) -> f64 {
    let fade = 1. - dx * dx - dy * dy;
    let fade = if fade > 0. { fade } else { 0. };
    fade * fade * fade * (slope[0] * dx + slope[1] * dy + lift)
}

/// Bend the last quarter below `limit` so that peaks stay rounded instead of clipping flat.
fn soften(x: f64, limit: f64) -> f64 {
    let (knee, room) = (0.75 * limit, 0.25 * limit);
    if x <= knee {
        x
    } else {
        knee + room * ((x - knee) / room).m_tanh()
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
    let gain = f64::from(roughness);
    // Weights come from the request alone, so every size shares one tone range.
    let weights = (0..octaves).map(|n| gain.m_powi(n.into()));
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
    let job = Fractal {
        size: [w, h],
        layers,
        style,
        scale: match style {
            FractalStyle::Smooth => energy,
            _ => total,
        },
        directions: Directions::new(),
    };
    let memory = || job.memory();
    let data = crate::parallel::bands([w, h], memory, |memory, first, band| {
        #[cfg(target_arch = "x86_64")]
        if crate::parallel::wide() {
            // SAFETY: `wide` has asked the processor.
            return unsafe { fractal_wide(&job, memory, first, band) };
        }
        job.band(memory, first, band);
    })?;
    Ok(Field::finished([w, h], data))
}
/// The same code for processors that work on four doubles at once, with the same results.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn fractal_wide(job: &Fractal, memory: &mut Rows, first: usize, band: &mut [f32]) {
    job.band(memory, first, band);
}

struct Fractal {
    size: [u32; 2],
    /// Seed, cells per tile and weight.
    layers: Vec<(u64, [u32; 2], f64)>,
    style: FractalStyle,
    scale: f64,
    directions: Directions,
}
/// Lines of numbers for one row of texels.
struct Rows {
    layers: Vec<Bumps>,
    x: Vec<f64>,
    layer: Vec<f64>,
    sum: Vec<f64>,
    carry: Vec<f64>,
}
impl Fractal {
    fn memory(&self) -> Rows {
        let line = || vec![0.; self.size[0] as usize];
        let layer = |&(seed, cells, weight): &_| Bumps {
            seed,
            cells,
            weight,
            row: None,
            points: Vec::new(),
        };
        Rows {
            layers: self.layers.iter().map(layer).collect(),
            x: line(),
            layer: line(),
            sum: line(),
            carry: line(),
        }
    }
    #[inline(always)]
    fn band(&self, memory: &mut Rows, first: usize, band: &mut [f32]) {
        let [w, h] = self.size.map(f64::from);
        let Rows {
            layers,
            x,
            layer,
            sum,
            carry,
        } = memory;
        for (y, out) in band.chunks_mut(self.size[0] as usize).enumerate() {
            let v = ((first + y) as f64 + 0.5) / h;
            sum.fill(0.);
            carry.fill(1.);
            for bumps in layers.iter_mut() {
                let columns = f64::from(bumps.cells[0]);
                for (i, x) in x.iter_mut().enumerate() {
                    *x = (i as f64 + 0.5) / w * columns;
                }
                bumps.layer(x, v, &self.directions, layer);
                let weight = bumps.weight;
                // About one in a hundred texels lies beyond 1.
                let unit = |n: f64| n / (LAYER_DEVIATION * 2.6);
                match self.style {
                    FractalStyle::Smooth => {
                        for (sum, n) in sum.iter_mut().zip(&*layer) {
                            *sum += weight * unit(*n);
                        }
                    }
                    FractalStyle::Billow => {
                        for (sum, n) in sum.iter_mut().zip(&*layer) {
                            *sum += weight * unit(*n).abs();
                        }
                    }
                    FractalStyle::Ridged => {
                        for ((sum, n), carry) in sum.iter_mut().zip(&*layer).zip(&mut *carry) {
                            // Falls off without ever going flat between crests.
                            let crest = (-3. * unit(*n).abs()).m_exp() * *carry;
                            *carry = (crest * 2.).min(1.);
                            *sum += weight * crest;
                        }
                    }
                }
            }
            for (out, sum) in out.iter_mut().zip(&*sum) {
                *out = match self.style {
                    FractalStyle::Smooth => {
                        let v = 0.44 * sum / self.scale;
                        0.5 + soften(v.abs(), 0.5).copysign(v)
                    }
                    _ => soften(1.25 * sum / self.scale, 1.),
                } as f32;
            }
        }
    }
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
    #[inline(always)]
    fn around(&mut self, cell: [i64; 2], points: &Points) -> &Self {
        if self.cell == Some(cell) {
            return self;
        }
        self.cell = Some(cell);
        let mut n = 0;
        for b in cell[1] - 2..=cell[1] + 2 {
            for a in cell[0] - 2..=cell[0] + 2 {
                self.at[n] = [a, b];
                (self.moved[n], self.bits[n]) = points.at(a, b);
                n += 1;
            }
        }
        self
    }
    /// From each point to a place.
    #[inline(always)]
    fn offsets(&self, x: f64, y: f64) -> [[f64; 25]; 2] {
        [0, 1].map(|axis| {
            let p = [x, y][axis];
            std::array::from_fn(|n| p - self.at[n][axis] as f64 - 0.5 - self.moved[n][axis])
        })
    }
}

/// Where the feature point of each cell lies, off its middle, and the bits it came from.
struct Points {
    seed: u64,
    periods: [u32; 2],
    jitter: f64,
    /// All of them, row by row, when they are few beside the texels.
    table: Vec<([f64; 2], u64)>,
}
impl Points {
    fn new(seed: u64, periods: [u32; 2], jitter: f64, texels: u64) -> Self {
        let mut points = Self {
            seed,
            periods,
            jitter,
            table: Vec::new(),
        };
        let [nx, ny] = periods.map(u64::from);
        if nx.saturating_mul(ny) <= texels / 4 {
            points.table = (0..ny)
                .flat_map(|row| (0..nx).map(move |column| [column, row]))
                .map(|cell| points.make(cell))
                .collect();
        }
        points
    }
    fn make(&self, [column, row]: [u64; 2]) -> ([f64; 2], u64) {
        let bits = hash(self.seed, column, row);
        let moved = [0, 1].map(|lane| (draw(bits, lane) - 0.5) * self.jitter);
        (moved, bits)
    }
    #[inline(always)]
    fn at(&self, column: i64, row: i64) -> ([f64; 2], u64) {
        let wrap = |i: i64, axis: usize| crate::wrap(i, i64::from(self.periods[axis])) as u64;
        let (column, row) = (wrap(column, 0), wrap(row, 1));
        if self.table.is_empty() {
            return self.make([column, row]);
        }
        self.table[(row * u64::from(self.periods[0]) + column) as usize]
    }
}

/// The nearest points to the texels of one run.
#[derive(Clone, Default)]
struct Nearest {
    near: Vec<f64>,
    second: Vec<f64>,
    /// Place of the nearest point in its `Sites`.
    owner: Vec<f64>,
    offset: [Vec<f64>; 2],
    soft: Vec<f64>,
}
impl Nearest {
    fn reset(&mut self, len: usize) {
        let [dx, dy] = &mut self.offset;
        for (line, value) in [
            (&mut self.near, f64::INFINITY),
            (&mut self.second, f64::INFINITY),
            (&mut self.owner, 0.),
            (dx, 0.),
            (dy, 0.),
            (&mut self.soft, 0.),
        ] {
            line.clear();
            line.resize(len, value);
        }
    }
}

struct Voronoi {
    size: [u32; 2],
    points: Points,
    output: VoronoiOutput,
    directions: Directions,
}

fn voronoi(
    w: u32,
    h: u32,
    seed: u64,
    periods: [u32; 2],
    jitter: f32,
    output: VoronoiOutput,
) -> Result<Field, Error> {
    let job = Voronoi {
        size: [w, h],
        points: Points::new(
            seed,
            periods,
            f64::from(jitter),
            u64::from(w) * u64::from(h),
        ),
        output,
        directions: Directions::new(),
    };
    let memory = || (Sites::NONE, Sites::NONE, Nearest::default());
    let data = crate::parallel::bands([w, h], memory, |memory, first, band| {
        #[cfg(target_arch = "x86_64")]
        if crate::parallel::wide() {
            // SAFETY: `wide` has asked the processor.
            return unsafe { voronoi_wide(&job, memory, first, band) };
        }
        job.band(memory, first, band);
    })?;
    Ok(Field::finished([w, h], data))
}
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn voronoi_wide(
    job: &Voronoi,
    memory: &mut (Sites, Sites, Nearest),
    first: usize,
    band: &mut [f32],
) {
    job.band(memory, first, band);
}

impl Voronoi {
    #[inline(always)]
    fn band(
        &self,
        (here, there, found): &mut (Sites, Sites, Nearest),
        first: usize,
        band: &mut [f32],
    ) {
        let w = self.size[0] as usize;
        let [nx, ny] = self.points.periods.map(f64::from);
        let xs: Vec<f64> = (0..w)
            .map(|i| (i as f64 + 0.5) * nx / f64::from(self.size[0]))
            .collect();
        for (row, out) in band.chunks_mut(w).enumerate() {
            let y = ((first + row) as f64 + 0.5) * ny / f64::from(self.size[1]);
            cells(&xs, |column, span| {
                let (xs, out) = (&xs[span.clone()], &mut out[span]);
                // Points two cells away can still be second nearest, never those beyond.
                let cell = [column, y.floor() as i64];
                let sites = here.around(cell, &self.points);
                self.nearest(sites, xs, y, found);
                for (i, (out, x)) in out.iter_mut().zip(xs).enumerate() {
                    *out = self.value(sites, there, found, i, [*x, y]) as f32;
                }
            });
        }
    }
    #[inline(always)]
    fn nearest(&self, sites: &Sites, xs: &[f64], y: f64, found: &mut Nearest) {
        found.reset(xs.len());
        let Nearest {
            near,
            second,
            owner,
            offset: [ox, oy],
            soft,
        } = found;
        // Slices of one length spare the checks inside.
        let len = xs.len();
        let (near, second, owner) = (&mut near[..len], &mut second[..len], &mut owner[..len]);
        let (ox, oy, soft) = (&mut ox[..len], &mut oy[..len], &mut soft[..len]);
        for n in 0..25 {
            let ([a, b], [mx, my]) = (sites.at[n].map(|c| c as f64), sites.moved[n]);
            let dy = y - b - 0.5 - my;
            for i in 0..len {
                let dx = xs[i] - a - 0.5 - mx;
                let d = dx * dx + dy * dy;
                let (first, last) = (near[i], second[i]);
                let closer = d < first;
                second[i] = if closer {
                    first
                } else if d < last {
                    d
                } else {
                    last
                };
                near[i] = if closer { d } else { first };
                owner[i] = if closer { n as f64 } else { owner[i] };
                ox[i] = if closer { dx } else { ox[i] };
                oy[i] = if closer { dy } else { oy[i] };
            }
            if self.output == VoronoiOutput::Smooth {
                for i in 0..len {
                    let dx = xs[i] - a - 0.5 - mx;
                    soft[i] += (dx * dx + dy * dy + 1e-12).m_powi(-3);
                }
            }
        }
    }
    #[inline(always)]
    fn value(
        &self,
        sites: &Sites,
        there: &mut Sites,
        found: &Nearest,
        i: usize,
        place: [f64; 2],
    ) -> f64 {
        let (near, second) = (found.near[i], found.second[i]);
        let owner = found.owner[i] as usize;
        let offset = [found.offset[0][i], found.offset[1][i]];
        let bits = sites.bits[owner];
        let shade = || ((bits >> 32) as u32 >> 8) as f64 / f64::from(1 << 24);
        match self.output {
            VoronoiOutput::Near => near.sqrt(),
            VoronoiOutput::Second => second.sqrt(),
            VoronoiOutput::Gap => second.sqrt() - near.sqrt(),
            VoronoiOutput::Border => {
                let sites = there.around(sites.at[owner], &self.points);
                border(sites.offsets(place[0], place[1]), offset, near)
            }
            VoronoiOutput::Smooth => found.soft[i].m_powf(-1. / 6.),
            VoronoiOutput::Shade => shade(),
            VoronoiOutput::Facet => {
                // The tilt reuses position bits, so it is independent of the shade.
                let [gx, gy] = self.directions.at(bits << 40);
                (0.5 + 0.5 * (gx * offset[0] + gy * offset[1]) + 0.3 * (shade() - 0.5))
                    .clamp(0., 1.)
            }
            VoronoiOutput::Id => {
                let [nx, ny] = self.points.periods.map(i64::from);
                let [column, row] = sites.at[owner];
                (crate::wrap(row, ny) * nx + crate::wrap(column, nx)) as f64
            }
            VoronoiOutput::X => offset[0],
            VoronoiOutput::Y => offset[1],
        }
    }
}

/// Distance to the nearest of the half planes between the owner and every point around it.
#[inline(always)]
fn border([dx, dy]: [[f64; 25]; 2], offset: [f64; 2], near: f64) -> f64 {
    // `hypot` is exact but slow. A plain root finds the few points that can matter.
    let above: [f64; 25] = std::array::from_fn(|n| dx[n] * dx[n] + dy[n] * dy[n] - near);
    let rough: [f64; 25] = std::array::from_fn(|n| {
        let (x, y) = (dx[n] - offset[0], dy[n] - offset[1]);
        let apart = x * x + y * y;
        let edge = above[n] / (2. * apart.sqrt());
        if apart > 0. { edge } else { f64::INFINITY }
    });
    let least = rough.iter().fold(f64::INFINITY, |a, b| a.min(*b));
    let limit = least + 1e-9 * least.abs() + 1e-300;
    let mut edge = f64::INFINITY;
    for n in 0..25 {
        if rough[n] <= limit {
            let apart = (dx[n] - offset[0]).m_hypot(dy[n] - offset[1]);
            if apart > 0. {
                edge = edge.min(above[n] / (2. * apart));
            }
        }
    }
    edge.max(0.)
}
