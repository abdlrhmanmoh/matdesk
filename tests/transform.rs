use matdesk::{Error, Graph, Node, Session};
use std::f64::consts::TAU;

fn session(source: &str) -> Session {
    let mut s = Session::default();
    s.apply(source).unwrap();
    s
}
fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 1e-6, "{a} vs {b}");
}
fn close3(a: [f32; 3], b: [f32; 3]) {
    for j in 0..3 {
        assert!((a[j] - b[j]).abs() < 1e-6, "{a:?} vs {b:?}");
    }
}
fn fold(t: f64) -> f64 {
    let m = t.rem_euclid(2.);
    if m <= 1. { m } else { 2. - m }
}
fn center(w: usize, h: usize, i: usize) -> (f64, f64) {
    (
        ((i % w) as f64 + 0.5) / w as f64,
        ((i / w) as f64 + 0.5) / h as f64,
    )
}

#[test]
fn translate_rotate_scale_on_non_square() {
    let mut s = session(
        "g=gradient()
         n=noise(7,3,2)
         tshift=translate(n,.25,.25)
         tf=translate(n,.13,.07)
         r90=rotate(g,90)
         r180=rotate(g,180)
         r360=rotate(g,360)
         rc=rotate(n,90,.25,.75)
         s2=scale(g,2,2)
         st=scale(g,2,1)
         sn=scale(n,2,1,.25,.75)
         sneg=scale(g,-1,1)
         m=mirror(g)
         c=gradient_stops(g,0,rgb(1,0,0),1,rgb(0,1,0))
         tc=translate(c,.125,.25)
         cr90=rotate(c,90)
         t2=transform2d(g,.25,0,90,2,1)
         t2c=g |> scale(2,1) |> rotate(90) |> translate(.25,0)
         swap=transform2d(n,.125,.25,0,1,1)
         idg=transform2d(g,0,0,0,1,1)
         idc=transform2d(c,0,0,0,1,1)",
    );
    let (w, h) = (8usize, 4usize);
    let targets = [
        "g", "n", "tshift", "tf", "r90", "r180", "r360", "rc", "s2", "st", "sn", "sneg", "m", "c",
        "tc", "cr90", "t2", "t2c", "swap", "idg", "idc",
    ];
    let run = s.evaluate(&targets, w as u32, h as u32).unwrap();
    let n = run.get("n").unwrap();
    let tshift = run.get("tshift").unwrap();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let expected = n.pixels()[((y + h - 1) % h) * w + (x + w - 2) % w];
            assert_eq!(tshift.pixels()[i], expected);
            let (u, v) = center(w, h, i);
            close(
                run.get("tf").unwrap().pixels()[i],
                n.sample(u - 0.13, v - 0.07).unwrap(),
            );
            close(run.get("r90").unwrap().pixels()[i], v as f32);
            close(run.get("r180").unwrap().pixels()[i], (1. - u) as f32);
            close(
                run.get("r360").unwrap().pixels()[i],
                run.get("g").unwrap().pixels()[i],
            );
            close(
                run.get("rc").unwrap().pixels()[i],
                n.sample(0.25 + (v - 0.75), 0.75 - (u - 0.25)).unwrap(),
            );
            close(run.get("s2").unwrap().pixels()[i], (0.25 + 0.5 * u) as f32);
            close(
                run.get("sn").unwrap().pixels()[i],
                n.sample(0.25 + (u - 0.25) / 2., 0.75 + (v - 0.75)).unwrap(),
            );
            close(run.get("sneg").unwrap().pixels()[i], (1. - u) as f32);
            close(
                run.get("sneg").unwrap().pixels()[i],
                run.get("m").unwrap().pixels()[i],
            );
            close(
                run.get("st").unwrap().pixels()[i],
                run.get("s2").unwrap().pixels()[i],
            );
            // diff of translation as exact texel shift
            let color = run.color("c").unwrap().pixels();
            let tc = run.color("tc").unwrap().pixels();
            assert_eq!(tc[i], color[((y + h - 1) % h) * w + (x + w - 1) % w]);
            let red = 1. - v as f32;
            let green = v as f32;
            close3(run.color("cr90").unwrap().pixels()[i], [red, green, 0.]);
            let t2_expected = 0.25 + 0.5 * v;
            close(run.get("t2").unwrap().pixels()[i], t2_expected as f32);
            close(
                run.get("t2").unwrap().pixels()[i],
                run.get("t2c").unwrap().pixels()[i],
            );
            let swap_expected = n.pixels()[((y + h - 1) % h) * w + (x + w - 1) % w];
            close(run.get("swap").unwrap().pixels()[i], swap_expected);
            close(
                run.get("idg").unwrap().pixels()[i],
                run.get("g").unwrap().pixels()[i],
            );
            close3(
                run.color("idc").unwrap().pixels()[i],
                run.color("c").unwrap().pixels()[i],
            );
        }
    }
    assert!(run.color("idc").is_some());
    assert!(run.get("idc").is_none());
    // The custom-center rotation maps to the same formula used by the kernel.
    for (x, y) in [(0, 0), (3, 1), (7, 3)] {
        let i = y * w + x;
        let (u, v) = center(w, h, i);
        let (dx, dy) = (u - 0.25, v - 0.75);
        let expected = n.sample(0.25 + dy, 0.75 - dx).unwrap();
        close(run.get("rc").unwrap().pixels()[i], expected);
    }
}

