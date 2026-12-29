use matdesk::Session;

#[test]
fn height_odds_are_symmetric_with_fixed_endpoints() {
    let mut s = Session::default();
    s.apply("t=gradient(); a=height_mask(0,.25,t); b=height_mask(.25,0,1-t); c=height_mask(1,1,t); d=height_mask(0,1,t,0); lo=height_mask(-1,1,-.5,10000); hi=height_mask(1,-1,1.5,10000); raised=height_mask(-1,1,.5,10000); buried=height_mask(1,-1,.5,10000)").unwrap();
    let r = s
        .evaluate(
            &["t", "a", "b", "c", "d", "lo", "hi", "raised", "buried"],
            8,
            5,
        )
        .unwrap();
    let p = |name| r.get(name).unwrap().pixels();
    for i in 0..40 {
        let t = p("t")[i];
        assert!((p("a")[i] - 2. * t / (1. + t)).abs() < 1e-6);
        assert!((p("a")[i] + p("b")[i] - 1.).abs() < 1e-6);
        assert_eq!(p("c")[i], t);
        assert_eq!(p("d")[i], t);
    }
    for name in ["lo", "buried"] {
        assert_eq!(p(name).uniform(), Some(0.));
    }
    for name in ["hi", "raised"] {
        assert_eq!(p(name).uniform(), Some(1.));
    }
}

#[test]
fn normal_mix_is_normalized_and_handles_exact_cancellation() {
    let mut s = Session::default();
    s.apply("x=normal_decode(rgb(1,.5,.5)); y=normal_decode(rgb(.5,1,.5)); nx=normal_decode(rgb(0,.5,.5)); a=normal_mix(x,y,-1); b=normal_mix(x,y,2); c=normal_mix(x,y,.5); d=normal_mix(x,nx,.5)").unwrap();
    let r = s.evaluate(&["a", "b", "c", "d"], 9, 4).unwrap();
    let h = std::f32::consts::FRAC_1_SQRT_2;
    for (name, want) in [
        ("a", [1., 0., 0.]),
        ("b", [0., 1., 0.]),
        ("c", [h, h, 0.]),
        ("d", [0., 0., 1.]),
    ] {
        assert_eq!(r.normal(name).unwrap().pixels().uniform(), Some(want));
    }
}

#[test]
fn all_material_outputs_share_one_weight_and_tint_edits_reuse_relief() {
    let mut s = Session::default();
    s.load("examples/layers.matdesk").unwrap();
    let targets = [
        "weight",
        "plate",
        "deposit",
        "height",
        "base_color",
        "normal",
        "roughness",
        "metallic",
        "ao",
    ];
    let r = s.evaluate(&targets, 73, 47).unwrap();
    let p = |name| r.get(name).unwrap().pixels();
    for i in 0..73 * 47 {
        let t = p("weight")[i];
        assert!((p("height")[i] - ((1. - t) * p("plate")[i] + t * p("deposit")[i])).abs() < 1e-6);
        assert!((p("metallic")[i] - (1. - t)).abs() < 1e-6);
        assert!((p("roughness")[i] - (0.29 + 0.6 * t)).abs() < 1e-6);
        let v = r.normal("normal").unwrap().pixels()[i];
        assert!((v.iter().map(|x| x * x).sum::<f32>() - 1.).abs() < 1e-6);
    }
    s.apply("steel=rgb(.36,.17,.04)").unwrap();
    let r = s.evaluate(&targets, 73, 47).unwrap();
    assert!(r.evaluated().contains(&"base_color"));
    for name in targets {
        if name != "base_color" {
            assert!(!r.evaluated().contains(&name), "{name}");
        }
    }
    for expr in [
        "height_mask(0,1,.5,-1)",
        "height_mask(0,1,steel)",
        "normal_mix(steel,steel,1)",
    ] {
        assert!(s.apply(&format!("bad={expr}")).is_err());
        assert_eq!(s.evaluate(&targets, 73, 47).unwrap().evaluated_count(), 0);
    }
}
