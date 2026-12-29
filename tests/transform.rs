use std::f64::consts::TAU;
use strata::Session;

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
