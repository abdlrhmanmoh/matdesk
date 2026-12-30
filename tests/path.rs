use matdesk::{Edit, Error, Field, Graph, Kind, Node, Session};
use std::process::Command;

fn session(source: &str) -> Session {
    let mut s = Session::default();
    s.apply(source).unwrap();
    s
}
fn field(source: &str, w: u32, h: u32) -> Vec<f32> {
    let mut s = session(source);
    let run = s.evaluate(&["x"], w, h).unwrap();
    run.get("x").unwrap().pixels().to_vec()
}
#[track_caller]
fn near(a: f32, b: f64, tolerance: f64) {
    assert!((f64::from(a) - b).abs() <= tolerance, "{a} != {b}");
}
#[track_caller]
fn same(a: &str, b: &str) {
    for (x, y) in field(a, 48, 32).into_iter().zip(field(b, 48, 32)) {
        near(x, f64::from(y), 1e-6);
    }
}
fn at(f: &Field, u: f64, v: f64) -> f32 {
    f.sample(u, v).unwrap()
}

#[test]
fn parsing_labels_pipes_and_limits() {
    let mut s = session(
        "p=path(0,1,.1,.5,.4,.2,.9,.5); q=path(closed=0,smooth=1,x=.1,y=.5,x=.4,y=.2,x=.9,y=.5);
         a=stroke(p,.1); b=q |> stroke(width=.1);
         l=curve_layout(p,7,5,.1,.2); m=q | curve_layout(seed=7,count=5,min=.1,max=.2,align=1);
         c=splatter(l,0,gradient()); d=splatter(m,0,gradient()); x=1",
    );
    let targets = ["a", "b", "c", "d", "x"];
    let run = s.evaluate(&targets, 23, 17).unwrap();
    assert_eq!(run.get("a"), run.get("b"));
    assert_eq!(run.get("c"), run.get("d"));

    let points = |n: usize| {
        (0..n)
            .map(|i| format!(",{},{}", i % 2, i % 3))
            .collect::<String>()
    };
    s.apply(&format!("most=path(0,1{})", points(64))).unwrap();
    s.apply("edge=path(1,0,-1,-1,2,2)").unwrap();
    for bad in [
        "path(2,0,.1,.1,.2,.2)",
        "path(0,2,.1,.1,.2,.2)",
        "path(-1,0,.1,.1,.2,.2)",
        "path(.5,0,.1,.1,.2,.2)",
        "path(256,0,.1,.1,.2,.2)",
        "path(0,0)",
        "path(0,0,.1,.1)",
        "path(0,0,.1,.1,.2)",
        "path(0,0,.1,.1,2.01,.2)",
        "path(0,0,.1,-1.01,.2,.2)",
        "path(0,0,.1,.1,1e99,.2)",
        "path(0,0,.1,.1,.1,.1)",
        "path(1,1,0,.1,-0,.1,0,.1)",
        "path(0,0,y=.1,x=.1,.2,.2)",
        "path(0,0,p,.1,.2,.2)",
        "p | path(0,.1,.1,.2,.2)",
        &format!("path(0,0{})", points(65)),
        "stroke(p,0)",
        "stroke(p,-.1)",
        "stroke(.5,.1)",
        "stroke(l,.1)",
        "curve_layout(.5,1,2,.1,.1)",
        "curve_layout(l,1,2,.1,.1)",
        "curve_layout(p,1,0,.1,.1)",
        "curve_layout(p,1,65537,.01,.01)",
        "curve_layout(p,1,2,0,.1)",
        "curve_layout(p,1,2,.2,.1)",
        "curve_layout(p,1,2,.1,1.1)",
        "curve_layout(p,1,65,.1,1)",
        "curve_layout(p,1,2,.1,.1,2)",
        "p + 1",
        "blur(p,.1)",
        "translate(p,.1,.1)",
        "splatter(p,0,1)",
        "splatter(l,p,1)",
        "splatter(l,0,p)",
    ] {
        assert!(s.apply(&format!("x={bad}")).is_err(), "{bad}");
    }
    assert_eq!(s.evaluate(&targets, 23, 17).unwrap().evaluated_count(), 0);
}