#[test]
fn mirror_symmetry_skew_tile_and_crop_non_square() {
    let mut s = session(
        "g=gradient()
         n=noise(11,4,3)
         m0=mirror(n)
         m1=mirror(n,1)
         m2=mirror(n,2)
         mg=mirror(g)
         sym=symmetry(n,2,2)
         sym1=symmetry(n,1,1)
         symg=symmetry(g,2,1)
         sk0=skew(n,.3,0)
         sk1=skew(n,.3,1)
         tileg=tile(g,2,1)
         tilen=tile(n,3,2,.25,-.125)
         tid=tile(g,1,1)
         cropn=crop(n,.25,.125,.5,.5)
         cropg=crop(g,.25,0,.5,1)
         cropid=crop(g,0,0,1,1)
         c=gradient_stops(g,0,rgb(1,0,0),1,rgb(0,1,0))
         cm=mirror(c,2)
         cropc=crop(c,.25,0,.5,1)",
    );
    let (w, h) = (8usize, 4usize);
    let targets = [
        "n", "m0", "m1", "m2", "mg", "sym", "sym1", "symg", "sk0", "sk1", "tileg", "tilen", "tid",
        "cropn", "cropg", "cropid", "c", "cm", "cropc",
    ];
    let run = s.evaluate(&targets, w as u32, h as u32).unwrap();
    let n = run.get("n").unwrap();
    let g = run.get("g").unwrap();
    let c = run.color("c").unwrap();
    let symg_expected = [0.125, 0.375, 0.625, 0.875, 0.875, 0.625, 0.375, 0.125];
    let tileg_expected = [0.125, 0.375, 0.625, 0.875, 0.125, 0.375, 0.625, 0.875];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let (u, v) = center(w, h, i);
            let flip_x = n.pixels()[y * w + (w - 1 - x)];
            let flip_y = n.pixels()[((h - 1 - y) * w) + x];
            let flip_both = n.pixels()[((h - 1 - y) * w) + (w - 1 - x)];
            assert_eq!(run.get("m0").unwrap().pixels()[i], flip_x);
            assert_eq!(run.get("m1").unwrap().pixels()[i], flip_y);
            assert_eq!(run.get("m2").unwrap().pixels()[i], flip_both);
            close(run.get("mg").unwrap().pixels()[i], (1. - u) as f32);
            close(
                run.get("sym").unwrap().pixels()[i],
                n.sample(fold(u * 2.), fold(v * 2.)).unwrap(),
            );
            close(run.get("sym1").unwrap().pixels()[i], n.pixels()[i]);
            close(run.get("symg").unwrap().pixels()[i], symg_expected[x]);
            close(run.get("tileg").unwrap().pixels()[i], tileg_expected[x]);
            close(run.get("tid").unwrap().pixels()[i], g.pixels()[i]);
            close(run.get("cropid").unwrap().pixels()[i], g.pixels()[i]);
            close(
                run.get("sk0").unwrap().pixels()[i],
                n.sample(u - 0.3 * (v - 0.5), v).unwrap(),
            );
            close(
                run.get("sk1").unwrap().pixels()[i],
                n.sample(u, v - 0.3 * (u - 0.5)).unwrap(),
            );
            close(
                run.get("tilen").unwrap().pixels()[i],
                n.sample(u * 3. + 0.25, v * 2. - 0.125).unwrap(),
            );
            close(
                run.get("cropn").unwrap().pixels()[i],
                n.sample(0.25 + u * 0.5, 0.125 + v * 0.5).unwrap(),
            );
            close(
                run.get("cropg").unwrap().pixels()[i],
                (0.25 + u * 0.5) as f32,
            );
            close3(
                run.color("cm").unwrap().pixels()[i],
                c.pixels()[((h - 1 - y) * w) + (w - 1 - x)],
            );
            close3(
                run.color("cropc").unwrap().pixels()[i],
                c.sample(0.25 + u * 0.5, v).unwrap(),
            );
        }
    }
}

