//! What rays meet: a model with its maps, a ball or an endless ground of a tile, raised by
//! its height, and the backdrop of a studio.
use crate::layers::{Body, COAT_ROUGH, FILM, Layers, SHEEN_ROUGH};
use crate::mathlib::Math as _;
use crate::model::{
    rays::Tree,
    vector::{V, add, cross, dot, length, mix, mul, sub, unit},
};
use crate::{
    Error, Mesh, Model, Pixels, Run, inspect::Relief, model::Face, parallel, studio::Grain,
};
use std::{
    f32::consts::{PI, TAU},
    sync::{Arc, LazyLock},
};

/// The maps of one material, twelve bytes for a texel: as fine as files hold them.
pub struct Maps {
    size: [u32; 2],
    /// Color as in a file, and opacity.
    base: Vec<[u8; 4]>,
    /// X and Y of the normal; Z follows.
    normal: Vec<[i16; 2]>,
    /// Roughness, metallic, transmission, subsurface.
    kinds: Vec<[u8; 4]>,
    glow: Option<Vec<[u8; 4]>>,
    /// Which way highlights are drawn out, as a direction of twice the angle, and how far.
    grain: Option<Vec<[u8; 4]>>,
    /// Weight and roughness of a coat, then of sheen.
    over: Option<Vec<[u8; 4]>>,
    /// Color of the sheen as in a file, where it is not white.
    fiber: Option<Vec<[u8; 4]>>,
    /// Weight and thickness of a film, and X and Y of its normal from -1 to 1.
    film: Option<Vec<[u8; 4]>>,
    tilted: bool,
    /// Holes or thin glass anywhere.
    pub(super) open: bool,
}
/// What the maps say at one place.
pub(super) struct Spot {
    pub base: V,
    pub normal: V,
    pub rough: f32,
    pub metal: f32,
    pub clear: f32,
    pub cover: f32,
    pub glow: V,
    pub grain: Option<Grain>,
    pub subsurface: f32,
    pub layers: Option<Layers>,
    /// Normal of the film where it is not that of the surface.
    pub film: Option<V>,
}
static LINEAR: LazyLock<[f32; 256]> =
    LazyLock::new(|| std::array::from_fn(|i| crate::srgb_to_linear(i as f32 / 255.)));

/// Roughness of a coat and of sheen where no map has it.
const USUAL_FILM: u8 = (255. * FILM + 0.5) as u8;
const USUAL: [u8; 2] = [
    (255. * COAT_ROUGH + 0.5) as u8,
    (255. * SHEEN_ROUGH + 0.5) as u8,
];