#[test]
fn rust_nodes_are_validated_too() {
    let path = |points| Node::Path {
        closed: 0,
        smooth: 0,
        points,
    };
    let insert = |node| Graph::default().insert("p", node);
    assert_eq!(
        insert(path(vec![[0., 0.], [f32::NAN, 0.]])),
        Err(Error::NonFinite)
    );
    for points in [vec![], vec![[0., 0.]], vec![[0.5, 0.5]; 3]] {
        assert!(matches!(
            insert(path(points)),
            Err(Error::InvalidParameter(_))
        ));
    }
}

#[test]
fn line_is_a_capsule_with_round_caps() {
    let mut s = session("x=path(0,0,.25,.5,.75,.5) | stroke(.1)");
    let run = s.evaluate(&["x"], 64, 48).unwrap();
    for (i, &found) in run.get("x").unwrap().pixels().iter().enumerate() {
        let u = ((i % 64) as f64 + 0.5) / 64.;
        let v = ((i / 64) as f64 + 0.5) / 48.;
        let beyond = ((u - 0.5).abs() - 0.25).max(0.);
        near(found, beyond.hypot(v - 0.5) - f64::from(0.1_f32) / 2., 1e-6);
    }
}

#[test]
fn closing_and_smoothing_change_the_curve() {
    let s = |flags: &str| format!("x=path({flags},.2,.2,.8,.2,.8,.8,.2,.8) | stroke(.02)");
    let sample = |flags: &str, u, v| {
        let mut s = session(&s(flags));
        let run = s.evaluate(&["x"], 80, 80).unwrap();
        at(run.get("x").unwrap(), u, v)
    };
    // Only the closed path has the left edge.
    assert!(sample("0,0", 0.2, 0.5) > 0.2);
    assert!(sample("1,0", 0.2, 0.5) < 0.);
    // A spline bulges past the polyline, but both pass through the control points.
    assert!(sample("1,0", 0.5, 0.2) < 0.);
    assert!(sample("1,1", 0.5, 0.2) > 0.02);
    for flags in ["1,0", "1,1"] {
        assert!(sample(flags, 0.8, 0.8) < 0.);
    }
}

#[test]
fn strokes_wrap_and_ignore_whole_tile_offsets() {
    let mut s = session("x=path(0,0,.875,.5,1.125,.5) | stroke(.125)");
    let run = s.evaluate(&["x"], 48, 32).unwrap();
    let f = run.get("x").unwrap();
    for u in [0.95, 0.05] {
        near(at(f, u, 0.5 + 0.5 / 32.), 0.5 / 32. - 0.0625, 1e-6);
    }
    // Texel column 23 is nearest to the wrapped cap at u = .125.
    let (du, dv) = (23.5_f64 / 48. - 0.125, 0.5 / 32.);
    near(f.pixels()[16 * 48 + 23], du.hypot(dv) - 0.0625, 1e-6);
    same(
        "x=path(1,1,.75,.5,1.25,.625,1.125,1.25) | stroke(.0625)",
        "x=path(1,1,-.25,-.5,.25,-.375,.125,.25) | stroke(.0625)",
    );
}

#[test]
fn curve_stamps_wrap_and_match_translated_paths() {
    let scatter = |points: &str| {
        format!("x=path(0,1,{points}) | curve_layout(9,7,.1,.2) | splatter(0,gradient())")
    };
    same(
        &scatter(".75,.5,1.25,.625,1.125,1.25"),
        &scatter("-.25,-.5,.25,-.375,.125,.25"),
    );
    // A straight run over the seam equals the same run in the tile's middle, shifted.
    let seam = field(&scatter(".75,.5,1.25,.5"), 48, 32);
    let middle = field(&scatter(".25,.5,.75,.5"), 48, 32);
    for (i, &found) in seam.iter().enumerate() {
        let shifted = i / 48 * 48 + (i % 48 + 24) % 48;
        near(found, f64::from(middle[shifted]), 1e-6);
    }
}

