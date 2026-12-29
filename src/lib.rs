//! Headless procedural material primitives.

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
