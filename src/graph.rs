use crate::{Error, Field, NodeError, Noise};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::pbr::{Kind, RgbField, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Abs,
    Sqrt,
    Fract,
    Floor,
    Ceil,
    Round,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Divide,
    Power,
    Min,
    Max,
    Modulo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extremum {
    Min,
    Max,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BevelSide {
    Inward,
    Outward,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BevelProfile {
    Linear,
    Round,
    Smooth,
    Concave,
    Convex,
}

/// Scalar, linear color or tangent normal fields. Constants broadcast across the run domain;
/// they and whatever follows from them alone are stored as one value.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    /// Unwrapped UV points; `closed` and `smooth` are 0 or 1.
    Path {
        closed: u8,
        smooth: u8,
        points: Vec<[f32; 2]>,
    },
    Stroke {
        path: String,
        width: f32,
    },
    /// Stamps evenly spaced by arc length; `align` 1 follows the tangent, 0 does not.
    CurveLayout {
        path: String,
        seed: u64,
        count: u32,
        min: f32,
        max: f32,
        align: u8,
    },
    ScatterLayout {
        seed: u64,
        count: u32,
        min: f32,
        max: f32,
        degrees: f32,
        density: Option<String>,
    },
    Splatter {
        layout: String,
        background: String,
        patterns: Vec<(String, Option<String>)>,
    },
    Constant(f32),
    Rgb([f32; 3]),
    GradientMap {
        input: String,
        low: String,
        high: String,
    },
    Normal {
        input: String,
        scale: f32,
    },
    Ao {
        input: String,
        scale: f32,
    },
    Curvature {
        input: String,
        scale: f32,
    },
    Noise(Noise),
    Gradient,
    Cells {
        seed: u64,
        periods: [u32; 2],
        jitter: f32,
    },
    NearestSource {
        mask: String,
        source: String,
    },
    Distance {
        input: String,
        cap: f32,
    },
    Bevel {
        input: String,
        radius: f32,
    },
    AdvancedBevel {
        input: String,
        radius: f32,
        side: BevelSide,
        profile: BevelProfile,
        smoothing: f32,
        width_map: Option<String>,
    },
    EdgeDetect {
        input: String,
    },
    SlopeWarp {
        input: String,
        guide: String,
        amount: f32,
    },
    SlopeExtrema {
        input: String,
        guide: String,
        radius: f32,
        samples: u8,
        mode: Extremum,
    },
    SlopeBlur {
        input: String,
        guide: String,
        radius: f32,
        samples: u8,
    },
    HistogramScan {
        input: String,
        position: f32,
        width: f32,
    },
    FloodFill {
        input: String,
    },
    RegionRandom {
        input: String,
        seed: u64,
    },
    Circle {
        center: [f32; 2],
        radius: f32,
    },
    RoundedBox {
        center: [f32; 2],
        size: [f32; 2],
        radius: f32,
    },
    Fbm {
        seed: u64,
        periods: [u32; 2],
        octaves: u8,
    },
    Levels {
        input: String,
        black: f32,
        white: f32,
        gamma: f32,
    },
    Blend {
        a: String,
        b: String,
        mask: String,
    },
    Blur {
        input: String,
        sigma: f32,
    },
    Warp {
        input: String,
        x: String,
        y: String,
        amount: f32,
    },
    DirectionalWarp {
        input: String,
        map: String,
        amount: f32,
        degrees: f32,
    },
    Copy(String),
    /// Symbolic field for type-checking a standalone definition.
    Input(Kind),
    /// A typed alias; checked again whenever the source changes.
    Socket(String, Kind),
    Invert(String),
    Subtract(String, String),
    Add(String, String),
    Multiply(String, String),
    Clamp {
        input: String,
        min: f32,
        max: f32,
    },
    Unary {
        op: UnaryOp,
        input: String,
    },
    Binary {
        op: BinaryOp,
        a: String,
        b: String,
    },
    Smoothstep {
        input: String,
        low: f32,
        high: f32,
    },
    Remap {
        input: String,
        from_min: f32,
        from_max: f32,
        to_min: f32,
        to_max: f32,
    },
    Quantize {
        input: String,
        steps: u32,
    },
    AutoLevels {
        input: String,
    },
    HistogramRange {
        input: String,
        low: f32,
        high: f32,
    },
    HistogramSelect {
        input: String,
        position: f32,
        width: f32,
    },
    Curve {
        input: String,
        points: [f32; 4],
    },
    GradientStops {
        input: String,
        stops: Vec<(f32, String)>,
    },
    Grayscale {
        input: String,
    },
    Transform2D {
        input: String,
        tx: f32,
        ty: f32,
        degrees: f32,
        sx: f32,
        sy: f32,
        resample: u8,
    },
    Translate {
        input: String,
        x: f32,
        y: f32,
        resample: u8,
    },
    Rotate {
        input: String,
        degrees: f32,
        center: [f32; 2],
        resample: u8,
    },
    Scale {
        input: String,
        factor: [f32; 2],
        center: [f32; 2],
        resample: u8,
    },
    Mirror {
        input: String,
        axis: u8,
        resample: u8,
    },
    Symmetry {
        input: String,
        repeats: [u32; 2],
        resample: u8,
    },
    Skew {
        input: String,
        amount: f32,
        axis: u8,
        resample: u8,
    },
    Polar {
        input: String,
        center: [f32; 2],
        resample: u8,
    },
    Cartesian {
        input: String,
        center: [f32; 2],
        resample: u8,
    },
    Tile {
        input: String,
        repeats: [u32; 2],
        offset: [f32; 2],
        resample: u8,
    },
    Crop {
        input: String,
        origin: [f32; 2],
        size: [f32; 2],
        resample: u8,
    },
    BlendMode {
        a: String,
        b: String,
        mask: String,
        mode: u8,
    },
}

impl Node {
    pub(crate) fn inputs(&self) -> impl Iterator<Item = &str> {
        let mut variants = &[][..];
        let stops: &[(f32, String)] = match self {
            Self::GradientStops { stops, .. } => stops,
            _ => &[],
        };
        let fixed = match self {
            Self::ScatterLayout { density, .. } => [density.as_deref(), None, None],
            Self::Splatter {
                layout,
                background,
                patterns,
            } => {
                variants = patterns.as_slice();
                [Some(layout.as_str()), Some(background.as_str()), None]
            }
            Self::Path { .. }
            | Self::Gradient
            | Self::Input(_)
            | Self::Rgb(_)
            | Self::Cells { .. }
            | Self::Constant(_)
            | Self::Noise(_)
            | Self::Circle { .. }
            | Self::RoundedBox { .. }
            | Self::Fbm { .. } => [None, None, None],
            Self::GradientMap {
                low: a,
                high: b,
                input: mask,
            }
            | Self::Blend { a, b, mask }
            | Self::Warp {
                input: a,
                x: b,
                y: mask,
                ..
            } => [Some(a.as_str()), Some(b.as_str()), Some(mask.as_str())],
            Self::DirectionalWarp {
                input: a, map: b, ..
            }
            | Self::SlopeWarp {
                input: a, guide: b, ..
            }
            | Self::SlopeExtrema {
                input: a, guide: b, ..
            }
            | Self::SlopeBlur {
                input: a, guide: b, ..
            }
            | Self::NearestSource { mask: a, source: b }
            | Self::Subtract(a, b)
            | Self::Add(a, b)
            | Self::Multiply(a, b) => [Some(a.as_str()), Some(b.as_str()), None],
            Self::AdvancedBevel {
                input, width_map, ..
            } => [Some(input.as_str()), width_map.as_deref(), None],
            Self::Stroke { path: input, .. }
            | Self::CurveLayout { path: input, .. }
            | Self::Normal { input, .. }
            | Self::Ao { input, .. }
            | Self::Curvature { input, .. }
            | Self::Levels { input, .. }
            | Self::Distance { input, .. }
            | Self::Bevel { input, .. }
            | Self::EdgeDetect { input }
            | Self::HistogramScan { input, .. }
            | Self::FloodFill { input }
            | Self::RegionRandom { input, .. }
            | Self::Blur { input, .. }
            | Self::Socket(input, _)
            | Self::Copy(input)
            | Self::Invert(input)
            | Self::Clamp { input, .. }
            | Self::Unary { input, .. }
            | Self::Smoothstep { input, .. }
            | Self::Remap { input, .. }
            | Self::Quantize { input, .. }
            | Self::AutoLevels { input }
            | Self::HistogramRange { input, .. }
            | Self::HistogramSelect { input, .. }
            | Self::Curve { input, .. }
            | Self::GradientStops { input, .. }
            | Self::Grayscale { input }
            | Self::Transform2D { input, .. }
            | Self::Translate { input, .. }
            | Self::Rotate { input, .. }
            | Self::Scale { input, .. }
            | Self::Mirror { input, .. }
            | Self::Symmetry { input, .. }
            | Self::Skew { input, .. }
            | Self::Polar { input, .. }
            | Self::Cartesian { input, .. }
            | Self::Tile { input, .. }
            | Self::Crop { input, .. } => [Some(input.as_str()), None, None],
            Self::Binary { a, b, .. } => [Some(a.as_str()), Some(b.as_str()), None],
            Self::BlendMode { a, b, mask, .. } => {
                [Some(a.as_str()), Some(b.as_str()), Some(mask.as_str())]
            }
        }
        .into_iter()
        .flatten();
        fixed
            .chain(
                variants
                    .iter()
                    .flat_map(|(p, m)| [Some(p.as_str()), m.as_deref()].into_iter().flatten()),
            )
            .chain(stops.iter().map(|(_, color)| color.as_str()))
    }
}

/// Where text defined a node. Never part of its identity: moving a line keeps caches.
#[derive(Debug, Clone)]
pub(crate) struct Origin {
    pub line: usize,
    pub call: Option<&'static str>,
    /// Enclosing graph, except for the root document.
    pub graph: Option<Arc<str>>,
}

impl Origin {
    pub fn error(&self, name: &str, cause: Error) -> NodeError {
        NodeError {
            node: binding(name).into(),
            call: self.call.map(Into::into),
            graph: self.graph.as_deref().map(Into::into),
            line: Some(self.line),
            cause,
        }
    }
}

/// Drop the anonymous stage number of an expression: `b#0` belongs to `b`.
fn binding(name: &str) -> &str {
    match name.rsplit_once('#') {
        Some((owner, stage)) if stage.bytes().all(|c| c.is_ascii_digit()) => owner,
        _ => name,
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Stage {
    pub name: String,
    pub node: Arc<Node>,
    pub origin: Option<Origin>,
}

impl Stage {
    pub fn new(name: &str, node: Node) -> Self {
        Self {
            name: name.into(),
            node: Arc::new(node),
            origin: None,
        }
    }
    pub fn error(&self, cause: Error) -> Error {
        Error::Node(Box::new(match &self.origin {
            Some(origin) => origin.error(&self.name, cause),
            None => NodeError {
                node: self.name.clone(),
                call: None,
                graph: None,
                line: None,
                cause,
            },
        }))
    }
}

#[derive(Default, Debug)]
pub struct Graph {
    pub(crate) nodes: Vec<Stage>,
    indices: HashMap<String, usize>,
    kinds: Vec<Kind>,
    labeled: HashSet<usize>,
}

/// `evaluate` retains targets and ancestors; `evaluate_outputs` retains targets only.
#[derive(Debug)]
pub struct Run<'a> {
    pub(crate) fields: HashMap<&'a str, Arc<Value>>,
    hits: usize,
    order: Vec<&'a str>,
}
impl<'a> Run<'a> {
    pub(crate) fn of(fields: HashMap<&'a str, Arc<Value>>) -> Self {
        Self {
            fields,
            order: Vec::new(),
            hits: 0,
        }
    }
    pub fn get(&self, name: &str) -> Option<&Field> {
        self.fields.get(name)?.gray()
    }
    pub fn color(&self, name: &str) -> Option<&RgbField> {
        self.fields.get(name)?.color()
    }
    pub fn normal(&self, name: &str) -> Option<&RgbField> {
        self.fields.get(name)?.normal()
    }
    /// For kind-checked path inputs only.
    pub(crate) fn path(&self, name: &str) -> &crate::path::PathData {
        match self.fields[name].as_ref() {
            Value::Path(path) => path,
            _ => unreachable!("path input checked on insert"),
        }
    }
    pub fn hits(&self) -> usize {
        self.hits
    }
    pub fn evaluated_count(&self) -> usize {
        self.order.len()
    }
    pub fn evaluated(&self) -> &[&'a str] {
        &self.order
    }
}

impl Graph {
    /// Inputs must already exist, so cycles cannot be introduced. Errors name no node:
    /// they concern the one being inserted.
    pub fn insert(&mut self, name: &str, node: Node) -> Result<(), Error> {
        self.insert_stage(Stage::new(name, node))
    }
    pub(crate) fn node(&self, name: &str) -> Option<&Arc<Node>> {
        self.indices.get(name).map(|&i| &self.nodes[i].node)
    }
    pub(crate) fn insert_stage(&mut self, stage: Stage) -> Result<(), Error> {
        let (name, node) = (stage.name.as_str(), stage.node.as_ref());
        if name.trim().is_empty() {
            return Err(Error::EmptyName);
        }
        if self.indices.contains_key(name) {
            return Err(Error::Duplicate(name.into()));
        }
        match node {
            Node::Constant(x) if !x.is_finite() => return Err(Error::NonFinite),
            Node::Clamp { min, max, .. } if !min.is_finite() || !max.is_finite() || min > max => {
                return Err(Error::InvalidClamp);
            }
            _ => {}
        }
        node.validate_material()?;
        for input in node.inputs() {
            self.index(input)?;
        }
        let kind = node.kind(|k| self.kinds[self.indices[k]])?;
        let labeled = |k: &str| self.labeled.contains(&self.indices[k]);
        match node {
            Node::RegionRandom { input, .. } if !labeled(input) => {
                return Err(Error::InvalidParameter(
                    "region_random requires flood_fill or alias",
                ));
            }
            Node::FloodFill { .. } => {
                self.labeled.insert(self.nodes.len());
            }
            Node::Socket(k, expected) if self.kind(k) != *expected => {
                return Err(Error::Composite(format!(
                    "expected {expected:?}, got {:?} from {}",
                    self.kind(k),
                    binding(k)
                )));
            }
            Node::Socket(k, _) | Node::Copy(k) if labeled(k) => {
                self.labeled.insert(self.nodes.len());
            }
            _ => {}
        }
        self.indices.insert(name.into(), self.nodes.len());
        self.kinds.push(kind);
        self.nodes.push(stage);
        Ok(())
    }
    pub(crate) fn kind(&self, name: &str) -> Kind {
        self.kinds[self.indices[name]]
    }
    fn index(&self, name: &str) -> Result<usize, Error> {
        self.indices.get(name).copied().ok_or_else(|| {
            let prefix = format!("{name}.");
            if self.indices.keys().any(|key| key.starts_with(&prefix)) {
                Error::Composite(format!("ambiguous instance {name}: specify .port"))
            } else {
                Error::Unknown(name.into())
            }
        })
    }
    pub fn evaluate(&self, targets: &[&str], width: u32, height: u32) -> Result<Run<'_>, Error> {
        self.run(targets, width, height, None, false)
    }
    /// Retain only targets, releasing intermediates after their last consumer.
    pub fn evaluate_outputs(
        &self,
        targets: &[&str],
        width: u32,
        height: u32,
    ) -> Result<Run<'_>, Error> {
        self.run(targets, width, height, None, true)
    }
    pub(crate) fn run(
        &self,
        targets: &[&str],
        width: u32,
        height: u32,
        cache: Option<&mut crate::session::Cache>,
        outputs_only: bool,
    ) -> Result<Run<'_>, Error> {
        if targets.is_empty() {
            return Err(Error::NoTargets);
        }
        let mut stack = targets
            .iter()
            .map(|name| self.index(name))
            .collect::<Result<Vec<_>, _>>()?;
        // Paths ignore resolution, so no kernel would otherwise reject an empty domain.
        if width == 0 || height == 0 {
            return Err(Error::InvalidExtent);
        }
        let mut uses = HashMap::new();
        if outputs_only {
            for &i in &stack {
                uses.insert(self.nodes[i].name.as_str(), 1usize);
            }
        }
        let mut needed = HashSet::new();
        while let Some(i) = stack.pop() {
            if needed.insert(i) {
                for input in self.nodes[i].node.inputs() {
                    if outputs_only {
                        *uses.entry(input).or_default() += 1;
                    }
                    stack.push(self.indices[input]);
                }
            }
        }
        let mut plan: Vec<_> = needed.into_iter().collect();
        plan.sort_unstable();
        let mut run = Run::of(HashMap::new());
        // Stage metadata only: failed runs must preserve both values and LRU order.
        let mut staged = cache.as_deref().cloned();
        if let Some(next) = &mut staged {
            next.resize([width, height]);
        }
        for i in plan {
            let Stage { name, node, .. } = &self.nodes[i];
            let value = if let Some(hit) = cache
                .as_ref()
                .and_then(|c| c.get(name))
                .filter(|v| v.fits([width, height]))
            {
                run.hits += 1;
                Arc::clone(hit)
            } else {
                run.order.push(name);
                self.compute(i, width, height, &run)
                    .map_err(|e| self.nodes[i].error(e))?
            };
            if let Some(next) = &mut staged {
                next.record(name, &value);
            }
            run.fields.insert(name, value);
            if outputs_only {
                for input in node.inputs() {
                    let count = uses.get_mut(input).unwrap();
                    *count -= 1;
                    if *count == 0 {
                        run.fields.remove(input);
                    }
                }
            }
        }
        if let (Some(cache), Some(next)) = (cache, staged) {
            *cache = next;
        }
        Ok(run)
    }

    fn compute(
        &self,
        i: usize,
        width: u32,
        height: u32,
        run: &Run<'_>,
    ) -> Result<Arc<Value>, Error> {
        let Stage { name, node, .. } = &self.nodes[i];
        Ok(Arc::new(match node.as_ref() {
            Node::Input(_) => return Err(Error::Composite(format!("missing input {name}"))),
            Node::Socket(key, _) | Node::Copy(key) => {
                return Ok(Arc::clone(&run.fields[key.as_str()]));
            }
            node => match node.texels(run) {
                Some(texels) => self.kernel(i, 1, 1, &texels)?.spread(width, height)?,
                None => self.kernel(i, width, height, run)?,
            },
        }))
    }

    fn kernel(&self, i: usize, width: u32, height: u32, run: &Run<'_>) -> Result<Value, Error> {
        let node = self.nodes[i].node.as_ref();
        let gray = |k: &str| run.get(k).unwrap();
        let input = |key: &String| gray(key).pixels();
        if let Node::NearestSource { mask, source } = node {
            return crate::stone::nearest_source(gray(mask), &run.fields[source.as_str()]);
        }
        if let Some(value) = crate::path::evaluate(node, width, height, run)? {
            return Ok(value);
        }
        if matches!(
            node,
            Node::ScatterLayout { .. } | Node::CurveLayout { .. } | Node::Splatter { .. }
        ) {
            return node.scatter(width, height, run);
        }
        if let Some(value) = crate::adjust::evaluate(node, width, height, run)? {
            return Ok(value);
        }
        if let Some(value) = crate::transform::evaluate(node, width, height, run)? {
            return Ok(value);
        }
        if self.kinds[i] != Kind::Gray {
            return node.rgb_value(width, height, run);
        }
        let field = match node {
            Node::ScatterLayout { .. }
            | Node::Splatter { .. }
            | Node::Rgb(_)
            | Node::GradientMap { .. }
            | Node::Normal { .. } => unreachable!(),
            Node::Ao { input, scale } | Node::Curvature { input, scale } => {
                crate::pbr::relief(gray(input), *scale, matches!(node, Node::Ao { .. }))?
            }
            Node::Cells { .. }
            | Node::Distance { .. }
            | Node::Bevel { .. }
            | Node::AdvancedBevel { .. }
            | Node::EdgeDetect { .. }
            | Node::SlopeWarp { .. }
            | Node::SlopeExtrema { .. }
            | Node::SlopeBlur { .. }
            | Node::HistogramScan { .. }
            | Node::FloodFill { .. }
            | Node::RegionRandom { .. } => node.stone(width, height, gray)?,
            Node::Circle { .. }
            | Node::RoundedBox { .. }
            | Node::Fbm { .. }
            | Node::Levels { .. }
            | Node::Blend { .. }
            | Node::Blur { .. }
            | Node::Warp { .. }
            | Node::DirectionalWarp { .. } => node.material(width, height, gray)?,
            Node::Gradient => Field::generate(width, height, |i| {
                ((i % width as usize) as f32 + 0.5) / width as f32
            })?,
            Node::Invert(key) => {
                let a = input(key);
                Field::pointwise(width, height, [a], |[a]| 1. - a)?
            }
            Node::Noise(noise) => noise.render(width, height)?,
            Node::Constant(x) => Field::generate(width, height, |_| *x)?,
            Node::Subtract(a, b) | Node::Add(a, b) | Node::Multiply(a, b) => {
                let (a, b) = (input(a), input(b));
                let inputs = [a, b];
                match node {
                    Node::Subtract(..) => Field::pointwise(width, height, inputs, |[a, b]| a - b)?,
                    Node::Add(..) => Field::pointwise(width, height, inputs, |[a, b]| a + b)?,
                    _ => Field::pointwise(width, height, inputs, |[a, b]| a * b)?,
                }
            }
            Node::Clamp {
                input: key,
                min,
                max,
            } => {
                let values = input(key);
                Field::pointwise(width, height, [values], |[a]| a.clamp(*min, *max))?
            }
            _ => unreachable!("extension node handled before scalar dispatch"),
        };
        Ok(Value::Gray(field))
    }
}

#[cfg(test)]
mod tests;
