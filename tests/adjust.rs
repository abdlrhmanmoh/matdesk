use matdesk::{Error, Graph, Node, Session};
use std::process::Command;

fn session(source: &str) -> Session {
    let mut s = Session::default();
    s.apply(source).unwrap();
    s
}
fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 1e-6, "{a} vs {b}");
}
fn row(run: &matdesk::Run<'_>, name: &str) -> Vec<f32> {
    let p = run.get(name).unwrap().pixels();
    p.to_vec()[..4].to_vec()
}
fn assert_row(run: &matdesk::Run<'_>, name: &str, expected: [f32; 4]) {
    for (got, want) in row(run, name).into_iter().zip(expected) {
        close(got, want);
    }
}

#[test]
fn math_nodes_and_safe_zero() {
    let mut s = session(
        "g=gradient()
         n=g-.5
         d=divide(g*2,.5)
         dz=divide(g,g-g)
         p=power(g+1,2)
         mn=min(g,.5)
         mx=max(g,.5)
         ab=abs(n)
         sq=sqrt(n)
         m1=modulo(g*4-1.5,2)
         m2=modulo(g*4-1.5,-2)
         mz=modulo(g,g-g)
         fr=fract(g-1.25)
         fl=floor(g*3-1)
         ce=ceil(g*3-1)
         ro=round(g*3-1)
         rpos=round(.5)
         rneg=round(-.5)
         r25=round(2.5)",
    );
    let targets = [
        "g", "d", "dz", "p", "mn", "mx", "ab", "sq", "m1", "m2", "mz", "fr", "fl", "ce", "ro",
        "rpos", "rneg", "r25",
    ];
    let run = s.evaluate(&targets, 4, 3).unwrap();
    assert_row(&run, "g", [0.125, 0.375, 0.625, 0.875]);
    assert_row(&run, "d", [0.5, 1.5, 2.5, 3.5]);
    assert_row(&run, "dz", [0., 0., 0., 0.]);
    assert_row(&run, "p", [1.265625, 1.890625, 2.640625, 3.515625]);
    assert_row(&run, "mn", [0.125, 0.375, 0.5, 0.5]);
    assert_row(&run, "mx", [0.5, 0.5, 0.625, 0.875]);
    assert_row(&run, "ab", [0.375, 0.125, 0.125, 0.375]);
    let sq = row(&run, "sq");
    close(sq[0], 0.);
    close(sq[1], 0.);
    close(sq[2], 0.125f32.sqrt());
    close(sq[3], 0.375f32.sqrt());
    assert_row(&run, "m1", [1., 0., 1., 0.]);
    assert_row(&run, "m2", [-1., 0., -1., 0.]);
    assert_row(&run, "mz", [0., 0., 0., 0.]);
    assert_row(&run, "fr", [0.875, 0.125, 0.375, 0.625]);
    assert_row(&run, "fl", [-1., 0., 0., 1.]);
    assert_row(&run, "ce", [0., 1., 1., 2.]);
    assert_row(&run, "ro", [-1., 0., 1., 2.]);
    for name in ["rpos", "rneg", "r25"] {
        assert_eq!(run.get(name).unwrap().pixels().len(), 12);
    }
    assert_eq!(run.get("rpos").unwrap().pixels()[0], 1.);
    assert_eq!(run.get("rneg").unwrap().pixels()[0], -1.);
    assert_eq!(run.get("r25").unwrap().pixels()[0], 3.);
    // Constant inputs broadcast across every row.
    assert_eq!(
        run.get("p").unwrap().pixels().to_vec()[4..8],
        run.get("p").unwrap().pixels().to_vec()[..4]
    );

    let mut bad = session("g=gradient(); bad=power(g-1,.5)");
    assert_eq!(
        bad.evaluate(&["bad"], 4, 2).unwrap_err().root(),
        &Error::NonFinite
    );
    assert_eq!(
        session("bad=power(0,-1)")
            .evaluate(&["bad"], 1, 1)
            .unwrap_err()
            .root(),
        &Error::NonFinite
    );
}