#[test]
fn open_curves_include_both_ends_and_loops_do_not_repeat_the_start() {
    let count = |values: &[f32]| values.iter().filter(|x| **x > 0.).count();
    // Uneven control points must not affect arc-length spacing.
    let mut s = session(
        "p=path(0,1,.125,.5,.25,.5,.875,.5);
         five=p | curve_layout(1,5,.0625,.0625) | splatter(0,1);
         one=p | curve_layout(1,1,.0625,.0625) | splatter(0,1);
         loop=path(1,0,.25,.25,.75,.25,.75,.75,.25,.75)
           | curve_layout(1,8,.0625,.0625) | splatter(0,1)"
            .replace("\n           |", " |")
            .as_str(),
    );
    let run = s.evaluate(&["five", "one", "loop"], 64, 64).unwrap();
    let five = run.get("five").unwrap();
    for i in 0..5 {
        let u = 0.125 + 0.1875 * f64::from(i);
        assert_eq!(at(five, u, 0.5), 1.);
        assert_eq!(at(five, u + 0.09, 0.5), 0.);
    }
    let one = run.get("one").unwrap();
    assert_eq!(at(one, 0.5, 0.5), 1.);
    assert_eq!(count(&one.pixels().to_vec()), 16);
    let ring = run.get("loop").unwrap();
    for (u, v) in [
        (0.25, 0.25),
        (0.5, 0.25),
        (0.75, 0.25),
        (0.75, 0.5),
        (0.75, 0.75),
        (0.5, 0.75),
        (0.25, 0.75),
        (0.25, 0.5),
    ] {
        assert_eq!(at(ring, u, v), 1., "{u},{v}");
    }
    // Eight distinct 4x4 texel stamps.
    assert_eq!(count(&ring.pixels().to_vec()), 128);
}

#[test]
fn alignment_turns_local_x_onto_the_tangent() {
    let mut s = session(
        "p=path(0,0,.25,.25,.75,.75);
         on=p | curve_layout(1,1,.5,.5) | splatter(0,gradient());
         off=p | curve_layout(1,1,.5,.5,0) | splatter(0,gradient())",
    );
    let run = s.evaluate(&["on", "off"], 96, 64).unwrap();
    for (du, dv) in [(0.1, 0.1), (-0.1, -0.1), (0.1, -0.1), (0.1, 0.)] {
        let value = |name| at(run.get(name).unwrap(), 0.5 + du, 0.5 + dv);
        let along = (du + dv) * std::f64::consts::FRAC_1_SQRT_2;
        near(value("on"), 0.5 + along / 0.5, 1e-5);
        near(value("off"), 0.5 + du / 0.5, 1e-5);
    }

    // Around a circle, every stamp's gradient must rise clockwise along the curve.
    let angle = |i: usize, n: usize| i as f64 / n as f64 * std::f64::consts::TAU;
    let points: String = (0..16)
        .map(|i| {
            let (sin, cos) = angle(i, 16).sin_cos();
            format!(",{},{}", 0.5 + 0.3 * cos, 0.5 + 0.3 * sin)
        })
        .collect();
    let mut s = session(&format!(
        "x=path(1,1{points}) | curve_layout(1,8,.125,.125) | splatter(0,gradient())"
    ));
    let run = s.evaluate(&["x"], 320, 256).unwrap();
    let f = run.get("x").unwrap();
    for i in 0..8 {
        let (sin, cos) = angle(i, 8).sin_cos();
        for step in [-0.25, 0., 0.25] {
            let offset = step * 0.125;
            let found = at(
                f,
                0.5 + 0.3 * cos - sin * offset,
                0.5 + 0.3 * sin + cos * offset,
            );
            near(found, 0.5 + step, 0.02);
        }
    }
}

