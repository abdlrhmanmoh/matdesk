//! Bit depth as an option of every call, and what files are saved with.
use matdesk::{
    Depth, Session,
    discovery::{Entry, Origin, nodes},
    export::{self, Depths, Format, Layout, Material, Request},
};

/// The documented call with `bits=` added.
fn with_bits(entry: &Entry, bits: &str) -> String {
    let at = if entry.origin == Origin::Graph {
        "@"
    } else {
        ""
    };
    let fields: Vec<_> = (entry.inputs.iter().filter(|_| at == "@"))
        .filter(|i| i.default.is_none())
        .map(|i| match i.kind {
            "gray" => format!("{}=noise(7,4)", i.name),
            "model" => format!("{}=model(block)", i.name),
            _ => format!("{}=rgb(.6,.3,.1)", i.name),
        })
        .collect();
    let (before, call) = match at {
        "@" => ("", format!("@{}({})", entry.name, fields.join(","))),
        _ => {
            let at = entry.example.rfind("result=").unwrap();
            let (before, call) = entry.example.split_at(at);
            (before, call["result=".len()..].to_string())
        }
    };
    let (open, _) = call.rsplit_once(')').unwrap();
    let comma = if open.ends_with('(') { "" } else { "," };
    format!("{before}full={call}\nresult={open}{comma}bits={bits})")
}
fn samples(s: &mut Session, name: &str) -> Vec<f32> {
    let run = s.evaluate(&[name], 23, 17).unwrap();
    match run.get(name) {
        Some(f) => f.pixels().to_vec(),
        None => {
            let f = run.color(name).or(run.normal(name)).unwrap();
            f.pixels().iter().flatten().copied().collect()
        }
    }
}

/// Holds for whatever is listed, so a new node has the option without doing anything.
#[test]
fn every_call_takes_a_depth() {
    let (mut taken, mut refused) = (0, 0);
    for entry in nodes("") {
        let mut s = Session::default();
        let applied = s.apply(&with_bits(entry, "8"));
        if !entry.takes_bits() {
            let error = applied.expect_err(entry.name).to_string();
            assert!(error.contains("bits"), "{}: {error}", entry.name);
            refused += 1;
            continue;
        }
        applied.unwrap_or_else(|e| panic!("{}: {e}", entry.name));
        let full = samples(&mut s, "full");
        let run = s.evaluate(&["result"], 23, 17).unwrap();
        assert_eq!(run.depth("result"), Some(Depth::Eight), "{}", entry.name);
        if let Some(f) = run.get("result") {
            for (x, y) in f.pixels().iter().zip(&full) {
                assert_eq!(
                    *x,
                    (y.clamp(0., 1.) * 255.).round() / 255.,
                    "{}",
                    entry.name
                );
            }
        }
        assert!(entry.documentation().contains("bits=8, 16 or 32"));
        assert!(entry.to_json().contains("\"takes_bits\":true"));
        // 32 is what everything does anyway, to the last bit.
        s.apply(&with_bits(entry, "32").replace("full=", "other="))
            .unwrap();
        let same = |a: &[f32], b: &[f32]| {
            a.iter()
                .map(|x| x.to_bits())
                .eq(b.iter().map(|x| x.to_bits()))
        };
        assert!(same(&samples(&mut s, "result"), &full), "{}", entry.name);
        taken += 1;
    }
    assert!(taken > 100 && refused > 30, "{taken} {refused}");
}