#[test]
fn polar_cartesian_and_color_sampling() {
    let mut s = session(
        "n=noise(23,5,3)
         g=gradient()
         p=polar(n)
         c=cartesian(n)
         pc=polar(n,.25,.75)
         cc=cartesian(n,.25,.75)
         pg=polar(g)
         col=gradient_stops(g,0,rgb(1,0,0),1,rgb(0,1,0))
         cpol=polar(col)
         ccart=cartesian(col)",
    );
    let (w, h) = (9usize, 5usize);
    let run = s
        .evaluate(
            &["n", "g", "p", "c", "pc", "cc", "pg", "col", "cpol", "ccart"],
            w as u32,
            h as u32,
        )
        .unwrap();
    let n = run.get("n").unwrap();
    let g = run.get("g").unwrap();
    let col = run.color("col").unwrap();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let (u, v) = center(w, h, i);
            let polar =
                |cx: f64, cy: f64| ((v - cy).atan2(u - cx) / TAU, 2. * (u - cx).hypot(v - cy));
            let cartesian = |cx: f64, cy: f64| {
                (
                    cx + (v * 0.5) * (TAU * u).cos(),
                    cy + (v * 0.5) * (TAU * u).sin(),
                )
            };
            let (au, av) = polar(0.5, 0.5);
            close(run.get("p").unwrap().pixels()[i], n.sample(au, av).unwrap());
            close(
                run.get("pg").unwrap().pixels()[i],
                g.sample(au, av).unwrap(),
            );
            let (bu, bv) = cartesian(0.5, 0.5);
            close(run.get("c").unwrap().pixels()[i], n.sample(bu, bv).unwrap());
            let (cu, cv) = polar(0.25, 0.75);
            close(
                run.get("pc").unwrap().pixels()[i],
                n.sample(cu, cv).unwrap(),
            );
            let (du, dv) = cartesian(0.25, 0.75);
            close(
                run.get("cc").unwrap().pixels()[i],
                n.sample(du, dv).unwrap(),
            );
            close3(
                run.color("cpol").unwrap().pixels()[i],
                col.sample(au, av).unwrap(),
            );
            close3(
                run.color("ccart").unwrap().pixels()[i],
                col.sample(bu, bv).unwrap(),
            );
        }
    }
    assert!(run.color("cpol").is_some());
    assert!(run.get("cpol").is_none());
}

