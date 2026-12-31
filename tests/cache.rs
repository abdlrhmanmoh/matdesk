use matdesk::{Error, Run, Session, inspect::MAPS};

const GRAPH: &str = "a=noise(1,4); b=blur(a,.05); w=path(0,0,.1,.2,.9,.8); s=stroke(w,.05); z=b*s";

fn session(source: &str) -> Session {
    let mut s = Session::default();
    s.apply(source).unwrap();
    s
}
fn bits(run: &Run, name: &str) -> Vec<u32> {
    let f = run.get(name).unwrap();
    f.pixels().iter().map(|x| x.to_bits()).collect()
}
/// Evaluate `z`, compare it with an uncached run and return the recomputed names.
fn check(s: &mut Session, w: u32, h: u32) -> Vec<String> {
    let fresh = bits(&s.graph().evaluate(&["z"], w, h).unwrap(), "z");
    let run = s.evaluate(&["z"], w, h).unwrap();
    assert_eq!(bits(&run, "z"), fresh);
    run.evaluated().iter().map(|&name| name.into()).collect()
}

#[test]
fn undo_and_resolution_switches_reuse_everything() {
    let mut s = session(GRAPH);
    assert_eq!(check(&mut s, 31, 17).len(), 5);
    // Paths have no resolution; everything else does, and width is not height.
    assert_eq!(check(&mut s, 17, 31), ["a", "b", "s", "z"]);
    assert!(check(&mut s, 31, 17).is_empty() && check(&mut s, 17, 31).is_empty());
    s.apply("b=blur(a,.06)").unwrap();
    assert_eq!(check(&mut s, 31, 17), ["b", "z"]);
    s.apply("b=blur(a,.05)").unwrap();
    assert!(check(&mut s, 31, 17).is_empty() && check(&mut s, 17, 31).is_empty());
    // Replacing the document and coming back.
    s.apply("graph Other(); out z=gradient()").unwrap();
    assert_eq!(check(&mut s, 31, 17), ["z"]);
    s.apply(&format!("graph Same(); out k=1; {GRAPH}")).unwrap();
    assert!(check(&mut s, 31, 17).is_empty());
}

#[test]
fn names_do_not_matter_but_exact_content_does() {
    let mut s = session(GRAPH);
    check(&mut s, 31, 17);
    s.apply("q=noise(1,4); z=blur(q,.05)*stroke(path(0,0,.1,.2,.9,.8),.05)")
        .unwrap();
    assert!(check(&mut s, 31, 17).is_empty());
    for (from, to) in [
        ("z=clamp(a,0,1)", "z=clamp(a,-0,1)"),
        ("z=a-b", "z=b-a"),
        ("z=a-b", "z=a+b"),
        ("z=noise(1,4,5)", "z=noise(1,5,4)"),
        ("z=slope_blur(a,b,.1,3)", "z=slope_blur(a,b,.1,3,min)"),
        ("z=bevel(a,.1,outward)", "z=bevel(a,.1,outward,width_map=b)"),
        // The same three fields in different roles.
        (
            "z=splatter(scatter_layout(1,9,.2,.3,0),0,a,a,b,1)",
            "z=splatter(scatter_layout(1,9,.2,.3,0),0,a,b,a,1)",
        ),
    ] {
        s.apply(from).unwrap();
        check(&mut s, 31, 17);
        s.apply(to).unwrap();
        assert!(check(&mut s, 31, 17).contains(&"z".into()), "{to}");
    }
    let mut s = session("z=0");
    check(&mut s, 3, 2);
    s.apply("z=-0").unwrap();
    assert_eq!(check(&mut s, 3, 2), ["z"]);
    s.apply("z=0").unwrap();
    assert!(check(&mut s, 3, 2).is_empty());
}

#[test]
fn shared_values_are_computed_and_charged_once() {
    let mut one = session("a=noise(1,4)");
    one.evaluate(&["a"], 64, 40).unwrap();
    let mut s = session("a=noise(1,4); b=a; c=b; d=noise(1,4)");
    let targets = ["a", "b", "c", "d"];
    let run = s.evaluate(&targets, 64, 40).unwrap();
    // All names were missing, one plane was made.
    assert_eq!((run.hits(), run.evaluated_count()), (0, 4));
    assert!(std::ptr::eq(run.get("a").unwrap(), run.get("d").unwrap()));
    assert_eq!(s.cache_bytes(), one.cache_bytes());
    assert_eq!(s.evaluate(&targets, 64, 40).unwrap().hits(), 4);
}

#[test]
fn cached_outputs_hide_their_ancestors() {
    let mut s = session(GRAPH);
    s.evaluate_outputs(&["z"], 31, 17).unwrap();
    let run = s.evaluate_outputs(&["z"], 31, 17).unwrap();
    assert_eq!((run.hits(), run.evaluated_count()), (1, 0));
    s.apply("y=invert(z)").unwrap();
    let run = s.evaluate_outputs(&["y"], 31, 17).unwrap();
    assert_eq!((run.hits(), run.evaluated()), (1, &["y"][..]));
    assert!(run.get("z").is_none());
    // evaluate still promises every ancestor, cached or not.
    s.set_cache_budget(0);
    s.set_cache_budget(1 << 20);
    s.evaluate_outputs(&["z"], 31, 17).unwrap();
    for name in ["a", "b", "s"] {
        assert!(s.evaluate(&["z"], 31, 17).unwrap().get(name).is_some());
    }
}

