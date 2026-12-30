use matdesk::{Session, srgb_to_linear};

#[test]
fn palette_decodes_once_and_preserves_stops_for_both_interpolations() {
    let mut s = Session::default();
    s.load("examples/palettes.matdesk").unwrap();
    let stops = [[68, 38, 24], [167, 108, 57], [233, 199, 142]]
        .map(|rgb| rgb.map(|v| srgb_to_linear(v as f32 / 255.)));
    for (value, slot) in [(0., 0), (0.5, 1), (1., 2)] {
        s.apply(&format!("ramp={value}")).unwrap();
        let run = s.evaluate_outputs(&["linear", "eased"], 17, 9).unwrap();
        for key in ["linear", "eased"] {
            assert_eq!(run.color(key).unwrap().pixels()[0], stops[slot]);
        }
    }
    for (value, lo, linear, eased) in [
        (0.125, 0, 0.25, 0.15625),
        (0.25, 0, 0.5, 0.5),
        (0.75, 1, 0.5, 0.5),
    ] {
        s.apply(&format!("ramp={value}")).unwrap();
        let run = s.evaluate_outputs(&["linear", "eased"], 7, 3).unwrap();
        for (key, t) in [("linear", linear), ("eased", eased)] {
            let rgb = run.color(key).unwrap().pixels()[0];
            for (i, v) in rgb.iter().enumerate() {
                let expected = stops[lo][i] * (1. - t) + stops[lo + 1][i] * t;
                assert!((v - expected).abs() < 1e-6);
            }
        }
    }
    assert!(
        s.load_with_parameters("examples/palettes.matdesk", &[("pivot".into(), "1".into())])
            .is_err()
    );
}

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
