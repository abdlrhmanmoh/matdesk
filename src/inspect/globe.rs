//! The sphere, displaced by the height map. Each pixel follows its own ray through the
//! layer between the lowest and the highest point, so there is no mesh to see.
use super::{Camera, Material, Taps, V, Vertex, add, mul, unit};
use crate::mathlib::Math as _;
use std::f32::consts::{PI, TAU};

/// Tiles around the equator. One tile spans from pole to pole.
const AROUND: f32 = 2.;

/// Tile coordinates of a direction from the center.
fn place([x, y, z]: V) -> [f32; 2] {
    let u = x.m_atan2(z) / TAU + 0.5;
    let v = 0.5 - y.clamp(-1., 1.).m_asin() / PI;
    [AROUND * u, v]
}

impl Material<'_> {
    pub(super) fn globe(&self, [w, h]: [u32; 2], camera: Camera, top: usize, rgb: &mut [u8]) {
        let Camera { yaw, pitch, zoom } = camera;
        let (sy, cy) = yaw.to_radians().m_sin_cos();
        let (sx, cx) = pitch.to_radians().m_sin_cos();
        // From the camera to the sphere: the reverse of the turn that meshes take.
        let turn = |[x, y, z]: V| {
            let d = cx * z - sx * y;
            [cy * x - sy * d, cx * y + sx * z, sy * x + cy * d]
        };
        let scale = w.min(h) as f32 * 0.5 * zoom * 0.94;
        // A tile is as tall as half the way around. The highest point has radius 1, so
        // that exaggerated relief stays inside the picture.
        let depth = self.rise() * PI;
        let inner = 1. - depth;
        // Longitudes meet at the poles, and so would every height along the edge of the tile.
        let level = |p: V| {
            let length = super::dot(p, p).sqrt();
            let p = mul(p, 1. / length);
            let [u, v] = place(p);
            let calm = (p[0].m_hypot(p[2]) / 0.2).min(1.);
            let height = Taps::new(self.dims, u, v).scalar(self.height);
            // Positive outside the surface.
            length - (inner + depth * (0.5 + (height - 0.5) * calm))
        };
        let pixel = 1. / (scale * self.relief.detail as f32);
        let hit = |x: f32, y: f32| -> Option<f32> {
            let across = x * x + y * y;
            if across >= 1. {
                return None;
            }
            let start = (1. - across).sqrt();
            if depth <= 1e-5 {
                return Some(start);
            }
            let end = match inner * inner - across {
                // Close to the outline a ray can leave the layer again without a hit.
                rest if rest <= 0. => -start,
                rest => rest.sqrt(),
            };
            let at = |z: f32| level(turn([x, y, z]));
            // Along the surface no step is longer than a pixel, and none longer than an
            // eighth of the layer into it.
            let sideways = across.sqrt().max(1e-3);
            let stride = (pixel / sideways).min(depth / 8.).max(pixel * 0.25);
            let steps = ((start - end) / stride).ceil().clamp(2., 2048.);
            let stride = (start - end) / steps;
            let (mut before, mut gap) = (start, f32::MAX);
            for i in 0..=steps as usize {
                let z = start - stride * i as f32;
                let now = at(z);
                if now <= 0. {
                    if i == 0 {
                        return Some(start);
                    }
                    // Where a straight line between both samples would cross, then once more.
                    let (mut high, mut low, mut over, mut under) = (before, z, gap, now);
                    for _ in 0..3 {
                        let z = high + (low - high) * over / (over - under);
                        let now = at(z);
                        if now > 0. {
                            (high, over) = (z, now);
                        } else {
                            (low, under) = (z, now);
                        }
                    }
                    return Some(high + (low - high) * over / (over - under));
                }
                (before, gap) = (z, now);
            }
            // The lowest point can be missed by rounding, except beyond the outline.
            (inner * inner > across).then_some(end)
        };
        let color = |x: f32, y: f32| -> Option<[u8; 3]> {
            let z = hit(x, y)?;
            let n = unit([x, y, z]);
            let p = turn(n);
            let [u, v] = place(p);
            let around = p[0].m_hypot(p[2]).max(1e-4);
            // East, turned back towards the camera.
            let [ex, ez] = [p[2] / around, -p[0] / around];
            let d = cy * ez - sy * ex;
            Some(self.shade(Vertex {
                p: [x, y, z],
                n,
                t: [cy * ex + sy * ez, -sx * d, cx * d],
                eye: add([-0.4 * x, -0.4 * y, 0.], super::Z),
                lying: false,
                at: [0.5 * x, 0.5 * y],
                pace: [AROUND / (TAU * around.max(0.05)), 1. / PI],
                u,
                v,
            }))
        };
        let width = w as usize;
        for (i, texel) in rgb.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let x = ((i % width) as f32 + 0.5 - w as f32 * 0.5) / scale;
            let y = (h as f32 * 0.5 - (top + i / width) as f32 - 0.5) / scale;
            // Where the outline can run, four rays share a pixel.
            let rim = x.m_hypot(y) - inner + 2. / scale;
            if rim < 0. {
                *texel = color(x, y).unwrap_or(*texel);
            } else if rim < depth + 4. / scale {
                let shift = 0.25 / scale;
                let corners = [[-1., -1.], [1., -1.], [-1., 1.], [1., 1.]];
                let rays = corners.map(|[a, b]| color(x + a * shift, y + b * shift));
                *texel = std::array::from_fn(|c| {
                    let sum: u16 = rays.iter().map(|r| u16::from(r.unwrap_or(*texel)[c])).sum();
                    ((sum + 2) / 4) as u8
                });
            }
        }
    }
}
