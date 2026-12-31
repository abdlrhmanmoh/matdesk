//! A tree of boxes around the triangles, to ask quickly what a ray meets.
use super::{
    four::Four,
    mesh::Mesh,
    vector::{V, sub},
};

struct Branch {
    low: V,
    high: V,
    /// First triangle, or the second child; the first child is the next branch.
    at: u32,
    /// Triangles here, 0 for a fork.
    count: u32,
}

/// The boxes of up to four children side by side, to try all of them at once.
#[derive(Clone, Copy)]
struct Fork {
    /// By axis, then by child.
    low: [[f32; 4]; 3],
    high: [[f32; 4]; 3],
    /// The leaf with `LEAF_BIT`, or the fork there.
    at: [u32; 4],
    children: u32,
}

/// Up to four triangles: a corner and the two sides that leave it, by axis, then by triangle.
/// Places without one hold a triangle of no size, which nothing meets.
type Leaf = [[[f32; 4]; 3]; 3];

pub(crate) struct Tree {
    forks: Vec<Fork>,
    whole: Branch,
    leaves: Vec<Leaf>,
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
        let mut leaves = Vec::new();
        for branch in branches.iter_mut().filter(|b| b.count > 0) {
            let mut leaf: Leaf = Default::default();
            let start = branch.at as usize;
            for (k, f) in order[start..start + branch.count as usize]
                .iter()
                .enumerate()
            {
                let [a, b, c] = mesh.corners(*f as usize);
                for (part, v) in leaf.iter_mut().zip([a, sub(b, a), sub(c, a)]) {
                    for (part, x) in part.iter_mut().zip(v) {
                        part[k] = x;
                    }
                }
            }
            branch.at = leaves.len() as u32;
            leaves.push(leaf);
        }
        let forks = widen(&branches);
        let whole = branches.swap_remove(0);
        Self {
            forks,
            whole,
            leaves,
        }
    }
    /// Distance to the nearest triangle within `far`, from either side. With `any`, some
    /// triangle will do.
    pub fn hit(&self, from: V, way: V, far: f32, any: bool) -> Option<f32> {
        let ray = Ray {
            from: from.map(Four::all),
            way: way.map(Four::all),
            over: way.map(|x| Four::all(1. / x)),
        };
        let whole = Fork::of(&[&self.whole]);
        if whole.enter(&ray, far).1 & 1 == 0 {
            return None;
        }
        let mut found = None;
        let mut far = far;
        // What is left to look at, with the distance where it begins: three places for each
        // level of the deepest tree. Leaves have the highest bit.
        let mut open = [(0_f32, 0_u32); 192];
        open[0].1 = if self.whole.count > 0 { LEAF_BIT } else { 0 };
        let mut left = 1;
        while left > 0 {
            left -= 1;
            let (near, at) = open[left];
            if near > far * SLACK {
                continue;
            }
            if at & LEAF_BIT != 0 {
                let (t, met) = meet(&self.leaves[(at & !LEAF_BIT) as usize], &ray);
                for (k, t) in t.into_iter().enumerate() {
                    if met >> k & 1 == 1 && t < far {
                        if any {
                            return Some(t);
                        }
                        far = t;
                        found = Some(t);
                    }
                }
                continue;
            }
            let fork = &self.forks[at as usize];
            let (near, mut into) = fork.enter(&ray, far);
            let first = left;
            while into != 0 {
                let k = into.trailing_zeros() as usize;
                into &= into - 1;
                if left < open.len() {
                    // The nearest one last, because the last one is next.
                    let mut i = left;
                    while i > first && open[i - 1].0 < near[k] {
                        open[i] = open[i - 1];
                        i -= 1;
                    }
                    open[i] = (near[k], fork.at[k]);
                    left += 1;
                }
            }
        }
        found
    }
}

const LEAF_BIT: u32 = 1 << 31;
/// Room for rounding where a ray enters and leaves a box.
const SLACK: f32 = 1.000_001;

/// Take the children of children up to four at a time.
fn widen(branches: &[Branch]) -> Vec<Fork> {
    let mut forks = Vec::new();
    if branches[0].count > 0 {
        return forks;
    }
    // The branch behind each fork, and which place of which fork waits for its number.
    let mut open = vec![(0, None)];
    while let Some((branch, waits)) = open.pop() {
        let me = forks.len();
        if let Some((fork, place)) = waits {
            let fork: &mut Fork = &mut forks[fork];
            fork.at[place] = me as u32;
        }
        let children = |i: usize| [i + 1, branches[i].at as usize];
        let mut parts = children(branch).to_vec();
        while parts.len() < 4 {
            let size = |i: usize| {
                let Branch { low, high, .. } = branches[i];
                Bounds { low, high }.area()
            };
            let largest = (0..parts.len())
                .filter(|k| branches[parts[*k]].count == 0)
                .max_by(|a, b| size(parts[*a]).total_cmp(&size(parts[*b])));
            let Some(k) = largest else { break };
            let [one, two] = children(parts[k]);
            parts[k] = one;
            parts.insert(k + 1, two);
        }
        let list: Vec<&Branch> = parts.iter().map(|i| &branches[*i]).collect();
        forks.push(Fork::of(&list));
        for (k, i) in parts.iter().enumerate() {
            if branches[*i].count == 0 {
                open.push((*i, Some((me, k))));
            }
        }
    }
    // The first one popped is the root, so it is number 0.
    forks
}

