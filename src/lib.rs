//! Headless procedural material primitives.

mod adjust;
mod asset;
mod bitmap;
mod block;
mod processor;
pub use processor::Instruction;
mod builtin;
mod bundled;
mod cache;
pub mod catalog;
mod choice;
mod composite;
mod constraints;
pub mod discovery;
mod drag;
mod error;
pub mod export;
mod field;
mod files;
mod gradient;
mod graph;
pub mod inspect;
mod jpeg;
mod json;
mod knit;
mod label;
mod lang;
mod layers;
mod material;
mod mathlib;
mod measure;
mod minify;
mod model;
mod operation;
mod organic;
mod parallel;
mod parameter;
mod path;
mod pbr;
mod picture;
mod precision;
mod region;
mod relief;
pub mod render;
pub(crate) use pbr::srgb_byte;
pub use pbr::{Kind, RgbField, linear_to_srgb, shade, srgb_to_linear};
pub use precision::Depth;
pub use region::{
    RegionColors, RegionFit, RegionLay, RegionNumber, RegionStatistic, RegionSteer, Regions,
};
mod runoff;
mod scatter;
mod seam;
mod seam_report;
mod session;
mod shape;
mod sheet;
mod solid;
mod steps;
mod stone;
mod studio;
mod surface;
pub mod timings;
mod tint;
mod transform;
mod vector;
pub use bitmap::Bitmap;
pub use catalog::{ArgInfo, ArgKind, NodeInfo, catalog, describe_node};
pub use choice::{choice_name, chooses_model};
pub use constraints::NumberRange;
pub use error::{Error, ErrorReport, NodeError};
pub use field::{Field, Filter as BitmapFilter, Noise, Pixels};
pub use files::{refused, repeated, replace, shown};
pub use graph::{
    Along, BevelProfile, BevelSide, BinaryOp, Extend, Extremum, Falloff, Graph, LayoutChange, Node,
    Run, Smear, StampBlend, StampFilter, StampOrder, StampTest, StampValue, UnaryOp,
};
pub use jpeg::decode_jpeg;
pub use json::text as json_text;
pub use knit::{KnitOutput, Loops};
pub use measure::{Measure, Repetition};
pub use model::{
    Dressed, Laying, Mesh, Model, ModelAxes, ModelBend, ModelColor, ModelIds, ModelNumber,
    ModelRead, ModelRelief, Set, Sets, Shot,
};
pub use organic::{FractalStyle, VoronoiOutput};
pub use parallel::{DEFAULT_MAX_THREADS, EngineConfig};
pub use parameter::{Parameter, ParameterKind};
pub use picture::{Picture, PictureFit, PictureOutput, PictureUse};
pub use runoff::Runoff;
pub use seam_report::{SeamReport, Seams};
pub use session::{Edit, Session};
pub use shape::{Cube, CubeOutput, Outline, Shape, Top};
pub use sheet::sheet;
pub use solid::{Fibers, PilePlan, PileShow, SolidShape};
pub use steps::{Pieces, Step, Steps, Warning};
pub use studio::{Light, Lighting};
pub use surface::{Surface, Volume};
pub use tint::palette;
pub use vector::{Drawing, DrawingOutput, Placement};

/// Newest `.matdesk` language version. Text without a `matdesk N` header means version 1.
///
/// Raise it when a default or an algorithm changes, and lower older definitions to
/// nodes that keep their previous result.
pub const VERSION: u32 = 1;

/// Maps an integer texel coordinate into a repeating image axis.
pub fn wrap_texel(index: i64, extent: std::num::NonZeroU32) -> u32 {
    wrap(index, i64::from(extent.get())) as u32
}

/// `index.rem_euclid(n)` without a division for the tile and its neighbors.
#[inline(always)]
pub(crate) fn wrap(index: i64, n: i64) -> i64 {
    if (0..n).contains(&index) {
        index
    } else if (-n..0).contains(&index) {
        index + n
    } else if (n..2 * n).contains(&index) {
        index - n
    } else {
        index.rem_euclid(n)
    }
}
/// `x.rem_euclid(1.)`, which is exact and has no need for the slow general remainder.
/// Only the sign of a zero can differ.
#[inline(always)]
pub(crate) fn turn(x: f64) -> f64 {
    // Whole numbers of this size fit both types.
    if x.abs() < 4e15 {
        let rest = x - (x as i64) as f64;
        if rest < 0. { rest + 1. } else { rest }
    } else {
        x.rem_euclid(1.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_remainders_match_the_general_ones() {
        let mut x = 1e-12_f64;
        while x < 1e18 {
            for x in [x, -x, x.round(), -x.round(), 1. + x, 1. - x] {
                assert_eq!(turn(x), x.rem_euclid(1.), "{x}");
            }
            x *= 1.37;
        }
        for n in [1, 2, 7, 64] {
            for i in -5 * n..5 * n {
                assert_eq!(wrap(i, n), i.rem_euclid(n));
            }
        }
    }

    #[test]
    fn wraps_across_both_edges_and_multiple_tiles() {
        let size = std::num::NonZeroU32::new(17).unwrap();
        for (input, expected) in [(-35, 16), (-1, 16), (0, 0), (17, 0), (37, 3)] {
            assert_eq!(wrap_texel(input, size), expected);
        }
    }
}
