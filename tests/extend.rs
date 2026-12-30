//! `extend` and the directional blur one way, by a map and in color.
use matdesk::Session;

const DISC: &str = "disc=1-smoothstep(circle(.3,.4,.1),-.004,.004)\n";

fn gray(source: &str, name: &str, w: u32, h: u32) -> Vec<f32> {
    let mut s = Session::default();
    s.apply(&format!("{DISC}{source}"))
        .unwrap_or_else(|e| panic!("{source}: {e}"));
    let run = s.evaluate(&[name], w, h).unwrap();
    run.get(name).unwrap().pixels().iter().copied().collect()
}
fn color(source: &str, name: &str, n: u32) -> Vec<[f32; 3]> {
    let mut s = Session::default();
    s.apply(&format!("{DISC}{source}")).unwrap();
    let run = s.evaluate(&[name], n, n).unwrap();
    run.color(name).unwrap().pixels().iter().copied().collect()
}

/// Distance from a segment, on the nearest copy of the tile.
fn capsule(p: [f64; 2], from: [f64; 2], along: [f64; 2]) -> f64 {
    let mut best = f64::MAX;
    for i in -2..=2 {
        for j in -2..=2 {
            let d = [p[0] + f64::from(i) - from[0], p[1] + f64::from(j) - from[1]];
            let length = along[0].hypot(along[1]);
            let t = ((d[0] * along[0] + d[1] * along[1]) / length.powi(2)).clamp(0., 1.);
            best = best.min((d[0] - t * along[0]).hypot(d[1] - t * along[1]));
        }
    }
    best
}

/// A disc becomes a capsule: the same sides, a round front at the exact length, at any
/// angle and across the edges, without steps.
#[test]
fn a_disc_becomes_a_capsule() {
    for (length, degrees) in [
        (0.35, 0.),
        (0.4137, 90.),
        (0.61, 200.),
        (0.9, 33.),
        (0.5, 285.),
    ] {
        let n = 256;
        let got = gray(&format!("x=extend(disc,{length},{degrees})"), "x", n, n);
        let (sin, cos) = f64::to_radians(degrees).sin_cos();
        let along = [length * cos, length * sin];
        for (i, x) in got.iter().enumerate() {
            let p = [i % n as usize, i / n as usize].map(|k| (k as f64 + 0.5) / f64::from(n));
            let d = (capsule(p, [0.3, 0.4], along) - 0.1) * f64::from(n);
            // Sides and front are where they belong. The edge itself is two texels wide.
            let want = if d < -2.2 { 1. } else { 0. };
            if d.abs() > 2.2 {
                assert_eq!(*x, want, "{length} at {degrees}: {p:?} {d}");
            }
        }
    }
}

#[test]
fn strength_fades_over_the_length() {
    // A bar as tall as the tile, so that each row is the same ramp behind its right side.
    let bar = "bar=smoothstep(u(),.25,.25)*(1-smoothstep(u(),.5,.5))\n";
    let n = 128;
    let row = |call: &str| gray(&format!("{bar}x={call}"), "x", n, n)[..n as usize].to_vec();
    let linear = row("extend(bar,.25,falloff=linear)");
    let smooth = row("extend(bar,.25,falloff=smooth)");
    let way = row("extend(bar,.25,output=distance)");
    let half = row("extend(bar*.5,.25,falloff=linear)");
    for x in 0..n as usize {
        let t = (x as f32 - 63.) / 32.;
        let (left, way_there) = match x {
            32..64 => (1., 0.),
            64..96 => (1. - t, t),
            _ => (0., 1.),
        };
        assert!((linear[x] - left).abs() < 1e-5, "{x}");
        assert!(
            (smooth[x] - left * left * (3. - 2. * left)).abs() < 1e-5,
            "{x}"
        );
        assert!(
            (way[x] - way_there).abs() < 1e-5,
            "{x} {} {way_there}",
            way[x]
        );
        assert!((half[x] - left / 2.).abs() < 1e-5, "{x}");
    }
}

#[test]
fn a_map_gives_each_part_its_length() {
    let bar = "bar=1-smoothstep(abs(v()-.1),.02,.02)\n";
    let n = 200;
    let got = gray(&format!("{bar}x=extend(bar,.5,90,map=u())"), "x", n, n);
    for x in 0..n as usize {
        let column = (30..190).filter(|y| got[y * n as usize + x] > 0.5).count();
        // From .12 down by half of u.
        let want = (0.12 + 0.5 * (x as f64 + 0.5) / 200.) * 200. - 30.;
        assert!(
            (column as f64 - want.max(0.)).abs() <= 1.,
            "{x}: {column} {want}"
        );
    }
}

