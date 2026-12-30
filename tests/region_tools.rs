use matdesk::Session;

#[test]
fn seam_crossing_box_uses_one_local_frame_and_one_reduction() {
    let mut s = Session::default();
    s.apply(
        "boxmask=1-histogram_scan(rounded_box(0,0,.5,.5,0),0,0);
             ids=flood_fill(boxmask); g=gradient(); area=region_area(ids);
             mean=region_stat(ids,g); lo=region_stat(ids,g,min); hi=region_stat(ids,g,max);
             u=region_gradient(ids); v=region_gradient(ids,90); d=region_gradient(ids,45);
             mapped=region_map(ids,g)",
    )
    .unwrap();
    let run = s
        .evaluate(
            &["ids", "area", "mean", "lo", "hi", "u", "v", "d", "mapped"],
            8,
            4,
        )
        .unwrap();
    assert_eq!(run.region("ids").unwrap().count(), 1);
    for i in 0..32 {
        let (x, y) = (i % 8, i / 8);
        let inside = !(2..6).contains(&x) && (y == 0 || y == 3);
        let u = ((x + 2) % 8) as f32 / 4. + 0.125;
        let v = ((y + 1) % 4) as f32 / 2. + 0.25;
        for (name, value) in [
            ("area", 0.25),
            ("mean", 0.5),
            ("lo", 0.0625),
            ("hi", 0.9375),
            ("u", u),
            ("v", v),
            ("d", (u + v) / 2.),
            ("mapped", u),
        ] {
            let want = if inside { value } else { 0. };
            assert_eq!(
                run.get(name).unwrap().pixels()[i],
                want,
                "{name} at {x},{y}"
            );
        }
    }
}

#[test]
fn winding_axis_and_separate_signed_reductions() {
    let mut s = Session::default();
    s.apply(
        "g=gradient(); a=histogram_band(g,.125,.25); b=histogram_band(g,.625,.75);
             r=flood_fill(a+b); u=region_gradient(r); v=region_gradient(r,90);
             low=region_stat(r,g-.5,min); high=region_stat(r,g-.5,max); area=region_area(r)",
    )
    .unwrap();
    let run = s
        .evaluate(&["u", "v", "low", "high", "area"], 8, 3)
        .unwrap();
    for y in 0..3 {
        for (x, value) in [(1, -0.3125), (5, 0.1875)] {
            let i = y * 8 + x;
            for name in ["low", "high"] {
                assert_eq!(run.get(name).unwrap().pixels()[i], value);
            }
            assert_eq!(run.get("u").unwrap().pixels()[i], 0.5);
            assert_eq!(run.get("v").unwrap().pixels()[i], (y as f32 + 0.5) / 3.);
            assert_eq!(run.get("area").unwrap().pixels()[i], 0.125);
        }
    }
}

#[test]
fn empty_full_and_single_texel_tiles() {
    for mask in [0, 1] {
        let mut s = Session::default();
        s.apply(&format!("r=flood_fill({mask}); a=region_area(r); u=region_gradient(r); m=region_map(r,gradient()); c=region_stat(r,-2)")).unwrap();
        for (w, h) in [(1, 1), (1, 5), (7, 1), (7, 3)] {
            let run = s.evaluate(&["a", "u", "m", "c"], w, h).unwrap();
            for i in 0..w * h {
                let u = ((i % w) as f32 + 0.5) / w as f32;
                for (name, value) in [("a", 1.), ("u", u), ("m", u), ("c", -2.)] {
                    let got = run.get(name).unwrap().pixels()[i as usize];
                    assert!((got - value * mask as f32).abs() < 1e-6, "{name} at {i}");
                }
            }
        }
    }
}

