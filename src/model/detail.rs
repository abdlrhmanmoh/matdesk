//! A dense model behind a light one: which place of it every place of the light one shows.
//!
//! A ray starts above the light surface, goes down through it and takes the first dense
//! surface that looks back. Where the light model folds, rays from both sides turn towards
//! each other, so that they meet on the rounded corner of the dense one and no line shows;
//! away from folds they go straight down, so that bolts do not lean.
use super::{
    Atlas, Model, ModelRelief,
    layout::Place,
    mesh::Mesh,
    rays::Tree,
    report::meters,
    unwrap::{NONE, Unwrap},
    vector::{V, add, cross, dot, length, mix, mul, sub, unit},
};
use crate::mathlib::Math as _;
use crate::{Error, Field, RgbField, parallel};
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

/// The dense model that a light one is given.
pub(crate) struct Detail {
    mesh: Arc<Mesh>,
    /// How far from the light surface it is looked for, in meters; 0 finds out.
    distance: f32,
    /// Whether objects look at the ones with their name only.
    named: bool,
    /// Every object of the light file, also those that the graph leaves out.
    known: Vec<String>,
    links: OnceLock<Links>,
}
impl PartialEq for Detail {
    fn eq(&self, other: &Self) -> bool {
        (self.distance.to_bits(), self.named) == (other.distance.to_bits(), other.named)
            && self.known == other.known
            && (Arc::ptr_eq(&self.mesh, &other.mesh) || self.mesh == other.mesh)
    }
}

impl std::fmt::Debug for Detail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{:?} within {}, {}",
            self.mesh, self.distance, self.named
        )
    }
}

/// How the two models belong together.
struct Links {
    /// By object of the light model and object of the dense one: whether it looks there.
    seen: Vec<Vec<bool>>,
    /// Dense objects that belong to this model at all, for shadows.
    present: Vec<bool>,
    /// Dense objects without a partner of their name, when others have one.
    alone: Vec<u32>,
    /// By object: how far the dense surface lies above and below.
    above: Vec<f32>,
    below: Vec<f32>,
    /// By object: share of the dense surface that lies too far away to belong here.
    astray: Vec<f32>,
    /// Direction of the rays at the corners of every triangle, away from folds.
    ways: Vec<[V; 3]>,
    folds: Vec<Fold>,
    /// Folds that a triangle has nearby.
    near: Vec<Vec<u32>>,
}

/// One side of an edge where the light model folds.
struct Fold {
    ends: [V; 2],
    /// The direction between both sides, at the ends.
    ways: [V; 2],
    /// How far beside it rays turn.
    width: f32,
}

/// What a place of the light model shows.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Found {
    /// Triangle of the dense model, `NONE` where nothing is near.
    face: u32,
    at: [f32; 2],
    /// Meters above the light surface.
    pub rise: f32,
    /// The ray met nothing, so this is the nearest place instead.
    pub missed: bool,
}

/// Cosine from which an edge is a fold however it is shaded: 60 degrees.
const FOLD: f32 = 0.5;
/// Cosine up to which two sides are shaded as one surface.
const SMOOTH: f32 = 0.98;
/// Share of the size of an object beyond which a dense surface does not belong to it.
const ASTRAY: f32 = 0.25;

/// The part of a name that a light and a dense object share. `Knob_low`, `Knob_high` and
/// `knob_hp.002` are all `knob`; what follows the mark tells dense parts apart.
fn stem(name: &str) -> String {
    let lower = name.to_lowercase();
    let mut words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    const MARKS: [&str; 8] = ["low", "high", "lp", "hp", "lo", "hi", "lowpoly", "highpoly"];
    // Programs number copies.
    let copy = |w: &str| w.len() == 3 && w.bytes().all(|b| b.is_ascii_digit());
    if words.len() > 1 && copy(words[words.len() - 1]) {
        words.pop();
    }
    match words.iter().rposition(|w| MARKS.contains(w)) {
        Some(0) => words[1..].join(" "),
        Some(i) => words[..i].join(" "),
        None => words.join(" "),
    }
}

/// Upright on a triangle, on the side that is shaded.
pub(super) fn outward(mesh: &Mesh, face: usize) -> V {
    unit(outside(mesh, face))
}

