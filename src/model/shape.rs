//! Fields that come from the shape alone.
use super::{
    Atlas, ModelBend, ModelColor, ModelNumber,
    four::Four,
    layout::{BENDS_KEPT, Place},
    vector::{V, add, beside, cross, dot, length, mix, mul, sub, unit},
};
use crate::mathlib::Math as _;
use crate::{Error, Field, RgbField, field::random, parallel};
use std::{
    f32::consts::{PI, TAU},
    sync::Arc,
};

/// Well-spread points in a square (Roberts, 2018).
pub(super) fn spread(i: u32) -> [f32; 2] {
    const STEP: [f64; 2] = [0.754_877_666_246_692_7, 0.569_840_290_998_053_3];
    STEP.map(|s| (0.5 + s * f64::from(i)).fract() as f32)
}

/// Points spread evenly over the surface, sorted into cubes as wide as the search.
struct Dots {
    low: V,
    cell: f32,
    counts: [u32; 3],
    /// Sorted cell keys, where each starts, and the points in that order, four together.
    /// A cell that ends within four fills them up with points that are too far to count.
    keys: Vec<u64>,
    starts: Vec<u32>,
    dots: Vec<[[Four; 3]; 2]>,
}
/// Points of the cells around a place. Neighbors ask for the same ones.
#[derive(Default)]
struct Around {
    at: Option<[i64; 3]>,
    ranges: Vec<std::ops::Range<usize>>,
}

impl Atlas {
    pub fn number(&self, what: ModelNumber) -> Result<Field, Error> {
        let [w, h] = self.dims;
        let mesh = &self.model.mesh;
        let [low, high] = mesh.bounds;
        let share = |p: V, a: usize| {
            let span = high[a] - low[a];
            match span > 0. {
                true => ((p[a] - low[a]) / span).clamp(0., 1.),
                false => 0.5,
            }
        };
        Field::parallel(w, h, |i| match what {
            ModelNumber::Level | ModelNumber::Y => share(self.close(i).point, 1),
            ModelNumber::X => share(self.close(i).point, 0),
            ModelNumber::Z => share(self.close(i).point, 2),
            ModelNumber::Up => self.close(i).normal[1].clamp(0., 1.),
            ModelNumber::Cover => f32::from(u8::from(self.spots[i].covered())),
            ModelNumber::Wire => self.wire(i),
        })
    }
    /// How close the nearest side of the triangle is, as a line one texel wide.
    fn wire(&self, i: usize) -> f32 {
        let spot = self.spots[i];
        let uv = self.model.uv(spot.face());
        let p = uv.map(|p| [0, 1].map(|a| p[a] * self.dims[a] as f32));
        let area =
            (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[1][1] - p[0][1]) * (p[2][0] - p[0][0]);
        let weights = spot.weights();
        let near = (0..3)
            .map(|k| {
                let (a, b) = (p[(k + 1) % 3], p[(k + 2) % 3]);
                let side = (b[0] - a[0]).m_hypot(b[1] - a[1]);
                weights[k] * area.abs() / side.max(1e-9)
            })
            .fold(f32::MAX, f32::min);
        let line = (1.3 - near).clamp(0., 1.);
        if spot.covered() { line } else { 0. }
    }
    pub fn color(&self, what: ModelColor) -> Result<RgbField, Error> {
        let mesh = &self.model.mesh;
        let [low, high] = mesh.bounds;
        RgbField::of(self.dims, |i| match what {
            ModelColor::Position => {
                let p = self.close(i).point;
                std::array::from_fn(|a| {
                    ((p[a] - low[a]) / (high[a] - low[a]).max(1e-20)).clamp(0., 1.)
                })
            }
            ModelColor::Normal => self.close(i).normal.map(|x| 0.5 + 0.5 * x),
            ModelColor::Paint => {
                let spot = self.spots[i];
                let corners = mesh.faces[spot.face()].corners;
                match &mesh.paint {
                    Some(paint) => mix(corners.map(|c| paint[c as usize]), spot.weights()),
                    None => [1.; 3],
                }
            }
        })
    }