impl Maps {
    /// The files of an export for `blender`, the usual one, instead of making the maps again.
    pub fn open(folder: &std::path::Path) -> Result<Self, String> {
        let read = |name: &str| -> Result<Option<File>, String> {
            let path = folder.join(name).with_extension("png");
            match path.exists() {
                true => File::read(&path).map(Some),
                false => Ok(None),
            }
        };
        let needed = |name: &str| {
            let missing = || format!("no {name}.png in {}", crate::shown(folder));
            read(name)?.ok_or_else(missing)
        };
        let base = needed("base_color")?;
        let size = base.size;
        let normal = needed("normal")?;
        let kinds = [Some(needed("roughness")?), Some(needed("metallic")?)];
        let [rough, metal] = kinds;
        let (clear, cover) = (read("transmission")?, read("opacity")?);
        let glow = read("emissive")?;
        let (strength, turns) = (read("anisotropy")?, read("anisotropy_rotation")?);
        let (coat, sheen) = (read("coat_weight")?, read("sheen_weight")?);
        let (coat_rough, sheen_rough) = (read("coat_roughness")?, read("sheen_roughness")?);
        let (fiber, under) = (read("sheen_color")?, read("subsurface")?);
        let (film, apart) = (read("film_weight")?, read("film_thickness")?);
        let lies = read("film_normal")?;
        let all = [
            &rough,
            &metal,
            &clear,
            &cover,
            &glow,
            &strength,
            &turns,
            &coat,
            &coat_rough,
            &sheen,
            &sheen_rough,
            &fiber,
            &under,
            &film,
            &apart,
            &lies,
        ];
        if normal.size != size
            || all
                .iter()
                .any(|f| f.as_ref().is_some_and(|f| f.size != size))
        {
            return Err(format!(
                "the maps in {} differ in size",
                crate::shown(folder)
            ));
        }
        let count = size[0] as usize * size[1] as usize;
        let byte = |f: &Option<File>, i: usize, c: usize, none: u8| {
            f.as_ref().map_or(none, |f| (f.at(i, c) >> 8) as u8)
        };
        let maps = Self {
            size,
            base: (0..count)
                .map(|i| {
                    let [r, g, b] = [0, 1, 2].map(|c| (base.at(i, c) >> 8) as u8);
                    [r, g, b, byte(&cover, i, 0, 255)]
                })
                .collect(),
            normal: (0..count)
                .map(|i| [0, 1].map(|c| ((i32::from(normal.at(i, c)) * 2 - 65535) / 2) as i16))
                .collect(),
            kinds: (0..count)
                .map(|i| {
                    [
                        byte(&rough, i, 0, 0),
                        byte(&metal, i, 0, 0),
                        byte(&clear, i, 0, 0),
                        byte(&under, i, 0, 0),
                    ]
                })
                .collect(),
            glow: glow.is_some().then(|| {
                let texel = |i| [0, 1, 2, 3].map(|c| if c < 3 { byte(&glow, i, c, 0) } else { 0 });
                (0..count).map(texel).collect()
            }),
            tilted: lies.is_some(),
            film: film.is_some().then(|| {
                let texel = |i| {
                    [
                        byte(&film, i, 0, 0),
                        byte(&apart, i, 0, USUAL_FILM),
                        byte(&lies, i, 0, 128),
                        byte(&lies, i, 1, 128),
                    ]
                };
                (0..count).map(texel).collect()
            }),
            over: (coat.is_some() || sheen.is_some()).then(|| {
                let [smooth, soft] = USUAL;
                let texel = |i| {
                    [
                        byte(&coat, i, 0, 0),
                        byte(&coat_rough, i, 0, smooth),
                        byte(&sheen, i, 0, 0),
                        byte(&sheen_rough, i, 0, soft),
                    ]
                };
                (0..count).map(texel).collect()
            }),
            fiber: (sheen.is_some() && fiber.is_some()).then(|| {
                let texel = |i| [0, 1, 2, 3].map(|c| if c < 3 { byte(&fiber, i, c, 0) } else { 0 });
                (0..count).map(texel).collect()
            }),
            grain: strength.is_some().then(|| {
                let share =
                    |f: &Option<File>, i| f.as_ref().map_or(0., |f| f32::from(f.at(i, 0)) / 65535.);
                let texel = |i| packed(share(&strength, i), share(&turns, i));
                (0..count).map(texel).collect()
            }),
            open: false,
        };
        let open = maps.base.iter().any(|t| t[3] < 255);
        Ok(Self { open, ..maps })
    }
    pub fn new(run: &Run) -> Result<Self, Error> {
        let gray = |name| run.get(name).map(|f| f.pixels());
        let missing = |name| Error::InvalidParameter(name);
        let color = run.color("base_color").ok_or(missing("base_color"))?;
        let base = color.pixels();
        let normal = run.normal("normal").ok_or(missing("normal"))?.pixels();
        let rough = gray("roughness").ok_or(missing("roughness"))?;
        let metal = gray("metallic").ok_or(missing("metallic"))?;
        let (cover, clear) = (gray("opacity"), gray("transmission"));
        let glow = run.color("emissive").map(|f| f.pixels());
        let (strength, turns) = (gray("anisotropy"), gray("anisotropy_rotation"));
        let (coat, coat_rough) = (gray("coat_weight"), gray("coat_roughness"));
        let (sheen, sheen_rough) = (gray("sheen_weight"), gray("sheen_roughness"));
        let fiber = run.color("sheen_color").map(|f| f.pixels());
        let under = gray("subsurface");
        let (film, apart) = (gray("film_weight"), gray("film_thickness"));
        let lies = run.normal("film_normal").map(|f| f.pixels());
        let byte = |x: f32| (x.clamp(0., 1.) * 255.).round() as u8;
        let seen = |x: f32| byte(crate::linear_to_srgb(x.clamp(0., 1.)));
        let short = |x: f32| (x.clamp(-1., 1.) * 32767.).round() as i16;
        let n = base.len();
        let fill = |out: &mut Vec<[u8; 4]>, at: &(dyn Fn(usize) -> [u8; 4] + Sync)| {
            *out = parallel::zeros(n)?;
            parallel::rows(out, 1, 65536, |first, band| {
                for (i, x) in band.iter_mut().enumerate() {
                    *x = at(first + i);
                }
                Ok(())
            })
        };
        let mut maps = Self {
            size: color.dimensions(),
            base: vec![],
            normal: parallel::zeros(n)?,
            kinds: vec![],
            glow: None,
            grain: None,
            over: None,
            fiber: None,
            film: None,
            tilted: false,
            open: false,
        };
        fill(&mut maps.base, &|i| {
            let [r, g, b] = base[i].map(seen);
            [r, g, b, cover.map_or(255, |c| byte(c[i]))]
        })?;
        fill(&mut maps.kinds, &|i| {
            let clear = clear.map_or(0, |c| byte(c[i]));
            let under = under.map_or(0, |u| byte(u[i]));
            [byte(rough[i]), byte(metal[i]), clear, under]
        })?;
        if let Some(glow) = glow {
            let mut out = vec![];
            fill(&mut out, &|i| {
                let [r, g, b] = glow[i].map(seen);
                [r, g, b, 0]
            })?;
            maps.glow = Some(out);
        }
        if coat.is_some() || sheen.is_some() {
            let at = |f: Option<Pixels<f32>>, i, none| f.map_or(none, |f| byte(f[i]));
            let [smooth, soft] = USUAL;
            let mut out = vec![];
            fill(&mut out, &|i| {
                [
                    at(coat, i, 0),
                    at(coat_rough, i, smooth),
                    at(sheen, i, 0),
                    at(sheen_rough, i, soft),
                ]
            })?;
            maps.over = Some(out);
        }
        if let Some(fiber) = fiber.filter(|_| sheen.is_some()) {
            let mut out = vec![];
            fill(&mut out, &|i| {
                let [r, g, b] = fiber[i].map(seen);
                [r, g, b, 0]
            })?;
            maps.fiber = Some(out);
        }
        if let Some(film) = film {
            let mut out = vec![];
            fill(&mut out, &|i| {
                let [x, y] = lies.map_or([128; 2], |f| {
                    let [x, y, _] = unit(f[i]);
                    [x, y].map(|x| byte(0.5 + 0.5 * x))
                });
                [
                    byte(film[i]),
                    apart.map_or(USUAL_FILM, |f| byte(f[i])),
                    x,
                    y,
                ]
            })?;
            maps.film = Some(out);
            maps.tilted = lies.is_some();
        }
        if let Some(strength) = strength {
            let mut out = vec![];
            fill(&mut out, &|i| {
                packed(strength[i], turns.map_or(0., |f| f[i]))
            })?;
            maps.grain = Some(out);
        }
        parallel::rows(&mut maps.normal, 1, 65536, |first, band| {
            for (i, x) in band.iter_mut().enumerate() {
                let [a, b, _] = unit(normal[first + i]);
                *x = [short(a), short(b)];
            }
            Ok(())
        })?;
        maps.open = maps.base.iter().any(|t| t[3] < 255);
        Ok(maps)
    }
    /// The same everywhere.
    pub(super) fn plain(base: V, rough: f32) -> Self {
        let [r, g, b] = base.map(|x| (255. * crate::linear_to_srgb(x)).round() as u8);
        Self {
            size: [1; 2],
            base: vec![[r, g, b, 255]],
            normal: vec![[0; 2]],
            kinds: vec![[(255. * rough) as u8, 0, 0, 0]],
            glow: None,
            grain: None,
            over: None,
            fiber: None,
            film: None,
            tilted: false,
            open: false,
        }
    }
    #[cfg(test)]
    pub(super) fn glass(rough: f32) -> Self {
        let mut maps = Self::plain([1.; 3], rough);
        maps.kinds[0][2] = 255;
        maps
    }
    pub(super) fn glows(&self) -> bool {
        self.glow.is_some()
    }
    fn taps(&self, [u, v]: [f32; 2]) -> ([usize; 4], [f32; 4]) {
        let axis = |t: f32, n: u32| {
            let p = (t - t.floor()) * n as f32 - 0.5;
            let i = p.floor();
            let low = if i < 0. { n - 1 } else { (i as u32).min(n - 1) };
            let next = if low + 1 == n { 0 } else { low + 1 };
            (low as usize, next as usize, p - i)
        };
        let w = self.size[0] as usize;
        let (x, a, s) = axis(u, self.size[0]);
        let (y, b, t) = axis(v, self.size[1]);
        (
            [y * w + x, y * w + a, b * w + x, b * w + a],
            [(1. - s) * (1. - t), s * (1. - t), (1. - s) * t, s * t],
        )
    }
    pub(super) fn cover(&self, uv: [f32; 2]) -> f32 {
        let (at, by) = self.taps(uv);
        (0..4)
            .map(|k| f32::from(self.base[at[k]][3]) * by[k])
            .sum::<f32>()
            / 255.
    }
    pub(super) fn at(&self, uv: [f32; 2]) -> Spot {
        let (at, by) = self.taps(uv);
        let table = &*LINEAR;
        let color = |list: &[[u8; 4]]| {
            let mut sum = [0.; 3];
            for (i, w) in at.iter().zip(by) {
                let texel = list[*i];
                sum = std::array::from_fn(|c| sum[c] + table[usize::from(texel[c])] * w);
            }
            sum
        };
        let mixed = |list: &[[u8; 4]]| {
            let mut sum = [0.; 4];
            for (i, w) in at.iter().zip(by) {
                sum = std::array::from_fn(|c| sum[c] + f32::from(list[*i][c]) / 255. * w);
            }
            sum
        };
        let mut kinds = [0.; 4];
        let mut slope = [0.; 2];
        for (i, w) in at.iter().zip(by) {
            let (k, n) = (self.kinds[*i], self.normal[*i]);
            kinds = std::array::from_fn(|c| kinds[c] + f32::from(k[c]) * w);
            slope = std::array::from_fn(|c| slope[c] + f32::from(n[c]) * w);
        }
        let [rough, metal, clear, under] = kinds.map(|x| x / 255.);
        let [x, y] = slope.map(|x| x / 32767.);
        Spot {
            base: color(&self.base),
            normal: [x, y, (1. - x * x - y * y).max(1e-4).sqrt()],
            rough,
            metal,
            clear: clear * (1. - metal),
            cover: self.cover(uv),
            subsurface: under,
            layers: (self.over.is_some() || self.film.is_some())
                .then(|| {
                    let none = [0.; 4];
                    let [a, b, c, d] = self.over.as_ref().map_or(none, |list| mixed(list));
                    let [film, apart, ..] = self.film.as_ref().map_or(none, |list| mixed(list));
                    let fiber = self.fiber.as_ref().map_or([1.; 3], |f| color(f));
                    Layers::new([a, b], [c, d], fiber, [film, apart])
                })
                .flatten(),
            film: self.film.as_ref().filter(|_| self.tilted).map(|list| {
                let [_, _, x, y] = mixed(list);
                // 128 stands for 0.
                let [x, y] = [x, y].map(|x| (x * 255. - 128.) / 127.);
                [x, y, (1. - x * x - y * y).max(1e-4).sqrt()]
            }),
            glow: self.glow.as_ref().map_or([0.; 3], |g| color(g)),
            grain: self.grain.as_ref().and_then(|list| {
                let sum = mixed(list);
                let turns = (2. * sum[2] - 1.).m_atan2(2. * sum[1] - 1.) / (2. * TAU);
                Grain::new(sum[0], turns)
            }),
        }
    }
}

