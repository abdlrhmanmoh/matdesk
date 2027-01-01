//! Finds the step that keeps a tile from repeating.
//!
//! A graph is a function of the plane, and the tile shows one period of it. So render the
//! same steps for the neighboring tile as well: where the first texels of the neighbor
//! differ from the first texels of the tile, the picture is cut. Real edges that happen to
//! lie on the border, such as joints, are the same in both and never count.
use crate::{Error, Graph, Kind, Node, Run, graph::Stage, pbr::Value, steps::Warning};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// Odd and prime, so that texel centers stay clear of the borders of regular cells. What
/// repeats at one size repeats at all of them.
const SIZE: u32 = 127;

/// Single texels can touch the border by chance.
const SHARE: f64 = 0.03;

/// Up to three channels of one texel.
type Texel = [f32; 3];

/// The three texels before the border and the two after it, for each place along it.
struct Border {
    before: Vec<[Texel; 2]>,
    after: Vec<[Texel; 2]>,
}

impl Border {
    fn new(value: &Value, axis: usize) -> Option<Self> {
        let n = SIZE as usize;
        let preview;
        let texel: Box<dyn Fn(usize) -> Texel> = match value {
            Value::Gray(f) => Box::new(|i| [f.pixels()[i], 0., 0.]),
            Value::Region(r) => {
                preview = r.preview();
                Box::new(|i| [preview.pixels()[i], 0., 0.])
            }
            Value::Color(f) | Value::Normal(f) => Box::new(|i| f.pixels()[i]),
            Value::Path(_)
            | Value::Layout(_)
            | Value::Solid(_)
            | Value::Pile(_)
            | Value::Model(_) => {
                return None;
            }
        };
        let at = |across: usize, along: usize| match axis {
            0 => texel(along * n + across),
            _ => texel(across * n + along),
        };
        Some(Self {
            before: (0..n).map(|k| [at(n - 2, k), at(n - 1, k)]).collect(),
            after: (0..n).map(|k| [at(0, k), at(1, k)]).collect(),
        })
    }
}

fn gap(a: Texel, b: Texel) -> f32 {
    (0..3).fold(0., |gap, c| (a[c] - b[c]).abs().max(gap))
}

/// Whether the picture jumps at the border although the pattern itself goes on smoothly.
fn cut(tile: &Border, next: &Border) -> bool {
    const SAME: f32 = 1e-4;
    let whole = |t: Texel| t.iter().all(|x| x.fract() == 0.);
    let rows = tile.before.iter().zip(&tile.after).zip(&next.after);
    rows.into_iter().any(|((before, after), beyond)| {
        let ([b1, b0], [a0, a1], [n0, n1]) = (before, after, beyond);
        let jump = gap(*b0, *a0);
        if gap(*n0, *a0) <= SAME || jump <= SAME {
            return false;
        }
        // Cells that end exactly at the border may differ from their neighbors.
        let flat = gap(*b1, *b0) <= SAME && gap(*n0, *n1) <= SAME && gap(*a0, *a1) <= SAME;
        let counts = whole(*b0) && whole(*a0) && whole(*n0);
        if (flat || counts) && gap(*b0, *n0) > SAME {
            return false;
        }
        // A fold, such as abs(u()-.5), has a crease there but no jump.
        jump > 1.5 * gap(*b1, *b0).max(gap(*a0, *a1))
    })
}

