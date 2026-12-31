//! What follows from one UV map: pieces of the layout, tangents, scale, and which edges
//! are seams.
use super::{
    mesh::Mesh,
    vector::{V, cross, dot, flat, length, mul, sub, unit},
};
use crate::mathlib::Math as _;
use std::{
    collections::{BTreeMap, HashMap},
    sync::OnceLock,
};

pub(crate) const NONE: u32 = u32::MAX;

/// The surface around a triangle.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Slope {
    /// Way over the surface for one step of U and of V, V counted down.
    pub along: [V; 2],
    /// Upright on the triangle.
    pub normal: V,
    /// Whether the layout has it the right way round, not mirrored.
    pub straight: bool,
}

/// One connected piece of the layout.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Island {
    /// Area on the model, and share of the layout.
    pub area: f64,
    pub share: f64,
    pub low: [f32; 2],
    pub high: [f32; 2],
}
impl Island {
    /// Length on the model of one whole side of the layout, on average.
    pub fn meters(&self) -> f32 {
        (self.area / self.share.max(1e-30)).sqrt() as f32
    }
}

/// A loose piece of the mesh, joined by its edges.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Piece {
    pub middle: V,
    /// Right, up and back; up is its longest direction.
    pub axes: [V; 3],
}

pub(crate) struct Unwrap {
    /// By triangle; `None` has no usable UVs.
    pub slopes: Vec<Option<Slope>>,
    /// Tangent of every corner, as MikkTSpace has it, not mixed yet.
    pub tangents: Vec<[V; 3]>,
    /// Triangle behind each edge (0 to 1, 1 to 2, 2 to 0), and which of its edges that is.
    pub beyond: Vec<[(u32, u8); 3]>,
    /// Whether the layout goes on over that edge too.
    pub joined: Vec<[bool; 3]>,
    pub island: Vec<u32>,
    pub islands: Vec<Island>,
    pub piece: Vec<u32>,
    pub pieces: Vec<Piece>,
    pub uses: OnceLock<super::layout::Uses>,
}

/// Members that belong together.
pub(super) struct Groups(Vec<u32>);
impl Groups {
    pub fn new(n: usize) -> Self {
        Self((0..n as u32).collect())
    }
    pub fn top(&mut self, mut i: u32) -> u32 {
        while self.0[i as usize] != i {
            let up = self.0[self.0[i as usize] as usize];
            self.0[i as usize] = up;
            i = up;
        }
        i
    }
    pub fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.top(a), self.top(b));
        // The lower number stays, so that the order of the file counts.
        self.0[a.max(b) as usize] = a.min(b);
    }
    /// Groups from 0 in the order of their first member.
    fn number(mut self) -> (Vec<u32>, usize) {
        let mut names = BTreeMap::new();
        let mut out = vec![0; self.0.len()];
        for i in 0..out.len() as u32 {
            let top = self.top(i);
            let next = names.len() as u32;
            out[i as usize] = *names.entry(top).or_insert(next);
        }
        (out, names.len())
    }
}

/// The same number for corners with the same bits.
fn weld<K: std::hash::Hash + Eq>(n: usize, key: impl Fn(usize) -> K) -> Vec<u32> {
    let mut found = HashMap::with_capacity(n);
    (0..n)
        .map(|i| {
            let next = found.len() as u32;
            *found.entry(key(i)).or_insert(next)
        })
        .collect()
}
/// Zero has two signs but is one place.
fn bits<const N: usize>(v: [f32; N]) -> [u32; N] {
    v.map(|x| (x + 0.).to_bits())
}

