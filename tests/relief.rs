//! Edges, soft shadow and one-way marks measured over a chosen radius.
use matdesk::Session;

fn plane(source: &str, target: &str, w: u32, h: u32) -> Vec<f32> {
    let mut s = Session::default();
    s.apply(source).unwrap();
    let run = s.evaluate(&[target], w, h).unwrap();
    run.get(target).unwrap().pixels().to_vec()
}

/// A plateau from .25 to .75 on both axes with steep sides.
const PLATEAU: &str = "h=rounded_box(.5,.5,.5,.5,.02) | smoothstep(-.01,.01) | invert()";

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.02
}

#[test]
fn convexity_marks_rims_and_hollows_but_not_flats_or_slopes() {
    let n = 256;
    let source = format!("{PLATEAU}; z=convexity(h,.02,.05); s=convexity(wave(1,0)*.1,.004,.05)");
    let p = plane(&source, "z", n, n);
    let at = |x: u32, y: u32| p[(y * n + x) as usize];
    assert!(near(at(128, 128), 0.5) && near(at(10, 10), 0.5));
    assert!(
        at(68, 128) > 0.7 && at(60, 128) < 0.3,
        "{} {}",
        at(68, 128),
        at(60, 128)
    );
    // A corner bends both ways, so it wears more than a straight side.
    assert!(at(68, 68) > at(68, 128));
    let slope = plane(&source, "s", n, n);
    assert!(slope.iter().all(|&x| near(x, 0.5)));
}

/// Grain at one tenth of the radius leaves no mark, while the plain curvature drowns in it.
#[test]
fn convexity_ignores_grain_finer_than_the_radius() {
    let source = "g=noise(3,128)*.02; z=convexity(g,.08,.05); c=curvature(g,.05)";
    let spread = |target| {
        let p = plane(source, target, 256, 256);
        let (low, high) = p
            .iter()
            .fold((1_f32, 0_f32), |(l, h), &x| (l.min(x), h.max(x)));
        high - low
    };
    assert!(spread("z") < 0.02, "{}", spread("z"));
    assert!(spread("c") > 0.5);
}

#[test]
fn occlusion_is_open_on_flats_and_soft_beside_walls() {
    let n = 256;
    let p = plane(&format!("{PLATEAU}; z=occlusion(h,.1,.1)"), "z", n, n);
    let row: Vec<f32> = (20..60).map(|x| p[(128 * n + x) as usize]).collect();
    assert!(p[(128 * n + 128) as usize] > 0.999 && row[0] > 0.999);
    assert!(row[39] < 0.75, "{}", row[39]);
    // Darkens toward the wall without steps.
    for pair in row.windows(2) {
        assert!(
            pair[1] <= pair[0] + 0.01 && pair[0] - pair[1] < 0.08,
            "{pair:?}"
        );
    }
}

/// The same relief on a tile twice as wide gives the same shading per distance.
#[test]
fn physical_aspect_keeps_marks_round() {
    for call in ["convexity(h,.03,.1,ASPECT)", "occlusion(h,.08,.1,ASPECT)"] {
        let square = format!("h=circle(.5,.5,.2) | smoothstep(-.02,.02) | invert(); z={call}");
        let wide = "r=sqrt((u()-.5)*(u()-.5)*4+(v()-.5)*(v()-.5))-.2;\
                    h=r | smoothstep(-.02,.02) | invert(); z=";
        let a = plane(&square.replace("ASPECT", "1"), "z", 128, 128);
        let b = plane(
            &format!("{wide}{}", call.replace("ASPECT", "2")),
            "z",
            256,
            128,
        );
        for y in 0..128 {
            for x in 0..128 {
                let (a, b) = (a[y * 128 + x], b[y * 256 + x + 64]);
                assert!((a - b).abs() < 0.01, "{call} {x} {y}: {a} {b}");
            }
        }
    }
}

#[test]
fn streaks_run_one_way_across_the_seam_and_fade_linearly() {
    let n = 128;
    // One texel at 60, 100, of brightness .5: it runs half of .4, or 51 texels.
    let dot = "z0=circle(.47265625,.78515625,.001) | smoothstep(-.001,.001) | invert(); ";
    let p = plane(&format!("{dot} d=z0*.5; z=streak(d,.4)"), "z", n, n);
    let at = |x: u32, y: u32| p[(y % n * n + x) as usize];
    let top = at(60, 100);
    assert!((top - 0.5).abs() < 0.01, "{top}");
    for d in 1..60 {
        let expected = (top - d as f32 / (0.4 * n as f32)).max(0.);
        assert!((at(60, 100 + d) - expected).abs() < 1e-3, "{d}");
        assert_eq!(at(60, 100 - d.min(8)), 0.);
    }
    assert!(p.iter().enumerate().all(|(i, &x)| i % 128 == 60 || x == 0.));
}
