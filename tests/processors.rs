use matdesk::{EngineConfig, Session};

fn render(source: &str, threads: usize, w: u32, h: u32) -> Vec<f32> {
    EngineConfig::new(threads).run(|| {
        let mut s = Session::default();
        s.apply(source).unwrap();
        let run = s.evaluate(&["height"], w, h).unwrap();
        run.get("height").unwrap().pixels().to_vec()
    })
}

#[test]
fn wrapped_taps_on_both_axes() {
    let pixels = render(
        "g=pixel_processor(0,0,u,1,v,2);height=pixel_processor(g,0,mul,0,tap_x,.125,tap_y,-.25)",
        1,
        8,
        4,
    );
    let g = |x: usize, y: usize| (x as f32 + 0.5) / 8. + (y as f32 + 0.5) / 2.;
    for (i, &p) in pixels.iter().enumerate() {
        let (x, y) = (i % 8, i / 8);
        assert_eq!(p, g((x + 1) % 8, y) + g(x, (y + 3) % 4));
    }
}

#[test]
fn deterministic_both_domains() {
    let example = include_str!("../examples/processors.matdesk");
    let source = example.replace("wave,1", "wave,1,random,.1");
    let run = |s: &str, n| render(s, n, 513, 257);
    let a = run(&source, 1);
    assert_eq!(a, run(&source, 4));
    for changed in [source.replace("42", "43"), source.replace("0,7", "0,8")] {
        assert!(a != run(&changed, 4));
    }
    assert!(run(example, 1).iter().any(|&p| p > 0.5));
}

#[test]
fn pattern_clamps_and_skips() {
    let p = render(
        "l=pattern_processor(0,2,1,0,u,4,add,-1);height=splatter(l,0,1)",
        1,
        6,
        2,
    );
    assert_eq!(p, [0., 0., 0., 1., 1., 1.].repeat(2));
}

#[test]
fn rejected_edits_and_selective_rebuilds() {
    let mut s = Session::default();
    s.apply("g=gradient(); p=pixel_processor(g,7,add,.1); l=pattern_processor(p,4,3,8,mul,.5); height=splatter(l,0,1)").unwrap();
    let eval = |s: &mut Session| s.evaluate(&["height"], 37, 23).unwrap().evaluated_count();
    eval(&mut s);
    for bad in [
        "p=pixel_processor(g,7)",
        "p=pixel_processor(g,7,foo,1)",
        "p=pixel_processor(rgb(1,0,0),7,u,1)",
        "l=pattern_processor(p,257,2,8,mul,.5)",
        &format!("p=pixel_processor(g,7{})", ",u,1".repeat(33)),
    ] {
        assert!(s.apply(bad).is_err(), "{bad}");
    }
    assert_eq!(eval(&mut s), 0);
    s.apply("l=pattern_processor(p,4,3,8,mul,.6)").unwrap();
    assert_eq!(eval(&mut s), 2);
    s.apply("p=pixel_processor(g,7,mul,.1)").unwrap();
    assert_eq!(eval(&mut s), 3);
}

#[test]
fn overflow_is_not_hidden_by_clamping() {
    for args in ["pixel_processor(1,0", "pattern_processor(1,1,1,0"] {
        let mut s = Session::default();
        s.apply(&format!("p={args},mul,1e30,mul,1e30)")).unwrap();
        assert!(s.evaluate(&["p"], 7, 5).is_err());
    }
}
