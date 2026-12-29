use matdesk::Session;

#[test]
fn wrapped_rays_match_rectangular_oracle() {
    let mut s = Session::default();
    s.apply(include_str!("../examples/edges.matdesk")).unwrap();
    for (w, h) in [(17usize, 9usize), (4, 7), (1, 5)] {
        let run = s
            .evaluate(&["source", "classic", "wide", "strong"], w as u32, h as u32)
            .unwrap();
        let a = run.get("source").unwrap().pixels();
        for (name, width, tolerance) in [("classic", 1, 0.), ("wide", 3, 0.), ("strong", 3, 0.08)] {
            let out = run.get(name).unwrap().pixels();
            for i in 0..w * h {
                let (x, y) = (i % w, i / w);
                let mut best = 0_f32;
                for d in 1..=width {
                    for j in [
                        y * w + (x + d) % w,
                        y * w + (x + w - d % w) % w,
                        ((y + d) % h) * w + x,
                        ((y + h - d % h) % h) * w + x,
                    ] {
                        best = best.max((a[i] - a[j]).abs());
                    }
                }
                assert_eq!(out[i], if best > tolerance { best } else { 0. });
            }
        }
    }
}

#[test]
fn edits_reuse_source_and_invalid_edits_roll_back() {
    let mut s = Session::default();
    for (args, row) in [
        ("", [0.875, 0.125, 0.125, 0.125]),
        (",2", [0.875, 0.75, 0.25, 0.25]),
        (",2,.25", [0.875, 0.75, 0., 0.]),
    ] {
        s.apply(&format!("a=gradient(); z=edge_detect(a{args})"))
            .unwrap();
        let run = s.evaluate(&["z"], 8, 3).unwrap();
        assert!(run.evaluated().contains(&"z"));
        if !args.is_empty() {
            assert!(run.hits() > 0);
        }
        for (i, value) in row.into_iter().enumerate() {
            assert_eq!(run.get("z").unwrap().pixels()[i], value);
        }
    }
    for args in [
        "1,0",
        "1,33",
        "1,1.5",
        "1,tolerance=-.1",
        "rgb(1,0,0),2",
        "1,width=gradient()",
        "1,width=2,width=3",
    ] {
        assert!(
            s.apply(&format!("z=edge_detect({args})")).is_err(),
            "{args}"
        );
        assert_eq!(s.evaluate(&["z"], 8, 3).unwrap().evaluated_count(), 0);
    }
}
