//! Shared numeric parameter bounds. Validation and discovery both read these
//! values, so `--inspect` cannot drift from what the validator accepts.
use std::fmt;

/// A numeric parameter bound with optional inclusive or exclusive endpoints.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumberRange {
    min: Option<(f64, bool)>,
    max: Option<(f64, bool)>,
}

impl NumberRange {
    pub const fn between(min: f64, max: f64) -> Self {
        Self {
            min: Some((min, true)),
            max: Some((max, true)),
        }
    }
    pub const fn greater(min: f64) -> Self {
        Self {
            min: Some((min, false)),
            max: None,
        }
    }
    pub const fn at_least(min: f64) -> Self {
        Self {
            min: Some((min, true)),
            max: None,
        }
    }
    pub const fn less(max: f64) -> Self {
        Self {
            min: None,
            max: Some((max, false)),
        }
    }
    pub const fn at_most(max: f64) -> Self {
        Self {
            min: None,
            max: Some((max, true)),
        }
    }
    /// Lower limit and whether it is itself allowed.
    pub const fn min(&self) -> Option<(f64, bool)> {
        self.min
    }
    /// Upper limit and whether it is itself allowed.
    pub const fn max(&self) -> Option<(f64, bool)> {
        self.max
    }
    pub fn contains(&self, value: f64) -> bool {
        let above = match self.min {
            Some((min, true)) => value >= min,
            Some((min, false)) => value > min,
            None => true,
        };
        let below = match self.max {
            Some((max, true)) => value <= max,
            Some((max, false)) => value < max,
            None => true,
        };
        above && below
    }
}

impl fmt::Display for NumberRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.min, self.max) {
            (Some((min, true)), Some((max, true))) => write!(f, "{min}..={max}"),
            (Some((min, min_inclusive)), Some((max, max_inclusive))) => write!(
                f,
                "{}{min}, {max}{}",
                if min_inclusive { '[' } else { '(' },
                if max_inclusive { ']' } else { ')' }
            ),
            (Some((min, true)), None) => write!(f, ">= {min}"),
            (Some((min, false)), None) => write!(f, "> {min}"),
            (None, Some((max, true))) => write!(f, "<= {max}"),
            (None, Some((max, false))) => write!(f, "< {max}"),
            (None, None) => f.write_str("any"),
        }
    }
}

