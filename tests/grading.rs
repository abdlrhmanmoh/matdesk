use matdesk::Session;

#[test]
fn channel_levels_are_neutral_and_a_red_edit_reuses_relief() {
    let mut s = Session::default();
    let graph = "examples/channel_levels.matdesk";
    let targets = ["graded", "source", "normal", "height"];
    s.load(graph).unwrap();
    let first = s.evaluate_outputs(&targets, 63, 37).unwrap();
    assert_eq!(first.color("source"), first.color("graded"));
    let source = first.color("source").unwrap().pixels().to_vec();
    s.load_with_parameters(graph, &[("red_gamma".into(), ".5".into())])
        .unwrap();
    let run = s.evaluate_outputs(&targets, 63, 37).unwrap();
    for name in ["normal", "source", "height"] {
        assert!(!run.evaluated().contains(&name));
    }
    for (original, pixel) in source
        .iter()
        .zip(run.color("graded").unwrap().pixels().iter())
    {
        assert_eq!(original[1..], pixel[1..]);
        assert!((original[0] * original[0] - pixel[0]).abs() < 1e-6);
    }
    assert!(
        s.load_with_parameters(graph, &[("red_gamma".into(), "0".into())])
            .is_err()
    );
    assert_eq!(
        s.evaluate_outputs(&targets, 63, 37)
            .unwrap()
            .evaluated_count(),
        0
    );
}

#[test]
fn channel_levels_preserve_hdr_residual_and_forward_white_and_black() {
    let mut s = Session::default();
    s.load("examples/channel_levels.matdesk").unwrap();
    s.apply("source=rgb(-.25,.5,1.25); adjusted=source | @ChannelLevels(green_black=.25,green_white=.75,green_gamma=.5)").unwrap();
    let r = s.evaluate_outputs(&["graded", "adjusted"], 7, 3).unwrap();
    assert_eq!(r.color("graded").unwrap().pixels()[0], [-0.25, 0.5, 1.25]);
    assert_eq!(
        r.color("adjusted").unwrap().pixels()[0],
        [-0.25, 0.25, 1.25]
    );
}
