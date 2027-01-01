//! Connected foreground components and an identity that survives a change of resolution.
use crate::{
    Error, Field, Node, RgbField, Run, StampFilter,
    field::{Filter, random},
    pbr::Value,
    stone::neighbors,
};
use std::{cmp::Reverse, collections::HashMap};

/// Center grid per axis.
const GRID: u64 = 64;
/// Irrational offset, so that centers on simple fractions of a tile avoid cell edges.
const PHASE: f64 = 0.381_966;

/// One value of a field for each region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionStatistic {
    Mean,
    Min,
    Max,
    /// What the field shows at the middle of the region.
    Middle,
}

/// A number of each region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionNumber {
    /// Middle of its area, as a share of the tile.
    X,
    Y,
    /// Sides of its box, as shares of the tile.
    Width,
    Height,
    /// 1, 2, 3... from the top left down.
    Index,
    /// The same from 0 to 1.
    Order,
}

/// Direction of the ramp across each region.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RegionSteer {
    pub degrees: f32,
    /// Each region turns within a range of this many degrees.
    pub random: f32,
    /// Turn where the map is 1.
    pub map_degrees: f32,
    /// The same rise per distance everywhere, instead of 0 to 1 across every region.
    pub even: bool,
    pub seed: u64,
}

/// Spread of random colors around one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RegionColors {
    /// Share of the color circle.
    pub hue: f32,
    pub saturation: f32,
    pub brightness: f32,
    pub seed: u64,
}

/// What the pattern of a region is sized by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionLay {
    /// Stretched to the box.
    Box,
    /// In its own proportions, as wide as the longer side of the box.
    Cover,
    /// At the size it has on the tile.
    Tile,
}

/// How patterns are laid on regions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RegionFit {
    pub filter: StampFilter,
    pub fit: RegionLay,
    pub random_turn: f32,
    pub random_scale: f32,
    pub random_shift: f32,
    /// Mirror half of the regions left to right, and top to bottom.
    pub flip: [bool; 2],
    /// Up to this share of the brightness is taken away.
    pub vary: f32,
    pub seed: u64,
}

impl RegionFit {
    pub(crate) const PLAIN: Self = Self {
        filter: StampFilter::Bilinear,
        fit: RegionLay::Box,
        random_turn: 0.,
        random_scale: 0.,
        random_shift: 0.,
        flip: [false; 2],
        vary: 0.,
        seed: 0,
    };
}

/// Labeled areas of a tile: four-connected components of a mask, or visible stamps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Regions {
    dims: [u32; 2],
    labels: Vec<u32>,
    keys: Vec<u64>,
    /// Whether texels that touch at a corner only are neighbors.
    diagonal: bool,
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
        Self {
            dims,
            labels,
            keys,
            diagonal: false,
        }
    }

    /// One region for each whole number from 0 on. The number is the identity, so neither
    /// the size of the picture nor a neighbor changes what a region gets by chance.
    pub(crate) fn by_number(ids: &Field) -> Result<Self, Error> {
        // A field holds every whole number up to here.
        const MOST: f32 = 16_777_216.;
        let pixels = ids.pixels();
        let mut labels = Vec::with_capacity(pixels.len());
        for id in pixels.iter() {
            let id = id.round();
            if id > MOST {
                return Err(Error::InvalidParameter(
                    "id_regions takes whole numbers up to 16777216",
                ));
            }
            labels.push(if id < 0. { 0 } else { id as u32 + 1 });
        }
        Ok(Self::label(ids.dimensions(), labels, |label| {
            u64::from(label - 1)
        }))
    }

    pub(crate) fn fill(mask: &Field, diagonal: bool) -> Result<Self, Error> {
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
                let steps = neighbors(i, w, a.len()).into_iter().zip(next);
                let corners = steps.clone().skip(2).flat_map(|(j, [_, ty])| {
                    let [left, right, ..] = neighbors(j, w, a.len());
                    [
                        (left, [tx - i32::from(x == 0), ty]),
                        (right, [tx + i32::from(x + 1 == w), ty]),
                    ]
                });
                for (j, tile) in steps.chain(corners.take(if diagonal { 4 } else { 0 })) {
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
        Ok(Self {
            dims,
            labels,
            keys,
            diagonal,
        })
    }
}

/// A field from one or three channels per texel.
fn color([w, h]: [u32; 2], out: Vec<[f32; 3]>) -> Result<Value, Error> {
    Ok(Value::Color(RgbField::generate(w, h, |i| out[i])?))
}

