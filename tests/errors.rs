use matdesk::{Edit, Error, Node, NodeError, Session};
use std::fs;

fn node(e: &Error) -> &NodeError {
    match e {
        Error::Node(e) => e,
        Error::File { cause, .. } => node(cause),
        e => panic!("no node in {e:?}"),
    }
}

#[test]
fn edits_name_the_binding_operation_and_line() {
    for (source, name, call, line, text) in [
        ("a=noise(1,4);\nb=blur(a,.9)", "b", "blur", 2, "sigma"),
        // The failing stage is anonymous (b#1) and sits on its own line.
        (
            "a=1\nb=a\n # note\n | blur(.9)\n | invert()",
            "b",
            "blur",
            4,
            "sigma",
        ),
        ("a=rgb(1,0,0)\n\nb=(1+a)*2", "b", "+", 3, "scalar"),
        (
            "a=clamp(\n input=blur(1,\n 2),0,1)",
            "a",
            "blur",
            2,
            "sigma",
        ),
        ("a=1;\na=2", "a", "", 2, "Duplicate"),
        ("a=1\nb=c", "b", "", 2, "Unknown"),
        ("a=1\nb=c\nc=b", "b", "", 2, "Cycle"),
        ("a=1\nb=@Dirt(seed=2.5)", "b", "@Dirt", 2, "b#patches"),
    ] {
        let error = Session::default().apply(source).unwrap_err();
        let e = node(&error);
        assert_eq!(
            (e.node.as_str(), e.call.as_deref().unwrap_or(""), e.line),
            (name, call, Some(line)),
            "{source}"
        );
        assert!(error.to_string().contains(text), "{error}");
        assert!(std::error::Error::source(&error).is_some());
    }
    let error = Session::default().apply("a=1;b=blur(a,.9)").unwrap_err();
    assert_eq!(
        error.to_string(),
        "line 1, b (blur): blur sigma in 0..=0.25"
    );
    assert!(matches!(error.root(), Error::InvalidParameter(_)));
}

#[test]
fn evaluation_names_the_failing_stage() {
    let mut s = Session::default();
    s.apply("a=3e38\nb=1 -\n a").unwrap_err();
    s.apply("a=3e38\nb=1-(\na*2)").unwrap();
    let error = s.evaluate(&["b"], 5, 3).unwrap_err();
    assert_eq!(error.to_string(), "line 3, b (*): NonFinite");
    assert_eq!(error.root(), &Error::NonFinite);
    // Rust edits have no line.
    s.edit([Edit::Set("b".into(), Node::Add("a".into(), "a".into()))])
        .unwrap();
    let error = s.evaluate(&["b"], 5, 3).unwrap_err();
    assert_eq!(error.to_string(), "b: NonFinite");
    let error = s
        .edit([Edit::Set("c".into(), Node::Invert("nope".into()))])
        .unwrap_err();
    assert_eq!((node(&error).node.as_str(), node(&error).line), ("c", None));
    assert_eq!(error.root(), &Error::Unknown("nope".into()));
}

#[test]
fn instances_report_path_graph_and_line() {
    let dir = std::env::temp_dir().join(format!("matdesk-errors-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("inner.matdesk"),
        "graph Inner(k=2)\nbase=3e38\nout v=1-base*$k",
    )
    .unwrap();
    fs::write(
        dir.join("outer.matdesk"),
        "graph Outer(x:gray)\nimport \"inner.matdesk\"\ni=@Inner()\nout v=i+x",
    )
    .unwrap();
    let root = dir.join("root.matdesk");
    let mut s = Session::default();
    fs::write(
        &root,
        "import \"outer.matdesk\"\n\no=@Outer(x=1)\nz=invert(@Outer(x=2))",
    )
    .unwrap();
    s.load(&root).unwrap();
    for (target, path) in [("o", "o#i#v"), ("z", "z#Outer@1#i#v")] {
        let error = s.evaluate(&[target], 5, 3).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("@Inner line 3, {path} (*): NonFinite")
        );
    }
    // A kind mismatch belongs to the call; the file is known while loading.
    fs::write(
        &root,
        "import \"outer.matdesk\"\nc=rgb(1,0,0)\no=@Outer(x=c)",
    )
    .unwrap();
    let error = s.load(&root).unwrap_err();
    assert!(matches!(&error, Error::File { path, .. } if path == &root));
    let e = node(&error);
    assert_eq!(
        (e.node.as_str(), e.line, e.graph.as_deref()),
        ("o#x", Some(3), None)
    );
    assert!(error.to_string().contains("got Color from c"), "{error}");
    fs::write(dir.join("inner.matdesk"), "graph Inner()\nout v=blur(1,9)").unwrap();
    fs::write(&root, "import \"outer.matdesk\"\no=@Outer(x=1)").unwrap();
    let error = s.load(&root).unwrap_err();
    let e = node(&error);
    assert_eq!(
        (e.node.as_str(), e.line, e.graph.as_deref()),
        ("o#i#v", Some(2), Some("Inner"))
    );
    assert!(matches!(error.root(), Error::InvalidParameter(_)));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn moving_lines_keeps_the_cache_but_updates_errors() {
    let mut s = Session::default();
    s.apply("a=noise(1,4)\nb=a|invert()").unwrap();
    s.evaluate(&["b"], 13, 7).unwrap();
    s.apply("\n\n# note\na=noise(\n1,4)\n\nb=a\n |invert()")
        .unwrap();
    assert_eq!(s.evaluate(&["b"], 13, 7).unwrap().evaluated_count(), 0);
    s.apply("x=3e38*\n2").unwrap_err();
    s.apply("\n\nx=3e38*2").unwrap();
    let error = s.evaluate(&["x"], 13, 7).unwrap_err();
    assert_eq!(node(&error).line, Some(3));
}
