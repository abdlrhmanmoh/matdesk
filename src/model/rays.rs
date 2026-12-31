//! A tree of boxes around the triangles, to ask quickly what a ray meets.
use super::{
    mesh::Mesh,
    vector::{V, cross, dot, sub},
};

struct Branch {
    low: V,
    high: V,
    /// First triangle, or the second child; the first child is the next branch.
    at: u32,
    /// Triangles here, 0 for a fork.
    count: u32,
}

pub(crate) struct Tree {
    branches: Vec<Branch>,
    /// A corner and the two sides that leave it.
    faces: Vec<[V; 3]>,
}

const LEAF: usize = 4;
const BINS: usize = 12;

#[derive(Clone, Copy)]
struct Bounds {
    low: V,
    high: V,
}
impl Bounds {
    const NONE: Self = Self {
        low: [f32::MAX; 3],
        high: [f32::MIN; 3],
    };
    fn with(&mut self, other: &Self) {
        for a in 0..3 {
            self.low[a] = self.low[a].min(other.low[a]);
            self.high[a] = self.high[a].max(other.high[a]);
        }
    }
    fn area(&self) -> f32 {
        let [x, y, z] = sub(self.high, self.low).map(|x| x.max(0.));
        x * y + y * z + z * x
    }
}

impl Tree {
    pub fn new(mesh: &Mesh) -> Self {
        let boxes: Vec<Bounds> = (0..mesh.faces.len())
            .map(|f| {
                let mut bounds = Bounds::NONE;
                for p in mesh.corners(f) {
                    bounds.with(&Bounds { low: p, high: p });
                }
                bounds
            })
            .collect();
        let middle = |f: u32, a: usize| {
            let b = &boxes[f as usize];
            0.5 * (b.low[a] + b.high[a])
        };
        let mut order: Vec<u32> = (0..boxes.len() as u32).collect();
        let mut branches: Vec<Branch> = Vec::with_capacity(boxes.len());
        // Range of triangles, the fork that waits for this as its second child, and depth.
        let mut open = vec![(0, order.len(), None::<usize>, 0)];
        while let Some((start, end, fork, depth)) = open.pop() {
            let me = branches.len();
            if let Some(fork) = fork {
                branches[fork].at = me as u32;
            }
            let (mut all, mut centers) = (Bounds::NONE, Bounds::NONE);
            for &f in &order[start..end] {
                all.with(&boxes[f as usize]);
                let p = std::array::from_fn(|a| middle(f, a));
                centers.with(&Bounds { low: p, high: p });
            }
            let count = end - start;
            let leaf = Branch {
                low: all.low,
                high: all.high,
                at: start as u32,
                count: count as u32,
            };
            let spans = sub(centers.high, centers.low);
            let axis = (0..3)
                .max_by(|a, b| spans[*a].total_cmp(&spans[*b]))
                .unwrap();
            if count <= LEAF {
                branches.push(leaf);
                continue;
            }
            let bin = |f: u32| {
                let share = (middle(f, axis) - centers.low[axis]) / spans[axis];
                ((share * BINS as f32) as usize).min(BINS - 1)
            };
            let mut cut = None;
            // Lopsided trees would grow deeper than a ray can remember.
            if spans[axis] > 0. && depth < 36 {
                let mut bins = [(Bounds::NONE, 0usize); BINS];
                for &f in &order[start..end] {
                    let bin = &mut bins[bin(f)];
                    bin.0.with(&boxes[f as usize]);
                    bin.1 += 1;
                }
                let mut best = f32::MAX;
                for k in 1..BINS {
                    let side = |part: &[(Bounds, usize)]| {
                        let mut sum = (Bounds::NONE, 0);
                        for (b, n) in part {
                            sum.0.with(b);
                            sum.1 += n;
                        }
                        (sum.0.area() * sum.1 as f32, sum.1)
                    };
                    let (left, right) = (side(&bins[..k]), side(&bins[k..]));
                    if left.1 > 0 && right.1 > 0 && left.0 + right.0 < best {
                        best = left.0 + right.0;
                        cut = Some((k, left.1));
                    }
                }
            }
            let half = match cut {
                Some((k, left)) => {
                    order[start..end].sort_by_key(|f| bin(*f) >= k);
                    start + left
                }
                // All in one place: any halves will do.
                None => start + count / 2,
            };
            branches.push(Branch { count: 0, ..leaf });
            open.push((half, end, Some(me), depth + 1));
            open.push((start, half, None, depth + 1));
        }
        let faces = order
            .iter()
            .map(|f| {
                let [a, b, c] = mesh.corners(*f as usize);
                [a, sub(b, a), sub(c, a)]
            })
            .collect();
        Self { branches, faces }
    }
    /// Distance to the nearest triangle within `far`, from either side. With `any`, some
    /// triangle will do.
    pub fn hit(&self, from: V, way: V, far: f32, any: bool) -> Option<f32> {
        let over = way.map(|x| 1. / x);
        let enter = |b: &Branch, far: f32| {
            let (mut near, mut end) = (0_f32, far);
            for a in 0..3 {
                let s = (b.low[a] - from[a]) * over[a];
                let t = (b.high[a] - from[a]) * over[a];
                near = near.max(s.min(t));
                end = end.min(s.max(t));
            }
            (near <= end * 1.000_001).then_some(near)
        };
        let mut found = None;
        let mut far = far;
        let mut open = [0u32; 64];
        let mut left = 1;
        enter(&self.branches[0], far)?;
        while left > 0 {
            left -= 1;
            let mut i = open[left] as usize;
            loop {
                let branch = &self.branches[i];
                if branch.count > 0 {
                    let start = branch.at as usize;
                    for face in &self.faces[start..start + branch.count as usize] {
                        if let Some(t) = meet(face, from, way)
                            && t < far
                        {
                            if any {
                                return Some(t);
                            }
                            far = t;
                            found = Some(t);
                        }
                    }
                    break;
                }
                let (one, two) = (i + 1, branch.at as usize);
                match (
                    enter(&self.branches[one], far),
                    enter(&self.branches[two], far),
                ) {
                    (Some(a), Some(b)) => {
                        let (near, later) = if a <= b { (one, two) } else { (two, one) };
                        if left < open.len() {
                            open[left] = later as u32;
                            left += 1;
                        }
                        i = near;
                    }
                    (Some(_), None) => i = one,
                    (None, Some(_)) => i = two,
                    (None, None) => break,
                }
            }
        }
        found
    }
}

/// Möller and Trumbore, 1997.
fn meet([a, ab, ac]: &[V; 3], from: V, way: V) -> Option<f32> {
    let p = cross(way, *ac);
    let det = dot(*ab, p);
    if det == 0. {
        return None;
    }
    let s = sub(from, *a);
    let u = dot(s, p) / det;
    if !(0. ..=1.).contains(&u) {
        return None;
    }
    let q = cross(s, *ab);
    let v = dot(way, q) / det;
    if v < 0. || u + v > 1. {
        return None;
    }
    let t = dot(*ac, q) / det;
    (t > 0.).then_some(t)
}
