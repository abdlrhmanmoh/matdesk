use matdesk::Session;

#[test]
fn nearest_source_cache_tracks_both_inputs() {
    let mut s = Session::default();
    let graph = "m=1\na=.2\nz=nearest_source(source=a,mask=m)";
    s.apply(graph).unwrap();
    let cold = s.evaluate(&["z"], 13, 7).unwrap();
    assert_eq!(cold.get("z").unwrap().pixels(), &[0.2; 91]);
    let piped = "m=1\na=.2\nz=m | nearest_source(source=a)";
    s.apply(piped).unwrap();
    let warm = s.evaluate(&["z"], 13, 7).unwrap();
    assert_eq!(warm.evaluated_count(), 0);
    assert!(warm.hits() >= 3);
    let edit = piped.replace(".2", ".7");
    s.apply(&edit).unwrap();
    let changed = s.evaluate(&["z"], 13, 7).unwrap();
    assert!(changed.evaluated().contains(&"z") && changed.hits() > 0);
    assert_eq!(changed.get("z").unwrap().pixels(), &[0.7; 91]);
    s.apply(&edit.replace("m=1", "m=.5")).unwrap();
    let empty = s.evaluate(&["z"], 13, 7).unwrap();
    assert!(empty.evaluated().contains(&"z") && empty.hits() > 0);
    assert_eq!(empty.get("z").unwrap().pixels(), &[0.; 91]);
}

#[test]
fn nearest_source_types_and_example() {
    for args in [
        "rgb(1,0,0),1",
        "1,normal(gradient(),.1)",
        "1,scatter_layout(1,2,.1,.2,0)",
    ] {
        let mut s = Session::default();
        assert!(s.apply(&format!("z=nearest_source({args})")).is_err());
    }
    let mut s = Session::default();
    s.apply(include_str!("../examples/nearest_source.matdesk"))
        .unwrap();
    let run = s.evaluate(&["base_color", "height"], 31, 19).unwrap();
    assert!(run.color("base_color").is_some());
    assert!(run.get("height").is_some());
}