    /// Width of a texel on the surface.
    pub(super) fn texel(&self, face: usize) -> f32 {
        let Some(slope) = &self.model.unwrap.slopes[face] else {
            return 0.;
        };
        let [u, v] = slope.along;
        0.5 * (length(u) / self.dims[0] as f32 + length(v) / self.dims[1] as f32)
    }

    /// Share of the sky that the model itself leaves open above every texel.
    pub fn occlusion(&self, reach: f32, rays: u32) -> Result<Field, Error> {
        let [w, h] = self.dims;
        let mesh = &self.model.mesh;
        let size = mesh.size();
        let reach = if reach > 0. { reach } else { 0.35 * size };
        // A larger map has more texels for the same shadow, so each needs fewer rays.
        let finer = (self.spots.len() as f32 / (1 << 20) as f32).max(1.);
        let rays = ((rays as f32 / finer).ceil() as u32).max(6.min(rays));
        let lift = 2e-5 * size + 1e-3 * reach.min(size) * 0.05;
        // Darkness from the rays `turns` above a place, on a surface with the normal `up`.
        let dark = |i: usize,
                    from: V,
                    normal: V,
                    up: V,
                    turns: std::ops::Range<u32>,
                    hit: &dyn Fn(V, V) -> Option<f32>| {
            let from = add(from, mul(up, lift));
            let [t, b] = beside(normal);
            let turn = [random(11, i as u64), random(23, i as u64)];
            let mut dark = 0.;
            for k in turns {
                let [x, y] = spread(k);
                let (x, y) = ((x + turn[0]).fract(), (y + turn[1]).fract());
                let (side, up_part) = (x.sqrt(), (1. - x).sqrt());
                let (s, c) = (TAU * y).m_sin_cos();
                let way = add(
                    add(mul(t, side * c), mul(b, side * s)),
                    mul(normal, up_part),
                );
                // A coarse mesh leans under its smooth shading; look above both.
                let below = dot(way, up);
                let way = match below < 0.02 {
                    true => unit(add(way, mul(up, 0.04 - 2. * below))),
                    false => way,
                };
                if let Some(t) = hit(from, way) {
                    // Fades out, so that no line shows where the reach ends.
                    let far = t / reach;
                    dark += 1. - far * far;
                }
            }
            dark
        };
        let finite = |x: &f32| x.is_finite();
        let raw = match self.model.looker() {
            None => {
                let tree = mesh.tree();
                let hit = |from: V, way: V| tree.hit(from, way, reach, false);
                parallel::pixels(self.spots.len(), finite, |i| {
                    let at = self.place(i);
                    let up = self.upright(&at);
                    1. - dark(i, at.point, at.normal, up, 0..rays, &hit) / rays as f32
                })?
            }
            // The rays start from several places in a texel, since details may be smaller.
            Some(looker) => {
                let (tree, belongs) = looker.shadow();
                let hit = |from: V, way: V| tree.first(from, way, reach, &belongs).map(|h| h.0);
                let count = if rays >= 8 { 4 } else { 1 };
                parallel::pixels(self.spots.len(), finite, |i| {
                    let (mut sum, mut used, mut places) = (0., 0, 0);
                    for found in self.samples(&looker, i, count) {
                        let Some((point, normal, up)) = looker.surface(found) else {
                            continue;
                        };
                        places += 1;
                        let end = (rays * places).div_ceil(count).min(rays);
                        sum += dark(i, point, normal, up, used..end, &hit);
                        used = end;
                    }
                    if used > 0 { 1. - sum / used as f32 } else { 1. }
                })?
            }
        };
        self.calm(raw, rays, finer)
            .and_then(|data| Field::new(w, h, data))
    }
    /// The direction away from the surface on the side that is shaded.
    fn upright(&self, at: &Place) -> V {
        let n = match &self.model.unwrap.slopes[at.face] {
            Some(slope) => slope.normal,
            None => at.normal,
        };
        if dot(n, at.normal) < 0. {
            mul(n, -1.)
        } else {
            n
        }
    }
    /// Take the grain of few rays out of a field, without crossing edges.
    fn calm(&self, mut data: Vec<f32>, rays: u32, finer: f32) -> Result<Vec<f32>, Error> {
        let [w, h] = self.dims.map(|n| n as usize);
        let places: Vec<(V, V, f32)> = parallel::pixels(
            self.spots.len(),
            |_| true,
            |i| {
                let at = self.close(i);
                (at.point, at.normal, self.texel(at.face))
            },
        )?;
        let most = match rays as f32 * finer {
            0. ..=48. => 4,
            48. ..=160. => 2,
            _ => 1,
        };
        // As wide on the model for every size of the map.
        let most = (most as f32 * finer.sqrt()).round() as usize;
        for step in (0..).map(|k| 1 << k).take_while(|step| *step <= most) {
            let source = data.clone();
            // Grain is a small step in value; the shadow of a bolt is a large one.
            let grain = 1.6 / (rays as f32).sqrt() / (step as f32).sqrt();
            parallel::rows(&mut data, w, 8192, |top, band| {
                for (k, out) in band.iter_mut().enumerate() {
                    let (x, y) = (k % w, top + k / w);
                    let (p, n, texel) = places[y * w + x];
                    // Neighbors on the layout must be neighbors on the model as well.
                    let near = 4. * step as f32 * texel;
                    let (mut sum, mut total) = (0., 0.);
                    let own = source[y * w + x];
                    for dy in -2_i64..=2 {
                        for dx in -2_i64..=2 {
                            let sx = x as i64 + dx * step as i64;
                            let sy = y as i64 + dy * step as i64;
                            if !(0..w as i64).contains(&sx) || !(0..h as i64).contains(&sy) {
                                continue;
                            }
                            let j = sy as usize * w + sx as usize;
                            let (q, m, _) = places[j];
                            let gap = sub(q, p);
                            let alike = ((dot(n, m) - 0.9) * 10.).max(0.);
                            if dot(gap, gap) > near * near || alike == 0. {
                                continue;
                            }
                            let gap = (source[j] - own) / grain;
                            let alike = alike * (1. - gap * gap).max(0.).m_powi(2);
                            const TAPS: [f32; 3] = [6., 4., 1.];
                            let weight = TAPS[dx.unsigned_abs() as usize]
                                * TAPS[dy.unsigned_abs() as usize]
                                * alike;
                            sum += weight * source[j];
                            total += weight;
                        }
                    }
                    if total > 0. {
                        *out = sum / total;
                    }
                }
                Ok(())
            })?;
        }
        Ok(data)
    }