/// Every transform with all optional arguments spelled out, ready for a trailing resample.
const FULL: [&str; 11] = [
    "transform2d(SRC,.13,.07,20,1.2,.9",
    "translate(SRC,.13,.07",
    "rotate(SRC,25,.5,.5",
    "scale(SRC,1.3,.7,.5,.5",
    "mirror(SRC,0",
    "symmetry(SRC,2,3",
    "skew(SRC,.3,0",
    "polar(SRC,.5,.5",
    "cartesian(SRC,.5,.5",
    "tile(SRC,2,3,0,0",
    "crop(SRC,.1,.2,.55,.65",
];
const SOURCES: &str = "n=noise(23,5,3); g=gradient();
    c=gradient_stops(n,0,rgb(1,0,0),.5,rgb(0,1,.2),1,rgb(0,.3,1));";

/// Independent Catmull-Rom reference: Keys' piecewise kernel, a = -0.5.
fn keys(x: f64) -> f64 {
    let x = x.abs();
    if x < 1. {
        1.5 * x.powi(3) - 2.5 * x.powi(2) + 1.
    } else if x < 2. {
        -0.5 * x.powi(3) + 2.5 * x.powi(2) - 4. * x + 2.
    } else {
        0.
    }
}
fn cubic(w: usize, h: usize, u: f64, v: f64, at: impl Fn(usize) -> f32) -> f32 {
    let (px, py) = (u * w as f64 - 0.5, v * h as f64 - 0.5);
    let (ix, iy) = (px.floor() as i64, py.floor() as i64);
    let mut sum = 0.;
    for y in iy - 1..=iy + 2 {
        for x in ix - 1..=ix + 2 {
            let i = y.rem_euclid(h as i64) as usize * w + x.rem_euclid(w as i64) as usize;
            sum += keys(px - x as f64) * keys(py - y as f64) * f64::from(at(i));
        }
    }
    sum as f32
}

#[test]
fn default_resample_is_explicit_bilinear() {
    for call in FULL {
        for src in ["n", "c"] {
            let call = call.replace("SRC", src);
            let mut s = session(&format!(
                "{SOURCES} a={call}); b={call},0); d={call},resample=0)"
            ));
            let run = s.evaluate(&["a", "b", "d"], 9, 5).unwrap();
            if src == "n" {
                assert_eq!(run.get("a"), run.get("b"), "{call}");
                assert_eq!(run.get("a"), run.get("d"), "{call}");
            } else {
                assert_eq!(run.color("a"), run.color("b"), "{call}");
                assert_eq!(run.color("a"), run.color("d"), "{call}");
            }
            // Same node, so writing the default out must not evict the cached field.
            s.apply(&format!("a={call},0)")).unwrap();
            assert_eq!(s.evaluate(&["a"], 9, 5).unwrap().evaluated_count(), 0);
        }
    }
}

#[test]
fn every_transform_honors_each_mode() {
    let (w, h) = (9u32, 5u32);
    for call in FULL {
        for src in ["n", "c"] {
            let call = call.replace("SRC", src);
            let mut s = session(&format!(
                "{SOURCES} near={call},1); cube={call},2); lin={call})"
            ));
            let run = s
                .evaluate(&["n", "c", "near", "cube", "lin"], w, h)
                .unwrap();
            // A flip lands on texel centers, where all filters agree up to rounding.
            let differs = !call.starts_with("mirror");
            if src == "n" {
                let source = run.get("n").unwrap().pixels().to_vec();
                let near = run.get("near").unwrap().pixels();
                assert!(near.iter().all(|p| source.contains(p)), "{call}");
                if differs {
                    assert_ne!(run.get("near"), run.get("lin"), "{call}");
                    assert_ne!(run.get("cube"), run.get("lin"), "{call}");
                }
            } else {
                let source = run.color("c").unwrap().pixels().to_vec();
                let near = run.color("near").unwrap().pixels();
                assert!(near.iter().all(|p| source.contains(p)), "{call}");
                if differs {
                    assert_ne!(run.color("near"), run.color("lin"), "{call}");
                    assert_ne!(run.color("cube"), run.color("lin"), "{call}");
                }
            }
        }
    }
}