impl Fork {
    #[inline(always)]
    fn of(list: &[&Branch]) -> Self {
        let mut fork = Self {
            low: [[f32::MAX; 4]; 3],
            high: [[f32::MIN; 4]; 3],
            at: [0; 4],
            children: list.len() as u32,
        };
        for (k, branch) in list.iter().enumerate() {
            for a in 0..3 {
                fork.low[a][k] = branch.low[a];
                fork.high[a][k] = branch.high[a];
            }
            fork.at[k] = branch.at | if branch.count > 0 { LEAF_BIT } else { 0 };
        }
        fork
    }
    /// Where a ray enters each box, and one bit for each that it meets.
    #[inline(always)]
    fn enter(&self, ray: &Ray, far: f32) -> ([f32; 4], u32) {
        let (mut near, mut end) = (Four::all(0.), Four::all(far));
        for a in 0..3 {
            let s = (Four::of(self.low[a]) - ray.from[a]) * ray.over[a];
            let t = (Four::of(self.high[a]) - ray.from[a]) * ray.over[a];
            // Nothing times infinity, on the plane of a side, takes no part.
            let (s, t) = (s.or(t), t.or(s));
            near = s.low(t).high(near);
            end = s.high(t).low(end);
        }
        let used = (1 << self.children) - 1;
        (near.list(), near.within(end * Four::all(SLACK)) & used)
    }
}

struct Ray {
    from: [Four; 3],
    way: [Four; 3],
    /// One divided by the way.
    over: [Four; 3],
}

type W = [Four; 3];
#[inline(always)]
fn dot4(a: W, b: W) -> Four {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline(always)]
fn cross4([x, y, z]: W, [a, b, c]: W) -> W {
    [y * c - z * b, z * a - x * c, x * b - y * a]
}

/// Möller and Trumbore, 1997. Distances and one bit for each triangle that the ray meets.
#[inline(always)]
fn meet(leaf: &Leaf, ray: &Ray) -> ([f32; 4], u32) {
    let [a, ab, ac] = leaf.map(|v| v.map(Four::of));
    let (zero, one) = (Four::all(0.), Four::all(1.));
    let p = cross4(ray.way, ac);
    // A zero here makes `u` infinite or no number, which is outside.
    let det = dot4(ab, p);
    let s = [ray.from[0] - a[0], ray.from[1] - a[1], ray.from[2] - a[2]];
    let u = dot4(s, p) / det;
    let met = zero.within(u) & u.within(one);
    if met == 0 {
        return ([0.; 4], 0);
    }
    let q = cross4(s, ab);
    let v = dot4(ray.way, q) / det;
    let t = dot4(ac, q) / det;
    let met = met & zero.within(v) & (u + v).within(one) & zero.below(t);
    (t.list(), met)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::random;

    #[test]
    fn the_tree_finds_what_trying_every_triangle_finds() {
        let mesh = Mesh::block();
        let tree = Tree::new(&mesh);
        assert!(tree.forks.len() > 4);
        let number = |i: u64| 2. * random(5, i) - 1.;
        let mut met = 0;
        for i in 0..4000 {
            let from = [0, 1, 2].map(|a| number(6 * i + a));
            let mut way = [3, 4, 5].map(|a| number(6 * i + a));
            // Along an axis some sides of boxes are never crossed.
            if i % 5 == 0 {
                way[(i % 3) as usize] = 0.;
            }
            let ray = Ray {
                from: from.map(Four::all),
                way: way.map(Four::all),
                over: way.map(|x| Four::all(1. / x)),
            };
            let mut nearest: Option<f32> = None;
            for leaf in &tree.leaves {
                let (t, bits) = meet(leaf, &ray);
                for (k, t) in t.into_iter().enumerate() {
                    if bits >> k & 1 == 1 && t < 3. && nearest.is_none_or(|n| t < n) {
                        nearest = Some(t);
                    }
                }
            }
            met += usize::from(nearest.is_some());
            assert_eq!(tree.hit(from, way, 3., false), nearest, "{from:?} {way:?}");
            assert_eq!(tree.hit(from, way, 3., true).is_some(), nearest.is_some());
        }
        assert!((500..3500).contains(&met), "{met}");
    }
}