#[test]
fn failed_runs_leave_the_cache_alone() {
    let mut s = session("a=noise(1,4); b=noise(2,4); big=3e38; bad=(b+big)*big; c=noise(3,4)");
    s.evaluate(&["a"], 50, 30).unwrap();
    let one = s.cache_bytes();
    s.set_cache_budget(2 * one);
    s.evaluate(&["c"], 50, 30).unwrap();
    // The failing run computes b, which would have pushed a out.
    let error = s.evaluate(&["bad"], 50, 30).unwrap_err();
    assert_eq!(error.root(), &Error::NonFinite);
    assert_eq!(s.cache_bytes(), 2 * one);
    // a is still the oldest entry, so exactly it makes room now.
    assert_eq!(s.evaluate(&["b"], 50, 30).unwrap().hits(), 0);
    assert_eq!(s.evaluate(&["c"], 50, 30).unwrap().hits(), 1);
    assert_eq!(s.evaluate(&["a"], 50, 30).unwrap().hits(), 0);
}

#[test]
fn oversized_material_repeats_stay_cheap() {
    let mut s = session(include_str!("../examples/cobblestone.matdesk"));
    let (w, h) = (96, 60);
    let fresh = {
        let run = s.graph().evaluate(&MAPS, w, h).unwrap();
        (run.evaluated_count(), bits(&run, "height"))
    };
    s.evaluate(&MAPS, w, h).unwrap();
    // A third of what the whole graph needs.
    let budget = s.cache_bytes() / 3;
    s.set_cache_budget(budget);
    s.clear_cache();
    s.evaluate_outputs(&MAPS, w, h).unwrap();
    let run = s.evaluate_outputs(&MAPS, w, h).unwrap();
    assert_eq!((run.hits(), run.evaluated_count()), (6, 0));
    s.clear_cache();
    for _ in 0..3 {
        let run = s.evaluate(&MAPS, w, h).unwrap();
        assert_eq!(bits(&run, "height"), fresh.1);
        assert!(s.cache_bytes() <= budget);
    }
    let run = s.evaluate(&MAPS, w, h).unwrap();
    assert!(run.evaluated_count() < fresh.0 * 2 / 3);
    // What remains is arithmetic; the expensive kernels stay.
    for name in ["slate", "shoulder", "grain"] {
        assert!(!run.evaluated().contains(&name), "{name}");
    }
}

#[test]
fn zero_budget_disables_and_long_sessions_stay_bounded() {
    let mut s = session(GRAPH);
    s.set_cache_budget(0);
    for _ in 0..2 {
        assert_eq!(check(&mut s, 31, 17).len(), 5);
        assert_eq!(s.cache_bytes(), 0);
    }
    // Uniform values have no planes but are still charged and evicted.
    s.set_cache_budget(20_000);
    for i in 0..3000 {
        s.apply(&format!("z={i}")).unwrap();
        s.evaluate(&["z"], 640, 410).unwrap();
        assert!(s.cache_bytes() <= 20_000);
    }
    assert!(check(&mut s, 640, 410).is_empty());
}

/// A cached result hides the steps behind it, but not what is wrong with them.
#[test]
fn warnings_do_not_depend_on_what_was_asked_before() {
    let document = |gain: f32, cut: f32| {
        format!(
            "graph A(off: number 0..1 = 0 \"a\")
a = fractal(1,4)*{gain}
b = smoothstep(a,{cut},{cut}+.1)+a*.01
c = bits(a*3,8)+smoothstep(a,7,8)
d = sample(a,.5,.5)
e = noise(1,4)*$off
spare = smoothstep(b,5,6)
out height = clamp(b+c*.1+d*.1+e,0,1)"
        )
    };
    let warnings = |s: &mut Session, side: u32| -> Vec<String> {
        let steps = s.steps(side, side).unwrap();
        steps.warnings.iter().map(ToString::to_string).collect()
    };
    let mut kept = Session::default();
    for (gain, cut) in [(1., 0.4), (1., 0.4), (1., 7.), (0.5, 7.), (1., 0.4)] {
        let source = document(gain, cut);
        kept.apply(&source).unwrap();
        for side in [64, 256] {
            let mut fresh = session(&source);
            let expected = warnings(&mut fresh, side);
            assert!(expected.len() > 2, "{expected:?}");
            assert_eq!(warnings(&mut kept, side), expected, "{gain} {cut} {side}");
            assert_eq!(warnings(&mut kept, side), expected, "again {gain} {cut}");
            assert!(kept.cost(side, side) > std::time::Duration::ZERO);
        }
    }
}

#[test]
fn large_work_aside_leaves_the_kept_results_alone() {
    let mut s = session(GRAPH);
    check(&mut s, 31, 17);
    let before = s.cache_bytes();
    s.aside(|s| {
        assert_eq!(s.evaluate(&["z"], 31, 17).unwrap().hits(), 0);
        assert_eq!(s.cache_bytes(), 0);
    });
    assert_eq!(s.cache_bytes(), before);
    assert!(check(&mut s, 31, 17).is_empty());
}
