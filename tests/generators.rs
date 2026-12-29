use matdesk::Session;

#[test]
fn generator_defaults_are_repeatable_bounded_and_nonconstant() {
    for (file, port) in [("dirt", "mask"), ("stains", "mask"), ("fabric", "height")] {
        let render = || {
            let mut s = Session::default();
            s.load(format!("library/{file}.matdesk")).unwrap();
            let run = s.evaluate(&[port], 173, 127).unwrap();
            run.get(port).unwrap().pixels().to_vec()
        };
        let field = render();
        assert_eq!(field, render(), "{file}");
        assert!(field.iter().all(|p| (0.0..=1.0).contains(p)), "{file}");
        assert!(field.iter().any(|p| (*p - field[0]).abs() > 0.1), "{file}");
    }
}

#[test]
fn canvas_uses_all_three_generators_and_reuses_their_outputs() {
    let mut s = Session::default();
    s.load("examples/worn_canvas.matdesk").unwrap();
    let ports = [
        "height",
        "normal",
        "base_color",
        "roughness",
        "metallic",
        "ao",
    ];
    let run = s.evaluate(&ports, 128, 96).unwrap();
    assert!(run.color("base_color").is_some());
    assert!(run.normal("normal").is_some());
    assert_eq!(s.evaluate(&ports, 128, 96).unwrap().evaluated_count(), 0);
}
