use matdesk::Session;

#[test]
fn ramp_wrap_and_legacy_forms() {
    let mut s = Session::default();
    s.apply("a=gradient(); g=a*8; up=slope_warp(a,g,.25); down=a | slope_warp(guide=g,amount=-.25);
        lo=a | slope_blur(g,.25,2,mode=min); hi=slope_blur(a,g,.25,2,mode=max);
        old=slope_blur(input=a,guide=g,radius=.25,samples=2); mean=a | slope_blur(g,.25,2,mode=blur);
        xy=warp(a,1,0,.125)").unwrap();
    let run = s
        .evaluate(&["up", "down", "lo", "hi", "old", "mean", "xy"], 8, 4)
        .unwrap();
    let row = |name| run.get(name).unwrap().pixels().to_vec()[..8].to_vec();
    // One pixel of travel. Wrapped central differences reverse both end slopes.
    for i in 0..8 {
        let j = if i == 0 || i == 7 { (i + 7) % 8 } else { i + 1 };
        let a = row("a")[i];
        let b = row("a")[j];
        assert_eq!(row("up")[i], b);
        assert_eq!(row("down")[i], row("a")[(i + 8 + i - j) % 8]);
        assert_eq!(row("lo")[i], a.min(b));
        assert_eq!(row("hi")[i], a.max(b));
        assert_eq!(row("old")[i], (a + b) * 0.5);
        assert_eq!(row("xy")[i], row("a")[(i + 1) % 8]);
    }
    assert_eq!(row("mean"), row("old"));
}

#[test]
fn flat_and_zero_are_identity() {
    let mut s = Session::default();
    s.apply("a=noise(2,4); b=slope_warp(a,1,.25); c=slope_warp(a,a,0); d=slope_blur(a,1,.25,32,mode=min); e=slope_blur(a,a,0,1,mode=max)").unwrap();
    let outputs = ["b", "c", "d", "e"];
    let run = s.evaluate(&outputs, 13, 27).unwrap();
    for output in outputs {
        assert_eq!(
            run.get(output).unwrap().pixels(),
            run.get("a").unwrap().pixels()
        );
    }
}

#[test]
fn invalid_slope_calls() {
    for expr in [
        "slope_blur(1,1,.1,2,mode=median)",
        "slope_blur(1,1,.1,0,mode=min)",
        "slope_blur(1,1,.3,2,mode=max)",
        "slope_warp(1,1,-.26)",
        "slope_warp(1,1,.26)",
        "slope_warp(1,rgb(1,0,0),.1)",
        "slope_blur(rgb(1,0,0),1,.1,2,mode=min)",
    ] {
        assert!(
            Session::default().apply(&format!("a={expr}")).is_err(),
            "{expr}"
        );
    }
}

#[test]
fn example_edits_invalidate_only_dependents() {
    let mut s = Session::default();
    s.apply(include_str!("../examples/slope.matdesk")).unwrap();
    let first = s
        .evaluate(&["height"], 127, 83)
        .unwrap()
        .get("height")
        .unwrap()
        .pixels()
        .to_vec();
    s.apply("cut=bent | slope_blur(guide,.012,6,mode=max)")
        .unwrap();
    let run = s.evaluate(&["height"], 127, 83).unwrap();
    assert!(run.evaluated().contains(&"cut"));
    assert!(!run.evaluated().contains(&"bent"));
    assert_ne!(run.get("height").unwrap().pixels(), first);
    s.apply("bent=mask | slope_warp(guide,-.024)").unwrap();
    let run = s.evaluate(&["height"], 127, 83).unwrap();
    for node in ["bent", "cut", "soft", "height"] {
        assert!(run.evaluated().contains(&node));
    }
    assert!(!run.evaluated().contains(&"guide"));
}