#[test]
fn seeds_drive_size_and_variant_only() {
    let scatter = |seed: u64, min: f32, patterns: &str| {
        field(
            &format!(
                "x=path(0,0,.1,.5,.9,.5) | curve_layout({seed},9,{min},.08) | splatter(0,{patterns})"
            ),
            160,
            96,
        )
    };
    let sizes = scatter(u64::MAX, 0.02, "1");
    assert_eq!(sizes, scatter(u64::MAX, 0.02, "1"));
    assert_ne!(sizes, scatter(u64::MAX - 1, 0.02, "1"));
    assert_eq!(scatter(3, 0.08, "1"), scatter(4, 0.08, "1"));
    let variants = scatter(3, 0.08, "1,1,2,1");
    assert!(variants.contains(&1.) && variants.contains(&2.));
    assert_ne!(variants, scatter(4, 0.08, "1,1,2,1"));
}

#[test]
fn paths_survive_resolution_changes_and_edits_are_selective() {
    let mut s = session(
        "p=path(0,1,0,.5,.4,.2,.9,.5); alias=p; line=stroke(alias,.1);
         l=p | curve_layout(1,5,.1,.2); x=splatter(l,line,gradient()); g=gradient()",
    );
    let targets = ["x", "line", "g"];
    let check = |s: &mut Session, patch: &str, size: [u32; 2], expected: &[&str]| {
        s.apply(patch).unwrap();
        let run = s.evaluate(&targets, size[0], size[1]).unwrap();
        let mut found: Vec<_> = run
            .evaluated()
            .iter()
            .copied()
            .filter(|name| !name.contains('#'))
            .collect();
        found.sort_unstable();
        assert_eq!(found, expected, "{patch} {size:?}");
        let fresh = s.graph().evaluate(&["x"], size[0], size[1]).unwrap();
        let fresh = fresh.get("x").unwrap().pixels().to_vec();
        let run = s.evaluate(&targets, size[0], size[1]).unwrap();
        assert_eq!(run.get("x").unwrap().pixels(), fresh);
    };
    let (a, b) = ([24, 16], [16, 24]);
    check(&mut s, "", a, &["alias", "g", "l", "line", "p", "x"]);
    check(&mut s, "", b, &["g", "l", "line", "x"]);
    check(&mut s, "line=stroke(alias,.2)", b, &["line", "x"]);
    check(&mut s, "l=p | curve_layout(1,5,.1,.2,0)", b, &["l", "x"]);
    let path = ["alias", "l", "line", "p", "x"];
    check(&mut s, "p=path(0,1,0,.5,.4,.3,.9,.5)", b, &path);
    check(&mut s, "p=path(0,1,-0,.5,.4,.3,.9,.5)", b, &path);
    check(&mut s, "p=path(0,1,-0,.5,.4,.3,.9,.5)", b, &[]);
    check(&mut s, "p=path(0,0,-0,.5,.4,.3,.9,.5)", b, &path);
    for bad in ["p=path(0,3,0,.5,.4,.3)", "p=.5", "line=stroke(p,-0)", "l=p"] {
        assert!(s.apply(bad).is_err(), "{bad}");
    }
    assert!(s.edit([Edit::Remove("p".into())]).is_err());
    check(&mut s, "", b, &[]);
    // Geometry is cached, but an empty domain is still an error.
    assert_eq!(s.evaluate(&["p"], 0, 4).unwrap_err(), Error::InvalidExtent);
}

