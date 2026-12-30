use matdesk::{EngineConfig, Session};

fn render(overrides: &[(&str, &str)]) -> [Vec<f32>; 4] {
    let mut s = Session::default();
    let params: Vec<_> = overrides
        .iter()
        .map(|&(k, v)| (k.into(), v.into()))
        .collect();
    s.load_with_parameters("examples/materials/mineral_veins.matdesk", &params)
        .unwrap();
    let outputs = ["distance", "core", "branches", "veins"];
    let run = s.evaluate_outputs(&outputs, 384, 256).unwrap();
    outputs.map(|key| run.get(key).unwrap().pixels().to_vec())
}

#[test]
fn vein_controls_do_not_reseed_the_rock() {
    let [distance, core, branches, veins] = EngineConfig::new(1).run(|| render(&[]));
    assert_eq!(veins, EngineConfig::new(4).run(|| render(&[]))[3]);
    assert!(veins.iter().all(|x| (0.0..=1.0).contains(x)));
    let [path, wide, ..] = render(&[("width", ".024")]);
    assert_eq!(path, distance);
    assert!(core.iter().zip(&wide).all(|(a, b)| a <= b));
    assert_ne!(wide, core);
    let [_, trunk, none, _] = render(&[("branches", "0")]);
    assert_eq!(trunk, core);
    assert!(branches.iter().any(|&x| x > 0.2));
    assert!(none.iter().all(|&x| x == 0.));
    assert_ne!(render(&[("bend", "0")])[0], distance);
}

#[test]
fn veins_cross_both_boundaries_without_a_cut() {
    let [distance, core, ..] = render(&[]);
    // Test adjacent samples, not equality at opposite texel centers. Each seam
    // must carry a vein, and its distance gradient must be typical of the tile.
    for (stride, lines, steps, offset) in [(1, 256, 384, 384), (384, 384, 256, 1)] {
        let mut across = 0.;
        let mut interior = 0.;
        let mut crossings = 0;
        for line in 0..lines {
            let start = line * offset;
            let end = start + (steps - 1) * stride;
            across += (distance[start] - distance[end]).abs();
            if core[start].min(core[end]) > 0.25 {
                crossings += 1;
            }
            for i in (start..end).step_by(stride) {
                interior += (distance[i] - distance[i + stride]).abs();
            }
        }
        assert!(crossings > 0);
        assert!(across < interior * 3. / (steps - 1) as f32);
    }
}
