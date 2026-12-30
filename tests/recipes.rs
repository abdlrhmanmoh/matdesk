use matdesk::{EngineConfig, Session, inspect::MAPS};

// A small non-square material contract. Larger default renders are checked
// separately against the reviewed display baselines in scripts/visual.py.
fn check(file: &str, pigment: &str, mask: &str) {
    let targets = [MAPS[0], MAPS[1], MAPS[2], MAPS[3], MAPS[4], MAPS[5], mask];
    let render = |workers| {
        EngineConfig::new(workers).run(|| {
            let mut s = Session::default();
            s.load(file).unwrap();
            let run = s.evaluate_outputs(&targets, 151, 97).unwrap();
            let color = run.color("base_color").unwrap().pixels().to_vec();
            let normals = run.normal("normal").unwrap().pixels().to_vec();
            let fields = targets[2..]
                .iter()
                .map(|key| run.get(key).unwrap().pixels().to_vec())
                .collect::<Vec<_>>();
            assert!(
                color.iter().flatten().all(|x| (0.0..=1.0).contains(x)),
                "{file}"
            );
            for normal in &normals {
                assert!((normal.iter().map(|x| x * x).sum::<f32>() - 1.).abs() < 1e-5);
            }
            for field in &fields[..4] {
                assert!(field.iter().all(|x| (0.0..=1.0).contains(x)), "{file}");
            }
            assert!(fields[4].iter().any(|v| *v != fields[4][0]));
            assert_eq!(
                s.evaluate_outputs(&targets, 151, 97)
                    .unwrap()
                    .evaluated_count(),
                0
            );
            s.load_with_parameters(file, &[(pigment.into(), "0".into())])
                .unwrap();
            let edited = s.evaluate_outputs(&targets, 151, 97).unwrap();
            assert_ne!(edited.color("base_color").unwrap().pixels().to_vec(), color);
            for name in &targets[1..] {
                assert!(
                    !edited.evaluated().contains(name),
                    "{name} was recomputed in {file}"
                );
            }
            assert_eq!(edited.normal("normal").unwrap().pixels().to_vec(), normals);
            for (name, old) in targets[2..].iter().zip(&fields) {
                assert_eq!(edited.get(name).unwrap().pixels().to_vec(), *old);
            }
            (color, normals, fields)
        })
    };
    assert_eq!(render(1), render(4));
}

#[test]
fn oak_stain_only_recolors_the_planks() {
    check("examples/oak/planks.matdesk", "stain", "board");
}

#[test]
fn marble_pigment_does_not_etch_the_stone() {
    check("examples/marble/slab.matdesk", "pigment", "veins");
}

#[test]
fn concrete_dust_leaves_the_fracture_network_alone() {
    check("examples/concrete/panel.matdesk", "dust", "crack");
}