#[test]
fn continuous_repeat_uses_arc_length_and_signed_width() {
    let mut s = session(
        "p=path(0,0,0,.5,.125,.5,1,.5); g=gradient(); c=rgb_channels(g,rotate(g,90),1);
        x=p | curve_map(c,width=.5,repeats=3); y=curve_map(p,g,.5,3)",
    );
    let run = s.evaluate(&["x", "y"], 64, 32).unwrap();
    let rgb = run.color("x").unwrap().pixels();
    let gray = run.get("y").unwrap().pixels();
    for i in 0..2048 {
        let u = (i % 64) as f64 + 0.5;
        let row = i / 64;
        assert_eq!(gray[i], rgb[i][0]);
        if (8..24).contains(&row) {
            near(rgb[i][0], (3. * u / 64.).fract(), 1e-6);
            near(rgb[i][1], (row as f64 - 7.5) / 16., 1e-6);
            assert_eq!(rgb[i][2], 1.);
        } else {
            assert_eq!(rgb[i], [0.; 3]);
        }
    }
}

#[test]
fn mapping_wraps_with_round_caps_and_stable_ties() {
    let a = "x=curve_map(path(0,0,.875,.5,1.125,.5),1,.25)";
    let b = "x=curve_map(path(0,0,-.125,.5,.125,.5),1,.25)";
    let image = field(a, 32, 16);
    assert_eq!(image, field(b, 32, 16));
    assert_eq!(image[8 * 32 + 7], 1.);
    assert_eq!(image[9 * 32 + 7], 0.);
    // Retracing the first segment must not reverse the sampled ramp.
    let x = field("x=curve_map(path(0,0,0,.5,1,.5,0,.5),gradient(),.2)", 32, 9);
    near(x[4 * 32 + 8], 8.5 / 64., 1e-6);
}

#[test]
fn closed_map_wraps_phase_at_start() {
    // Start halfway along the top edge of a square with perimeter two.
    let x = field(
        "x=curve_map(path(1,0,.5,.25,.75,.25,.75,.75,.25,.75,.25,.25),gradient(),.1,2)",
        64,
        34,
    );
    near(x[8 * 64 + 31], 63.5 / 64., 1e-6);
    near(x[8 * 64 + 32], 0.5 / 64., 1e-6);
}

#[test]
fn curve_map_edits_are_atomic_and_selective() {
    let mut s = session("p=path(0,1,0,.5,.5,.3,1,.5); g=gradient(); x=curve_map(p,g,.1)");
    s.evaluate(&["x"], 37, 23).unwrap();
    for bad in [
        "x=curve_map(p,g,0)",
        "x=curve_map(p,g,.1,65)",
        "x=curve_map(p,g,.1,0)",
        "x=curve_map(p,g,.1,1.5)",
        "x=curve_map(g,g,.1)",
        "x=curve_map(p,p,.1)",
        "x=curve_map(p,normal(g,1),.1)",
    ] {
        assert!(s.apply(bad).is_err(), "{bad}");
    }
    assert_eq!(s.evaluate(&["x"], 37, 23).unwrap().evaluated_count(), 0);
    for edit in ["x=curve_map(p,g,.2)", "x=curve_map(p,g,.2,2)"] {
        s.apply(edit).unwrap();
        assert_eq!(s.evaluate(&["x"], 37, 23).unwrap().evaluated_count(), 1);
    }
    s.load("examples/curve_map.matdesk").unwrap();
    let run = s.evaluate(&matdesk::inspect::MAPS, 64, 32).unwrap();
    matdesk::inspect::Material::new(&run).unwrap();
}

