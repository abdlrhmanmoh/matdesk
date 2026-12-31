//! Which part of the surface every texel shows, and how the slots share the layout.
use super::{
    Model, Sets,
    mesh::Mesh,
    unwrap::Unwrap,
    vector::{V, mix, unit},
};
use crate::mathlib::Math as _;
use crate::{Error, parallel};
use std::sync::{Arc, Mutex};

/// A place on a triangle. Texels between the pieces of the layout hold the nearest one, so
/// everything read from a model goes on beyond its seams.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Spot {
    /// The highest bit marks texels that no triangle covers.
    face: u32,
    /// Weights of the first two corners.
    at: [f32; 2],
}
const BESIDE: u32 = 1 << 31;
const EMPTY: Spot = Spot {
    face: u32::MAX,
    at: [0.; 2],
};
impl Spot {
    pub fn face(self) -> usize {
        (self.face & !BESIDE) as usize
    }
    pub fn covered(self) -> bool {
        self.face & BESIDE == 0
    }
    pub fn weights(self) -> V {
        [self.at[0], self.at[1], 1. - self.at[0] - self.at[1]]
    }
}

/// Texel centers inside a triangle, given in texels. Neighbors never claim the same one.
/// At most one whole repeat of the layout is visited.
fn cover(corners: [[f64; 2]; 3], dims: [u32; 2], mut each: impl FnMut(i64, i64, [f64; 2])) {
    let [a, b, c] = corners;
    let edge = |p: [f64; 2], q: [f64; 2], x: f64, y: f64| {
        (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0])
    };
    let area = edge(a, b, c[0], c[1]);
    if area == 0. || !area.is_finite() {
        return;
    }
    let sign = area.signum();
    // Of two triangles that share an edge exactly one owns the points on it.
    let owns = |p: [f64; 2], q: [f64; 2]| {
        let (dx, dy) = ((q[0] - p[0]) * sign, (q[1] - p[1]) * sign);
        dy < 0. || dy == 0. && dx > 0.
    };
    let sides = [(b, c), (c, a), (a, b)].map(|(p, q)| (p, q, owns(p, q)));
    let range = |k: usize| {
        let low = a[k].min(b[k]).min(c[k]);
        let high = a[k].max(b[k]).max(c[k]);
        let first = (low - 0.5).ceil() as i64;
        first..=((high - 0.5).floor() as i64).min(first.saturating_add(i64::from(dims[k]) - 1))
    };
    for y in range(1) {
        for x in range(0) {
            let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
            let w = sides.map(|(p, q, own)| (edge(p, q, px, py) * sign, own));
            if w.iter().all(|(w, own)| *w > 0. || *w == 0. && *own) {
                each(x, y, [w[0].0 / area.abs(), w[1].0 / area.abs()]);
            }
        }
    }
}

/// One set of maps.
#[derive(Debug, Clone, PartialEq)]
pub struct Set {
    /// Name of its slot, number of its UV tile, or both; empty when there is one set.
    pub name: String,
    slot: Option<u32>,
    tile: Option<[i32; 2]>,
}

/// Side of the grid that finds overlaps.
pub(super) const GRID: u32 = 512;
/// Slots with less than this of the smaller one in common share a layout.
const APART: f64 = 0.02;

/// How the layout is used.
pub(crate) struct Uses {
    /// By slot: grid cells it covers, and those it covers more than once.
    pub slots: Vec<[usize; 2]>,
    /// Cells that any slot covers.
    pub covered: usize,
    /// Slots that lie over each other.
    pub clash: bool,
    /// UV tiles, if the model is laid out over several.
    pub tiles: Vec<[i32; 2]>,
    /// Tile of each island.
    tile: Vec<[i32; 2]>,
    /// Share of the surface outside 0 to 1, when there are no tiles.
    pub outside: f64,
    /// Share of the surface without usable UVs.
    pub bare: f64,
    /// How often the triangles would fill the layout.
    pub load: f64,
    /// Share of the borders with another piece nearby.
    pub crowded: f64,
}