#[test]
fn nearest_picks_exact_wrapped_texels() {
    // Non-power-of-two sizes expose ties split by floating-point rounding.
    for (w, h) in [(8usize, 4usize), (6, 10), (7, 3)] {
        let mut s = session(&format!(
            "{SOURCES} flip=mirror(n,2,1); flipc=mirror(c,2,1);
             shift=translate(n,{tx},{ty},1); shiftc=translate(c,{tx},{ty},1);
             t=tile(n,2,2,0,0,1); tc=tile(c,2,2,0,0,1);
             cr=crop(n,.5,.5,1,1,1); half=crop(c,0,0,.5,.5,1)",
            // Off-center by a quarter texel: right 2.25 texels and up .75, so (+2, -1).
            tx = 2.25 / w as f64,
            ty = -0.75 / h as f64,
        ));
        let names = [
            "n", "c", "flip", "flipc", "shift", "shiftc", "t", "tc", "cr", "half",
        ];
        let run = s.evaluate(&names, w as u32, h as u32).unwrap();
        let n = run.get("n").unwrap().pixels();
        let c = run.color("c").unwrap().pixels();
        let gray = |name: &str, i: usize| run.get(name).unwrap().pixels()[i];
        let color = |name: &str, i: usize| run.color(name).unwrap().pixels()[i];
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let flip = (h - 1 - y) * w + w - 1 - x;
                assert_eq!(gray("flip", i), n[flip]);
                assert_eq!(color("flipc", i), c[flip]);
                let shift = (y + 1) % h * w + (x + w - 2) % w;
                assert_eq!(gray("shift", i), n[shift]);
                assert_eq!(color("shiftc", i), c[shift]);
                // Doubling lands exactly between texels 2x and 2x+1: ties go right/down.
                let tile = (2 * y + 1) % h * w + (2 * x + 1) % w;
                assert_eq!(gray("t", i), n[tile], "{w}x{h} {x},{y}");
                assert_eq!(color("tc", i), c[tile]);
                // Odd sizes shift by half a texel, another tie.
                let crop = (y + h.div_ceil(2)) % h * w + (x + w.div_ceil(2)) % w;
                assert_eq!(gray("cr", i), n[crop], "{w}x{h} {x},{y}");
                assert_eq!(color("half", i), c[(2 * y + 1) / 4 * w + (2 * x + 1) / 4]);
            }
        }
    }
}

#[test]
fn bicubic_matches_catmull_rom_across_seams() {
    let (w, h) = (8usize, 5usize);
    let mut s = session(&format!(
        "{SOURCES} step=smoothstep(g,.5,.5);
         id=translate(n,0,0,2); idc=translate(c,0,0,2);
         half=translate(g,.0625,0,2); over=translate(step,.0625,0,2);
         m=translate(n,.4,.7,2); mc=translate(c,.4,.7,2); lin=translate(n,.4,.7)"
    ));
    let names = ["n", "c", "id", "idc", "half", "over", "m", "mc", "lin"];
    let run = s.evaluate(&names, w as u32, h as u32).unwrap();
    let n = run.get("n").unwrap().pixels();
    let c = run.color("c").unwrap().pixels();
    // Half-texel weights are (-1, 9, 9, -1)/16. Ramp texels are (2i+1)/16, resetting at the
    // edge. Column 0 straddles the seam: (-13 + 9*15 + 9*1 - 3)/256 = .5.
    let half = run.get("half").unwrap().pixels();
    close(half[0], 0.5);
    // Column 1 sees texels 7,0,1,2: (-15 + 9*1 + 9*3 - 5)/256.
    close(half[1], 0.0625);
    close(half[4], 0.5);
    // Beside a 0 -> 1 step, the same weights undershoot and overshoot; nothing is clamped.
    let over = run.get("over").unwrap().pixels();
    close(over[3], -0.0625);
    close(over[4], 0.5);
    close(over[5], 1.0625);
    let (tx, ty) = (f64::from(0.4f32), f64::from(0.7f32));
    for i in 0..w * h {
        close(run.get("id").unwrap().pixels()[i], n[i]);
        close3(run.color("idc").unwrap().pixels()[i], c[i]);
        let (u, v) = center(w, h, i);
        close(
            run.get("m").unwrap().pixels()[i],
            cubic(w, h, u - tx, v - ty, |i| n[i]),
        );
        close3(
            run.color("mc").unwrap().pixels()[i],
            std::array::from_fn(|j| cubic(w, h, u - tx, v - ty, |i| c[i][j])),
        );
    }
    assert_ne!(run.get("m"), run.get("lin"));
}

