use strata::{Error, Graph, Node, Session};

#[test]
fn identity_survives_alias_and_cache_but_not_arithmetic() {
    let mut s = Session::default();
    s.apply("a=gradient(); m=(a-.5)*(a-.5) | histogram_scan(.08,0); ids=flood_fill(m); alias=ids; r=alias | region_random(17); edge=edge_detect(m)").unwrap();
    let run = s.evaluate(&["r", "edge"], 8, 3).unwrap();
    let labels = run.get("alias").unwrap().labels().unwrap();
    assert_eq!(&labels[..8], &[1, 1, 0, 0, 0, 0, 1, 1]);
    assert_eq!(
        &run.get("edge").unwrap().pixels().to_vec()[..8],
        &[0., 1., 1., 0., 0., 1., 1., 0.]
    );
    let before = run.get("r").unwrap().pixels().to_vec();
    assert_eq!(before[0], before[7]);
    assert_eq!(before[3], 0.);
    assert!(s.apply("alias=ids+0").is_err());
    assert_eq!(s.evaluate(&["r"], 8, 3).unwrap().evaluated_count(), 0);
    s.apply("r=region_random(alias,18)").unwrap();
    let run = s.evaluate(&["r"], 8, 3).unwrap();
    assert_eq!(run.evaluated(), &["r"]);
    assert_ne!(run.get("r").unwrap().pixels(), before);
    s.apply("m=1").unwrap();
    let run = s.evaluate(&["r"], 8, 3).unwrap();
    assert_eq!(run.get("ids").unwrap().labels().unwrap(), &[1; 24]);
    assert!(run.evaluated().contains(&"r"));
}

#[test]
fn invalid_parameters() {
    for expr in [
        "cells(1,0,2,.2)",
        "cells(2,3,4,1.1)",
        "distance(1,0)",
        "bevel(0,-1)",
        "slope_blur(1,0,.3,1)",
        "slope_blur(1,0,.1,33)",
        "histogram_scan(1,.5,-1)",
        "region_random(0,1)",
        "flood_fill(1,2)",
    ] {
        assert!(
            Session::default().apply(&format!("a={expr}")).is_err(),
            "{expr}"
        );
    }
    assert_eq!(
        Graph::default().insert(
            "a",
            Node::Cells {
                seed: 0,
                periods: [3, 4],
                jitter: f32::NAN
            }
        ),
        Err(Error::NonFinite)
    );
}

#[test]
fn slope_and_scan() {
    let mut s = Session::default();
    s.apply("a=gradient(); b=a | slope_blur(1,.2,4); c=slope_blur(a,a,0,3); d=a | slope_blur(a*8,.25,1); e=histogram_scan(a,.5,.5); f=a | edge_detect()").unwrap();
    let run = s.evaluate(&["b", "c", "d", "e", "f"], 4, 4).unwrap();
    let row = |name| run.get(name).unwrap().pixels().to_vec()[..4].to_vec();
    assert_eq!(row("a"), row("b"));
    assert_eq!(row("a"), row("c"));
    assert_eq!(row("d"), [0.5, 0.5, 0.75, 0.75]);
    assert_eq!(row("e"), [0., 0.25, 0.75, 1.]);
    assert_eq!(row("f"), [0.75, 0.25, 0.25, 0.75]);
}

#[test]
fn example_repeat_and_partial_edit() {
    let mut s = Session::default();
    s.apply(include_str!("../examples/cobblestone.strata"))
        .unwrap();
    let first = s
        .evaluate(&["height"], 175, 137)
        .unwrap()
        .get("height")
        .unwrap()
        .pixels()
        .to_vec();
    s.clear_cache();
    assert_eq!(
        s.evaluate(&["height"], 175, 137)
            .unwrap()
            .get("height")
            .unwrap()
            .pixels(),
        first
    );
    s.apply("lift=regions | region_random(234)").unwrap();
    let run = s.evaluate(&["height"], 175, 137).unwrap();
    assert!(!run.evaluated().contains(&"regions"));
    assert!(!run.evaluated().contains(&"shoulder"));
    assert_ne!(run.get("height").unwrap().pixels(), first);
}
