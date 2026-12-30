use matdesk::Session;

#[test]
fn variant_limits_and_optional_single_mask() {
    let mut s = Session::default();
    s.apply("l=scatter_layout(1,2,.1,.2,0)").unwrap();
    for n in 0..=17 {
        let pairs = ",1,1".repeat(n);
        assert_eq!(
            s.apply(&format!("x=splatter(l,0{pairs})")).is_ok(),
            (1..=16).contains(&n),
            "{n} variants"
        );
    }
    s.apply("x=splatter(l,0,1)").unwrap();
    assert!(s.apply("x=splatter(l,0,1,1,1)").is_err());
}

fn scatter(seed: u64, density: &str) -> Vec<f32> {
    let mut s = Session::default();
    s.apply(&format!(
        "l=scatter_layout({seed},32,.08,.3,360{density}); x=splatter(l,0,gradient())"
    ))
    .unwrap();
    s.evaluate(&["x"], 79, 53)
        .unwrap()
        .get("x")
        .unwrap()
        .pixels()
        .to_vec()
}

#[test]
fn repeatable_and_density_thins_without_moving_stamps() {
    let all = scatter(u64::MAX, "");
    assert_eq!(all, scatter(u64::MAX, ",1"));
    assert_ne!(all, scatter(u64::MAX - 1, ""));
    assert!(scatter(17, ",0").iter().all(|x| *x == 0.));
    let thin = scatter(u64::MAX, ",noise(5,3,3)");
    assert_ne!(thin, all);
    assert!(thin.iter().zip(&all).all(|(&x, &y)| x == 0. || y != 0.));
    assert!(thin.iter().zip(&all).any(|(&x, &y)| x != 0. && x == y));
}

#[test]
fn mixed_native_and_graph_sources_share_coordinates_masks_and_choices() {
    let mut s = Session::default();
    s.load("examples/forest_floor.matdesk").unwrap();
    s.apply(
        "g=gradient(); disc=circle(.5,.5,.3)|levels(-.01,.01,1)|invert();
        black=rgb(0,0,0); red=rgb(1,0,0);
        leaf_red=fresh.height | gradient_map(black,red); ramp=g | gradient_map(black,red);
        a=splatter(fall,0,fresh.height,fresh.mask,g,disc);
        b=fall | splatter(black,leaf_red,fresh.mask,ramp,disc)",
    )
    .unwrap();
    let run = s.evaluate(&["a", "b"], 123, 81).unwrap();
    let gray = run.get("a").unwrap().pixels();
    assert!(gray.iter().any(|x| *x > 0.5));
    for (&x, &rgb) in gray.iter().zip(run.color("b").unwrap().pixels().iter()) {
        assert_eq!([x, 0., 0.], rgb);
    }
}

#[test]
fn tint_only_recooks_color_and_layout_edits_recook_all_passes() {
    let mut s = Session::default();
    s.load("examples/forest_floor.matdesk").unwrap();
    let targets = ["mask", "base_color", "height", "normal", "roughness", "ao"];
    let before = s
        .evaluate(&targets, 96, 73)
        .unwrap()
        .color("base_color")
        .unwrap()
        .clone();
    assert_eq!(s.evaluate(&targets, 96, 73).unwrap().evaluated_count(), 0);
    s.apply("fresh=@Leaf(seed=35,green=.09,bend=1.1)").unwrap();
    let run = s.evaluate(&targets, 96, 73).unwrap();
    assert_ne!(&before, run.color("base_color").unwrap());
    for name in [
        "fall",
        "mask",
        "height",
        "roughness",
        "normal",
        "ao",
        "fresh.mask",
        "density",
    ] {
        assert!(!run.evaluated().contains(&name), "{name}");
    }
    s.apply("fall=scatter_layout(42,35,.14,.25,90,density)")
        .unwrap();
    let run = s.evaluate(&targets, 96, 73).unwrap();
    for target in targets {
        assert!(run.evaluated().contains(&target));
    }
    assert!(!run.evaluated().contains(&"fresh.mask"));
}

#[test]
fn invalid_edits_leave_cache_intact() {
    let mut s = Session::default();
    s.apply("l=scatter_layout(1,3,.2,.3,0); c=rgb(1,0,0); x=splatter(l,0,1)")
        .unwrap();
    s.evaluate(&["x"], 17, 13).unwrap();
    for bad in [
        "scatter_layout(1,65537,.01,.01,0)",
        "scatter_layout(1,1100,.1,.5,0)",
        "scatter_layout(1,2,0,.1,1)",
        "scatter_layout(1,1,.1,1,361)",
        "scatter_layout(1,1,.1,1,0,c)",
        "splatter(0,0,1)",
        "splatter(l,0,c)",
        "splatter(l,c,c,c)",
        "splatter(l,0,1,1,c,1)",
        "splatter(l,0,1,1,1)",
        "splatter(l,0,normal(1,.1))",
        "l+1",
    ] {
        assert!(s.apply(&format!("x={bad}")).is_err(), "{bad}");
    }
    assert_eq!(s.evaluate(&["x"], 17, 13).unwrap().evaluated_count(), 0);
}

/// A graph that gives the largest size as a parameter has no way to lower the smallest too.
#[test]
fn no_stamp_is_larger_than_the_largest() {
    let mut s = Session::default();
    s.apply("a=splatter(scatter_layout(1,30,.2,.05,360),0,1); b=splatter(scatter_layout(1,30,.05,.05,360),0,1)")
        .unwrap();
    let run = s.evaluate(&["a", "b"], 64, 64).unwrap();
    assert_eq!(
        run.get("a").unwrap().pixels().to_vec(),
        run.get("b").unwrap().pixels().to_vec()
    );
}