/// `outward` of any length.
fn outside(mesh: &Mesh, face: usize) -> V {
    let [a, b, c] = mesh.corners(face);
    let n = cross(sub(b, a), sub(c, a));
    let corners = mesh.faces[face].corners;
    let shade = corners.map(|c| mesh.normals[c as usize]);
    let shade = add(add(shade[0], shade[1]), shade[2]);
    if dot(n, shade) < 0. { mul(n, -1.) } else { n }
}

impl Detail {
    pub fn new(mesh: &Arc<Mesh>, distance: f32, named: bool, light: &Mesh) -> Self {
        Self {
            mesh: Arc::clone(mesh),
            distance,
            named,
            known: light.objects.iter().map(|o| o.name.clone()).collect(),
            links: OnceLock::new(),
        }
    }
    fn links(&self, light: &Mesh, unwrap: &Unwrap) -> &Links {
        self.links.get_or_init(|| Links::new(self, light, unwrap))
    }
}

impl Links {
    fn new(detail: &Detail, light: &Mesh, unwrap: &Unwrap) -> Self {
        let (seen, present, alone) = pair(detail, light);
        let mut links = Self {
            seen,
            present,
            alone,
            above: Vec::new(),
            below: Vec::new(),
            astray: Vec::new(),
            ways: Vec::new(),
            folds: Vec::new(),
            near: Vec::new(),
        };
        links.measure(detail, light);
        links.aim(detail, light, unwrap);
        links
    }

    /// How far the dense surface lies above and below every object of the light one.
    fn measure(&mut self, detail: &Detail, light: &Mesh) {
        let dense = &detail.mesh;
        let count = light.objects.len();
        let sizes = sizes(light);
        let tree = light.tree();
        // Which objects of the light model a dense one may belong to.
        let owners: Vec<Vec<bool>> = (0..dense.objects.len())
            .map(|d| self.seen.iter().map(|row| row[d]).collect())
            .collect();
        // Every corner of a small mesh, some of each triangle of a large one.
        const MOST: usize = 3_000_000;
        let step = (3 * dense.faces.len()).div_ceil(MOST).max(1);
        // No multiple of three, or always the same corner of a triangle would come.
        let step = if step.is_multiple_of(3) {
            step + 1
        } else {
            step
        };
        let samples = (3 * dense.faces.len()).div_ceil(step);
        let largest = sizes.iter().fold(0_f32, |m, s| m.max(*s));
        let gaps: Vec<(u32, f32)> = parallel::pixels(
            samples,
            |_| true,
            |i| {
                let (f, k) = (i * step / 3, i * step % 3);
                let face = dense.faces[f];
                let owners = &owners[face.object as usize];
                if !owners.contains(&true) {
                    return (NONE, 0.);
                }
                let p = dense.points[face.corners[k] as usize];
                let near = tree.nearest(p, 2. * largest + dense.size(), |g| {
                    owners[light.faces[g].object as usize]
                });
                let Some((gap, g, w)) = near else {
                    return (NONE, 0.);
                };
                let on = mix(light.corners(g), w);
                let above = dot(sub(p, on), outward(light, g)) >= 0.;
                (light.faces[g].object, if above { gap } else { -gap })
            },
        )
        .unwrap_or_default();
        let mut all = vec![0_u32; count];
        let mut astray = vec![0_u32; count];
        self.above = vec![0.; count];
        self.below = vec![0.; count];
        for (object, gap) in gaps {
            if object == NONE {
                continue;
            }
            let o = object as usize;
            all[o] += 1;
            if gap.abs() > ASTRAY * sizes[o] {
                astray[o] += 1;
            } else if gap >= 0. {
                self.above[o] = self.above[o].max(gap);
            } else {
                self.below[o] = self.below[o].max(-gap);
            }
        }
        self.astray = (astray.iter().zip(&all))
            .map(|(a, n)| *a as f32 / (*n).max(1) as f32)
            .collect();
        for (o, size) in sizes.iter().enumerate() {
            // Room for rounding, and for the slope of a ray.
            self.above[o] = 1.05 * self.above[o] + 1e-4 * size;
            self.below[o] = 1.5 * self.below[o] + 1e-4 * size;
            if detail.distance > 0. {
                self.above[o] = detail.distance;
                self.below[o] = detail.distance;
            }
        }
    }