#[test]
fn adjustment_nodes() {
    let mut s = session(
        "g=gradient()
         sm=smoothstep(g,.25,.75)
         smeq=smoothstep(g,.5,.5)
         rm=remap(g,0,1,-1,1)
         rmclip=remap(g,.25,.75,0,1)
         rmrev=remap(g,1,0,0,1)
         rmout=remap(g,0,1,1,0)
         q=quantize(g,4)
         qclamp=quantize(g*2-.5,3)
         al=auto_levels(g*.5+.2)
         alc=auto_levels(.3)
         hr=histogram_range(g,.25,.75)
         hs=histogram_select(g,.5,.5)
         hs0=histogram_select(g,.375,0)
         ci=curve(g,0,0,1,1)
         cc=curve(g*2-1,0,0,1,1)
         ce=curve(g,.5,0,.5,1)
         c0=curve(0,.5,0,.5,1)
         c1=curve(1,.5,0,.5,1)",
    );
    let targets = [
        "sm", "smeq", "rm", "rmclip", "rmrev", "rmout", "q", "qclamp", "al", "alc", "hr", "hs",
        "hs0", "ci", "cc", "ce", "c0", "c1",
    ];
    let run = s.evaluate(&targets, 4, 3).unwrap();
    assert_row(&run, "sm", [0., 0.15625, 0.84375, 1.]);
    assert_row(&run, "smeq", [0., 0., 1., 1.]);
    assert_row(&run, "rm", [-0.75, -0.25, 0.25, 0.75]);
    assert_row(&run, "rmclip", [0., 0.25, 0.75, 1.]);
    assert_row(&run, "rmrev", [0.875, 0.625, 0.375, 0.125]);
    assert_row(&run, "rmout", [0.875, 0.625, 0.375, 0.125]);
    assert_row(&run, "q", [0., 1. / 3., 2. / 3., 1.]);
    assert_row(&run, "qclamp", [0., 0.5, 1., 1.]);
    assert_row(&run, "al", [0., 1. / 3., 2. / 3., 1.]);
    assert_row(&run, "alc", [0., 0., 0., 0.]);
    assert_row(&run, "hr", [0., 0.25, 0.75, 1.]);
    assert_row(&run, "hs", [0., 0.5, 0.5, 0.]);
    assert_row(&run, "hs0", [0., 1., 0., 0.]);
    assert_row(&run, "ci", [0.125, 0.375, 0.625, 0.875]);
    assert_row(&run, "cc", [0., 0., 0.25, 0.75]);
    let ce = row(&run, "ce");
    assert!(ce.windows(2).all(|w| w[0] < w[1]), "{ce:?}");
    close(ce[0], 1. - ce[3]);
    close(ce[1], 1. - ce[2]);
    assert_eq!(run.get("c0").unwrap().pixels()[0], 0.);
    assert_eq!(run.get("c1").unwrap().pixels()[0], 1.);
}

#[test]
fn gradient_stops_and_grayscale() {
    let mut s = session(
        "g=gradient()
         stops=gradient_stops(g,0,rgb(0,0,0),.5,rgb(1,0,0),1,rgb(0,1,0))
         clamped=gradient_stops(g*4-1,.25,rgb(1,0,0),.75,rgb(0,0,1))
         gray=grayscale(rgb(.2,.4,.6))",
    );
    let run = s.evaluate(&["stops", "clamped", "gray"], 4, 3).unwrap();
    let stops = run.color("stops").unwrap().pixels();
    let clamped = run.color("clamped").unwrap().pixels();
    for (got, want) in stops.iter().take(4).zip([
        [0.25, 0., 0.],
        [0.75, 0., 0.],
        [0.75, 0.25, 0.],
        [0.25, 0.75, 0.],
    ]) {
        for j in 0..3 {
            close(got[j], want[j]);
        }
    }
    for (got, want) in
        clamped
            .iter()
            .take(4)
            .zip([[1., 0., 0.], [0.5, 0., 0.5], [0., 0., 1.], [0., 0., 1.]])
    {
        for j in 0..3 {
            close(got[j], want[j]);
        }
    }
    close(run.get("gray").unwrap().pixels()[0], 0.37192);
    // Labeled and piped forms parse identically.
    let mut piped = session(
        "g=gradient(); red=rgb(1,0,0); blue=rgb(0,0,1);
         a=g |> gradient_stops(0,red,1,blue);
         b=gradient_stops(input=g,position=0,color=red,position=1,color=blue)",
    );
    let run = piped.evaluate(&["a", "b"], 3, 2).unwrap();
    assert_eq!(run.color("a").unwrap(), run.color("b").unwrap());
}