#[test]
fn a_depth_gives_what_a_file_of_it_holds() {
    let mut s = Session::default();
    s.apply(
        "g=fbm(3,4,4,6)*1.6-.3; g8=g|bits(8); g16=g|bits(16)
         c=gradient_map(fbm(5,3,3,5),rgb(0,.002,.01),rgb(.9,.5,1.2)); c8=c|bits(8); c16=c|bits(16)
         n=normal(g,.2); n8=n|bits(8); n16=n|bits(16)
         d=rgb_channels(g,u(),v()); d8=rgb_channels(g,u(),v(),bits=8); dd=d|bits(8,data=on)",
    )
    .unwrap();
    let names = [
        "g", "g8", "g16", "c", "c8", "c16", "n", "n8", "n16", "d", "d8", "dd",
    ];
    let run = s.evaluate(&names, 64, 48).unwrap();
    let file = |name: &str, depth| export::field(&run, name, depth).unwrap();
    for name in ["g", "c"] {
        for (own, depth) in [("8", Depth::Eight), ("16", Depth::Sixteen)] {
            assert_eq!(
                file(name, depth),
                file(&format!("{name}{own}"), depth),
                "{name}{own}"
            );
        }
        // Saving finer brings nothing back.
        let bytes = file(&format!("{name}8"), Depth::Sixteen).bytes;
        let levels: std::collections::HashSet<_> = bytes.as_chunks::<2>().0.iter().collect();
        assert!(levels.len() <= 256, "{}", levels.len());
        assert_ne!(file(name, Depth::Sixteen).bytes, bytes);
    }
    // Packed data rounds as it is, not through the sRGB curve.
    let data = |name| export::data(&run, name, Depth::Eight).unwrap();
    assert_eq!(data("d"), data("d8"));
    assert_eq!(run.color("d8"), run.color("dd"));
    // Normals are unit length again, so a level may move by one.
    for (name, depth) in [("n8", Depth::Eight), ("n16", Depth::Sixteen)] {
        let (full, own) = (run.normal("n").unwrap(), run.normal(name).unwrap());
        let step = 2. / if depth == Depth::Eight { 255. } else { 65535. };
        for (a, b) in full.pixels().iter().zip(own.pixels().iter()) {
            let length = b.iter().map(|x| x * x).sum::<f32>().sqrt();
            assert!((length - 1.).abs() < 1e-5);
            assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 1.5 * step));
        }
    }
}

#[test]
fn the_rest_of_the_graph_works_with_the_rounded_result() {
    let mut s = Session::default();
    s.apply("a=u()*.01; low=a|bits(8); back=low*100; fine=(a*1)*100; flat=u()*.001|bits(8)")
        .unwrap();
    let distinct = |v: Vec<f32>| {
        let mut v: Vec<_> = v.iter().map(|x| x.to_bits()).collect();
        v.sort_unstable();
        v.dedup();
        v.len()
    };
    let count = |s: &mut Session, name| {
        let run = s.evaluate(&[name], 256, 2).unwrap();
        distinct(run.get(name).unwrap().pixels().to_vec())
    };
    assert_eq!((count(&mut s, "back"), count(&mut s, "fine")), (4, 256));
    let run = s.evaluate_outputs(&["flat"], 64, 4).unwrap();
    assert!(run.warnings()[0].message.contains("0 everywhere"));
}

#[test]
fn values_outside_the_range_are_cut_with_a_warning() {
    let mut s = Session::default();
    s.apply("a=u()*3-1; cut=a|bits(16); kept=a|bits(32); b=u()*2-.5; c=@Inner(x=b)")
        .unwrap_err();
    s.apply("a=u()*3-1; cut=a|bits(16); kept=a|bits(32)")
        .unwrap();
    let run = s.evaluate(&["a", "cut", "kept"], 300, 1).unwrap();
    let range = |name| {
        let p = run.get(name).unwrap().pixels().to_vec();
        [p[0], p[299]]
    };
    assert_eq!(range("cut"), [0., 1.]);
    assert_eq!(range("kept"), range("a"));
    let [w] = run.warnings() else {
        panic!("{:?}", run.warnings())
    };
    assert_eq!(
        (w.node.as_str(), w.kind, w.line),
        ("cut", "clipped", Some(1))
    );
    assert!(w.message.contains("67% is outside 0..1 and bits=16"), "{w}");
}