#[test]
fn typed_inputs_and_edits_keep_flood_fill_cached() {
    let mut s = Session::default();
    s.apply(include_str!("../examples/regions.matdesk"))
        .unwrap();
    let targets = ["height", "brightest", "area", "u", "v"];
    s.evaluate(&targets, 97, 61).unwrap();
    for change in [
        "slope=region_gradient(parts,42)",
        "average=region_stat(parts,stone,min)",
        "stripes=region_map(parts,wave(4,1))",
        "stone=noise(48,4,3)",
    ] {
        s.apply(change).unwrap();
        let run = s.evaluate(&targets, 97, 61).unwrap();
        assert!(run.evaluated().contains(&"height"));
        assert!(!run.evaluated().contains(&"parts"));
    }
    for expr in [
        "region_area(1)",
        "region_stat(1,0)",
        "region_stat(parts,rgb(1,0,0),min)",
        "region_stat(parts,1,bad)",
        "region_map(parts,rgb(0,0,0),wave(1,1))",
        "region_map(parts,wave(1,1),random_turn=361)",
        "region_map(parts,wave(1,1),turn=rgb(1,0,0))",
        "region_gradient(parts,slope=rgb(1,0,0))",
        "region_color(parts,1,.5)",
        "region_color(parts,1,hue=2)",
        "region_value(parts,area)",
        "region_gradient(parts,-1)",
        "region_gradient(parts,361)",
        "region_map(1,0)",
    ] {
        assert!(s.apply(&format!("height={expr}")).is_err(), "{expr}");
        assert_eq!(s.evaluate(&targets, 97, 61).unwrap().evaluated_count(), 0);
    }
}

fn run<'a>(
    s: &'a mut Session,
    source: &str,
    names: &[&'a str],
    w: u32,
    h: u32,
) -> matdesk::Run<'a> {
    s.apply(source).unwrap_or_else(|e| panic!("{e}"));
    s.evaluate(names, w, h).unwrap()
}

/// A block across the corner of the tile is one piece with one middle, ramp and pattern.
#[test]
fn new_tools_see_a_piece_whole_across_the_edges() {
    let source = "m=1-histogram_scan(rounded_box(0,0,.5,.5,0),0,0); r=flood_fill(m)
        old=region_gradient(r); same=region_gradient(r,slope=1); down=region_gradient(r,map=.25)
        flat=region_gradient(r,random=360,slope=0,seed=4); rise=region_gradient(r,fit=even)
        x=region_value(r,x); y=region_value(r,y); w=region_value(r,width); h=region_value(r,height)
        i=region_value(r,index); o=region_value(r,order)
        laid=region_map(r,u(),shift_y=.5); tile=region_map(r,u(),fit=tile); lift=region_map(r,u()*0,lift=.25)
        pale=region_stat(r,rgb(u(),v(),1),mode=middle)";
    let source = source.replace("rgb(u(),v(),1)", "rgb_channels(u(),v(),1)");
    let names = [
        "old", "same", "down", "flat", "rise", "x", "y", "w", "h", "i", "o", "laid", "tile",
        "lift", "pale",
    ];
    let mut s = Session::default();
    let run = run(&mut s, &source, &names, 16, 8);
    for i in 0..128 {
        let (x, y) = (i % 16, i / 16);
        let inside = !(4..12).contains(&x) && !(2..6).contains(&y);
        let u = ((x + 4) % 16) as f32 / 8. + 1. / 16.;
        let v = ((y + 2) % 8) as f32 / 4. + 1. / 8.;
        for (name, value) in [
            ("old", u),
            ("same", u),
            ("down", v),
            ("flat", 0.5),
            // A whole ramp is as long as the shorter side of the tile.
            ("rise", 0.5 + (u - 0.5)),
            ("x", 0.),
            ("y", 0.),
            ("w", 0.5),
            ("h", 0.5),
            ("i", 1.),
            ("o", 0.),
            ("laid", u),
            ("tile", 0.25 + u / 2.),
            ("lift", 0.25),
        ] {
            let got = run.get(name).unwrap().pixels()[i];
            let want = if inside { value } else { 0. };
            assert!(
                (got - want).abs() < 1e-5,
                "{name} at {x},{y}: {got} for {want}"
            );
        }
        let pale = run.color("pale").unwrap().pixels()[i];
        let blue = f32::from(inside);
        assert!((pale[2] - blue).abs() < 1e-6, "{pale:?}");
    }
}