#[test]
fn blend_modes_gray_and_color() {
    for mode in 0..=11u8 {
        let (a, b) = (0.25f64, 0.75f64);
        let blended = match mode {
            0 => b,
            1 => a * b,
            2 => 1. - (1. - a) * (1. - b),
            3 => 2. * a * b,
            4 => a.min(b),
            5 => a.max(b),
            6 => a + b,
            7 => a - b,
            8 => (a - b).abs(),
            9 => a + b - 2. * a * b,
            10 => a + (2. * b - 1.) * a * (1. - a),
            11 => 1. - 2. * (1. - a) * (1. - b),
            _ => unreachable!(),
        };
        let mut s = session(&format!(
            "out=blend_mode(.25,.75,1,{mode}); zero=blend_mode(.25,.75,0,{mode}); half=blend_mode(.25,.75,.5,{mode}); hi=blend_mode(.25,.75,2,{mode}); lo=blend_mode(.25,.75,-1,{mode})"
        ));
        let run = s
            .evaluate(&["out", "zero", "half", "hi", "lo"], 1, 1)
            .unwrap();
        close(run.get("out").unwrap().pixels()[0], blended as f32);
        close(run.get("zero").unwrap().pixels()[0], a as f32);
        close(
            run.get("half").unwrap().pixels()[0],
            ((a + blended) * 0.5) as f32,
        );
        close(run.get("hi").unwrap().pixels()[0], blended as f32);
        close(run.get("lo").unwrap().pixels()[0], a as f32);
    }

    let mut s = session(
        "a=rgb(.1,.3,.7); b=rgb(.6,.5,.2); out=blend_mode(a,b,.4,1); invmask=blend_mode(a,b,2,1); g=blend_mode(.25,.75,1,1)",
    );
    let run = s.evaluate(&["out", "invmask", "g"], 1, 1).unwrap();
    let expected = |x: f32, y: f32| x * 0.6 + (x * y) * 0.4;
    let out = run.color("out").unwrap().pixels()[0];
    close(out[0], expected(0.1, 0.6));
    close(out[1], expected(0.3, 0.5));
    close(out[2], expected(0.7, 0.2));
    for (got, (x, y)) in run.color("invmask").unwrap().pixels()[0].into_iter().zip([
        (0.1, 0.6),
        (0.3, 0.5),
        (0.7, 0.2),
    ]) {
        close(got, x * y);
    }
    close(run.get("g").unwrap().pixels()[0], 0.25 * 0.75);
}

