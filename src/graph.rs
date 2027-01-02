use crate::{Depth, Error, Field, NodeError, Noise, Regions, precision};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::block::{Group, Input, Look};
use crate::cache::{Cache, Key, Seen, TARGET};
use crate::operation::Family;
use crate::pbr::{Kind, RgbField, Value};
use crate::steps::Warning;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Abs,
    Sqrt,
    Fract,
    Floor,
    Ceil,
    Round,
    Sin,
    Cos,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Divide,
    Power,
    Min,
    Max,
    Modulo,
    /// Angle of the way to (b, a) in radians.
    Atan2,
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

/// How the strength of an extended shape drops on its way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Falloff {
    None,
    Linear,
    Smooth,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extend {
    /// In shorter-side units.
    pub length: f32,
    pub degrees: f32,
    pub falloff: Falloff,
    /// Give the way travelled, 0 to 1, instead of the shape.
    pub distance: bool,
}

/// A directional blur beyond the plain one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Smear {
    pub radius: f32,
    pub degrees: f32,
    pub samples: u8,
    pub one_way: bool,
}

/// How stamps read their patterns and masks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StampFilter {
    /// Four nearest source texels. Fine detail aliases on small stamps.
    Bilinear,
    /// Average of the source under each texel, with the pattern weighted by its mask.
    Area,
    /// One source texel, unmixed. Labels and hard masks keep their exact values.
    Nearest,
    /// Sixteen nearest source texels, sharper than bilinear. Can overshoot.
    Bicubic,
    /// `Area`, and stamps smaller than a texel grow to one and get fainter by as much, so
    /// that none falls between two texels.
    Fine,
}

/// How a stamp meets what is already there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StampBlend {
    /// Later stamps cover earlier ones.
    Over,
    /// The higher value wins, so piled pieces cut into each other.
    Max,
    /// Values add up.
    Add,
    /// The lower value wins: dents and holes that cut into each other.
    Min,
    /// Values are taken away.
    Subtract,
}

/// What a series of stamps is ordered or chosen by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StampOrder {
    Random,
    Order,
    Column,
    Row,
    Map,
    Reverse,
    Size,
}

/// Where a map must be high for a stamp to stay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StampTest {
    Center,
    /// Everywhere under the stamp.
    Inside,
    /// Anywhere under the stamp.
    Touching,
}

/// A number that every stamp has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StampValue {
    Order,
    Column,
    Row,
    X,
    Y,
    Size,
    Turn,
    Level,
    Variant,
}

/// One change to every stamp of a layout. Pairs are sideways and down; lengths count in
/// cells of a grid, or in tiles on other layouts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LayoutChange {
    Move {
        shift: [f32; 2],
        /// Odd rows sideways and odd columns down.
        stagger: [f32; 2],
        /// Full range of a random move per stamp.
        jitter: [f32; 2],
        /// The same, shared by a whole row or column.
        slide: [f32; 2],
        /// Move where the map is 1, towards `degrees`.
        distance: f32,
        degrees: f32,
        /// Move down the slope map.
        descend: f32,
    },
    Size {
        scale: [f32; 2],
        /// Share taken away at random, from both sides alike.
        random: f32,
        /// The same for width and height on their own.
        random_axis: [f32; 2],
        /// What the map scales: 0 both, 1 width, 2 height.
        axis: u8,
        /// Give up the shape of the cell.
        square: bool,
    },
    Turn {
        degrees: f32,
        random: f32,
        /// Random turns are multiples of this, if not zero.
        step: f32,
        /// Turn where the map is 1.
        map_degrees: f32,
        /// Share of stamps mirrored left to right and top to bottom.
        flip: [f32; 2],
    },
    Keep {
        above: f32,
        /// Share removed at random.
        random: f32,
        test: StampTest,
    },
    /// Which variant each stamp shows.
    Pick { by: StampOrder, count: u32 },
    /// What lies on top.
    Order { by: StampOrder },
    /// Brightness, or height, of the pattern.
    Level {
        level: f32,
        random: f32,
        by: Option<StampValue>,
    },
}