/// The strength and the direction of highlights in bytes.
fn packed(strength: f32, turns: f32) -> [u8; 4] {
    let byte = |x: f32| (x.clamp(0., 1.) * 255.).round() as u8;
    let (sin, cos) = (2. * TAU * turns).m_sin_cos();
    [
        byte(strength),
        byte(0.5 + 0.5 * cos),
        byte(0.5 + 0.5 * sin),
        0,
    ]
}

/// A decoded PNG.
struct File {
    size: [u32; 2],
    channels: usize,
    wide: bool,
    data: Vec<u8>,
}
impl File {
    fn read(path: &std::path::Path) -> Result<Self, String> {
        let wrong = |e: &dyn std::fmt::Display| format!("{}: {e}", crate::shown(path));
        let file = std::fs::File::open(path).map_err(|e| wrong(&e))?;
        let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
        decoder.set_transformations(png::Transformations::EXPAND);
        let mut reader = decoder.read_info().map_err(|e| wrong(&e))?;
        let bytes = reader
            .output_buffer_size()
            .ok_or_else(|| wrong(&"too large"))?;
        let mut data = vec![0; bytes];
        let info = reader.next_frame(&mut data).map_err(|e| wrong(&e))?;
        Ok(Self {
            size: [info.width, info.height],
            channels: info.color_type.samples(),
            wide: info.bit_depth == png::BitDepth::Sixteen,
            data,
        })
    }
    /// From 0 to 65535. A gray file has the same in every channel.
    fn at(&self, texel: usize, channel: usize) -> u16 {
        let i = texel * self.channels + if self.channels < 3 { 0 } else { channel };
        match self.wide {
            true => u16::from_be_bytes([self.data[2 * i], self.data[2 * i + 1]]),
            false => u16::from(self.data[i]) * 257,
        }
    }
}

