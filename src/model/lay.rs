//! Tiles laid on a model, and relief in its layout, both as tangent-space normals that
//! match what renderers rebuild.
use super::{
    Atlas, Laying, ModelAxes,
    layout::{Place, Spot},
    unwrap::NONE,
    vector::{V, add, cross, dot, flat, length, mul, sub, unit},
};
use crate::mathlib::Math as _;
use crate::{
    Error, Field, RgbField,
    field::random,
    minify::{Patch, Source},
};

/// One way the tile meets a place.
#[derive(Clone, Copy)]
struct Touch {
    weight: f32,
    /// Place on the tile.
    uv: [f64; 2],
    /// Directions on the model of its right and its top.
    right: V,
    top: V,
}

/// The copy of the tile that suits a triangle, and offsets of the samples to take.
#[derive(Clone, Copy)]
struct Print {
    key: [u32; 2],
    taps: [[f64; 2]; 4],
    count: usize,
}

struct Layer<'a> {
    atlas: &'a Atlas,
    plan: &'a Laying,
    ids: Option<Vec<u32>>,
    prints: Vec<Option<Print>>,
}

impl<'a> Layer<'a> {
    fn new<T: Copy + Sync, const N: usize>(
        atlas: &'a Atlas,
        plan: &'a Laying,
        tile: &mut Patch<T, N>,
    ) -> Result<Self, Error> {
        let mut prints = vec![None; atlas.model.mesh.faces.len()];
        let mut last = usize::MAX;
        for spot in &atlas.spots {
            let f = spot.face();
            if f == last || prints[f].is_some() {
                continue;
            }
            last = f;
            let texel = f64::from(atlas.texel(f));
            // Of the tile, which has the size of the picture.
            let step = plan.size.map(|s| texel / f64::from(s));
            let spread = [0, 1].map(|a: usize| step[a] * f64::from(atlas.dims[a]));
            let (key, rest) = tile.prepare(spread)?;
            let list = crate::minify::taps(rest, step);
            let mut taps = [[0.; 2]; 4];
            taps[..list.len()].copy_from_slice(&list);
            prints[f] = Some(Print {
                key,
                taps,
                count: list.len(),
            });
        }
        Ok(Self {
            atlas,
            plan,
            ids: plan.vary.map(|by| atlas.model.ids(by)),
            prints,
        })
    }
    fn touches(&self, spot: Spot, at: &Place) -> [Touch; 3] {
        let model = &self.atlas.model;
        let (mesh, plan) = (&model.mesh, self.plan);
        let shift = match &self.ids {
            None => [0.; 2],
            Some(ids) => {
                let id = u64::from(ids[at.face]);
                [random(plan.seed, 2 * id), random(plan.seed, 2 * id + 1)]
            }
        };
        let (sin, cos) = plan.degrees.to_radians().m_sin_cos();
        let touch = |weight: f32, side: [f32; 2], right: V, top: V, own: [f32; 2]| {
            let [a, b] = [0, 1].map(|k| side[k] + own[k] * plan.size[k]);
            let (x, y) = (a * cos - b * sin, a * sin + b * cos);
            Touch {
                weight,
                uv: [
                    f64::from(x / plan.size[0]) + 0.5 + f64::from(shift[0]),
                    f64::from(-y / plan.size[1]) + 0.5 + f64::from(shift[1]),
                ],
                right: sub(mul(right, cos), mul(top, sin)),
                top: add(mul(right, sin), mul(top, cos)),
            }
        };
        let none = Touch {
            weight: 0.,
            uv: [0.; 2],
            right: [0.; 3],
            top: [0.; 3],
        };
        if plan.by_uv {
            let Some(slope) = &model.unwrap.slopes[at.face] else {
                return [none; 3];
            };
            let meters = model.unwrap.islands[model.unwrap.island[at.face] as usize].meters();
            let (uv, w) = (model.uv(at.face), spot.weights());
            let [u, v] = [0, 1].map(|a| (0..3).map(|k| uv[k][a] * w[k]).sum::<f32>() * meters);
            let [right, down] = slope.along.map(unit);
            return [
                touch(1., [u, -v], right, mul(down, -1.), [0.; 2]),
                none,
                none,
            ];
        }
        let (axes, origin) = match plan.axes {
            ModelAxes::World => ([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]], [0.; 3]),
            ModelAxes::Object => {
                let object = &mesh.objects[mesh.faces[at.face].object as usize];
                (object.axes, object.origin)
            }
            ModelAxes::Piece => {
                let piece = &model.unwrap.pieces[model.unwrap.piece[at.face] as usize];
                (piece.axes, piece.middle)
            }
        };
        let gap = sub(at.point, origin);
        let n = axes.map(|a| dot(at.normal, a));
        let most = n.iter().fold(0_f32, |m, x| m.max(x.abs()));
        let blend = plan.blend.max(1e-4);
        let weights = n.map(|x| {
            let x = ((x.abs() - most + blend) / blend).clamp(0., 1.);
            x * x * (3. - 2. * x)
        });
        let total: f32 = weights.iter().sum();
        let [x, y, z] = axes;
        std::array::from_fn(|k| {
            if weights[k] == 0. {
                return none;
            }
            let back = n[k] < 0.;
            let turned = |v: V, turn: bool| if turn { mul(v, -1.) } else { v };
            // Seen from outside the tile is upright and not mirrored on all six sides.
            let (right, top) = match k {
                0 => (turned(z, !back), y),
                1 => (x, turned(z, !back)),
                _ => (turned(x, back), y),
            };
            // Front and back would show the same picture. Walls move sideways only, so
            // that courses and boards still meet around a corner.
            let own = match (k, back) {
                (2, false) => [0., 0.],
                (2, true) => [0.382, 0.],
                (0, false) => [0.764, 0.],
                (0, true) => [0.146, 0.],
                (_, false) => [0.528, 0.618],
                (_, true) => [0.91, 0.236],
            };
            touch(
                weights[k] / total,
                [dot(gap, right), dot(gap, top)],
                right,
                top,
                own,
            )
        })
    }
    fn read<T: Copy + Sync, const N: usize>(
        &self,
        tile: &Patch<T, N>,
        face: usize,
        uv: [f64; 2],
    ) -> [f64; N] {
        let print = self.prints[face]
            .as_ref()
            .expect("made for every shown face");
        tile.sample(print.key, uv, &print.taps[..print.count]).0
    }
    fn mean<T: Copy + Sync, const N: usize>(&self, tile: &Patch<T, N>, i: usize) -> [f32; N] {
        let spot = self.atlas.spots[i];
        let at = self.atlas.model.place(spot);
        let mut sum = [0.; N];
        for touch in self.touches(spot, &at) {
            if touch.weight > 0. {
                let value = self.read(tile, at.face, touch.uv);
                for (sum, x) in sum.iter_mut().zip(value) {
                    *sum += f64::from(touch.weight) * x;
                }
            }
        }
        sum.map(|x| x as f32)
    }
}

