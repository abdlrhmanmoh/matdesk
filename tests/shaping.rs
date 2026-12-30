use matdesk::Session;

#[test]
fn composed_levels_and_scan_on_centered_ramp() {
    let mut session = Session::default();
    session
        .apply(include_str!("../examples/shaping.matdesk"))
        .unwrap();
    let run = session
        .evaluate(
            &[
                "linear",
                "shadow",
                "lift",
                "roughness",
                "hard",
                "soft",
                "eased",
            ],
            9,
            5,
        )
        .unwrap();
    for i in 0..45 {
        let x = ((i % 9) as f32 + 0.5) / 9.;
        let t = ((x - 0.25) * 2.).clamp(0., 1.);
        for (name, expected) in [
            ("linear", t),
            ("shadow", t * t),
            ("lift", t.sqrt()),
            ("roughness", 0.125 + 0.75 * t * t),
            ("hard", f32::from(x > 0.5)),
            ("soft", t),
            ("eased", t * t * (3. - 2. * t)),
        ] {
            let got = run.get(name).unwrap().pixels()[i];
            assert!(
                (got - expected).abs() < 1e-6,
                "{name} at {i}: {got} vs {expected}"
            );
        }
    }
}

#[test]
fn output_range_edits_reuse_the_gamma_stage() {
    let mut session = Session::default();
    session
        .apply(include_str!("../examples/shaping.matdesk"))
        .unwrap();
    session.evaluate(&["roughness"], 37, 21).unwrap();
    session
        .apply("roughness = shadow | histogram_compress(.2,.8)")
        .unwrap();
    let run = session.evaluate(&["roughness"], 37, 21).unwrap();
    assert_eq!(run.evaluated(), ["roughness"]);
    assert!(run.hits() > 0);
}

#[test]
fn lines_keep_their_width_and_joins_have_no_crease() {
    let mut s = matdesk::Session::default();
    s.apply(
        "steep = abs(u()-.5)*9; flat = abs(u()-.5)*.2
        a = line_distance(steep,.1); b = line_distance(flat,.1)
        low = smooth_min(u(),1-u(),.2); high = smooth_max(u(),1-u(),.2)",
    )
    .unwrap();
    let run = s.evaluate(&["a", "b", "low", "high"], 64, 4).unwrap();
    let get = |n: &str| run.get(n).unwrap().pixels().to_vec();
    let (a, b) = (get("a"), get("b"));
    for x in 0..64 {
        // In units of the shorter side, up to the cap.
        let true_distance = ((x as f32 + 0.5) / 64. - 0.5).abs() * 16.;
        assert!((a[x] - true_distance.min(0.1)).abs() < 2e-3, "{x} {}", a[x]);
        assert!((a[x] - b[x]).abs() < 2e-3);
    }
    let (low, high) = (get("low"), get("high"));
    assert!((low[31] - 0.445).abs() < 2e-2 && (high[31] - 0.555).abs() < 2e-2);
    assert!((low[0] - 0.5 / 64.).abs() < 1e-6 && (high[0] - 63.5 / 64.).abs() < 1e-6);
    assert!(s.apply("x=smooth_min(1,2,0)").is_err());
}