    /// Where the surface bends within `width`: how far its neighborhood falls below the
    /// plane that touches it, or rises above.
    pub fn bend(&self, width: f32, scale: f32, show: ModelBend) -> Result<Field, Error> {
        let [w, h] = self.dims;
        let width = if width > 0. {
            width
        } else {
            0.015 * self.model.mesh.size()
        };
        let bends = self.bends(width * scale)?;
        Field::parallel(w, h, |i| {
            let bend = bends[i];
            match show {
                ModelBend::Edges => bend.clamp(0., 1.),
                ModelBend::Hollows => (-bend).clamp(0., 1.),
                ModelBend::Both => (0.5 + 0.5 * bend).clamp(0., 1.),
            }
        })
    }
    /// What `bend` shows, before the choice of a side. Graphs often ask for both sides of
    /// one width, so the last few stay with the atlas while that lives.
    fn bends(&self, width: f32) -> Result<Arc<Vec<f32>>, Error> {
        let kept = || self.bends.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, bends)) = kept().iter().find(|(w, _)| w.to_bits() == width.to_bits()) {
            return Ok(Arc::clone(bends));
        }
        let dots = self.dots(width);
        let bends = Arc::new(parallel::pixels_with(
            self.spots.len(),
            |x: &f32| x.is_finite(),
            Around::default,
            |around, i| {
                let at = self.close(i);
                dots.bend(around, at.point, at.normal, width)
            },
        )?);
        let mut kept = kept();
        if kept.len() == BENDS_KEPT {
            kept.remove(0);
        }
        kept.push((width, Arc::clone(&bends)));
        Ok(bends)
    }
    fn dots(&self, width: f32) -> Dots {
        /// About forty in reach of every place, as long as the memory allows.
        const MOST: f64 = 6e6;
        let mesh = self.shape();
        let sides = |f: usize| {
            let [a, b, c] = mesh.corners(f);
            (a, sub(b, a), sub(c, a))
        };
        let area = |f: usize| {
            let (_, ab, ac) = sides(f);
            0.5 * f64::from(length(cross(ab, ac)))
        };
        let whole: f64 = (0..mesh.faces.len()).map(area).sum();
        let dense = (13. / f64::from(width).m_powi(2)).min(MOST / whole.max(1e-300));
        let [low, high] = mesh.bounds;
        let cell = width.max(1e-6 * mesh.size());
        let counts = [0, 1, 2].map(|a| ((high[a] - low[a]) / cell) as u32 + 1);
        let mut found: Vec<(u64, (V, V))> = Vec::new();
        // One long line of area, with a point at every step. No face is too small to count.
        let (mut passed, mut next) = (0., 0.5);
        for f in 0..mesh.faces.len() {
            passed += area(f) * dense;
            let (a, ab, ac) = sides(f);
            let n = unit(cross(ab, ac));
            // The shaded side decides which way is out.
            let corner = mesh.faces[f].corners[0] as usize;
            let n = if dot(n, mesh.normals[corner]) < 0. {
                mul(n, -1.)
            } else {
                n
            };
            while next < passed {
                let [mut x, mut y] = spread((next as u64 & 0xff_ffff) as u32);
                if x + y > 1. {
                    (x, y) = (1. - x, 1. - y);
                }
                let p = add(a, add(mul(ab, x), mul(ac, y)));
                let key = key(counts, [0, 1, 2].map(|k| ((p[k] - low[k]) / cell) as i64));
                found.push((key.unwrap_or(0), (p, n)));
                next += 1.;
            }
        }
        found.sort_by_key(|(key, _)| *key);
        let (mut keys, mut starts, mut dots) = (Vec::new(), Vec::new(), Vec::new());
        for cell in found.chunk_by(|a, b| a.0 == b.0) {
            keys.push(cell[0].0);
            starts.push(dots.len() as u32);
            for four in cell.chunks(4) {
                const NOWHERE: (u64, (V, V)) = (0, ([f32::INFINITY; 3], [0.; 3]));
                let dot = |k: usize| four.get(k).unwrap_or(&NOWHERE).1;
                let part = |pick: fn((V, V)) -> V| {
                    [0, 1, 2].map(|a| Four::of([0, 1, 2, 3].map(|k| pick(dot(k))[a])))
                };
                dots.push([part(|d| d.0), part(|d| d.1)]);
            }
        }
        starts.push(dots.len() as u32);
        Dots {
            low,
            cell,
            counts,
            keys,
            starts,
            dots,
        }
    }
}

