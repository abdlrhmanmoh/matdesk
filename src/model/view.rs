//! The model itself with its maps on, and a check of its seams.
use super::{
    Atlas, Model,
    unwrap::NONE,
    vector::{V, add, beside, cross, dot, mul, sub, unit},
};
use crate::mathlib::Math as _;
use crate::{
    Error, Light, Lighting, Node, Run, Session,
    field::random,
    inspect::{Corner, KEY, Material},
    parallel,
    pbr::Value,
    steps::Warning,
};
use std::sync::Arc;

/// One look at a model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shot {
    /// Turn around the model, 0 from the front, 90 from its right.
    pub yaw: f32,
    /// Height of the eye, 90 from straight above.
    pub pitch: f32,
    /// 1 shows all of it.
    pub zoom: f32,
    /// Middle of the picture as a share of the whole one, from the top left.
    pub center: [f32; 2],
}
impl Shot {
    /// All sides in four pictures: front right, back left, from above and from below.
    pub const ROUND: [Self; 4] = [
        Self::from(35., 20.),
        Self::from(215., 20.),
        Self::from(-40., 55.),
        Self::from(145., -35.),
    ];
    pub const fn from(yaw: f32, pitch: f32) -> Self {
        Self {
            yaw,
            pitch,
            zoom: 1.,
            center: [0.5; 2],
        }
    }
}

/// A model with every set of its maps.
pub struct Dressed {
    model: Arc<Model>,
    runs: Vec<Run<'static>>,
    /// Set of maps of every triangle.
    set: Vec<Option<u32>>,
    volume: crate::Volume,
    light: Lighting,
}

impl Session {
    /// The first model that the maps of the document read, if there is one.
    pub fn model(&self) -> Option<Arc<Model>> {
        let graph = self.graph();
        let maps = self.maps();
        let mut targets: Vec<usize> = maps.iter().filter_map(|m| graph.position(m)).collect();
        if targets.is_empty() {
            targets = (0..graph.nodes.len()).collect();
        }
        let plan = graph.closure(&targets, |_| false);
        plan.iter()
            .find_map(|i| match graph.nodes[*i].node.as_ref() {
                Node::Model(model) => Some(Arc::clone(model)),
                _ => None,
            })
    }
    /// The model that was chosen from outside, as it was written.
    pub fn chosen_model(&self) -> Option<&str> {
        (self.definition().chosen.as_ref()).map(|c| c.text.as_str())
    }
    /// The name of a model that the header asks for, while none is chosen.
    pub fn wants_model(&self) -> Option<&str> {
        let definition = self.definition();
        let mut inputs = definition.inputs.iter();
        let open = inputs.find(|(_, kind)| *kind == crate::Kind::Model);
        open.filter(|_| definition.chosen.is_none())
            .map(|(name, _)| name.as_str())
    }
    /// Evaluate the maps for every set and keep them with the model.
    pub fn dress(&mut self, size: [u32; 2]) -> Result<Dressed, Error> {
        let maps = self.maps();
        let runs = self.each_set(|session, _| -> Result<_, Error> {
            let run = session.evaluate_outputs(&maps, size[0], size[1])?;
            Ok(run.only(&maps))
        })?;
        self.dress_in(runs)
    }
    /// The model in maps that were made before, one run for every set in their order.
    pub fn dress_in(&self, runs: Vec<Run<'static>>) -> Result<Dressed, Error> {
        let model = (self.model()).ok_or(Error::InvalidParameter("the graph reads no model"))?;
        let sets = model.sets();
        if runs.len() != sets.len().max(1) {
            return Err(Error::InvalidParameter("one run for every set of maps"));
        }
        let set = (0..model.mesh.faces.len())
            .map(|f| {
                sets.iter()
                    .position(|s| model.shows(s, f))
                    .map(|i| i as u32)
            })
            .collect();
        Ok(Dressed {
            model,
            runs,
            set,
            volume: self.volume(),
            light: Light::Front.into(),
        })
    }
}

