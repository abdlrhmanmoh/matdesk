//! Orthographic CPU inspection of an evaluated PBR run.
use crate::layers::{self, Body, COAT_ROUGH, FILM, Layers, SHEEN_ROUGH};
use crate::mathlib::Math as _;
use crate::{Error, Light, Lighting, Pixels, Run, linear_to_srgb, studio};

pub const MAPS: [&str; 6] = [
    "base_color",
    "normal",
    "ao",
    "roughness",
    "metallic",
    "height",
];
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    Sphere,
    Cube,
    Plane,
    Tiled,
    Quad,
}
#[derive(Clone, Copy)]
pub struct Camera {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
}
impl View {
    pub fn camera(self) -> Camera {
        let (yaw, pitch, zoom) = match self {
            Self::Cube => (32., 24., 0.67),
            Self::Plane => (0., -61., 1.),
            _ => (0., 0., 1.),
        };
        Camera { yaw, pitch, zoom }
    }
}

/// How the height map shapes a view. Never changes a map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Relief {
    /// Distance from height 0 to height 1, as a share of the height of a tile.
    pub depth: f64,
    /// 1 shows the depth as it is, 0 leaves the shape smooth, more exaggerates it.
    pub scale: f64,
    /// 1 is quick. 2 looks twice as closely, for fine relief or a final picture.
    pub detail: f64,
}
impl Default for Relief {
    fn default() -> Self {
        Self {
            depth: 0.022,
            scale: 1.,
            detail: 1.,
        }
    }
}
impl Relief {
    pub const SCALE: crate::NumberRange = crate::NumberRange::between(0., 20.);
    pub const DETAIL: crate::NumberRange = crate::NumberRange::between(0.25, 4.);
}

mod globe;
#[cfg(test)]
mod tests;

