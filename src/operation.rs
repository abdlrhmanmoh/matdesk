//! How the engine treats each operation. One exhaustive table: a new `Node` variant does
//! not compile until it says who computes it, when one texel is enough and what it costs.
use crate::{BinaryOp, Depth, Node, Run};

/// Which kernel module computes a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Family {
    /// Names, sockets and bitmaps, resolved without a kernel.
    Source,
    Scalar,
    Color,
    /// Whole colors at once, in even steps.
    Tint,
    /// Water over a height field.
    Flow,
    /// Pieces with a shape in space.
    Solid,
    /// Models from other programs.
    Model,
    Material,
    Stone,
    Organic,
    Shape,
    /// Words, SVG files and pictures.
    Drawing,
    Relief,
    /// Pulls gray or color along a line.
    Drag,
    /// Reads flood fill regions as such. Everyone else gets their gray preview.
    Region,
    Adjust,
    Precision,
    Transform,
    Path,
    Scatter,
}

/// When uniform inputs give a uniform result, equal bit for bit to one texel's. Those
/// nodes run once for the whole domain, so a wrong claim here is a wrong picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Uniform {
    /// Depends on position, or on inputs that are never uniform.
    Never,
    Always,
    Inputs,
    /// Summing zeros can change their sign.
    NonzeroInputs,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Traits {
    pub family: Family,
    pub uniform: Uniform,
    /// Rough time to recompute relative to memory held: 1 is simple arithmetic, 16 a
    /// distance transform. Only decides what to evict, so estimates are fine.
    pub cost: u64,
}

/// Highest retention weight.
pub(crate) const KEEP: u64 = 64;

