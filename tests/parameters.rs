use matdesk::{Error, Parameter, ParameterKind, Session, discovery};

const TILE: &str = r#"graph Tile(
  seed: int = 18446744073709551615 "Pattern variation",
  rows: int 1..64 = 7 "Rows, counted from the top",
  gap: number 0...5 = .014 "Joint = open space",
  lift: number -1.. = 0,
  drop: number ..2 = 1,
  free = -900
)
out height = noise($seed,$rows)*$gap + $lift*0 + $drop*0 + $free*0"#;

fn parameter<'a>(s: &'a Session, name: &str) -> &'a Parameter {
    s.parameters().iter().find(|p| p.name == name).unwrap()
}
fn set(edits: &[(&str, &str)]) -> Result<Session, Error> {
    let path = std::env::temp_dir().join(format!(
        "matdesk-parameters-{}-{:?}.matdesk",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::write(&path, TILE).unwrap();
    let edits: Vec<_> = edits
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let mut s = Session::default();
    let result = s.load_with_parameters(&path, &edits);
    std::fs::remove_file(path).unwrap();
    result.map(|()| s)
}

#[test]
fn declarations_keep_order_type_limits_and_text() {
    let mut s = Session::default();
    s.apply(TILE).unwrap();
    let names: Vec<_> = s.parameters().iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["seed", "rows", "gap", "lift", "drop", "free"]);
    let accepts: Vec<_> = s.parameters().iter().map(Parameter::accepts).collect();
    assert_eq!(
        accepts,
        [
            "integer",
            "integer 1..=64",
            "number 0..=0.5",
            "number >= -1",
            "number <= 2",
            ""
        ]
    );
    assert_eq!(parameter(&s, "seed").default, u64::MAX.to_string());
    assert_eq!(parameter(&s, "rows").kind, Some(ParameterKind::Integer));
    assert_eq!(
        parameter(&s, "rows").description,
        "Rows, counted from the top"
    );
    assert_eq!(parameter(&s, "gap").description, "Joint = open space");
    assert_eq!(parameter(&s, "free").kind, None);
}

#[test]
fn a_declaration_does_not_change_pixels() {
    let render = |header: &str| -> Vec<f32> {
        let mut s = Session::default();
        s.apply(&format!(
            "graph G({header})\nout height=noise($seed,$scale)*$gain"
        ))
        .unwrap();
        let run = s.evaluate(&["height"], 37, 23).unwrap();
        run.get("height")
            .unwrap()
            .pixels()
            .iter()
            .copied()
            .collect()
    };
    let plain = render("seed=9,scale=5,gain=.3");
    let typed = render("seed: int = 9, scale: int 1..8 = 5 \"Cycles\", gain: number 0..1 = .3");
    assert_eq!(plain, typed);
}

#[test]
fn overrides_include_both_limits_and_refuse_the_rest() {
    for (key, value) in [
        ("rows", "1"),
        ("rows", "64"),
        ("gap", "0"),
        ("gap", ".5"),
        ("lift", "-1"),
        ("lift", "1e6"),
        ("drop", "2"),
        ("free", "1e30"),
        ("seed", "18446744073709551615"),
    ] {
        let s = set(&[(key, value)]).unwrap_or_else(|e| panic!("{key}={value}: {e}"));
        assert_eq!(parameter(&s, key).default, value);
    }
    for (key, value, text) in [
        ("rows", "900", "rows=900: expected integer 1..=64"),
        ("rows", "0", "rows=0: expected integer 1..=64"),
        ("rows", "-3", "rows=-3: expected integer 1..=64"),
        ("rows", "2.5", "rows=2.5: expected integer 1..=64"),
        ("gap", ".51", "gap=.51: expected number 0..=0.5"),
        ("lift", "-1.01", "lift=-1.01: expected number >= -1"),
        ("drop", "2.01", "drop=2.01: expected number <= 2"),
        ("seed", "-1", "seed=-1: expected integer"),
        ("free", "nan", "expected finite number for free"),
        ("none", "1", "unknown parameter none"),
    ] {
        let error = set(&[(key, value)]).err().unwrap();
        assert!(error.to_string().contains(text), "{error}");
    }
    let error = set(&[("rows", "900")]).err().unwrap();
    assert_eq!(error.root().kind(), "invalid_parameter");
}

#[test]
fn calls_report_the_line_that_passed_the_value() {
    let local = "local Row(count: int 1..8 = 2 \"Cycles\")\nout v=noise(1,$count)\nend\n";
    for (tail, line, text) in [
        ("out a=@Row(count=9)", 5, "count=9"),
        ("out a=@Row(count=1.5)", 5, "count=1.5"),
        ("x=1\nout a=1 + @Row(\n count=$n)", 7, "count=40"),
    ] {
        let source = format!("graph G(n=40)\n{local}{tail}");
        let error = Session::default().apply(&source).unwrap_err();
        let Error::Node(e) = &error else {
            panic!("{error:?}")
        };
        assert_eq!(
            (e.node.as_str(), e.call.as_deref()),
            ("a", Some("@Row")),
            "{error}"
        );
        assert!(e.line.is_some_and(|l| (5..=line).contains(&l)), "{error}");
        assert!(
            error
                .to_string()
                .contains(&format!("{text}: expected integer 1..=8")),
            "{error}"
        );
    }
    Session::default()
        .apply(&format!("graph G(n=8)\n{local}out a=@Row(count=$n)"))
        .unwrap();
}

#[test]
fn a_refused_edit_keeps_the_open_document() {
    let mut s = Session::default();
    s.apply("a=@Dirt(amount=.4)").unwrap();
    let mut pixels = |edit: Option<&str>| {
        if let Some(edit) = edit {
            s.apply(edit).unwrap_err();
        }
        let run = s.evaluate(&["a"], 16, 16).unwrap();
        run.get("a")
            .unwrap()
            .pixels()
            .iter()
            .copied()
            .collect::<Vec<f32>>()
    };
    assert_eq!(pixels(None), pixels(Some("a=@Dirt(amount=1.4)")));
}

#[test]
fn malformed_headers_are_refused() {
    for (header, text) in [
        ("rows: int 1..64 = 70", "default rows=70"),
        ("rows: int = 2.5", "default rows=2.5"),
        ("rows: int = -1", "default rows=-1"),
        ("rows: int 1..64", "expected a default for rows"),
        ("rows: whole = 1", "unknown parameter type whole"),
        ("rows: number 5..1 = 3", "expected a range"),
        ("rows: number .. = 3", "expected a range"),
        ("rows: number 1-5 = 3", "expected a range"),
        ("rows: number inf.. = 3", "expected a range"),
        ("rows: number = 1 \"open", "expected"),
        ("rows: number = 1 \"a\" 2", "quoted description"),
        ("rows: number = 1, rows=2", "Duplicate"),
    ] {
        let error = Session::default()
            .apply(&format!("graph G({header})\nout a=1"))
            .unwrap_err();
        assert!(error.to_string().contains(text), "{header}: {error}");
    }
}

#[test]
fn interface_json_carries_what_a_caller_needs() {
    let mut s = Session::default();
    s.apply(
        "graph G(mask:gray, n: int 1..4 = 2 \"Say \\ and, more\", k=.5)\nout a=mask*$k*$n\nout c=rgb(1,0,0)",
    )
    .unwrap();
    assert_eq!(
        s.interface_json(),
        concat!(
            r#"{"name":"G","inputs":[{"name":"mask","type":"gray"}],"parameters":["#,
            r#"{"name":"n","type":"integer","min":1,"exclusive_min":false,"max":4,"exclusive_max":false,"default":"2","description":"Say \\ and, more"},"#,
            r#"{"name":"k","type":null,"min":null,"exclusive_min":false,"max":null,"exclusive_max":false,"default":".5","description":""}],"#,
            r#""outputs":[{"name":"a","type":"gray"},{"name":"c","type":"color"}],"surface":null}"#
        )
    );
    assert_eq!(s.interface(), "G(mask:Gray, k=.5, n=2) -> a:Gray, c:Color");
}

#[test]
fn bundled_and_released_graphs_describe_every_parameter() {
    let mut checked = 0;
    for entry in discovery::nodes("@") {
        for input in entry.inputs.iter().filter(|i| i.default.is_some()) {
            assert!(
                !input.description.is_empty(),
                "{}.{}",
                entry.name,
                input.name
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 704);
    for path in [
        "examples/oak/planks.matdesk",
        "examples/marble/slab.matdesk",
        "examples/concrete/panel.matdesk",
    ] {
        let mut s = Session::default();
        s.load(path).unwrap();
        for p in s.parameters() {
            assert!(
                p.kind.is_some() && !p.description.is_empty(),
                "{path}: {}",
                p.name
            );
        }
    }
}

const PLATE: &str =
    "graph Plate(tint: color = srgb(255,0,0) \"Paint, main\", dirt: gray = .25, n: int = 2)
    out base = blend(tint,rgb(0,0,1),dirt); out twice = dirt*2*$n";

fn first(s: &mut Session, name: &str) -> Vec<f32> {
    let run = s.evaluate(&[name], 3, 2).unwrap();
    match run.color(name) {
        Some(f) => f.pixels()[0].to_vec(),
        None => vec![run.get(name).unwrap().pixels()[0]],
    }
}

#[test]
fn colors_and_maps_have_defaults_that_callers_replace() {
    let mut s = Session::default();
    s.replace_inline(PLATE, &[]).unwrap();
    assert_eq!(first(&mut s, "base"), [0.75, 0., 0.25]);
    assert_eq!(first(&mut s, "twice"), [1.]);
    assert_eq!(parameter(&s, "tint").kind, Some(ParameterKind::Color));
    assert_eq!(parameter(&s, "tint").description, "Paint, main");
    assert!(
        s.interface()
            .starts_with("Plate(dirt=.25, n=2, tint=srgb(255,0,0))")
    );

    let set = |key: &str, value: &str| [(key.to_string(), value.to_string())];
    s.replace_inline(PLATE, &set("tint", "rgb(0, .5, 0)"))
        .unwrap();
    assert_eq!(first(&mut s, "base"), [0., 0.375, 0.25]);
    s.replace_inline(PLATE, &set("dirt", "1")).unwrap();
    assert_eq!(first(&mut s, "base"), [0., 0., 1.]);
    for bad in ["5", "srgb(256,0,0)", "rgb(1,2)", "red", "rgb(nan,0,0)"] {
        let error = s.replace_inline(PLATE, &set("tint", bad)).unwrap_err();
        assert!(error.to_string().contains("srgb(180,105,75)"), "{error}");
    }

    let mut nested = |call: &str| {
        let outer = format!(
            "{}; end; graph Outer(paint: color = srgb(0,255,0)); a=@Plate({call}); out base=a.base",
            PLATE.replace("graph", "local")
        );
        s.replace_inline(&outer, &[])
            .unwrap_or_else(|e| panic!("{call}: {e}"));
        first(&mut s, "base")
    };
    assert_eq!(nested(""), [0.75, 0., 0.25]);
    assert_eq!(nested("tint=paint,dirt=0"), [0., 1., 0.]);
    assert_eq!(
        nested("tint=rgb_channels(u()*0+.5,0,0),dirt=v()*0"),
        [0.5, 0., 0.]
    );
}

#[test]
fn field_defaults_are_constants_and_read_without_a_dollar() {
    for (header, message) in [
        ("tint: color = noise(7,4)", "srgb("),
        ("tint: gray 0..1 = .5", "no range"),
        ("tint: color", "unused"),
    ] {
        let source = format!("graph A({header}); out a = 1*1");
        let result = Session::default().replace_inline(&source, &[]);
        match message {
            "unused" => result.unwrap(),
            _ => assert!(result.unwrap_err().to_string().contains(message)),
        }
    }
    let source = "graph A(dirt: gray = .5); out a = $dirt*2";
    let error = Session::default().replace_inline(source, &[]).unwrap_err();
    assert!(error.to_string().contains("without $"), "{error}");
}

#[test]
fn a_pipe_prefers_the_required_input() {
    let mut s = Session::default();
    s.apply("a=.8*1; b=a | @PatternGrid(columns=1,rows=1,size_x=1,size_y=1); c=b.height")
        .unwrap();
    assert_eq!(first(&mut s, "c"), [0.8]);
}
