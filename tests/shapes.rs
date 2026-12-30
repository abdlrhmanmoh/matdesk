//! `shape` and `cube`: outlines, tops, faces and their use as stamps.
use matdesk::Session;

fn gray(call: &str, w: u32, h: u32) -> Vec<f64> {
    let mut s = Session::default();
    s.apply(&format!("x={call}"))
        .unwrap_or_else(|e| panic!("{call}: {e}"));
    let run = s.evaluate(&["x"], w, h).unwrap();
    let pixels = run.get("x").unwrap().pixels();
    pixels.iter().map(|&x| f64::from(x)).collect()
}
fn mean(call: &str) -> f64 {
    let x = gray(call, 200, 200);
    x.iter().sum::<f64>() / x.len() as f64
}

/// Coverage is averaged on the edge, so areas and volumes come out right.
#[test]
fn areas_and_volumes_match_geometry() {
    let pi = std::f64::consts::PI;
    let r = 0.4_f64;
    let gon = |n: f64| n / 2. * r * r * (2. * pi / n).sin();
    let star = |n: f64, k: f64| n * r * r * k * (pi / n).sin();
    for (call, want) in [
        ("disc,.8", pi * r * r),
        ("square,.8", 0.64),
        ("square,.8,width=.5,degrees=30", 0.32),
        ("polygon,.8", gon(6.)),
        ("polygon,.8,sides=3,degrees=17", gon(3.)),
        ("star,.8,inner=.4", star(5., 0.4)),
        ("star,.8,sides=9,inner=.8", star(9., 0.8)),
        ("cross,.8,inner=.25", 0.64 * (0.5 - 0.0625)),
        ("capsule,.8,inner=.5", 0.4 * 0.4 + pi * 0.04),
        ("disc,.8,hollow=.5", pi * r * r * 0.75),
        // A ball of height 1, a cone, a pyramid, a paraboloid.
        ("disc,.8,dome", pi * r * r * 2. / 3.),
        ("disc,.8,slope", pi * r * r / 3.),
        ("square,.8,slope", 0.64 / 3.),
        ("disc,.8,parabola", pi * r * r / 2.),
        ("square,.8,wedge", 0.32),
        // A turned shape over the corner is still whole.
        ("star,.8,x=.03,y=.98,degrees=77,inner=.4", star(5., 0.4)),
        ("square,1.2", 1.),
        ("polygon,.8,output=mask,top=slope", gon(6.)),
    ] {
        let got = mean(&format!("shape({call})"));
        assert!((got - want).abs() < 3e-4, "{call}: {got} for {want}");
    }
}

#[test]
fn tops_rise_from_the_edge_to_the_middle() {
    for kind in [
        "disc", "square", "capsule", "polygon", "star", "cross", "crescent", "drop",
    ] {
        let mask = gray(&format!("shape({kind},output=mask)"), 101, 101);
        for top in ["slope", "dome", "parabola", "bell"] {
            let x = gray(&format!("shape({kind},top={top})"), 101, 101);
            let peak = x.iter().copied().fold(0., f64::max);
            assert!(peak > 0.96 && peak <= 1., "{kind} {top}: {peak}");
            assert!(x.iter().zip(&mask).all(|(x, m)| *x <= m + 1e-6 && *x >= 0.));
        }
        // Soft edges stay inside and leave the middle white.
        let soft = gray(&format!("shape({kind},soft=.5)"), 101, 101);
        assert!(soft.iter().zip(&mask).all(|(x, m)| *x <= m + 1e-6));
        assert!(soft.iter().any(|x| *x > 0.99));
        assert!(
            gray(&format!("shape({kind},hollow=.5)"), 101, 101)[50 * 101 + 50] == 0.
                || kind == "crescent"
                || kind == "drop"
        );
    }
    // A star points up, and a quarter turn moves its tip to the right.
    let up = gray("shape(star)", 100, 100);
    let right = gray("shape(star,degrees=90)", 100, 100);
    assert!(up[7 * 100 + 50] > 0.9 && up[92 * 100 + 50] == 0.);
    for y in 0..100 {
        for x in 0..100 {
            assert!((up[y * 100 + x] - right[x * 100 + 99 - y]).abs() < 1e-6);
        }
    }
}

