//! Steps that need only the same texel of their inputs, worked off in blocks that fit the
//! processor's cache. A `Group` runs many such steps in one pass and stores only the
//! results that something outside of it reads. Every value is computed by the same
//! operations in the same order wherever it lands, so grouping never changes a bit.
use crate::mathlib::Math as _;
use crate::{
    BinaryOp, Error, Field, Node, UnaryOp, parallel,
    pbr::{Kind, RgbField, Value, normals},
};
use std::{collections::HashMap, sync::Mutex};

/// Texels per block. A few dozen blocks of this size stay in the second level cache.
const BLOCK: usize = 1024;
/// Spawning workers costs more than serial arithmetic below this size.
const PARALLEL_MIN: usize = 512 * 512;

impl Node {
    /// Whether `Group` computes this node.
    pub(crate) fn pointwise(&self) -> bool {
        match self {
            Self::Gradient
            | Self::Vertical
            | Self::Circle { .. }
            | Self::RoundedBox { .. }
            | Self::Invert(_)
            | Self::Add(..)
            | Self::Subtract(..)
            | Self::Multiply(..)
            | Self::Clamp { .. }
            | Self::Random { .. }
            | Self::Channel { .. }
            | Self::Unary { .. }
            | Self::Binary { .. }
            | Self::Smoothstep { .. }
            | Self::SmoothstepBy { .. }
            | Self::Remap { .. }
            | Self::Quantize { .. }
            | Self::HistogramRange { .. }
            | Self::HistogramCompress { .. }
            | Self::HistogramBand { .. }
            | Self::HistogramSelect { .. }
            | Self::Curve { .. }
            | Self::Grayscale { .. }
            | Self::GradientStops { .. }
            | Self::GradientMap { .. }
            | Self::Blend { .. }
            | Self::BlendMode { .. }
            | Self::Levels { .. }
            | Self::SmoothExtremum { .. }
            | Self::HeightMask { .. }
            | Self::RgbChannels { .. }
            | Self::NormalEncode { .. }
            | Self::NormalDecode { .. }
            | Self::NormalMix { .. }
            | Self::NormalCombine { .. } => true,
            Self::HistogramScan { .. } => true,
            // Without cycles it is one value.
            Self::Wave { cycles, .. } => *cycles != [0, 0],
            _ => false,
        }
    }
}

/// Where a step reads one input.
#[derive(Clone, Copy)]
enum Source {
    /// Result of an earlier step of the group.
    Step(usize),
    /// A map from outside, by its place in `Group::planes`.
    Plane(usize),
}

struct Step<'a> {
    node: &'a Node,
    inputs: Vec<Source>,
    kind: Kind,
}

/// Steps in the order they are computed.
pub(crate) struct Group<'a> {
    dims: [u32; 2],
    origin: [f64; 2],
    steps: Vec<Step<'a>>,
    planes: Vec<&'a Value>,
    /// Which planes are already there, by their address.
    known: HashMap<usize, usize>,
}

/// What a step came to, seen over the whole domain.
#[derive(Clone, Copy)]
pub(crate) enum Look {
    /// Every texel has this value; of colors, the first channel.
    Same(f32),
    Varied,
}

/// Input of a group while it is built.
pub(crate) enum Input<'a> {
    Step(usize),
    Value(&'a Value),
}

fn texels(value: &Value) -> (&[f32], usize) {
    match value {
        Value::Gray(f) => (f.stored(), 1),
        Value::Color(f) | Value::Normal(f) => (f.stored().as_flattened(), 3),
        _ => unreachable!("not a field"),
    }
}
fn channels(kind: Kind) -> usize {
    if kind == Kind::Gray { 1 } else { 3 }
}