#[test]
fn validation_errors() {
    let mut s = session("g=gradient(); n=normal(g,.2); c=rgb(.1,.2,.3)");
    for bad in [
        "x=smoothstep(g,1,0)",
        "x=remap(g,0,0,0,1)",
        "x=quantize(g,1)",
        "x=quantize(g,1025)",
        "x=histogram_range(g,1,1)",
        "x=histogram_range(g,2,1)",
        "x=histogram_select(g,.5,-.1)",
        "x=curve(g,.6,0,.2,1)",
        "x=curve(g,-.1,0,1,1)",
        "x=curve(g,0,0,1.1,1)",
        "x=scale(g,0,1)",
        "x=transform2d(g,0,0,0,1,0)",
        "x=mirror(g,3)",
        "x=symmetry(g,0,1)",
        "x=symmetry(g,65,1)",
        "x=tile(g,1,0)",
        "x=tile(g,1,65)",
        "x=skew(g,.2,2)",
        "x=crop(g,0,0,0,1)",
        "x=crop(g,0,0,1,-1)",
        "x=blend_mode(g,g,.5,12)",
        "x=gradient_stops(g,0,rgb(1,0,0))",
        "x=gradient_stops(g,0,rgb(1,0,0),0,rgb(0,1,0))",
        "x=gradient_stops(g,.2,rgb(1,0,0),.1,rgb(0,1,0))",
        "x=gradient_stops(g,-.1,rgb(1,0,0),1,rgb(0,1,0))",
        "x=gradient_stops(g,0,g,1,rgb(0,1,0))",
        "x=gradient_stops(c,0,rgb(1,0,0),1,rgb(0,1,0))",
        "x=grayscale(g)",
        "x=abs(c)",
        "x=translate(n,0,0)",
        "x=blend_mode(g,g,c,0)",
        "x=blend_mode(g,c,.5,0)",
    ] {
        assert!(s.apply(bad).is_err(), "{bad}");
    }
    let stops: Vec<(f32, String)> = (0..65).map(|i| (i as f32 / 64., "c".into())).collect();
    let mut graph = Graph::default();
    assert!(matches!(
        graph.insert(
            "x",
            Node::GradientStops {
                input: "g".into(),
                stops
            }
        ),
        Err(Error::InvalidParameter(_))
    ));
    assert!(matches!(
        Graph::default().insert(
            "x",
            Node::Smoothstep {
                input: "g".into(),
                low: f32::NAN,
                high: 1.
            }
        ),
        Err(Error::NonFinite)
    ));
    assert!(matches!(
        Graph::default().insert(
            "x",
            Node::Crop {
                input: "g".into(),
                origin: [0., 0.],
                size: [f32::INFINITY, 1.],
                resample: 0,
            }
        ),
        Err(Error::NonFinite)
    ));
    // Valid edge cases.
    s.apply("ok=curve(g,0,2,1,-1); sm=smoothstep(g,.5,.5); q=quantize(g,1024); sc=scale(g,-1,1); tm=transform2d(g,0,0,0,-1,-1)")
        .unwrap();
    s.evaluate(&["ok", "sm", "q", "sc", "tm"], 5, 3).unwrap();
}

#[test]
fn parameter_cache_identity_and_color_reuse() {
    let mut s = session(
        "g=gradient(); t=scale(g,1,1); out=invert(t); extra=smoothstep(g,0,1);
         c=rgb(1,0,0); st=gradient_stops(g,0,c,1,rgb(0,0,1)); gray=grayscale(st); moved=translate(st,.25,0)",
    );
    let run = s
        .evaluate(&["out", "extra", "gray", "moved"], 8, 4)
        .unwrap();
    assert_eq!(run.evaluated_count(), 9);
    s.apply("t=scale(g,1,2)").unwrap();
    let run = s.evaluate(&["out", "extra"], 8, 4).unwrap();
    let mut evaluated = run.evaluated().to_vec();
    evaluated.sort_unstable();
    assert_eq!(evaluated, ["out", "t"]);
    assert_eq!(run.hits(), 2);

    // Signed-zero changes must invalidate even though f32 equality treats them as equal.
    s.apply("extra=smoothstep(g,-0,1)").unwrap();
    let run = s
        .evaluate(&["out", "extra", "gray", "moved"], 8, 4)
        .unwrap();
    assert!(run.evaluated().contains(&"extra"));
    assert!(!run.evaluated().contains(&"st"));

    let before = run.get("gray").unwrap().pixels()[0];
    s.apply("c=rgb(0,1,0)").unwrap();
    let run = s.evaluate(&["gray", "moved"], 8, 4).unwrap();
    assert!(run.evaluated().contains(&"c"));
    assert!(run.evaluated().contains(&"st"));
    assert!(run.evaluated().contains(&"gray"));
    assert!(run.evaluated().contains(&"moved"));
    assert_ne!(run.get("gray").unwrap().pixels()[0], before);
    // A rejected patch must leave cached fields intact.
    assert!(s.apply("t=scale(g,0,1)").is_err());
    let run = s
        .evaluate(&["out", "extra", "gray", "moved"], 8, 4)
        .unwrap();
    assert_eq!(run.evaluated_count(), 0);
}

