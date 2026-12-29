//! Headless procedural material primitives.

mod adjust;
mod builtin;
mod bundled;
pub mod catalog;
mod composite;
pub mod discovery;
mod field;
mod graph;
pub mod inspect;
mod lang;
mod material;
mod parallel;
mod path;
mod pbr;
pub use pbr::{Kind, RgbField, linear_to_srgb, shade, srgb_to_linear};
mod scatter;
mod session;
mod stone;
mod transform;
pub use catalog::{ArgInfo, ArgKind, NodeInfo, catalog, describe_node};
pub use field::{Field, Noise};
pub use graph::{BevelProfile, BevelSide, BinaryOp, Extremum, Graph, Node, Run, UnaryOp};
pub use session::{Edit, Session};

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    InvalidExtent,
    WrongLength,
    NonFinite,
    InvalidPeriod,
    InvalidClamp,
    InvalidParameter(&'static str),
    Composite(String),
    EmptyName,
    Duplicate(String),
    Unknown(String),
    NoTargets,
    Cycle(String),
    Syntax { line: usize, message: String },
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Composite(message) => f.write_str(message),
            Self::Syntax { line, message } => write!(f, "line {line}: {message}"),
            _ => write!(f, "{self:?}"),
        }
    }
}

impl std::error::Error for Error {}

/// Maps an integer texel coordinate into a repeating image axis.
pub fn wrap_texel(index: i64, extent: std::num::NonZeroU32) -> u32 {
    index.rem_euclid(i64::from(extent.get())) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_across_both_edges_and_multiple_tiles() {
        let size = std::num::NonZeroU32::new(17).unwrap();
        for (input, expected) in [(-35, 16), (-1, 16), (0, 0), (17, 0), (37, 3)] {
            assert_eq!(wrap_texel(input, size), expected);
        }
    }
}
