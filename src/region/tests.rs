use super::*;
use crate::mathlib::Math as _;

fn mask(w: u32, h: u32, at: impl Fn(usize, usize) -> bool) -> Regions {
    let mask = Field::generate(w, h, |i| f32::from(at(i % w as usize, i / w as usize))).unwrap();
    Regions::fill(&mask, false).unwrap()
}
/// Periodic distance along one axis, in tiles.
fn near(i: usize, n: u32, center: f64) -> f64 {
    let d = ((i as f64 + 0.5) / f64::from(n) - center).rem_euclid(1.);
    d.min(1. - d)
}
fn disc(w: u32, h: u32, u: f64, v: f64, r: f64) -> Regions {
    mask(w, h, |x, y| near(x, w, u).m_hypot(near(y, h, v)) < r)
}

#[test]
fn corner_wrap_and_diagonal_isolation() {
    let out = mask(5, 4, |x, y| [0, 4, 6, 15, 19].contains(&(5 * y + x)));
    assert_eq!(
        out.labels(),
        &[1, 0, 0, 0, 1, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1]
    );
    assert_eq!(out.count(), 2);
}

#[test]
fn components_match_repeated_minimum_propagation() {
    for (w, h) in [(1, 1), (1, 7), (6, 1), (2, 3), (9, 7), (13, 8)] {
        for case in 0..40 {
            let on = |x, y| random(case, (y * 100 + x) as u64) > 0.42;
            let found = mask(w, h, on);
            let (w, n) = (w as usize, (w * h) as usize);
            let mut first: Vec<_> = (0..n)
                .map(|i| if on(i % w, i / w) { i } else { usize::MAX })
                .collect();
            for _ in 0..n {
                for i in 0..n {
                    for j in neighbors(i, w, n) {
                        if first[i] != usize::MAX && first[j] != usize::MAX {
                            first[i] = first[i].min(first[j]);
                        }
                    }
                }
            }
            let mut starts = first.clone();
            starts.retain(|&i| i != usize::MAX);
            starts.sort_unstable();
            starts.dedup();
            assert_eq!(found.count(), starts.len());
            for (i, &label) in found.labels().iter().enumerate() {
                let expected = starts.binary_search(&first[i]).map_or(0, |k| k as u32 + 1);
                assert_eq!(label, expected, "{w}x{h} case {case} at {i}");
            }
            let mut keys = found.keys.clone();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), found.count(), "distinct regions share no key");
        }
    }
}

#[test]
fn centers_ignore_resolution_aspect_and_seams() {
    let sizes = [(64, 64), (200, 120), (96, 250), (1024, 512)];
    // Interior, on each seam, across the corner, and on simple fractions of the tile.
    for (u, v) in [
        (0.31, 0.62),
        (0., 0.3),
        (0.3, 0.),
        (0., 0.),
        (0.5, 0.5),
        (0.25, 0.75),
    ] {
        let expected = disc(64, 64, u, v, 0.15).keys;
        assert_eq!(expected.len(), 1);
        for (w, h) in sizes {
            assert_eq!(disc(w, h, u, v, 0.15).keys, expected, "{w}x{h} at {u},{v}");
        }
    }
    // Moving a region by whole texels moves its cell by as much, through the seam.
    let cell = |k: usize| disc(64, 64, k as f64 / 64., 0.3, 0.1).keys[0] & 0xffff;
    for k in 0..64 {
        assert_eq!(cell((k + 1) % 64), (cell(k) + 1) % GRID);
    }
}

#[test]
fn regions_around_the_tile_have_no_center_on_that_axis() {
    let cells = |r: &Regions| (r.keys[0] & 0xffff, r.keys[0] >> 16);
    for (w, h) in [(16, 12), (120, 200), (257, 64)] {
        // A wavy horizontal band crossing the top seam, a full tile, and a diagonal.
        let wave = |x| 0.05 * (std::f64::consts::TAU * x as f64 / f64::from(w)).m_sin();
        let band = mask(w, h, |x, y| near(y, h, wave(x)) < 0.2);
        assert_eq!((band.count(), cells(&band)), (1, (GRID, 0)));
        let full = mask(w, h, |_, _| true);
        assert_eq!((full.count(), cells(&full)), (1, (GRID, GRID)));
        let diagonal = mask(w, h, |x, y| {
            near(x, w, (y as f64 + 0.5) / f64::from(h)) < 0.25
        });
        assert_eq!((diagonal.count(), cells(&diagonal)), (1, (GRID, GRID)));
        // Almost around is not around.
        let open = mask(w, h, |x, y| x > 0 && near(y, h, 0.5) < 0.2);
        assert_ne!(cells(&open).0, GRID);
    }
}

#[test]
fn a_speck_does_not_disturb_its_larger_neighbor() {
    let ring = |x: usize, y: usize| near(x, 256, 0.5).m_hypot(near(y, 256, 0.5));
    let alone = mask(256, 256, |x, y| (0.1..0.2).contains(&ring(x, y)));
    let both = mask(256, 256, |x, y| {
        (0.1..0.2).contains(&ring(x, y)) || ring(x, y) < 0.01
    });
    assert_eq!((alone.count(), both.count()), (1, 2));
    assert_eq!(both.keys[0], alone.keys[0]);
    assert_eq!(both.keys[1], alone.keys[0] | 1 << 32);
}
