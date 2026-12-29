use matdesk::Session;

#[test]
fn wave_phase_matches_wrapped_translation_on_both_axes() {
    let mut s = Session::default();
    s.apply(
        "a=wave(3,2); x=wave(3,2,.1875); y=wave(3,2,-.25); alias=wave(3,2,1); flat=wave(0,0,.5)",
    )
    .unwrap();
    let r = s
        .evaluate(&["a", "x", "y", "alias", "flat"], 16, 8)
        .unwrap();
    let pix = |name| r.get(name).unwrap().pixels();
    assert_eq!(pix("a"), pix("alias"));
    assert_eq!(pix("flat").uniform(), Some(1.));
    for i in 0..128 {
        let (x, y) = (i % 16, i / 16);
        assert!((pix("x")[i] - pix("a")[16 * y + (x + 1) % 16]).abs() < 1e-6);
        assert!((pix("y")[i] - pix("a")[16 * ((y + 7) % 8) + x]).abs() < 1e-6);
        let angle =
            std::f64::consts::PI * (3. * (x as f64 + 0.5) / 16. + 2. * (y as f64 + 0.5) / 8.);
        assert!((pix("a")[i] - angle.sin().powi(2) as f32).abs() < 1e-6);
    }
}

#[test]
fn wave_parameter_identity_and_invalid_edits() {
    let mut s = Session::default();
    for args in ["1,0", "1,1", "2,1", "2,1,.25"] {
        s.apply(&format!("z=wave({args})")).unwrap();
        assert_eq!(s.evaluate(&["z"], 17, 9).unwrap().evaluated(), ["z"]);
    }
    for args in ["1025,0", "1,1025", ".5,1", "1,0,gradient()"] {
        assert!(s.apply(&format!("z=wave({args})")).is_err());
        assert_eq!(s.evaluate(&["z"], 17, 9).unwrap().evaluated_count(), 0);
    }
}

#[test]
fn reusable_sources_are_bounded_and_seed_edits_are_local() {
    let mut s = Session::default();
    s.apply(include_str!("../examples/sources.matdesk"))
        .unwrap();
    let targets = ["rock", "stripes", "buttons", "height", "normal_map"];
    let run = s.evaluate(&targets, 83, 47).unwrap();
    for name in &targets[..4] {
        let field = run.get(name).unwrap().pixels();
        assert!(field.iter().all(|v| (0.0..=1.).contains(v)));
        assert!(field.iter().any(|&v| v != field[0]));
    }
    let before = run.get("rock").unwrap().pixels().to_vec();
    s.apply("rock=@Ridges(seed=62,scale=4,sharpness=2)")
        .unwrap();
    let run = s.evaluate(&targets, 83, 47).unwrap();
    assert_ne!(run.get("rock").unwrap().pixels(), before);
    assert!(!run.evaluated().contains(&"buttons"));
    assert!(!run.evaluated().contains(&"stripes"));
}
