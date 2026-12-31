use super::*;

#[test]
fn periodic_edt_matches_all_seed_pairs() {
    for (w, h) in [(1usize, 1usize), (1, 8), (9, 1), (8, 6), (17, 13), (6, 11)] {
        for case in 0..16 {
            let src = Field::generate(w as u32, h as u32, |i| match case {
                0 => 0.5,
                1 => 1.,
                2 => f32::from(i == 0),
                3 => f32::from(i == w * h - 1),
                _ => f32::from(random(case, i as u64) > 0.86),
            })
            .unwrap();
            for inside in [false, true] {
                let cap = if inside { 0.45_f32 } else { 10. };
                let out = distance(&src, cap, inside).unwrap();
                for (i, &actual) in out.pixels().iter().enumerate() {
                    let mut expected = cap as f64;
                    for (j, &v) in src.pixels().iter().enumerate() {
                        if (v > 0.5) == inside {
                            continue;
                        }
                        let dx = (i % w).abs_diff(j % w);
                        let dy = (i / w).abs_diff(j / w);
                        expected = expected.min(
                            (dx.min(w - dx) as f64).m_hypot(dy.min(h - dy) as f64)
                                / w.min(h) as f64,
                        );
                    }
                    if inside {
                        let t = expected / cap as f64;
                        expected = t * t * (3. - 2. * t);
                    }
                    assert!(
                        (actual as f64 - expected).abs() < 1e-6,
                        "{w}x{h} case {case} at {i}"
                    );
                }
            }
        }
    }
}

#[test]
fn bevel_wraps_both_axes_and_preserves_uniform_masks() {
    use crate::{BevelProfile::Linear, BevelSide::*};
    for side in [Inward, Outward] {
        let run = |mask: &Field| bevel(mask, 0.5, side, Linear, 0., None).unwrap();
        for level in [0.5, 0.5001] {
            let mask = Field::generate(13, 8, |_| level).unwrap();
            assert_eq!(run(&mask).pixels(), &[f32::from(level > 0.5); 104]);
        }
        let mask = Field::generate(13, 8, |i| f32::from((i == 0) == (side == Outward))).unwrap();
        let result = run(&mask);
        for (i, t) in [
            (0, 0.),
            (12, 0.25),
            (91, 0.25),
            (103, 2_f64.sqrt() / 4.),
            (6, 1.),
        ] {
            let y = if side == Inward { t } else { 1. - t };
            assert_eq!(result.pixels()[i], y as f32);
        }
    }
}

#[test]
fn nearest_source_ties_favor_down_then_right() {
    // Alternating foreground columns: each background texel is exactly one step
    // from both neighbors, and the right-hand source wins.
    let mask = Field::new(4, 1, vec![1., 0., 1., 0.]).unwrap();
    let source = Value::Gray(Field::new(4, 1, vec![1., 2., 3., 4.]).unwrap());
    let Value::Gray(out) = nearest_source(&mask, &source).unwrap() else {
        panic!()
    };
    assert_eq!(out.pixels().to_vec(), [1., 3., 3., 1.]);

    // The same tie along Y picks the larger (downward) row offset.
    let mask = Field::new(1, 4, vec![1., 0., 1., 0.]).unwrap();
    let source = Value::Gray(Field::new(1, 4, vec![1., 2., 3., 4.]).unwrap());
    let Value::Gray(out) = nearest_source(&mask, &source).unwrap() else {
        panic!()
    };
    assert_eq!(out.pixels().to_vec(), [1., 3., 3., 1.]);

    // Equal distances at opposite diagonal offsets favor down even when that
    // source lies to the left: (3,1) beats (1,3) around the corner at (0,0).
    let mut mask = vec![0.; 16];
    mask[7] = 1.; // (3, 1)
    mask[13] = 1.; // (1, 3)
    let mask = Field::new(4, 4, mask).unwrap();
    let source = Value::Gray(Field::new(4, 4, (1..=16).map(|v| v as f32).collect()).unwrap());
    let Value::Gray(out) = nearest_source(&mask, &source).unwrap() else {
        panic!()
    };
    assert_eq!(out.pixels()[0], 8.);
    // Foreground values stay unchanged.
    assert_eq!(out.pixels()[7], 8.);
    assert_eq!(out.pixels()[13], 14.);
}