impl Node {
    /// Whether the picture depends on more than the inputs at the same place, in a way
    /// that differs from one tile to the next.
    fn reads_place(&self) -> bool {
        matches!(
            self,
            Node::Gradient
                | Node::Vertical
                | Node::PixelProcessor { .. }
                | Node::Transform2D { .. }
                | Node::Rotate { .. }
                | Node::Scale { .. }
                | Node::Skew { .. }
                | Node::Polar { .. }
                | Node::Cartesian { .. }
                | Node::Crop { .. }
        )
    }
    /// Inputs that are used as finite pictures or at a few places only. Nothing in them
    /// has to repeat.
    fn takes_patch(&self, input: &str) -> bool {
        match self {
            Node::Splatter { background, .. } => input != background,
            Node::RegionMap { input: region, .. }
            | Node::RegionLaid { input: region, .. }
            | Node::RegionTilt { input: region, .. }
            | Node::RegionColor { input: region, .. } => input != region,
            Node::PilePaint { back, .. } => input != back,
            Node::Solid { .. }
            | Node::StampTops { .. }
            | Node::StampRegions { .. }
            | Node::GridLayout { .. }
            | Node::ScatterLayout { .. }
            | Node::PackedLayout { .. }
            | Node::AdjustLayout { .. }
            | Node::PatternProcessor { .. } => true,
            _ => false,
        }
    }
    /// Whether this input is a picture that the step moves or filters, so that whole
    /// repeats must be settled before it. The rest work place by place.
    fn reads_around(&self, input: &str) -> bool {
        match self {
            Node::Sample { input: picture, .. }
            | Node::Warp { input: picture, .. }
            | Node::DirectionalWarp { input: picture, .. } => input == picture,
            Node::Copy(_)
            | Node::Socket(..)
            | Node::Precision { .. }
            | Node::Channel { .. }
            | Node::RgbChannels { .. }
            | Node::GradientMap { .. }
            | Node::ColorAdjust { .. }
            | Node::Equalize { .. }
            | Node::MatchColor { .. }
            | Node::GradientStops { .. }
            | Node::Grayscale { .. }
            | Node::Blend { .. }
            | Node::BlendMode { .. }
            | Node::HeightMask { .. }
            | Node::SmoothExtremum { .. }
            | Node::Levels { .. }
            | Node::Clamp { .. }
            | Node::Smoothstep { .. }
            | Node::SmoothstepBy { .. }
            | Node::Curve { .. }
            | Node::Quantize { .. }
            | Node::PixelProcessor { .. }
            | Node::Unary { .. }
            | Node::Binary { .. } => false,
            node => !node.keeps_ramps(),
        }
    }
    /// Arithmetic that leaves a ramp a ramp.
    fn keeps_ramps(&self) -> bool {
        use crate::{BinaryOp, Instruction as I, UnaryOp};
        match self {
            Node::PixelProcessor { program, .. } => program
                .iter()
                .all(|(op, _)| matches!(op, I::Add | I::Mul | I::U | I::V)),
            Node::Unary { op, .. } => matches!(op, UnaryOp::Floor | UnaryOp::Ceil | UnaryOp::Round),
            Node::Binary { op, .. } => *op == BinaryOp::Divide,
            Node::Gradient
            | Node::Vertical
            | Node::Copy(_)
            | Node::Socket(..)
            | Node::Add(..)
            | Node::Subtract(..)
            | Node::Multiply(..)
            | Node::Invert(_)
            | Node::Remap { .. } => true,
            _ => false,
        }
    }
    /// How to keep the tile, for the step that breaks it.
    fn seam_advice(&self) -> &'static str {
        match self {
            Node::Rotate { .. } => {
                "Turns of 90 degrees keep the tile. For another direction set the periods per axis, as in fractal(5,60,2), or shear with whole steps, as in skew(1)"
            }
            Node::Scale { .. } | Node::Transform2D { .. } => {
                "A tile repeats when it shrinks to 1/2, 1/3 and so on: use tile(x,y), or change the periods of the source"
            }
            Node::Crop { .. } => "Only a cut of whole tiles repeats",
            Node::Skew { .. } => "Whole amounts such as 1 or -2 keep the tile",
            Node::Polar { .. } | Node::Cartesian { .. } => {
                "Fade it out before the border, or stamp it with splatter"
            }
            Node::Bitmap(_) => "",
            _ => {
                "A ramp of u() or v() arrives here without coming round. Use whole repeats, and modulo on cell numbers"
            }
        }
    }
}