    /// Directions of the rays, and the folds where they turn.
    fn aim(&mut self, detail: &Detail, light: &Mesh, unwrap: &Unwrap) {
        let count = light.faces.len();
        let normals: Vec<V> = (0..count).map(|f| outward(light, f)).collect();
        let shade = |f: usize, k: usize| light.normals[light.faces[f].corners[k % 3] as usize];
        let point = |f: usize, k: usize| light.points[light.faces[f].corners[k % 3] as usize];
        // The corner of the other triangle that lies on the same place.
        let match_up = |f: usize, k: usize, g: usize, back: usize| -> usize {
            let gap = |j: usize| length(sub(point(g, j), point(f, k)));
            let (a, b) = (back, (back + 1) % 3);
            if gap(a) <= gap(b) { a } else { b }
        };
        let fold = |f: usize, e: usize| -> Option<bool> {
            let (g, back) = unwrap.beyond[f][e];
            if g == NONE {
                return None;
            }
            let (g, back) = (g as usize, back as usize);
            let split = [e, (e + 1) % 3]
                .into_iter()
                .any(|k| dot(shade(f, k), shade(g, match_up(f, k, g, back))) < SMOOTH);
            Some(split || dot(normals[f], normals[g]) < FOLD)
        };
        // Corners of triangles that share a place without a fold between them, and all that
        // share a place.
        let mut fans = super::unwrap::Groups::new(3 * count);
        let mut places = super::unwrap::Groups::new(3 * count);
        for (f, sides) in unwrap.beyond.iter().enumerate() {
            for (e, &(g, back)) in sides.iter().enumerate() {
                let Some(folded) = fold(f, e) else { continue };
                let (g, back) = (g as usize, back as usize);
                for k in [e, (e + 1) % 3] {
                    let (a, b) = (3 * f + k, 3 * g + match_up(f, k, g, back));
                    places.join(a as u32, b as u32);
                    if !folded {
                        fans.join(a as u32, b as u32);
                    }
                }
            }
        }
        let mean = |groups: &mut super::unwrap::Groups| -> Vec<V> {
            let mut sums = vec![[0_f64; 3]; 3 * count];
            for f in 0..count {
                for k in 0..3 {
                    let side = |j: usize| unit(sub(point(f, k + j), point(f, k)));
                    let turn = dot(side(1), side(2)).clamp(-1., 1.).m_acos();
                    let sum = &mut sums[groups.top((3 * f + k) as u32) as usize];
                    for a in 0..3 {
                        sum[a] += f64::from(turn * normals[f][a]);
                    }
                }
            }
            (0..3 * count)
                .map(|c| {
                    let sum = sums[groups.top(c as u32) as usize].map(|x| x as f32);
                    // Two sides of a sheet cancel out.
                    match dot(sum, sum) > 1e-6 {
                        true => unit(sum),
                        false => normals[c / 3],
                    }
                })
                .collect()
        };
        let (own, both) = (mean(&mut fans), mean(&mut places));
        self.ways = (0..count)
            .map(|f| {
                std::array::from_fn(|k| {
                    // Shading that was adjusted by hand counts, unless it runs over a fold.
                    let (shade, own) = (shade(f, k), own[3 * f + k]);
                    if dot(shade, own) > 0.9 { shade } else { own }
                })
            })
            .collect();

        let dense = detail.mesh.tree();
        let sizes = sizes(light);
        let mut list = Vec::new();
        for f in 0..count {
            for e in 0..3 {
                if fold(f, e) == Some(true) {
                    list.push((f, e));
                }
            }
        }
        // As far as the corner of the dense model is round: a round corner lies .41 of its
        // radius below a sharp one.
        let widths = parallel::pixels(
            list.len(),
            |_| true,
            |i| {
                let (f, e) = list[i];
                let object = light.faces[f].object as usize;
                let far = ASTRAY * sizes[object];
                let mut gaps = [1_u8, 3, 5, 7, 9].map(|k| {
                    let t = f32::from(k) / 10.;
                    let p = add(mul(point(f, e), 1. - t), mul(point(f, e + 1), t));
                    let near = dense.nearest(p, far, |d| {
                        self.seen[object][detail.mesh.faces[d].object as usize]
                    });
                    near.map_or(far, |n| n.0)
                });
                gaps.sort_by(f32::total_cmp);
                (5. * gaps[2]).clamp(1e-3 * sizes[object], far)
            },
        )
        .unwrap_or_default();
        self.near = vec![Vec::new(); count];
        let mut visited = vec![NONE; count];
        for (i, ((f, e), width)) in list.into_iter().zip(widths).enumerate() {
            let ends = [point(f, e), point(f, e + 1)];
            self.folds.push(Fold {
                ends,
                ways: [both[3 * f + e], both[3 * f + (e + 1) % 3]],
                width,
            });
            // Triangles of the same surface that it reaches.
            let mut open = vec![f];
            visited[f] = i as u32;
            while let Some(g) = open.pop() {
                self.near[g].push(i as u32);
                for (side, (next, _)) in unwrap.beyond[g].into_iter().enumerate() {
                    if next == NONE || visited[next as usize] == i as u32 {
                        continue;
                    }
                    let corners = light.corners(next as usize);
                    let apart = (0..3).any(|a| {
                        let low = |p: &[V]| p.iter().fold(f32::MAX, |m, p| m.min(p[a]));
                        let high = |p: &[V]| p.iter().fold(f32::MIN, |m, p| m.max(p[a]));
                        low(&corners) > high(&ends) + width || high(&corners) < low(&ends) - width
                    });
                    if apart || fold(g, side) != Some(false) {
                        continue;
                    }
                    visited[next as usize] = i as u32;
                    open.push(next as usize);
                }
            }
        }
    }