impl Set {
    /// Its name as a directory that every system takes.
    pub fn folder(&self) -> String {
        let plain = |c: char| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        };
        let name: String = self.name.chars().map(plain).collect();
        let name = name.trim_matches(['.', ' ']);
        if name.is_empty() && !self.name.is_empty() {
            return "set".into();
        }
        match crate::refused(name) {
            Some(_) => format!("{name}_"),
            None => name.into(),
        }
    }
}

impl Uses {
    fn new(mesh: &Mesh, unwrap: &Unwrap, map: usize) -> Self {
        let all: f64 = unwrap.islands.iter().map(|i| i.area).sum();
        const LOOSE: f32 = 1e-3;
        let tile: Vec<[i32; 2]> = unwrap
            .islands
            .iter()
            .map(|i| [0, 1].map(|a| (0.5 * (i.low[a] + i.high[a])).floor() as i32))
            .collect();
        let used = || {
            unwrap
                .islands
                .iter()
                .zip(&tile)
                .filter(|(i, _)| i.area > 0.)
        };
        let within = used().all(|(i, t)| {
            // Numbered from 1001: ten to the right, any number up. V runs down here.
            (0..10).contains(&t[0])
                && (-99..=0).contains(&t[1])
                && (0..2).all(|a| {
                    i.low[a] >= t[a] as f32 - LOOSE && i.high[a] <= t[a] as f32 + 1. + LOOSE
                })
        });
        let mut tiles: Vec<[i32; 2]> = used().map(|(_, t)| *t).collect();
        tiles.sort_unstable_by_key(|[u, v]| (std::cmp::Reverse(*v), *u));
        tiles.dedup();
        if !within {
            tiles.clear();
        }
        let several = tiles.len() > 1;
        let out = |(i, _): &(&super::unwrap::Island, _)| {
            (0..2).any(|a| i.low[a] < -LOOSE || i.high[a] > 1. + LOOSE)
        };
        let outside: f64 = used().filter(out).map(|(i, _)| i.area).sum();
        let whole: f64 = (0..mesh.faces.len())
            .filter(|f| unwrap.slopes[*f].is_none())
            .map(|f| {
                let [a, b, c] = mesh.corners(f);
                use super::vector::{cross, length, sub};
                0.5 * f64::from(length(cross(sub(b, a), sub(c, a))))
            })
            .sum();
        let load = unwrap.islands.iter().map(|i| i.share).sum();
        let mut uses = Self {
            slots: vec![[0; 2]; mesh.slots.len()],
            covered: 0,
            clash: false,
            tiles: if several { tiles } else { Vec::new() },
            tile,
            outside: if several {
                0.
            } else {
                outside / all.max(1e-300)
            },
            bare: whole / (all + whole).max(1e-300),
            load,
            crowded: 0.,
        };
        if load > super::MOST_REPEATS {
            return uses;
        }
        let cells = (GRID * GRID) as usize;
        let layers = uses.tiles.len().max(1);
        // By UV tile: the slot of each cell and its island, and which slots meet.
        let mut slots = vec![u32::MAX; cells * layers];
        let mut owner = vec![u32::MAX; cells * layers];
        let mut meet = vec![std::collections::BTreeMap::new(); mesh.slots.len()];
        // Slot after slot, so that one mark per cell tells whether this slot was there.
        let mut last = vec![u32::MAX; cells * layers];
        let mut order: Vec<usize> = (0..mesh.faces.len()).collect();
        order.sort_by_key(|f| mesh.faces[*f].slot);
        for f in order {
            if unwrap.slopes[f].is_none() {
                continue;
            }
            let layer = uses.layer(unwrap.island[f]);
            let slot = mesh.faces[f].slot as usize;
            let uv = mesh.faces[f].corners.map(|c| mesh.uvs[map][c as usize]);
            cover(
                uv.map(|p| p.map(|x| f64::from(x) * f64::from(GRID))),
                [GRID; 2],
                |x, y, _| {
                    let n = i64::from(GRID);
                    let i = (y.rem_euclid(n) * n + x.rem_euclid(n)) as usize + layer * cells;
                    if std::mem::replace(&mut last[i], slot as u32) == slot as u32 {
                        uses.slots[slot][1] += 1;
                        return;
                    }
                    uses.slots[slot][0] += 1;
                    owner[i] = unwrap.island[f];
                    match slots[i] {
                        u32::MAX => slots[i] = slot as u32,
                        // The first slot there stands for all of them.
                        other => *meet[slot].entry(other as usize).or_insert(0usize) += 1,
                    }
                },
            );
        }
        uses.covered = slots.iter().filter(|s| **s != u32::MAX).count();
        uses.clash = meet.iter().enumerate().any(|(a, others)| {
            others.iter().any(|(b, shared)| {
                let smaller = uses.slots[a][0].min(uses.slots[*b][0]);
                *shared as f64 > (APART * smaller as f64).max(4.)
            })
        });
        let (mut border, mut close) = (0usize, 0usize);
        for (i, me) in owner.iter().enumerate().filter(|(_, me)| **me != u32::MAX) {
            let (x, y) = (i % GRID as usize, i % cells / GRID as usize);
            for (at, step) in [(x, 1), (y, GRID as usize)] {
                let free = |k: usize| at + k < GRID as usize;
                if !free(1) || owner[i + step] != u32::MAX {
                    continue;
                }
                border += 1;
                let next = (2..=3).filter(|k| free(*k)).map(|k| owner[i + k * step]);
                close += usize::from({
                    let mut next = next.filter(|o| *o != u32::MAX);
                    next.next().is_some_and(|o| o != *me)
                });
            }
        }
        uses.crowded = close as f64 / border.max(1) as f64;
        uses
    }
    fn layer(&self, island: u32) -> usize {
        let tile = self.tile[island as usize];
        self.tiles.iter().position(|t| *t == tile).unwrap_or(0)
    }
}