impl Run<'_> {
    /// Some of its maps on their own. The values are shared, not copied.
    pub fn only(&self, names: &[&'static str]) -> Run<'static> {
        let keep = |name: &&'static str| Some((*name, Arc::clone(self.fields.get(name)?)));
        Run::of(names.iter().filter_map(keep).collect())
    }
}

impl Dressed {
    /// Whether exported maps may wait in memory until all sets are done, to show the model
    /// in them. Larger ones cost more memory than making small ones again costs time.
    pub fn waits(sets: usize, [w, h]: [u32; 2]) -> bool {
        const ROOM: u64 = 256 << 20;
        // Two colors and four gray maps.
        const TEXEL: u64 = 40;
        sets as u64 * u64::from(w) * u64::from(h) * TEXEL <= ROOM
    }
    pub fn with_light(mut self, light: impl Into<Lighting>) -> Self {
        self.light = light.into();
        self
    }
    /// The maps of the first set.
    pub fn run(&self) -> &Run<'static> {
        &self.runs[0]
    }
    /// The model from four sides, `side` pixels each.
    pub fn round(&self, side: u32) -> Result<Vec<u8>, Error> {
        let views = Shot::ROUND.map(|shot| self.render([side; 2], shot));
        let views = views.into_iter().collect::<Result<Vec<_>, _>>()?;
        Ok(quarters(&views, side))
    }
    /// Row-major sRGB8.
    pub fn render(&self, [w, h]: [u32; 2], shot: Shot) -> Result<Vec<u8>, Error> {
        if ![w, h].iter().all(|n| (1..=4096).contains(n)) {
            return Err(Error::InvalidExtent);
        }
        let materials = (self.runs.iter())
            .map(|run| Ok(Material::new(run)?.for_model(self.volume, self.light)))
            .collect::<Result<Vec<_>, Error>>()?;
        draw(&self.model, [w, h], shot, false, |f| {
            self.set[f].map(|set| &materials[set as usize])
        })
    }
}

impl Model {
    /// The bare model, its slots in different colors.
    pub fn plain(self: &Arc<Self>, size: [u32; 2], shot: Shot) -> Result<Vec<u8>, Error> {
        let clays: Vec<Run> = (0..self.mesh.slots.len()).map(clay).collect();
        let clays = clays
            .iter()
            .map(|run| {
                Ok(Material::new(run)?.for_model(crate::Volume::default(), Light::Front.into()))
            })
            .collect::<Result<Vec<_>, Error>>()?;
        draw(self, size, shot, true, |f| {
            Some(&clays[self.mesh.faces[f].slot as usize])
        })
    }
    /// The layout of one set in the colors of `plain`, with the lines of its triangles.
    pub fn layout(self: &Arc<Self>, set: usize, side: u32) -> Result<Vec<u8>, Error> {
        let atlas = Atlas::new(self, set, [side; 2])?;
        let wire = atlas.number(super::ModelNumber::Wire)?;
        let texels = atlas.spots.iter().enumerate();
        Ok(texels
            .flat_map(|(i, spot)| {
                if !spot.covered() {
                    return [28, 28, 30];
                }
                let slot = self.mesh.faces[spot.face()].slot as usize;
                let line = 0.65 * wire.pixels()[i];
                color(slot).map(|c| {
                    let c = 0.85 * crate::linear_to_srgb(c) * (1. - line);
                    (255. * c).round() as u8
                })
            })
            .collect())
    }
    /// Front, back and top of the bare model and the layout of its sets, `side` pixels each.
    pub fn sheet(self: &Arc<Self>, side: u32) -> Result<Vec<u8>, Error> {
        let mut views = Vec::new();
        for shot in &Shot::ROUND[..3] {
            views.push(self.plain([side; 2], *shot)?);
        }
        let count = self.sets().len();
        let across = (1..).find(|n| n * n >= count).expect("a finite count");
        let cell = side / across as u32;
        let mut all = [28, 28, 30].repeat((side * side) as usize);
        for set in 0..count.min(16) {
            let part = self.layout(set, cell)?;
            let at = [set % across, set / across].map(|n| n * cell as usize);
            for (y, row) in part.chunks_exact(3 * cell as usize).enumerate() {
                let start = 3 * ((at[1] + y) * side as usize + at[0]);
                all[start..start + row.len()].copy_from_slice(row);
            }
        }
        views.push(all);
        Ok(quarters(&views, side))
    }
    /// Names of the colors that `plain` and `layout` use, for the slots in order.
    pub fn colors(&self) -> Vec<&'static str> {
        const NAMES: [&str; 8] = [
            "clay", "blue", "green", "yellow", "violet", "teal", "red", "gray",
        ];
        (0..self.mesh.slots.len()).map(|i| NAMES[i % 8]).collect()
    }
}
fn color(slot: usize) -> V {
    const COLORS: [[u8; 3]; 8] = [
        [200, 140, 105],
        [95, 135, 200],
        [110, 170, 100],
        [215, 185, 85],
        [155, 115, 190],
        [85, 175, 175],
        [195, 85, 80],
        [165, 165, 165],
    ];
    COLORS[slot % 8].map(crate::srgb_byte)
}
fn clay(slot: usize) -> Run<'static> {
    let gray = |x| Value::Gray(crate::Field::constant(1, 1, x).expect("one texel"));
    let rgb = |c| crate::RgbField::constant(1, 1, c).expect("one texel");
    let fields = [
        ("base_color", Value::Color(rgb(color(slot)))),
        ("normal", Value::Normal(rgb([0., 0., 1.]))),
        ("ao", gray(1.)),
        ("roughness", gray(0.7)),
        ("metallic", gray(0.)),
        ("height", gray(0.5)),
    ];
    Run::of(fields.map(|(k, v)| (k, Arc::new(v))).into())
}

