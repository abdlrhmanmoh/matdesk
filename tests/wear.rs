use matdesk::{Bitmap, BitmapFilter::Nearest, Session};

#[test]
fn supplied_maps_distinguish_exposure_from_recesses() {
    let mut s = Session::default();
    s.load("examples/materials/surface_wear.matdesk").unwrap();
    for (name, bytes) in [
        ("bend", [255, 0, 255, 0]),
        ("visibility", [255, 255, 0, 0]),
        ("variation", [255; 4]),
    ] {
        s.bind_bitmap(name, Bitmap::gray8(4, 1, &bytes, Nearest).unwrap())
            .unwrap();
    }
    let r = s.evaluate(&["abrasion", "deposits"], 4, 3).unwrap();
    assert_eq!(
        r.get("abrasion").unwrap().pixels(),
        [1., 0., 0., 0.].repeat(3)
    );
    assert_eq!(
        r.get("deposits").unwrap().pixels(),
        [0., 1., 1., 1.].repeat(3)
    );
}

#[test]
fn variation_only_modulates_evidence_and_leaves_relief_cached() {
    let mut s = Session::default();
    s.load("examples/wear.matdesk").unwrap();
    let targets = [
        "height",
        "base_color",
        "metallic",
        "roughness",
        "normal",
        "ao",
        "abrasion",
        "deposits",
    ];
    let r = s.evaluate(&targets, 127, 83).unwrap();
    for name in ["abrasion", "deposits", "roughness", "metallic"] {
        let pixels = r.get(name).unwrap().pixels();
        assert!(pixels.iter().all(|x| (0.0..=1.).contains(x)));
        assert!(pixels.iter().any(|&x| x > 0.1), "{name}");
    }
    s.apply("variation=noise(9,6)").unwrap();
    let r = s.evaluate(&targets, 127, 83).unwrap();
    assert!(r.evaluated().contains(&"base_color"));
    for name in ["height", "bend", "normal", "ao"] {
        assert!(!r.evaluated().contains(&name));
    }
    s.apply("bend=.5; ao=1").unwrap();
    let r = s.evaluate(&["abrasion", "deposits"], 127, 83).unwrap();
    for name in ["abrasion", "deposits"] {
        assert!(r.get(name).unwrap().pixels().iter().all(|&x| x == 0.));
    }
}
