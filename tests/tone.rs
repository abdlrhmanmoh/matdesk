use matdesk::Session;

#[test]
fn compression_and_stretch_have_opposite_roles() {
    let mut s = Session::default();
    s.apply(include_str!("../examples/tone.matdesk")).unwrap();
    let run = s
        .evaluate(
            &["compressed", "stretched", "hard", "soft", "roughness"],
            4,
            7,
        )
        .unwrap();
    assert_eq!(
        run.get("compressed").unwrap().pixels(),
        [0.3125, 0.4375, 0.5625, 0.6875].repeat(7)
    );
    assert_eq!(
        run.get("stretched").unwrap().pixels(),
        [0., 0.25, 0.75, 1.].repeat(7)
    );
    let roughness = run.get("roughness").unwrap().pixels();
    assert!(roughness.iter().all(|x| (0.32..=0.78).contains(x)));
}

#[test]
fn clipped_endpoints_and_uniform_inputs() {
    let mut s = Session::default();
    s.apply(
        "a=histogram_compress(-2,.25,.75); b=histogram_compress(2,.25,.75);
             c=histogram_compress(.9,.25,.25); d=histogram_band(-1,-1,-1);
             e=histogram_band(-2,-1,-1,2); f=histogram_band(1,-1,-1)",
    )
    .unwrap();
    let run = s.evaluate(&["a", "b", "c", "d", "e", "f"], 31, 17).unwrap();
    for (name, value) in [
        ("a", 0.25),
        ("b", 0.75),
        ("c", 0.25),
        ("d", 1.),
        ("e", 0.5),
        ("f", 0.),
    ] {
        assert_eq!(run.get(name).unwrap().pixels().uniform(), Some(value));
    }
}

#[test]
fn band_edges_are_inclusive_and_fade_is_outside() {
    let mut s = Session::default();
    s.apply(
        "g=gradient(); a=g | histogram_band(.3125,.6875);
             b=g | histogram_band(feather=.25,high=.6875,low=.3125);
             c=histogram_band(g,.5,.5,.25); d=histogram_select(g,.5,.5)",
    )
    .unwrap();
    let run = s.evaluate(&["a", "b", "c", "d"], 8, 3).unwrap();
    assert_eq!(
        run.get("a").unwrap().pixels(),
        [0., 0., 1., 1., 1., 1., 0., 0.].repeat(3)
    );
    assert_eq!(
        run.get("b").unwrap().pixels(),
        [0., 0.5, 1., 1., 1., 1., 0.5, 0.].repeat(3)
    );
    assert_eq!(
        run.get("c").unwrap().pixels(),
        run.get("d").unwrap().pixels()
    );
}

#[test]
fn parameter_edits_reuse_inputs_and_fail_atomically() {
    let mut s = Session::default();
    for (index, op) in [
        "histogram_compress(g,.1,.8)",
        "histogram_compress(g,.2,.8)",
        "histogram_compress(g,.2,.9)",
        "histogram_band(g,.2,.9)",
        "histogram_band(g,.2,.9,.1)",
        "histogram_band(g,.3,.9,.1)",
        "histogram_band(g,.3,.7,.1)",
    ]
    .into_iter()
    .enumerate()
    {
        s.apply(&format!("g=gradient(); z={op}")).unwrap();
        let run = s.evaluate(&["z"], 17, 9).unwrap();
        assert!(run.evaluated().contains(&"z"));
        if index > 0 {
            assert!(run.hits() > 0);
        }
    }
    for op in [
        "histogram_compress(1,-.1,1)",
        "histogram_compress(1,0,1.1)",
        "histogram_compress(1,.6,.5)",
        "histogram_band(1,.6,.5)",
        "histogram_band(1,0,1,-1)",
        "histogram_band(rgb(1,0,0),0,1)",
        "histogram_compress(rgb(1,0,0),0,1)",
    ] {
        assert!(s.apply(&format!("z={op}")).is_err(), "{op}");
        assert_eq!(s.evaluate(&["z"], 17, 9).unwrap().evaluated_count(), 0);
    }
}