/// Name of a UV tile, counted as painting programs do.
fn number([u, v]: [i32; 2]) -> i32 {
    1001 + u - 10 * v
}

impl Model {
    pub(crate) fn uses(&self) -> &Uses {
        let make = || Uses::new(&self.mesh, &self.unwrap, self.map as usize);
        self.unwrap.uses.get_or_init(make)
    }
    /// The sets of maps that the model needs, at least one.
    pub fn sets(&self) -> Vec<Set> {
        let uses = self.uses();
        let split = match self.sets {
            Sets::Auto => uses.clash,
            Sets::One => false,
            Sets::Slots => self.mesh.slots.len() > 1,
        };
        let slots: Vec<Option<u32>> = match split {
            true => (0..self.mesh.slots.len() as u32).map(Some).collect(),
            false => vec![None],
        };
        let tiles: Vec<Option<[i32; 2]>> = match uses.tiles.len() {
            0 => vec![None],
            _ => uses.tiles.iter().copied().map(Some).collect(),
        };
        let mut sets = Vec::new();
        for slot in slots {
            for &tile in &tiles {
                let set = Set {
                    name: String::new(),
                    slot,
                    tile,
                };
                if !(0..self.mesh.faces.len()).any(|f| self.shows(&set, f)) {
                    continue;
                }
                let mut name: Vec<String> = Vec::new();
                name.extend(slot.map(|s| self.mesh.slots[s as usize].clone()));
                name.extend(tile.map(|t| number(t).to_string()));
                sets.push(Set {
                    name: name.join("_"),
                    ..set
                });
            }
        }
        if sets.len() == 1 {
            sets[0].name.clear();
        }
        sets
    }
    /// Whether a triangle belongs to a set of maps.
    pub(crate) fn shows(&self, set: &Set, face: usize) -> bool {
        self.unwrap.slopes[face].is_some()
            && set.slot.is_none_or(|s| self.mesh.faces[face].slot == s)
            && set
                .tile
                .is_none_or(|t| self.uses().tile[self.unwrap.island[face] as usize] == t)
    }
    pub(crate) fn uv(&self, face: usize) -> [[f32; 2]; 3] {
        let map = &self.mesh.uvs[self.map as usize];
        self.mesh.faces[face].corners.map(|c| map[c as usize])
    }
}

/// Maps that an atlas keeps for `Atlas::bends`.
pub(super) const BENDS_KEPT: usize = 2;