impl Atlas {
    pub fn lay_gray(&self, tile: &Field, plan: &Laying) -> Result<Field, Error> {
        let source: Source<f32> = (tile.pixels(), None);
        let mut tile = Patch::new(self.dims, source, |x| [x]).repeating();
        let layer = Layer::new(self, plan, &mut tile)?;
        Field::parallel(self.dims[0], self.dims[1], |i| layer.mean(&tile, i)[0])
    }
    pub fn lay_color(&self, tile: &RgbField, plan: &Laying) -> Result<RgbField, Error> {
        let mut tile = Patch::new(self.dims, (tile.pixels(), None), |c| c).repeating();
        let layer = Layer::new(self, plan, &mut tile)?;
        RgbField::of(self.dims, |i| layer.mean(&tile, i))
    }
    /// Normals of a tile, turned with it and added to the shape as slopes (after Mikkelsen,
    /// 2020), so that sides that run into each other keep their relief.
    pub fn lay_normal(&self, tile: &RgbField, plan: &Laying) -> Result<RgbField, Error> {
        let mut tile = Patch::new(self.dims, (tile.pixels(), None), |c| c).repeating();
        let layer = Layer::new(self, plan, &mut tile)?;
        RgbField::of(self.dims, |i| {
            let spot = self.spots[i];
            let at = self.model.place(spot);
            let mut rise = [0.; 3];
            for touch in layer.touches(spot, &at) {
                if touch.weight > 0. {
                    let [x, y, z] = layer.read(&tile, at.face, touch.uv).map(|x| x as f32);
                    let z = z.max(0.05);
                    let slope = add(mul(touch.right, -x / z), mul(touch.top, -y / z));
                    rise = add(rise, mul(slope, touch.weight));
                }
            }
            self.lean(&at, rise)
        })
    }
    /// The tangent-space normal of a surface that climbs by `rise` per meter.
    fn lean(&self, at: &Place, rise: V) -> V {
        self.tangent(at, unit(sub(at.normal, flat(rise, at.normal))))
    }
    /// A direction in the scene as a renderer reads it from a normal map at this place.
    pub(super) fn tangent(&self, at: &Place, n: V) -> V {
        let straight = self.model.unwrap.slopes[at.face].is_none_or(|s| s.straight);
        let b = mul(cross(at.mixed, at.tangent), if straight { 1. } else { -1. });
        // Renderers add up these three without making them upright first. Undo just that.
        let (t, m) = (at.tangent, at.mixed);
        let det = dot(t, cross(b, m));
        if det.abs() < 1e-9 {
            return [0., 0., 1.];
        }
        let parts = [cross(b, m), cross(m, t), cross(t, b)].map(|c| dot(n, c) / det);
        unit(parts)
    }
    /// Normals of a height map in the layout, `depth` meters from 0 to 1. Slopes go on
    /// over the seams of a smooth surface.
    pub fn relief(&self, height: &Field, depth: f32) -> Result<RgbField, Error> {
        let [w, h] = self.dims.map(|n| n as usize);
        let pixels = height.pixels();
        RgbField::of(self.dims, |i| {
            let spot = self.spots[i];
            let at = self.model.place(spot);
            let Some(slope) = &self.model.unwrap.slopes[at.face] else {
                return [0., 0., 1.];
            };
            let island = &self.model.unwrap.island;
            let (x, y) = (i % w, i / w);
            let here = pixels[i];
            let side = |axis: usize, back: bool| -> Option<f32> {
                let (at_axis, end, step) = if axis == 0 { (x, w, 1) } else { (y, h, w) };
                let next = match back {
                    true => at_axis.checked_sub(1).map(|_| i - step),
                    false => (at_axis + 1 < end).then_some(i + step),
                };
                if let Some(j) = next
                    && self.spots[j].covered()
                    && island[self.spots[j].face()] == island[at.face]
                {
                    return Some(pixels[j]);
                }
                let mut way = [0.; 2];
                way[axis] = if back { -1. } else { 1. } / end as f32;
                let [u, v] = self.model.beyond(spot, way)?;
                height.sample(f64::from(u), f64::from(v)).ok()
            };
            let slopes = [(0, w), (1, h)].map(|(axis, n)| {
                let n = n as f32;
                match (side(axis, true), side(axis, false)) {
                    (Some(a), Some(b)) => 0.5 * n * (b - a),
                    (Some(a), None) => n * (here - a),
                    (None, Some(b)) => n * (b - here),
                    (None, None) => 0.,
                }
            });
            let [u, v] = slope.along;
            let n = slope.normal;
            let det = dot(u, cross(v, n));
            let rise = add(
                mul(cross(v, n), slopes[0] / det),
                mul(cross(n, u), slopes[1] / det),
            );
            self.lean(&at, mul(rise, depth))
        })
    }
}

