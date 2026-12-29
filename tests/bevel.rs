use matdesk::Session;

#[test]
fn legacy_and_uniform_maps_match_exactly() {
    let mut s = Session::default();
    s.apply(
        "m=gradient()
old=bevel(m,.5)
flat=bevel(m,.5,width_map=1)
half=m | bevel(1,width_map=.5)
hard=m | bevel(.5,width_map=-1)
wide=m | bevel(.5,width_map=2)
vary=m | bevel(.5,width_map=m)",
    )
    .unwrap();
    let run = s
        .evaluate(&["old", "flat", "half", "hard", "wide", "vary"], 12, 8)
        .unwrap();
    let field = |name| run.get(name).unwrap().pixels();
    let expected = [
        0., 0., 0., 0., 0., 0., 0.15625, 0.5, 0.84375, 0.84375, 0.5, 0.15625,
    ];
    assert_eq!(field("old"), expected.repeat(8));
    for name in ["flat", "half", "wide"] {
        assert_eq!(field(name), field("old"));
    }
    assert_eq!(
        field("hard"),
        [0., 0., 0., 0., 0., 0., 1., 1., 1., 1., 1., 1.].repeat(8)
    );
    assert!(field("vary")[6] > field("vary")[11]);
    assert!(field("vary")[11] > field("old")[11]);
}

#[test]
fn profile_shapes_and_smoothing() {
    for (name, y) in [
        ("linear", 0.25_f32),
        ("round", 0.4375_f32.sqrt()),
        ("smooth", 0.15625),
        ("concave", 0.0625),
        ("convex", 0.4375),
    ] {
        let mut s = Session::default();
        s.apply(&format!(
            "m=gradient()
a=m | bevel(.5,profile={name})
b=m | bevel(.5,outward,{name})
c=m | bevel(.5,smoothing=.5,profile={name})"
        ))
        .unwrap();
        let run = s.evaluate(&["a", "b", "c"], 16, 8).unwrap();
        for key in ["a", "b", "c"] {
            let v = run.get(key).unwrap().pixels();
            assert!(v.iter().all(|x| (0.0..=1.).contains(x)));
            assert!(v.to_vec()[4..12].windows(2).all(|p| p[0] <= p[1]));
            assert_eq!((v[4], v[11]), (0., 1.));
        }
        assert_eq!(run.get("a").unwrap().pixels()[8], y);
        assert_eq!(run.get("b").unwrap().pixels()[5], y);
        assert!(
            (run.get("c").unwrap().pixels()[8] - (y + y * y * (3. - 2. * y)) * 0.5).abs() < 1e-6
        );
    }
}

#[test]
fn bevel_cache_and_atomic_edits() {
    let mut s = Session::default();
    let graph = "m=gradient()\nw=.6\nz=bevel(width_map=w,input=m,radius=.4)";
    s.apply(graph).unwrap();
    s.evaluate(&["z"], 31, 17).unwrap();
    let mut src = "m=gradient()\nw=.6\nz=m | bevel(.4,inward,smooth,0,w)".to_owned();
    s.apply(&src).unwrap();
    assert_eq!(s.evaluate(&["z"], 31, 17).unwrap().evaluated_count(), 0);
    for (a, b) in [
        (".6", ".8"),
        ("smooth", "round"),
        ("inward", "outward"),
        (",0,", ",.5,"),
        (".4", ".3"),
        ("gradient()", "noise(7,3)"),
    ] {
        src = src.replace(a, b);
        s.apply(&src).unwrap();
        let run = s.evaluate(&["z"], 31, 17).unwrap();
        assert!(run.evaluated().contains(&"z") && run.hits() > 0);
    }
    for args in [
        "1,0,profile=round",
        "1,.1,profile=bad",
        "1,.1,side=1",
        "1,.1,side=left",
        "1,.1,profile=0",
        "1,.1,smoothing=-.1",
        "1,.1,smoothing=1.1",
        "1,.1,width_map=rgb(1,0,0)",
        "rgb(1,0,0),.1,side=outward",
        "1,.1,width_map=missing",
        "1,.1,smoothing=gradient()",
        "1,.1,side=inward,side=outward",
    ] {
        assert!(s.apply(&format!("z=bevel({args})")).is_err(), "{args}");
        assert_eq!(s.evaluate(&["z"], 31, 17).unwrap().evaluated_count(), 0);
    }
}

#[test]
fn editable_bevel_comparison() {
    let mut s = Session::default();
    s.apply(include_str!("../examples/bevel.matdesk")).unwrap();
    s.evaluate(
        &[
            "classic", "ramp", "rounded", "bowl", "crown", "outside", "soft", "varied", "custom",
        ],
        47,
        31,
    )
    .unwrap();
}