#[test]
fn a_stamp_cut_in_two_stays_one_piece() {
    // A wide stamp over the right edge, and a tall one that hides its middle.
    let source = "wide=1-histogram_scan(rounded_box(.5,.5,1,.25,0),0,0)
        tall=1-histogram_scan(rounded_box(.5,.5,.25,1,0),0,0)
        l=curve_layout(path(0,0,0,.5,.0001,.5),1,2,.75,.75) | stamp_pick(by=order,count=2)
        r=stamp_regions(l,wide,tall)
        ramp=region_gradient(r,slope=1); w=region_value(r,width); x=region_value(r,x)
        own=region_gradient(r); i=region_value(r,index); p=region_map(r,u(),fit=cover)";
    let names = ["ramp", "w", "x", "own", "i", "p"];
    let mut s = Session::default();
    let run = run(&mut s, source, &names, 64, 64);
    let row = |name: &str, x: usize| run.get(name).unwrap().pixels()[32 * 64 + x];
    for k in 0..48 {
        let x = (k + 64 - 24) % 64;
        let hidden = (18..30).contains(&k);
        let u = (k as f32 + 0.5) / 48.;
        assert_eq!(row("i", x), if hidden { 2. } else { 1. }, "{x}");
        assert!((row("x", x).rem_euclid(1.) + 0.01).fract() < 0.03, "{x}");
        if !hidden {
            assert_eq!(row("w", x), 0.75);
            assert!((row("ramp", x) - u).abs() < 1e-5);
            assert!((row("p", x) - u).abs() < 0.02);
            // Without a setting each visible part has a ramp of its own, as it always had.
            let part = (k as f32 % 30. + 0.5) / 18.;
            assert!((row("own", x) - part).abs() < 1e-5, "{x}");
        }
    }
}

#[test]
fn corners_join_only_on_request() {
    let source = "m=min(abs(floor(u()*8)-floor(v()*8)),1); step=1-m
        a=flood_fill(step); b=flood_fill(step,diagonal=on)
        n=region_value(a,index); one=region_value(b,index); w=region_value(b,width); g=region_gradient(b)
        dots=flood_fill(step*rounded_box(.5,.5,.6,.6,0)|histogram_scan(0,0),diagonal=on)";
    let mut s = Session::default();
    let run = run(&mut s, source, &["a", "b", "n", "one", "w", "g"], 8, 8);
    assert_eq!(run.region("a").unwrap().count(), 8);
    assert_eq!(run.region("b").unwrap().count(), 1);
    for i in 0..8 {
        let at = |name: &str| run.get(name).unwrap().pixels()[i * 9];
        assert_eq!((at("n"), at("one"), at("w")), (i as f32 + 1., 1., 1.));
        // The staircase circles the tile, so its ramp is that of the tile.
        assert!((at("g") - (i as f32 + 0.5) / 8.).abs() < 1e-6);
    }
}