pub(crate) fn evaluate(node: &Node, run: &Run) -> Result<Value, Error> {
    let region = |key: &str| run.region(key).unwrap();
    let gray = |key: &str| run.get(key).unwrap();
    let map = |key: &Option<String>| key.as_deref().map(gray);
    let field = match node {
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
        } => {
            let regions = region(input);
            match (run.get(source), mode) {
                (Some(field), RegionStatistic::Middle) => {
                    regions.gray(regions.middles(|u, v| Ok([field.sample(u, v)?]))?)
                }
                (Some(field), _) => regions.stat(field, *mode),
                (None, _) => {
                    let picture = run.color(source).unwrap();
                    let out = if *mode == RegionStatistic::Middle {
                        regions.middles(|u, v| picture.sample(u, v))?
                    } else {
                        let pixels = picture.pixels();
                        regions.mean_color(|i| pixels[i])?
                    };
                    return color(regions.dims, out);
                }
            }
        }
        Node::RegionGradient { input, degrees } => {
            let regions = region(input);
            if regions.diagonal {
                let steer = RegionSteer {
                    degrees: *degrees,
                    random: 0.,
                    map_degrees: 0.,
                    even: false,
                    seed: 0,
                };
                regions.tilt(&steer, None, None)
            } else {
                regions.gradient(*degrees)
            }
        }
        Node::RegionMap { input, pattern, .. } => {
            let regions = region(input);
            match run.get(pattern) {
                Some(field) if !regions.diagonal => regions.map(field, node.filter()),
                Some(field) => {
                    let read = |_, u, v| Ok([field.sample_with(u, v, node.filter())?]);
                    let sources = [(field.pixels(), None)];
                    regions.gray(regions.fit(
                        &RegionFit::PLAIN,
                        [None; 6],
                        &sources,
                        read,
                        |x| [x],
                    )?)
                }
                None => {
                    let picture = run.color(pattern).unwrap();
                    let read = |_, u, v| picture.sample_with(u, v, node.filter());
                    let sources = [(picture.pixels(), None)];
                    let out = regions.fit(&RegionFit::PLAIN, [None; 6], &sources, read, |c| c)?;
                    return color(regions.dims, out);
                }
            }
        }
        Node::RegionTilt {
            input,
            map: turn,
            slope,
            steer,
        } => region(input).tilt(steer, map(turn), map(slope)),
        Node::RegionValue { input, what } => region(input).number(*what),
        Node::RegionColor {
            input,
            color: base,
            plan,
        } => {
            let regions = region(input);
            let base = base.as_ref().map(|key| run.color(key).unwrap().pixels());
            let clay = BASE.map(crate::srgb_byte);
            let base = |i: usize| base.as_ref().map_or(clay, |p| p[i]);
            return color(regions.dims, regions.colors(plan, base)?);
        }
        Node::RegionLaid {
            input,
            patterns,
            maps,
            plan,
        } => {
            let regions = region(input);
            let maps = std::array::from_fn(|i| map(&maps[i]));
            let filter = match plan.filter {
                StampFilter::Nearest => Filter::Nearest,
                StampFilter::Bicubic => Filter::Bicubic,
                _ => Filter::Bilinear,
            };
            if run.get(&patterns[0]).is_some() {
                let fields: Vec<_> = patterns.iter().map(|p| gray(p)).collect();
                let sources: Vec<_> = fields.iter().map(|f| (f.pixels(), None)).collect();
                let read = |i: usize, u, v| Ok([fields[i].sample_with(u, v, filter)?]);
                regions.gray(regions.fit(plan, maps, &sources, read, |x| [x])?)
            } else {
                let fields: Vec<_> = patterns.iter().map(|p| run.color(p).unwrap()).collect();
                let sources: Vec<_> = fields.iter().map(|f| (f.pixels(), None)).collect();
                let read = |i: usize, u, v| fields[i].sample_with(u, v, filter);
                let out = regions.fit(plan, maps, &sources, read, |c| c)?;
                return color(regions.dims, out);
            }
        }
        _ => unreachable!("not a region operation"),
    };
    field.map(Value::Gray)
}

/// Clay, as good a middle for random colors as any.
const BASE: [u8; 3] = [180, 105, 75];

mod measure;
mod place;

#[cfg(test)]
mod tests;