/// Scalar, linear color or tangent normal fields. Constants broadcast across the run domain;
/// they and whatever follows from them alone are stored as one value.
/// How stamps follow a path beyond their number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Along {
    /// Distance between stamps in tiles, instead of a number; 0 leaves the number.
    pub step: f32,
    /// The part of the path that is used, as shares of its length.
    pub part: [f32; 2],
    /// Factors on the size at the start and the end.
    pub scale: [f32; 2],
    /// Distance to the right of the path, seen along it, in tiles.
    pub side: f32,
    /// Largest random distance to either side.
    pub random_side: f32,
    /// Largest random turn either way, in degrees.
    pub random_turn: f32,
}
impl Default for Along {
    fn default() -> Self {
        Self {
            step: 0.,
            part: [0., 1.],
            scale: [1.; 2],
            side: 0.,
            random_side: 0.,
            random_turn: 0.,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Node {
    PixelProcessor {
        input: String,
        seed: u64,
        program: Vec<(crate::Instruction, f32)>,
        resample: u8,
    },
    PatternProcessor {
        input: String,
        counts: [u32; 2],
        seed: u64,
        program: Vec<(crate::Instruction, f32)>,
    },
    /// Unwrapped UV points; `closed` and `smooth` are 0 or 1.
    Path {
        closed: u8,
        smooth: u8,
        points: Vec<[f32; 2]>,
    },
    Stroke {
        path: String,
        width: f32,
        /// Factors on the width at the start and the end.
        ends: [f32; 2],
    },
    /// Continuous pattern along a path, with full UV width and whole repeats.
    CurveMap {
        path: String,
        pattern: String,
        width: f32,
        repeats: u32,
    },
    /// Stamps evenly spaced by arc length; `align` 1 follows the tangent, 0 does not.
    CurveLayout {
        path: String,
        seed: u64,
        count: u32,
        min: f32,
        max: f32,
        align: u8,
        along: Along,
    },
    GridLayout {
        counts: [u32; 2],
        seed: u64,
        stagger: f32,
        jitter: f32,
        scale: f32,
        degrees: f32,
        density: Option<String>,
        size_map: Option<String>,
        rotation_map: Option<String>,
    },
    ScatterLayout {
        seed: u64,
        count: u32,
        min: f32,
        max: f32,
        degrees: f32,
        density: Option<String>,
    },
    /// Stamps that keep a distance, the largest placed first.
    PackedLayout {
        seed: u64,
        count: u32,
        min: f32,
        max: f32,
        degrees: f32,
        gap: f32,
        small: f32,
        tight: f32,
        density: Option<String>,
        size_map: Option<String>,
    },
    /// Rings of stamps around the middle of the tile. Radii and size in tiles.
    RingLayout {
        rings: u32,
        count: u32,
        size: f32,
        radius: [f32; 2],
        /// 0 puts `count` on every ring, 1 as many as fit its length.
        even: f32,
        stagger: f32,
        /// 1 joins the rings into one spiral.
        spiral: f32,
        /// Degrees from the first ring to one past the last.
        twist: f32,
        start: f32,
        arc: f32,
        upright: bool,
        seed: u64,
    },
    AdjustLayout {
        layout: String,
        map: Option<String>,
        /// Height map that stamps move or turn along.
        slope: Option<String>,
        seed: u64,
        change: LayoutChange,
    },
    /// A number of each stamp, painted on the pieces of the same layout.
    ReadStamps {
        layout: String,
        pieces: String,
        what: StampValue,
    },
    Splatter {
        layout: String,
        background: String,
        patterns: Vec<(String, Option<String>)>,
        filter: StampFilter,
        blend: StampBlend,
        /// Up to this share of each stamp's brightness is taken away at random.
        vary: f32,
    },
    /// The stamp that shows through `blend: Max`, as a region.
    StampTops {
        layout: String,
        patterns: Vec<(String, Option<String>)>,
        filter: StampFilter,
        vary: f32,
    },
    /// Visible part of each stamp as a region. One optional mask per variant.
    StampRegions {
        layout: String,
        masks: Vec<Option<String>>,
        filter: StampFilter,
    },
    Bitmap(crate::Bitmap),
    Constant(f32),
    Rgb([f32; 3]),
    GradientMap {
        input: String,
        low: String,
        high: String,
    },
    /// The share of the tile that is darker.
    Equalize {
        input: String,
    },
    /// Every control is a gray field, so that masks can steer it.
    ColorAdjust {
        input: String,
        /// Hue, saturation, temperature, contrast and lightness.
        by: [Option<String>; 5],
    },
    /// Colors of `to`, given out by the order of brightness.
    MatchColor {
        input: String,
        to: String,
        amount: Option<String>,
    },
    Channel {
        input: String,
        component: u8,
    },
    RgbChannels {
        red: String,
        green: String,
        blue: String,
    },
    NormalEncode {
        input: String,
        flip_y: bool,
    },
    NormalDecode {
        input: String,
        flip_y: bool,
    },
    NormalCombine {
        base: String,
        detail: String,
    },
    SobelNormal {
        input: String,
        scale: f32,
    },
    Normal {
        input: String,
        scale: f32,
    },
    AspectRelief {
        input: String,
        scale: f32,
        aspect: f32,
        ao: bool,
    },
    Ao {
        input: String,
        scale: f32,
    },
    Curvature {
        input: String,
        scale: f32,
    },
    /// Edges and hollows about as wide as `radius`; .5 is flat.
    Convexity {
        input: String,
        radius: f32,
        scale: f32,
        aspect: f32,
    },
    /// Soft contact shadow from obstacles within `radius`; 1 is open.
    Occlusion {
        input: String,
        radius: f32,
        scale: f32,
        aspect: f32,
    },
    /// A piece for `Pile`: its outline is a mask or a path, whichever the shape needs.
    Solid {
        shape: crate::SolidShape,
        seed: u64,
        outline: Option<String>,
        relief: Option<String>,
    },
    /// Two solids as one; x, y, z, size and degrees of the second.
    SolidJoin {
        a: String,
        b: String,
        place: [f32; 5],
    },
    /// Pieces that fall on a gray ground or on an earlier pile.
    Pile {
        layout: String,
        onto: String,
        solids: Vec<String>,
        plan: crate::PilePlan,
    },
    /// Strands on a gray ground or on an earlier pile.
    Fibers {
        onto: String,
        density: Option<String>,
        flow: Option<String>,
        long: Option<String>,
        plan: crate::Fibers,
        samples: u32,
    },
    /// Where a color is close to another.
    ColorMask {
        input: String,
        pick: String,
        tolerance: f32,
        soft: f32,
    },
    /// A model from another program.
    Model(Arc<crate::Model>),
    ModelRead {
        model: String,
        input: Option<String>,
        read: crate::ModelRead,
    },
    PileMap {
        pile: String,
        show: crate::PileShow,
        full: f32,
        fill: f32,
    },
    PilePieces(String),
    /// Pictures that lie on the pieces, one for each solid.
    PilePaint {
        pile: String,
        back: String,
        pictures: Vec<String>,
    },
    /// Red where water ran, green where it stood, blue where it dried.
    Runoff {
        input: String,
        source: Option<String>,
        plan: crate::Runoff,
    },
    /// Bright marks dragged one way, fading over `length`.
    Streak {
        input: String,
        length: f32,
        degrees: f32,
    },
    Noise(Noise),
    Gradient,
    Vertical,
    Random {
        x: String,
        y: String,
        seed: u64,
    },
    GradientNoise {
        seed: u64,
        periods: [u32; 2],
        octaves: u8,
    },
    /// Layered noise from jittered points, without lattice alignment.
    Fractal {
        seed: u64,
        periods: [u32; 2],
        octaves: u8,
        roughness: f32,
        style: crate::FractalStyle,
    },
    Voronoi {
        seed: u64,
        periods: [u32; 2],
        jitter: f32,
        output: crate::VoronoiOutput,
    },
    Sample {
        input: String,
        x: String,
        y: String,
        resample: u8,
    },
    AspectNormal {
        input: String,
        scale: f32,
        aspect: f32,
        sobel: bool,
    },
    Wave {
        cycles: [u32; 2],
        phase: f32,
    },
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
    LineDistance {
        input: String,
        cap: f32,
    },
    KnitLoops {
        x: String,
        y: String,
        purl: Option<String>,
        loops: crate::Loops,
        output: crate::KnitOutput,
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
    AxialEdges {
        input: String,
        width: u8,
        tolerance: f32,
    },
    SlopeWarp {
        input: String,
        guide: String,
        amount: f32,
        resample: u8,
    },
    SlopeExtrema {
        input: String,
        guide: String,
        radius: f32,
        samples: u8,
        mode: Extremum,
        resample: u8,
    },
    SlopeBlur {
        input: String,
        guide: String,
        radius: f32,
        samples: u8,
        resample: u8,
    },
    HistogramScan {
        input: String,
        position: f32,
        width: f32,
    },
    FloodFill {
        input: String,
        diagonal: bool,
    },
    /// One region for each whole number of a field.
    IdRegions {
        input: String,
    },
    RegionArea {
        input: String,
    },
    RegionStat {
        input: String,
        source: String,
        mode: crate::RegionStatistic,
    },
    RegionGradient {
        input: String,
        degrees: f32,
    },
    /// `RegionGradient` with a direction and a slope of its own for each region.
    RegionTilt {
        input: String,
        map: Option<String>,
        slope: Option<String>,
        steer: crate::RegionSteer,
    },
    RegionValue {
        input: String,
        what: crate::RegionNumber,
    },
    RegionColor {
        input: String,
        color: Option<String>,
        plan: crate::RegionColors,
    },
    /// `RegionMap` with patterns to choose from, each turned, sized and moved by region.
    RegionLaid {
        input: String,
        patterns: Vec<String>,
        /// Turn, scale, shift along x and y, choice of pattern, and lift.
        maps: Vec<Option<String>>,
        plan: crate::RegionFit,
    },
    RegionMap {
        input: String,
        pattern: String,
        resample: u8,
    },
    RegionRandom {
        input: String,
        seed: u64,
    },
    Shape(crate::Shape),
    /// Words or shapes of an SVG file.
    Drawn {
        drawing: Arc<crate::Drawing>,
        place: crate::Placement,
        output: crate::DrawingOutput,
    },
    /// Curve `index` of a drawing, counted from 1.
    DrawnPath {
        drawing: Arc<crate::Drawing>,
        index: u32,
        place: crate::Placement,
    },
    FillPath {
        path: String,
    },
    Picture {
        picture: Arc<crate::Picture>,
        place: crate::Placement,
        plan: crate::PictureUse,
    },
    Cube(crate::Cube),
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
    /// The smaller or larger of two fields with a round join instead of a crease.
    SmoothExtremum {
        a: String,
        b: String,
        /// Difference below which they flow into each other.
        soft: f32,
        larger: bool,
    },
    HeightMask {
        a: String,
        b: String,
        mask: String,
        contrast: f32,
    },
    NormalMix {
        a: String,
        b: String,
        mask: String,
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
        resample: u8,
    },
    /// `DirectionalBlur` one way, by a map, or both.
    Smear {
        input: String,
        map: Option<String>,
        plan: Smear,
        resample: u8,
    },
    Extend {
        input: String,
        map: Option<String>,
        mask: Option<String>,
        plan: Extend,
    },
    DirectionalBlur {
        input: String,
        radius: f32,
        degrees: f32,
        samples: u8,
        extrema: Option<Extremum>,
        resample: u8,
    },
    FlowWarp {
        input: String,
        x: String,
        y: String,
        amount: f32,
        steps: u8,
        resample: u8,
    },
    DirectionalWarp {
        input: String,
        map: String,
        amount: f32,
        degrees: f32,
        resample: u8,
    },
    Copy(String),
    /// Symbolic field for type-checking a standalone definition.
    Input(Kind),
    /// A typed alias; checked again whenever the source changes.
    Socket(String, Kind),
    Invert(String),
    /// Round to what a file of that depth holds. Set by `bits=` on any call.
    Precision {
        input: String,
        depth: crate::Depth,
        /// Color that is not to be seen, such as packed channels: no sRGB curve.
        data: bool,
    },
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
    /// `Smoothstep` with edges that differ from place to place.
    SmoothstepBy {
        input: String,
        low: String,
        high: String,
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
        /// Share of a step over which its edge rises.
        soft: f32,
    },
    AutoLevels {
        input: String,
    },
    HistogramRange {
        input: String,
        low: f32,
        high: f32,
    },
    HistogramCompress {
        input: String,
        low: f32,
        high: f32,
    },
    HistogramBand {
        input: String,
        low: f32,
        high: f32,
        feather: f32,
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

/// Visit every input name in a fixed order, by shared or mutable reference.
macro_rules! visit_inputs {
    ($node:expr, $visit:expr) => {{
        let mut visit = $visit;
        match $node {
            Node::Path { .. }
            | Node::Bitmap(_)
            | Node::Constant(_)
            | Node::Rgb(_)
            | Node::Noise(_)
            | Node::Vertical
            | Node::GradientNoise { .. }
            | Node::Fractal { .. }
            | Node::Voronoi { .. }
            | Node::Gradient
            | Node::Wave { .. }
            | Node::Cells { .. }
            | Node::Shape(_)
            | Node::Drawn { .. }
            | Node::DrawnPath { .. }
            | Node::Picture { .. }
            | Node::Cube(_)
            | Node::Model(_)
            | Node::Circle { .. }
            | Node::RoundedBox { .. }
            | Node::Fbm { .. }
            | Node::Input(_) => {}
            Node::GridLayout {
                density,
                size_map,
                rotation_map,
                ..
            } => {
                for key in [density, size_map, rotation_map].into_iter().flatten() {
                    visit(key);
                }
            }
            Node::ScatterLayout { density, .. } => {
                if let Some(density) = density {
                    visit(density);
                }
            }
            Node::PackedLayout {
                density, size_map, ..
            } => {
                for key in [density, size_map].into_iter().flatten() {
                    visit(key);
                }
            }
            Node::RingLayout { .. } => {}
            Node::AdjustLayout {
                layout, map, slope, ..
            } => {
                visit(layout);
                for key in [map, slope].into_iter().flatten() {
                    visit(key);
                }
            }
            Node::ReadStamps { layout, pieces, .. } => {
                visit(layout);
                visit(pieces);
            }
            Node::Splatter {
                layout,
                background,
                patterns,
                ..
            } => {
                visit(layout);
                visit(background);
                for (pattern, mask) in patterns {
                    visit(pattern);
                    if let Some(mask) = mask {
                        visit(mask);
                    }
                }
            }
            Node::StampTops {
                layout, patterns, ..
            } => {
                visit(layout);
                for (pattern, mask) in patterns {
                    visit(pattern);
                    if let Some(mask) = mask {
                        visit(mask);
                    }
                }
            }
            Node::StampRegions { layout, masks, .. } => {
                visit(layout);
                for mask in masks {
                    if let Some(mask) = mask {
                        visit(mask);
                    }
                }
            }
            Node::GradientStops { input, stops } => {
                visit(input);
                for (_, color) in stops {
                    visit(color);
                }
            }
            Node::AdvancedBevel {
                input, width_map, ..
            } => {
                visit(input);
                if let Some(width_map) = width_map {
                    visit(width_map);
                }
            }
            Node::RegionTilt {
                input, map, slope, ..
            } => {
                visit(input);
                for key in [map, slope].into_iter().flatten() {
                    visit(key);
                }
            }
            Node::Smear { input, map, .. } => {
                visit(input);
                if let Some(map) = map {
                    visit(map);
                }
            }
            Node::Extend {
                input, map, mask, ..
            } => {
                visit(input);
                for key in [map, mask].into_iter().flatten() {
                    visit(key);
                }
            }
            Node::RegionColor { input, color, .. } => {
                visit(input);
                if let Some(color) = color {
                    visit(color);
                }
            }
            Node::RegionLaid {
                input,
                patterns,
                maps,
                ..
            } => {
                visit(input);
                for pattern in patterns {
                    visit(pattern);
                }
                for map in maps {
                    if let Some(map) = map {
                        visit(map);
                    }
                }
            }
            Node::Solid {
                outline, relief, ..
            } => {
                for key in [outline, relief].into_iter().flatten() {
                    visit(key);
                }
            }
            Node::SolidJoin { a, b, .. } => {
                for key in [a, b] {
                    visit(key);
                }
            }
            Node::Pile {
                layout,
                onto,
                solids,
                ..
            } => {
                for key in [layout, onto].into_iter().chain(solids) {
                    visit(key);
                }
            }
            Node::Fibers {
                onto,
                density,
                flow,
                long,
                ..
            } => {
                visit(onto);
                for key in [density, flow, long].into_iter().flatten() {
                    visit(key);
                }
            }
            Node::PileMap { pile, .. } | Node::PilePieces(pile) => visit(pile),
            Node::ModelRead { model, input, .. } => {
                visit(model);
                if let Some(input) = input {
                    visit(input);
                }
            }
            Node::PilePaint {
                pile,
                back,
                pictures,
            } => {
                for key in [pile, back].into_iter().chain(pictures) {
                    visit(key);
                }
            }
            Node::Runoff { input, source, .. } => {
                for key in [input].into_iter().chain(source) {
                    visit(key);
                }
            }
            Node::ColorAdjust { input, by } => {
                visit(input);
                for key in by.into_iter().flatten() {
                    visit(key);
                }
            }
            Node::MatchColor { input, to, amount } => {
                for key in [input, to].into_iter().chain(amount) {
                    visit(key);
                }
            }
            Node::GradientMap {
                low: a,
                high: b,
                input: c,
            }
            | Node::RgbChannels {
                red: a,
                green: b,
                blue: c,
            }
            | Node::SmoothstepBy {
                input: a,
                low: b,
                high: c,
            }
            | Node::HeightMask { a, b, mask: c, .. }
            | Node::NormalMix { a, b, mask: c }
            | Node::Blend { a, b, mask: c }
            | Node::BlendMode { a, b, mask: c, .. }
            | Node::FlowWarp {
                input: a,
                x: b,
                y: c,
                ..
            }
            | Node::Sample {
                input: a,
                x: b,
                y: c,
                ..
            }
            | Node::Warp {
                input: a,
                x: b,
                y: c,
                ..
            } => {
                visit(a);
                visit(b);
                visit(c);
            }
            Node::DirectionalWarp {
                input: a, map: b, ..
            }
            | Node::SlopeWarp {
                input: a, guide: b, ..
            }
            | Node::SlopeExtrema {
                input: a, guide: b, ..
            }
            | Node::SlopeBlur {
                input: a, guide: b, ..
            }
            | Node::RegionStat {
                input: a,
                source: b,
                ..
            }
            | Node::RegionMap {
                input: a,
                pattern: b,
                ..
            }
            | Node::ColorMask {
                input: a, pick: b, ..
            }
            | Node::NearestSource { mask: a, source: b }
            | Node::NormalCombine { base: a, detail: b }
            | Node::CurveMap {
                path: a,
                pattern: b,
                ..
            }
            | Node::Subtract(a, b)
            | Node::Add(a, b)
            | Node::Multiply(a, b)
            | Node::Random { x: a, y: b, .. }
            | Node::SmoothExtremum { a, b, .. }
            | Node::Binary { a, b, .. } => {
                visit(a);
                visit(b);
            }
            Node::KnitLoops { x, y, purl, .. } => {
                visit(x);
                visit(y);
                if let Some(purl) = purl {
                    visit(purl);
                }
            }
            Node::PixelProcessor { input, .. }
            | Node::PatternProcessor { input, .. }
            | Node::Stroke { path: input, .. }
            | Node::FillPath { path: input }
            | Node::CurveLayout { path: input, .. }
            | Node::Channel { input, .. }
            | Node::NormalEncode { input, .. }
            | Node::NormalDecode { input, .. }
            | Node::SobelNormal { input, .. }
            | Node::AspectNormal { input, .. }
            | Node::Normal { input, .. }
            | Node::AspectRelief { input, .. }
            | Node::Ao { input, .. }
            | Node::Curvature { input, .. }
            | Node::Convexity { input, .. }
            | Node::Occlusion { input, .. }
            | Node::Streak { input, .. }
            | Node::Levels { input, .. }
            | Node::Distance { input, .. }
            | Node::LineDistance { input, .. }
            | Node::Bevel { input, .. }
            | Node::EdgeDetect { input }
            | Node::AxialEdges { input, .. }
            | Node::HistogramScan { input, .. }
            | Node::FloodFill { input, .. }
            | Node::IdRegions { input }
            | Node::RegionValue { input, .. }
            | Node::RegionArea { input }
            | Node::RegionGradient { input, .. }
            | Node::RegionRandom { input, .. }
            | Node::DirectionalBlur { input, .. }
            | Node::Blur { input, .. }
            | Node::Socket(input, _)
            | Node::Copy(input)
            | Node::Invert(input)
            | Node::Precision { input, .. }
            | Node::Clamp { input, .. }
            | Node::Unary { input, .. }
            | Node::Smoothstep { input, .. }
            | Node::Remap { input, .. }
            | Node::Quantize { input, .. }
            | Node::AutoLevels { input }
            | Node::Equalize { input }
            | Node::HistogramRange { input, .. }
            | Node::HistogramCompress { input, .. }
            | Node::HistogramBand { input, .. }
            | Node::HistogramSelect { input, .. }
            | Node::Curve { input, .. }
            | Node::Grayscale { input }
            | Node::Transform2D { input, .. }
            | Node::Translate { input, .. }
            | Node::Rotate { input, .. }
            | Node::Scale { input, .. }
            | Node::Mirror { input, .. }
            | Node::Symmetry { input, .. }
            | Node::Skew { input, .. }
            | Node::Polar { input, .. }
            | Node::Cartesian { input, .. }
            | Node::Tile { input, .. }
            | Node::Crop { input, .. } => visit(input),
        }
    }};
}

impl Node {
    /// Whether a small change of its inputs can change all of it: see `still_size`.
    fn falls(&self) -> bool {
        matches!(self, Self::Pile { .. } | Self::Runoff { .. })
    }
    pub(crate) fn inputs(&self) -> impl Iterator<Item = &str> {
        let mut names = Vec::new();
        visit_inputs!(self, |name| names.push(String::as_str(name)));
        names.into_iter()
    }
    pub(crate) fn inputs_mut(&mut self) -> Vec<&mut String> {
        let mut names = Vec::new();
        visit_inputs!(self, |name| names.push(name));
        names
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
    pub name: Arc<str>,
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
    /// Whether the document itself holds this stage, not a graph it calls.
    pub fn written_here(&self) -> bool {
        self.origin.as_ref().is_none_or(|o| o.graph.is_none())
    }
    pub fn warning(&self, kind: &'static str, message: String) -> Warning {
        let origin = self.origin.as_ref();
        Warning {
            node: binding(&self.name).split('#').next().unwrap().into(),
            call: origin.and_then(|o| o.call).map(Into::into),
            line: origin.map(|o| o.line),
            kind,
            message,
        }
    }
    pub fn error(&self, cause: Error) -> Error {
        Error::Node(Box::new(match &self.origin {
            Some(origin) => origin.error(&self.name, cause),
            None => NodeError {
                node: self.name.to_string(),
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
    indices: HashMap<Arc<str>, usize>,
    pub(crate) kinds: Vec<Kind>,
    /// The caller pushed a setting to an end of its range. What that empties or fills is
    /// the effect of the setting, not a mistake.
    pub(crate) extreme: bool,
    /// Which set of maps of a model is made, and whether there are more. Each shows a part
    /// of the model only, so a mask that is empty there is no mistake.
    pub(crate) set: usize,
    pub(crate) several: bool,
}

/// `evaluate` retains targets and ancestors; `evaluate_outputs` retains targets only.
#[derive(Debug)]
pub struct Run<'a> {
    pub(crate) fields: HashMap<&'a str, Arc<Value>>,
    hits: usize,
    order: Vec<&'a str>,
    warnings: Vec<Warning>,
    /// Depths that visited steps ask for.
    depths: HashMap<&'a str, Depth>,
    /// Tile that steps reading their own place are rendered for; [0, 0] is the tile itself.
    pub(crate) origin: [f64; 2],
    /// Size of the tile in texels.
    dims: [u32; 2],
    /// What decides the way of pieces and drops in this run, made at `still_size`.
    pub(crate) still: Option<Box<Run<'a>>>,
}
impl<'a> Run<'a> {
    pub(crate) fn of(fields: HashMap<&'a str, Arc<Value>>) -> Self {
        Self {
            fields,
            order: Vec::new(),
            hits: 0,
            warnings: Vec::new(),
            depths: HashMap::new(),
            origin: [0.; 2],
            dims: [0; 2],
            still: None,
        }
    }
    /// The depth that the graph sets for a step, also through aliases. `None` means that
    /// it sets none: the step is a full 32-bit float.
    pub fn depth(&self, name: &str) -> Option<Depth> {
        self.depths.get(name).copied()
    }
    pub(crate) fn contains(&self, name: &str) -> bool {
        self.fields.contains_key(name)
    }
    pub fn get(&self, name: &str) -> Option<&Field> {
        self.fields.get(name)?.gray()
    }
    /// A flood fill result, also through aliases, sockets and graph outputs.
    pub fn region(&self, name: &str) -> Option<&Regions> {
        match self.fields.get(name)?.as_ref() {
            Value::Region(regions) => Some(regions),
            _ => None,
        }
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
    /// For kind-checked layout inputs only.
    pub(crate) fn layout(&self, name: &str) -> &[crate::scatter::Stamp] {
        match self.fields[name].as_ref() {
            Value::Layout(stamps) => stamps,
            _ => unreachable!("layout input checked on insert"),
        }
    }
    /// For kind-checked solid inputs only.
    pub(crate) fn solid(&self, name: &str) -> &crate::solid::Solid {
        match self.fields[name].as_ref() {
            Value::Solid(solid) => solid,
            _ => unreachable!("solid input checked on insert"),
        }
    }
    /// For kind-checked pile inputs only.
    pub(crate) fn pile(&self, name: &str) -> &crate::solid::Pile {
        match self.fields[name].as_ref() {
            Value::Pile(pile) => pile,
            _ => unreachable!("pile input checked on insert"),
        }
    }
    /// For kind-checked model inputs only.
    pub(crate) fn model(&self, name: &str) -> &crate::model::Atlas {
        match self.fields[name].as_ref() {
            Value::Model(atlas) => atlas,
            _ => unreachable!("model input checked on insert"),
        }
    }
    /// Steps of the document that came out blank although their inputs vary, such as a
    /// mask that is 0 everywhere. Lists where it starts, not everything that follows;
    /// behind a cached value, that is the cached step.
    pub fn warnings(&self) -> &[Warning] {
        &self.warnings
    }
    /// Visited names whose value was cached before this run. `evaluate` visits every
    /// ancestor; `Session::evaluate_outputs` stops at cached values.
    pub fn hits(&self) -> usize {
        self.hits
    }
    pub fn evaluated_count(&self) -> usize {
        self.order.len()
    }
    /// Visited names that were not cached before this run, in order. Names for the same
    /// value, such as aliases or repeated expressions, are listed but share its result.
    pub fn evaluated(&self) -> &[&'a str] {
        &self.order
    }
}

/// Texels from which steps are worked off in groups. Smaller tiles fit the cache anyway.
const GROUP_MIN: u64 = 256 * 256;
/// The size at which piles come to rest and drops find their way: that of the usual export,
/// in the proportions of the tile. One changed bit of the ground sends a piece or a drop
/// another way, and every later one after it, so maps of another size need the same ground.
fn still_size(dims: [u32; 2]) -> [u32; 2] {
    const LONGEST: u64 = 2048;
    let most = u64::from(dims[0].max(dims[1]));
    dims.map(|n| ((u64::from(n) * LONGEST + most / 2) / most).max(1) as u32)
}

/// Gray maps that steps may keep from being released while they wait.
const HELD_MAX: usize = 12;

/// One reader less for each input of a finished step. Values nobody reads go away.
fn release<'a>(node: &'a Node, uses: &mut HashMap<&'a str, usize>, run: &mut Run<'a>) {
    for input in node.inputs() {
        let count = uses.get_mut(input).expect("counted before the run");
        *count -= 1;
        if *count == 0 {
            run.fields.remove(input);
        }
    }
}

/// Steps in plan order that `Graph::finish` computes together.
#[derive(Default)]
struct Waiting<'a> {
    steps: Vec<(usize, &'a str, &'a Node)>,
    names: HashSet<&'a str>,
    /// How often these steps read each value.
    reads: HashMap<&'a str, usize>,
    /// Bytes of maps that are still there for these steps alone.
    held: usize,
}
impl<'a> Waiting<'a> {
    fn add(&mut self, step: (usize, &'a str, &'a Node), uses: &HashMap<&'a str, usize>, run: &Run) {
        for input in step.2.inputs() {
            let reads = self.reads.entry(input).or_default();
            *reads += 1;
            if *reads == uses[input]
                && let Some(value) = run.fields.get(input)
            {
                self.held += value.buffer_bytes();
            }
        }
        self.names.insert(step.1);
        self.steps.push(step);
    }
    /// Waiting saves a map per step but holds on to those it reads.
    fn full(&self, run: &Run) -> bool {
        let map = 4 * run.dims[0] as usize * run.dims[1] as usize;
        self.steps.len() >= 512 || self.held > HELD_MAX * map
    }
}

/// Warnings with the place of their step, and which values are blank.
#[derive(Default)]
struct Notes<'a> {
    found: Vec<(usize, Warning)>,
    blank: HashSet<&'a str>,
}
impl Notes<'_> {
    /// In the order of the text, with one note on a flat result per binding.
    fn into_warnings(mut self) -> Vec<Warning> {
        self.found.sort_by_key(|(i, _)| *i);
        let mut out: Vec<Warning> = Vec::new();
        for (_, warning) in self.found {
            let known = |w: &Warning| w.kind == "flat" && w.node == warning.node;
            if warning.kind != "flat" || !out.iter().any(known) {
                out.push(warning);
            }
        }
        out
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
        let (name, node) = (stage.name.as_ref(), stage.node.as_ref());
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
        let kind = node.kind(|k| match self.kind(k) {
            Kind::Region if !node.takes_regions() => Kind::Gray,
            kind => kind,
        })?;
        if let Node::Socket(k, expected) = node {
            match (expected, self.kind(k)) {
                (Kind::Gray, Kind::Region) => {}
                (expected, found) if *expected == found => {}
                (_, found) => {
                    return Err(Error::Composite(format!(
                        "expected {expected:?}, got {found:?} from {}",
                        binding(k)
                    )));
                }
            }
        }
        self.indices
            .insert(Arc::clone(&stage.name), self.nodes.len());
        self.kinds.push(kind);
        self.nodes.push(stage);
        Ok(())
    }
    /// Whether a step of this name exists.
    pub fn contains(&self, name: &str) -> bool {
        self.indices.contains_key(name)
    }
    pub(crate) fn position(&self, name: &str) -> Option<usize> {
        self.indices.get(name).copied()
    }
    pub(crate) fn kind(&self, name: &str) -> Kind {
        self.kinds[self.indices[name]]
    }
    /// See [`Run::depth`].
    pub(crate) fn depth(&self, name: &str) -> Option<Depth> {
        match self.node(name)?.as_ref() {
            Node::Copy(source) => self.depth(source),
            Node::Precision { depth, .. } => Some(*depth),
            _ => None,
        }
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
    /// `ids` names the content of each node for `cache`, in node order.
    /// Name every part that a model lacks before the first of these steps takes any time.
    fn parts_are_there(&self, plan: &[usize]) -> Result<(), Error> {
        let mut asked: Vec<(&Arc<crate::Model>, &Stage, Vec<&str>)> = vec![];
        for &i in plan {
            let Node::ModelRead {
                model,
                read: crate::ModelRead::Part(name),
                ..
            } = self.nodes[i].node.as_ref()
            else {
                continue;
            };
            let mut at = self.position(model);
            let found = loop {
                match at.map(|i| self.nodes[i].node.as_ref()) {
                    Some(Node::Copy(k) | Node::Socket(k, _)) => at = self.position(k),
                    Some(Node::Model(found)) => break Some(found),
                    _ => break None,
                }
            };
            let Some(found) = found else { continue };
            match asked.iter_mut().find(|(m, ..)| Arc::ptr_eq(m, found)) {
                Some((_, _, names)) => names.push(name),
                None => asked.push((found, &self.nodes[i], vec![name])),
            }
        }
        for (model, stage, names) in asked {
            if let Some(message) = model.lacks(&names) {
                return Err(stage.error(Error::Composite(message)));
            }
        }
        Ok(())
    }
    pub(crate) fn run(
        &self,
        targets: &[&str],
        width: u32,
        height: u32,
        cache: Option<(&[u64], &mut Cache)>,
        outputs_only: bool,
    ) -> Result<Run<'_>, Error> {
        if targets.is_empty() {
            return Err(Error::NoTargets);
        }
        let targets = targets
            .iter()
            .map(|name| self.index(name))
            .collect::<Result<Vec<_>, _>>()?;
        // Paths ignore resolution, so no kernel would otherwise reject an empty domain.
        if width == 0 || height == 0 {
            return Err(Error::InvalidExtent);
        }
        let (ids, cache) = cache.unzip();
        let key = |i: usize| {
            ids.map(|ids| Key {
                id: ids[i],
                dims: (self.kinds[i] != Kind::Path).then_some([width, height]),
            })
        };
        let cost = |i: usize| {
            if outputs_only && targets.contains(&i) {
                TARGET
            } else {
                self.nodes[i].node.traits().cost
            }
        };
        let hit = |i: usize| cache.as_deref()?.get(key(i)?);
        // Everything below a cached output is unnecessary.
        let plan = self.closure(&targets, |i| outputs_only && hit(i).is_some());
        let mut uses = HashMap::new();
        if outputs_only {
            for &i in &targets {
                uses.insert(self.nodes[i].name.as_ref(), 1usize);
            }
            for &i in plan.iter().filter(|&&i| hit(i).is_none()) {
                for input in self.nodes[i].node.inputs() {
                    *uses.entry(input).or_default() += 1;
                }
            }
        }
        // Nested graphs often ask for the same noise. Without a cache it is made once too,
        // and kept until the last step that has the same content.
        // The place of that step decides, not a count: aliases have the same content too, and
        // steps in a group store nothing.
        let mut shared: HashMap<u64, (usize, Option<Arc<Value>>)> = HashMap::new();
        if let Some(ids) = ids.filter(|_| outputs_only) {
            let mut once = HashMap::new();
            for &i in &plan {
                if self.nodes[i].node.traits().cost > 8
                    && hit(i).is_none()
                    && once.insert(ids[i], i).is_some()
                {
                    shared.insert(ids[i], (i, None));
                }
            }
        }
        // Stage the bookkeeping: failed runs must preserve the cache and its order.
        // A run of hits cannot fail and updates it in place below.
        let refresh = |cache: &mut Cache| {
            for i in self.closure(&targets, |_| false) {
                cache.touch(key(i).expect("cached run"), cost(i));
            }
        };
        let missing = plan.iter().any(|&i| hit(i).is_none());
        let mut staged = cache.as_deref().filter(|_| missing).cloned();
        if let Some(next) = &mut staged {
            refresh(next);
        }
        let mut run = Run::of(HashMap::new());
        run.dims = [width, height];
        for &i in &plan {
            let name = self.nodes[i].name.as_ref();
            if let Some(depth) = self.depth(name) {
                run.depths.insert(name, depth);
            }
        }
        let record = |staged: &mut Option<Cache>, done: Vec<(usize, Arc<Value>)>| {
            for (i, value) in done {
                if let Some((next, key)) = staged.as_mut().zip(key(i)) {
                    next.record(key, &value, cost(i));
                }
            }
        };
        self.parts_are_there(&plan)?;
        let mut looks: HashMap<usize, Seen> = HashMap::new();
        // Steps that wait for others to share one pass over the tile with them.
        let mut waiting = Waiting::default();
        let rest: Vec<usize> = plan.iter().copied().filter(|&i| hit(i).is_none()).collect();
        let group = outputs_only && u64::from(width) * u64::from(height) >= GROUP_MIN;
        for i in plan {
            let Stage { name, node, .. } = &self.nodes[i];
            if let Some(value) = hit(i) {
                run.hits += 1;
                run.fields.insert(name, Arc::clone(value));
                continue;
            }
            run.order.push(name);
            let repeated = staged.as_ref().and_then(|next| next.get(key(i)?));
            let same = ids.and_then(|ids| shared.get(&ids[i])?.1.as_ref());
            let ready = repeated.or(same).map(Arc::clone);
            if group && ready.is_none() && self.can_wait(i, &run, &waiting) {
                waiting.add((i, name, node), &uses, &run);
                if waiting.full(&run) {
                    let done = self.finish(&mut waiting, &mut run, &mut uses, &mut looks)?;
                    record(&mut staged, done);
                }
                continue;
            }
            if node.inputs().any(|input| waiting.names.contains(input)) {
                let done = self.finish(&mut waiting, &mut run, &mut uses, &mut looks)?;
                record(&mut staged, done);
            }
            if ready.is_none() && node.falls() && run.still.is_none() {
                let size = still_size(run.dims);
                if size != run.dims {
                    let names = self.still(&rest);
                    let cache = ids.zip(staged.as_mut());
                    let still = self.run(&names, size[0], size[1], cache, true)?;
                    run.still = Some(Box::new(still));
                }
            }
            let started = Instant::now();
            let made = ready.is_none();
            let value = match ready {
                Some(value) => value,
                None => match self.compute(i, width, height, &run) {
                    Ok(value) => value,
                    Err(e) => {
                        // A step that waits comes first in the text, and so does its error.
                        self.finish(&mut waiting, &mut run, &mut uses, &mut looks)?;
                        return Err(self.nodes[i].error(e));
                    }
                },
            };
            record(&mut staged, vec![(i, Arc::clone(&value))]);
            if let Some(id) = ids.map(|ids| ids[i])
                && let Some((last, kept)) = shared.get_mut(&id)
            {
                *kept = (i < *last).then(|| Arc::clone(&value));
            }
            let took = started.elapsed();
            if made {
                crate::timings::note(&self.nodes[i], run.dims, took);
            }
            looks.insert(i, self.see(i, &value, &run.fields, took));
            run.fields.insert(name, value);
            if outputs_only {
                release(node, &mut uses, &mut run);
            }
        }
        let done = self.finish(&mut waiting, &mut run, &mut uses, &mut looks)?;
        record(&mut staged, done);
        run.still = None;
        // Steps behind a kept value were not visited. What they showed is kept as well, so
        // that warnings do not depend on what was asked before.
        let mut notes = Notes::default();
        for i in self.closure(&targets, |_| false) {
            let before = || cache.as_deref()?.seen(key(i)?);
            if let Some(seen) = looks.get(&i).or_else(before) {
                self.watch(i, seen, &mut notes);
            }
        }
        run.warnings = notes.into_warnings();
        if let Some(next) = &mut staged {
            for (i, seen) in looks {
                next.see(key(i).expect("cached run"), seen);
            }
        }
        if let Some(cache) = cache {
            match staged {
                Some(next) => *cache = next,
                None => refresh(cache),
            }
        }
        Ok(run)
    }

    /// The steps that decide where the pieces of the piles in `plan` come to rest, and
    /// which way its drops run.
    fn still(&self, plan: &[usize]) -> Vec<&str> {
        let mut names = Vec::new();
        for &i in plan {
            let node = self.nodes[i].node.as_ref();
            let Node::Pile {
                layout,
                onto,
                solids,
                ..
            } = node
            else {
                if node.falls() {
                    names.extend(node.inputs());
                }
                continue;
            };
            names.extend([layout].into_iter().chain(solids).map(String::as_str));
            // An earlier pile brings along how it came to rest.
            let mut below = onto.as_str();
            while let Some(Node::Copy(source) | Node::Socket(source, _)) =
                self.node(below).map(Arc::as_ref)
            {
                below = source;
            }
            if !matches!(self.node(below).map(Arc::as_ref), Some(Node::Pile { .. })) {
                names.push(onto);
            }
        }
        names.sort_unstable();
        names.dedup();
        names
    }

    /// What a step shows that may deserve a warning, wherever it is written.
    fn see(
        &self,
        i: usize,
        value: &Value,
        fields: &HashMap<&str, Arc<Value>>,
        took: Duration,
    ) -> Seen {
        self.seen(i, value.blank(), fields, took)
    }
    fn seen(
        &self,
        i: usize,
        blank: Option<String>,
        fields: &HashMap<&str, Arc<Value>>,
        took: Duration,
    ) -> Seen {
        let uniform =
            |value: &Value| matches!(value, Value::Gray(f) if f.pixels().uniform().is_some());
        let node = self.nodes[i].node.as_ref();
        let outside = match node {
            Node::Precision { input, depth, .. } if *depth != Depth::Full => fields
                .get(input.as_str())
                .map_or(0., |value| precision::outside(value)),
            _ => 0.,
        };
        let meant = blank.is_some()
            && match node {
                // One place of a picture, read for the whole tile, is meant to be one value.
                Node::Sample { x, y, .. } => [x, y].iter().all(|k| {
                    let at = &fields[k.as_str()];
                    at.blank().is_some() || uniform(at)
                }),
                // Whoever says which part is meant knows that it is all of the model, or none.
                Node::ModelRead {
                    model,
                    read: crate::ModelRead::Part(name),
                    ..
                } => match fields[model.as_str()].as_ref() {
                    Value::Model(atlas) => atlas.model.renames(name),
                    _ => false,
                },
                // An even tile stays even on a model.
                Node::ModelRead { input: Some(k), .. } => uniform(&fields[k.as_str()]),
                _ => false,
            };
        Seen {
            blank,
            outside,
            meant,
            took,
        }
    }

    /// Note a blank value, and warn where the document's own text first produces one.
    fn watch<'a>(&'a self, i: usize, seen: &Seen, notes: &mut Notes<'a>) {
        let stage = &self.nodes[i];
        if !stage.written_here() {
            return;
        }
        let mut warn = |warning| notes.found.push((i, warning));
        if let Node::Precision { depth, .. } = stage.node.as_ref()
            && seen.outside > 0.005
        {
            let message = format!(
                "{:.0}% is outside 0..1 and bits={} cuts it off",
                (100. * seen.outside).max(1.),
                depth.bits()
            );
            warn(stage.warning("clipped", message));
        }
        if let Node::Drawn { drawing, .. } | Node::DrawnPath { drawing, .. } = stage.node.as_ref() {
            for note in drawing.notes() {
                warn(stage.warning("drawing", note.clone()));
            }
        }
        if let Node::Picture { picture, plan, .. } = stage.node.as_ref()
            && plan.output == crate::PictureOutput::Alpha
            && !picture.has_alpha()
        {
            let message = "the picture has no transparent parts, so this is its whole rectangle";
            warn(stage.warning("drawing", message.into()));
        }
        let Some(what) = &seen.blank else { return };
        let inherited = stage.node.inputs().any(|input| notes.blank.contains(input));
        notes.blank.insert(&stage.name);
        if self.extreme || self.several || seen.meant {
            return;
        }
        // Times a parameter at 0 is a control that is turned off, not a mistake.
        let off = |input: &String| {
            let stage = self.indices.get(input.as_str()).map(|&i| &self.nodes[i]);
            stage.is_some_and(|stage| {
                matches!(stage.node.as_ref(), Node::Constant(x) if *x == 0.)
                    && stage.origin.as_ref().is_some_and(|o| o.call == Some("$"))
            })
        };
        if let Node::Multiply(a, b) = stage.node.as_ref()
            && (off(a) || off(b))
        {
            return;
        }
        if !inherited {
            let message = format!("{what}, although its inputs vary");
            notes.found.push((i, stage.warning("flat", message)));
        }
    }

    /// Whether a step can join those that wait: it needs one texel of each input, and
    /// one of them varies.
    fn can_wait(&self, i: usize, run: &Run, waiting: &Waiting) -> bool {
        let node = self.nodes[i].node.as_ref();
        let waits = |input| waiting.names.contains(input);
        if matches!(node, Node::Copy(_) | Node::Socket(..))
            || matches!(node, Node::Precision { depth, .. } if *depth == Depth::Full)
        {
            return node.inputs().any(waits);
        }
        let plane = |kind| matches!(kind, Kind::Gray | Kind::Color | Kind::Normal);
        node.pointwise()
            && node.inputs().all(|input| plane(self.kind(input)))
            && (node.inputs().next().is_none()
                || (node.inputs()).any(|input| waits(input) || !run.fields[input].compact()))
    }

    /// Compute all steps that wait, keep what others still read and let go of the rest.
    /// Returns the values that were stored, for the cache.
    fn finish<'a>(
        &'a self,
        waiting: &mut Waiting<'a>,
        run: &mut Run<'a>,
        uses: &mut HashMap<&'a str, usize>,
        looks: &mut HashMap<usize, Seen>,
    ) -> Result<Vec<(usize, Arc<Value>)>, Error> {
        let mut done = Vec::new();
        let Waiting { steps, reads, .. } = std::mem::take(waiting);
        if steps.is_empty() {
            return Ok(done);
        }
        let started = Instant::now();
        let [width, height] = run.dims;
        let mut group = Group::new(run.dims, run.origin);
        // Place of each step in the group. Aliases have that of their source.
        let mut places: HashMap<&str, usize> = HashMap::new();
        for &(i, name, node) in &steps {
            let place = if node.pointwise() {
                let inputs = node.inputs().map(|input| match places.get(input) {
                    Some(&place) => Input::Step(place),
                    None => Input::Value(run.fields[input].as_ref()),
                });
                group.push(node, self.kinds[i], inputs)
            } else {
                places[node.inputs().next().expect("an alias")]
            };
            places.insert(name, place);
        }
        let read_later = |name: &str| uses[name] > reads.get(name).copied().unwrap_or(0);
        let mut keep: Vec<_> = (steps.iter())
            .filter(|(_, name, _)| read_later(name))
            .map(|(_, name, _)| places[name])
            .collect();
        keep.sort_unstable();
        keep.dedup();
        match group.run(&keep) {
            Ok((values, shown)) => {
                let took = started.elapsed() / steps.len() as u32;
                let values: HashMap<_, _> = (keep.into_iter())
                    .zip(values.into_iter().map(Arc::new))
                    .collect();
                for &(i, name, _) in &steps {
                    let place = places[name];
                    let look = match shown[place] {
                        Look::Varied => None,
                        Look::Same(value) => crate::pbr::blank(self.kinds[i], value),
                    };
                    looks.insert(i, self.seen(i, look, &run.fields, took));
                    crate::timings::note(&self.nodes[i], run.dims, took);
                    if read_later(name) {
                        let value = &values[&place];
                        done.push((i, Arc::clone(value)));
                        run.fields.insert(name, Arc::clone(value));
                    }
                }
            }
            // Once more, one after the other, to name the step that fails.
            Err(_) => {
                for &(i, name, _) in &steps {
                    let started = Instant::now();
                    let value = (self.compute(i, width, height, run))
                        .map_err(|e| self.nodes[i].error(e))?;
                    looks.insert(i, self.see(i, &value, &run.fields, started.elapsed()));
                    done.push((i, Arc::clone(&value)));
                    run.fields.insert(name, value);
                }
            }
        }
        for (_, _, node) in steps {
            release(node, uses, run);
        }
        Ok(done)
    }

    /// Unique targets and ancestors in topological order, not looking behind `stop`.
    pub(crate) fn closure(&self, targets: &[usize], stop: impl Fn(usize) -> bool) -> Vec<usize> {
        let mut stack = targets.to_vec();
        let mut needed = HashSet::new();
        while let Some(i) = stack.pop() {
            if needed.insert(i) && !stop(i) {
                stack.extend(self.nodes[i].node.inputs().map(|input| self.indices[input]));
            }
        }
        let mut plan: Vec<_> = needed.into_iter().collect();
        plan.sort_unstable();
        plan
    }

    pub(crate) fn compute(
        &self,
        i: usize,
        width: u32,
        height: u32,
        run: &Run<'_>,
    ) -> Result<Arc<Value>, Error> {
        let Stage { name, node, .. } = &self.nodes[i];
        // Gray consumers of regions read previews made just for them.
        let previews = self.previews(node, run);
        let run = previews.as_ref().unwrap_or(run);
        Ok(Arc::new(match node.as_ref() {
            Node::Bitmap(bitmap) => bitmap.render(width, height)?,
            Node::Input(Kind::Model) => {
                return Err(Error::Composite(format!(
                    "{name} is a model that has to be given: set {name}=FILE.glb"
                )));
            }
            Node::Input(_) => return Err(Error::Composite(format!("missing input {name}"))),
            Node::Precision {
                input,
                depth: Depth::Full,
                ..
            } => return Ok(Arc::clone(&run.fields[input.as_str()])),
            Node::Socket(key, _) | Node::Copy(key) => match run.fields[key.as_str()].as_ref() {
                Value::Region(r) if self.kinds[i] == Kind::Gray => Value::Gray(r.preview()),
                _ => return Ok(Arc::clone(&run.fields[key.as_str()])),
            },
            node => match node.texels(run) {
                Some(texels) => self.kernel(i, 1, 1, &texels)?.spread(width, height)?,
                None => self.kernel(i, width, height, run)?,
            },
        }))
    }

    fn previews<'a>(&self, node: &'a Node, run: &Run<'a>) -> Option<Run<'a>> {
        if node.takes_regions() || node.inputs().all(|k| self.kind(k) != Kind::Region) {
            return None;
        }
        let read = |key: &'a str| {
            let value = match run.fields[key].as_ref() {
                Value::Region(r) => Arc::new(Value::Gray(r.preview())),
                _ => Arc::clone(&run.fields[key]),
            };
            (key, value)
        };
        let mut previews = Run::of(node.inputs().map(read).collect());
        previews.origin = run.origin;
        Some(previews)
    }

    fn kernel(&self, i: usize, width: u32, height: u32, run: &Run<'_>) -> Result<Value, Error> {
        let node = self.nodes[i].node.as_ref();
        let gray = |k: &str| run.get(k).unwrap();
        if node.pointwise() {
            let mut group = Group::new([width, height], run.origin);
            let inputs = (node.inputs()).map(|input| Input::Value(run.fields[input].as_ref()));
            let place = group.push(node, self.kinds[i], inputs);
            let (mut values, _) = group.run(&[place])?;
            return Ok(values.pop().expect("one was asked for"));
        }
        Ok(match node.traits().family {
            Family::Source => unreachable!("resolved without a kernel"),
            Family::Precision => match node {
                Node::Precision { input, depth, data } => {
                    precision::round(&run.fields[input.as_str()], *depth, *data)?
                }
                _ => unreachable!("not a precision node"),
            },
            Family::Scalar => scalar(node, width, height, run)?,
            Family::Color => node.rgb_value(width, height, run)?,
            Family::Material if self.kinds[i] == Kind::Color => {
                node.rgb_value(width, height, run)?
            }
            Family::Material => Value::Gray(node.material(width, height, gray)?),
            Family::Relief => Value::Gray(node.relief(gray)?),
            Family::Shape => Value::Gray(match node {
                Node::Shape(shape) => shape.render(width, height)?,
                Node::Cube(cube) => cube.render(width, height)?,
                _ => unreachable!("not a shape"),
            }),
            Family::Drawing => crate::vector::evaluate(node, width, height, run)?,
            Family::Organic => Value::Gray(node.organic(width, height)?),
            Family::Stone => match node {
                Node::NearestSource { mask, source } => {
                    crate::stone::nearest_source(gray(mask), &run.fields[source.as_str()])?
                }
                _ => Value::Gray(node.stone(width, height, gray)?),
            },
            Family::Drag => crate::drag::evaluate(node, run)?,
            Family::Region => crate::region::evaluate(node, run)?,
            Family::Solid => crate::solid::evaluate(node, width, height, run)?,
            Family::Model => crate::model::evaluate(node, width, height, run, self.set)?,
            Family::Flow => crate::runoff::evaluate(node, width, height, run)?,
            Family::Tint => crate::tint::evaluate(node, width, height, run)?,
            Family::Adjust => crate::adjust::evaluate(node, width, height, run)?,
            Family::Transform => crate::transform::evaluate(node, width, height, run)?,
            Family::Path => crate::path::evaluate(node, width, height, run)?,
            Family::Scatter => node.scatter(width, height, run)?,
        })
    }
}

fn scalar(node: &Node, width: u32, height: u32, run: &Run) -> Result<Value, Error> {
    let gray = |k: &str| run.get(k).unwrap();
    let field = match node {
        Node::PixelProcessor {
            input,
            seed,
            program,
            ..
        } => {
            let filter = node.filter();
            crate::processor::pixels(
                gray(input),
                [width, height],
                run.origin,
                *seed,
                program,
                filter,
            )?
        }
        Node::Ao { input, scale } | Node::Curvature { input, scale } => {
            crate::pbr::relief(gray(input), *scale, 1., matches!(node, Node::Ao { .. }))?
        }
        Node::AspectRelief {
            input,
            scale,
            aspect,
            ao,
        } => crate::pbr::relief(gray(input), *scale, *aspect, *ao)?,
        Node::FloodFill { input, diagonal } => {
            return Ok(Value::Region(Regions::fill(gray(input), *diagonal)?));
        }
        Node::IdRegions { input } => {
            return Ok(Value::Region(Regions::by_number(gray(input))?));
        }
        Node::GradientNoise {
            seed,
            periods,
            octaves,
        } => crate::gradient::render(width, height, *seed, *periods, *octaves)?,
        Node::Noise(noise) => noise.render(width, height)?,
        Node::Constant(x) => Field::generate(width, height, |_| *x)?,
        _ => unreachable!("not a scalar operation"),
    };
    Ok(Value::Gray(field))
}

#[cfg(test)]
mod tests;
