use matdesk::Session;

fn close(a: [f32; 3], b: [f32; 3]) {
    for i in 0..3 {
        assert!((a[i] - b[i]).abs() < 2e-6, "{a:?} != {b:?}");
    }
}

#[test]
fn channel_round_trip_keeps_typed_normal_and_linear_values() {
    let mut s = Session::default();
    s.apply(include_str!("../examples/channels.matdesk"))
        .unwrap();
    s.apply(
        "up=normal_encode(combined); wide=rgb_channels(-1,gradient(),2); raw=channel(wide,blue)",
    )
    .unwrap();
    let r = s
        .evaluate(
            &[
                "up",
                "raw",
                "combined",
                "normal",
                "encoded",
                "repacked",
                "base_color",
                "roughness",
                "ao",
                "metallic",
            ],
            67,
            39,
        )
        .unwrap();
    assert_eq!(r.color("encoded"), r.color("repacked"));
    assert!(r.color("normal").is_none());
    assert!(r.normal("encoded").is_none());
    for i in 0..67 * 39 {
        let [x, y, z] = r.color("encoded").unwrap().pixels()[i];
        close(r.color("up").unwrap().pixels()[i], [x, 1. - y, z]);
        close(
            r.normal("combined").unwrap().pixels()[i],
            r.normal("normal").unwrap().pixels()[i],
        );
        assert_eq!(r.get("raw").unwrap().pixels()[i], 2.);
    }
}

#[test]
fn reorientation_handles_flat_inputs_both_poles_and_quarter_turn() {
    let mut s = Session::default();
    s.apply("flat=normal_decode(rgb(.5,.5,.5)); south=normal_decode(rgb(.5,.5,0)); east=normal_decode(rgb(1,.5,.5)); north=normal_decode(rgb(.5,1,.5)); a=normal_combine(flat,east); b=normal_combine(east,flat); c=normal_combine(south,north); d=normal_combine(east,east); e=normal_combine(east,north)").unwrap();
    let r = s
        .evaluate(&["flat", "a", "b", "c", "d", "e"], 13, 5)
        .unwrap();
    for (name, want) in [
        ("flat", [0., 0., 1.]),
        ("a", [1., 0., 0.]),
        ("b", [1., 0., 0.]),
        ("c", [0., -1., 0.]),
        ("d", [0., 0., -1.]),
        ("e", [0., 1., 0.]),
    ] {
        close(r.normal(name).unwrap().pixels().uniform().unwrap(), want);
    }
}

#[test]
fn sobel_matches_wrapped_three_by_three_oracle_and_linear_ramp() {
    let mut s = Session::default();
    s.apply("h=noise(17,3,4); n=normal(h,.25,sobel); a=normal(gradient(),.25); b=normal(gradient(),.25,central); c=normal(gradient(),.25,sobel); flat=normal(1,.5,sobel)").unwrap();
    for (w, h) in [(17usize, 7usize), (1, 8), (8, 1)] {
        let r = s
            .evaluate(&["h", "n", "a", "b", "c", "flat"], w as u32, h as u32)
            .unwrap();
        assert_eq!(r.normal("a"), r.normal("b"));
        let p = r.get("h").unwrap().pixels();
        for i in 0..w * h {
            let (x, y) = (i % w, i / w);
            let at = |dx: usize, dy: usize| {
                f64::from(p[((y + h + dy - 1) % h) * w + (x + w + dx - 1) % w])
            };
            let (mut dx, mut dy) = (0., 0.);
            for (j, weight) in [1., 2., 1.].into_iter().enumerate() {
                dx += weight * (at(0, j) - at(2, j));
                dy += weight * (at(j, 2) - at(j, 0));
            }
            let (a, b) = (dx * w as f64 / 32., dy * h as f64 / 32.);
            let len = (a * a + b * b + 1.).sqrt();
            close(
                r.normal("n").unwrap().pixels()[i],
                [a, b, 1.].map(|v| (v / len) as f32),
            );
            close(
                r.normal("a").unwrap().pixels()[i],
                r.normal("c").unwrap().pixels()[i],
            );
            close(r.normal("flat").unwrap().pixels()[i], [0., 0., 1.]);
        }
    }
}

#[test]
fn ridge_center_is_flat_bright_and_more_exposed_than_its_foot() {
    let mut s = Session::default();
    s.apply("ridge=histogram_band(gradient(),.49,.51); n=normal(ridge,.1,sobel); relief=curvature(ridge,.001); visible=ao(ridge,.1)").unwrap();
    let r = s.evaluate(&["n", "relief", "visible"], 9, 5).unwrap();
    let n = r.normal("n").unwrap().pixels();
    close(n[4], [0., 0., 1.]);
    assert!(n[3][0] < 0. && n[5][0] > 0.);
    let c = r.get("relief").unwrap().pixels();
    let a = r.get("visible").unwrap().pixels();
    assert!(c[4] > 0.5 && c[3] < 0.5);
    assert_eq!(a[4], 1.);
    assert!(a[3] < a[4]);
}

#[test]
fn bad_channels_and_edits_preserve_cached_relief() {
    let mut s = Session::default();
    s.apply("h=gradient(); n=normal(h,.3); c=normal_encode(n); z=channel(c,red)")
        .unwrap();
    s.evaluate(&["z"], 17, 9).unwrap();
    for edit in [
        "n=normal(h,.3,sobel)",
        "c=normal_encode(n,down)",
        "z=channel(c,green)",
    ] {
        s.apply(edit).unwrap();
        let r = s.evaluate(&["z"], 17, 9).unwrap();
        assert!(r.evaluated().contains(&"z") && !r.evaluated().contains(&"h"));
    }
    for expr in [
        "channel(n,red)",
        "channel(c,alpha)",
        "rgb_channels(n,0,0)",
        "normal_decode(n)",
        "normal_encode(c)",
        "normal_combine(n,c)",
        "normal(h,-1,sobel)",
        "normal(h,1,bad)",
    ] {
        assert!(s.apply(&format!("z={expr}")).is_err(), "{expr}");
        assert_eq!(s.evaluate(&["z"], 17, 9).unwrap().evaluated_count(), 0);
    }
}
