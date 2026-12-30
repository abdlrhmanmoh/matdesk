use matdesk::{Edit, Session};
use std::fs;

#[test]
fn nested_round_trip_and_selective_reuse() {
    let dir = std::env::temp_dir().join(format!("matdesk-sockets-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("pass.matdesk"),
        "graph Pass(x:gray,c:color,n:normal);out g=x;out tint=c;out direction=n",
    )
    .unwrap();
    fs::write(
        dir.join("wrap.matdesk"),
        r#"graph Wrap(x:gray,c:color,n:normal)
 import "pass.matdesk"
 p=c | @Pass(n=n,x=x)
 out gray=p.g
 out color=p.tint
 out normal=p.direction"#,
    )
    .unwrap();
    let mut s = Session::default();
    s.load(dir.join("wrap.matdesk")).unwrap();
    assert_eq!(
        s.interface(),
        "Wrap(x:Gray, c:Color, n:Normal) -> gray:Gray, color:Color, normal:Normal"
    );
    assert!(
        s.evaluate(&["color"], 17, 11)
            .unwrap_err()
            .to_string()
            .contains("missing input c")
    );
    fs::write(
        dir.join("root.matdesk"),
        r#"import "wrap.matdesk"
 a=@Wrap(x=g*1,c=t,n=d)
 d=normal(g,.2)
 g=noise(3,4)
 t=rgb(.1,.2,.3)
 b=@Wrap(x=a.gray,c=a.color,n=a.normal).normal"#,
    )
    .unwrap();
    s.load(dir.join("root.matdesk")).unwrap();
    let targets = ["a.gray", "a.color", "b"];
    let r = s.evaluate(&targets, 17, 11).unwrap();
    assert_eq!(r.get("a.gray"), r.get("g"));
    assert_eq!(r.color("a.color"), r.color("t"));
    assert_eq!(r.normal("b"), r.normal("d"));
    assert!(
        s.apply("d=t")
            .unwrap_err()
            .to_string()
            .contains("expected Normal, got Color")
    );
    assert_eq!(s.evaluate(&targets, 17, 11).unwrap().evaluated_count(), 0);
    s.apply("t=rgb(.2,.3,.4)").unwrap();
    let r = s.evaluate(&targets, 17, 11).unwrap();
    assert!(r.evaluated().contains(&"a.color"));
    assert!(!r.evaluated().contains(&"a.gray"));
    assert!(!r.evaluated().contains(&"b"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pipe_and_named_values() {
    let mut s = Session::default();
    s.load("examples/leaves/damage.matdesk").unwrap();
    s.apply("a=disc | @EdgeDamage(noise=grain); b=a*1; c=blur(@EdgeDamage(mask=leaf.mask,noise=noise(17,48,52),amount=.7),.002)").unwrap();
    assert!(
        s.evaluate(&["leaf"], 73, 51)
            .unwrap_err()
            .to_string()
            .contains(".port")
    );
    let targets = ["shape", "a.damaged", "b", "chipped", "c"];
    let r = s.evaluate(&targets, 73, 51).unwrap();
    for k in ["a", "a.damaged", "b"] {
        assert_eq!(r.get("shape"), r.get(k))
    }
    assert_eq!(r.get("chipped"), r.get("c"));
    let mask = r.get("c").unwrap();
    assert_eq!(mask.sample(0.25, 0.5), mask.sample(1.25, -0.5));
    for (patch, message) in [
        ("x=@EdgeDamage(noise=grain)", "missing input"),
        ("x=@EdgeDamage(mask=disc,mask=grain)", "duplicate"),
        ("x=disc | @EdgeDamage()", "ambiguous"),
        ("x=disc | @EdgeDamage(mask=disc,noise=grain)", "no free"),
        ("x=leaf | blur(.01)", ".port"),
        ("x=@Leaf() | invert()", ".port"),
        (
            "x=leaf.base_color | @EdgeDamage(noise=grain)",
            "expected Gray",
        ),
        ("x=@EdgeDamage(mask=x,noise=grain)", "Cycle"),
        ("graph X(x:color,x=1);out a=x", "Duplicate"),
        ("graph X(x:float);out a=x", "unknown field type"),
        ("graph X(x:gray);out x=1", "Duplicate"),
    ] {
        let error = s.apply(patch).unwrap_err().to_string();
        assert!(error.contains(message), "{patch}: {error}");
    }
    assert!(s.edit([Edit::Remove("a.damaged".into())]).is_err());
    assert_eq!(s.evaluate(&targets, 73, 51).unwrap().evaluated_count(), 0);
    s.apply("a=disc | @EdgeDamage(noise=grain,amount=.8)")
        .unwrap();
    let r = s.evaluate(&targets, 73, 51).unwrap();
    assert!(r.evaluated().contains(&"b"));
    assert!(!r.evaluated().contains(&"grain"));
    assert!(!r.evaluated().contains(&"chipped"));
}

#[test]
fn a_gray_input_can_be_a_way_across_the_tile() {
    let mut s = matdesk::Session::default();
    let text = "graph G(s: gray = u(), t: gray = v()) out x = s*.5+t";
    s.replace_inline(&text.replace(") out", ")\nout"), &[])
        .unwrap();
    let steps = s.steps(64, 64).unwrap();
    assert!(steps.warnings.is_empty(), "{steps}");
    let run = s.evaluate(&["x"], 4, 4).unwrap();
    let x = run.get("x").unwrap().pixels().to_vec();
    assert!((x[7] - (0.875 * 0.5 + 0.375)).abs() < 1e-6, "{x:?}");
}