#[test]
fn graphs_take_a_depth_for_their_one_output() {
    let mut s = Session::default();
    let graph = |body: &str| {
        format!(
            "graph T()\nlocal One(x:gray)\n out y=x*2\nend\nlocal Own(bits=3)\n out y=u()*$bits\nend\nlocal Two()\n out p=u()\n out q=u()*9\nend\n{body}\nout z=0"
        )
    };
    s.apply(&graph("a=@One(x=u(),bits=8)\nb=@One(x=u(),bits=8)+0\nc=@Two().q|bits(8)\nd=@Two(bits=8).p+0\ne=@Own(bits=5)\nf=u()|@One(bits=16)")).unwrap();
    let run = s
        .evaluate(&["a", "a.y", "b", "c", "d", "e", "f"], 40, 1)
        .unwrap();
    let on_levels = |name| {
        let p = run.get(name).unwrap().pixels().to_vec();
        p.iter()
            .all(|x| ((x * 255.).round() - x * 255.).abs() < 1e-4 && *x <= 1.)
    };
    for name in ["a", "a.y", "b", "c", "d"] {
        assert!(on_levels(name), "{name}");
    }
    // A graph that has a parameter of that name keeps it.
    assert!(run.get("e").unwrap().pixels()[39] > 4.);
    let depth = |name| run.depth(name).map(Depth::bits);
    assert_eq!(
        ["a", "a.y", "e", "f"].map(depth),
        [Some(8), Some(8), None, Some(16)]
    );
    let error = Session::default()
        .apply(&graph("a=@Two(bits=8)"))
        .unwrap_err();
    assert!(error.to_string().contains("several outputs"), "{error}");
}

#[test]
fn wrong_depths_name_the_line() {
    for (call, reason) in [
        ("noise(3,4,bits=12)", "bits is 8, 16 or 32"),
        ("noise(3,4,bits=-8)", "bits is 8, 16 or 32"),
        ("noise(3,4,bits=8.5)", "bits is 8, 16 or 32"),
        ("noise(3,4,bits=u())", "bits is 8, 16 or 32"),
        ("noise(3,4,bits=8,bits=8)", "duplicate noise.bits"),
        ("u()|bits(9)", "bits is 8, 16 or 32"),
        (
            "flood_fill(noise(3,4),bits=8)",
            "bits is for gray, color and normal",
        ),
        (
            "grid_layout(3,3,bits=8)",
            "bits is for gray, color and normal",
        ),
    ] {
        let error = Session::default()
            .apply(&format!("ok=1\nbad={call}"))
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("line 2") && error.contains(reason),
            "{call}: {error}"
        );
    }
    let mut s = Session::default();
    s.replace_inline(
        "graph P(b: int 8..16 = 8)\nout a=noise(3,4,bits=$b)",
        &[("b".into(), "16".into())],
    )
    .unwrap();
    assert_eq!(
        s.evaluate(&["a"], 4, 4).unwrap().depth("a"),
        Some(Depth::Sixteen)
    );
}

const MATERIAL: &str =
    "graph M()\nh=noise(3,8)\nrough=h*.5|bits(16)\nout height=h\nout normal=normal(h,.02)
    out ao=ao(h,.02,bits=32)\nout base_color=rgb(.2,.1,h_)\nout roughness=rough\nout metallic=0\n";