/// How the thing itself is made.
enum Kind {
    Model(Arc<Model>),
    /// A tile that repeats without end: lying, its top away from the front, or standing.
    Field {
        size: [f32; 2],
        standing: bool,
    },
    Ball,
}

pub(super) struct Scene {
    kind: Kind,
    /// The thing, then the backdrop.
    mesh: Mesh,
    tree: Tree,
    /// Triangles of the thing.
    own: usize,
    /// By set of maps; then the backdrop and what has no UVs.
    maps: Vec<Maps>,
    /// Which of them each triangle of a model wears.
    set: Vec<u32>,
    /// Holes that light passes on its way.
    open: bool,
    /// Room that rounding needs.
    pub skin: f32,
    pub ior: f32,
    /// Glass is a body, not a thin sheet.
    pub thick: bool,
    /// What of the light goes through where there is `subsurface`.
    pub body: Body,
}
/// Where a ray ends.
pub(super) struct Hit {
    pub far: f32,
    face: usize,
}
/// The surface there.
pub(super) struct Place {
    pub point: V,
    /// Upright on the triangle and on the shape it stands for, towards the ray.
    pub flat: V,
    pub round: V,
    pub normal: V,
    /// Upright on the film in the surface.
    pub film: V,
    /// Where light leaves from, clear of the corners of a coarse shape.
    pub start: V,
    pub spot: Spot,
    /// The way that highlights are drawn out, and how far.
    pub grain: Option<(V, f32)>,
    /// Whether the ray came from outside.
    pub outside: bool,
}

