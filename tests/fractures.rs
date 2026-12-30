use matdesk::{EngineConfig, Session};

fn render(overrides: &[(&str, &str)]) -> [Vec<f32>; 5] {
    let mut s = Session::default();
    let params: Vec<_> = overrides
        .iter()
        .map(|&(k, v)| (k.into(), v.into()))
        .collect();
    s.load_with_parameters("examples/materials/fractures.matdesk", &params)
        .unwrap();
    let names = ["primary", "branches", "crack", "chips", "cut"];
    let run = s.evaluate_outputs(&names, 384, 256).unwrap();
    names.map(|n| run.get(n).unwrap().pixels().to_vec())
}

#[test]
fn every_hairline_reaches_a_major_crack() {
    let [primary, branches, ..] = render(&[]);
    // Independent four-neighbor search on the torus, starting at contacts.
    let mut reached = vec![false; branches.len()];
    let mut pending: Vec<_> = (0..branches.len())
        .filter(|&i| primary[i] > 0.5 && branches[i] > 0.)
        .collect();
    assert!(
        branches
            .iter()
            .enumerate()
            .any(|(i, &v)| v > 0.5 && primary[i] == 0.)
    );
    while let Some(i) = pending.pop() {
        if reached[i] || branches[i] == 0. {
            continue;
        }
        reached[i] = true;
        let x = i % 384;
        pending.extend([
            i - x + (x + 383) % 384,
            i - x + (x + 1) % 384,
            (i + 384) % branches.len(),
            (i + branches.len() - 384) % branches.len(),
        ]);
    }
    for (i, v) in branches.iter().enumerate() {
        assert_eq!(*v > 0., reached[i]);
    }
}

#[test]
fn depth_and_wear_do_not_relocate_cracks() {
    let original = EngineConfig::new(1).run(|| render(&[]));
    assert_eq!(original, EngineConfig::new(4).run(|| render(&[])));
    let deeper = render(&[("depth", ".4")]);
    assert_eq!(original[..4], deeper[..4]);
    assert_ne!(original[4], deeper[4]);
    let intact = render(&[("wear", "0")]);
    assert_eq!(original[..3], intact[..3]);
    assert!(original[3].iter().any(|v| *v > 0.1));
    assert!(intact[3].iter().all(|v| *v == 0.));
    assert_ne!(original[2], render(&[("width", ".025")])[2]);
}
