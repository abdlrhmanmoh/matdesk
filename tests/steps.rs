use matdesk::{Kind, Session, Warning, export::Format};
use std::process::{Command, Output};

fn open(source: &str) -> Session {
    let mut s = Session::default();
    s.apply(source).unwrap_or_else(|e| panic!("{e}"));
    s
}
fn found(warnings: &[Warning]) -> Vec<(&str, &str, Option<usize>)> {
    warnings
        .iter()
        .map(|w| (w.node.as_str(), w.kind, w.line))
        .collect()
}
const MAPS: &str = "out base_color=rgb(.5,.4,.3); out roughness=.6; out metallic=0
out normal=normal(height,.02); out ao=ao(height,.02)\n";

#[test]
fn a_mask_that_lost_everything_is_reported_where_it_starts() {
    let mut s = open(
        "n=noise(3,5)
         zero=.4
         mask=n*.4 | smoothstep(.8,.9)
         later=mask*n+zero
         inside=blend(n,1-n,n | histogram_range(1.5,2))
         solid=max(n,1)
         spots=scatter_layout(1,40,.1,.2,0,n*0) | splatter(n,1)
         parts=flood_fill(n*.1) | region_random(3)
         good=n*mask+n",
    );
    let run = s
        .evaluate(
            &["later", "inside", "solid", "spots", "parts", "good"],
            40,
            30,
        )
        .unwrap();
    let text: Vec<_> = run.warnings().iter().map(ToString::to_string).collect();
    let text = text.join("\n");
    for part in [
        "line 3, mask (smoothstep): 0 everywhere, although its inputs vary",
        "line 5, inside (histogram_range): 0 everywhere",
        "line 6, solid (max): 1 everywhere",
        "line 7, spots (*): 0 everywhere",
        "line 8, parts (flood_fill): no regions found",
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    assert_eq!(run.warnings().len(), 5);
}

#[test]
fn called_graphs_are_judged_by_their_ports() {
    let fresh = || {
        open(
            "graph G()
         local Two(input:gray)
         inner=input | smoothstep(2,3)
         out dead=inner
         out live=input+inner
         end
         n=noise(3,5)
         t=@Two(input=n)
         soil=@Dirt(amount=0,grit=0)
         out a=t.live+soil
         out b=t.dead",
        )
    };
    let mut s = fresh();
    let run = s.evaluate_outputs(&["a"], 40, 30).unwrap();
    assert_eq!(found(run.warnings()), []);
    let mut s = fresh();
    let run = s.evaluate_outputs(&["b"], 40, 30).unwrap();
    assert_eq!(found(run.warnings()), [("t.dead", "flat", Some(8))]);
}

#[test]
fn cached_results_keep_their_warnings() {
    let mut s = open("n=noise(3,5); mask=n | smoothstep(2,3); a=mask+n; b=a*2");
    for _ in 0..2 {
        let run = s.evaluate(&["b"], 16, 16).unwrap();
        assert_eq!(found(run.warnings()), [("mask", "flat", Some(1))]);
    }
    s.apply("mask=n").unwrap();
    assert!(s.evaluate(&["b"], 16, 16).unwrap().warnings().is_empty());
}

#[test]
fn steps_list_the_text_in_order_with_ranges() {
    let mut s = open(&format!(
        "graph G()\nspare=noise(9,4)\nwave=wave(2,0)*3-1\nl=scatter_layout(1,9,.1,.2,0)
fleck=circle(.5,.5,.02) | levels(-.002,.002,1) | invert()\ndirt=@Dirt()\n{MAPS}out height=wave+fleck*0+dirt*.01+splatter(l,0,.1)"
    ));
    let steps = s.steps(64, 64).unwrap();
    let names: Vec<_> = steps.steps.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names[..5], ["spare", "wave", "l", "fleck", "dirt"]);
    assert_eq!(names.len(), 11);
    assert_eq!(steps.steps[1].line, Some(3));
    let [low, mean, high] = steps.steps[1].values.unwrap();
    assert!(low < -0.99 && high > 1.99 && (mean - 0.5).abs() < 0.01);
    assert_eq!(
        (steps.steps[2].kind, steps.steps[2].values),
        (Kind::Layout, None)
    );
    let found = found(&steps.warnings);
    for expected in [
        ("spare", "unused", Some(2)),
        ("fleck", "sparse", Some(5)),
        ("height", "clipped", Some(9)),
    ] {
        assert!(found.contains(&expected), "{found:?}");
    }
    let json = steps.to_json();
    assert!(json.starts_with(r#"{"steps":[{"name":"spare","line":2,"type":"gray","low":"#));
    assert!(json.contains(
        r#"{"name":"l","line":4,"type":"layout","low":null,"mean":null,"high":null,"bits":null}"#
    ));
    assert!(json.contains(
        r#"{"node":"spare","call":null,"line":2,"kind":"unused","message":"no output needs it"}"#
    ));

    // Ten steps with a picture and the lit preview.
    let sheet = steps.sheet().unwrap();
    let [w, h] = sheet.dimensions.map(|n| n as usize);
    assert_eq!((sheet.format, sheet.bytes.len()), (Format::Rgb8, 3 * w * h));
    assert!(w > 3 * 64 && w < 6 * 90 && h > 2 * 64, "{w}x{h}");
    assert!(sheet.bytes.chunks(3).any(|p| p == [255, 150, 40]));
}

#[test]
fn clean_and_shallow_materials_are_told_apart() {
    let graph = |scale| {
        format!(
            "graph G()\n{}out height=noise(1,5)*.8+.1",
            MAPS.replace("normal(height,.02)", &format!("normal(height,{scale})"))
        )
    };
    assert_eq!(
        found(&open(&graph(".02")).steps(64, 64).unwrap().warnings),
        []
    );
    let weak = open(&graph(".0002")).steps(64, 64).unwrap();
    assert_eq!(found(&weak.warnings), [("normal", "weak", Some(3))]);
    for released in ["oak/planks", "marble/slab", "concrete/panel", "leaf_card"] {
        let mut s = Session::default();
        s.load(format!("examples/{released}.matdesk")).unwrap();
        let steps = s.steps(96, 96).unwrap();
        let serious: Vec<_> = steps
            .warnings
            .iter()
            .filter(|w| !matches!(w.kind, "unused" | "sparse"))
            .collect();
        assert!(serious.is_empty(), "{released}: {serious:?}");
    }
}

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_matdesk"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn cli_warns_on_stderr_and_draws_the_sheet() {
    let dir = std::env::temp_dir().join(format!("matdesk-steps-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = |name: &str| dir.join(name).display().to_string();
    let (graph, png) = (path("g.matdesk"), path("out.png"));
    std::fs::write(
        &graph,
        "n=noise(3,5)\nmask=n | smoothstep(2,3)\nx=mask+n*.5",
    )
    .unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();

    let out = cli(&[&graph, "x", "32", "32", &png]);
    assert!(out.status.success());
    let warning = "line 2, mask (smoothstep): 0 everywhere, although its inputs vary";
    assert_eq!(text(out.stderr), format!("matdesk: warning: {warning}\n"));
    let out = cli(&["--error-format", "json", &graph, "x", "32", "32", &png]);
    assert!(
        text(out.stderr).starts_with(r#"{"warning":{"node":"mask","call":"smoothstep","line":2"#)
    );

    let out = cli(&[&graph, "--steps", "48", &png]);
    let report = text(out.stdout);
    assert!(
        out.status.success() && report.starts_with("n Gray 0"),
        "{report}"
    );
    assert!(
        report.ends_with(&format!("warning: {warning}\n")),
        "{report}"
    );
    let json = text(cli(&[&graph, "--steps", "48", "--json"]).stdout);
    assert!(json.starts_with("{\"steps\":[") && json.ends_with("]}\n"));
    for bad in [
        &["8"][..],
        &["big"],
        &["48", "a.png", "b.png"],
        &[],
        &["48", "--jsn"],
    ] {
        let args = [&[graph.as_str(), "--steps"][..], bad].concat();
        assert!(!cli(&args).status.success(), "{bad:?}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_control_turned_off_is_no_mistake() {
    let mut s = Session::default();
    let graph = "graph G(fuzz: number 0..1 = 0)\nh=noise(3,5)*$fuzz\nout x=h+u()";
    s.replace_inline(graph, &[]).unwrap();
    assert!(s.steps(64, 64).unwrap().warnings.is_empty());
    // A mask that comes out empty still counts, also when it is multiplied.
    s.replace_inline("m=smoothstep(noise(3,5),2,3)\nx=m*noise(4,5)+u()", &[])
        .unwrap();
    assert_eq!(s.steps(64, 64).unwrap().warnings.len(), 1);
}

#[test]
fn one_place_of_a_picture_and_a_setting_at_its_end_are_meant() {
    let mut s = Session::default();
    s.apply("n = fractal(3,5); one = sample(n,.3,.6); z = n*one")
        .unwrap();
    assert!(s.evaluate(&["z"], 32, 32).unwrap().warnings().is_empty());
    let text =
        "graph G(rust: number 0..1 = .5)\nm = smoothstep($rust-fractal(3,5),0,.1)\nout z = m";
    let warned = |value: &str| {
        let mut s = Session::default();
        let set = [("rust".to_string(), value.to_string())];
        s.replace_inline(text, &set).unwrap();
        !s.evaluate(&["z"], 32, 32).unwrap().warnings().is_empty()
    };
    assert!(!warned("0") && !warned(".5"));
    // Not at the end, so the empty mask deserves a word.
    assert!(warned(".001"));
}
