use crate::{Error, Field, Node};

impl Node {
    // Every f32 parameter, so that content identity can tell signed zeros apart.
    pub(crate) fn parameters(&self) -> Vec<f32> {
        use Node::*;
        match self {
            Path { points, .. } => points.as_flattened().to_vec(),
            PixelProcessor { program, .. } | PatternProcessor { program, .. } => {
                program.iter().map(|p| p.1).collect()
            }
            CurveMap { width, .. } => vec![*width],
            Stroke { width, ends, .. } => vec![*width, ends[0], ends[1]],
            CurveLayout {
                min, max, along, ..
            } => [
                *min,
                *max,
                along.step,
                along.side,
                along.random_side,
                along.random_turn,
            ]
            .into_iter()
            .chain(along.part)
            .chain(along.scale)
            .collect(),
            GridLayout {
                stagger,
                jitter,
                scale,
                degrees,
                ..
            } => vec![*stagger, *jitter, *scale, *degrees],
            ScatterLayout {
                min, max, degrees, ..
            } => vec![*min, *max, *degrees],
            PackedLayout {
                min,
                max,
                degrees,
                gap,
                small,
                tight,
                ..
            } => vec![*min, *max, *degrees, *gap, *small, *tight],
            Solid { shape, .. } => shape.numbers(),
            SolidJoin { place, .. } => place.to_vec(),
            Pile { plan: p, .. } => {
                vec![p.scale, p.tilt, p.sink, p.steady, p.lean, p.settle, p.flip]
            }
            Fibers { plan, .. } => plan.numbers(),
            PileMap { full, fill, .. } => vec![*full, *fill],
            PilePieces(_) | PilePaint { .. } | Model(_) => vec![],
            ModelRead { read, .. } => read.numbers(),
            ColorMask {
                tolerance, soft, ..
            } => vec![*tolerance, *soft],
            Runoff { plan: p, .. } => vec![
                p.scale, p.length, p.drop, p.fall, p.degrees, p.join, p.aspect,
            ],
            RingLayout {
                size,
                radius: [inner, outer],
                even,
                stagger,
                spiral,
                twist,
                start,
                arc,
                ..
            } => vec![
                *size, *inner, *outer, *even, *stagger, *spiral, *twist, *start, *arc,
            ],
            AdjustLayout { change, .. } => change.numbers(),
            ReadStamps { .. } => vec![],
            AspectRelief { scale, aspect, .. } | AspectNormal { scale, aspect, .. } => {
                vec![*scale, *aspect]
            }
            Rgb([r, g, b]) => vec![*r, *g, *b],
            SobelNormal { scale, .. }
            | Normal { scale, .. }
            | Ao { scale, .. }
            | Curvature { scale, .. } => vec![*scale],
            Convexity {
                radius,
                scale,
                aspect,
                ..
            }
            | Occlusion {
                radius,
                scale,
                aspect,
                ..
            } => vec![*radius, *scale, *aspect],
            Streak {
                length, degrees, ..
            } => vec![*length, *degrees],
            HeightMask { contrast, .. } => vec![*contrast],
            SmoothExtremum { soft, .. } => vec![*soft],
            RegionGradient { degrees, .. } => vec![*degrees],
            Quantize { soft, .. } => vec![*soft],
            RegionTilt { steer: s, .. } => vec![s.degrees, s.random, s.map_degrees],
            RegionColor { plan: p, .. } => vec![p.hue, p.saturation, p.brightness],
            RegionLaid { plan: p, .. } => {
                vec![p.random_turn, p.random_scale, p.random_shift, p.vary]
            }
            Wave { phase, .. } => vec![*phase],
            Cells { jitter, .. } | Voronoi { jitter, .. } => vec![*jitter],
            Fractal { roughness, .. } => vec![*roughness],
            Distance { cap, .. } | LineDistance { cap, .. } => vec![*cap],
            AxialEdges { tolerance, .. } => vec![*tolerance],
            AdvancedBevel {
                radius, smoothing, ..
            } => vec![*radius, *smoothing],
            Bevel { radius, .. } | SlopeExtrema { radius, .. } | SlopeBlur { radius, .. } => {
                vec![*radius]
            }
            HistogramScan {
                position, width, ..
            } => vec![*position, *width],
            Constant(x) => vec![*x],
            Clamp { min, max, .. } => vec![*min, *max],
            Drawn { place, .. } | DrawnPath { place, .. } | Picture { place, .. } => [
                place.size,
                place.width,
                place.degrees,
                place.aspect,
                place.shift,
            ]
            .into_iter()
            .chain(place.center)
            .collect(),
            Shape(s) => [s.size, s.degrees, s.inner, s.hollow, s.soft]
                .into_iter()
                .chain(s.stretch)
                .chain(s.center)
                .collect(),
            Cube(c) => [c.degrees, c.tilt, c.size, c.bevel, c.roll]
                .into_iter()
                .chain(c.center)
                .chain(c.shades)
                .chain(c.ramps)
                .collect(),
            Circle {
                center: [x, y],
                radius: r,
            } => vec![*x, *y, *r],
            RoundedBox {
                center: [x, y],
                size: [w, h],
                radius: r,
            } => vec![*x, *y, *w, *h, *r],
            Levels {
                black,
                white,
                gamma,
                ..
            } => vec![*black, *white, *gamma],
            DirectionalBlur {
                radius, degrees, ..
            }
            | Smear {
                plan: crate::Smear {
                    radius, degrees, ..
                },
                ..
            } => vec![*radius, *degrees],
            Extend { plan, .. } => vec![plan.length, plan.degrees],
            FlowWarp { amount, .. } => vec![*amount],
            Blur { sigma, .. } => vec![*sigma],
            Warp { amount, .. } | SlopeWarp { amount, .. } => vec![*amount],
            DirectionalWarp {
                amount, degrees, ..
            } => vec![*amount, *degrees],
            Smoothstep { low, high, .. } => vec![*low, *high],
            Remap {
                from_min,
                from_max,
                to_min,
                to_max,
                ..
            } => vec![*from_min, *from_max, *to_min, *to_max],
            HistogramRange { low, high, .. } | HistogramCompress { low, high, .. } => {
                vec![*low, *high]
            }
            HistogramBand {
                low, high, feather, ..
            } => vec![*low, *high, *feather],
            HistogramSelect {
                position, width, ..
            } => vec![*position, *width],
            Curve { points, .. } => points.to_vec(),
            GradientStops { stops, .. } => stops.iter().map(|(p, _)| *p).collect(),
            Transform2D {
                tx,
                ty,
                degrees,
                sx,
                sy,
                ..
            } => vec![*tx, *ty, *degrees, *sx, *sy],
            Translate { x, y, .. } => vec![*x, *y],
            Rotate {
                degrees, center, ..
            } => vec![*degrees, center[0], center[1]],
            Scale { factor, center, .. } => {
                vec![factor[0], factor[1], center[0], center[1]]
            }
            Skew { amount, .. } => vec![*amount],
            Polar { center, .. } | Cartesian { center, .. } => vec![center[0], center[1]],
            Tile { offset, .. } => vec![offset[0], offset[1]],
            Crop { origin, size, .. } => vec![origin[0], origin[1], size[0], size[1]],
            Splatter { vary, .. } | StampTops { vary, .. } => vec![*vary],
            StampRegions { .. }
            | GradientMap { .. }
            | ColorAdjust { .. }
            | Equalize { .. }
            | MatchColor { .. }
            | Noise(_)
            | Vertical
            | Random { .. }
            | Sample { .. }
            | GradientNoise { .. }
            | Gradient
            | NearestSource { .. }
            | EdgeDetect { .. }
            | FloodFill { .. }
            | RegionArea { .. }
            | RegionStat { .. }
            | RegionMap { .. }
            | RegionRandom { .. }
            | RegionValue { .. }
            | Fbm { .. }
            | NormalMix { .. }
            | Blend { .. }
            | Copy(_)
            | Bitmap(_)
            | Input(_)
            | Socket(..)
            | Invert(_)
            | Precision { .. }
            | Subtract(..)
            | Add(..)
            | Multiply(..)
            | Unary { .. }
            | Binary { .. }
            | AutoLevels { .. }
            | NormalEncode { .. }
            | NormalDecode { .. }
            | NormalCombine { .. }
            | RgbChannels { .. }
            | Channel { .. }
            | Grayscale { .. }
            | Mirror { .. }
            | Symmetry { .. }
            | FillPath { .. }
            | BlendMode { .. } => vec![],
        }
    }
    pub(crate) fn validate_material(&self) -> Result<(), Error> {
        use crate::constraints::{
            AT_MOST_ONE, BLEND_MODES, BLUR_SIGMA, CELL_PERIODS, CURVE_LAYOUT_COUNT, DEGREES,
            FBM_OCTAVES, GRADIENT_STOPS_COUNT, LAYOUT_BUDGET, MIRROR_AXES, NONNEGATIVE,
            PATH_COORDS, PATH_POINTS_COUNT, POSITIVE, QUANTIZE_STEPS, RELIEF_RADIUS, REPEATS,
            RESAMPLE_CODES, RING_COUNT, SCATTER_COUNT, SIGNED_DEGREES, SKEW_AXES, SLOPE_RADIUS,
            SLOPE_SAMPLES, SLOPE_WARP_AMOUNT, STREAK_LENGTH, TWIST, UNIT_INTERVAL,
        };
        use Node::*;
        if !self.parameters().into_iter().all(f32::is_finite) {
            return Err(Error::NonFinite);
        }
        let issue = match *self {
            ModelRead { ref read, .. } if read.issue().is_some() => read.issue().unwrap(),
            ColorMask {
                tolerance, soft, ..
            } if ![tolerance, soft]
                .iter()
                .all(|x| UNIT_INTERVAL.contains(*x as f64)) =>
            {
                "color_mask tolerance and soft must be in 0..=1"
            }
            PatternProcessor { counts, .. } if !counts.iter().all(|n| (1..=256).contains(n)) => {
                "pattern_processor counts must be 1..=256"
            }
            PixelProcessor { ref program, .. } | PatternProcessor { ref program, .. }
                if !(1..=32).contains(&program.len()) =>
            {
                "processor needs 1..=32 instructions"
            }
            _ if self
                .resample()
                .is_some_and(|mode| !RESAMPLE_CODES.contains(mode as f64)) =>
            {
                "resample must be 0..=2"
            }
            Smoothstep { low, high, .. } if low > high => "smoothstep low <= high",
            Remap {
                from_min, from_max, ..
            } if from_min == from_max => "remap input endpoints must differ",
            Quantize { steps, .. } if !QUANTIZE_STEPS.contains(steps as f64) => {
                "quantize steps 2..=1024"
            }
            Quantize { soft, .. } if !UNIT_INTERVAL.contains(soft as f64) => "quantize soft 0..=1",
            RegionGradient { degrees, .. } if !DEGREES.contains(degrees as f64) => {
                "region gradient degrees must be in 0..=360"
            }
            RegionTilt { steer: s, .. }
                if ![s.degrees, s.random]
                    .iter()
                    .all(|&d| DEGREES.contains(d as f64))
                    || !SIGNED_DEGREES.contains(s.map_degrees as f64) =>
            {
                "region_gradient degrees and random must be in 0..=360, map_degrees in -360..=360"
            }
            RegionColor { plan: p, .. }
                if ![p.hue, p.saturation, p.brightness]
                    .iter()
                    .all(|&x| UNIT_INTERVAL.contains(x as f64)) =>
            {
                "region_color hue, saturation and brightness must be in 0..=1"
            }
            RegionLaid { plan: p, .. }
                if !DEGREES.contains(p.random_turn as f64)
                    || ![p.random_scale, p.random_shift, p.vary]
                        .iter()
                        .all(|&x| UNIT_INTERVAL.contains(x as f64)) =>
            {
                "region_map random_turn must be in 0..=360, random_scale, random_shift and vary in 0..=1"
            }
            HistogramRange { low, high, .. } if low >= high => "histogram_range low < high",
            HistogramCompress { low, high, .. }
                if low > high
                    || !UNIT_INTERVAL.contains(low as f64)
                    || !UNIT_INTERVAL.contains(high as f64) =>
            {
                "histogram_compress requires 0 <= low <= high <= 1"
            }
            HistogramBand {
                low, high, feather, ..
            } if low > high || !NONNEGATIVE.contains(feather as f64) => {
                "histogram_band requires low <= high and nonnegative feather"
            }
            HistogramSelect { width, .. } if !NONNEGATIVE.contains(width as f64) => {
                "histogram_select width must be nonnegative"
            }
            Curve { points, .. }
                if !UNIT_INTERVAL.contains(points[0] as f64)
                    || !UNIT_INTERVAL.contains(points[2] as f64)
                    || points[0] > points[2] =>
            {
                "curve handle x values must satisfy 0 <= x1 <= x2 <= 1"
            }
            Transform2D { sx, sy, .. } if sx == 0. || sy == 0. => {
                "transform2d scale factors must be nonzero"
            }
            Scale { factor, .. } if factor[0] == 0. || factor[1] == 0. => {
                "scale factors must be nonzero"
            }
            Mirror { axis, .. } if !MIRROR_AXES.contains(axis as f64) => "mirror axis 0..=2",
            Symmetry { repeats, .. } | Tile { repeats, .. }
                if repeats.iter().any(|&n| !REPEATS.contains(n as f64)) =>
            {
                "symmetry and tile repeats must be 1..=64"
            }
            Skew { axis, .. } if !SKEW_AXES.contains(axis as f64) => "skew axis 0 or 1",
            Crop { size, .. } if size.iter().any(|&s| !POSITIVE.contains(s as f64)) => {
                "crop width and height must be positive"
            }
            SmoothExtremum { soft, .. } if !POSITIVE.contains(soft as f64) => {
                "smooth_min and smooth_max soft must be positive"
            }
            HeightMask { contrast, .. } if !NONNEGATIVE.contains(contrast as f64) => {
                "height_mask contrast must be nonnegative"
            }
            BlendMode { mode, .. } if !BLEND_MODES.contains(mode as f64) => {
                "blend_mode mode 0..=11"
            }
            Path { closed, smooth, .. }
                if !UNIT_INTERVAL.contains(closed as f64)
                    || !UNIT_INTERVAL.contains(smooth as f64) =>
            {
                "path closed and smooth must be 0 or 1"
            }
            Path { ref points, .. }
                if !PATH_POINTS_COUNT.contains(points.len() as f64)
                    || points
                        .as_flattened()
                        .iter()
                        .any(|&x| !PATH_COORDS.contains(x as f64)) =>
            {
                "path needs 2..=64 points with coordinates in -1..=2"
            }
            Path { ref points, .. } if points.iter().all(|p| p == &points[0]) => {
                "path length must be positive"
            }
            Stroke { width, .. } if !POSITIVE.contains(width as f64) => {
                "stroke width must be positive"
            }
            Stroke { ends, .. } if ends.iter().any(|&x| !UNIT_INTERVAL.contains(x as f64)) => {
                "stroke start and end are 0..=1"
            }
            CurveMap { width, repeats, .. }
                if !POSITIVE.contains(width as f64) || !REPEATS.contains(repeats as f64) =>
            {
                "curve_map requires positive width and 1..=64 repeats"
            }
            CurveLayout { along: a, .. }
                if !UNIT_INTERVAL.contains(a.step as f64)
                    || a.part.iter().any(|&x| !UNIT_INTERVAL.contains(x as f64))
                    || a.part[0] >= a.part[1]
                    || a.scale.iter().any(|&x| !UNIT_INTERVAL.contains(x as f64))
                    || !crate::constraints::STAMP_SHIFT.contains(a.side as f64)
                    || !UNIT_INTERVAL.contains(a.random_side as f64)
                    || !DEGREES.contains(a.random_turn as f64) =>
            {
                "curve_layout: step, scale_start, scale_end and random_side 0..=1, from < to within 0..=1, side -256..=256, random_turn 0..=360"
            }
            CurveLayout { align, .. } if !UNIT_INTERVAL.contains(align as f64) => {
                "curve_layout align must be 0 or 1"
            }
            CurveLayout {
                count, min, max, ..
            } if !CURVE_LAYOUT_COUNT.contains(count as f64)
                || !POSITIVE.contains(min as f64)
                || !POSITIVE.contains(max as f64)
                || !AT_MOST_ONE.contains(max as f64)
                || count as f64 * (max as f64).powi(2) > LAYOUT_BUDGET =>
            {
                "curve_layout: count 1..=65536, 0 < min and max <= 1, and count * max² <= 256: fewer or smaller stamps"
            }
            GridLayout {
                counts,
                stagger,
                jitter,
                scale,
                degrees,
                ..
            } if counts
                .iter()
                .any(|&n| !crate::constraints::GRID_COUNT.contains(n as f64))
                || [stagger, jitter, scale]
                    .iter()
                    .any(|&v| !UNIT_INTERVAL.contains(v as f64))
                || !DEGREES.contains(degrees as f64) =>
            {
                "grid_layout: counts 1..=256, stagger, jitter and scale 0..=1, degrees 0..=360"
            }
            ScatterLayout {
                count,
                min,
                max,
                degrees,
                ..
            } if !SCATTER_COUNT.contains(count as f64)
                || !POSITIVE.contains(min as f64)
                || !POSITIVE.contains(max as f64)
                || !AT_MOST_ONE.contains(max as f64)
                || !DEGREES.contains(degrees as f64)
                || count as f64 * (max as f64).powi(2) > LAYOUT_BUDGET =>
            {
                "scatter_layout: count <= 65536, 0 < min and max <= 1, degrees 0..360, and count * max² <= 256: fewer or smaller stamps"
            }
            PackedLayout {
                count,
                min,
                max,
                degrees,
                gap,
                small,
                tight,
                ..
            } if !SCATTER_COUNT.contains(count as f64)
                || !POSITIVE.contains(min as f64)
                || !POSITIVE.contains(max as f64)
                || !AT_MOST_ONE.contains(max as f64)
                || !DEGREES.contains(degrees as f64)
                || !crate::constraints::PACKED_GAP.contains(gap as f64)
                || !UNIT_INTERVAL.contains(small as f64)
                || !UNIT_INTERVAL.contains(tight as f64) =>
            {
                "packed_layout: count <= 65536, 0 < min and max <= 1, gap -0.75..=2, small and tight 0..=1, degrees 0..=360"
            }
            Solid { shape, .. } if !shape.valid() => {
                "solid: shares from 0 to 1, 0..=40 faces, 0..=12 shoots, thin .002..=.5 and thick above 0"
            }
            SolidJoin {
                place: [x, y, z, size, degrees],
                ..
            } if [x, y, z]
                .iter()
                .any(|c| !crate::constraints::SOLID_SHIFT.contains(*c as f64))
                || !POSITIVE.contains(size as f64)
                || !SIGNED_DEGREES.contains(degrees as f64) =>
            {
                "solid_join: x, y and z -2..=2, size above 0, degrees -360..=360"
            }
            Pile { plan: p, .. }
                if !NONNEGATIVE.contains(p.scale as f64)
                    || !crate::constraints::HALF_TURN.contains(p.tilt as f64)
                    || !crate::constraints::SETTLE.contains(p.settle as f64)
                    || [p.sink, p.lean, p.flip, p.steady]
                        .iter()
                        .any(|x| !UNIT_INTERVAL.contains(*x as f64)) =>
            {
                "pile: scale from 0, tilt 0..=180, settle 0..=16, sink, lean, flip and steady 0..=1"
            }
            Fibers { plan: p, .. }
                if !crate::constraints::FIBER_COUNT.contains(p.count as f64)
                    || !crate::constraints::FIBER_LENGTH.contains(p.length as f64)
                    || !crate::constraints::FIBER_WIDTH.contains(p.width as f64)
                    || !NONNEGATIVE.contains(p.scale as f64)
                    || !SIGNED_DEGREES.contains(p.degrees as f64)
                    || !crate::constraints::FIBER_TWIST.contains(p.twist as f64)
                    || !crate::constraints::CLUMP_SIZE.contains(p.clumps as f64)
                    || !UNIT_INTERVAL.contains(p.depth as f64)
                    || p.shares()
                        .iter()
                        .any(|x| !UNIT_INTERVAL.contains(*x as f64)) =>
            {
                "fibers: count 1..=400000, length 0.001..=1, width 0.0001..=0.1, twist -8..=8, clumps 0.004..=1, the shares 0..=1"
            }
            PileMap { full, fill, .. }
                if !POSITIVE.contains(full as f64) || !UNIT_INTERVAL.contains(fill as f64) =>
            {
                "pile_map: full above 0, fill 0..=1"
            }
            PilePaint { ref pictures, .. }
                if !crate::constraints::SPLATTER_VARIANTS.contains(pictures.len() as f64) =>
            {
                "pile_paint takes 1..=16 pictures"
            }
            Runoff { plan: p, .. }
                if !SCATTER_COUNT.contains(p.count as f64)
                    || p.count as f64 * p.length as f64 > 8193.
                    || !NONNEGATIVE.contains(p.scale as f64)
                    || !crate::constraints::RUN_LENGTH.contains(p.length as f64)
                    || !crate::constraints::DROP_SIZE.contains(p.drop as f64)
                    || !UNIT_INTERVAL.contains(p.fall as f64)
                    || !UNIT_INTERVAL.contains(p.join as f64)
                    || !SIGNED_DEGREES.contains(p.degrees as f64)
                    || !POSITIVE.contains(p.aspect as f64) =>
            {
                "runoff: count <= 65536 and count * length <= 8192, length 0.005..=4, drop 0.0005..=0.125, fall and join 0..=1"
            }
            RingLayout {
                rings,
                count,
                size,
                radius,
                even,
                stagger,
                spiral,
                start,
                arc,
                twist,
                ..
            } if !REPEATS.contains(rings as f64)
                || !RING_COUNT.contains(count as f64)
                || !POSITIVE.contains(size as f64)
                || [size, radius[0], radius[1], even, stagger, spiral]
                    .iter()
                    .any(|&v| !UNIT_INTERVAL.contains(v as f64))
                || !SIGNED_DEGREES.contains(start as f64)
                || !TWIST.contains(twist as f64)
                || !DEGREES.contains(arc as f64)
                || f64::from(rings * count) * (size as f64).powi(2) > LAYOUT_BUDGET =>
            {
                "ring_layout: rings 1..=64, count 1..=1024, size and radii up to 1, rings * count * size² <= 256"
            }
            AdjustLayout { change, .. } if !change.valid() => {
                "a setting of this layout change is out of range"
            }
            AspectRelief { scale, aspect, .. } | AspectNormal { scale, aspect, .. }
                if scale < 0. || aspect <= 0. =>
            {
                "expected nonnegative scale and positive aspect"
            }
            Channel { component, .. } if component > 2 => "channel component must be 0..=2",
            SobelNormal { scale, .. }
            | Normal { scale, .. }
            | Ao { scale, .. }
            | Curvature { scale, .. }
                if !NONNEGATIVE.contains(scale as f64) =>
            {
                "scale must be nonnegative"
            }
            Cells {
                periods, jitter, ..
            } if periods.iter().any(|&n| !CELL_PERIODS.contains(n as f64))
                || !UNIT_INTERVAL.contains(jitter as f64) =>
            {
                "cells periods 1..=1024 and jitter 0..=1"
            }
            Voronoi {
                periods, jitter, ..
            } if periods.iter().any(|&n| !CELL_PERIODS.contains(n as f64))
                || !UNIT_INTERVAL.contains(jitter as f64) =>
            {
                "voronoi periods 1..=1024 and jitter 0..=1"
            }
            Fractal {
                periods,
                octaves,
                roughness,
                ..
            } if !FBM_OCTAVES.contains(octaves as f64)
                || !UNIT_INTERVAL.contains(roughness as f64)
                || periods
                    .iter()
                    .any(|&p| p == 0 || p > u32::MAX >> (octaves - 1)) =>
            {
                "fractal needs 1..=16 octaves, positive u32 periods at every octave and roughness 0..=1"
            }
            Splatter { vary, .. } | StampTops { vary, .. }
                if !UNIT_INTERVAL.contains(vary as f64) =>
            {
                "vary must be 0..=1"
            }
            Convexity {
                radius,
                scale,
                aspect,
                ..
            }
            | Occlusion {
                radius,
                scale,
                aspect,
                ..
            } if !RELIEF_RADIUS.contains(radius as f64)
                || !NONNEGATIVE.contains(scale as f64)
                || !POSITIVE.contains(aspect as f64) =>
            {
                "relief radius .0001..=.25, scale nonnegative and aspect positive"
            }
            Streak {
                length, degrees, ..
            } if !STREAK_LENGTH.contains(length as f64) || !DEGREES.contains(degrees as f64) => {
                "streak length .0001..=1 and degrees 0..=360"
            }
            AdvancedBevel { smoothing, .. } if !UNIT_INTERVAL.contains(smoothing as f64) => {
                "bevel smoothing must be 0..=1"
            }
            Distance { cap, .. }
            | LineDistance { cap, .. }
            | Bevel { radius: cap, .. }
            | AdvancedBevel { radius: cap, .. }
                if !POSITIVE.contains(cap as f64) =>
            {
                "distance cap and bevel radius must be positive"
            }
            AxialEdges {
                width, tolerance, ..
            } if !crate::constraints::EDGE_WIDTH.contains(width as f64)
                || !NONNEGATIVE.contains(tolerance as f64) =>
            {
                "edge width must be 1..=32 and tolerance nonnegative"
            }
            HistogramScan { width, .. } if !NONNEGATIVE.contains(width as f64) => {
                "histogram width must be nonnegative"
            }
            SlopeWarp { amount, .. } if !SLOPE_WARP_AMOUNT.contains(amount as f64) => {
                "slope warp amount -0.25..=0.25"
            }
            SlopeExtrema {
                radius, samples, ..
            }
            | SlopeBlur {
                radius, samples, ..
            } if !SLOPE_RADIUS.contains(radius as f64)
                || !SLOPE_SAMPLES.contains(samples as f64) =>
            {
                "slope radius 0..=0.25 and samples 1..=32"
            }
            Wave { cycles, .. }
                if cycles
                    .iter()
                    .any(|&c| !crate::constraints::WAVE_CYCLES.contains(c as f64)) =>
            {
                "wave cycles must be in 0..=1024"
            }
            Circle { radius, .. } if !POSITIVE.contains(radius as f64) => "circle radius > 0",
            RoundedBox {
                size: [w, h],
                radius: r,
                ..
            } if !POSITIVE.contains(w as f64)
                || !POSITIVE.contains(h as f64)
                || !NONNEGATIVE.contains(r as f64)
                || r > w.min(h) * 0.5 =>
            {
                "positive box size; radius in 0..=half short side"
            }
            GradientNoise {
                periods, octaves, ..
            }
            | Fbm {
                periods, octaves, ..
            } if !FBM_OCTAVES.contains(octaves as f64)
                || periods.iter().any(|&p| !POSITIVE.contains(p as f64))
                || periods.iter().any(|&p| p > u32::MAX >> (octaves - 1)) =>
            {
                if matches!(self, GradientNoise { .. }) {
                    "gradient_noise needs 1..=16 octaves and positive u32 periods at every octave"
                } else {
                    "fbm needs 1..=16 octaves and positive u32 periods at every octave"
                }
            }
            Levels {
                black,
                white,
                gamma,
                ..
            } if black >= white || !POSITIVE.contains(gamma as f64) => {
                "levels black < white, gamma > 0"
            }
            DirectionalBlur {
                radius,
                degrees,
                samples,
                ..
            }
            | Smear {
                plan:
                    crate::Smear {
                        radius,
                        degrees,
                        samples,
                        ..
                    },
                ..
            } if !crate::constraints::LINE_RADIUS.contains(radius as f64)
                || !DEGREES.contains(degrees as f64)
                || !crate::constraints::LINE_SAMPLES.contains(samples as f64) =>
            {
                "directional_blur: radius 0..=0.25, degrees 0..=360, samples 1..=32"
            }
            Extend { plan, .. }
                if !crate::constraints::EXTEND_LENGTH.contains(plan.length as f64)
                    || !DEGREES.contains(plan.degrees as f64) =>
            {
                "extend: length 0..=2, degrees 0..=360"
            }
            DrawnPath { index: 0, .. } => "curves are counted from 1",
            Drawn { place: p, .. } | DrawnPath { place: p, .. } | Picture { place: p, .. }
                if !crate::constraints::SHAPE_SIZE.contains(p.size as f64)
                    || !NONNEGATIVE.contains(p.width as f64)
                    || !SIGNED_DEGREES.contains(p.degrees as f64)
                    || !POSITIVE.contains(p.aspect as f64)
                    || !UNIT_INTERVAL.contains(p.shift as f64)
                    || p.copies.iter().any(|&n| !REPEATS.contains(n as f64)) =>
            {
                "size .001..=16, width 0 or more, degrees -360..=360, aspect above 0, shift 0..=1, across and down 1..=64"
            }
            Shape(s)
                if ![s.size, s.stretch[0], s.stretch[1]]
                    .iter()
                    .all(|&x| crate::constraints::SHAPE_SIZE.contains(x as f64))
                    || !SIGNED_DEGREES.contains(s.degrees as f64)
                    || (1..3).contains(&s.sides)
                    || !crate::constraints::SHAPE_SIDES.contains(s.sides as f64)
                    || !crate::constraints::SHAPE_INNER.contains(s.inner as f64)
                    || !crate::constraints::SHAPE_HOLLOW.contains(s.hollow as f64)
                    || !UNIT_INTERVAL.contains(s.soft as f64) =>
            {
                "shape: size, width and height .001..=16, degrees -360..=360, sides 3..=64, inner .02..=1, hollow 0...99, soft 0..=1"
            }
            Cube(c)
                if !crate::constraints::SHAPE_SIZE.contains(c.size as f64)
                    || ![c.degrees, c.roll]
                        .iter()
                        .all(|&d| SIGNED_DEGREES.contains(d as f64))
                    || !crate::constraints::CUBE_TILT.contains(c.tilt as f64)
                    || !UNIT_INTERVAL.contains(c.bevel as f64) =>
            {
                "cube: size .001..=16, degrees and roll -360..=360, tilt -90..=90, bevel 0..=1"
            }
            FlowWarp { steps, .. } if !crate::constraints::FLOW_STEPS.contains(steps as f64) => {
                "flow_warp steps 1..=32"
            }
            Blur { sigma, .. } if !BLUR_SIGMA.contains(sigma as f64) => "blur sigma in 0..=0.25",
            GradientStops { ref stops, .. }
                if !GRADIENT_STOPS_COUNT.contains(stops.len() as f64)
                    || stops
                        .iter()
                        .any(|&(p, _)| !UNIT_INTERVAL.contains(p as f64))
                    || stops.windows(2).any(|w| w[0].0 >= w[1].0) =>
            {
                "gradient_stops needs 2..=64 strictly increasing positions in 0..=1"
            }
            _ => return Ok(()),
        };
        Err(Error::InvalidParameter(issue))
    }
    pub(crate) fn material<'a>(
        &self,
        w: u32,
        h: u32,
        get: impl Fn(&str) -> &'a Field,
    ) -> Result<Field, Error> {
        use Node::*;
        let uv = |i: usize| ((i % w as usize) as f64 + 0.5, (i / w as usize) as f64 + 0.5);
        let center_uv = |i| {
            let (x, y) = uv(i);
            (x / w as f64, y / h as f64)
        };
        match self {
            Wave { cycles, phase } => {
                let [x, y] = cycles.map(f64::from);
                let offset = f64::from(*phase).rem_euclid(1.);
                let sample =
                    |turns: f64| (0.5 - 0.5 * (std::f64::consts::TAU * turns).cos()) as f32;
                if *cycles == [0, 0] {
                    return Field::constant(w, h, sample(offset));
                }
                Field::parallel(w, h, |i| {
                    let (u, v) = center_uv(i);
                    sample(x * u + y * v + offset)
                })
            }
            Circle { center, radius } | RoundedBox { center, radius, .. } => {
                let r = *radius as f64;
                let delta = |u: f64, c: f32| {
                    ((u - (c as f64).rem_euclid(1.) + 0.5).rem_euclid(1.) - 0.5).abs()
                };
                Field::parallel(w, h, |i| {
                    let (u, v) = center_uv(i);
                    let (x, y) = (delta(u, center[0]), delta(v, center[1]));
                    if let RoundedBox { size, .. } = self {
                        let x = x - size[0] as f64 * 0.5 + r;
                        let y = y - size[1] as f64 * 0.5 + r;
                        (x.max(0.).hypot(y.max(0.)) + x.max(y).min(0.) - r) as f32
                    } else {
                        (x.hypot(y) - r) as f32
                    }
                })
            }
            Fbm {
                seed,
                periods,
                octaves,
            } => {
                let layers = (0..*octaves)
                    .map(|j| {
                        crate::Noise::new(seed.wrapping_add(j.into()), periods.map(|p| p << j))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let norm = 2. - 2f32.powi(1 - i32::from(*octaves));
                Field::parallel(w, h, |i| {
                    let (u, v) = center_uv(i);
                    layers
                        .iter()
                        .rev()
                        .fold(0., |s, n| s * 0.5 + n.sample(u, v).expect("finite centers"))
                        / norm
                })
            }
            Levels {
                input,
                black,
                white,
                gamma,
            } => {
                let a = get(input).pixels();
                let lo = *black as f64;
                let span = *white as f64 - lo;
                let exponent = 1. / *gamma as f64;
                Field::parallel(w, h, |i| {
                    ((a[i] as f64 - lo) / span).clamp(0., 1.).powf(exponent) as f32
                })
            }
            SmoothExtremum { a, b, soft, larger } => {
                let inputs = [a, b].map(|key| get(key).pixels());
                let sign = if *larger { -1. } else { 1. };
                Field::pointwise(w, h, inputs, |[a, b]| {
                    let near = (soft - (a - b).abs()).max(0.) / soft;
                    let sharp = if *larger { a.max(b) } else { a.min(b) };
                    sharp - sign * near * near * soft * 0.25
                })
            }
            HeightMask {
                a,
                b,
                mask,
                contrast,
            } => {
                let inputs = [a, b, mask].map(|key| get(key).pixels());
                Field::pointwise(w, h, inputs, |[a, b, mask]| {
                    let t = f64::from(mask.clamp(0., 1.));
                    if t == 0. || t == 1. || a == b || *contrast == 0. {
                        return t as f32;
                    }
                    // Multiply B:A odds by 2^stops. Scale the smaller weight
                    // down instead of overflowing the larger one.
                    let stops = (f64::from(b) - f64::from(a)) * f64::from(*contrast);
                    let gain = (-stops.abs()).exp2();
                    let (wa, wb) = if stops > 0. {
                        ((1. - t) * gain, t)
                    } else {
                        (1. - t, t * gain)
                    };
                    (wb / (wa + wb)) as f32
                })
            }
            Blend { a, b, mask } => {
                let (a, b, m) = (get(a).pixels(), get(b).pixels(), get(mask).pixels());
                Field::pointwise(w, h, [a, b, m], |[a, b, m]| {
                    let t = m.clamp(0., 1.) as f64;
                    (a as f64 * (1. - t) + b as f64 * t) as f32
                })
            }
            DirectionalBlur {
                input,
                radius,
                degrees,
                samples,
                extrema,
                ..
            } => {
                let filter = self.filter();
                directional::line(get(input), *radius, *degrees, *samples, *extrema, filter)
            }
            FlowWarp {
                input,
                x,
                y,
                amount,
                steps,
                ..
            } => {
                let filter = self.filter();
                directional::flow(get(input), get(x), get(y), *amount, *steps, filter)
            }
            Blur { input, sigma } => {
                let tmp = pass(get(input), *sigma, true)?;
                pass(&tmp, *sigma, false)
            }
            Warp { input, amount, .. } | DirectionalWarp { input, amount, .. } => {
                let src = get(input);
                let (x, y, sx, sy) = if let DirectionalWarp { map, degrees, .. } = self {
                    let (sin, cos) = (*degrees as f64).to_radians().sin_cos();
                    (map, map, cos, sin)
                } else if let Warp { x, y, .. } = self {
                    (x, y, 1., 1.)
                } else {
                    unreachable!()
                };
                let (x, y) = (get(x).pixels(), get(y).pixels());
                let (k, filter) = (*amount as f64, self.filter());
                Field::parallel(w, h, |i| {
                    let (u, v) = center_uv(i);
                    let (du, dv) = (k * sx * x[i] as f64, k * sy * y[i] as f64);
                    src.sample_with(u + du, v + dv, filter)
                        .expect("finite offsets")
                })
            }
            _ => unreachable!("not a material operation"),
        }
    }
}

mod blur;
mod directional;

pub(crate) fn pass(src: &Field, sigma: f32, horizontal: bool) -> Result<Field, Error> {
    let [w, h] = src.dimensions();
    let (n, stride) = if horizontal { (w, 1) } else { (h, w as usize) };
    let s = sigma as f64 * n as f64;
    if s == 0. || n == 1 {
        return Field::new(w, h, src.pixels().to_vec());
    }
    let pixels = &src.pixels().to_slice();
    let radius = (3. * s).ceil() as i64;
    let weights: Vec<_> = (-radius..=radius)
        .map(|j| (-0.5 * (j as f64 / s).powi(2)).exp())
        .collect();
    let sum: f64 = weights.iter().sum();
    if radius > 64 {
        return blur::convolve(src, horizontal, &weights, sum);
    }
    Field::parallel(w, h, |i| {
        let pos = i / stride % n as usize;
        let base = i - pos * stride;
        let mut idx = (pos as i64 - radius).rem_euclid(n as i64) as usize;
        let mut value = 0.;
        for weight in &weights {
            value += weight * pixels[base + idx * stride] as f64;
            idx += 1;
            if idx == n as usize {
                idx = 0;
            }
        }
        (value / sum) as f32
    })
}
