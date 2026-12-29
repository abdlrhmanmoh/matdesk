use matdesk::Session;

#[test]
fn symmetric_wrapped_taps_use_short_side_on_both_axes() {
    let mut s = Session::default();
    s.apply("a=noise(9,5,4); h=directional_blur(a,.25,0,2); v=directional_blur(a,.25,90,2); minv=directional_blur(a,.25,270,2,min); maxv=directional_blur(a,.25,90,2,max)").unwrap();
    for (w, h) in [(16usize, 8usize), (8, 16)] {
        let r = s
            .evaluate(&["a", "h", "v", "minv", "maxv"], w as u32, h as u32)
            .unwrap();
        let pix = |name| r.get(name).unwrap().pixels();
        let a = pix("a");
        for i in 0..w * h {
            let (x, y) = (i % w, i / w);
            let row = (0..5).map(|j| a[y * w + (x + w + j - 2) % w]);
            let col = (0..5).map(|j| a[((y + h + j - 2) % h) * w + x]);
            assert_eq!(pix("h")[i], (row.map(f64::from).sum::<f64>() / 5.) as f32);
            assert_eq!(
                pix("v")[i],
                (col.clone().map(f64::from).sum::<f64>() / 5.) as f32
            );
            assert_eq!(pix("minv")[i], col.clone().reduce(f32::min).unwrap());
            assert_eq!(pix("maxv")[i], col.reduce(f32::max).unwrap());
        }
    }
}

#[test]
fn traced_velocity_matches_manual_wrapped_steps() {
    let mut s = Session::default();
    s.apply("a=noise(47,4,3); x=gradient()-.5; y=wave(1,2)-.5; direct=warp(a,x,y,-.75); one=flow_warp(a,x,y,-.75,1); many=flow_warp(a,x,y,-.75,3); idle=flow_warp(a,0,0,1); sharp=directional_blur(a,0,45)").unwrap();
    let r = s
        .evaluate(
            &["a", "x", "y", "direct", "one", "many", "idle", "sharp"],
            16,
            8,
        )
        .unwrap();
    let get = |name| r.get(name).unwrap();
    assert_eq!(get("direct"), get("one"));
    assert_ne!(get("many"), get("one"));
    assert_eq!(get("idle"), get("a"));
    assert_eq!(get("sharp"), get("a"));
    for i in 0..128 {
        let mut u = ((i % 16) as f64 + 0.5) / 16.;
        let mut v = ((i / 16) as f64 + 0.5) / 8.;
        for _ in 0..3 {
            let dx = get("x").sample(u, v).unwrap();
            let dy = get("y").sample(u, v).unwrap();
            u -= 0.25 * f64::from(dx);
            v -= 0.25 * f64::from(dy);
        }
        assert_eq!(get("many").pixels()[i], get("a").sample(u, v).unwrap());
    }
}

#[test]
fn sampling_edits_and_invalid_parameters() {
    let mut s = Session::default();
    s.apply(include_str!("../examples/flow.matdesk")).unwrap();
    let targets = ["brushed", "thin", "thick", "straight"];
    s.evaluate(&targets, 43, 29).unwrap();
    for edit in [
        "traced=flow_warp(source,x,y,.23,7)",
        "traced=flow_warp(source,x,y,.2,7)",
        "brushed=directional_blur(traced,.03,25,6)",
    ] {
        s.apply(edit).unwrap();
        let r = s.evaluate(&targets, 43, 29).unwrap();
        assert!(r.evaluated().contains(&"brushed"));
        assert!(!r.evaluated().contains(&"straight"));
    }
    for expr in [
        "directional_blur(1,-1,0)",
        "directional_blur(1,.26,0)",
        "directional_blur(1,.1,361)",
        "directional_blur(1,.1,0,0)",
        "directional_blur(1,.1,0,33)",
        "flow_warp(1,1,1,1,0)",
        "flow_warp(1,1,1,1,33)",
        "flow_warp(1,rgb(1,0,0),0,1)",
    ] {
        assert!(s.apply(&format!("brushed={expr}")).is_err(), "{expr}");
        assert_eq!(s.evaluate(&targets, 43, 29).unwrap().evaluated_count(), 0);
    }
}