const GRAY: V = [0.42, 0.42, 0.42];

impl Scene {
    pub fn of_model(model: Arc<Model>, maps: Vec<Maps>, ior: f32, thick: bool) -> Self {
        let sets = model.sets();
        let faces = model.mesh.faces.len();
        let bare = maps.len() as u32 + 1;
        let set = (0..faces).map(|f| {
            let own = sets.iter().position(|s| model.shows(s, f));
            own.filter(|_| model.sloped(f)).map_or(bare, |i| i as u32)
        });
        let set = set.collect();
        let mut mesh = Mesh::bare(
            model.mesh.points.clone(),
            model.mesh.normals.clone(),
            Vec::new(),
        );
        mesh.faces.clone_from(&model.mesh.faces);
        Self::new(Kind::Model(model), mesh, maps, set, ior, thick)
    }
    /// `across` cells to the side of a tile.
    pub fn of_field(
        maps: Maps,
        height: &crate::Field,
        relief: Relief,
        size: [f32; 2],
        standing: bool,
        across: usize,
        ior: f32,
    ) -> Self {
        let depth = (relief.depth * relief.scale) as f32 * size[1];
        let up = if standing { [0., 0., 1.] } else { [0., 1., 0.] };
        let level = levels(height, across, across);
        let row = across + 1;
        let mut points = Vec::with_capacity(row * row);
        for j in 0..=across {
            for i in 0..=across {
                let [u, v] = [i, j].map(|k| k as f32 / across as f32);
                // The far edge has the height of the near one, so that tiles meet.
                let h = level[(j % across) * across + i % across];
                let (x, y, z) = ((u - 0.5) * size[0], (h - 1.) * depth, (v - 0.5) * size[1]);
                points.push(if standing { [x, -z, y] } else { [x, y, z] });
            }
        }
        let count = points.len();
        let mut mesh = Mesh::bare(points, vec![up; count], Vec::new());
        mesh.faces = grid(across, across);
        let kind = Kind::Field { size, standing };
        Self::new(kind, mesh, vec![maps], vec![], ior, false)
    }
    /// A ball of `radius`, two tiles around and one from pole to pole.
    pub fn of_ball(
        maps: Maps,
        height: &crate::Field,
        relief: Relief,
        radius: f32,
        across: usize,
        ior: f32,
    ) -> Self {
        let depth = ((relief.depth * relief.scale) as f32).clamp(0., 0.3) * PI;
        let level = levels(height, across, across);
        let around = 2 * across;
        let (mut points, mut normals) = (Vec::new(), Vec::new());
        for j in 0..=across {
            let (sin, cos) = (PI * (0.5 - j as f32 / across as f32)).m_sin_cos();
            // Every height along the edge of the tile would meet in one point.
            let calm = (cos / 0.2).min(1.);
            for i in 0..=around {
                let turn = (i % around) as f32 / around as f32 - 0.5;
                let (s, c) = (TAU * turn).m_sin_cos();
                let out = [s * cos, sin, c * cos];
                let h = level[j.min(across - 1) * across + i % across];
                let far = 1. - depth + depth * (0.5 + (h - 0.5) * calm);
                points.push(mul(out, radius * far));
                normals.push(out);
            }
        }
        let mut mesh = Mesh::bare(points, normals, Vec::new());
        mesh.faces = grid(around, across);
        Self::new(Kind::Ball, mesh, vec![maps], vec![], ior, false)
    }
    fn new(
        kind: Kind,
        mut mesh: Mesh,
        mut maps: Vec<Maps>,
        set: Vec<u32>,
        ior: f32,
        thick: bool,
    ) -> Self {
        mesh.measure();
        let open = maps.iter().any(|m| m.open);
        maps.push(Maps::plain(GRAY, 0.6));
        // What cannot wear a material has the color of a mistake.
        maps.push(Maps::plain([0.35, 0.02, 0.3], 0.6));
        let skin = 2e-5 * mesh.size();
        Self {
            own: mesh.faces.len(),
            tree: Tree::new(&mesh),
            kind,
            mesh,
            maps,
            set,
            open,
            skin,
            ior,
            thick,
            body: Body::new(crate::Volume::default()),
        }
    }
    pub fn with_body(mut self, volume: crate::Volume) -> Self {
        self.body = Body::new(volume);
        self
    }
    /// A floor that bends up into a wall, behind the thing as seen from `yaw`.
    pub fn with_backdrop(mut self, yaw: f32, color: V) -> Self {
        const BEND: usize = 24;
        let [low, high] = self.mesh.bounds;
        let size = self.mesh.size();
        let middle = mul(add(low, high), 0.5);
        let (s, c) = yaw.to_radians().m_sin_cos();
        let (back, right) = ([-s, 0., -c], [c, 0., -s]);
        let floor = low[1] - 1e-4 * size;
        let start = self.mesh.points.len() as u32;
        // Behind, up, and which way it faces: along the floor, around the bend, up the wall.
        let mut line = vec![[-14., 0., 0.], [2.6, 0., 0.]];
        for i in 1..=BEND {
            let (s, c) = (0.5 * PI * i as f32 / BEND as f32).m_sin_cos();
            line.push([2.6 + 2.4 * s, 2.4 * (1. - c), s]);
        }
        line.push([5., 14., 1.]);
        for [far, up, lean] in &line {
            for side in [-16., 16.] {
                let on = add(mul(back, far * size), mul(right, side * size));
                self.mesh
                    .points
                    .push([middle[0] + on[0], floor + up * size, middle[2] + on[2]]);
                let flat = (1. - lean * lean).max(0.).sqrt();
                self.mesh
                    .normals
                    .push(add(mul(back, -lean), [0., flat, 0.]));
            }
        }
        for i in 0..line.len() as u32 - 1 {
            let [a, b, c, d] = [0, 1, 2, 3].map(|k| start + 2 * i + k);
            for corners in [[a, b, c], [b, d, c]] {
                self.mesh.faces.push(Face {
                    corners,
                    slot: 0,
                    object: 0,
                });
            }
        }
        self.tree = Tree::new(&self.mesh);
        let last = self.maps.len() - 2;
        self.maps[last] = Maps::plain(color, 0.6);
        self
    }
    /// The box around the thing, without the backdrop.
    pub fn bounds(&self) -> [V; 2] {
        self.mesh.bounds
    }
    pub fn glows(&self) -> bool {
        self.maps.iter().any(Maps::glows)
    }
    pub fn endless(&self) -> bool {
        matches!(self.kind, Kind::Field { .. })
    }
    pub fn standing(&self) -> bool {
        matches!(self.kind, Kind::Field { standing: true, .. })
    }
    /// Axes along a tile and through it, for a field.
    fn axes(standing: bool) -> ([usize; 2], usize) {
        if standing { ([0, 1], 2) } else { ([0, 2], 1) }
    }
    /// The nearest triangle on a ray.
    pub fn first(&self, from: V, way: V, far: f32) -> Option<Hit> {
        self.each_tile(from, way, far, |from, far| {
            let (far, face) = self.tree.first(from, way, far, |_| true)?;
            Some(Hit { far, face })
        })
    }
    /// Try the tree, or every tile of a field on the way.
    fn each_tile<T>(
        &self,
        from: V,
        way: V,
        far: f32,
        meet: impl Fn(V, f32) -> Option<T>,
    ) -> Option<T> {
        let Kind::Field { size, standing } = self.kind else {
            return meet(from, far);
        };
        let (axes, up) = Self::axes(standing);
        // Only where the ray is between the lowest and the highest place.
        let [low, high] = [
            self.mesh.bounds[0][up] - self.skin,
            self.mesh.bounds[1][up] + self.skin,
        ];
        let (mut near, mut end) = (0_f32, far);
        if way[up].abs() < 1e-9 {
            if from[up] < low || from[up] > high {
                return None;
            }
        } else {
            let [a, b] = [low, high].map(|y| (y - from[up]) / way[up]);
            near = near.max(a.min(b));
            end = end.min(a.max(b));
        }
        if near > end {
            return None;
        }
        const TILES: usize = 256;
        let mut cell =
            [0, 1].map(|a| ((from[axes[a]] + way[axes[a]] * near) / size[a] + 0.5).floor());
        for _ in 0..TILES {
            let mut start = from;
            for a in 0..2 {
                start[axes[a]] -= cell[a] * size[a];
            }
            if let Some(found) = meet(start, far) {
                return Some(found);
            }
            // The side through which the ray leaves this tile.
            let out = [0, 1].map(|a| {
                let speed = way[axes[a]];
                match speed == 0. {
                    true => f32::MAX,
                    false => {
                        let side = (cell[a] + 0.5 * speed.signum()) * size[a];
                        (side - from[axes[a]]) / speed
                    }
                }
            });
            let a = usize::from(out[1] < out[0]);
            if out[a] > end {
                return None;
            }
            cell[a] += way[axes[a]].signum();
        }
        None
    }
    /// Share of light that gets through between two places.
    pub fn passes(&self, from: V, way: V, far: f32) -> f32 {
        if !self.open {
            let blocked = self.each_tile(from, way, far, |from, far| {
                self.tree.hit(from, way, far, true)
            });
            return if blocked.is_some() { 0. } else { 1. };
        }
        let (mut from, mut far, mut left) = (from, far, 1.);
        for _ in 0..32 {
            let Some(hit) = self.first(from, way, far) else {
                return left;
            };
            let (uv, maps) = self.uv(&hit, add(from, mul(way, hit.far)));
            left *= 1. - maps.cover(uv);
            if left < 1e-3 {
                return 0.;
            }
            let step = hit.far + self.skin;
            from = add(from, mul(way, step));
            far -= step;
        }
        left
    }
    /// Shares of the three corners at a place on a triangle. A field has the place moved
    /// into its one tile first.
    fn weights(&self, face: usize, point: V) -> V {
        let [a, b, c] = self.mesh.corners(face);
        let point = match self.kind {
            Kind::Field { size, standing } => {
                let mut near = point;
                for (axis, size) in Self::axes(standing).0.into_iter().zip(size) {
                    near[axis] -= ((point[axis] - a[axis]) / size).round() * size;
                }
                near
            }
            _ => point,
        };
        let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(point, a));
        let n = cross(ab, ac);
        let all = dot(n, n).max(1e-38);
        let v = (dot(cross(ap, ac), n) / all).clamp(0., 1.);
        let w = (dot(cross(ab, ap), n) / all).clamp(0., 1. - v);
        [1. - v - w, v, w]
    }
    fn uv(&self, hit: &Hit, point: V) -> ([f32; 2], &Maps) {
        let last = self.maps.len();
        if hit.face >= self.own {
            return ([0.5; 2], &self.maps[last - 2]);
        }
        match &self.kind {
            Kind::Model(model) => {
                let set = self.set[hit.face] as usize;
                if set + 1 == last {
                    return ([0.5; 2], &self.maps[set]);
                }
                let by = self.weights(hit.face, point);
                let uv = model.uv(hit.face);
                let uv = [0, 1].map(|a| (0..3).map(|k| uv[k][a] * by[k]).sum::<f32>());
                (uv, &self.maps[set])
            }
            Kind::Field { size, standing } => {
                let down = if *standing { -point[1] } else { point[2] };
                let uv = [point[0] / size[0] + 0.5, down / size[1] + 0.5];
                (uv, &self.maps[0])
            }
            Kind::Ball => {
                let [x, y, z] = unit(point);
                let u = 2. * (x.m_atan2(z) / TAU + 0.5);
                ([u, 0.5 - y.clamp(-1., 1.).m_asin() / PI], &self.maps[0])
            }
        }
    }
    /// The surface where a ray from `from` ended.
    pub fn place(&self, hit: &Hit, from: V, way: V) -> Place {
        let reached = add(from, mul(way, hit.far));
        let by = self.weights(hit.face, reached);
        let corners = self.mesh.corners(hit.face);
        let (uv, maps) = self.uv(hit, reached);
        let spot = maps.at(uv);
        let mut flat = unit(cross(
            sub(corners[1], corners[0]),
            sub(corners[2], corners[0]),
        ));
        let ends = self.mesh.faces[hit.face]
            .corners
            .map(|c| self.mesh.normals[c as usize]);
        let point = match self.endless() {
            true => reached,
            false => mix(corners, by),
        };
        let mut round = unit(mix(ends, by));
        let own = hit.face < self.own;
        // The axes of the normal map, as they come and not made upright.
        let (mixed, along, across) = match &self.kind {
            _ if !own => (round, [0.; 3], [0.; 3]),
            Kind::Model(model) => {
                let at = model.at(hit.face, by);
                let side = if model.straight(hit.face) { 1. } else { -1. };
                (at.mixed, at.tangent, mul(cross(at.mixed, at.tangent), side))
            }
            Kind::Field { .. } => (round, [1., 0., 0.], cross(round, [1., 0., 0.])),
            Kind::Ball => {
                let around = round[0].m_hypot(round[2]).max(1e-6);
                let east = [round[2] / around, 0., -round[0] / around];
                (round, east, cross(round, east))
            }
        };
        if dot(flat, round) < 0. {
            flat = mul(flat, -1.);
        }
        let turned = |[x, y, z]: V| unit(add(add(mul(along, x), mul(across, y)), mul(mixed, z)));
        let mut normal = turned(spot.normal);
        let film = spot.film.filter(|_| own).map(turned);
        let outside = dot(flat, way) < 0.;
        if !outside {
            [flat, round, normal] = [flat, round, normal].map(|n| mul(n, -1.));
        }
        // A coarse shape would shade itself along its corners. After J. Hanika, Hacking the
        // Shadow Terminator, 2021.
        let start = match &self.kind {
            Kind::Model(_) if own => {
                let turn = if outside { 1. } else { -1. };
                let lift: [V; 3] = std::array::from_fn(|k| {
                    let n = mul(ends[k], turn);
                    let below = dot(sub(point, corners[k]), n).min(0.);
                    sub(point, mul(n, below))
                });
                mix(lift, by)
            }
            _ => point,
        };
        let normal = facing(normal, flat, mul(way, -1.));
        let film = film.map_or(normal, |n| {
            let n = if outside { n } else { mul(n, -1.) };
            facing(n, flat, mul(way, -1.))
        });
        let grain = spot.grain.filter(|_| own);
        Place {
            point,
            flat,
            round,
            normal,
            film,
            start,
            grain: grain.map(|g| (g.along(normal, along, across), g.strength)),
            spot,
            outside,
        }
    }
}