struct Check<'a> {
    graph: &'a Graph,
    /// Stages whose border is cut, by axis, and those that are plain ramps.
    open: [HashMap<usize, bool>; 2],
    /// Shares of the border that differ visibly, for the asked names.
    seen: Vec<(usize, [f64; 2])>,
}

impl<'a> Check<'a> {
    fn new(graph: &'a Graph, targets: &[usize]) -> Result<Self, Error> {
        let mut check = Self {
            graph,
            open: Default::default(),
            seen: targets.iter().map(|&i| (i, [0.; 2])).collect(),
        };
        let plan = graph.closure(targets, |_| false);
        if !plan.iter().any(|&i| graph.nodes[i].node.reads_place()) {
            return Ok(check);
        }
        let mut tile = Run::of(HashMap::new());
        for &i in &plan {
            let Stage { name, .. } = &graph.nodes[i];
            let value = graph.compute(i, SIZE, SIZE, &tile)?;
            tile.fields.insert(name, value);
        }
        for axis in 0..2 {
            check.neighbor(&plan, &tile, axis)?;
        }
        Ok(check)
    }
    /// Render the tile to the right or below, sharing every step that comes out the same.
    fn neighbor(&mut self, plan: &[usize], tile: &Run<'a>, axis: usize) -> Result<(), Error> {
        let graph = self.graph;
        let mut next = Run::of(tile.fields.clone());
        next.origin[axis] = 1.;
        let mut closed = HashSet::new();
        for &i in plan {
            let Stage { name, node, origin } = &graph.nodes[i];
            // A way across the tile that a graph takes as an input until a caller gives one.
            if origin.is_none() && matches!(node.as_ref(), Node::Gradient | Node::Vertical) {
                continue;
            }
            let name = name.as_ref();
            let moved = |k: &str| !Arc::ptr_eq(&next.fields[k], &tile.fields[k]);
            // A finished repeat is as good as the tile itself, but arithmetic may still need
            // its raw count, as the last step of `x - floor(x)` does.
            let from_tile =
                |k: &str| node.takes_patch(k) || closed.contains(k) && node.reads_around(k);
            let settled = |k: &str| !moved(k) || node.takes_patch(k) || closed.contains(k);
            let settled = !node.reads_place() && node.inputs().all(settled);
            if !node.reads_place() && node.inputs().all(|k| from_tile(k) || !moved(k)) {
                continue;
            }
            let choose = |k: &'a str| {
                let run = if from_tile(k) { tile } else { &next };
                (k, Arc::clone(&run.fields[k]))
            };
            let mut run = Run::of(node.inputs().map(choose).collect());
            run.origin = next.origin;
            let value = graph.compute(i, SIZE, SIZE, &run)?;
            let borders = Border::new(&tile.fields[name], axis).zip(Border::new(&value, axis));
            let Some((here, there)) = borders else {
                continue;
            };
            if settled || !cut(&here, &there) {
                closed.insert(name);
                next.fields.insert(name, value);
                continue;
            }
            // A wide blur leaves no line to see.
            if matches!(node.as_ref(), Node::Blur { sigma, .. } if *sigma >= 0.03) {
                continue;
            }
            // A step visible in an 8-bit map. After filters the jump itself can be soft.
            const VISIBLE: f32 = 0.02;
            let pairs = here.after.iter().zip(&there.after);
            let seen = pairs.filter(|(a, n)| gap(a[0], n[0]) > VISIBLE).count();
            for (_, shares) in self.seen.iter_mut().filter(|(target, _)| *target == i) {
                shares[axis] = seen as f64 / f64::from(SIZE);
            }
            let rise = |k: usize| there.after[k][0][0] - here.after[k][0][0];
            let even = (1..here.after.len()).all(|k| (rise(k) - rise(0)).abs() < 1e-3);
            let mut ramps = node.inputs().filter_map(|k| {
                let k = graph.position(k)?;
                self.open[axis].get(&k)
            });
            let ramp = graph.kinds[i] == Kind::Gray
                && node.keeps_ramps()
                && even
                && ramps.all(|ramp| *ramp);
            self.open[axis].insert(i, ramp);
            next.fields.insert(name, value);
        }
        Ok(())
    }
    /// The step that breaks what `i` shows, and the last step on the way there that the
    /// document itself holds.
    fn blame(&self, mut i: usize, axis: usize) -> (usize, usize) {
        let mut written = i;
        loop {
            let stage = &self.graph.nodes[i];
            if stage.written_here() {
                written = i;
            }
            let inputs = stage.node.inputs().filter(|k| !stage.node.takes_patch(k));
            let cause = inputs
                .filter_map(|k| self.graph.position(k))
                .find(|k| self.open[axis].get(k) == Some(&false));
            match cause {
                Some(cause) => i = cause,
                None => return (i, written),
            }
        }
    }
}

