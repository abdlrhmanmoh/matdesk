//! Orthographic CPU inspection of an evaluated PBR run.
use crate::{Error, Pixels, Run, linear_to_srgb, studio};
use std::f32::consts::{PI, TAU};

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
        })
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
        if !yaw.is_finite() || !pitch.is_finite() || !(0.01..=20.).contains(&zoom) {
            return Err(Error::InvalidParameter("camera"));
        }
        let (sy, cy) = yaw.to_radians().sin_cos();
        let (sx, cx) = pitch.to_radians().sin_cos();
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
            View::Sphere => grid(96, &|u, v| {
                let (s, c) = ((u - 0.5) * TAU).sin_cos();
                let (y, r) = ((0.5 - v) * PI).sin_cos();
                let n = [s * r, y, c * r];
                Vertex {
                    p: n,
                    n,
                    t: [c, 0., -s],
                    eye: Z,
                    lying: false,
                    u: 2. * u,
                    v,
                }
            }),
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
                            u,
                            v,
                        }
                    })
                }
            }
            View::Plane | View::Tiled => {
                let repeats = if view == View::Plane { 1. } else { 3. };
                grid(size.clamp(32, 384) as usize, &|u, v| {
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
        crate::parallel::rows(&mut rgb, 3 * width, 3 * 8192, |top, rgb| {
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
            p: [2. * u - 1., 1. - 2. * v, (h - 0.5) * 0.044 / repeats],
            n: Z,
            t: X,
            eye: Z,
            lying: false,
            u: u * repeats,
            v: v * repeats,
        }
    }
    fn shade(&self, v: Vertex) -> [u8; 3] {
        let taps = Taps::new(self.dims, v.u, v.v);
        let n = v.mapped(taps.rgb(self.normal));
        let base = taps.rgb(self.base);
        let ao = taps.scalar(self.ao);
        let rough = taps.scalar(self.rough);
        let metal = taps.scalar(self.metal);
        let glow = self.emissive.map_or([0.; 3], |f| taps.rgb(f));
        let cover = self.opacity.map_or(1., |f| taps.scalar(f));
        // Soft light from the window and the strip of the studio, which shiny surfaces mirror.
        let key = dot(n, [-0.6, 0.64, 0.48]).max(0.);
        let rim = dot(n, [0.85, 0.48, -0.21]).max(0.);
        let [facing, eye] = match v.lying {
            true => [n, unit(v.eye)].map(studio::lay),
            false => [n, unit(v.eye)],
        };
        let tint = base.map(|c| c.clamp(0., 1.));
        let mirrored = studio::reflection(facing, eye, tint, rough, metal);
        std::array::from_fn(|i| {
            let c = base[i].clamp(0., 1.);
            let diffuse = c * (1. - metal) * (0.28 + 1.25 * key + [0.35, 0.46, 0.63][i] * rim);
            let shown = crate::export::show((diffuse + mirrored[i]) * ao, glow[i], cover);
            (255. * linear_to_srgb(shown.clamp(0., 1.))).round() as u8
        })
    }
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
                    u: dot(w, [a.u, b.u, c.u]),
                    v: dot(w, [a.v, b.v, c.v]),
                });
                self.rgb[3 * i..3 * i + 3].copy_from_slice(&color)
            }
        }
    }
}
