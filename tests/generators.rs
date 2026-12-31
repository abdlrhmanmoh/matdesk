use matdesk::Session;

#[test]
fn generator_defaults_are_repeatable_bounded_and_nonconstant() {
    for (file, port) in [
        ("dirt", "mask"),
        ("stains", "mask"),
        ("fabric", "height"),
        ("twill", "height"),
        ("grunge", "mask"),
        ("ridges", "height"),
        ("studs", "height"),
        ("scratches", "mask"),
        ("cracks", "mask"),
        ("peeling", "height"),
        ("grime", "mask"),
        ("smudges", "mask"),
        ("spatter", "mask"),
        ("rust", "tone"),
        ("rust_bloom", "level"),
        ("aggregate", "tone"),
        ("gravel", "height"),
        ("river_pebbles", "height"),
        ("fallen_leaves", "height"),
        ("water", "height"),
        ("hide", "height"),
        ("chippings", "height"),
        ("flush_stones", "tone"),
        ("split_wood", "height"),
        ("denim_weave", "tone"),
        ("leather", "height"),
        ("plaster", "height"),
        ("cloth", "height"),
        ("knit", "height"),
        ("cable_knit", "height"),
        ("corrugated", "height"),
        ("tread_plate", "height"),
        ("wire_mesh", "height"),
        ("perforated", "height"),
        ("brush_strokes", "tone"),
        ("grass_tufts", "along"),
    ] {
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
fn stitched_canvas_swaps_appearance_without_recooking_placement() {
    let mut s = Session::default();
    s.load("examples/stitched_canvas.matdesk").unwrap();
    let targets = [
        "height",
        "normal",
        "base_color",
        "roughness",
        "metallic",
        "ao",
        "thread",
    ];
    let run = s.evaluate(&targets, 193, 127).unwrap();
    let height = run.get("height").unwrap().pixels().to_vec();
    let thread = run.get("thread").unwrap().pixels().to_vec();
    let color = run.color("base_color").unwrap().pixels().to_vec();
    assert!(thread.iter().any(|&t| t > 0.9));
    s.apply("aging=@Stains(seed=12,amount=.5)").unwrap();
    let run = s.evaluate(&targets, 193, 127).unwrap();
    assert_ne!(run.color("base_color").unwrap().pixels(), color);
    assert_eq!(run.get("height").unwrap().pixels(), height);
    for name in ["height", "normal", "ao", "bond", "crown", "thread", "weave"] {
        assert!(!run.evaluated().contains(&name), "{name}");
    }
    s.apply("weave=@Fabric(seed=47,repeats=16)").unwrap();
    let run = s.evaluate(&targets, 193, 127).unwrap();
    assert_ne!(run.get("height").unwrap().pixels(), height);
    assert_eq!(run.get("thread").unwrap().pixels(), thread);
    for name in ["bond", "thread", "crown", "aging", "roughness"] {
        assert!(!run.evaluated().contains(&name), "{name}");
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