    /// Where the ray at a place comes from.
    fn way(&self, face: usize, weights: V, point: V) -> V {
        let base = unit(mix(self.ways[face], weights));
        let mut best = (1_f32, base);
        for &i in &self.near[face] {
            let fold = &self.folds[i as usize];
            let [a, b] = fold.ends;
            let (ab, ap) = (sub(b, a), sub(point, a));
            let t = (dot(ap, ab) / dot(ab, ab).max(1e-30)).clamp(0., 1.);
            let share = length(sub(ap, mul(ab, t))) / fold.width;
            if share < best.0 {
                let side = add(mul(fold.ways[0], 1. - t), mul(fold.ways[1], t));
                let s = share * share * (3. - 2. * share);
                best = (share, unit(add(mul(base, s), mul(unit(side), 1. - s))));
            }
        }
        best.1
    }
}

/// Diagonal of every object.
fn sizes(mesh: &Mesh) -> Vec<f32> {
    let mut boxes = vec![[[f32::MAX; 3], [f32::MIN; 3]]; mesh.objects.len()];
    for (f, face) in mesh.faces.iter().enumerate() {
        let [low, high] = &mut boxes[face.object as usize];
        for p in mesh.corners(f) {
            for a in 0..3 {
                low[a] = low[a].min(p[a]);
                high[a] = high[a].max(p[a]);
            }
        }
    }
    boxes
        .into_iter()
        .map(|[low, high]| match low[0] <= high[0] {
            true => length(sub(high, low)).max(1e-9),
            false => 1e-9,
        })
        .collect()
}

/// Which dense objects every light one looks at, which are there at all, and which have no
/// partner.
fn pair(detail: &Detail, light: &Mesh) -> (Vec<Vec<bool>>, Vec<bool>, Vec<u32>) {
    let dense = &detail.mesh.objects;
    let all = || {
        let row = vec![true; dense.len()];
        (vec![row.clone(); light.objects.len()], row, Vec::new())
    };
    if !detail.named {
        return all();
    }
    // One object of each is a pair whatever the names are.
    if detail.known.len() == 1 && dense.len() == 1 {
        return all();
    }
    let stems: Vec<String> = dense.iter().map(|o| stem(&o.name)).collect();
    let known: Vec<String> = detail.known.iter().map(|n| stem(n)).collect();
    let here: Vec<String> = light.objects.iter().map(|o| stem(&o.name)).collect();
    // What has no partner may lie anywhere, so everyone looks at it.
    let free: Vec<bool> = stems.iter().map(|s| !known.contains(s)).collect();
    if !free.contains(&false) {
        return all();
    }
    let seen: Vec<Vec<bool>> = here
        .iter()
        .map(|name| {
            let own = stems.contains(name);
            (stems.iter().zip(&free))
                // An object that no dense one is named for takes what it finds.
                .map(|(s, free)| *free || s == name || !own)
                .collect()
        })
        .collect();
    let present = (stems.iter().zip(&free))
        .map(|(s, free)| *free || here.contains(s))
        .collect();
    let alone = (0..dense.len() as u32)
        .filter(|d| free[*d as usize])
        .collect();
    (seen, present, alone)
}