#[test]
fn single_texel_axes_wrap_in_every_mode() {
    for (w, h) in [(1, 1), (1, 5), (5, 1), (2, 3)] {
        for mode in 0..=2 {
            let mut s = session(&format!("k=.375; r=rotate(k,33,.2,.9,{mode})"));
            let run = s.evaluate(&["r"], w, h).unwrap();
            assert!(
                run.get("r")
                    .unwrap()
                    .pixels()
                    .iter()
                    .all(|p| (p - 0.375).abs() < 1e-6)
            );
        }
    }
}

#[test]
fn resample_validation_and_cache_invalidation() {
    for call in FULL {
        let call = call.replace("SRC", "n");
        let mut s = session(&format!(
            "{SOURCES} x={call},1); out=invert(x); other=invert(n)"
        ));
        let targets = ["out", "other"];
        s.evaluate(&targets, 7, 4).unwrap();
        assert_eq!(
            s.apply(&format!("x={call},3)")).unwrap_err().root(),
            &Error::InvalidParameter("resample must be 0..=2")
        );
        for bad in ["256", "-1", ".5", "n", "1,0", "mode=1"] {
            assert!(
                s.apply(&format!("x={call},{bad})")).is_err(),
                "{call},{bad}"
            );
        }
        assert_eq!(s.evaluate(&targets, 7, 4).unwrap().evaluated_count(), 0);
        // Each new mode recomputes; returning to the first one is an undo.
        for (mode, evaluated) in [(0, &["x", "out"][..]), (2, &["x", "out"]), (1, &[])] {
            s.apply(&format!("x={call},{mode})")).unwrap();
            let run = s.evaluate(&targets, 7, 4).unwrap();
            assert_eq!(run.evaluated(), evaluated, "{call},{mode}");
        }
    }
    assert_eq!(
        Graph::default().insert(
            "x",
            Node::Mirror {
                input: "g".into(),
                axis: 0,
                resample: 3
            }
        ),
        Err(Error::InvalidParameter("resample must be 0..=2"))
    );
}

#[test]
fn resample_labels_pipes_and_catalog() {
    let mut s = session(&format!(
        "{SOURCES} a=rotate(n,90,.5,.5,1); b=n |> rotate(degrees=90,cx=.5,cy=.5,resample=1);
         d=tile(n,2,2,0,0,1); e=n |> tile(2,2,0,0,1);
         f=polar(n,.5,.5,2); h=n | polar(cx=.5,cy=.5,resample=2)"
    ));
    let run = s.evaluate(&["a", "b", "d", "e", "f", "h"], 6, 4).unwrap();
    for (x, y) in [("a", "b"), ("d", "e"), ("f", "h")] {
        assert_eq!(run.get(x), run.get(y));
    }
    s.apply("z=rotate(n,90,resample=1)").unwrap();

    let transforms: Vec<_> = matdesk::catalog()
        .iter()
        .filter(|spec| spec.category == "transform")
        .collect();
    assert_eq!(transforms.len(), FULL.len());
    for spec in transforms {
        let last = spec.args.last().unwrap();
        assert_eq!((last.name, last.default), ("resample", Some("bilinear")));
    }
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_matdesk"))
        .args(["--nodes", "transform"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        text.matches("resample=bilinear) -> gray|color").count(),
        FULL.len()
    );
}

#[test]
fn example_resampling_study() {
    let mut s = Session::default();
    s.load("examples/transforms.matdesk").unwrap();
    let run = s.evaluate(&["pixelated", "sharpened"], 32, 24).unwrap();
    assert_ne!(run.get("pixelated"), run.get("sharpened"));
}
