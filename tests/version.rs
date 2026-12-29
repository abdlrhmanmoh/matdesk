use matdesk::{Error, Session, VERSION};
use std::fs;

#[test]
fn header_is_optional_and_does_not_change_the_graph() {
    for source in [
        "a=noise(1,4)",
        "matdesk 1\na=noise(1,4)",
        "# note\n\nmatdesk 1; a=noise(1,4)",
    ] {
        let mut s = Session::default();
        s.apply(source).unwrap();
        s.evaluate(&["a"], 13, 7).unwrap();
        s.apply("matdesk 1\ngraph G()\nout a=noise(1,4)").unwrap();
        assert_eq!(s.evaluate(&["a"], 13, 7).unwrap().evaluated_count(), 0);
        s.apply("matdesk 1\nb=a").unwrap();
        s.apply("b=a*2").unwrap();
    }
    // Still an ordinary name.
    let mut s = Session::default();
    s.apply("matdesk = 1\ngraph=matdesk*2").unwrap();
    s.evaluate(&["graph"], 2, 1).unwrap();
}

#[test]
fn bad_headers_are_located_and_atomic() {
    let mut s = Session::default();
    s.apply("a=1").unwrap();
    let next = VERSION + 1;
    for (source, line, version) in [
        (format!("matdesk {next}\nfuture syntax ~"), 1, next),
        (
            format!("# note\nmatdesk {next}\ngraph G(); out a=1"),
            2,
            next,
        ),
        ("matdesk 0;a=2".into(), 1, 0),
        ("matdesk 99999999999;a=2".into(), 1, u32::MAX),
    ] {
        assert_eq!(
            s.apply(&source),
            Err(Error::UnsupportedVersion { line, version })
        );
    }
    for source in [
        "a=2\nmatdesk 1",
        "matdesk 1\nmatdesk 1",
        "matdesk one",
        "matdesk -1",
        "matdesk 1.0",
        "matdesk 1 2",
        "graph G()\nmatdesk 1\nout a=1",
    ] {
        let error = s.apply(source).unwrap_err();
        assert!(matches!(error, Error::Syntax { .. }), "{source}: {error}");
        assert!(error.to_string().contains("version"), "{source}: {error}");
    }
    assert_eq!(
        s.evaluate(&["a"], 2, 1).unwrap().get("a").unwrap().pixels(),
        &[1.; 2]
    );
}

#[test]
fn imports_carry_their_own_version() {
    let dir = std::env::temp_dir().join(format!("matdesk-version-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let (root, child) = (dir.join("root.matdesk"), dir.join("child.matdesk"));
    fs::write(&root, "matdesk 1\nimport \"child.matdesk\"\na=@C()+@Dirt()").unwrap();
    let mut s = Session::default();
    for header in ["", "matdesk 1\n"] {
        fs::write(&child, format!("{header}graph C()\nout v=1")).unwrap();
        s.load(&root).unwrap();
    }
    fs::write(&child, "\nmatdesk 2\ngraph C()\nout v=1").unwrap();
    let error = s.load(&root).unwrap_err();
    assert_eq!(
        error.root(),
        &Error::UnsupportedVersion {
            line: 2,
            version: 2
        }
    );
    assert!(
        error.to_string().contains("child.matdesk: line 2"),
        "{error}"
    );
    s.evaluate(&["a"], 5, 3).unwrap();
    fs::remove_dir_all(dir).unwrap();
}