#[test]
fn the_choice_at_export_wins_over_the_graph() {
    let mut s = Session::default();
    s.apply(
        &MATERIAL
            .replace("h_", ".1")
            .replace("out height=h", "out height=h|bits(8)"),
    )
    .unwrap();
    let maps = s.maps();
    let formats = |s: &mut Session, depths: Depths| {
        let layout = Layout::new(&Request::default(), "x", &s.maps()).unwrap();
        let manifest = s.manifest(8, 8, &depths, &layout);
        let run = s.evaluate_outputs(&maps, 8, 8).unwrap();
        let images: Vec<_> = Material::new(&run)
            .unwrap()
            .with_depths(depths)
            .images()
            .collect();
        images
            .iter()
            .filter(|(name, _)| *name != "preview")
            .map(|(name, image)| {
                let bits = match image.format {
                    Format::Gray8 | Format::Rgb8 => 8,
                    _ => 16,
                };
                assert_eq!(
                    image.bytes.len(),
                    64 * bits / 8
                        * if ["base_color", "normal"].contains(name) {
                            3
                        } else {
                            1
                        }
                );
                assert!(manifest.contains(&format!(
                    "\"file\":\"{name}.png\",\"color\":\"{}\",\"bits\":{bits}}}",
                    if *name == "base_color" {
                        "srgb"
                    } else {
                        "linear"
                    }
                )));
                (*name, bits)
            })
            .filter(|(_, bits)| *bits == 16)
            .map(|(name, _)| name)
            .collect::<Vec<_>>()
    };
    // The graph: roughness 16, ao 32 and so 16 in a file, height 8 instead of its usual 16.
    assert_eq!(formats(&mut s, Depths::default()), ["ao", "roughness"]);
    let fine = Depths {
        fine_normals: true,
        ..Depths::default()
    };
    assert_eq!(formats(&mut s, fine), ["normal", "ao", "roughness"]);
    let every = |depth| Depths {
        every: Some(depth),
        ..Depths::default()
    };
    assert!(formats(&mut s, every(Depth::Eight)).is_empty());
    assert_eq!(formats(&mut s, every(Depth::Sixteen)).len(), 6);
    let mut one = every(Depth::Eight);
    one.named.insert("metallic".into(), Depth::Sixteen);
    assert_eq!(formats(&mut s, one), ["metallic"]);
}

#[test]
fn the_command_line_saves_any_map_or_mask_with_16_bits() {
    let dir = std::env::temp_dir().join(format!("matdesk-bits-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let graph = dir.join("m.matdesk");
    std::fs::write(&graph, MATERIAL.replace("h_", ".1")).unwrap();
    let graph = graph.to_str().unwrap();
    let out = dir.join("out");
    let png = dir.join("one.png");
    let (out, png) = (out.to_str().unwrap(), png.to_str().unwrap());
    let cli = |args: &[&str]| {
        let run = std::process::Command::new(env!("CARGO_BIN_EXE_matdesk"))
            .args(args)
            .output()
            .unwrap();
        (run.status.success(), String::from_utf8(run.stderr).unwrap())
    };
    let bits = |file: &str| std::fs::read(file).unwrap()[24];
    let map = |name: &str| bits(&format!("{out}/{name}.png"));
    assert!(cli(&[graph, "--pbr", "16", "16", out]).0);
    assert_eq!(
        ["height", "roughness", "ao", "normal", "metallic", "preview"].map(map),
        [16, 16, 16, 8, 8, 8]
    );
    assert!(
        cli(&[
            "--bits", "16", graph, "--pbr", "16", "16", out, "--bits", "ao=8"
        ])
        .0
    );
    assert_eq!(
        ["base_color", "ao", "normal", "metallic", "preview"].map(map),
        [16, 8, 16, 16, 8]
    );
    for (node, flags, expected) in [
        ("h", vec![], 8),
        ("height", vec![], 8),
        ("rough", vec![], 16),
        ("h", vec!["--bits", "16"], 16),
        ("rough", vec!["--bits", "8"], 8),
        ("rough", vec!["--bits", "rough=8"], 8),
    ] {
        let mut args = vec![graph, node, "16", "16", png];
        args.extend(flags);
        assert!(cli(&args).0, "{args:?}");
        assert_eq!(bits(png), expected, "{args:?}");
    }
    for (args, reason) in [
        (
            vec!["--bits", "32", graph, "h", "8", "8", png],
            "PNG files have 8 or 16",
        ),
        (
            vec!["--bits", "x=9", graph, "h", "8", "8", png],
            "PNG files have 8 or 16",
        ),
        (
            vec!["--bits", "rough=8", graph, "h", "8", "8", png],
            "this saves h",
        ),
        (
            vec!["--bits", "ruff=8", graph, "--pbr", "8", "8", out],
            "expected one of base_color",
        ),
        (
            vec!["--bits", "8", graph, "--view", "plane", "32", png],
            "--pbr or one node",
        ),
        (
            vec![graph, "h", "8", "8", png, "--bits"],
            "requires a value",
        ),
    ] {
        let (ok, error) = cli(&args);
        assert!(!ok && error.contains(reason), "{args:?}: {error}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