/// The surface behind every texel of one set of maps.
pub(crate) struct Atlas {
    pub model: Arc<Model>,
    pub dims: [u32; 2],
    pub spots: Vec<Spot>,
    /// See `Atlas::bends`.
    pub(super) bends: Mutex<Vec<(f32, Arc<Vec<f32>>)>>,
    /// What every texel shows of the dense model, if there is one.
    pub(super) behind: Option<Vec<super::detail::Found>>,
}
impl std::fmt::Debug for Atlas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Atlas({:?})", self.dims)
    }
}

impl Atlas {
    pub fn buffer_bytes(&self) -> usize {
        // With room for what `bends` will keep, so that this never changes.
        let behind = self.behind.as_ref().map_or(0, Vec::capacity);
        self.spots.capacity() * (size_of::<Spot>() + BENDS_KEPT * size_of::<f32>())
            + behind * size_of::<super::detail::Found>()
    }
    pub fn new(model: &Arc<Model>, set: usize, dims: [u32; 2]) -> Result<Self, Error> {
        let [w, h] = dims.map(|n| n as usize);
        let sets = model.sets();
        let set = sets.get(set).or(sets.first());
        let mut spots = Vec::new();
        spots
            .try_reserve_exact(w * h)
            .map_err(|_| Error::InvalidExtent)?;
        spots.resize(w * h, EMPTY);
        let mut any = false;
        for f in 0..model.mesh.faces.len() {
            if !set.is_some_and(|set| model.shows(set, f)) {
                continue;
            }
            let uv = model.uv(f);
            let corners = uv.map(|[u, v]| [f64::from(u) * w as f64, f64::from(v) * h as f64]);
            cover(corners, dims, |x, y, at| {
                let i = y.rem_euclid(h as i64) as usize * w + x.rem_euclid(w as i64) as usize;
                // Where pieces lie over each other the first one counts.
                if spots[i].face == u32::MAX {
                    any = true;
                    spots[i] = Spot {
                        face: f as u32,
                        at: at.map(|x| x as f32),
                    };
                }
            });
        }
        let mut atlas = Self {
            model: Arc::clone(model),
            dims,
            spots,
            bends: Mutex::default(),
            behind: None,
        };
        if !any {
            // Too small a picture for this layout: any place is better than none.
            let shown = |f: &usize| set.is_some_and(|set| model.shows(set, *f));
            let face = (0..model.mesh.faces.len()).find(shown).unwrap_or(0) as u32;
            atlas.spots.fill(Spot {
                face: face | BESIDE,
                at: [1. / 3.; 2],
            });
            atlas.look_behind()?;
            return Ok(atlas);
        }
        atlas.spread()?;
        atlas.look_behind()?;
        Ok(atlas)
    }
    /// Give uncovered texels the nearest place on the surface.
    fn spread(&mut self) -> Result<(), Error> {
        let [w, h] = self.dims.map(|n| n as usize);
        const FAR: u32 = u32::MAX;
        // Nearest covered row in the same column.
        let mut rows = vec![FAR; w * h];
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                rows[i] = match self.spots[i].face {
                    u32::MAX if y > 0 => rows[i - w],
                    u32::MAX => FAR,
                    _ => y as u32,
                };
            }
        }
        for y in (0..h - 1).rev() {
            for x in 0..w {
                let i = y * w + x;
                let below = rows[i + w];
                let gap = |r: u32| (r as usize).abs_diff(y);
                if below != FAR && (rows[i] == FAR || gap(below) < gap(rows[i])) {
                    rows[i] = below;
                }
            }
        }
        let known = self.spots.clone();
        let (model, dims) = (&self.model, self.dims);
        parallel::rows(&mut self.spots, w, 16384, |top, band| {
            // Lower envelope of one parabola per column (Felzenszwalb and Huttenlocher, 2012).
            let mut hills: Vec<(usize, f64)> = Vec::with_capacity(w);
            for (k, line) in band.chunks_exact_mut(w).enumerate() {
                let y = top + k;
                if line.iter().all(|s| s.face != u32::MAX) {
                    continue;
                }
                let rows = &rows[y * w..][..w];
                let high = |x: usize| (rows[x] as f64 - y as f64).m_powi(2) + (x * x) as f64;
                hills.clear();
                for x in (0..w).filter(|x| rows[*x] != FAR) {
                    let mut from = f64::MIN;
                    while let Some(&(last, start)) = hills.last() {
                        from = (high(x) - high(last)) / (2. * (x - last) as f64);
                        if from > start {
                            break;
                        }
                        hills.pop();
                        from = f64::MIN;
                    }
                    hills.push((x, from));
                }
                let mut at = 0;
                for (x, spot) in line.iter_mut().enumerate() {
                    while at + 1 < hills.len() && hills[at + 1].1 <= x as f64 {
                        at += 1;
                    }
                    if spot.face != u32::MAX {
                        continue;
                    }
                    let near = hills[at].0;
                    let row = rows[near] as usize;
                    let step = [x as f64 - near as f64, y as f64 - row as f64];
                    *spot = reach(model, known[row * w + near], step, dims);
                }
            }
            Ok(())
        })
    }
    /// Where the surface lies and how it is shaded there.
    pub fn place(&self, i: usize) -> Place {
        self.model.place(self.spots[i])
    }
}