#[test]
fn nearest_source_matches_tiled_oracle() {
    for (w, h) in [(1, 7), (8, 1), (4, 3), (7, 9), (17, 13)] {
        let gray = Value::Gray(Field::generate(w, h, |i| (i + 1) as f32).unwrap());
        let rgb = |v: f32| [v, -v, 2. * v];
        let color = Value::Color(RgbField::generate(w, h, |i| rgb((i + 1) as f32)).unwrap());
        let exhaustive = w * h <= 12;
        for case in 0..if exhaustive { 1 << (w * h) } else { 16 } {
            let mask = Field::generate(w, h, |i| {
                let seed = if exhaustive {
                    case & (1 << i) != 0
                } else {
                    random(case, i as u64) > 0.88
                };
                if seed { 0.5001 } else { 0.5 }
            })
            .unwrap();
            let Value::Gray(a) = nearest_source(&mask, &gray).unwrap() else {
                panic!()
            };
            let Value::Color(b) = nearest_source(&mask, &color).unwrap() else {
                panic!()
            };
            let (w, h) = (w as i32, h as i32);
            let mut seeds = Vec::new();
            for y in -h..2 * h {
                for x in -w..2 * w {
                    let j = (y.rem_euclid(h) * w + x.rem_euclid(w)) as usize;
                    if mask.pixels()[j] > 0.5 {
                        seeds.push((x, y, j));
                    }
                }
            }
            for (i, &v) in a.pixels().iter().enumerate() {
                let (x, y) = (i as i32 % w, i as i32 / w);
                let expected = seeds
                    .iter()
                    .min_by_key(|&&(u, v, _)| ((x - u).pow(2) + (y - v).pow(2), -v, -u))
                    .map_or(0., |&(_, _, j)| (j + 1) as f32);
                assert_eq!(v, expected, "{w}x{h} case {case} at {i}");
                assert_eq!(b.pixels()[i], rgb(expected));
            }
        }
    }
}

#[test]
fn jittered_grid_matches_exhaustive_bisectors() {
    // Enumerate all sites in seven periods per axis, independent of the search window.
    let mut sites = vec![];
    for y in -9i32..12 {
        for x in -6i32..8 {
            let key = (2 * y.rem_euclid(3) + x.rem_euclid(2)) as u64;
            sites.push((
                x as f64 + random(37, key * 2) as f64,
                y as f64 + random(37, key * 2 + 1) as f64,
            ));
        }
    }
    let grid = cells(17, 13, 37, [2, 3], 1.).unwrap();
    for (i, &v) in grid.pixels().iter().enumerate() {
        let x = ((i % 17) as f64 + 0.5) * 2. / 17.;
        let y = ((i / 17) as f64 + 0.5) * 3. / 13.;
        let d = |&(u, w): &(f64, f64)| (u - x).m_hypot(w - y);
        let &(ax, ay) = sites.iter().min_by(|a, b| d(a).total_cmp(&d(b))).unwrap();
        let mut edge = f64::INFINITY;
        for &(bx, by) in &sites {
            let (dx, dy) = (bx - ax, by - ay);
            if dx == 0. && dy == 0. {
                continue;
            }
            let projection =
                (((ax + bx) * 0.5 - x) * dx + ((ay + by) * 0.5 - y) * dy) / dx.m_hypot(dy);
            edge = edge.min(projection);
        }
        assert!((edge - v as f64).abs() < 1e-6);
    }
}

#[test]
fn regular_grid_and_translated_single_site() {
    let grid = cells(18, 15, 67, [3, 5], 0.).unwrap();
    for (i, &v) in grid.pixels().iter().enumerate() {
        let x = ((i % 18) as f32 + 0.5) / 6.;
        let y = ((i / 18) as f32 + 0.5) / 3.;
        assert!((v - (x - x.round()).abs().min((y - y.round()).abs())).abs() < 1e-6);
    }
    let one = cells(11, 7, 23, [1, 1], 1.).unwrap();
    for (i, &v) in one.pixels().iter().enumerate() {
        let x = ((i % 11) as f32 + 0.5) / 11. - random(23, 0);
        let y = ((i / 11) as f32 + 0.5) / 7. - random(23, 1);
        assert!((v - (0.5 - (x - x.round()).abs().max((y - y.round()).abs()))).abs() < 1e-6);
    }
}