#[test]
fn path_sockets() {
    let dir = std::env::temp_dir().join(format!("matdesk-path-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("rivet.matdesk"),
        "graph RivetPath(p:path,count=5)
         copy=p
         out line=copy | stroke(.05)
         out rivets=p | curve_layout(3,$count,.1,.1) | splatter(0,1)
         out route=copy",
    )
    .unwrap();
    std::fs::write(
        dir.join("root.matdesk"),
        "import \"rivet.matdesk\"
         p=path(1,1,.2,.2,.8,.3,.5,.8)
         a=p | @RivetPath()
         b=@RivetPath(p=a.route,count=7)
         direct=stroke(p,.05)",
    )
    .unwrap();
    let mut s = Session::default();
    s.load(dir.join("rivet.matdesk")).unwrap();
    assert_eq!(
        s.interface(),
        "RivetPath(p:Path, count=5) -> line:Gray, rivets:Gray, route:Path"
    );
    s.load(dir.join("root.matdesk")).unwrap();
    let run = s
        .evaluate(
            &["a.line", "b.line", "direct", "a.rivets", "b.rivets"],
            24,
            16,
        )
        .unwrap();
    assert_eq!(run.get("a.line"), run.get("direct"));
    assert_eq!(run.get("b.line"), run.get("direct"));
    assert_ne!(run.get("a.rivets"), run.get("b.rivets"));
    for bad in ["b=@RivetPath(p=direct)", "b=@RivetPath(p=.5)"] {
        let error = s.apply(bad).unwrap_err().to_string();
        assert!(error.contains("expected Path, got Gray"), "{error}");
    }
    assert!(
        Graph::default()
            .insert("x", Node::Input(Kind::Path))
            .is_ok()
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cli_discovery_and_target_errors() {
    let matdesk = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_matdesk"))
            .args(args)
            .output()
            .unwrap()
    };
    let text = String::from_utf8(matdesk(&["--nodes", "path"]).stdout).unwrap();
    for signature in [
        "path(closed, smooth, x, y, ...) -> path",
        "stroke(path, width, start=1, end=1) -> gray",
        "curve_layout(path, seed, count, min, max, align=1, step=0,",
    ] {
        assert!(text.contains(signature), "{text}");
    }
    let out = std::env::temp_dir().join(format!("matdesk-path-{}.png", std::process::id()));
    for target in ["wire", "rivets"] {
        let run = matdesk(&[
            "examples/curve_scatter.matdesk",
            target,
            "8",
            "8",
            out.to_str().unwrap(),
        ]);
        assert!(!run.status.success());
        let error = String::from_utf8(run.stderr).unwrap();
        assert!(error.contains("render a path through stroke"), "{error}");
        assert!(!out.exists());
    }
}

#[test]
fn example_document_evaluates() {
    let mut s = Session::default();
    s.load("examples/curve_scatter.matdesk").unwrap();
    let run = s.evaluate(&matdesk::inspect::MAPS, 48, 32).unwrap();
    matdesk::inspect::Material::new(&run).unwrap();
}

/// Middle column and row, and width in texels, of every blob on a 200 by 200 tile.
fn blobs(source: &str) -> Vec<[f64; 3]> {
    let x = field(
        &format!("{source}; x=splatter(l,0,shape(disc,1),resample=area)"),
        200,
        200,
    );
    let mut seen: Vec<bool> = x.iter().map(|v| *v <= 0.5).collect();
    let mut out = Vec::new();
    for start in 0..x.len() {
        let mut stack = vec![start];
        let mut found = Vec::new();
        while let Some(i) = stack.pop() {
            if !std::mem::replace(&mut seen[i], true) {
                found.push([(i % 200) as f64 + 0.5, (i / 200) as f64 + 0.5]);
                stack.extend([i.saturating_sub(1), i.saturating_sub(200)]);
                stack.extend([i + 1, i + 200].into_iter().filter(|&j| j < x.len()));
            }
        }
        if !found.is_empty() {
            let n = found.len() as f64;
            let middle = |a: usize| found.iter().map(|p| p[a]).sum::<f64>() / n;
            out.push([middle(0), middle(1), 2. * (n / std::f64::consts::PI).sqrt()]);
        }
    }
    out.sort_by(|a, b| a[0].total_cmp(&b[0]));
    out
}

#[test]
fn stamps_keep_a_distance_a_side_and_a_course_of_sizes() {
    let line = "p=path(0,0,.1,.5,.9,.5)";
    let columns = |settings: &str| -> Vec<f64> {
        let found = blobs(&format!(
            "{line}; l=curve_layout(p,1,99,.04,.04,{settings})"
        ));
        found.iter().map(|b| (b[0] / 2.).round() / 100.).collect()
    };
    // Seven gaps of .11 leave .03, half of it at each end.
    let spaced: Vec<f64> = (0..8).map(|i| 0.115 + 0.11 * f64::from(i)).collect();
    let found = columns("step=.11");
    assert_eq!(found.len(), 8);
    assert!(
        found
            .iter()
            .zip(&spaced)
            .all(|(a, b)| (a - b).abs() < 0.011),
        "{found:?}"
    );
    assert_eq!(columns("step=.2,from=.25,to=.75"), [0.3, 0.5, 0.7]);
    assert_eq!(columns("step=1"), [0.5]);
    // The number is the most there can be.
    let few = blobs(&format!("{line}; l=curve_layout(p,1,3,.04,.04,step=.1)"));
    assert_eq!(few.len(), 3);
    // Right of a line to the right is down, and sizes run evenly from end to end.
    let beside = blobs(&format!(
        "{line}; l=curve_layout(p,1,5,.1,.1,side=.2,scale_start=.4,scale_end=1)"
    ));
    for (i, [_, y, wide]) in beside.iter().enumerate() {
        assert!((y - 140.).abs() < 0.5, "{y}");
        let expected = 20. * (0.4 + 0.15 * i as f64);
        assert!((wide - expected).abs() < 0.5, "{wide} {expected}");
    }
    let spread = blobs(&format!(
        "{line}; l=curve_layout(p,1,9,.04,.04,random_side=.1)"
    ));
    assert!(spread.iter().all(|b| (b[1] - 100.).abs() < 20.5));
    assert!(spread.iter().any(|b| b[1] < 95.) && spread.iter().any(|b| b[1] > 105.));
}

#[test]
fn loops_and_paths_that_tile_close_evenly() {
    // .3 does not divide a way of 1, so four stamps stand .25 apart, also over the border.
    let found = blobs("p=path(0,0,0.1,.5,1.1,.5); l=curve_layout(p,1,99,.04,.04,step=.26)");
    let columns: Vec<f64> = found.iter().map(|b| b[0].round()).collect();
    assert_eq!(columns, [20., 70., 120., 170.]);
    let square = "p=path(1,0,.3,.3,.7,.3,.7,.7,.3,.7); l=curve_layout(p,1,99,.04,.04,step=.19)";
    assert_eq!(blobs(square).len(), 8);
}

#[test]
fn random_turns_need_no_path_direction() {
    let turned = |settings: &str| {
        field(
            &format!(
                "p=path(0,0,.1,.5,.9,.5); l=curve_layout(p,1,4,.15,.15{settings}); x=splatter(l,0,shape(square,.9,height=.2))"
            ),
            96,
            96,
        )
    };
    let still = turned("");
    assert_eq!(still, turned(",random_turn=0,step=0,from=0,to=1,side=0"));
    assert_ne!(still, turned(",random_turn=40"));
    assert_ne!(
        turned(",random_turn=40"),
        turned(",random_turn=40,align=0,step=.1")
    );
}

#[test]
fn strokes_run_out_to_a_point() {
    let mut s = session("p=path(0,0,.2,.5,.8,.5); x=stroke(p,.2,start=1,end=0); y=stroke(p,.2)");
    let run = s.evaluate(&["x", "y"], 160, 160).unwrap();
    let (x, y) = (run.get("x").unwrap(), run.get("y").unwrap());
    // Half the width in the middle, none at the end, all of it at the start.
    for (u, half) in [(0.2, 0.1), (0.5, 0.05), (0.79, 0.0017)] {
        let edge = at(x, u, 0.5 + half);
        assert!(edge.abs() < 0.004, "{u} {edge}");
    }
    assert!(
        x.pixels()
            .iter()
            .zip(y.pixels().iter())
            .all(|(a, b)| a >= b)
    );
    same(
        "x=path(0,1,.1,.2,.7,.4,.3,.8)|stroke(.1,start=.3,end=.9)",
        "x=path(0,1,1.1,.2,1.7,.4,1.3,.8)|stroke(.1,start=.3,end=.9)",
    );
}
