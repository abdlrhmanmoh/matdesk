use matdesk::Session;

#[test]
fn default_grid_covers_every_texel_once_even_on_cell_edges() {
    for (cols, rows) in [(1, 1), (3, 4), (6, 7), (12, 10), (17, 23)] {
        for stagger in [0., 0.5] {
            let mut s = Session::default();
            s.apply(&format!("layout=grid_layout({cols},{rows},stagger={stagger}); outmap=splatter(layout,0,1,.5)")).unwrap();
            for (w, h) in [(1, 1), (3, 7), (13, 5), (16, 8), (41, 31)] {
                let run = s.evaluate(&["outmap"], w, h).unwrap();
                for (i, &v) in run.get("outmap").unwrap().pixels().iter().enumerate() {
                    assert_eq!(v, 0.5, "{cols}x{rows} stagger {stagger} on {w}x{h} at {i}");
                }
            }
        }
    }
}

#[test]
fn stagger_wraps_a_pattern_across_the_horizontal_seam() {
    let mut s = Session::default();
    s.apply("l=grid_layout(2,2,stagger=.5); a=splatter(l,0,gradient())")
        .unwrap();
    let run = s.evaluate(&["a"], 8, 4).unwrap();
    let pixels = run.get("a").unwrap().pixels();
    for i in 0..32 {
        let local = (i + if i >= 16 { 2 } else { 0 }) % 4;
        assert_eq!(pixels[i], (local as f32 + 0.5) / 4.);
    }
}

#[test]
fn controls_are_sampled_per_candidate_not_per_destination() {
    let mut s = Session::default();
    s.apply(
        "m=histogram_scan(gradient(),.5,0);
             a=grid_layout(2,1,density=m); keep=splatter(a,0,1);
             b=grid_layout(2,1,size_map=m); size=splatter(b,0,1);
             c=grid_layout(2,1,degrees=180,rotation_map=m); flip=splatter(c,0,gradient());
             d=grid_layout(2,1,scale=0); blank=splatter(d,.25,1)",
    )
    .unwrap();
    let run = s
        .evaluate(&["keep", "size", "flip", "blank"], 8, 3)
        .unwrap();
    for name in ["keep", "size"] {
        assert_eq!(
            run.get(name).unwrap().pixels(),
            [0., 0., 0., 0., 1., 1., 1., 1.].repeat(3)
        );
    }
    assert_eq!(
        run.get("flip").unwrap().pixels(),
        [0.125, 0.375, 0.625, 0.875, 0.875, 0.625, 0.375, 0.125].repeat(3)
    );
    assert_eq!(run.get("blank").unwrap().pixels(), vec![0.25; 24]);
}

#[test]
fn map_edits_only_rebuild_dependent_layouts() {
    let mut s = Session::default();
    s.apply(include_str!("../examples/grid.matdesk")).unwrap();
    let targets = ["height", "base_color", "marks"];
    let before = s
        .evaluate(&targets, 83, 47)
        .unwrap()
        .get("marks")
        .unwrap()
        .pixels()
        .to_vec();
    for edit in ["keep=1", "turn=.125", "size=.3"] {
        s.apply(edit).unwrap();
        let run = s.evaluate(&targets, 83, 47).unwrap();
        assert!(run.evaluated().contains(&"varied"));
        assert!(run.evaluated().contains(&"marks"));
        assert!(!run.evaluated().contains(&"bond"));
        assert!(!run.evaluated().contains(&"base_color"));
    }
    s.apply(include_str!("../examples/grid.matdesk")).unwrap();
    assert_eq!(
        s.evaluate(&targets, 83, 47)
            .unwrap()
            .get("marks")
            .unwrap()
            .pixels(),
        before
    );
    for args in [
        "0,1",
        "1,257",
        "1,1,jitter=1.1",
        "2,3,stagger=-1",
        "2,2,scale=2",
        "3,3,degrees=361",
        "2,2,density=rgb(0,0,0)",
        "2,2,size_map=bond",
        "1,1,rotation_map=base_color",
    ] {
        assert!(
            s.apply(&format!("varied=grid_layout({args})")).is_err(),
            "{args}"
        );
        assert_eq!(s.evaluate(&targets, 83, 47).unwrap().evaluated_count(), 0);
    }
}