impl Unwrap {
    pub fn new(mesh: &Mesh, map: usize) -> Self {
        let n = mesh.points.len();
        let bare = Vec::new();
        let uvs = mesh.uvs.get(map).unwrap_or(&bare);
        let uv = |c: u32| uvs.get(c as usize).copied().unwrap_or([f32::NAN; 2]);
        let slopes: Vec<_> = (0..mesh.faces.len())
            .map(|f| slope(mesh.corners(f), mesh.faces[f].corners.map(uv)))
            .collect();

        let place = weld(n, |i| bits(mesh.points[i]));
        let laid = weld(n, |i| (place[i], bits(uv(i as u32))));
        let mut beyond = vec![[(NONE, 0); 3]; mesh.faces.len()];
        let mut joined = vec![[false; 3]; mesh.faces.len()];
        let mut edges: HashMap<(u32, u32, u32), (u32, u8)> = HashMap::new();
        let mut sheets = Groups::new(mesh.faces.len());
        let mut pieces = Groups::new(mesh.faces.len());
        for (f, face) in mesh.faces.iter().enumerate() {
            for e in 0..3 {
                let (a, b) = (face.corners[e] as usize, face.corners[(e + 1) % 3] as usize);
                let (p, q) = (place[a], place[b]);
                let key = (face.object, p.min(q), p.max(q));
                let Some((g, o)) = edges.get(&key).copied() else {
                    edges.insert(key, (f as u32, e as u8));
                    continue;
                };
                pieces.join(f as u32, g);
                let (h, i) = (g as usize, o as usize);
                // An edge has two sides. Further ones, where walls meet, stay open.
                if beyond[h][i].0 != NONE {
                    continue;
                }
                beyond[f][e] = (g, o);
                beyond[h][i] = (f as u32, e as u8);
                let other = mesh.faces[h].corners;
                let (c, d) = (other[i] as usize, other[(i + 1) % 3] as usize);
                let same = [laid[a], laid[b]] == [laid[d], laid[c]]
                    || [laid[a], laid[b]] == [laid[c], laid[d]];
                if same && slopes[f].is_some() && slopes[h].is_some() {
                    joined[f][e] = true;
                    joined[h][i] = true;
                    sheets.join(f as u32, g);
                }
            }
        }
        let (island, count) = sheets.number();
        let mut islands = vec![
            Island {
                low: [f32::MAX; 2],
                high: [f32::MIN; 2],
                ..Island::default()
            };
            count
        ];
        for (f, slope) in slopes.iter().enumerate() {
            let Some(slope) = slope else { continue };
            let area = area(mesh.corners(f));
            let island = &mut islands[island[f] as usize];
            island.area += area;
            let [u, v] = slope.along;
            island.share += area / f64::from(length(cross(u, v)));
            for [u, v] in mesh.faces[f].corners.map(uv) {
                island.low = [island.low[0].min(u), island.low[1].min(v)];
                island.high = [island.high[0].max(u), island.high[1].max(v)];
            }
        }
        let (piece, count) = pieces.number();
        let pieces = frames(mesh, &piece, count);
        let tangents = tangents(mesh, &slopes, &laid);
        Self {
            slopes,
            tangents,
            beyond,
            joined,
            island,
            islands,
            piece,
            pieces,
            uses: OnceLock::new(),
        }
    }
}

fn area([a, b, c]: [V; 3]) -> f64 {
    0.5 * f64::from(length(cross(sub(b, a), sub(c, a))))
}

fn slope([a, b, c]: [V; 3], [p, q, r]: [[f32; 2]; 3]) -> Option<Slope> {
    let (ab, ac) = (sub(b, a), sub(c, a));
    let normal = unit(cross(ab, ac));
    let [u1, v1] = [q[0] - p[0], q[1] - p[1]].map(f64::from);
    let [u2, v2] = [r[0] - p[0], r[1] - p[1]].map(f64::from);
    let det = u1 * v2 - u2 * v1;
    // Collapsed or missing UVs take no room, so nothing can be painted there.
    if !det.is_finite() || det.abs() < 1e-14 {
        return None;
    }
    let side = |x: f64, y: f64| -> V {
        std::array::from_fn(|i| ((x * f64::from(ab[i]) + y * f64::from(ac[i])) / det) as f32)
    };
    let along = [side(v2, -v1), side(-u2, u1)];
    let sound = along.iter().flatten().all(|x| x.is_finite());
    sound.then_some(Slope {
        along,
        normal,
        // V runs down, so the right way round turns clockwise.
        straight: det < 0.,
    })
}

/// The tangents that MikkTSpace (Morten S. Mikkelsen, 2011) defines and that renderers
/// rebuild when they read a normal map: corners that share place, normal and UV take the
/// mean of their triangles, weighted by the angle there. Written from its description.
fn tangents(mesh: &Mesh, slopes: &[Option<Slope>], laid: &[u32]) -> Vec<[V; 3]> {
    let shade = weld(mesh.points.len(), |i| (laid[i], bits(mesh.normals[i])));
    let mut sums: HashMap<(u32, bool), [f64; 3]> = HashMap::new();
    for (f, slope) in slopes.iter().enumerate() {
        let Some(slope) = slope else { continue };
        let points = mesh.corners(f);
        for k in 0..3 {
            let c = mesh.faces[f].corners[k] as usize;
            let n = mesh.normals[c];
            let t = unit(flat(slope.along[0], n));
            let side = |other: usize| unit(flat(sub(points[other], points[k]), n));
            let turn = dot(side((k + 1) % 3), side((k + 2) % 3))
                .clamp(-1., 1.)
                .m_acos();
            let sum = sums.entry((shade[c], slope.straight)).or_default();
            for a in 0..3 {
                sum[a] += f64::from(turn * t[a]);
            }
        }
    }
    let read = |f: usize, k: usize| {
        let Some(slope) = &slopes[f] else {
            return [0.; 3];
        };
        let c = mesh.faces[f].corners[k] as usize;
        let sum = sums[&(shade[c], slope.straight)].map(|x| x as f32);
        if dot(sum, sum) > 1e-12 {
            return unit(sum);
        }
        unit(flat(slope.along[0], mesh.normals[c]))
    };
    (0..slopes.len())
        .map(|f| std::array::from_fn(|k| read(f, k)))
        .collect()
}

