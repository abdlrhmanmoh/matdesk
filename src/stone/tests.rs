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
                            (dx.min(w - dx) as f64).hypot(dy.min(h - dy) as f64) / w.min(h) as f64,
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
fn corner_wrap_and_diagonal_isolation() {
    let src = Field::generate(5, 4, |i| f32::from([0, 4, 6, 15, 19].contains(&i))).unwrap();
    let out = fill(&src).unwrap();
    assert_eq!(
        out.labels().unwrap(),
        &[1, 0, 0, 0, 1, 0, 7, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1]
    );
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
        let d = |&(u, w): &(f64, f64)| (u - x).hypot(w - y);
        let &(ax, ay) = sites.iter().min_by(|a, b| d(a).total_cmp(&d(b))).unwrap();
        let mut edge = f64::INFINITY;
        for &(bx, by) in &sites {
            let (dx, dy) = (bx - ax, by - ay);
            if dx == 0. && dy == 0. {
                continue;
            }
            let projection =
                (((ax + bx) * 0.5 - x) * dx + ((ay + by) * 0.5 - y) * dy) / dx.hypot(dy);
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
