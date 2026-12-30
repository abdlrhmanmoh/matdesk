//! Ready-made wear and dirt follow the surface they are given.
use matdesk::Session;

fn plane(s: &mut Session, name: &str) -> Vec<f32> {
    let run = s.evaluate(&[name], 256, 256).unwrap();
    run.get(name).unwrap().pixels().to_vec()
}

fn mean(p: &[f32]) -> f32 {
    p.iter().sum::<f32>() / p.len() as f32
}

/// Raised disc of radius .3 with steep sides.
const DISC: &str = "d=circle(.5,.5,.3); h=d | smoothstep(-.01,.01) | invert();";

#[test]
fn edge_wear_and_cavity_dirt_leave_flat_ground_clean() {
    let mut s = Session::default();
    for amount in ["0", ".5", "1"] {
        s.apply(&format!(
            "flat=.5+u()*0; e=@EdgeWear(height=flat,amount={amount}); c=@CavityDirt(height=flat,amount={amount})"
        ))
        .unwrap();
        for name in ["e", "c"] {
            assert!(
                plane(&mut s, name).iter().all(|&x| x < 0.05),
                "{name} {amount}"
            );
        }
    }
}

#[test]
fn wear_sits_on_the_rim_and_dirt_at_the_foot() {
    let mut s = Session::default();
    s.apply(&format!(
        "{DISC} inner=d | histogram_band(-.03,-.004); outer=d | histogram_band(.004,.03);
         e=@EdgeWear(height=h); c=@CavityDirt(height=h);
         ei=e*inner; eo=e*outer; ci=c*inner; co=c*outer"
    ))
    .unwrap();
    let [ei, eo, ci, co] = ["ei", "eo", "ci", "co"].map(|n| mean(&plane(&mut s, n)));
    assert!(ei > eo * 5., "{ei} {eo}");
    assert!(co > ci * 5., "{co} {ci}");
}

/// Coverage follows the main control of every generator, end to end.
#[test]
fn amount_spreads_every_mask() {
    for call in [
        "@EdgeWear(height=h,amount=N)",
        "@CavityDirt(height=h,amount=N)",
        "@Leaks(source=h,amount=N)",
        "@Peeling(amount=N).bare",
        "@Grime(amount=N)",
        "@Smudges(amount=N)",
        "@Rust(amount=N).mask",
        "@Rust(amount=N,spots=1).mask",
        "@Cracks(branches=N).mask",
        "@Spatter(mist=N)",
    ] {
        let mut s = Session::default();
        let coverage = [".1", ".5", ".9"].map(|n| {
            s.apply(&format!("{DISC} z={}", call.replace('N', n)))
                .unwrap();
            let p = plane(&mut s, "z");
            assert!(p.iter().all(|x| (0.0..=1.0).contains(x)), "{call}");
            mean(&p)
        });
        assert!(
            coverage[0] < coverage[1] && coverage[1] < coverage[2],
            "{call} {coverage:?}"
        );
    }
}

#[test]
fn leaks_only_run_down() {
    let mut s = Session::default();
    s.apply("dot=rounded_box(.5,.4,.8,.02,0) | smoothstep(-.002,.002) | invert(); z=@Leaks(source=dot,length=.3,amount=1)")
        .unwrap();
    let p = plane(&mut s, "z");
    let band = |from: usize, to: usize| mean(&p[from * 256..to * 256]);
    assert!(band(110, 140) > 0.05, "{}", band(110, 140));
    assert_eq!(band(60, 95), 0.);
    assert_eq!(band(190, 256), 0.);
}

#[test]
fn painted_steel_renders_every_map_and_rusts_only_bare_metal() {
    let mut s = Session::default();
    s.load("examples/painted_steel.matdesk").unwrap();
    let maps = [
        "base_color",
        "normal",
        "ao",
        "roughness",
        "metallic",
        "height",
    ];
    s.evaluate(&maps, 128, 96).unwrap();
    let metal = plane(&mut s, "metallic");
    let bare = plane(&mut s, "bare");
    assert!(metal.iter().zip(&bare).all(|(m, b)| m <= b));
}