/// Finds the dense place behind places of a light model.
pub(super) struct Looker<'a> {
    detail: &'a Detail,
    links: &'a Links,
    light: &'a Mesh,
    own: &'a Tree,
    dense: &'a Tree,
}

impl Model {
    pub(super) fn looker(&self) -> Option<Looker<'_>> {
        let detail = self.detail.as_deref()?;
        Some(Looker {
            detail,
            links: detail.links(&self.mesh, &self.unwrap),
            light: &self.mesh,
            own: self.mesh.tree(),
            dense: detail.mesh.tree(),
        })
    }
}

impl Looker<'_> {
    pub fn find(&self, face: usize, weights: V) -> Found {
        let light = self.light;
        let object = light.faces[face].object as usize;
        // The padding stands for places right on a border, where the ray could as well meet
        // the other side of a sharp edge.
        let weights = weights.map(|w| w.max(2e-4));
        let weights = mul(weights, 1. / (weights[0] + weights[1] + weights[2]));
        let point = mix(light.corners(face), weights);
        let way = self.links.way(face, weights, point);
        let down = mul(way, -1.);
        let plain = outward(light, face);
        // A ray that leans has further to go.
        let lean = dot(way, plain).max(0.5);
        let tiny = 1e-5 * light.size();
        let (above, below) = (
            self.links.above[object] / lean,
            self.links.below[object] / lean,
        );
        // Half of the way to another part of the light model belongs to that part.
        let wall = self
            .own
            .first(add(point, mul(way, tiny)), way, 2. * above, |f| {
                dot(outside(light, f), way) < 0.
            });
        let above = wall.map_or(above, |(t, _)| above.min(0.5 * (t + tiny)));
        // Behind the far side of the light model lies nothing of this place.
        let auto = self.detail.distance == 0.;
        let far = if auto { 4. * light.size() } else { below };
        let end = self.own.first(add(point, mul(down, tiny)), down, far, |f| {
            dot(outside(light, f), down) > 0.
        });
        let below = end.map_or(below, |(t, _)| t + tiny);

        let dense = &self.detail.mesh;
        let seen = &self.links.seen[object];
        let from = add(point, mul(way, above));
        let hit = self.dense.first(from, down, above + below, |f| {
            seen[dense.faces[f].object as usize] && dot(outside(dense, f), way) > 0.
        });
        if let Some((t, f)) = hit {
            let on = add(from, mul(down, t));
            let [a, b, c] = dense.corners(f);
            let w = super::rays::closest(sub(on, a), sub(b, a), sub(c, a));
            return Found {
                face: f as u32,
                at: [w[0], w[1]],
                rise: above - t,
                missed: false,
            };
        }
        // A gap in the dense model, or one that lies further away here.
        let most = self.links.above[object].max(self.links.below[object]);
        let near = self.dense.nearest(point, most, |f| {
            seen[dense.faces[f].object as usize] && dot(outside(dense, f), plain) > 0.
        });
        match near {
            Some((_, f, w)) => {
                let on = mix(dense.corners(f), w);
                Found {
                    face: f as u32,
                    at: [w[0], w[1]],
                    rise: dot(sub(on, point), plain),
                    missed: true,
                }
            }
            None => Found {
                face: NONE,
                missed: true,
                ..Found::default()
            },
        }
    }
    /// Where the dense surface lies, how it is shaded and what stands upright on it.
    pub fn surface(&self, found: Found) -> Option<(V, V, V)> {
        surface(&self.detail.mesh, found)
    }
    /// Whether something stands in the way of light.
    pub fn shaded(&self, from: V, way: V, far: f32) -> bool {
        let (tree, wanted) = self.shadow();
        tree.blocked(from, way, far, wanted)
    }
    /// The dense model for shadows, and whether one of its triangles belongs here.
    pub fn shadow(&self) -> (&Tree, impl Fn(usize) -> bool + Sync) {
        let faces = &self.detail.mesh.faces;
        let present = &self.links.present;
        (self.dense, |f| present[faces[f].object as usize])
    }
}