#[test]
fn numbers_colors_and_turns_survive_a_change_of_size() {
    let source = "r=flood_fill(cells(5,5,4,.8)|histogram_scan(.15,0))
        i=region_value(r,index); x=region_value(r,x); h=region_value(r,height)
        c=region_color(r,7); even=region_gradient(r,random=360,fit=even,seed=2)
        p=region_map(r,noise(1,3),noise(2,3)+2,random_turn=360,random_shift=1,random_scale=.5,flip=both)";
    let names = ["r", "i", "x", "h", "c", "even", "p"];
    let sizes = [256, 640].map(|n| {
        let mut s = Session::default();
        let run = run(&mut s, source, &names, n, n);
        let grays = ["i", "x", "h", "even", "p"].map(|name| {
            run.get(name)
                .unwrap()
                .pixels()
                .iter()
                .copied()
                .collect::<Vec<_>>()
        });
        let colors: Vec<_> = run.color("c").unwrap().pixels().iter().copied().collect();
        (run.region("r").unwrap().labels().to_vec(), grays, colors)
    });
    let [(la, a, ca), (lb, b, cb)] = &sizes;
    let mut seen = 0;
    for y in (3..256).step_by(8) {
        for x in (3..256).step_by(8) {
            // The same place on both.
            let i = y * 256 + x;
            let j = (y * 640 / 256 + 1) * 640 + x * 640 / 256 + 1;
            if la[i] == 0 || lb[j] == 0 {
                continue;
            }
            seen += 1;
            assert_eq!(a[0][i], b[0][j], "index at {x},{y}");
            for (k, slack) in [(1, 0.01), (2, 0.02), (3, 0.02), (4, 0.12)] {
                assert!((a[k][i] - b[k][j]).abs() < slack, "{k} at {x},{y}");
            }
            for c in 0..3 {
                assert!((ca[i][c] - cb[j][c]).abs() < 1e-6);
            }
        }
    }
    assert!(seen > 500);
}

/// Patterns at the size of the tile move by whole texels, so nothing gets softer; small
/// pieces average what they shrink.
#[test]
fn patterns_stay_sharp_or_clean() {
    let source = "dots=random(floor(u()*64),floor(v()*64),3); fine=smoothstep(wave(32,32),.5,.5)
        r=flood_fill(rounded_box(.5,.5,.6,.6,0)|histogram_scan(0,0)|invert())
        t=region_map(r,dots,fit=tile,random_shift=1,seed=5)
        many=flood_fill(cells(3,40,40,.4)|histogram_scan(.2,0))
        clean=region_map(many,fine,resample=area); rough=region_map(many,fine)
        two=region_map(many,.25,1,pick=region_value(many,x)*2-.5)
        dim=region_map(many,1,vary=.5,seed=1)";
    let names = ["dots", "t", "many", "clean", "rough", "two", "dim"];
    let mut s = Session::default();
    let run = run(&mut s, source, &names, 64, 64);
    let all: Vec<_> = run.get("dots").unwrap().pixels().iter().copied().collect();
    let inside = run.get("t").unwrap().pixels();
    assert!(inside.iter().filter(|x| **x != 0.).all(|x| all.contains(x)));
    assert!(inside.iter().filter(|x| **x != 0.).count() > 1000);

    let labels = run.region("many").unwrap().labels().to_vec();
    let on = |name: &str| -> Vec<f32> {
        let pixels = run.get(name).unwrap().pixels();
        let kept = labels.iter().zip(pixels.iter()).filter(|(l, _)| **l != 0);
        kept.map(|(_, x)| *x).collect()
    };
    let spread = |v: &[f32]| {
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        (
            mean,
            v.iter().map(|x| (x - mean).abs()).sum::<f32>() / v.len() as f32,
        )
    };
    let (clean, rough) = (spread(&on("clean")), spread(&on("rough")));
    assert!(
        (clean.0 - 0.5).abs() < 0.03 && clean.1 < 0.5 * rough.1,
        "{clean:?} {rough:?}"
    );
    let two = run.get("two").unwrap().pixels();
    for (i, x) in two.iter().enumerate().filter(|(i, _)| labels[*i] != 0) {
        let u = (i % 64) as f32 / 64.;
        let want = match u {
            0.05..0.4 => 0.25,
            0.6..0.95 => 1.,
            _ => *x,
        };
        assert_eq!(*x, want);
    }
    let dim = on("dim");
    assert!(dim.iter().all(|x| (0.5..=1.).contains(x)));
    assert!(dim.iter().any(|x| *x < 0.6) && dim.iter().any(|x| *x > 0.9));
}
