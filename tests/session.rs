use strata::{Edit::*, Error, Node::*, Session};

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
    assert!(matches!(s.apply("a=b;b=a"), Err(Error::Cycle(_))));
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
    assert_eq!(g.pixels()[..4], [0.125, 0.375, 0.625, 0.875]);
    assert_eq!(g.sample(0., 0.), Ok(0.5));
    assert_eq!(g.sample(-0.25, 1.), g.sample(0.75, 0.));
    assert_eq!(r.get("out"), r.get("ref"));
    for (x, y) in g.pixels().iter().zip(r.get("out").unwrap().pixels()) {
        assert_eq!(*y, 1. - (1. - x * 2. + 0.1).clamp(-0.5, 1.));
    }
    s.apply("out=g").unwrap();
    assert!(s.evaluate(&["out#0"], 4, 3).is_err());
    assert_eq!(s.evaluate(&["out"], 4, 3).unwrap().evaluated(), ["out"]);
}

#[test]
fn failed_run_does_not_replace_cached_fields() {
    let mut s = Session::default();
    s.apply("a=3e38; bad=a+a").unwrap();
    s.evaluate(&["a"], 2, 3).unwrap();
    assert_eq!(s.evaluate(&["bad"], 3, 2).unwrap_err(), Error::NonFinite);
    assert_eq!(s.evaluate(&["a"], 2, 3).unwrap().hits(), 1);
    s.apply("a=0").unwrap();
    s.evaluate(&["a"], 2, 3).unwrap();
    s.apply("a=-0").unwrap();
    assert!(s.evaluate(&["a"], 2, 3).unwrap().get("a").unwrap().pixels()[0].is_sign_negative());
}
