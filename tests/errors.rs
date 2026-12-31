use matdesk::{Edit, Error, ErrorReport, Node, NodeError, Session};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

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
        (
            "a=1\nb=@Dirt(seed=2.5)",
            "b",
            "@Dirt",
            2,
            "seed=2.5: expected integer",
        ),
        (
            "graph G()\nlocal Row(n=2)\nout v=noise(1,$n)\nend\nout b=@Row(n=2.5)",
            "b",
            "@Row",
            5,
            "b#v",
        ),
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
    let report = error.report();
    assert_eq!(report.kind, "invalid_parameter");
    assert_eq!(report.message, "blur sigma in 0..=0.25");
    assert_eq!(report.node.as_deref(), Some("o#i#v"));
    assert_eq!(report.call.as_deref(), Some("blur"));
    assert_eq!(report.graph.as_deref(), Some("Inner"));
    assert_eq!(report.line, Some(2));
    assert_eq!(report.file, Some(matdesk::shown(&root)));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reports_expose_kind_message_location_and_json() {
    let error = Session::default().apply("a=1;b=blur(a,.9)").unwrap_err();
    let report = error.report();
    assert_eq!(report, ErrorReport::from(&error));
    assert_eq!(report.kind, "invalid_parameter");
    assert_eq!(report.message, "blur sigma in 0..=0.25");
    assert_eq!(report.text, "line 1, b (blur): blur sigma in 0..=0.25");
    assert_eq!(report.node.as_deref(), Some("b"));
    assert_eq!(report.call.as_deref(), Some("blur"));
    assert_eq!(report.graph, None);
    assert_eq!(report.line, Some(1));
    assert_eq!(report.file, None);
    assert_eq!(
        report.to_json(),
        r#"{"kind":"invalid_parameter","message":"blur sigma in 0..=0.25","text":"line 1, b (blur): blur sigma in 0..=0.25","node":"b","call":"blur","graph":null,"line":1,"file":null}"#
    );

    let syntax = Session::default().apply("a=(").unwrap_err();
    let report = syntax.report();
    assert_eq!(report.kind, "syntax");
    assert_eq!(report.line, Some(1));
    assert_eq!(report.text, syntax.to_string());
    assert!(!report.message.starts_with("line "), "{}", report.message);
    assert!(report.node.is_none() && report.text.starts_with("line 1: "));

    let version = Session::default().apply("matdesk 99").unwrap_err();
    let report = version.report();
    assert_eq!(report.kind, "unsupported_version");
    assert_eq!(
        report.message,
        "unsupported file version 99; this build reads up to 1"
    );
    assert_eq!(
        report.text,
        "line 1: unsupported file version 99; this build reads up to 1"
    );
    assert_eq!(report.line, Some(1));

    let duplicate = Session::default().apply("a=1;a=2").unwrap_err().report();
    assert_eq!(duplicate.kind, "duplicate");
    assert_eq!(duplicate.message, "duplicate binding a");
    assert_eq!(duplicate.line, Some(1));

    let escaped = ErrorReport::simple("cli", "bad \"quote\"\nline\t\u{1}");
    assert_eq!(
        escaped.to_json(),
        r#"{"kind":"cli","message":"bad \"quote\"\nline\t\u0001","text":"bad \"quote\"\nline\t\u0001","node":null,"call":null,"graph":null,"line":null,"file":null}"#
    );
}

fn cli_error(args: &[&str], source: &str) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_matdesk"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(source.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn cli_error_format_and_thread_options() {
    let source = "a=1\nb=blur(a,.9)";
    let text = cli_error(&["-", "b", "4", "4", "/tmp/matdesk-never.png"], source);
    assert!(!text.status.success());
    assert!(text.stdout.is_empty());
    assert_eq!(
        String::from_utf8(text.stderr).unwrap(),
        "matdesk: line 2, b (blur): blur sigma in 0..=0.25\n"
    );

    let json = cli_error(
        &[
            "--error-format",
            "json",
            "-",
            "b",
            "4",
            "4",
            "/tmp/matdesk-never.png",
        ],
        source,
    );
    assert!(!json.status.success());
    assert!(json.stdout.is_empty());
    assert_eq!(
        String::from_utf8(json.stderr).unwrap(),
        concat!(
            r#"{"kind":"invalid_parameter","message":"blur sigma in 0..=0.25","#,
            r#""text":"line 2, b (blur): blur sigma in 0..=0.25","node":"b","call":"blur","#,
            r#""graph":null,"line":2,"file":null}"#,
            "\n"
        )
    );

    let usage = Command::new(env!("CARGO_BIN_EXE_matdesk"))
        .args(["--error-format=json", "--threads", "0", "--nodes"])
        .output()
        .unwrap();
    assert!(!usage.status.success());
    assert_eq!(
        String::from_utf8(usage.stderr).unwrap(),
        concat!(
            r#"{"kind":"cli","message":"invalid thread count \"0\"; expected 1..=256","#,
            r#""text":"invalid thread count \"0\"; expected 1..=256","node":null,"call":null,"#,
            r#""graph":null,"line":null,"file":null}"#,
            "\n"
        )
    );

    let ok = Command::new(env!("CARGO_BIN_EXE_matdesk"))
        .args(["--threads", "1", "--nodes", "noise"])
        .output()
        .unwrap();
    assert!(ok.status.success());
    assert!(String::from_utf8(ok.stdout).unwrap().contains("noise("));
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
