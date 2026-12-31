use matdesk::{Edit::*, Error, Node::*, Session};

#[test]
fn atomic_patches_and_deletes() {
    let mut s = Session::default();
    s.apply("out=a+b; b=invert(a); a=.25").unwrap();
    assert_eq!(s.evaluate(&["out"], 5, 3).unwrap().evaluated_count(), 3);
    for patch in [
        "a=.1; b=missing",
        "a=.1; bad=clamp(a,1,0)",
        "a=.1; a=.2",
        "a=.1; b=noise(1,0)",
        "a=.1; b=1e99",
        "a=.1; b=bad()",
        "a=.1; b=a trailing",
        "a=.1; b=b",
        "a=out",
        "a=.1; b=clamp(a,0)",
        "a=.1; b=noise(x=1,2)",
    ] {
        assert!(s.apply(patch).is_err(), "{patch}");
        let run = s.evaluate(&["out"], 5, 3).unwrap();
        assert_eq!(run.hits(), 3);
        assert_eq!(run.get("a").unwrap().pixels(), &[0.25; 15]);
    }
    assert!(matches!(
        s.apply("a=b;b=a").unwrap_err().root(),
        Error::Cycle(_)
    ));
    assert!(s.edit([Remove("a".into())]).is_err());
    assert!(
        s.edit([
            Set("a".into(), Constant(2.)),
            Set("b".into(), Constant(f32::NAN))
        ])
        .is_err()
    );
    assert_eq!(s.evaluate(&["out"], 5, 3).unwrap().hits(), 3);
    s.edit([
        Remove("a".into()),
        Set("b".into(), Invert("c".into())),
        Set("c".into(), Constant(0.)),
        Remove("out".into()),
    ])
    .unwrap();
    assert!(s.evaluate(&["a"], 5, 3).is_err());
    assert_eq!(
        s.evaluate(&["b"], 5, 3).unwrap().get("b").unwrap().pixels()[0],
        1.
    );
}

#[test]
fn selective_and_resolution() {
    let mut s = Session::default();
    s.apply("a=noise(47,3,5); b=gradient(); scale=.1; small=b*scale; out=a+small; other=invert(a); unused=3").unwrap();
    let targets = ["out", "other", "out"];
    for (patch, w, h, hits, eval) in [
        ("", 17, 13, 0, 6),
        ("scale=0.1", 17, 13, 6, 0),
        ("scale=.2", 17, 13, 3, 3),
        ("small=a*scale", 17, 13, 3, 2),
        ("", 13, 17, 0, 5),
        ("", 13, 17, 5, 0),
        ("a=noise(48,3,5)", 13, 17, 1, 4),
    ] {
        s.apply(patch).unwrap();
        let fresh = s.graph().evaluate(&targets, w, h).unwrap();
        let expected: Vec<_> = fresh.get("out").unwrap().pixels().to_vec();
        let run = s.evaluate(&targets, w, h).unwrap();
        assert_eq!((run.hits(), run.evaluated_count()), (hits, eval));
        assert_eq!(run.get("out").unwrap().pixels(), expected);
        assert!(run.get("unused").is_none());
    }
    s.clear_cache();
    assert_eq!(s.evaluate(&targets, 13, 17).unwrap().hits(), 0);
}

#[test]
fn compact_and_wrapped() {
    let mut s = Session::default();
    s.apply(
        "g=gradient(); alias=g # ramp
 out=1-g*2+1e-1 |> clamp(min=-.5,max=1) | invert()
 ref=invert(input=clamp(add(a=subtract(1,multiply(g,2)),b=.1),-.5,1))
 n=noise(seed=47,x=4,y=2)",
    )
    .unwrap();
    let r = s.evaluate(&["alias", "out", "ref", "n"], 4, 3).unwrap();
    let g = r.get("alias").unwrap();
    assert_eq!(g.pixels().to_vec()[..4], [0.125, 0.375, 0.625, 0.875]);
    assert_eq!(g.sample(0., 0.), Ok(0.5));
    assert_eq!(g.sample(-0.25, 1.), g.sample(0.75, 0.));
    assert_eq!(r.get("out"), r.get("ref"));
    for (x, y) in g.pixels().iter().zip(r.get("out").unwrap().pixels().iter()) {
        assert_eq!(*y, 1. - (1. - x * 2. + 0.1).clamp(-0.5, 1.));
    }
    s.apply("out=g").unwrap();
    assert!(s.evaluate(&["out#0"], 4, 3).is_err());
    // An alias is the value it names, cached above.
    let run = s.evaluate(&["out"], 4, 3).unwrap();
    assert_eq!((run.hits(), run.evaluated_count()), (2, 0));
    assert_eq!(run.get("out"), run.get("g"));
}

