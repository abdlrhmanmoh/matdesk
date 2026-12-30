//! Connected foreground components and an identity that survives a change of resolution.
use crate::{Error, Field, Node, Run, field::random, stone::neighbors};
use std::{cmp::Reverse, collections::HashMap};

/// Center grid per axis.
const GRID: u64 = 64;
/// Irrational offset, so that centers on simple fractions of a tile avoid cell edges.
const PHASE: f64 = 0.381_966;

/// Reduction of a gray field over each connected component.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionStatistic {
    Mean,
    Min,
    Max,
}

/// Labeled areas of a tile: four-connected components of a mask, or visible stamps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Regions {
    dims: [u32; 2],
    labels: Vec<u32>,
    keys: Vec<u64>,
}

impl Regions {
    pub fn dimensions(&self) -> [u32; 2] {
        self.dims
    }
    /// Zero for background, then 1..=count in row-major order of each first texel.
    /// Labels belong to one raster: they shift with resolution and edits.
    pub fn labels(&self) -> &[u32] {
        &self.labels
    }
    pub fn count(&self) -> usize {
        self.keys.len()
    }
    /// Gray rendering that tells regions apart; also what gray inputs receive.
    pub fn preview(&self) -> Field {
        self.shade(0).expect("same size as an existing plane")
    }
    /// One random value per region, zero for background.
    pub(crate) fn shade(&self, seed: u64) -> Result<Field, Error> {
        let mut shades = vec![0.];
        shades.extend(self.keys.iter().map(|&key| random(seed, key)));
        let [w, h] = self.dims;
        Field::generate(w, h, |i| shades[self.labels[i] as usize])
    }
    pub(crate) fn buffer_bytes(&self) -> usize {
        self.labels.capacity() * size_of::<u32>() + self.keys.capacity() * size_of::<u64>()
    }

    /// Regions from one nonzero number per texel, renumbered by first appearance.
    pub(crate) fn label(dims: [u32; 2], mut labels: Vec<u32>, key: impl Fn(u32) -> u64) -> Self {
        let mut found = HashMap::new();
        let mut keys = Vec::new();
        for label in labels.iter_mut().filter(|l| **l != 0) {
            *label = *found.entry(*label).or_insert_with(|| {
                keys.push(key(*label));
                keys.len() as u32
            });
        }
        Self { dims, labels, keys }
    }

    pub(crate) fn fill(mask: &Field) -> Result<Self, Error> {
        let dims = mask.dimensions();
        let [w, h] = dims.map(|n| n as usize);
        let a = mask.pixels().to_slice();
        if a.len() > u32::MAX as usize {
            return Err(Error::InvalidExtent);
        }
        let mut labels = vec![0; a.len()];
        // Which copy of the tile each texel was reached in, relative to its region's start.
        let mut tiles = vec![[0i32; 2]; a.len()];
        let mut stack = Vec::new();
        let mut found = Vec::new();
        for start in 0..a.len() {
            if labels[start] != 0 || a[start] <= 0.5 {
                continue;
            }
            let label = found.len() as u32 + 1;
            labels[start] = label;
            stack.push(start);
            let (mut area, mut sum, mut wraps) = (0u64, [0i64; 2], [false; 2]);
            while let Some(i) = stack.pop() {
                let (x, y) = (i % w, i / w);
                let [tx, ty] = tiles[i];
                area += 1;
                sum[0] += x as i64 + i64::from(tx) * w as i64;
                sum[1] += y as i64 + i64::from(ty) * h as i64;
                let next = [
                    [tx - i32::from(x == 0), ty],
                    [tx + i32::from(x + 1 == w), ty],
                    [tx, ty - i32::from(y == 0)],
                    [tx, ty + i32::from(y + 1 == h)],
                ];
                for (j, tile) in neighbors(i, w, a.len()).into_iter().zip(next) {
                    if a[j] <= 0.5 {
                        continue;
                    }
                    if labels[j] == 0 {
                        labels[j] = label;
                        tiles[j] = tile;
                        stack.push(j);
                    } else {
                        // Meeting itself in another copy: the region circles this axis.
                        wraps[0] |= tiles[j][0] != tile[0];
                        wraps[1] |= tiles[j][1] != tile[1];
                    }
                }
            }
            let cell = |axis: usize, n: usize| {
                if wraps[axis] {
                    // No center exists along an axis the region circles.
                    return GRID;
                }
                let center = (sum[axis] as f64 / area as f64 + 0.5) / n as f64;
                (center.rem_euclid(1.) * GRID as f64 + PHASE) as u64 % GRID
            };
            found.push((area, cell(1, h) << 16 | cell(0, w)));
        }
        // Regions that share a cell are told apart by size, largest first, so specks
        // appearing at one resolution do not disturb their larger neighbor.
        let mut order: Vec<_> = (0..found.len()).collect();
        order.sort_by_key(|&i| Reverse(found[i].0));
        let mut taken = HashMap::new();
        let mut keys = vec![0; found.len()];
        for i in order {
            let cell = found[i].1;
            let rank = taken.entry(cell).or_insert(0u64);
            keys[i] = *rank << 32 | cell;
            *rank += 1;
        }
        Ok(Self { dims, labels, keys })
    }
}

pub(crate) fn evaluate(node: &Node, run: &Run) -> Result<Field, Error> {
    let region = |key: &str| run.region(key).unwrap();
    let gray = |key: &str| run.get(key).unwrap();
    match node {
        Node::RegionRandom { input, seed } => region(input).shade(*seed),
        Node::ReadStamps {
            layout,
            pieces,
            what,
        } => crate::scatter::read(run.layout(layout), region(pieces), *what),
        Node::RegionArea { input } => region(input).area(),
        Node::RegionStat {
            input,
            source,
            mode,
        } => region(input).stat(gray(source), *mode),
        Node::RegionGradient { input, degrees } => region(input).gradient(*degrees),
        Node::RegionMap { input, pattern, .. } => region(input).map(gray(pattern), node.filter()),
        _ => unreachable!("not a region operation"),
    }
}

mod measure;

#[cfg(test)]
mod tests;
