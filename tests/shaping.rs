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