impl Node {
    pub(crate) fn traits(&self) -> Traits {
        use Family::*;
        use Uniform::*;
        let (family, uniform, cost) = match self {
            Self::Input(_) => (Source, Never, 1),
            Self::Bitmap(_) => (Source, Never, 8),
            Self::Copy(_)
            | Self::Socket(..)
            | Self::Precision {
                depth: Depth::Full, ..
            } => (Source, Inputs, 1),
            Self::Precision { .. } => (Precision, Inputs, 1),

            Self::Constant(_) => (Scalar, Always, 1),
            Self::Gradient | Self::Vertical => (Scalar, Never, 1),
            Self::Noise(_) => (Scalar, Never, 4),
            Self::GradientNoise { octaves, .. } => (Scalar, Never, 12 * u64::from(*octaves)),
            Self::PixelProcessor { program, .. } => (Scalar, Never, 8 + 4 * program.len() as u64),
            Self::FloodFill { .. } | Self::IdRegions { .. } => (Scalar, Never, 8),
            Self::Ao { .. } | Self::AspectRelief { ao: true, .. } => (Scalar, Inputs, 4),
            Self::AspectRelief { ao: false, .. }
            | Self::Curvature { .. }
            | Self::Channel { .. }
            | Self::Random { .. }
            | Self::Invert(_)
            | Self::Subtract(..)
            | Self::Add(..)
            | Self::Multiply(..)
            | Self::Clamp { .. } => (Scalar, Inputs, 1),

            Self::Rgb(_) => (Color, Always, 1),
            Self::Equalize { .. } => (Tint, Never, 16),
            Self::ColorAdjust { .. } => (Tint, Inputs, 16),
            Self::MatchColor { .. } => (Tint, Never, 32),
            Self::GradientMap { .. }
            | Self::RgbChannels { .. }
            | Self::NormalEncode { .. }
            | Self::NormalDecode { .. }
            | Self::Normal { .. } => (Color, Inputs, 1),
            Self::NormalMix { .. } => (Color, Inputs, 4),
            Self::NormalCombine { .. } | Self::SobelNormal { .. } | Self::AspectNormal { .. } => {
                (Color, Inputs, 8)
            }

            Self::Circle { .. } | Self::RoundedBox { .. } => (Material, Never, 1),
            Self::Wave { .. } => (Material, Never, 4),
            Self::Fbm { octaves, .. } => (Material, Never, 4 * u64::from(*octaves)),
            Self::Levels { .. } | Self::Blend { .. } => (Material, Inputs, 1),
            Self::SmoothExtremum { .. } => (Material, Inputs, 1),
            Self::HeightMask { .. } | Self::Warp { .. } | Self::DirectionalWarp { .. } => {
                (Material, Inputs, 4)
            }
            Self::Blur { .. } => (Material, NonzeroInputs, 16),
            Self::DirectionalBlur { samples: n, .. } | Self::FlowWarp { steps: n, .. } => {
                (Material, Inputs, 4 + 8 * u64::from(*n))
            }

            Self::Smear { plan, .. } => (Drag, Inputs, 4 + 8 * u64::from(plan.samples)),
            Self::Extend { .. } => (Drag, Inputs, 48),

            Self::Drawn { .. } | Self::Picture { .. } | Self::FillPath { .. } => {
                (Drawing, Never, 24)
            }
            Self::DrawnPath { .. } => (Drawing, Never, 1),
            Self::Shape(_) | Self::Cube(_) => (Shape, Never, 8),

            Self::Fractal { octaves, .. } => (Organic, Never, 16 * u64::from(*octaves)),
            Self::Voronoi { .. } => (Organic, Never, 24),

            // Blurs of a flat plane round differently at each texel.
            Self::Convexity { .. } => (Relief, Never, 32),
            Self::Solid { .. } | Self::SolidJoin { .. } => (Solid, Never, 8),
            Self::Pile { .. } | Self::Fibers { .. } => (Solid, Never, KEEP),
            Self::PileMap { .. } | Self::PilePieces(_) => (Solid, Never, 1),
            Self::PilePaint { .. } => (Solid, Never, 4),
            Self::ColorMask { .. } => (Tint, Inputs, 4),
            Self::Model(_) => (Model, Never, 16),
            Self::ModelRead { read, .. } => match read {
                crate::ModelRead::Occlusion { .. } | crate::ModelRead::Bend { .. } => {
                    (Model, Never, KEEP)
                }
                crate::ModelRead::Lay(_)
                | crate::ModelRead::Detail { .. }
                | crate::ModelRead::Rise { .. } => (Model, Never, 32),
                _ => (Model, Never, 4),
            },
            Self::Runoff { .. } => (Flow, Never, KEEP),
            Self::Occlusion { .. } => (Relief, Never, KEEP),
            Self::Streak { .. } => (Relief, Inputs, 32),

            Self::Cells { .. } => (Stone, Never, 16),
            Self::LineDistance { .. } => (Stone, Inputs, 8),
            Self::KnitLoops { .. } => (Stone, Inputs, 48),
            Self::EdgeDetect { .. } | Self::HistogramScan { .. } => (Stone, Inputs, 1),
            Self::SlopeWarp { .. } => (Stone, Inputs, 4),
            Self::AxialEdges { width, .. } => (Stone, Inputs, 4 * u64::from(*width)),
            Self::SlopeBlur { samples, .. } | Self::SlopeExtrema { samples, .. } => {
                (Stone, Inputs, 4 + 2 * u64::from(*samples))
            }
            Self::Distance { .. }
            | Self::Bevel { .. }
            | Self::AdvancedBevel { .. }
            | Self::NearestSource { .. } => (Stone, Inputs, 16),

            Self::RegionRandom { .. } | Self::RegionColor { .. } => (Region, Never, 1),
            Self::RegionArea { .. } | Self::RegionStat { .. } => (Region, Never, 4),
            Self::RegionGradient { .. }
            | Self::RegionMap { .. }
            | Self::RegionTilt { .. }
            | Self::RegionLaid { .. }
            | Self::RegionValue { .. } => (Region, Never, 16),

            Self::Binary {
                op: BinaryOp::Power,
                ..
            } => (Adjust, Inputs, 8),
            Self::Curve { .. } => (Adjust, Inputs, KEEP),
            Self::Binary { .. }
            | Self::Unary { .. }
            | Self::Smoothstep { .. }
            | Self::SmoothstepBy { .. }
            | Self::Remap { .. }
            | Self::Quantize { .. }
            | Self::AutoLevels { .. }
            | Self::HistogramRange { .. }
            | Self::HistogramCompress { .. }
            | Self::HistogramBand { .. }
            | Self::HistogramSelect { .. }
            | Self::GradientStops { .. }
            | Self::Grayscale { .. }
            | Self::BlendMode { .. } => (Adjust, Inputs, 1),

            Self::Sample { .. }
            | Self::Transform2D { .. }
            | Self::Translate { .. }
            | Self::Rotate { .. }
            | Self::Scale { .. }
            | Self::Mirror { .. }
            | Self::Symmetry { .. }
            | Self::Skew { .. }
            | Self::Polar { .. }
            | Self::Cartesian { .. }
            | Self::Tile { .. }
            | Self::Crop { .. } => (Transform, Inputs, 4),

            Self::Path { .. } => (Path, Never, 1),
            Self::Stroke { .. } | Self::CurveMap { .. } => (Path, Never, 16),

            Self::ScatterLayout { .. } | Self::CurveLayout { .. } => (Scatter, Never, 1),
            Self::GridLayout { .. } | Self::AdjustLayout { .. } => (Scatter, Never, 8),
            Self::PackedLayout { .. } => (Scatter, Never, 64),
            Self::RingLayout { .. } => (Scatter, Never, 1),
            Self::ReadStamps { .. } => (Region, Never, 4),
            Self::PatternProcessor { program, .. } => {
                (Scatter, Never, 8 + 4 * program.len() as u64)
            }
            Self::Splatter { .. } | Self::StampRegions { .. } | Self::StampTops { .. } => {
                (Scatter, Never, 32)
            }
        };
        Traits {
            family,
            uniform,
            cost: cost.min(KEEP),
        }
    }
    /// Whether region inputs arrive as such rather than as their gray preview.
    pub(crate) fn takes_regions(&self) -> bool {
        // A depth on a region is refused, which takes seeing that it is one.
        matches!(
            self.traits().family,
            Family::Region | Family::Source | Family::Precision
        )
    }
    /// One-texel inputs, if this node can be evaluated once for the whole domain.
    pub(crate) fn texels<'a>(&'a self, run: &Run) -> Option<Run<'a>> {
        let uniform = self.traits().uniform;
        if uniform == Uniform::Never {
            return None;
        }
        let texel = |key: &'a str| {
            let value = run.fields[key].texel()?;
            let zero = || value.gray().is_some_and(|f| f.pixels()[0] == 0.);
            if uniform == Uniform::NonzeroInputs && zero() {
                return None;
            }
            Some((key, std::sync::Arc::new(value)))
        };
        Some(Run::of(self.inputs().map(texel).collect::<Option<_>>()?))
    }
}