fn surface(dense: &Mesh, found: Found) -> Option<(V, V, V)> {
    if found.face == NONE {
        return None;
    }
    let f = found.face as usize;
    let w = [found.at[0], found.at[1], 1. - found.at[0] - found.at[1]];
    let corners = dense.faces[f].corners.map(|c| c as usize);
    Some((
        mix(corners.map(|c| dense.points[c]), w),
        unit(mix(corners.map(|c| dense.normals[c]), w)),
        outward(dense, f),
    ))
}

/// Places within a texel that `count` samples take, from its middle, in texels.
pub(super) fn inside(count: u32) -> impl Iterator<Item = [f32; 2]> {
    let side = (1..).find(|n| n * n >= count).expect("a finite count");
    (0..side * side)
        .map(move |k| [k % side, k / side].map(|n| (n as f32 + 0.5) / side as f32 - 0.5))
}

impl Atlas {
    /// Look up the dense place behind the middle of every texel.
    pub(super) fn look_behind(&mut self) -> Result<(), Error> {
        let Some(looker) = self.model.looker() else {
            return Ok(());
        };
        let spots = &self.spots;
        let found = parallel::pixels(
            spots.len(),
            |_| true,
            |i| looker.find(spots[i].face(), spots[i].weights()),
        )?;
        self.behind = Some(found);
        Ok(())
    }
    /// The mesh whose shape is read: the dense one where there is one.
    pub(super) fn shape(&self) -> &Mesh {
        self.model
            .detail
            .as_ref()
            .map_or(&self.model.mesh, |d| &d.mesh)
    }
    /// The surface that shape is read from at a texel.
    pub(super) fn close(&self, i: usize) -> Place {
        let at = self.place(i);
        let (Some(behind), Some(detail)) = (&self.behind, &self.model.detail) else {
            return at;
        };
        match surface(&detail.mesh, behind[i]) {
            Some((point, normal, _)) => Place {
                point,
                normal,
                ..at
            },
            None => at,
        }
    }
    /// Everything that the samples of a texel find, with their place on the light model.
    pub(super) fn samples(
        &self,
        looker: &Looker,
        i: usize,
        count: u32,
    ) -> impl Iterator<Item = Found> {
        let spot = self.spots[i];
        let size = self.dims.map(|n| n as f32);
        // Beside the layout there is only the nearest place on its border.
        let count = if spot.covered() { count } else { 1 };
        inside(count).filter_map(move |step| {
            let way = [step[0] / size[0], step[1] / size[1]];
            let (face, weights) = match way == [0.; 2] {
                true => (spot.face(), spot.weights()),
                false => self.model.stroll(spot, way)?,
            };
            Some(looker.find(face, weights))
        })
    }
    pub fn detail_normal(&self, count: u32) -> Result<RgbField, Error> {
        let looker = self.model.looker().ok_or(LACKS)?;
        RgbField::of(self.dims, |i| {
            let at = self.place(i);
            let mut sum = [0.; 3];
            for found in self.samples(&looker, i, count) {
                let normal = looker.surface(found).map_or(at.normal, |s| s.1);
                sum = add(sum, normal);
            }
            match dot(sum, sum) > 1e-8 {
                true => self.tangent(&at, unit(sum)),
                false => [0., 0., 1.],
            }
        })
    }
    pub fn relief_of(&self, show: ModelRelief, range: f32, count: u32) -> Result<Field, Error> {
        let looker = self.model.looker().ok_or(LACKS)?;
        let range = if range > 0. {
            range
        } else {
            self.model.reach()
        };
        Field::parallel(self.dims[0], self.dims[1], |i| {
            let (mut sum, mut total) = (0., 0.);
            for found in self.samples(&looker, i, count) {
                sum += match show {
                    ModelRelief::Height => (0.5 + 0.5 * found.rise / range).clamp(0., 1.),
                    ModelRelief::Missed => f32::from(u8::from(found.missed)),
                };
                total += 1.;
            }
            if total > 0. { sum / total } else { 0.5 }
        })
    }
}
const LACKS: Error = Error::InvalidParameter(
    "the model has no high poly; open it as model(\"low.glb\",high=\"high.glb\")",
);

