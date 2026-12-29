use matdesk::Session;

#[test]
fn seam_crossing_box_uses_one_local_frame_and_one_reduction() {
    let mut s = Session::default();
    s.apply(
        "boxmask=1-histogram_scan(rounded_box(0,0,.5,.5,0),0,0);
             ids=flood_fill(boxmask); g=gradient(); area=region_area(ids);
             mean=region_stat(ids,g); lo=region_stat(ids,g,min); hi=region_stat(ids,g,max);
             u=region_gradient(ids); v=region_gradient(ids,90); d=region_gradient(ids,45);
             mapped=region_map(ids,g)",
    )
    .unwrap();
    let run = s
        .evaluate(
            &["ids", "area", "mean", "lo", "hi", "u", "v", "d", "mapped"],
            8,
            4,
        )
        .unwrap();
    assert_eq!(run.region("ids").unwrap().count(), 1);
    for i in 0..32 {
        let (x, y) = (i % 8, i / 8);
        let inside = !(2..6).contains(&x) && (y == 0 || y == 3);
        let u = ((x + 2) % 8) as f32 / 4. + 0.125;
        let v = ((y + 1) % 4) as f32 / 2. + 0.25;
        for (name, value) in [
            ("area", 0.25),
            ("mean", 0.5),
            ("lo", 0.0625),
            ("hi", 0.9375),
            ("u", u),
            ("v", v),
            ("d", (u + v) / 2.),
            ("mapped", u),
        ] {
            let want = if inside { value } else { 0. };
            assert_eq!(
                run.get(name).unwrap().pixels()[i],
                want,
                "{name} at {x},{y}"
            );
        }
    }
}

#[test]
fn winding_axis_and_separate_signed_reductions() {
    let mut s = Session::default();
    s.apply(
        "g=gradient(); a=histogram_band(g,.125,.25); b=histogram_band(g,.625,.75);
             r=flood_fill(a+b); u=region_gradient(r); v=region_gradient(r,90);
             low=region_stat(r,g-.5,min); high=region_stat(r,g-.5,max); area=region_area(r)",
    )
    .unwrap();
    let run = s
        .evaluate(&["u", "v", "low", "high", "area"], 8, 3)
        .unwrap();
    for y in 0..3 {
        for (x, value) in [(1, -0.3125), (5, 0.1875)] {
            let i = y * 8 + x;
            for name in ["low", "high"] {
                assert_eq!(run.get(name).unwrap().pixels()[i], value);
            }
            assert_eq!(run.get("u").unwrap().pixels()[i], 0.5);
            assert_eq!(run.get("v").unwrap().pixels()[i], (y as f32 + 0.5) / 3.);
            assert_eq!(run.get("area").unwrap().pixels()[i], 0.125);
        }
    }
}

#[test]
fn empty_full_and_single_texel_tiles() {
    for mask in [0, 1] {
        let mut s = Session::default();
        s.apply(&format!("r=flood_fill({mask}); a=region_area(r); u=region_gradient(r); m=region_map(r,gradient()); c=region_stat(r,-2)")).unwrap();
        for (w, h) in [(1, 1), (1, 5), (7, 1), (7, 3)] {
            let run = s.evaluate(&["a", "u", "m", "c"], w, h).unwrap();
            for i in 0..w * h {
                let u = ((i % w) as f32 + 0.5) / w as f32;
                for (name, value) in [("a", 1.), ("u", u), ("m", u), ("c", -2.)] {
                    let got = run.get(name).unwrap().pixels()[i as usize];
                    assert!((got - value * mask as f32).abs() < 1e-6, "{name} at {i}");
                }
            }
        }
    }
}

#[test]
fn typed_inputs_and_edits_keep_flood_fill_cached() {
    let mut s = Session::default();
    s.apply(include_str!("../examples/regions.matdesk"))
        .unwrap();
    let targets = ["height", "brightest", "area", "u", "v"];
    s.evaluate(&targets, 97, 61).unwrap();
    for change in [
        "slope=region_gradient(parts,42)",
        "average=region_stat(parts,stone,min)",
        "stripes=region_map(parts,wave(4,1))",
        "stone=noise(48,4,3)",
    ] {
        s.apply(change).unwrap();
        let run = s.evaluate(&targets, 97, 61).unwrap();
        assert!(run.evaluated().contains(&"height"));
        assert!(!run.evaluated().contains(&"parts"));
    }
    for expr in [
        "region_area(1)",
        "region_stat(1,0)",
        "region_stat(parts,rgb(1,0,0))",
        "region_stat(parts,1,bad)",
        "region_map(parts,rgb(0,0,0))",
        "region_gradient(parts,-1)",
        "region_gradient(parts,361)",
        "region_map(1,0)",
    ] {
        assert!(s.apply(&format!("height={expr}")).is_err(), "{expr}");
        assert_eq!(s.evaluate(&targets, 97, 61).unwrap().evaluated_count(), 0);
    }
}