impl super::Model {
    /// Where a short way over the layout ends when it follows the surface, also over seams.
    /// Nothing where the surface ends or folds sharply.
    pub(super) fn beyond(&self, from: Spot, way: [f32; 2]) -> Option<[f32; 2]> {
        let (face, weights) = self.stroll(from, way)?;
        let uv = self.uv(face);
        Some([0, 1].map(|a| (0..3).map(|k| uv[k][a] * weights[k]).sum()))
    }
    /// The same as a triangle and the weights of its corners.
    pub(super) fn stroll(&self, from: Spot, way: [f32; 2]) -> Option<(usize, V)> {
        let (mesh, unwrap) = (&self.mesh, &self.unwrap);
        let mut face = from.face();
        let mut weights = from.weights();
        let mut way = way;
        for _ in 0..24 {
            let uv = self.uv(face);
            let det = (uv[1][0] - uv[0][0]) * (uv[2][1] - uv[0][1])
                - (uv[1][1] - uv[0][1]) * (uv[2][0] - uv[0][0]);
            // Change of each weight along the whole way.
            let turn: V = std::array::from_fn(|k| {
                let (a, b) = (uv[(k + 1) % 3], uv[(k + 2) % 3]);
                ((a[1] - b[1]) * way[0] + (b[0] - a[0]) * way[1]) / det
            });
            let mut end = (1_f32, None);
            for k in 0..3 {
                if turn[k] < 0. && weights[k] + turn[k] < -1e-6 {
                    let t = (weights[k].max(0.) / -turn[k]).min(1.);
                    if t < end.0 {
                        end = (t, Some((k + 1) % 3));
                    }
                }
            }
            weights = add(weights, mul(turn, end.0));
            let Some(edge) = end.1 else {
                return Some((face, weights));
            };
            let (next, back) = unwrap.beyond[face][edge];
            if next == NONE {
                return None;
            }
            let (next, back) = (next as usize, back as usize);
            let (here, there) = (unwrap.slopes[face]?, unwrap.slopes[next]?);
            let shade = |f: usize, k: usize| mesh.normals[mesh.faces[f].corners[k] as usize];
            let ends = [(edge, back), ((edge + 1) % 3, (back + 1) % 3)];
            let corners = [mesh.corners(face), mesh.corners(next)];
            let sharp = ends.iter().any(|(k, _)| {
                // The other triangle runs along the edge the other way as a rule.
                let other = [back, (back + 1) % 3]
                    .into_iter()
                    .min_by(|a, b| {
                        let gap = |j: usize| length(sub(corners[1][j], corners[0][*k]));
                        gap(*a).total_cmp(&gap(*b))
                    })
                    .unwrap();
                dot(shade(face, *k), shade(next, other)) < 0.9
            });
            if sharp {
                return None;
            }
            let left = 1. - end.0;
            let rest = add(
                mul(here.along[0], way[0] * left),
                mul(here.along[1], way[1] * left),
            );
            let (a, b) = (corners[0][edge], corners[0][(edge + 1) % 3]);
            let line = unit(sub(b, a));
            let forward = dot(rest, line);
            let across = length(sub(rest, mul(line, forward)));
            // Into the next triangle: upright on the shared edge, towards its third corner.
            let (c, d) = (corners[1][back], corners[1][(back + 1) % 3]);
            let inward = unit(flat(sub(corners[1][(back + 2) % 3], c), line));
            let turned = add(mul(line, forward), mul(inward, across));
            let point = super::vector::mix(corners[0], weights);
            let t = dot(sub(point, c), sub(d, c)) / dot(sub(d, c), sub(d, c)).max(1e-30);
            let t = t.clamp(0., 1.);
            weights = [0.; 3];
            weights[back] = 1. - t;
            weights[(back + 1) % 3] = t;
            let [u, v] = there.along;
            let n = there.normal;
            let size = dot(u, cross(v, n));
            way = [
                dot(turned, cross(v, n)) / size,
                dot(turned, cross(n, u)) / size,
            ];
            face = next;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Model, Sets};
    use std::sync::Arc;

    /// A sheet bent into a quarter of a tube, cut into two islands of different direction.
    fn tube() -> Atlas {
        let mut text = String::new();
        let n = 24;
        for i in 0..=n {
            let a = std::f32::consts::FRAC_PI_2 * i as f32 / n as f32;
            for y in 0..2 {
                text += &format!(
                    "v {} {y} {}\nvn {} 0 {}\n",
                    a.m_sin(),
                    a.m_cos(),
                    a.m_sin(),
                    a.m_cos()
                );
                let t = i as f32 / n as f32;
                let y = y as f32;
                // The left half stands upright, the right one lies on its side.
                let left = [0.05 + 0.8 * t, 0.05 + 0.5 * y];
                let right = [0.95 - 0.5 * y, 0.55 + 0.8 * (t - 0.5)];
                text += &format!("vt {} {}\nvt {} {}\n", left[0], left[1], right[0], right[1]);
            }
        }
        for i in 0..n {
            let at = |i: usize, y: usize| {
                let k = 2 * i + y;
                k + 1
            };
            let half = usize::from(i >= n / 2);
            let c = |k: usize| format!("{k}/{}/{k}", 2 * (k - 1) + 1 + half);
            let corners = [at(i, 0), at(i + 1, 0), at(i + 1, 1), at(i, 1)].map(c);
            text += &format!("f {}\n", corners.join(" "));
        }
        let mesh = crate::model::obj::parse(text.as_bytes()).unwrap();
        let model = Model::new(&Arc::new(mesh), 1, Sets::One).unwrap();
        Atlas::new(&Arc::new(model), 0, [256; 2]).unwrap()
    }

    #[test]
    fn relief_goes_on_over_a_seam() {
        let atlas = tube();
        // Climbs evenly along the tube's bend.
        let bend = |p: V| p[0].m_atan2(p[2]);
        let height = Field::parallel(256, 256, |i| bend(atlas.place(i).point)).unwrap();
        let normal = atlas.relief(&height, 0.5).unwrap();
        let mut seen = 0;
        for (i, spot) in atlas.spots.iter().enumerate() {
            let at = atlas.place(i);
            let a = bend(at.point);
            if !spot.covered() || !(0.1..1.47).contains(&a) || !(0.1..0.9).contains(&at.point[1]) {
                continue;
            }
            let straight = atlas.model.unwrap.slopes[at.face].unwrap().straight;
            let b = mul(cross(at.mixed, at.tangent), if straight { 1. } else { -1. });
            let [x, y, z] = normal.pixels()[i];
            let n = unit(add(add(mul(at.tangent, x), mul(b, y)), mul(at.mixed, z)));
            // Half a meter per radian on a radius of one: leans back by atan(.5).
            let around = [a.m_cos(), 0., -a.m_sin()];
            let expected = unit(sub([a.m_sin(), 0., a.m_cos()], mul(around, 0.5)));
            assert!(dot(n, expected) > 0.998, "{n:?} {expected:?} at {a}");
            seen += 1;
        }
        assert!(seen > 5000, "{seen}");
    }

    #[test]
    fn a_way_over_the_layout_follows_the_surface() {
        let atlas = tube();
        let model = &atlas.model;
        let islands: Vec<_> = model
            .unwrap
            .islands
            .iter()
            .filter(|i| i.area > 0.)
            .collect();
        assert_eq!(islands.len(), 2);
        // From just left of the seam to the right.
        let uv = |a: usize, i: usize| (0..3).map(|k| model.uv(i)[k][a]).sum::<f32>() / 3.;
        let from = (0..atlas.spots.len())
            .filter(|i| atlas.spots[*i].covered())
            .find(|i| {
                let p = atlas.place(*i).point;
                let a = p[0].m_atan2(p[2]);
                (0.775..0.785).contains(&a) && (0.4..0.6).contains(&p[1])
            })
            .unwrap();
        let spot = atlas.spots[from];
        assert!(uv(0, spot.face()) < 0.5);
        let [u, v] = model.beyond(spot, [0.02, 0.]).unwrap();
        let i = (v * 256.) as usize * 256 + (u * 256.) as usize;
        let (p, q) = (atlas.place(from).point, atlas.place(i).point);
        let turned = q[0].m_atan2(q[2]) - p[0].m_atan2(p[2]);
        // The layout gives .8 to a quarter turn.
        let expected = 0.02 / 0.8 * std::f32::consts::FRAC_PI_2;
        assert!((turned - expected).abs() < 0.012, "{turned} {expected}");
        assert!((p[1] - q[1]).abs() < 0.012);
    }
}