/// Four square pictures as one.
fn quarters(views: &[Vec<u8>], side: u32) -> Vec<u8> {
    let stride = 3 * side as usize;
    let mut out = Vec::with_capacity(4 * stride * side as usize);
    for [left, right] in views.as_chunks::<2>().0 {
        for (left, right) in left.chunks_exact(stride).zip(right.chunks_exact(stride)) {
            out.extend(left);
            out.extend(right);
        }
    }
    out
}

/// Samples per pixel along each side.
const FINE: usize = 2;

fn draw<'a>(
    model: &Model,
    [w, h]: [u32; 2],
    shot: Shot,
    bare: bool,
    dress: impl Fn(usize) -> Option<&'a Material<'a>> + Sync,
) -> Result<Vec<u8>, Error> {
    let mesh = &model.mesh;
    let sound = [shot.yaw, shot.pitch, shot.center[0], shot.center[1]];
    if !sound.iter().all(|x| x.is_finite()) || !(0.1..=64.).contains(&shot.zoom) {
        return Err(Error::InvalidParameter("camera"));
    }
    let (sy, cy) = shot.yaw.to_radians().m_sin_cos();
    let (sx, cx) = shot.pitch.to_radians().m_sin_cos();
    // Rows are right, up and towards the eye, in the axes of the scene.
    let eye = [sy * cx, sx, cy * cx];
    let right = [cy, 0., -sy];
    let axes = [right, cross(eye, right), eye];
    let seen = |v: V| axes.map(|a| dot(v, a));
    let points: Vec<V> = mesh.points.iter().map(|p| seen(*p)).collect();
    let mut bounds = [[f32::MAX; 2], [f32::MIN; 2]];
    for c in mesh.faces.iter().flat_map(|f| f.corners) {
        for a in 0..2 {
            bounds[0][a] = bounds[0][a].min(points[c as usize][a]);
            bounds[1][a] = bounds[1][a].max(points[c as usize][a]);
        }
    }
    let [fw, fh] = [w, h].map(|n| n as usize * FINE);
    let span = [0, 1].map(|a| (bounds[1][a] - bounds[0][a]).max(1e-9));
    let scale = 0.92 * (fw as f32 / span[0]).min(fh as f32 / span[1]) * shot.zoom;
    let middle = [0, 1].map(|a| 0.5 * (bounds[0][a] + bounds[1][a]));
    let shift = [
        (0.5 - shot.center[0]) * fw as f32 * shot.zoom,
        (0.5 - shot.center[1]) * fh as f32 * shot.zoom,
    ];
    let screen: Vec<V> = points
        .iter()
        .map(|p| {
            [
                0.5 * fw as f32 + (p[0] - middle[0]) * scale + shift[0],
                0.5 * fh as f32 - (p[1] - middle[1]) * scale + shift[1],
                p[2],
            ]
        })
        .collect();
    // The nearest triangle of every sample.
    let mut front = vec![(NONE, f32::MIN); fw * fh];
    parallel::rows(&mut front, fw, 65536, |top, band| {
        let rows = band.len() / fw;
        for (f, face) in mesh.faces.iter().enumerate() {
            let [a, b, c] = face.corners.map(|c| screen[c as usize]);
            let low = |k: usize| a[k].min(b[k]).min(c[k]);
            let high = |k: usize| a[k].max(b[k]).max(c[k]);
            let ys =
                (low(1).max(top as f32) as usize)..=(high(1).min((top + rows) as f32) as usize);
            if high(1) < top as f32 || low(1) > (top + rows) as f32 || high(0) < 0. {
                continue;
            }
            let edge = |p: V, q: V, x: f32, y: f32| {
                (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0])
            };
            let area = edge(a, b, c[0], c[1]);
            if area == 0. {
                continue;
            }
            for y in ys.filter(|y| (top..top + rows).contains(y)) {
                let line = &mut band[(y - top) * fw..][..fw];
                let xs = (low(0).max(0.) as usize)..((high(0).max(0.) as usize + 1).min(fw));
                for x in xs {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let w = [edge(b, c, px, py), edge(c, a, px, py), edge(a, b, px, py)]
                        .map(|w| w / area);
                    if w.iter().all(|w| *w >= -1e-6) {
                        let z = w[0] * a[2] + w[1] * b[2] + w[2] * c[2];
                        if z > line[x].1 {
                            line[x] = (f as u32, z);
                        }
                    }
                }
            }
        }
        Ok(())
    })?;
    let tree = mesh.tree();
    let size = mesh.size();
    // Coarse faces turned from the window would cut the soft shading of the shape they stand for.
    let looker = if bare { None } else { model.looker() };
    let back = [38. / 255.; 3].map(crate::srgb_to_linear);
    let shade = |i: usize| -> V {
        let (face, z) = front[i];
        if face == NONE {
            return back;
        }
        let f = face as usize;
        let Some(material) = dress(f) else {
            // Without UVs nothing can be shown.
            return [0.35, 0.02, 0.3];
        };
        let (px, py) = ((i % fw) as f32 + 0.5, (i / fw) as f32 + 0.5);
        let [a, b, c] = mesh.faces[f].corners.map(|c| screen[c as usize]);
        let edge = |p: V, q: V| (q[0] - p[0]) * (py - p[1]) - (q[1] - p[1]) * (px - p[0]);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        let weights = [edge(b, c) / area, edge(c, a) / area, edge(a, b) / area];
        let at = model.at(f, weights);
        let slope = &model.unwrap.slopes[f];
        // A bare model has one color; a place without UVs takes any direction.
        let (uv, tangent) = match slope {
            Some(_) => {
                let uv = model.uv(f);
                let uv = [0, 1].map(|a| (0..3).map(|k| uv[k][a] * weights[k]).sum::<f32>());
                (uv, at.tangent)
            }
            None => ([0.5; 2], beside(at.normal)[0]),
        };
        let mixed = if slope.is_some() { at.mixed } else { at.normal };
        // The back of a surface is lit as if it were a thin sheet.
        let turned = match &looker {
            // Soft normals of a coarse face may lean far away from the eye.
            Some(_) => dot(super::detail::outward(mesh, f), eye) < 0.,
            None => dot(at.normal, eye) < -0.2,
        };
        let turned = if turned { -1. } else { 1. };
        let straight = slope.is_none_or(|s| s.straight);
        let side = if straight { 1. } else { -1. };
        // How much of the window the model leaves in sight.
        let flat = slope.map_or(at.normal, |s| s.normal);
        let flat = if dot(flat, at.normal) < 0. {
            mul(flat, -1.)
        } else {
            flat
        };
        let key = add(
            add(mul(axes[0], KEY[0]), mul(axes[1], KEY[1])),
            mul(axes[2], KEY[2]),
        );
        let from = add(at.point, mul(flat, 4e-4 * size * turned));
        let [p, q] = beside(key);
        const RAYS: u64 = 8;
        let behind = looker
            .as_ref()
            .and_then(|l| l.surface(l.find(f, weights)).map(|s| (l, s)));
        let open = (0..RAYS).filter(|k| {
            // The window has a width, so shadows have a soft edge.
            let [x, y] = [0, 1].map(|s| random(31 + s, i as u64 * RAYS + k) - 0.5);
            let way = unit(add(key, add(mul(p, 0.3 * x), mul(q, 0.3 * y))));
            if let Some((looker, (on, _, plain))) = &behind {
                let from = add(*on, mul(*plain, 4e-4 * size * turned));
                return dot(way, *plain) * turned > 0. && !looker.shaded(from, way, 4. * size);
            }
            dot(way, flat) * turned > 0. && tree.hit(from, way, 4. * size, true).is_none()
        });
        let lit = open.count() as f32 / RAYS as f32;
        let [x, y] = [
            (px - 0.5 * fw as f32) / fw as f32,
            (0.5 * fh as f32 - py) / fw as f32,
        ];
        let _ = z;
        material.light(Corner {
            normal: seen(mul(mixed, turned)),
            tangent: seen(tangent),
            across: seen(mul(cross(mixed, tangent), side)),
            at: [x, y],
            uv,
            lit,
        })
    };
    let mut rgb = vec![0; 3 * (w * h) as usize];
    let width = w as usize;
    parallel::rows(&mut rgb, 3 * width, 3 * 2048, |top, band| {
        for (k, texel) in band.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let (x, y) = (k % width, top + k / width);
            let mut sum = [0.; 3];
            for s in 0..FINE * FINE {
                let i = (y * FINE + s / FINE) * fw + x * FINE + s % FINE;
                // Mixed as seen, so that a bright spot does not swallow its neighbors.
                sum = add(
                    sum,
                    shade(i).map(|c| crate::linear_to_srgb(c.clamp(0., 1.))),
                );
            }
            *texel = sum.map(|c| (255. * c / (FINE * FINE) as f32).round() as u8);
        }
        Ok(())
    })?;
    Ok(rgb)
}