type V = [f32; 3];
fn add(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] + b[i])
}
fn mul(a: V, s: f32) -> V {
    a.map(|x| x * s)
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross([x, y, z]: V, [a, b, c]: V) -> V {
    [y * c - z * b, z * a - x * c, x * b - y * a]
}
fn unit(a: V) -> V {
    mul(a, 1. / dot(a, a).max(1e-20).sqrt())
}
const X: V = [1., 0., 0.];
const Y: V = [0., 1., 0.];
const Z: V = [0., 0., 1.];
/// Direction of the window, the main light.
pub(crate) const KEY: V = [-0.6, 0.64, 0.48];
/// Direction of the strip of light behind.
const RIM: V = [0.85, 0.48, -0.21];
const RIM_COLOR: V = [0.35, 0.46, 0.63];

// Four wrapped taps, shared by all channels. UV zero is the tile boundary.
struct Taps {
    indices: [usize; 4],
    weights: [f32; 4],
}
impl Taps {
    fn new([w, h]: [u32; 2], u: f32, v: f32) -> Self {
        fn axis(t: f32, n: u32) -> (usize, usize, f32) {
            let p = t * n as f32 - 0.5;
            let i = (p.floor() as i64).rem_euclid(n as i64) as usize;
            (i, (i + 1) % n as usize, p - p.floor())
        }
        let (x, a, s) = axis(u, w);
        let (y, b, t) = axis(v, h);
        let w = w as usize;
        Self {
            indices: [y * w + x, y * w + a, b * w + x, b * w + a],
            weights: [(1. - s) * (1. - t), s * (1. - t), (1. - s) * t, s * t],
        }
    }
    fn scalar(&self, f: Pixels<f32>) -> f32 {
        (0..4)
            .map(|i| self.weights[i] * f[self.indices[i]])
            .sum::<f32>()
            .clamp(0., 1.)
    }
    fn rgb(&self, f: Pixels<V>) -> V {
        (0..4).fold([0.; 3], |a, i| {
            add(a, mul(f[self.indices[i]], self.weights[i]))
        })
    }
}

/// Borrows the floating-point maps, with `opacity` and `emissive` if evaluated; camera changes never invoke the graph.
pub struct Material<'a> {
    dims: [u32; 2],
    base: Pixels<'a, V>,
    normal: Pixels<'a, V>,
    ao: Pixels<'a, f32>,
    rough: Pixels<'a, f32>,
    metal: Pixels<'a, f32>,
    height: Pixels<'a, f32>,
    opacity: Option<Pixels<'a, f32>>,
    emissive: Option<Pixels<'a, V>>,
    transmission: Option<Pixels<'a, f32>>,
    anisotropy: Option<Pixels<'a, f32>>,
    rotation: Option<Pixels<'a, f32>>,
    subsurface: Option<Pixels<'a, f32>>,
    /// Weight and roughness.
    coat: [Option<Pixels<'a, f32>>; 2],
    sheen: [Option<Pixels<'a, f32>>; 2],
    sheen_color: Option<Pixels<'a, V>>,
    film: [Option<Pixels<'a, f32>>; 2],
    film_normal: Option<Pixels<'a, V>>,
    ior: f32,
    body: Body,
    light: Lighting,
    relief: Relief,
}
impl<'a> Material<'a> {
    pub fn new(run: &'a Run) -> Result<Self, Error> {
        let base = run
            .color("base_color")
            .ok_or(Error::InvalidParameter("expected RGB base_color"))?;
        let scalar = |name| {
            run.get(name)
                .map(|f| f.pixels())
                .ok_or(Error::InvalidParameter(name))
        };
        Ok(Self {
            dims: base.dimensions(),
            base: base.pixels(),
            normal: run
                .normal("normal")
                .ok_or(Error::InvalidParameter("expected tangent normal"))?
                .pixels(),
            ao: scalar("ao")?,
            rough: scalar("roughness")?,
            metal: scalar("metallic")?,
            height: scalar("height")?,
            opacity: run.get("opacity").map(|f| f.pixels()),
            emissive: run.color("emissive").map(|f| f.pixels()),
            transmission: run.get("transmission").map(|f| f.pixels()),
            anisotropy: run.get("anisotropy").map(|f| f.pixels()),
            rotation: run.get("anisotropy_rotation").map(|f| f.pixels()),
            subsurface: run.get("subsurface").map(|f| f.pixels()),
            coat: ["coat_weight", "coat_roughness"].map(|n| run.get(n).map(|f| f.pixels())),
            sheen: ["sheen_weight", "sheen_roughness"].map(|n| run.get(n).map(|f| f.pixels())),
            sheen_color: run.color("sheen_color").map(|f| f.pixels()),
            film: ["film_weight", "film_thickness"].map(|n| run.get(n).map(|f| f.pixels())),
            film_normal: run.normal("film_normal").map(|f| f.pixels()),
            ior: 1.5,
            body: Body::new(crate::Volume::default()),
            light: Light::Front.into(),
            relief: Relief::default(),
        })
    }
    pub fn with_relief(mut self, relief: Relief) -> Self {
        self.relief = relief;
        self
    }
    /// Shown depth in tile heights.
    fn rise(&self) -> f32 {
        (self.relief.depth * self.relief.scale).clamp(0., 0.3) as f32
    }
    /// Where the light comes from. `Light::Behind` shows glass as a window by day.
    pub fn with_light(mut self, light: impl Into<Lighting>) -> Self {
        self.light = light.into();
        self
    }
    /// Refractive index where `transmission` lets light through; 1.5 is window glass.
    pub fn with_ior(mut self, ior: f64) -> Self {
        self.ior = ior as f32;
        self
    }
    /// The refractive index, and how far light comes through where there is `subsurface`.
    pub fn with_volume(mut self, volume: crate::Volume) -> Self {
        self.body = Body::new(volume);
        self.with_ior(volume.ior)
    }
    /// Row-major sRGB8. Quad uses four size-square panels with preset cameras.
    pub fn render(&self, view: View, size: u32, camera: Camera) -> Result<Vec<u8>, Error> {
        self.render_rect(view, [size, size], camera)
    }
    /// Render rectangular panels without stretching the sphere or cube.
    pub fn render_rect(
        &self,
        view: View,
        [w, h]: [u32; 2],
        camera: Camera,
    ) -> Result<Vec<u8>, Error> {
        let size = w.min(h);
        if ![w, h].iter().all(|n| (1..=4096).contains(n)) {
            return Err(Error::InvalidExtent);
        }
        if view == View::Quad {
            let mut out = vec![0; 12 * w as usize * h as usize];
            let stride = 3 * w as usize;
            for (k, v) in [View::Sphere, View::Cube, View::Plane, View::Tiled]
                .into_iter()
                .enumerate()
            {
                let panel = self.render_rect(v, [w, h], v.camera())?;
                for (y, row) in panel.chunks_exact(stride).enumerate() {
                    let start = ((k / 2 * h as usize + y) * 2 + k % 2) * stride;
                    out[start..start + stride].copy_from_slice(row)
                }
            }
            return Ok(out);
        }
        let Camera { yaw, pitch, zoom } = camera;
        if !Relief::SCALE.contains(self.relief.scale)
            || !Relief::DETAIL.contains(self.relief.detail)
            || !(self.relief.depth.is_finite() && self.relief.depth >= 0.)
        {
            return Err(Error::InvalidParameter("relief"));
        }
        if !yaw.is_finite() || !pitch.is_finite() || !(0.01..=20.).contains(&zoom) {
            return Err(Error::InvalidParameter("camera"));
        }
        let (sy, cy) = yaw.to_radians().m_sin_cos();
        let (sx, cx) = pitch.to_radians().m_sin_cos();
        let rotate = |[x, y, z]: V| {
            let d = cy * z - sy * x;
            [cy * x + sy * z, cx * y - sx * d, sx * y + cx * d]
        };
        // Seen head-on, a plane would mirror nothing but the viewer. It then reflects like
        // the floor of the studio, which also keeps the horizon out of the picture.
        let lying = matches!(view, View::Plane | View::Tiled) && cx * cy > 0.8;
        let mut patches = Vec::new();
        let mut grid = |steps: usize, surface: &dyn Fn(f32, f32) -> Vertex| {
            let mut patch = Vec::with_capacity((steps + 1).pow(2));
            for j in 0..=steps {
                patch.extend((0..=steps).map(|i| {
                    let mut v = surface(i as f32 / steps as f32, j as f32 / steps as f32);
                    let [x, y, z] = rotate(v.p);
                    let half = size as f32 * 0.5;
                    let scale = half * zoom * 0.94;
                    v.p = [w as f32 * 0.5 + x * scale, h as f32 * 0.5 - y * scale, z];
                    // The eye is close enough for flat ground to mirror more than one spot.
                    v.at = [0.5 * x, 0.5 * y];
                    v.lying = lying;
                    v.eye = if lying {
                        add(studio::ABOVE, [-0.15 * x, -0.15 * y, 0.])
                    } else {
                        [-0.4 * x, -0.4 * y, 1.]
                    };
                    v.n = rotate(v.n);
                    v.t = rotate(v.t);
                    v
                }));
            }
            patches.push((steps + 1, patch));
        };
        match view {
            // Traced below, one ray per pixel.
            View::Sphere => {}
            View::Cube => {
                for (n, t) in [
                    (Z, X),
                    (X, mul(Z, -1.)),
                    (mul(Z, -1.), mul(X, -1.)),
                    (mul(X, -1.), Z),
                    (Y, X),
                    (mul(Y, -1.), X),
                ] {
                    grid(40, &|u, v| {
                        let p = add(n, add(mul(t, 2. * u - 1.), mul(cross(n, t), 1. - 2. * v)));
                        let core = p.map(|x| x.clamp(-0.8, 0.8));
                        let n = unit(add(p, mul(core, -1.)));
                        Vertex {
                            p: add(core, mul(n, 0.2)),
                            n,
                            t,
                            eye: Z,
                            lying: false,
                            at: [0.; 2],
                            pace: [0.5; 2],
                            u,
                            v,
                        }
                    })
                }
            }
            View::Plane | View::Tiled => {
                let repeats = if view == View::Plane { 1. } else { 3. };
                let fine = f64::from(size.clamp(32, 384)) * self.relief.detail;
                grid((fine as usize).max(32), &|u, v| {
                    let mut point = self.plane(u, v, repeats);
                    point.p[0] *= w as f32 / size as f32;
                    point.p[1] *= h as f32 / size as f32;
                    point
                })
            }
            View::Quad => unreachable!(),
        }
        let width = w as usize;
        let mut rgb = vec![38; 3 * width * h as usize];
        let half = size as f32;
        crate::parallel::rows(&mut rgb, 3 * width, 3 * 8192, |top, rgb| {
            if self.transmission.is_some()
                || self.subsurface.is_some() && self.light.light.rear().is_some()
            {
                for (i, texel) in rgb.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                    let x = (i % width) as f32 + 0.5 - w as f32 * 0.5;
                    let y = h as f32 * 0.5 - (top + i / width) as f32 - 0.5;
                    let board = self.light.light.backdrop([x / half, y / half], 0.);
                    let board = board.map(|c| self.light.expose(c));
                    *texel = board.map(|c| (255. * linear_to_srgb(c)).round() as u8);
                }
            }
            if view == View::Sphere {
                self.globe([w, h], camera, top, rgb);
            }
            self.draw(&patches, Frame::new(width, top, rgb));
            Ok(())
        })?;
        Ok(rgb)
    }
    // Submission order decides equal depths, so each band replays every patch.
    fn draw(&self, patches: &[(usize, Vec<Vertex>)], mut frame: Frame) {
        for (stride, patch) in patches {
            for rows in patch.windows(2 * stride).step_by(*stride) {
                let (prev, row) = rows.split_at(*stride);
                for i in 0..stride - 1 {
                    frame.triangle([prev[i], row[i], prev[i + 1]], self);
                    frame.triangle([prev[i + 1], row[i], row[i + 1]], self)
                }
            }
        }
    }
    fn plane(&self, u: f32, v: f32, repeats: f32) -> Vertex {
        let h = Taps::new(self.dims, u * repeats, v * repeats).scalar(self.height);
        // The map already encodes the height slope; use the undisplaced basis.
        Vertex {
            p: [
                2. * u - 1.,
                1. - 2. * v,
                (h - 0.5) * 2. * self.rise() / repeats,
            ],
            n: Z,
            t: X,
            eye: Z,
            lying: false,
            at: [0.; 2],
            pace: [0.5 * repeats; 2],
            u: u * repeats,
            v: v * repeats,
        }
    }
    /// Share of the window that the relief next to a spot of this height leaves in sight.
    fn reached(&self, v: &Vertex, height: f32) -> f32 {
        // Length of a tile where the spot lies turns the depth into units of the scene.
        let depth = self.rise() / v.pace[1];
        let n = unit(v.n);
        if depth <= 1e-4 {
            return 1.;
        }
        // Where the shape itself turns away from the window, relief still catches its light and
        // still throws shade. So nothing may change abruptly along that line.
        let climb = dot(KEY, n).max(0.02);
        let t = unit(add(v.t, mul(n, -dot(v.t, n))));
        let along = [dot(KEY, t) * v.pace[0], -dot(KEY, cross(n, t)) * v.pace[1]];
        // Above height 1 nothing is in the way.
        let far = ((1. - height) * depth / climb).min(0.3);
        let steps = (10. * self.relief.detail).ceil().max(4.) as usize;
        let mut hidden = 0_f32;
        for i in 1..=steps {
            // Closer together near the spot, where the shadow is sharp.
            let way = (i as f32 / steps as f32).m_powi(2) * far;
            let taps = Taps::new(self.dims, v.u + along[0] * way, v.v + along[1] * way);
            let above = (taps.scalar(self.height) - height) * depth - climb * way;
            // The window is wide, so its edge blurs with distance.
            hidden = hidden.max(above / (0.35 * way + 0.03 * depth));
        }
        1. - 0.85 * hidden.clamp(0., 1.)
    }
    /// Settings for a model: its own shape is there already, so nothing is displaced.
    pub(crate) fn for_model(mut self, volume: crate::Volume, light: Lighting) -> Self {
        self.relief.scale = 0.;
        self.with_volume(volume).with_light(light)
    }
    /// Linear light from a place on a model.
    pub(crate) fn light(&self, corner: Corner) -> V {
        let [u, v] = corner.uv;
        let taps = Taps::new(self.dims, u, v);
        let [x, y, z] = taps.rgb(self.normal);
        let n = add(mul(corner.tangent, x), mul(corner.across, y));
        let [a, b] = corner.at;
        let place = Vertex {
            p: [0.; 3],
            n: corner.normal,
            t: corner.tangent,
            eye: [-0.8 * a, -0.8 * b, 1.],
            lying: false,
            at: corner.at,
            pace: [0.; 2],
            u,
            v,
        };
        self.lit(
            &place,
            &taps,
            unit(add(n, mul(corner.normal, z))),
            corner.lit,
            [corner.tangent, corner.across],
        )
    }
    /// Mixed as directions without a sign, so that 0 and a full turn meet.
    fn grain(&self, taps: &Taps) -> Option<studio::Grain> {
        use std::f32::consts::TAU;
        let strength = taps.scalar(self.anisotropy?);
        let turns = self.rotation.map_or(0., |f| {
            let mut way = [0.; 2];
            for k in 0..4 {
                let (sin, cos) = (2. * TAU * f[taps.indices[k]]).m_sin_cos();
                way[0] += taps.weights[k] * cos;
                way[1] += taps.weights[k] * sin;
            }
            way[1].m_atan2(way[0]) / (2. * TAU)
        });
        studio::Grain::new(strength, turns)
    }
    /// What lies on a spot, if anything does.
    fn layers(&self, taps: &Taps) -> Option<Layers> {
        if self.coat[0].is_none() && self.sheen[0].is_none() && self.film[0].is_none() {
            return None;
        }
        let at = |f: Option<Pixels<f32>>, none| f.map_or(none, |f| taps.scalar(f));
        Layers::new(
            [at(self.coat[0], 0.), at(self.coat[1], COAT_ROUGH)],
            [at(self.sheen[0], 0.), at(self.sheen[1], SHEEN_ROUGH)],
            self.sheen_color.map_or([1.; 3], |f| taps.rgb(f)),
            [at(self.film[0], 0.), at(self.film[1], FILM)],
        )
    }
    fn shade(&self, v: Vertex) -> [u8; 3] {
        let taps = Taps::new(self.dims, v.u, v.v);
        let n = v.mapped(taps.rgb(self.normal));
        let open = self.reached(&v, taps.scalar(self.height));
        let round = unit(v.n);
        let t = unit(add(v.t, mul(round, -dot(v.t, round))));
        let shown = self.lit(&v, &taps, n, open, [t, cross(round, t)]);
        shown.map(|c| (255. * linear_to_srgb(c.clamp(0., 1.))).round() as u8)
    }
    /// What leaves a spot towards the eye; `open` is the share of the window in sight.
    fn lit(&self, v: &Vertex, taps: &Taps, n: V, open: f32, [t, up]: [V; 2]) -> V {
        let base = taps.rgb(self.base);
        let ao = taps.scalar(self.ao);
        let rough = taps.scalar(self.rough);
        let metal = taps.scalar(self.metal);
        let glow = self.emissive.map_or([0.; 3], |f| taps.rgb(f));
        let cover = self.opacity.map_or(1., |f| taps.scalar(f));
        // Soft light from the window and the strip of the studio, which shiny surfaces mirror.
        let key = dot(n, KEY).max(0.);
        let key = key * open;
        let rim = dot(n, RIM).max(0.);
        let [facing, eye] = match v.lying {
            true => [n, unit(v.eye)].map(studio::lay),
            false => [n, unit(v.eye)],
        };
        let tint = base.map(|c| c.clamp(0., 1.));
        let clear = self.transmission.map_or(0., |f| taps.scalar(f)) * (1. - metal);
        let behind = if clear > 0. {
            let eye = if v.lying { Z } else { eye };
            let shift = studio::bend(n, eye, self.ior);
            self.light
                .light
                .backdrop([0, 1].map(|a| v.at[a] + 0.45 * shift[a]), rough)
        } else {
            [0.; 3]
        };
        let straight = match self.transmission {
            Some(_) => studio::mirror(self.ior),
            None => 0.04,
        };
        let mirrored = match self.grain(taps) {
            Some(grain) => {
                let along = grain.along(n, t, up);
                let along = if v.lying { studio::lay(along) } else { along };
                let drawn = (along, grain.strength);
                studio::brushed(
                    facing,
                    eye,
                    drawn,
                    tint,
                    [rough, metal],
                    straight,
                    self.light.light,
                )
            }
            None => studio::reflection(facing, eye, tint, rough, metal, straight, self.light.light),
        };
        let [all, strong, edge] = self.light.light.matte([0.28, 1.25, 1.]);
        let glow = self.light.glow(glow);
        let seen = self.layers(taps).map(|l| {
            let smooth = unit(v.n);
            let spot = layers::Spot {
                smooth: if v.lying { studio::lay(smooth) } else { smooth },
                eye,
                normal: n,
                view: if v.lying { Z } else { eye },
                film: self.film_normal.map_or(facing, |f| {
                    let [x, y, z] = taps.rgb(f);
                    let lies = unit(add(add(mul(t, x), mul(up, y)), mul(smooth, z)));
                    if v.lying { studio::lay(lies) } else { lies }
                }),
                rough,
            };
            let lamps = [
                (KEY, [strong * open; 3]),
                (RIM, RIM_COLOR.map(|c| c * edge)),
            ];
            l.seen(&spot, all, lamps, self.light.light)
        });
        let rear = (self.subsurface)
            .map(|f| self.body.passed(taps.scalar(f), tint))
            .zip(self.light.light.rear());
        std::array::from_fn(|i| {
            let c = base[i].clamp(0., 1.);
            let mut diffuse = c * (1. - metal) * (all + strong * key + edge * RIM_COLOR[i] * rim);
            let mut through = clear * c * behind[i];
            if let Some(((share, color), rear)) = rear {
                diffuse *= 1. - share;
                through += share * color[i] * (1. - metal) * (1. - clear) * rear[i];
            }
            let mut front = (diffuse * (1. - clear) + mirrored[i]) * ao * self.light.light.front();
            if let Some(seen) = &seen {
                let over = seen.coat[i] + seen.fiber[i] * ao;
                front = front * seen.under[i] + over * self.light.light.front();
                through *= seen.under[i];
            }
            let lit = self.light.expose(front + through);
            crate::export::show(lit, glow[i], cover)
        })
    }
}
/// A place on a model as the camera sees it: right, up and towards the eye.
pub(crate) struct Corner {
    /// The three vectors that renderers mix by the normal map, not made upright.
    pub normal: V,
    pub tangent: V,
    pub across: V,
    /// Place in the picture, 0 in its middle.
    pub at: [f32; 2],
    pub uv: [f32; 2],
    /// Share of the window that is in sight.
    pub lit: f32,
}
#[derive(Clone, Copy)]
struct Vertex {
    p: V,
    n: V,
    t: V,
    /// Towards the viewer.
    eye: V,
    /// Mirrors the studio from its floor.
    lying: bool,
    /// Place in the picture, for the board behind glass.
    at: [f32; 2],
    /// Tiles passed per unit of length along the tangent and up the tile.
    pace: [f32; 2],
    u: f32,
    v: f32,
}
impl Vertex {
    fn mapped(self, [x, y, z]: V) -> V {
        let n = unit(self.n);
        let t = unit(add(self.t, mul(n, -dot(self.t, n))));
        unit(add(add(mul(t, x), mul(cross(n, t), y)), mul(n, z)))
    }
}
/// A horizontal band of whole rows starting at `top`.
struct Frame<'a> {
    width: usize,
    top: usize,
    rgb: &'a mut [u8],
    depth: Vec<f32>,
}
impl<'a> Frame<'a> {
    fn new(width: usize, top: usize, rgb: &'a mut [u8]) -> Self {
        Self {
            width,
            top,
            depth: vec![f32::NEG_INFINITY; rgb.len() / 3],
            rgb,
        }
    }
    fn triangle(&mut self, [a, b, c]: [Vertex; 3], mat: &Material) {
        let bounds = |i: usize, lo: usize, hi: usize| {
            let (x, y, z) = (a.p[i], b.p[i], c.p[i]);
            (x.min(y).min(z) as usize).max(lo)..(x.max(y).max(z).ceil() as usize).min(hi)
        };
        let rows = bounds(1, self.top, self.top + self.depth.len() / self.width);
        if rows.is_empty() {
            return;
        }
        let edge = |p: V, q: V, r: V| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
        let area = edge(a.p, b.p, c.p);
        if area >= -1e-8 {
            return;
        }
        for y in rows {
            for x in bounds(0, 0, self.width) {
                let p = [x as f32 + 0.5, y as f32 + 0.5, 0.];
                let w = [
                    edge(b.p, c.p, p) / area,
                    edge(c.p, a.p, p) / area,
                    edge(a.p, b.p, p) / area,
                ];
                if w.iter().any(|&x| x < -1e-6) {
                    continue;
                }
                let i = (y - self.top) * self.width + x;
                let z = dot(w, [a.p[2], b.p[2], c.p[2]]);
                if z <= self.depth[i] {
                    continue;
                }
                self.depth[i] = z;
                let blend = |a, b, c| add(add(mul(a, w[0]), mul(b, w[1])), mul(c, w[2]));
                let color = mat.shade(Vertex {
                    p,
                    n: blend(a.n, b.n, c.n),
                    t: blend(a.t, b.t, c.t),
                    eye: blend(a.eye, b.eye, c.eye),
                    lying: a.lying,
                    pace: a.pace,
                    at: std::array::from_fn(|i| dot(w, [a.at[i], b.at[i], c.at[i]])),
                    u: dot(w, [a.u, b.u, c.u]),
                    v: dot(w, [a.v, b.v, c.v]),
                });
                self.rgb[3 * i..3 * i + 3].copy_from_slice(&color)
            }
        }
    }
}