/// Turns a normal just so far that its mirror image of the eye stays above the surface.
pub(super) fn facing(normal: V, flat: V, view: V) -> V {
    let least = 0.05_f32.min(0.9 * dot(view, flat));
    let above = |n: V| {
        let mirrored = 2. * dot(n, view) * dot(n, flat) - dot(view, flat);
        dot(n, view) > 0. && mirrored >= least
    };
    if above(normal) {
        return normal;
    }
    let (mut low, mut high) = (0., 1.);
    for _ in 0..8 {
        let half = 0.5 * (low + high);
        match above(unit(add(mul(normal, 1. - half), mul(flat, half)))) {
            true => high = half,
            false => low = half,
        }
    }
    unit(add(mul(normal, 1. - high), mul(flat, high)))
}

/// Heights at the corners of a grid over the tile, each the mean of what lies around it.
fn levels(height: &crate::Field, w: usize, h: usize) -> Vec<f32> {
    let [tw, th] = height.dimensions().map(|n| n as usize);
    let pixels = height.pixels();
    let mut out = vec![0.; w * h];
    let run = |first: usize, band: &mut [f32]| {
        for (k, x) in band.iter_mut().enumerate() {
            let (i, j) = (k % w, first + k / w);
            let (across, down) = (tw / w, th / h);
            if across < 2 || down < 2 {
                let [u, v] = [(i, w), (j, h)].map(|(i, n)| i as f64 / n as f64);
                *x = height.sample(u, v)?.clamp(0., 1.);
                continue;
            }
            let start = |i: usize, n: usize, t: usize, count: usize| i * t / n + t - count / 2;
            let (x0, y0) = (start(i, w, tw, across), start(j, h, th, down));
            let mut sum = 0.;
            for y in y0..y0 + down {
                for x in x0..x0 + across {
                    sum += pixels[(y % th) * tw + x % tw].clamp(0., 1.);
                }
            }
            *x = sum / (across * down) as f32;
        }
        Ok(())
    };
    parallel::rows(&mut out, w, 16384, run).expect("nothing here fails");
    out
}
fn grid(w: usize, h: usize) -> Vec<Face> {
    let mut faces = Vec::with_capacity(2 * w * h);
    let row = w as u32 + 1;
    for j in 0..h as u32 {
        for i in 0..w as u32 {
            let a = j * row + i;
            for corners in [[a, a + row, a + 1], [a + 1, a + row, a + row + 1]] {
                faces.push(Face {
                    corners,
                    slot: 0,
                    object: 0,
                });
            }
        }
    }
    faces
}