#[test]
fn colors_and_shades_travel_with_the_shape() {
    let source = "paint=blend(srgb(255,0,0),srgb(0,0,255),smoothstep(v(),.4,.4))
        x=extend(paint,.4,mask=disc); low=extend(.25+0*u(),.4,mask=disc); way=extend(paint,.4,mask=disc,output=distance)";
    let n = 128;
    let x = color(source, "x", n);
    let at = |u: f64, v: f64| (v * 128.) as usize * 128 + (u * 128.) as usize;
    assert_eq!(x[at(0.6, 0.36)], [1., 0., 0.]);
    assert_eq!(x[at(0.6, 0.44)], [0., 0., 1.]);
    assert_eq!(x[at(0.9, 0.4)], [0.; 3]);
    // Dark things travel too, as long as the mask says that they are there.
    let low = gray(source, "low", n, n);
    assert_eq!((low[at(0.6, 0.36)], low[at(0.9, 0.36)]), (0.25, 0.));
    assert_eq!(gray(source, "way", n, n)[at(0.3, 0.4)], 0.);
}

#[test]
fn nothing_changes_without_length_and_wide_tiles_keep_the_angle() {
    let n = 64;
    let source = "x=extend(disc,0,40); y=extend(disc,0,40,smooth,map=.5); z=extend(.4,1,33)";
    let disc = gray(source, "disc", n, n);
    assert_eq!(gray(source, "x", n, n), disc);
    assert_eq!(gray(source, "y", n, n), disc);
    assert!(gray(source, "z", n, n).iter().all(|x| *x == 0.4));
    // Down right at 45 degrees moves as many texels across as down.
    let dot = "dot=1-smoothstep(max(abs(u()-.25)*2,abs(v()-.25)),.02,.02)\n";
    let x = gray(&format!("{dot}x=extend(dot,.5,45)"), "x", 256, 128);
    let filled = |x0: usize, y0: usize| x[y0 * 256 + x0] > 0.5;
    assert!((0..40).all(|k| filled(64 + k, 32 + k)) && !filled(64 + 60, 32 + 60));
}

#[test]
fn the_blur_goes_one_way_by_a_map_and_in_color() {
    let step = "edge=smoothstep(u(),.5,.5)*(1-smoothstep(u(),.75,.75))\n";
    let n = 128;
    let row = |call: &str| gray(&format!("{step}x={call}"), "x", n, n);
    let one = row("directional_blur(edge,.125,0,16,way=one)");
    let both = row("directional_blur(edge,.125,0,16)");
    assert!((60..64).all(|x| one[x] == 0. && both[x] > 0.));
    assert!((64..80).all(|x| (one[x] - (x as f32 - 63.) / 17.).abs() < 1e-5));
    assert!((96..112).all(|x| one[x] > 0.) && one[113] == 0.);
    // Rows where the map is 0 stay sharp.
    let mapped = row("directional_blur(edge,.125,0,16,way=one,map=smoothstep(v(),.5,.5))");
    assert_eq!(mapped[..128], row("edge*1")[..128]);
    assert_eq!(mapped[100 * 128..101 * 128], one[..128]);
    let full = row("directional_blur(edge,.125,30,16,map=1)");
    let plain = row("directional_blur(edge,.125,30,16)");
    assert!(full.iter().zip(&plain).all(|(a, b)| (a - b).abs() < 1e-6));
    // A color blurs like its channels.
    let red = color(
        &format!("{step}c=rgb_channels(edge,0,0); x=directional_blur(c,.125,30,16)"),
        "x",
        n,
    );
    assert!(
        red.iter()
            .zip(&plain)
            .all(|(a, b)| (a[0] - b).abs() < 1e-6 && a[1] == 0.)
    );
}

#[test]
fn wrong_settings_are_refused() {
    for call in [
        "extend(disc,3)",
        "extend(disc,.1,400)",
        "extend(disc,.1,map=rgb(1,1,1))",
        "extend(flood_fill(disc),.1,mask=rgb(1,1,1))",
        "directional_blur(disc,.1,0,mode=max,way=one)",
        "directional_blur(rgb(1,0,0),.1,0,mode=max)",
        "directional_blur(disc,.1,0,map=rgb(1,0,0))",
    ] {
        let mut s = Session::default();
        assert!(s.apply(&format!("{DISC}x={call}")).is_err(), "{call}");
    }
}