pub(crate) const BYTE: NumberRange = NumberRange::between(0., 255.);
pub(crate) const POSITIVE: NumberRange = NumberRange::greater(0.);
pub(crate) const NONNEGATIVE: NumberRange = NumberRange::at_least(0.);
pub(crate) const UNIT_INTERVAL: NumberRange = NumberRange::between(0., 1.);
pub(crate) const AT_MOST_ONE: NumberRange = NumberRange::at_most(1.);
pub(crate) const RESAMPLE_CODES: NumberRange = NumberRange::between(0., 2.);
pub(crate) const STAMP_RESAMPLE_CODES: NumberRange = NumberRange::between(0., 3.);
pub(crate) const SPLATTER_RESAMPLE_CODES: NumberRange = NumberRange::between(0., 4.);
pub(crate) const QUANTIZE_STEPS: NumberRange = NumberRange::between(2., 1024.);
pub(crate) const MIRROR_AXES: NumberRange = NumberRange::between(0., 2.);
pub(crate) const REPEATS: NumberRange = NumberRange::between(1., 64.);
pub(crate) const SKEW_AXES: NumberRange = NumberRange::between(0., 1.);
pub(crate) const BLEND_MODES: NumberRange = NumberRange::between(0., 11.);
pub(crate) const PATH_COORDS: NumberRange = NumberRange::between(-1., 2.);
pub(crate) const PATH_POINTS_COUNT: NumberRange = NumberRange::between(2., 64.);
pub(crate) const GRADIENT_STOPS_COUNT: NumberRange = NumberRange::between(2., 64.);
pub(crate) const CURVE_LAYOUT_COUNT: NumberRange = NumberRange::between(1., 65536.);
pub(crate) const GRID_COUNT: NumberRange = NumberRange::between(1., 256.);
pub(crate) const SCATTER_COUNT: NumberRange = NumberRange::between(0., 65536.);
pub(crate) const RING_COUNT: NumberRange = NumberRange::between(1., 1024.);
pub(crate) const VARIANT_COUNT: NumberRange = NumberRange::between(1., 16.);
pub(crate) const STAMP_SHIFT: NumberRange = NumberRange::between(-256., 256.);
pub(crate) const STAMP_SIZE: NumberRange = NumberRange::between(0., 16.);
pub(crate) const SIGNED_DEGREES: NumberRange = NumberRange::between(-360., 360.);
pub(crate) const RUN_LENGTH: NumberRange = NumberRange::between(0.005, 4.);
pub(crate) const DROP_SIZE: NumberRange = NumberRange::between(0.0005, 0.125);
pub(crate) const SOLID_FACES: NumberRange = NumberRange::between(0., 40.);
pub(crate) const SOLID_SHIFT: NumberRange = NumberRange::between(-2., 2.);
pub(crate) const ROD_WIDTH: NumberRange = NumberRange::between(0.002, 0.5);
pub(crate) const ROD_SHOOTS: NumberRange = NumberRange::between(0., 12.);
pub(crate) const FIBER_COUNT: NumberRange = NumberRange::between(1., 400_000.);
pub(crate) const FIBER_LENGTH: NumberRange = NumberRange::between(0.000_999, 1.);
pub(crate) const FIBER_WIDTH: NumberRange = NumberRange::between(0.000_099, 0.100_001);
pub(crate) const FIBER_TWIST: NumberRange = NumberRange::between(-8., 8.);
pub(crate) const CLUMP_SIZE: NumberRange = NumberRange::between(0.003_999, 1.);
pub(crate) const RAYS: NumberRange = NumberRange::between(4., 1024.);
pub(crate) const TEXEL_SAMPLES: NumberRange = NumberRange::between(1., 64.);
pub(crate) const UV_MAPS: NumberRange = NumberRange::between(1., 8.);
pub(crate) const PILE_SAMPLES: NumberRange = NumberRange::between(1., 4.);
pub(crate) const SETTLE: NumberRange = NumberRange::between(0., 16.);
pub(crate) const HALF_TURN: NumberRange = NumberRange::between(0., 180.);
pub(crate) const PACKED_GAP: NumberRange = NumberRange::between(-0.75, 2.);
pub(crate) const TWIST: NumberRange = NumberRange::between(-3600., 3600.);
pub(crate) const LAYOUT_BUDGET: f64 = 256.;
pub(crate) const DEGREES: NumberRange = NumberRange::between(0., 360.);
pub(crate) const WAVE_CYCLES: NumberRange = NumberRange::between(0., 1024.);
pub(crate) const KNIT_GAUGE: NumberRange = NumberRange::between(0.2, 3.);
pub(crate) const KNIT_YARN: NumberRange = NumberRange::between(0.05, 1.);
pub(crate) const KNIT_BOW: NumberRange = NumberRange::between(0., 0.35);
pub(crate) const KNIT_REACH: NumberRange = NumberRange::between(1., 3.);
pub(crate) const CELL_PERIODS: NumberRange = NumberRange::between(1., 1024.);
pub(crate) const LINE_RADIUS: NumberRange = NumberRange::between(0., 0.25);
pub(crate) const LINE_SAMPLES: NumberRange = NumberRange::between(1., 32.);
pub(crate) const FLOW_STEPS: NumberRange = NumberRange::between(1., 32.);
pub(crate) const SLOPE_RADIUS: NumberRange = NumberRange::between(0., 0.25);
pub(crate) const RELIEF_RADIUS: NumberRange = NumberRange::between(0.0001, 0.25);
/// 0 stands for the usual number of each outline.
pub(crate) const SHAPE_SIDES: NumberRange = NumberRange::between(0., 64.);
/// Extra room between letters and lines, relative to their size.
pub(crate) const TEXT_SPACING: NumberRange = NumberRange::between(-0.5, 4.);
pub(crate) const TEXT_LEADING: NumberRange = NumberRange::between(0.2, 8.);
pub(crate) const SHAPE_SIZE: NumberRange = NumberRange::between(0.001, 16.);
pub(crate) const SHAPE_INNER: NumberRange = NumberRange::between(0.02, 1.);
pub(crate) const SHAPE_HOLLOW: NumberRange = NumberRange::between(0., 0.99);
pub(crate) const CUBE_TILT: NumberRange = NumberRange::between(-90., 90.);
pub(crate) const EXTEND_LENGTH: NumberRange = NumberRange::between(0., 2.);
pub(crate) const STREAK_LENGTH: NumberRange = NumberRange::between(0.0001, 1.);
pub(crate) const EDGE_WIDTH: NumberRange = NumberRange::between(1., 32.);
pub(crate) const SLOPE_SAMPLES: NumberRange = NumberRange::between(1., 32.);
pub(crate) const SLOPE_WARP_AMOUNT: NumberRange = NumberRange::between(-0.25, 0.25);
pub(crate) const FBM_OCTAVES: NumberRange = NumberRange::between(1., 16.);
pub(crate) const BLUR_SIGMA: NumberRange = NumberRange::between(0., 0.25);
pub(crate) const SPLATTER_VARIANTS: NumberRange = NumberRange::between(1., 16.);
