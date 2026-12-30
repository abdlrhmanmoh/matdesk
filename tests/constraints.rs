use matdesk::{Error, NumberRange, Session, catalog, discovery::inspect, discovery::nodes};

fn accepted(source: &str) {
    if let Err(error) = Session::default().apply(source) {
        panic!("{source}: {error}");
    }
}

fn rejected(source: &str, message: &str) {
    let error = Session::default().apply(source).unwrap_err();
    match error.root() {
        Error::InvalidParameter(actual) => assert_eq!(*actual, message, "{source}"),
        other => panic!("{source}: expected InvalidParameter, got {other:?}"),
    }
}

#[test]
fn inspect_exposes_numeric_ranges_and_rules() {
    let blur = inspect("blur").unwrap();
    assert_eq!(
        blur.ranges().collect::<Vec<_>>(),
        [("sigma", NumberRange::between(0., 0.25))]
    );
    assert_eq!(blur.rules, "");

    let path = inspect("path").unwrap();
    assert_eq!(path.rules, "2..=64 points; not all equal");
    assert!(
        path.ranges()
            .any(|(name, range)| name == "x" && range == NumberRange::between(-1., 2.))
    );
    let clamp = inspect("clamp").unwrap();
    assert_eq!(clamp.rules, "min <= max");
    assert_eq!(
        inspect("gradient_stops").unwrap().rules,
        "2..=64 strictly increasing stops"
    );

    for spec in catalog() {
        let entry = inspect(spec.name).unwrap();
        assert_eq!(entry.rules, spec.rules());
        for (index, arg) in spec.args.iter().enumerate() {
            assert_eq!(entry.inputs[index].range, arg.range, "{}", spec.name);
        }
    }
    for entry in nodes("") {
        for (name, range) in entry.ranges() {
            let input = entry
                .inputs
                .iter()
                .chain(&entry.repeat)
                .chain(&entry.options)
                .find(|input| input.name == name)
                .unwrap();
            assert!(
                input.kind.starts_with("number") || input.kind.starts_with("integer"),
                "{}: {name} is {}",
                entry.name,
                input.kind
            );
            let text = range.to_string();
            assert!(!text.contains("NaN") && !text.contains("inf"), "{text}");
        }
    }
}

#[test]
fn cli_inspect_lists_ranges_and_rules() {
    let cli = |args: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_matdesk"))
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap()
    };
    let blur = cli(&["--inspect", "blur"]);
    assert!(blur.contains("Ranges: sigma 0..=0.25"), "{blur}");
    assert!(blur.contains("result=blur(noise(1,8),.02)"), "{blur}");
    let quantize = cli(&["--inspect", "quantize"]);
    assert!(quantize.contains("Ranges: steps 2..=1024"), "{quantize}");
    let clamp = cli(&["--inspect", "clamp"]);
    assert!(clamp.contains("Rules: min <= max"), "{clamp}");
    let path = cli(&["--inspect", "path"]);
    assert!(path.contains("closed 0..=1"), "{path}");
    assert!(path.contains("x -1..=2"), "{path}");
    assert!(
        path.contains("Rules: 2..=64 points; not all equal"),
        "{path}"
    );
}

#[test]
fn shared_ranges_match_validation_boundaries() {
    accepted("a=blur(1,0)");
    accepted("a=blur(1,.25)");
    rejected("a=blur(1,-.0001)", "blur sigma in 0..=0.25");
    rejected("a=blur(1,.2501)", "blur sigma in 0..=0.25");

    accepted("a=quantize(1,2)");
    accepted("a=quantize(1,1024)");
    rejected("a=quantize(1,1)", "quantize steps 2..=1024");
    rejected("a=quantize(1,1025)", "quantize steps 2..=1024");

    accepted("a=translate(1,0,0,0)");
    accepted("a=translate(1,0,0,2)");
    rejected("a=translate(1,0,0,3)", "resample must be 0..=2");

    accepted("a=path(0,0,-1,1,2,2)");
    accepted("a=path(1,1,1,1,2,2)");
    rejected(
        "a=path(0,0,2.1,0,1,1)",
        "path needs 2..=64 points with coordinates in -1..=2",
    );
    rejected(
        "a=path(2,0,.1,.1,.2,.2)",
        "path closed and smooth must be 0 or 1",
    );
    rejected("a=path(0,0,.1,.1,.1,.1)", "path length must be positive");

    accepted("a=bevel(1,.1,smoothing=1)");
    rejected(
        "a=bevel(1,.1,smoothing=1.1)",
        "bevel smoothing must be 0..=1",
    );
    rejected(
        "a=bevel(1,0)",
        "distance cap and bevel radius must be positive",
    );

    accepted("a=cells(1,1,1024,1)");
    rejected(
        "a=cells(1,0,1,.5)",
        "cells periods 1..=1024 and jitter 0..=1",
    );
    rejected(
        "a=cells(1,1,1,1.1)",
        "cells periods 1..=1024 and jitter 0..=1",
    );

    accepted("a=fbm(1,2,2,16)");
    rejected(
        "a=fbm(1,2,2,17)",
        "fbm needs 1..=16 octaves and positive u32 periods at every octave",
    );
    rejected(
        "a=fbm(1,0,2,1)",
        "fbm needs 1..=16 octaves and positive u32 periods at every octave",
    );
}
