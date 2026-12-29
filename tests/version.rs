use std::fs;
use strata::{Error, Session, VERSION};

#[test]
fn header_is_optional_and_does_not_change_the_graph() {
    for source in [
        "a=noise(1,4)",
        "strata 1\na=noise(1,4)",
        "# note\n\nstrata 1; a=noise(1,4)",
    ] {
        let mut s = Session::default();
        s.apply(source).unwrap();
        s.evaluate(&["a"], 13, 7).unwrap();
        s.apply("strata 1\ngraph G()\nout a=noise(1,4)").unwrap();
        assert_eq!(s.evaluate(&["a"], 13, 7).unwrap().evaluated_count(), 0);
        s.apply("strata 1\nb=a").unwrap();
        s.apply("b=a*2").unwrap();
    }
    // Still an ordinary name.
    let mut s = Session::default();
    s.apply("strata = 1\ngraph=strata*2").unwrap();
    s.evaluate(&["graph"], 2, 1).unwrap();
}

#[test]
fn bad_headers_are_located_and_atomic() {
    let mut s = Session::default();
    s.apply("a=1").unwrap();
    let next = VERSION + 1;
    for (source, line, version) in [
        (format!("strata {next}\nfuture syntax ~"), 1, next),
        (
            format!("# note\nstrata {next}\ngraph G(); out a=1"),
            2,
            next,
        ),
        ("strata 0;a=2".into(), 1, 0),
        ("strata 99999999999;a=2".into(), 1, u32::MAX),
    ] {
        assert_eq!(
            s.apply(&source),
            Err(Error::UnsupportedVersion { line, version })
        );
    }
    for source in [
        "a=2\nstrata 1",
        "strata 1\nstrata 1",
        "strata one",
        "strata -1",
        "strata 1.0",
        "strata 1 2",
        "graph G()\nstrata 1\nout a=1",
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
    let dir = std::env::temp_dir().join(format!("strata-version-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let (root, child) = (dir.join("root.strata"), dir.join("child.strata"));
    fs::write(&root, "strata 1\nimport \"child.strata\"\na=@C()+@Dirt()").unwrap();
    let mut s = Session::default();
    for header in ["", "strata 1\n"] {
        fs::write(&child, format!("{header}graph C()\nout v=1")).unwrap();
        s.load(&root).unwrap();
    }
    fs::write(&child, "\nstrata 2\ngraph C()\nout v=1").unwrap();
    let error = s.load(&root).unwrap_err();
    assert_eq!(
        error.root(),
        &Error::UnsupportedVersion {
            line: 2,
            version: 2
        }
    );
    assert!(
        error.to_string().contains("child.strata: line 2"),
        "{error}"
    );
    s.evaluate(&["a"], 5, 3).unwrap();
    fs::remove_dir_all(dir).unwrap();
}