impl Model {
    /// How far the dense surface lies from this one at most, on any object.
    fn reach(&self) -> f32 {
        let Some(looker) = self.looker() else {
            return 0.;
        };
        let links = looker.links;
        let all = links.above.iter().chain(&links.below);
        all.fold(1e-9_f32, |m, x| m.max(*x))
    }
    /// What the dense model is, and where the light one does not find it.
    pub(crate) fn matches(&self) -> (Option<String>, Vec<String>) {
        let Some(looker) = self.looker() else {
            return (None, Vec::new());
        };
        let (links, dense) = (looker.links, &looker.detail.mesh);
        let (light, unwrap) = (&self.mesh, &self.unwrap);
        // Some places on every object, by its surface.
        const PLACES: usize = 24_000;
        let area = |f: usize| {
            let [a, b, c] = light.corners(f);
            0.5 * f64::from(length(cross(sub(b, a), sub(c, a))))
        };
        let shown = (0..light.faces.len()).filter(|f| unwrap.slopes[*f].is_some());
        let whole: f64 = shown.clone().map(area).sum();
        let mut places = Vec::new();
        let (mut passed, mut next) = (0., 0.5);
        for f in shown {
            passed += area(f) * PLACES as f64 / whole.max(1e-300);
            while next < passed {
                let [mut x, mut y] = super::shape::spread(next as u32);
                if x + y > 1. {
                    (x, y) = (1. - x, 1. - y);
                }
                places.push((f, [1. - x - y, x, y]));
                next += 1.;
            }
        }
        let found = parallel::pixels(
            places.len(),
            |_| true,
            |i| looker.find(places[i].0, places[i].1),
        )
        .unwrap_or_default();
        let (mut top, mut bottom) = (0_f32, 0_f32);
        let mut lost: BTreeMap<u32, (usize, usize, [f64; 2])> = BTreeMap::new();
        for ((f, w), found) in places.iter().zip(&found) {
            let entry = lost.entry(light.faces[*f].object).or_default();
            entry.0 += 1;
            if found.missed {
                entry.1 += 1;
                let uv = self.uv(*f);
                for a in 0..2 {
                    let at: f32 = (0..3).map(|k| uv[k][a] * w[k]).sum();
                    entry.2[a] += f64::from(at);
                }
            } else {
                top = top.max(found.rise);
                bottom = bottom.min(found.rise);
            }
        }
        let fact = format!(
            "The high poly has {} triangles and lies up to {} above and {} below this model. model_ao, model_edges, model_map, model_color and the generators that use them read its shape; model_detail and model_relief give its normal map and height.",
            dense.faces.len(),
            meters(top.max(0.)),
            meters(-bottom.min(0.)),
        );
        let mut problems = Vec::new();
        let short = |mut names: Vec<&str>| {
            let more = names.len().saturating_sub(8);
            names.truncate(8);
            match more {
                0 => names.join(", "),
                n => format!("{} and {n} more", names.join(", ")),
            }
        };
        let name = |o: usize| light.objects[o].name.as_str();
        let away: Vec<_> = (0..light.objects.len())
            .filter(|o| links.astray[*o] > 0.2)
            .map(name)
            .collect();
        if !away.is_empty() {
            problems.push(format!(
                "The high poly lies far away from {}. Export both from one scene, with the same place and scale.",
                short(away)
            ));
        }
        if !links.alone.is_empty() {
            let names = links.alone.iter();
            let names = names.map(|d| dense.objects[*d as usize].name.as_str());
            problems.push(format!(
                "Objects of the high poly without a partner of the same name: {}. They are looked at from everywhere, so they can show on neighbors. Name pairs alike, such as Knob_low and Knob_high.",
                short(names.collect())
            ));
        }
        for (object, (all, missed, at)) in lost {
            let share = missed as f64 / all.max(1) as f64;
            if share < 0.005 || missed < 4 || links.astray[object as usize] > 0.2 {
                continue;
            }
            let at = at.map(|x| x / missed as f64);
            let advice = match looker.detail.distance > 0. {
                true => "distance may be too short; 0 finds it by itself",
                false => {
                    "that is fine where parts run into each other, else the high poly has a hole there or is much smaller"
                }
            };
            problems.push(format!(
                "Rays from {:.1}% of {} miss the high poly, around u {:.2}, v {:.2} of the layout, v from the bottom, and take the nearest place instead: {advice}. model_relief(m,missed) shows where.",
                100. * share,
                name(object as usize),
                at[0].rem_euclid(1.),
                (1. - at[1]).rem_euclid(1.),
            ));
        }
        (Some(fact), problems)
    }
}