impl<'a> Group<'a> {
    pub fn new(dims: [u32; 2], origin: [f64; 2]) -> Self {
        Self {
            dims,
            origin,
            steps: Vec::new(),
            planes: Vec::new(),
            known: HashMap::new(),
        }
    }
    /// Inputs come in the order of `Node::inputs`. Returns the place of the step.
    pub fn push(
        &mut self,
        node: &'a Node,
        kind: Kind,
        inputs: impl Iterator<Item = Input<'a>>,
    ) -> usize {
        let inputs = inputs
            .map(|input| match input {
                Input::Step(i) => Source::Step(i),
                Input::Value(value) => {
                    let next = self.planes.len();
                    let i = *self
                        .known
                        .entry(std::ptr::from_ref(value).addr())
                        .or_insert(next);
                    if i == next {
                        self.planes.push(value);
                    }
                    Source::Plane(i)
                }
            })
            .collect();
        self.steps.push(Step { node, inputs, kind });
        self.steps.len() - 1
    }

    /// Compute every step and store those listed in `keep`, in that order.
    pub fn run(&self, keep: &[usize]) -> Result<(Vec<Value>, Vec<Look>), Error> {
        let [w, h] = self.dims;
        let len = (w as usize)
            .checked_mul(h as usize)
            .filter(|len| *len > 0)
            .ok_or(Error::InvalidExtent)?;
        let plan = Plan::new(self, keep);
        let mut stored = keep
            .iter()
            .map(|&i| {
                let n = channels(self.steps[i].kind);
                Ok(if n == 1 {
                    Store::Gray(parallel::zeros(len)?)
                } else {
                    Store::Triples(parallel::zeros(len)?)
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let workers = if len < PARALLEL_MIN {
            1
        } else {
            parallel::workers()
        };
        // Small enough to balance, large enough that taking one costs nothing.
        let chunk = (len / (8 * workers)).next_multiple_of(BLOCK).max(BLOCK);
        let mut parts: Vec<Vec<&mut [f32]>> = Vec::new();
        parts.resize_with(len.div_ceil(chunk), Vec::new);
        for (data, &i) in stored.iter_mut().zip(keep) {
            let n = channels(self.steps[i].kind);
            for (part, data) in parts.iter_mut().zip(data.floats().chunks_mut(chunk * n)) {
                part.push(data);
            }
        }
        let looks = Mutex::new(vec![None; self.steps.len()]);
        parallel::each(
            parts.into_iter().enumerate(),
            workers,
            || Memory::new(self, &plan, len.min(BLOCK)),
            |memory, (i, mut part)| {
                let end = len.min((i + 1) * chunk);
                for (k, start) in (i * chunk..end).step_by(BLOCK).enumerate() {
                    memory.block(self, &plan, start, BLOCK.min(end - start))?;
                    for (out, &step) in part.iter_mut().zip(keep) {
                        let n = channels(self.steps[step].kind);
                        let from = &memory.slots[plan.slots[step]];
                        let to = &mut out[k * BLOCK * n..];
                        let size = to.len().min(BLOCK * n);
                        to[..size].copy_from_slice(&from[..size]);
                    }
                }
                Ok(())
            },
            |memory| {
                let mut looks = looks.lock().unwrap_or_else(|e| e.into_inner());
                for (all, seen) in looks.iter_mut().zip(memory.looks) {
                    *all = Seen::join(*all, seen);
                }
            },
        )?;
        let values = stored
            .into_iter()
            .zip(keep)
            .map(|(data, &i)| match data {
                Store::Gray(data) => Value::Gray(Field::finished(self.dims, data)),
                Store::Triples(data) => {
                    let field = RgbField::finished(self.dims, data);
                    match self.steps[i].kind {
                        Kind::Normal => Value::Normal(field),
                        _ => Value::Color(field),
                    }
                }
            })
            .collect();
        let looks = looks.into_inner().unwrap_or_else(|e| e.into_inner());
        let look = |seen: Option<Seen>| match seen {
            Some(Seen::Same(v)) => Look::Same(v[0]),
            _ => Look::Varied,
        };
        Ok((values, looks.into_iter().map(look).collect()))
    }
}

enum Store {
    Gray(Vec<f32>),
    Triples(Vec<[f32; 3]>),
}
impl Store {
    fn floats(&mut self) -> &mut [f32] {
        match self {
            Self::Gray(data) => data,
            Self::Triples(data) => data.as_flattened_mut(),
        }
    }
}

#[derive(Clone, Copy)]
enum Seen {
    Same([f32; 3]),
    Varied,
}
impl Seen {
    fn join(a: Option<Self>, b: Option<Self>) -> Option<Self> {
        match (a, b) {
            (None, x) | (x, None) => x,
            (Some(Self::Same(a)), Some(Self::Same(b))) if a == b => Some(Self::Same(a)),
            _ => Some(Self::Varied),
        }
    }
    fn of(data: &[f32], channels: usize) -> Self {
        if channels == 1 {
            let first = data[0];
            if data.iter().all(|x| *x == first) {
                return Self::Same([first; 3]);
            }
        } else {
            let (triples, _) = data.as_chunks::<3>();
            if triples.iter().all(|x| *x == triples[0]) {
                return Self::Same(triples[0]);
            }
        }
        Self::Varied
    }
}

/// Which block of memory each step writes. One is used again after its last reader.
struct Plan {
    slots: Vec<usize>,
    count: usize,
}
impl Plan {
    fn new(group: &Group, keep: &[usize]) -> Self {
        let mut last: Vec<usize> = (0..group.steps.len()).collect();
        for (i, step) in group.steps.iter().enumerate() {
            for input in &step.inputs {
                if let Source::Step(k) = input {
                    last[*k] = i;
                }
            }
        }
        for &i in keep {
            last[i] = usize::MAX;
        }
        let (mut free, mut count) = (Vec::new(), 0);
        let mut slots: Vec<usize> = Vec::with_capacity(group.steps.len());
        for (i, step) in group.steps.iter().enumerate() {
            // Never one of its own inputs: those are read while this is written.
            slots.push(free.pop().unwrap_or_else(|| {
                count += 1;
                count - 1
            }));
            let mut done: Vec<_> = (step.inputs.iter())
                .filter_map(|input| match input {
                    Source::Step(k) if last[*k] == i => Some(slots[*k]),
                    _ => None,
                })
                .collect();
            if last[i] == i {
                done.push(slots[i]);
            }
            done.sort_unstable();
            done.dedup();
            free.extend(done);
        }
        Self { slots, count }
    }
}

/// What one worker writes to.
struct Memory {
    slots: Vec<Vec<f32>>,
    /// Blocks of the maps that hold one value for every texel.
    even: Vec<Vec<f32>>,
    looks: Vec<Option<Seen>>,
}
impl Memory {
    fn new(group: &Group, plan: &Plan, block: usize) -> Self {
        let even = |value: &&Value| {
            let (data, n) = texels(value);
            if data.len() == n {
                data.repeat(block)
            } else {
                Vec::new()
            }
        };
        Self {
            slots: vec![vec![0.; 3 * block]; plan.count],
            even: group.planes.iter().map(even).collect(),
            looks: vec![None; group.steps.len()],
        }
    }
    fn block(&mut self, group: &Group, plan: &Plan, start: usize, n: usize) -> Result<(), Error> {
        for (i, step) in group.steps.iter().enumerate() {
            let mut out = std::mem::take(&mut self.slots[plan.slots[i]]);
            let size = n * channels(step.kind);
            let read = |k: usize| -> &[f32] {
                match step.inputs[k] {
                    Source::Step(k) => {
                        &self.slots[plan.slots[k]][..n * channels(group.steps[k].kind)]
                    }
                    Source::Plane(p) => {
                        let (data, m) = texels(group.planes[p]);
                        if self.even[p].is_empty() {
                            &data[start * m..(start + n) * m]
                        } else {
                            &self.even[p][..n * m]
                        }
                    }
                }
            };
            let place = Place {
                start,
                dims: group.dims,
                origin: group.origin,
            };
            let fine = compute(step, &read, &mut out[..size], place);
            if fine && !matches!(self.looks[i], Some(Seen::Varied)) {
                let seen = Some(Seen::of(&out[..size], channels(step.kind)));
                self.looks[i] = Seen::join(self.looks[i], seen);
            }
            self.slots[plan.slots[i]] = out;
            if !fine {
                return Err(Error::NonFinite);
            }
        }
        Ok(())
    }
}

/// Where a block lies.
#[derive(Clone, Copy)]
struct Place {
    start: usize,
    dims: [u32; 2],
    origin: [f64; 2],
}

/// Fill one block; false when a value is not finite.
fn compute<'b>(
    step: &Step,
    read: &impl Fn(usize) -> &'b [f32],
    out: &mut [f32],
    place: Place,
) -> bool {
    #[cfg(target_arch = "x86_64")]
    if parallel::wide() {
        // SAFETY: `wide` has asked the processor.
        return unsafe { compute_wide(step, read, out, place) };
    }
    kernel(step, read, out, place)
}
/// The same code, translated for processors that work on four doubles at once. Nothing
/// is fused or reordered, so the results are the same.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn compute_wide<'b>(
    step: &Step,
    read: &impl Fn(usize) -> &'b [f32],
    out: &mut [f32],
    place: Place,
) -> bool {
    kernel(step, read, out, place)
}

#[inline(always)]
fn one(a: &[f32], out: &mut [f32], f: impl Fn(f32) -> f32) {
    for (out, a) in out.iter_mut().zip(a) {
        *out = f(*a);
    }
}
#[inline(always)]
fn two(a: &[f32], b: &[f32], out: &mut [f32], f: impl Fn(f32, f32) -> f32) {
    for ((out, a), b) in out.iter_mut().zip(a).zip(b) {
        *out = f(*a, *b);
    }
}
#[inline(always)]
fn three(a: &[f32], b: &[f32], c: &[f32], out: &mut [f32], f: impl Fn(f32, f32, f32) -> f32) {
    for (((out, a), b), c) in out.iter_mut().zip(a).zip(b).zip(c) {
        *out = f(*a, *b, *c);
    }
}
/// `three` for two gray maps or two colors under one gray mask.
#[inline(always)]
fn masked(a: &[f32], b: &[f32], m: &[f32], out: &mut [f32], f: impl Fn(f32, f32, f32) -> f32) {
    if a.len() == m.len() {
        return three(a, b, m, out, f);
    }
    let (out, _) = out.as_chunks_mut::<3>();
    let ((a, _), (b, _)) = (a.as_chunks::<3>(), b.as_chunks::<3>());
    for (((out, a), b), m) in out.iter_mut().zip(a).zip(b).zip(m) {
        for j in 0..3 {
            out[j] = f(a[j], b[j], *m);
        }
    }
}

#[inline(always)]
fn kernel<'b>(
    step: &Step,
    read: &impl Fn(usize) -> &'b [f32],
    out: &mut [f32],
    Place {
        start,
        dims: [w, h],
        origin,
    }: Place,
) -> bool {
    let f = f64::from;
    let center_uv = |i: usize| {
        let i = start + i;
        (
            ((i % w as usize) as f64 + 0.5) / f(w),
            ((i / w as usize) as f64 + 0.5) / f(h),
        )
    };
    match step.node {
        Node::Gradient => {
            for (i, out) in out.iter_mut().enumerate() {
                let x = (start + i) % w as usize;
                *out = (x as f32 + 0.5) / w as f32 + origin[0] as f32;
            }
        }
        Node::Vertical => {
            for (i, out) in out.iter_mut().enumerate() {
                let y = (start + i) / w as usize;
                *out = (y as f32 + 0.5) / h as f32 + origin[1] as f32;
            }
        }
        Node::Wave { cycles, phase } => {
            let [x, y] = cycles.map(f64::from);
            let offset = f64::from(*phase).rem_euclid(1.);
            for (i, out) in out.iter_mut().enumerate() {
                let (u, v) = center_uv(i);
                let turns = x * u + y * v + offset;
                *out = (0.5 - 0.5 * (std::f64::consts::TAU * turns).m_cos()) as f32;
            }
        }
        Node::Circle { center, radius } | Node::RoundedBox { center, radius, .. } => {
            let r = f64::from(*radius);
            let delta =
                |u: f64, c: f32| (crate::turn(u - crate::turn(f64::from(c)) + 0.5) - 0.5).abs();
            for (i, out) in out.iter_mut().enumerate() {
                let (u, v) = center_uv(i);
                let (x, y) = (delta(u, center[0]), delta(v, center[1]));
                *out = if let Node::RoundedBox { size, .. } = step.node {
                    let x = x - f64::from(size[0]) * 0.5 + r;
                    let y = y - f64::from(size[1]) * 0.5 + r;
                    (x.max(0.).m_hypot(y.max(0.)) + x.max(y).min(0.) - r) as f32
                } else {
                    (x.m_hypot(y) - r) as f32
                };
            }
        }
        Node::Invert(_) => one(read(0), out, |a| 1. - a),
        Node::Add(..) => two(read(0), read(1), out, |a, b| a + b),
        Node::Subtract(..) => two(read(0), read(1), out, |a, b| a - b),
        Node::Multiply(..) => two(read(0), read(1), out, |a, b| a * b),
        Node::Clamp { min, max, .. } => {
            let (min, max) = (*min, *max);
            one(read(0), out, |a| a.clamp(min, max));
        }
        Node::Random { seed, .. } => {
            let index = |a: f32| u64::from(a.floor() as i32 as u32);
            two(read(0), read(1), out, |x, y| {
                crate::field::random(*seed, index(x) << 32 | index(y))
            });
        }
        Node::Channel { component, .. } => {
            let k = *component as usize;
            for (out, c) in out.iter_mut().zip(read(0).as_chunks::<3>().0) {
                *out = c[k];
            }
        }
        Node::Unary { op, .. } => {
            let a = read(0);
            match op {
                UnaryOp::Abs => one(a, out, f32::abs),
                UnaryOp::Sqrt => one(a, out, |a| a.max(0.).sqrt()),
                UnaryOp::Fract => one(a, out, |a| {
                    let x = f64::from(a);
                    (x - x.floor()) as f32
                }),
                UnaryOp::Floor => one(a, out, f32::floor),
                UnaryOp::Ceil => one(a, out, f32::ceil),
                UnaryOp::Round => one(a, out, f32::round),
                UnaryOp::Sin => one(a, out, |a| f64::from(a).m_sin() as f32),
                UnaryOp::Cos => one(a, out, |a| f64::from(a).m_cos() as f32),
            }
        }
        Node::Binary { op, .. } => {
            let (a, b) = (read(0), read(1));
            match op {
                BinaryOp::Divide => two(a, b, out, |a, b| {
                    let v = f64::from(a) / f64::from(b);
                    (if b == 0. { 0. } else { v }) as f32
                }),
                BinaryOp::Power => two(a, b, out, |a, b| f64::from(a).m_powf(f64::from(b)) as f32),
                BinaryOp::Min => two(a, b, out, |a, b| f64::from(a).min(f64::from(b)) as f32),
                BinaryOp::Max => two(a, b, out, |a, b| f64::from(a).max(f64::from(b)) as f32),
                BinaryOp::Modulo => two(a, b, out, |a, b| {
                    let (x, y) = (f64::from(a), f64::from(b));
                    let v = x - y * (x / y).floor();
                    (if y == 0. { 0. } else { v }) as f32
                }),
                BinaryOp::Atan2 => two(a, b, out, |a, b| {
                    // Both zeros, whatever their sign, have no direction.
                    let (y, x) = (f64::from(a) + 0., f64::from(b) + 0.);
                    y.m_atan2(x) as f32
                }),
            }
        }
        Node::Smoothstep { low, high, .. } => {
            let (lo, hi) = (f64::from(*low), f64::from(*high));
            if lo == hi {
                one(read(0), out, |a| if f64::from(a) < lo { 0. } else { 1. });
            } else {
                one(read(0), out, |a| {
                    let t = ((f64::from(a) - lo) / (hi - lo)).clamp(0., 1.);
                    (t * t * (3. - 2. * t)) as f32
                });
            }
        }
        Node::SmoothstepBy { .. } => {
            three(read(0), read(1), read(2), out, |a, low, high| {
                let (a, lo, hi) = (f64::from(a), f64::from(low), f64::from(high));
                // Edges that meet or cross leave a step at the lower one.
                if lo >= hi {
                    return if a < lo { 0. } else { 1. };
                }
                let t = ((a - lo) / (hi - lo)).clamp(0., 1.);
                (t * t * (3. - 2. * t)) as f32
            });
        }
        Node::Remap {
            from_min,
            from_max,
            to_min,
            to_max,
            ..
        } => {
            let (f0, f1) = (f64::from(*from_min), f64::from(*from_max));
            let (t0, t1) = (f64::from(*to_min), f64::from(*to_max));
            one(read(0), out, |a| {
                let t = ((f64::from(a) - f0) / (f1 - f0)).clamp(0., 1.);
                (t0 + t * (t1 - t0)) as f32
            });
        }
        Node::Quantize { steps, soft, .. } => {
            let n = f64::from(*steps) - 1.;
            let soft = f64::from(*soft);
            let snap = |x: f64| {
                let x = x.clamp(0., 1.) * n;
                if soft == 0. {
                    return x.round() / n;
                }
                let t = ((x - x.floor() - 0.5) / soft + 0.5).clamp(0., 1.);
                (x.floor() + t * t * (3. - 2. * t)) / n
            };
            if step.kind == Kind::Gray {
                one(read(0), out, |a| snap(f64::from(a)) as f32);
            } else {
                let seen = |x: f32| f64::from(crate::linear_to_srgb(x.clamp(0., 1.)));
                one(
                    read(0),
                    out,
                    |x| crate::srgb_to_linear(snap(seen(x)) as f32),
                );
            }
        }
        Node::HistogramRange { low, high, .. } => {
            let (lo, hi) = (f64::from(*low), f64::from(*high));
            one(read(0), out, |a| {
                ((f64::from(a) - lo) / (hi - lo)).clamp(0., 1.) as f32
            });
        }
        Node::HistogramCompress { low, high, .. } => {
            let (lo, hi) = (f64::from(*low), f64::from(*high));
            one(read(0), out, |x| {
                (lo + f64::from(x).clamp(0., 1.) * (hi - lo)) as f32
            });
        }
        Node::HistogramBand {
            low, high, feather, ..
        } => {
            let (lo, hi, fade) = (f64::from(*low), f64::from(*high), f64::from(*feather));
            one(read(0), out, |x| {
                let x = f64::from(x);
                let outside = (lo - x).max(x - hi);
                if outside <= 0. {
                    1.
                } else if outside >= fade {
                    0.
                } else {
                    (1. - outside / fade) as f32
                }
            });
        }
        Node::HistogramSelect {
            position, width, ..
        } => {
            let (p, width) = (f64::from(*position), f64::from(*width));
            one(read(0), out, |a| {
                let x = f64::from(a);
                if width == 0. {
                    if x == p { 1. } else { 0. }
                } else {
                    (1. - (x - p).abs() / (width * 0.5)).clamp(0., 1.) as f32
                }
            });
        }
        Node::HistogramScan {
            position, width, ..
        } => {
            let (position, width) = (*position, *width);
            if width == 0. {
                one(read(0), out, |a| f32::from(a > position));
            } else {
                one(read(0), out, |a| {
                    ((f64::from(a) - f64::from(position)) / f64::from(width) + 0.5).clamp(0., 1.)
                        as f32
                });
            }
        }
        Node::Curve { points, .. } => {
            let points = points.map(f64::from);
            one(read(0), out, |a| curve(points, a));
        }
        Node::Grayscale { .. } => {
            for (out, c) in out.iter_mut().zip(read(0).as_chunks::<3>().0) {
                let [r, g, b] = c.map(f64::from);
                *out = (0.2126 * r + 0.7152 * g + 0.0722 * b) as f32;
            }
        }
        Node::GradientStops { stops, .. } => {
            let last = stops.len() - 1;
            let colors: Vec<_> = (0..stops.len())
                .map(|k| read(k + 1).as_chunks::<3>().0)
                .collect();
            let color = |k: usize, i: usize| colors[k][i];
            let out = out.as_chunks_mut::<3>().0;
            for (i, (out, x)) in out.iter_mut().zip(read(0)).enumerate() {
                let x = f64::from(*x);
                *out = if x <= f64::from(stops[0].0) {
                    color(0, i)
                } else if x >= f64::from(stops[last].0) {
                    color(last, i)
                } else {
                    let k = (stops.windows(2))
                        .position(|pair| x <= f64::from(pair[1].0))
                        .expect("below the last stop");
                    let [lo, hi] = [k, k + 1].map(|k| f64::from(stops[k].0));
                    let t = (x - lo) / (hi - lo);
                    let (a, b) = (color(k, i), color(k + 1, i));
                    std::array::from_fn(|j| {
                        (f64::from(a[j]) * (1. - t) + f64::from(b[j]) * t) as f32
                    })
                };
            }
        }
        Node::GradientMap { .. } | Node::Blend { .. } => {
            masked(read(0), read(1), read(2), out, |a, b, m| {
                let t = f64::from(m.clamp(0., 1.));
                (f64::from(a) * (1. - t) + f64::from(b) * t) as f32
            });
        }
        Node::BlendMode { mode, .. } => {
            let (a, b, m) = (read(0), read(1), read(2));
            macro_rules! mix {
                ($f:expr) => {
                    masked(a, b, m, out, |a, b, m| mixed(a, b, m, $f))
                };
            }
            match mode {
                0 => mix!(|_, b| b),
                1 => mix!(|a, b| a * b),
                2 => mix!(|a, b| 1. - (1. - a) * (1. - b)),
                3 => mix!(|a, b| if a <= 0.5 {
                    2. * a * b
                } else {
                    1. - 2. * (1. - a) * (1. - b)
                }),
                4 => mix!(f64::min),
                5 => mix!(f64::max),
                6 => mix!(|a, b| a + b),
                7 => mix!(|a, b| a - b),
                8 => mix!(|a, b| (a - b).abs()),
                9 => mix!(|a, b| a + b - 2. * a * b),
                10 => mix!(|a, b| a + (2. * b - 1.) * a * (1. - a)),
                11 => mix!(|a, b| if b <= 0.5 {
                    2. * a * b
                } else {
                    1. - 2. * (1. - a) * (1. - b)
                }),
                _ => unreachable!("validated blend mode"),
            }
        }
        Node::Levels {
            black,
            white,
            gamma,
            ..
        } => {
            let lo = f64::from(*black);
            let span = f64::from(*white) - lo;
            let exponent = 1. / f64::from(*gamma);
            one(read(0), out, |a| {
                ((f64::from(a) - lo) / span).clamp(0., 1.).m_powf(exponent) as f32
            });
        }
        Node::SmoothExtremum { soft, larger, .. } => {
            let (soft, larger) = (*soft, *larger);
            let sign = if larger { -1. } else { 1. };
            two(read(0), read(1), out, |a, b| {
                let near = (soft - (a - b).abs()).max(0.) / soft;
                let sharp = if larger { a.max(b) } else { a.min(b) };
                sharp - sign * near * near * soft * 0.25
            });
        }
        Node::HeightMask { contrast, .. } => {
            let contrast = *contrast;
            three(read(0), read(1), read(2), out, |a, b, mask| {
                height_mask(a, b, mask, contrast)
            });
        }
        Node::RgbChannels { .. } => {
            let (r, g, b) = (read(0), read(1), read(2));
            let out = out.as_chunks_mut::<3>().0;
            for (((out, r), g), b) in out.iter_mut().zip(r).zip(g).zip(b) {
                *out = [*r, *g, *b];
            }
        }
        Node::NormalEncode { flip_y, .. } => {
            let out = out.as_chunks_mut::<3>().0;
            for (out, a) in out.iter_mut().zip(read(0).as_chunks::<3>().0) {
                *out = normals::encode(*a, *flip_y);
            }
        }
        Node::NormalDecode { flip_y, .. } => {
            let out = out.as_chunks_mut::<3>().0;
            for (out, a) in out.iter_mut().zip(read(0).as_chunks::<3>().0) {
                *out = normals::decode(*a, *flip_y);
            }
        }
        Node::NormalMix { .. } => {
            let (a, b) = (read(0).as_chunks::<3>().0, read(1).as_chunks::<3>().0);
            let out = out.as_chunks_mut::<3>().0;
            for (((out, a), b), m) in out.iter_mut().zip(a).zip(b).zip(read(2)) {
                *out = normals::mix(*a, *b, *m);
            }
        }
        Node::NormalCombine { .. } => {
            let (a, b) = (read(0).as_chunks::<3>().0, read(1).as_chunks::<3>().0);
            let out = out.as_chunks_mut::<3>().0;
            for ((out, a), b) in out.iter_mut().zip(a).zip(b) {
                *out = normals::combine(*a, *b);
            }
        }
        _ => unreachable!("not a pointwise operation"),
    }
    // Exponent bits all set mean infinite or not a number.
    const EXPONENT: u32 = 0x7f80_0000;
    let bad = |bad: bool, x: &f32| bad | (x.to_bits() & EXPONENT == EXPONENT);
    !out.iter().fold(false, bad)
}

#[inline(always)]
fn mixed(a: f32, b: f32, mask: f32, blend: impl Fn(f64, f64) -> f64) -> f32 {
    let (a, b) = (f64::from(a), f64::from(b));
    let t = f64::from(mask).clamp(0., 1.);
    (a * (1. - t) + blend(a, b) * t) as f32
}

fn height_mask(a: f32, b: f32, mask: f32, contrast: f32) -> f32 {
    let t = f64::from(mask.clamp(0., 1.));
    if t == 0. || t == 1. || a == b || contrast == 0. {
        return t as f32;
    }
    // Multiply B:A odds by 2^stops. Scale the smaller weight
    // down instead of overflowing the larger one.
    let stops = (f64::from(b) - f64::from(a)) * f64::from(contrast);
    let gain = (-stops.abs()).m_exp2();
    let (wa, wb) = if stops > 0. {
        ((1. - t) * gain, t)
    } else {
        (1. - t, t * gain)
    };
    (wb / (wa + wb)) as f32
}

fn curve([x1, y1, x2, y2]: [f64; 4], a: f32) -> f32 {
    let u = f64::from(a).clamp(0., 1.);
    if u == 0. {
        return 0.;
    }
    if u == 1. {
        return 1.;
    }
    let mut lo = 0.;
    let mut hi = 1.;
    for _ in 0..32 {
        let t = 0.5 * (lo + hi);
        let s = 1. - t;
        let x = 3. * s * s * t * x1 + 3. * s * t * t * x2 + t * t * t;
        if x < u {
            lo = t;
        } else {
            hi = t;
        }
    }
    let t = 0.5 * (lo + hi);
    let s = 1. - t;
    (3. * s * s * t * y1 + 3. * s * t * t * y2 + t * t * t) as f32
}