#[test]
fn cache_budget_lru_and_extent_changes() {
    let mut s = Session::default();
    s.apply("a=noise(1,4);b=noise(2,4);c=noise(3,4);lo=rgb(1,0,0);hi=rgb(0,1,0);col=gradient_map(a,lo,hi)")
        .unwrap();
    let mut weigh = |target| {
        s.clear_cache();
        s.evaluate(&[target], 50, 30).unwrap();
        s.cache_bytes()
    };
    let (gray, uniform) = (weigh("a"), weigh("lo"));
    let plane = 50 * 30 * 4;
    assert_eq!(weigh("col"), 2 * gray + 2 * plane + 2 * uniform);
    assert!((plane..plane + 1000).contains(&gray) && uniform < 1000);
    s.clear_cache();
    // Room for two planes and the two colors.
    let budget = 2 * gray + 2 * uniform;
    s.set_cache_budget(budget);
    for (target, hits) in [
        ("a", 0),
        ("b", 0),
        ("a", 1),
        ("c", 0),
        ("col", 1),
        ("a", 1),
        ("b", 0),
    ] {
        assert_eq!(s.evaluate(&[target], 50, 30).unwrap().hits(), hits);
        assert!(s.cache_bytes() <= budget);
    }
    s.set_cache_budget(gray + 2 * uniform);
    assert_eq!(s.cache_bytes(), gray + 2 * uniform);
    assert_eq!(s.evaluate(&["b"], 50, 30).unwrap().hits(), 1);
    s.set_cache_budget(3 * gray);
    // Another resolution competes for the budget but replaces nothing by itself.
    s.evaluate(&["c"], 30, 50).unwrap();
    assert_eq!(s.cache_bytes(), 2 * gray + 2 * uniform);
    assert_eq!(s.evaluate(&["b"], 50, 30).unwrap().hits(), 1);
    s.clear_cache();
    assert_eq!(s.cache_bytes(), 0);
}

#[test]
fn outputs_only_preserves_shared_edges_aliases_and_targets() {
    let mut s = Session::default();
    s.apply("a=gradient();b=a+a;c=invert(a);d=b*c;alias=d")
        .unwrap();
    let targets = ["alias", "b", "alias"];
    let expected = s
        .graph()
        .evaluate(&targets, 13, 7)
        .unwrap()
        .get("d")
        .unwrap()
        .pixels()
        .to_vec();
    for budget in [0, 13 * 7 * 4, 10000] {
        s.set_cache_budget(budget);
        s.clear_cache();
        for _ in 0..2 {
            let run = s.evaluate_outputs(&targets, 13, 7).unwrap();
            assert_eq!(run.get("alias").unwrap().pixels(), expected);
            assert!(run.get("b").is_some());
            for name in ["a", "c", "d"] {
                assert!(run.get(name).is_none());
            }
            assert!(s.cache_bytes() <= budget);
        }
    }
    let run = s.evaluate(&targets, 13, 7).unwrap();
    assert_eq!(run.hits(), 5);
    assert!(run.get("a").is_some());
}

#[test]
fn failed_run_does_not_replace_cached_fields() {
    let mut s = Session::default();
    s.apply("a=3e38; bad=a+a").unwrap();
    s.evaluate(&["a"], 2, 3).unwrap();
    assert_eq!(
        s.evaluate(&["bad"], 3, 2).unwrap_err().root(),
        &Error::NonFinite
    );
    assert_eq!(s.evaluate(&["a"], 2, 3).unwrap().hits(), 1);
    s.apply("a=0").unwrap();
    s.evaluate(&["a"], 2, 3).unwrap();
    s.apply("a=-0").unwrap();
    assert!(s.evaluate(&["a"], 2, 3).unwrap().get("a").unwrap().pixels()[0].is_sign_negative());
}

#[test]
fn sets_share_their_tiles_without_a_larger_cache() {
    let mut s = Session::default();
    s.set_cache_budget(0);
    s.load("examples/models/drum.matdesk").unwrap();
    let maps = s.maps();
    let bits = |run: &matdesk::Run| -> Vec<Vec<u32>> {
        let pixels = |m: &&str| match run.get(m) {
            Some(f) => f.pixels().iter().map(|x| x.to_bits()).collect(),
            None => {
                let f = run.color(m).or(run.normal(m)).unwrap();
                f.pixels()
                    .iter()
                    .flat_map(|c| c.map(f32::to_bits))
                    .collect()
            }
        };
        maps.iter().map(pixels).collect()
    };
    // The wood of the pallet is a tile; its boards are made once.
    let shared = s
        .each_set(|s, set| {
            let run = s.evaluate_outputs(&maps, 64, 64)?;
            let wood = run.evaluated().iter().any(|n| n.starts_with("w#"));
            assert_eq!(wood, set == 0);
            let bits = bits(&run);
            assert_eq!(s.cache_bytes(), 0);
            Ok::<_, matdesk::Error>(bits)
        })
        .unwrap();
    assert_eq!(shared.len(), 3);
    for (set, shared) in shared.iter().enumerate() {
        s.use_set(set);
        let run = s.evaluate_outputs(&maps, 64, 64).unwrap();
        assert!(run.evaluated().iter().any(|n| n.starts_with("w#")));
        assert!(bits(&run) == *shared, "set {set}");
    }
}