fn key(counts: [u32; 3], at: [i64; 3]) -> Option<u64> {
    let inside = (0..3).all(|a| (0..i64::from(counts[a])).contains(&at[a]));
    let [x, y, z] = at.map(|n| n as u64);
    inside.then(|| (z * u64::from(counts[1]) + y) * u64::from(counts[0]) + x)
}

impl Dots {
    /// The points of a cell and the 26 around it.
    fn gather(&self, ranges: &mut Vec<std::ops::Range<usize>>, at: [i64; 3]) {
        ranges.clear();
        for z in -1..=1 {
            for y in -1..=1 {
                for x in -1..=1 {
                    let Some(key) = key(self.counts, [at[0] + x, at[1] + y, at[2] + z]) else {
                        continue;
                    };
                    if let Ok(k) = self.keys.binary_search(&key) {
                        ranges.push(self.starts[k] as usize..self.starts[k + 1] as usize);
                    }
                }
            }
        }
    }
    /// 1 on a right-angled edge, -1 in such a corner, 0 on flat ground.
    fn bend(&self, around: &mut Around, p: V, n: V, width: f32) -> f32 {
        let at = [0, 1, 2].map(|a| ((p[a] - self.low[a]) / self.cell) as i64);
        if around.at != Some(at) {
            around.at = Some(at);
            self.gather(&mut around.ranges, at);
        }
        let (mut sum, mut total) = (0_f32, 0_f32);
        let (here, up) = (p.map(Four::all), n.map(Four::all));
        let (zero, one) = (Four::all(0.), Four::all(1.));
        let square = Four::all(width * width);
        let along = |a: [Four; 3], b: [Four; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        for range in &around.ranges {
            for [q, m] in &self.dots[range.clone()] {
                let gap = [q[0] - here[0], q[1] - here[1], q[2] - here[2]];
                let long = along(gap, gap);
                let far = long / square;
                // The back of a thin board is not its edge.
                let alike = along(*m, up);
                let mut used = far.below(one) & !alike.below(Four::all(-0.7));
                if used == 0 {
                    continue;
                }
                // Neither is a layer that runs along below, such as the floor of a
                // groove or a second shell: a surface that falls away turns as well.
                let rise = along(gap, up);
                let under = rise.below(zero) & zero.below(alike);
                if used & under != 0 {
                    let turned = (one - alike * alike).high(zero).root() + Four::all(0.25);
                    let layer = (long * (turned * turned)).below(rise * rise);
                    used &= !(under & layer);
                }
                let weight = one - far;
                let (part, weight) = ((weight * rise).list(), weight.list());
                while used != 0 {
                    let k = used.trailing_zeros() as usize;
                    used &= used - 1;
                    sum += part[k];
                    total += weight[k];
                }
            }
        }
        // What a right angle gives: half of a disc, folded down.
        const FULL: f32 = 8. / (15. * PI);
        match total > 0. {
            true => -sum / (total * width * FULL),
            false => 0.,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Mesh, Model, Sets};
    use std::sync::Arc;

    fn atlas(n: u32) -> Atlas {
        let model = Model::new(&Mesh::block(), 1, Sets::Auto).unwrap();
        Atlas::new(&Arc::new(model), 0, [n; 2]).unwrap()
    }

    #[test]
    fn edges_are_bright_and_flat_ground_is_clean() {
        let atlas = atlas(256);
        let width = 0.05;
        let field = atlas.bend(width, 1., ModelBend::Edges).unwrap();
        let [low, high] = atlas.model.mesh.bounds;
        let mut seen = 0;
        for i in 0..atlas.spots.len() {
            let at = atlas.place(i);
            if !atlas.spots[i].covered() || atlas.model.mesh.faces[at.face].slot != 0 {
                continue;
            }
            // Distance to the two nearest sides of the box besides its own.
            let mut gaps: Vec<f32> = (0..3)
                .map(|a| (at.point[a] - low[a]).min(high[a] - at.point[a]))
                .collect();
            gaps.sort_by(f32::total_cmp);
            let value = field.pixels()[i];
            if gaps[1] < 0.1 * width && gaps[2] > width {
                assert!((0.7..=1.).contains(&value), "{value} at {:?}", at.point);
                seen += 1;
            }
        }
        assert!(seen > 20, "{seen}");
    }

    #[test]
    fn a_ray_finds_the_nearest_wall() {
        let atlas = atlas(16);
        let mesh = &atlas.model.mesh;
        let tree = mesh.tree();
        let [low, high] = mesh.bounds;
        let middle = mul(add(low, high), 0.5);
        let from = add(middle, [0., 0., 10.]);
        let near = tree.hit(from, [0., 0., -1.], 100., false).unwrap();
        assert!((near - (from[2] - high[2])).abs() < 1e-4, "{near}");
        assert!(tree.hit(from, [0., 0., -1.], near * 0.99, true).is_none());
        assert!(tree.hit(from, [0., 0., 1.], 100., true).is_none());
        // Every triangle is found by a ray at its middle.
        for f in 0..mesh.faces.len() {
            let [a, b, c] = mesh.corners(f);
            let p = mul(add(add(a, b), c), 1. / 3.);
            let n = unit(cross(sub(b, a), sub(c, a)));
            let t = tree.hit(add(p, mul(n, 0.01)), mul(n, -1.), 0.02, false);
            assert!((t.unwrap() - 0.01).abs() < 1e-4);
        }
    }
}