#[test]
fn a_cube_shows_its_faces_in_true_proportion() {
    let half = 0.5 / 3_f64.sqrt();
    for (degrees, tilt) in [
        (45_f64, 35_f64),
        (20., 60.),
        (73., 10.),
        (45., -35.),
        (110., 35.),
    ] {
        let face = gray(&format!("cube({degrees},{tilt},output=face)"), 400, 400);
        let share = |id: f64| {
            face.iter().filter(|x| (**x * 3. - id).abs() < 1e-3).count() as f64 / 160_000.
        };
        let (ts, tc) = tilt.to_radians().sin_cos();
        let turn = degrees.rem_euclid(90.).to_radians();
        let side = 4. * half * half;
        for (id, want) in [(1., ts.abs()), (2., tc * turn.sin()), (3., tc * turn.cos())] {
            assert!(
                (share(id) - side * want).abs() < 0.002,
                "{degrees} {tilt} face {id}"
            );
        }
        // The outline averages its edge.
        let mask = gray(&format!("cube({degrees},{tilt},output=mask)"), 200, 200);
        let whole = side * (ts.abs() + tc * (turn.sin() + turn.cos()));
        assert!((mask.iter().sum::<f64>() / 40_000. - whole).abs() < 2e-4);
    }
    assert_eq!(gray("cube(20,35)", 64, 64), gray("cube(110,35)", 64, 64));
}

#[test]
fn faces_have_shades_ramps_and_places() {
    let at = |call: &str, u: f64, v: f64| {
        gray(call, 200, 200)[(v * 200.) as usize * 200 + (u * 200.) as usize]
    };
    let look = "45,35.264,top=.9,left=.2,right=.5";
    assert!((at(&format!("cube({look})"), 0.5, 0.3) - 0.9).abs() < 1e-6);
    assert!((at(&format!("cube({look})"), 0.35, 0.6) - 0.2).abs() < 1e-6);
    assert!((at(&format!("cube({look})"), 0.65, 0.6) - 0.5).abs() < 1e-6);
    let all = "cube(45,35.264,output=";
    // Upper and lower end of the front edge.
    assert!(
        at(&format!("{all}v)"), 0.49, 0.52) < 0.07 && at(&format!("{all}v)"), 0.49, 0.95) > 0.9
    );
    assert!(at(&format!("{all}u)"), 0.49, 0.7) > 0.95 && at(&format!("{all}u)"), 0.51, 0.7) < 0.05);
    let ramp = format!("cube({look},left_ramp=.6)");
    assert!(at(&ramp, 0.49, 0.52) < 0.25 && at(&ramp, 0.49, 0.95) > 0.74);
    assert!((at(&ramp, 0.65, 0.6) - 0.5).abs() < 1e-6);
    // The near corner is the highest point.
    let height = gray("cube(45,35.264,output=height)", 201, 201);
    let peak = height.iter().copied().fold(0., f64::max);
    assert!((height[100 * 201 + 100] - peak).abs() < 1e-6 && peak > 0.99);
    // A bevel mixes the shades and keeps the flats.
    let soft = format!("cube({look},bevel=.2)");
    let edge = at(&soft, 0.5, 0.7);
    assert!((0.3..0.4).contains(&edge), "{edge}");
    assert!((at(&soft, 0.35, 0.6) - 0.2).abs() < 1e-3);
    // Fully rounded, it is a ball as wide as an edge.
    let ball = mean("cube(20,50,bevel=1,output=mask)");
    let want = std::f64::consts::PI * (0.5 / 3_f64.sqrt()).powi(2);
    assert!((ball - want).abs() < 2e-3, "{ball} {want}");
}

#[test]
fn both_work_as_stamps_and_in_the_pattern_grid() {
    let mut s = Session::default();
    s.apply(
        "l=grid_layout(5,4); a=splatter(l,0,cube(),cube(output=mask),resample=area)
         g=@PatternGrid(pattern=shape(star,top=slope),mask=shape(star,output=mask),columns=6,rows=6,turn_random=360)
         n=region_value(stamp_regions(l,shape(polygon,.9)),index)",
    )
    .unwrap();
    let run = s.evaluate(&["a", "g.height", "n"], 240, 240).unwrap();
    let a = run.get("a").unwrap().pixels();
    // Every cell shows the same cube.
    for (y, x) in [(20, 24), (31, 10), (40, 30)] {
        assert!((a[y * 240 + x] - a[(y + 60) * 240 + x + 48]).abs() < 1e-5);
    }
    assert!(
        run.get("g.height")
            .unwrap()
            .pixels()
            .iter()
            .any(|x| *x > 0.9)
    );
    let n = run.get("n").unwrap().pixels();
    assert_eq!(n.iter().copied().fold(0., f32::max), 20.);
}

#[test]
fn wrong_settings_are_refused() {
    for call in [
        "shape(blob)",
        "shape(disc,0)",
        "shape(star,sides=2)",
        "shape(star,sides=65)",
        "shape(star,inner=0)",
        "shape(disc,hollow=1)",
        "shape(disc,soft=2)",
        "cube(tilt=91)",
        "cube(bevel=2)",
        "cube(output=side)",
    ] {
        assert!(
            Session::default().apply(&format!("x={call}")).is_err(),
            "{call}"
        );
    }
}