/// Distance from which a lens with these half angles, as tangents, sees all `points`, and
/// the middle to aim at. Rows of `axes` are right, up and towards the eye.
pub(super) fn fit(points: &[V], axes: [V; 3], tangents: [f32; 2]) -> (V, f32) {
    let local: Vec<V> = points.iter().map(|p| axes.map(|a| dot(*p, a))).collect();
    let mut middle = [0.; 3];
    for a in 0..3 {
        let low = local.iter().fold(f32::MAX, |m, p| m.min(p[a]));
        let high = local.iter().fold(f32::MIN, |m, p| m.max(p[a]));
        middle[a] = 0.5 * (low + high);
    }
    let mut far = 0.;
    for _ in 0..6 {
        far = local.iter().fold(1e-6, |m: f32, p| {
            let side = |a: usize| (p[a] - middle[a]).abs() / tangents[a];
            m.max(p[2] - middle[2] + side(0).max(side(1)))
        });
        // Near things look larger, so the picture is not even around the middle of the box.
        for a in 0..2 {
            let seen = |p: &V| (p[a] - middle[a]) / (far - p[2] + middle[2]);
            let low = local.iter().fold(f32::MAX, |m, p| m.min(seen(p)));
            let high = local.iter().fold(f32::MIN, |m, p| m.max(seen(p)));
            middle[a] += 0.5 * (low + high) * far;
        }
    }
    let world = |[x, y, z]: V| add(add(mul(axes[0], x), mul(axes[1], y)), mul(axes[2], z));
    (world(middle), far)
}
pub(super) fn far_apart([low, high]: [V; 2]) -> f32 {
    length(sub(high, low)).max(1e-6)
}