/// Middle and directions of every loose piece.
fn frames(mesh: &Mesh, piece: &[u32], count: usize) -> Vec<Piece> {
    let mut weight = vec![0_f64; count];
    let mut middle = vec![[0_f64; 3]; count];
    let mut object = vec![0; count];
    let wide = |v: V| v.map(f64::from);
    for (f, &p) in piece.iter().enumerate() {
        let p = p as usize;
        let points = mesh.corners(f);
        let area = area(points);
        weight[p] += area;
        object[p] = mesh.faces[f].object as usize;
        for a in 0..3 {
            middle[p][a] += area * points.iter().map(|q| f64::from(q[a])).sum::<f64>() / 3.;
        }
    }
    for (m, w) in middle.iter_mut().zip(&weight) {
        *m = m.map(|x| x / w.max(1e-300));
    }
    // How far the surface spreads in every direction: exact for triangles.
    let mut spread = vec![[[0_f64; 3]; 3]; count];
    for (f, &p) in piece.iter().enumerate() {
        let p = p as usize;
        let points = mesh.corners(f);
        let area = area(points);
        let points = points.map(|q| {
            let q = wide(q);
            std::array::from_fn::<_, 3, _>(|a| q[a] - middle[p][a])
        });
        let sum: [f64; 3] = std::array::from_fn(|a| points.iter().map(|q| q[a]).sum());
        for a in 0..3 {
            for b in 0..3 {
                let own: f64 = points.iter().map(|q| q[a] * q[b]).sum();
                spread[p][a][b] += area / 12. * (own + sum[a] * sum[b]);
            }
        }
    }
    let longest: Vec<Option<V>> = (0..count)
        .map(|p| {
            let (values, axes) = main_axes(spread[p]);
            // Without a clear long side the axes of the object are better than chance.
            (values[0] > 1.5 * values[1]).then(|| axes.map(|x| x as f32))
        })
        .collect();
    // The widest flat side, looking across the long direction, faces back.
    let mut sides: Vec<HashMap<[i32; 3], (f64, V)>> = vec![HashMap::new(); count];
    for (f, &p) in piece.iter().enumerate() {
        let Some(up) = longest[p as usize] else {
            continue;
        };
        let [a, b, c] = mesh.corners(f);
        let n = unit(cross(sub(b, a), sub(c, a)));
        if dot(n, up).abs() < 0.5 {
            let n = unit(flat(n, up));
            // Both sides of a board count together.
            let n = if n[0] + 1.1 * n[1] + 1.3 * n[2] < 0. {
                mul(n, -1.)
            } else {
                n
            };
            let entry = sides[p as usize]
                .entry(n.map(|x| (x * 12.).round() as i32))
                .or_insert((0., n));
            entry.0 += area([a, b, c]);
        }
    }
    (0..count)
        .map(|p| {
            let axes = longest[p].and_then(|up| {
                let widest = sides[p]
                    .iter()
                    .max_by(|a, b| a.1.0.total_cmp(&b.1.0).then(b.0.cmp(a.0)))?;
                let back = widest.1.1;
                Some([cross(up, back), up, back])
            });
            Piece {
                middle: middle[p].map(|x| x as f32),
                axes: axes.unwrap_or(mesh.objects[object[p]].axes),
            }
        })
        .collect()
}

/// Eigenvalues of a symmetric matrix from large to small, and the direction of the first
/// (Jacobi's method).
#[allow(clippy::needless_range_loop)] // Rows and columns of one matrix.
fn main_axes(mut m: [[f64; 3]; 3]) -> ([f64; 3], [f64; 3]) {
    let mut turn = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    for _ in 0..16 {
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if m[p][q].abs() < 1e-300 {
                continue;
            }
            let theta = (m[q][q] - m[p][p]) / (2. * m[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.).sqrt());
            let c = 1. / (t * t + 1.).sqrt();
            let s = t * c;
            for k in 0..3 {
                let (a, b) = (m[k][p], m[k][q]);
                (m[k][p], m[k][q]) = (c * a - s * b, s * a + c * b);
            }
            for k in 0..3 {
                let (a, b) = (m[p][k], m[q][k]);
                (m[p][k], m[q][k]) = (c * a - s * b, s * a + c * b);
            }
            for row in &mut turn {
                let (a, b) = (row[p], row[q]);
                (row[p], row[q]) = (c * a - s * b, s * a + c * b);
            }
        }
    }
    let mut order = [0, 1, 2];
    order.sort_by(|a, b| m[*b][*b].total_cmp(&m[*a][*a]));
    let first = turn.map(|row| row[order[0]]);
    // The same end is up whatever the solver did.
    let sign = if first[1] + 0.9 * first[0] + 0.8 * first[2] < 0. {
        -1.
    } else {
        1.
    };
    (order.map(|i| m[i][i]), first.map(|x| x * sign))
}
