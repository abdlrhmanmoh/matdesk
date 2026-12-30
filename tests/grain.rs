use matdesk::{EngineConfig, Session};

const GRAIN: &str = "examples/materials/oak_grain.matdesk";

fn fields<const N: usize>(
    params: &[(&str, &str)],
    targets: [&str; N],
    w: u32,
    h: u32,
) -> [Vec<f32>; N] {
    let mut session = Session::default();
    let overrides: Vec<_> = params
        .iter()
        .map(|&(k, v)| (k.to_string(), v.to_string()))
        .collect();
    session.load_with_parameters(GRAIN, &overrides).unwrap();
    let run = session.evaluate_outputs(&targets, w, h).unwrap();
    targets.map(|key| run.get(key).unwrap().pixels().to_vec())
}

#[test]
fn wood_controls_change_the_saw_cut_and_grain_independently() {
    let targets = ["board", "edge", "grain", "knot", "fiber"];
    let render = |params: &[(&str, &str)]| fields(params, targets, 173, 127);
    let first = EngineConfig::new(1).run(|| render(&[]));
    assert_eq!(first, EngineConfig::new(4).run(|| render(&[])));
    let second = render(&[("seed", "91")]);
    assert_eq!(first[..2], second[..2]);
    for (a, b) in first.iter().zip(&second).skip(2) {
        assert_ne!(a, b);
        assert!(a.iter().all(|x| (0.0..=1.0).contains(x)));
    }
    let plain = render(&[("knots", "0")]);
    assert!(plain[3].iter().all(|x| *x == 0.));
    let denser = render(&[("rings", "22")]);
    assert_ne!(first[2], denser[2]);
    assert_eq!(first[3..], denser[3..]);
}

#[test]
fn vertical_grain_transposes_layout_and_detail() {
    let render = |direction| fields(&[("vertical", direction)], ["board", "grain"], 128, 128);
    for (horizontal, vertical) in render("0").iter().zip(render("1")) {
        for (i, v) in horizontal.iter().enumerate() {
            assert_eq!(*v, vertical[i % 128 * 128 + i / 128]);
        }
    }
}

#[test]
fn octave_ridges_follow_the_boards_unlike_isotropic_ridges() {
    let [fiber] = fields(&[], ["fiber"], 256, 256);
    let mut session = Session::default();
    session.apply("r=@Ridges(seed=71,scale=12)").unwrap();
    let run = session.evaluate_outputs(&["r"], 256, 256).unwrap();
    let legacy = run.get("r").unwrap().pixels().to_vec();
    // Include the two wrapped comparisons per scanline in the variation ratio.
    let variation = |pixels: &[f32]| {
        let mut dx = 0.;
        let mut dy = 0.;
        for (i, value) in pixels.iter().enumerate() {
            dx += (value - pixels[i / 256 * 256 + (i + 1) % 256]).abs();
            dy += (value - pixels[(i + 256) % pixels.len()]).abs();
        }
        dy / dx
    };
    assert!(variation(&fiber) > 2. * variation(&legacy));
}
