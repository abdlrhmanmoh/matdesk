use matdesk::{Edit, Error, Session};
use std::fs;

const PAIR: &str = "examples/leaves/pair.matdesk";
const LEAF: &str = "examples/leaves/leaf.matdesk";

#[test]
fn standalone_and_nested_ports() {
    let mut s = Session::default();
    s.load(LEAF).unwrap();
    assert_eq!(
        s.interface(),
        "Leaf(bend=1.6, green=.4, seed=23) -> mask:Gray, height:Gray, base_color:Color, roughness:Gray"
    );
    let mut parent = Session::default();
    parent.load(PAIR).unwrap();
    parent
        .apply("third=@Leaf(); result=third.height + spring.mask")
        .unwrap();
    let leaf = s
        .evaluate(&["height", "base_color", "mask", "roughness"], 73, 51)
        .unwrap();
    let r = parent
        .evaluate(
            &[
                "third.base_color",
                "result",
                "spring.height",
                "spring.roughness",
                "autumn.height",
            ],
            73,
            51,
        )
        .unwrap();
    assert_eq!(leaf.color("base_color"), r.color("third.base_color"));
    for port in ["mask", "height", "roughness"] {
        assert_eq!(leaf.get(port), r.get(&format!("spring.{port}")));
    }
    assert_ne!(r.get("spring.height"), r.get("autumn.height"));
    let mask = r.get("spring.mask").unwrap();
    assert!(mask.pixels().iter().any(|&v| v > 0.9));
    assert_eq!(mask.sample(0.125, 0.25), mask.sample(1.125, -0.75));
    assert!(r.color("autumn.base_color").is_none());
    assert!(r.get("third#v#veins").is_some());
}

#[test]
fn selective_edits_and_rollback() {
    let mut s = Session::default();
    s.load(PAIR).unwrap();
    let targets = ["base_color", "height", "alternate", "autumn.height"];
    let before = s
        .evaluate(&targets, 41, 31)
        .unwrap()
        .color("base_color")
        .unwrap()
        .pixels()
        .to_vec();
    s.load(PAIR).unwrap();
    assert_eq!(s.evaluate(&targets, 41, 31).unwrap().evaluated_count(), 0);
    s.apply("spring=@Leaf(green=.15)").unwrap();
    let r = s.evaluate(&targets, 41, 31).unwrap();
    assert_ne!(r.color("base_color").unwrap().pixels(), before);
    assert!(r.evaluated().contains(&"base_color"));
    assert!(
        !r.evaluated()
            .iter()
            .any(|n| n.contains("height") || n.starts_with("autumn") || n.starts_with("spring#v#"))
    );
    for patch in [
        "spring=@Leaf(seed=-1)",
        "spring=@Leaf(seed=2.1)",
        "spring=@Leaf(seed=1,seed=2)",
        "spring=@Leaf(foo=1)",
        "spring=@Missing()",
        "spring=1",
        "spring=@Pair()",
        "oops=spring.grain",
        "oops=spring.missing",
        "oops=spring",
        "oops=spring.mask + spring.base_color",
        "spring=@Leaf();oops=oops",
        "oops=@Veins()",
    ] {
        assert!(s.apply(patch).is_err(), "{patch}");
        assert_eq!(s.evaluate(&targets, 41, 31).unwrap().evaluated_count(), 0);
    }
    assert!(s.edit([Edit::Remove("spring.mask".into())]).is_err());
    assert!(s.edit([Edit::Remove("height".into())]).is_err());
    s.apply("spring=@Leaf(seed=18446744073709551615,green=.15)")
        .unwrap();
    let r = s.evaluate(&targets, 41, 31).unwrap();
    assert!(r.evaluated().iter().any(|n| n.starts_with("spring#v#")));
    assert!(!r.evaluated().iter().any(|n| n.starts_with("autumn")));
    s.apply("extra=@Leaf()").unwrap();
    s.edit([Edit::Remove("extra".into())]).unwrap();
    assert!(s.evaluate(&["extra.mask"], 41, 31).is_err());
}

#[test]
fn named_inline_errors() {
    let mut s = Session::default();
    s.apply("graph Gain(g=.25); out value=$g*2").unwrap();
    assert_eq!(
        s.evaluate(&["value"], 2, 1)
            .unwrap()
            .get("value")
            .unwrap()
            .pixels(),
        &[0.5; 2]
    );
    for source in [
        "graph X(); x=1",
        "graph X(); out x=$missing",
        "graph X(g=NaN); out x=1",
        "graph X(); out x=1; out x=2",
        "graph X(); a=@X(); out x=a.x",
        "graph X(); out x=y; y=x",
        "import \"other.matdesk\"",
    ] {
        assert!(s.apply(source).is_err(), "{source}");
        assert_eq!(s.interface(), "Gain(g=.25) -> value:Gray");
    }
}

#[test]
fn relative_imports_reload_and_cycles() {
    let dir = std::env::temp_dir().join(format!("matdesk-modules-{}", std::process::id()));
    fs::create_dir_all(dir.join("sub")).unwrap();
    let root = dir.join("root.matdesk");
    let child = dir.join("sub/c.matdesk");
    let mut s = Session::default();
    fs::write(
        &root,
        "import \"sub/c.matdesk\"; a=@C(); b=@C(seed=7); result=a.n+b.n",
    )
    .unwrap();
    assert!(s.load(&root).is_err());
    fs::write(&child, "graph C(seed=6); out n=noise($seed,4); out k=1").unwrap();
    s.load(&root).unwrap();
    let targets = ["result", "a.k"];
    let r = s.evaluate(&targets, 17, 13).unwrap();
    assert_ne!(r.get("a.n"), r.get("b.n"));
    fs::write(&child, "graph C(seed=7); out n=noise($seed,4); out k=1").unwrap();
    s.load(&root).unwrap();
    let r = s.evaluate(&targets, 17, 13).unwrap();
    assert_eq!(r.get("a.n"), r.get("b.n"));
    // b already computed the noise that a now asks for.
    assert_eq!(r.evaluated(), ["result"]);
    for (body, msg) in [
        ("import \"../root.matdesk\"", "cycle"),
        ("import \"foo.txt\"", "relative"),
        ("import \"/tmp/no.matdesk\"", "relative"),
        ("n=1", "header"),
        ("graph C(seed=1); out n=outside", "a#outside"),
        ("graph C(seed=1); out n=n", "Cycle"),
        ("graph C(seed=1); x=@C(); out n=x.n", "recursive"),
    ] {
        fs::write(&child, body).unwrap();
        let error = s.load(&root).unwrap_err().to_string();
        assert!(error.contains(msg), "{error}");
        assert_eq!(s.evaluate(&targets, 17, 13).unwrap().evaluated_count(), 0);
    }
    assert!(matches!(
        s.apply("bad=a.private").unwrap_err().root(),
        Error::Unknown(_)
    ));
    fs::remove_dir_all(dir).unwrap();
}