#[test]
fn typed_socket_ports_for_catalog_nodes() {
    let dir = std::env::temp_dir().join(format!("matdesk-adjust-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("palette.matdesk"),
        "graph Palette(x:gray)\nout color = x | gradient_stops(0,rgb(0,0,0),1,rgb(1,0,0))\nout shaped = x | curve(.25,.1,.75,.9)\nout turned = x | rotate(90)",
    )
    .unwrap();
    std::fs::write(
        dir.join("root.matdesk"),
        "import \"palette.matdesk\"\ng=gradient()\np=g | @Palette()\ncolor=p.color\nshaped=p.shaped\nturned=p.turned\nluma=grayscale(p.color)",
    )
    .unwrap();
    let mut s = Session::default();
    s.load(dir.join("root.matdesk")).unwrap();
    let run = s
        .evaluate(&["color", "shaped", "turned", "luma"], 5, 3)
        .unwrap();
    assert!(run.color("color").is_some());
    assert!(run.get("color").is_none());
    assert!(run.get("shaped").is_some());
    assert!(run.get("turned").is_some());
    assert!(run.get("luma").is_some());
    assert!(s.apply("bad=@Palette(x=color)").is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn example_documents_evaluate() {
    let mut s = Session::default();
    s.load("examples/adjustments.matdesk").unwrap();
    let run = s
        .evaluate(
            &["height", "base_color", "roughness", "normal", "ao"],
            32,
            24,
        )
        .unwrap();
    assert!(run.get("height").is_some());
    assert!(run.color("base_color").is_some());
    assert!(run.normal("normal").is_some());
    assert!(run.get("ao").is_some());
    assert!(run.get("roughness").is_some());

    let mut s = Session::default();
    s.load("examples/transforms.matdesk").unwrap();
    let run = s
        .evaluate(
            &["height", "base_color", "normal", "ao", "roughness"],
            32,
            24,
        )
        .unwrap();
    assert!(run.get("height").is_some());
    assert!(run.color("base_color").is_some());
    assert!(run.normal("normal").is_some());
    assert!(run.get("roughness").is_some());
}

#[test]
fn catalog_metadata_and_cli_discovery() {
    let specs = matdesk::catalog();
    let mut names: Vec<_> = specs.iter().map(|s| s.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), specs.len());
    for spec in specs {
        assert!(!spec.category.is_empty());
        assert!(!spec.summary.is_empty());
        assert!(!spec.output.is_empty());
        assert_eq!(matdesk::describe_node(spec.name), Some(spec));
        let sig = spec.signature();
        assert!(sig.starts_with(spec.name), "{sig}");
        assert!(sig.contains("->"));
        assert!(!spec.args.is_empty());
    }
    assert_eq!(
        matdesk::describe_node("gradient_stops").unwrap().min_repeat,
        2
    );
    assert!(matdesk::describe_node("missing").is_none());

    let sources = [
        "divide(a=x,b=y)",
        "power(a=x,b=y)",
        "min(a=x,b=y)",
        "max(a=x,b=y)",
        "abs(x)",
        "sqrt(x)",
        "modulo(a=x,b=y)",
        "fract(x)",
        "floor(x)",
        "ceil(x)",
        "round(x)",
        "smoothstep(x,0,1)",
        "remap(x,0,1,0,1)",
        "quantize(x,4)",
        "auto_levels(x)",
        "histogram_range(x,0,1)",
        "histogram_compress(x,.1,.8)",
        "histogram_band(x,.2,.8,.1)",
        "histogram_select(x,.5,.2)",
        "curve(x,0,0,1,1)",
        "gradient_stops(x,0,red,1,blue)",
        "grayscale(red)",
        "transform2d(x,0,0,0,1,1)",
        "translate(x,0,0)",
        "rotate(x,0)",
        "scale(x,1,1)",
        "mirror(x)",
        "symmetry(x,1,1)",
        "skew(x,0)",
        "polar(x)",
        "cartesian(x)",
        "tile(x,1,1)",
        "crop(x,0,0,1,1)",
        "blend_mode(x,y,.5,0)",
    ];
    let mut body = String::from("x=gradient(); y=invert(x); red=rgb(1,0,0); blue=rgb(0,0,1);");
    for (i, src) in sources.iter().enumerate() {
        body.push_str(&format!(" n{i}={src};"));
    }
    let mut s = session(&body);
    let targets: Vec<_> = (0..sources.len()).map(|i| format!("n{i}")).collect();
    let refs: Vec<_> = targets.iter().map(String::as_str).collect();
    assert!(s.evaluate(&refs, 5, 3).is_ok());
    for src in sources {
        let name = src.split('(').next().unwrap();
        assert!(matdesk::describe_node(name).is_some(), "{name}");
    }

    // Pipes, defaults, and labels work through the generic catalog parser.
    let mut s = session(
        "x=gradient(); red=rgb(1,0,0); blue=rgb(0,0,1);
         a=x |> divide(2);
         b=x |> rotate(90);
         c=x |> mirror();
         d=x |> tile(2,3);
         e=x |> skew(.2);
         f=x |> polar();
         g=x |> cartesian();
         h=x |> gradient_stops(0,red,1,blue);
         i=x |> remap(0,1,to_min=0,to_max=2)",
    );
    s.evaluate(&["a", "b", "c", "d", "e", "f", "g", "h", "i"], 5, 3)
        .unwrap();
    for bad in [
        "x=divide(b=y,a=x)",
        "x=smoothstep(1)",
        "x=rotate(x,0,cy=.2)",
        "x=gradient_stops(x,0,red)",
        "z=mirror(x,1,2,0)",
    ] {
        let mut s = session("x=gradient(); y=invert(x); red=rgb(1,0,0);");
        assert!(s.apply(bad).is_err(), "{bad}");
    }

    let out = Command::new(env!("CARGO_BIN_EXE_matdesk"))
        .args(["--nodes", "transform"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("transform2d("));
    assert!(text.contains("crop("));
    assert!(!text.contains("divide("));
    let all = Command::new(env!("CARGO_BIN_EXE_matdesk"))
        .arg("--nodes")
        .output()
        .unwrap();
    assert!(all.status.success());
    let all = String::from_utf8(all.stdout).unwrap();
    for name in names {
        assert!(all.contains(&format!("{name}(")), "{name}");
    }
}

#[test]
fn quantize_takes_soft_edges_and_colors() {
    let mut s = session(
        "g=gradient(); hard=quantize(g,5); soft=quantize(g,5,soft=.4); whole=quantize(g,5,soft=1)
         c=rgb_channels(g,g*0,1-g); snapped=quantize(c,3); eased=quantize(c,3,soft=.5)",
    );
    let names = ["g", "hard", "soft", "whole", "snapped", "eased"];
    let run = s.evaluate(&names, 1000, 1).unwrap();
    let [g, hard, soft, whole] =
        ["g", "hard", "soft", "whole"].map(|n| run.get(n).unwrap().pixels());
    let mut last = 0.;
    for i in 0..1000 {
        let place = (g[i] * 4.).fract();
        if (place - 0.5).abs() > 0.2 {
            close(soft[i], hard[i]);
        }
        assert!((soft[i] - hard[i]).abs() < 0.126 && soft[i] >= last && soft[i] - last < 0.004);
        assert!((whole[i] - g[i]).abs() < 0.025);
        last = soft[i];
    }
    // Three even steps of the shade that is seen.
    let middle = matdesk::srgb_to_linear(0.5);
    let snapped = run.color("snapped").unwrap().pixels();
    for (x, rgb) in g.iter().zip(snapped.iter()) {
        assert!(rgb[0] == 0. || (rgb[0] - middle).abs() < 1e-6 || (rgb[0] - 1.).abs() < 1e-6);
        assert_eq!(rgb[0] > 0.9, matdesk::linear_to_srgb(*x) >= 0.75);
        assert_eq!(rgb[1], 0.);
    }
    let eased = run.color("eased").unwrap().pixels();
    assert!(
        eased
            .iter()
            .zip(eased.iter().skip(1))
            .all(|(a, b)| (a[0] - b[0]).abs() < 0.03)
    );
    for bad in [
        "quantize(g,5,soft=2)",
        "quantize(g,5,soft=-1)",
        "quantize(flood_fill(g),1)",
    ] {
        assert!(s.apply(&format!("x={bad}")).is_err(), "{bad}");
    }
}