/// Looks across the seams of smooth surfaces and compares what both sides show with what
/// lies just as far apart on one side.
pub(crate) fn seams(model: &Model, run: &Run, maps: &[&str]) -> Vec<Warning> {
    let mesh = &model.mesh;
    let Some(dims) = maps.iter().find_map(|m| {
        run.get(m)
            .map(|f| f.dimensions())
            .or(run.color(m).map(|f| f.dimensions()))
    }) else {
        return Vec::new();
    };
    let sets = model.sets();
    let shown = |f: usize| sets.first().is_some_and(|set| model.shows(set, f));
    // Texels away from the seam, so that both readings stay clear of its border.
    const NEAR: f32 = 1.3;
    let mut pairs: Vec<[[f64; 2]; 4]> = Vec::new();
    for f in 0..mesh.faces.len() {
        for e in 0..3 {
            let (g, back) = model.unwrap.beyond[f][e];
            if g == NONE || (g as usize) < f || model.unwrap.joined[f][e] {
                continue;
            }
            let g = g as usize;
            if !shown(f) || !shown(g) || mesh.faces[f].slot != mesh.faces[g].slot {
                continue;
            }
            let normal = |f: usize, k: usize| mesh.normals[mesh.faces[f].corners[k % 3] as usize];
            let middle = |f: usize, k: usize| unit(add(normal(f, k), normal(f, k + 1)));
            if dot(middle(f, e), middle(g, back as usize)) < 0.95 {
                continue;
            }
            // From the middle of the edge towards the third corner, in texels.
            let inward = |f: usize, e: usize| -> Option<[[f64; 2]; 2]> {
                let uv = model.uv(f);
                let size = dims.map(|n| n as f32);
                let edge = [0, 1].map(|a| 0.5 * (uv[e][a] + uv[(e + 1) % 3][a]));
                let way = [0, 1].map(|a| (uv[(e + 2) % 3][a] - edge[a]) * size[a]);
                let long = way[0].m_hypot(way[1]);
                (long > 3. * NEAR).then(|| {
                    [NEAR, 3. * NEAR]
                        .map(|d| [0, 1].map(|a| f64::from(edge[a] + way[a] / long * d / size[a])))
                })
            };
            if let (Some([a, b]), Some([c, d])) = (inward(f, e), inward(g, back as usize)) {
                pairs.push([a, b, c, d]);
            }
        }
    }
    if pairs.len() < 8 {
        return Vec::new();
    }
    let mut found = Vec::new();
    for map in maps.iter().filter(|m| **m != "normal") {
        let read = |[u, v]: [f64; 2]| -> V {
            if let Some(f) = run.get(map) {
                return [f.sample(u, v).unwrap_or(0.), 0., 0.];
            }
            let color = run.color(map).and_then(|f| f.sample(u, v).ok());
            color
                .unwrap_or_default()
                .map(|x| crate::linear_to_srgb(x.clamp(0., 1.)))
        };
        let gap = |a: V, b: V| sub(a, b).iter().fold(0_f32, |m, x| m.max(x.abs()));
        let (mut over, mut beside) = (0., 0.);
        for [a, b, c, d] in &pairs {
            let [a, b, c, d] = [a, b, c, d].map(|p| read(*p));
            over += gap(a, c);
            beside += 0.5 * (gap(a, b) + gap(c, d));
        }
        let n = pairs.len() as f32;
        let (over, beside) = (over / n, beside / n);
        if over > 2.5 * beside + 0.03 {
            found.push(Warning {
                node: (*map).into(),
                call: None,
                line: None,
                kind: "seam",
                message: format!(
                    "the UV seams show: over a seam it changes by {over:.2} on average, beside it by {beside:.2}. Patterns made straight in the layout stop at its borders; on_model carries them over"
                ),
            });
        }
    }
    found
}