impl Graph {
    /// Which of these results are cut at the left and right edge, and at the top and bottom.
    pub(crate) fn cuts(&self, names: &[&str]) -> Result<Vec<[bool; 2]>, Error> {
        let at = names.iter().filter_map(|n| self.position(n));
        let check = Check::new(self, &at.collect::<Vec<_>>())?;
        let seen = check.seen.iter();
        Ok(seen.map(|(_, s)| s.map(|share| share >= SHARE)).collect())
    }
    /// Warn where the edges of these results do not meet, one warning for each step that
    /// causes it. Plain ramps are left alone unless `maps` is set. Pictures bound to a
    /// graph are taken as they are.
    pub(crate) fn seams(&self, names: &[&str], maps: bool) -> Vec<Warning> {
        let targets: Vec<_> = names.iter().filter_map(|n| self.position(n)).collect();
        // The render itself reports what is wrong with a graph.
        let Ok(check) = Check::new(self, &targets) else {
            return Vec::new();
        };
        // Step to blame, step to name, and what it does to which outputs.
        type Found<'a> = (usize, usize, HashSet<usize>, Vec<&'a str>);
        let mut found: Vec<Found> = Vec::new();
        for (target, shares) in &check.seen {
            for axis in 0..2 {
                let ramp = check.open[axis].get(target) == Some(&true);
                if shares[axis] < SHARE || (ramp && !maps) {
                    continue;
                }
                let (cause, written) = check.blame(*target, axis);
                let name = self.nodes[*target].name.as_ref();
                match found.iter_mut().find(|f| (f.0, f.1) == (cause, written)) {
                    Some((_, _, axes, outputs)) => {
                        axes.insert(axis);
                        if !outputs.contains(&name) {
                            outputs.push(name);
                        }
                    }
                    None => found.push((cause, written, HashSet::from([axis]), vec![name])),
                }
            }
        }
        found
            .into_iter()
            .map(|(cause, written, axes, outputs)| {
                let sides = match (axes.contains(&0), axes.contains(&1)) {
                    (true, true) => ("", ", left to right or top to bottom"),
                    (true, false) => ("left and right ", ""),
                    _ => ("top and bottom ", ""),
                };
                let cause = &self.nodes[cause];
                let inside = match &cause.origin {
                    Some(origin) if !cause.written_here() => format!(
                        " It happens inside {}{}.",
                        origin.graph.as_deref().unwrap_or("a graph"),
                        origin
                            .call
                            .map(|call| format!(", at {call}"))
                            .unwrap_or_default(),
                    ),
                    _ => String::new(),
                };
                let message = format!(
                    "breaks the tile. The {}edges of {} do not meet{}.{inside} {}",
                    sides.0,
                    outputs.join(", "),
                    sides.1,
                    cause.node.seam_advice(),
                );
                self.nodes[written].warning("seam", message)
            })
            .collect()
    }
}