/// The place on the triangle of `from` that is nearest to the texel `step` further.
fn reach(model: &Model, from: Spot, step: [f64; 2], dims: [u32; 2]) -> Spot {
    let uv = model.uv(from.face());
    let corners = uv.map(|p| [0, 1].map(|a| f64::from(p[a]) * f64::from(dims[a])));
    let w = from.weights().map(f64::from);
    let p: [f64; 2] =
        std::array::from_fn(|a| (0..3).map(|k| w[k] * corners[k][a]).sum::<f64>() + step[a]);
    let mut best = (f64::MAX, from.at);
    for k in 0..3 {
        let (a, b) = (corners[k], corners[(k + 1) % 3]);
        let side = [b[0] - a[0], b[1] - a[1]];
        let long = side[0] * side[0] + side[1] * side[1];
        let t = ((p[0] - a[0]) * side[0] + (p[1] - a[1]) * side[1]) / long.max(1e-300);
        let t = t.clamp(0., 1.);
        let gap = (a[0] + t * side[0] - p[0]).m_powi(2) + (a[1] + t * side[1] - p[1]).m_powi(2);
        if gap < best.0 {
            let mut at = [0.; 3];
            at[k] = 1. - t as f32;
            at[(k + 1) % 3] = t as f32;
            best = (gap, [at[0], at[1]]);
        }
    }
    Spot {
        face: from.face | BESIDE,
        at: best.1,
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Place {
    pub face: usize,
    pub point: V,
    /// Shading normal, as mixed between the corners and with length 1.
    pub mixed: V,
    pub normal: V,
    pub tangent: V,
}

impl Model {
    pub(crate) fn place(&self, spot: Spot) -> Place {
        self.at(spot.face(), spot.weights())
    }
    pub(crate) fn at(&self, face: usize, weights: V) -> Place {
        let corners = self.mesh.faces[face].corners.map(|c| c as usize);
        let mixed = mix(corners.map(|c| self.mesh.normals[c]), weights);
        Place {
            face,
            point: mix(corners.map(|c| self.mesh.points[c]), weights),
            mixed,
            normal: unit(mixed),
            tangent: mix(self.unwrap.tangents[face], weights),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbors_share_no_texel_and_leave_none() {
        // Two triangles of a square whose sides run exactly through texel centers.
        let (a, b, c, d) = ([0.5, 0.5], [6.5, 0.5], [6.5, 4.5], [0.5, 4.5]);
        for faces in [[[a, b, c], [a, c, d]], [[c, b, a], [d, b, a]]] {
            let mut seen = [[0; 8]; 8];
            for face in faces {
                cover(face, [8; 2], |x, y, [p, q]| {
                    seen[y as usize][x as usize] += 1;
                    let r = 1. - p - q;
                    let u = p * face[0][0] + q * face[1][0] + r * face[2][0];
                    assert!((u - x as f64 - 0.5).abs() < 1e-12);
                });
            }
            if faces[0][0] == a {
                assert_eq!(seen.iter().flatten().sum::<i32>(), 24);
                assert!(seen.iter().flatten().all(|n| *n < 2));
            }
        }
    }
}
