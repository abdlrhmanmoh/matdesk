use matdesk::{Session, linear_to_srgb, srgb_to_linear};
use std::{fs, io::Cursor, process::Command};
fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 1e-5, "{a} vs {b}")
}
#[test]
fn linear_colors_and_type_checks() {
    close(srgb_to_linear(0.5), 0.214041);
    close(linear_to_srgb(0.003), 0.03876);
    for i in 0..=255 {
        let x = i as f32 / 255.;
        close(linear_to_srgb(srgb_to_linear(x)), x)
    }
    let mut s = Session::default();
    s.apply("a=rgb(1,0,0); b=rgb(0,0,1); c=gradient_map(.25,a,b); d=c | blend(b,.5); e=d")
        .unwrap();
    let run = s.evaluate(&["e"], 1, 1).unwrap();
    assert_eq!(run.color("e").unwrap().pixels(), &[[0.375, 0., 0.625]]);
    assert!(run.get("e").is_none());
    for x in [
        "a+1",
        "blend(a,1,.2)",
        "gradient_map(.5,a,0)",
        "normal(a,1)",
        "ao(0,-1)",
        "curvature(a,1)",
        "blend(normal(1,1),a,0)",
    ] {
        assert!(s.apply(&format!("bad={x}")).is_err(), "{x}")
    }
    assert_eq!(s.evaluate(&["e"], 1, 1).unwrap().evaluated_count(), 0);
}
#[test]
fn flat_and_ramp() {
    let mut s = Session::default();
    s.apply("h=.3;n=normal(h,1);a=ao(h,1);c=curvature(h,1);r=gradient()|normal(1)")
        .unwrap();
    let run = s.evaluate(&["n", "a", "c", "r"], 8, 3).unwrap();
    assert_eq!(run.normal("n").unwrap().pixels(), &[[0., 0., 1.]; 24]);
    assert_eq!(run.get("a").unwrap().pixels(), &[1.; 24]);
    assert_eq!(run.get("c").unwrap().pixels(), &[0.5; 24]);
    let [x, y, z] = run.normal("r").unwrap().pixels()[1];
    close(x, -std::f32::consts::FRAC_1_SQRT_2);
    close(y, 0.);
    close(z, -x);
}
#[test]
fn wrapped_stencils_match_tiled_interior() {
    let mut s = Session::default();
    s.apply("h=noise(4,6,5);n=normal(h,.1);a=ao(h,.1);c=curvature(h,.001)")
        .unwrap();
    let run = s.evaluate(&["n", "a", "c"], 17, 13).unwrap();
    let h = run.get("h").unwrap().pixels();
    let tile: Vec<_> = (0..39)
        .flat_map(|y| (0..51).map(move |x| h[y % 13 * 17 + x % 17]))
        .collect();
    for (i, &v) in h.iter().enumerate() {
        let p = (13 + i / 17) * 51 + 17 + i % 17;
        let [l, r, u, d] = [p - 1, p + 1, p - 51, p + 51].map(|j| tile[j]);
        let [x, y, z] = run.normal("n").unwrap().pixels()[i];
        close(x / z, (l - r) * 0.85);
        close(y / z, (d - u) * 0.65);
        close(x * x + y * y + z * z, 1.);

        close(
            run.get("c").unwrap().pixels()[i],
            (0.5 + 0.001 * ((2. * v - l - r) * 289. + (2. * v - u - d) * 169.)).clamp(0., 1.),
        );
        let occ = |(q, k): (f32, f32)| {
            let t = ((q - v) * k).max(0.);
            t / (1. + t * t).sqrt()
        };
        close(
            run.get("a").unwrap().pixels()[i],
            1. - [(l, 1.7), (r, 1.7), (u, 1.3), (d, 1.3)]
                .into_iter()
                .map(occ)
                .sum::<f32>()
                / 4.,
        );
    }
}
#[test]
fn relief_matches_two_physical_tiles_side_by_side() {
    let mut s = Session::default();
    // Split the X coordinate into two exact repeats without resampling.
    s.apply("h=fract(u()*2)*v(); a=ao(h,.02,aspect=2); c=curvature(h,.00003,aspect=2)")
        .unwrap();
    let wide = s.evaluate(&["a", "c"], 256, 128).unwrap();
    let [ao, curvature] = ["a", "c"].map(|key| wide.get(key).unwrap().pixels().to_vec());
    s.apply("h=u()*v(); a=ao(h,.02); c=curvature(h,.00003)")
        .unwrap();
    let square = s.evaluate(&["a", "c"], 128, 128).unwrap();
    for (key, wide) in [("a", ao), ("c", curvature)] {
        let tile = square.get(key).unwrap().pixels();
        for (i, value) in wide.into_iter().enumerate() {
            close(value, tile[i / 256 * 128 + i % 128]);
        }
    }
    for invalid in ["a=ao(h,1,0)", "c=curvature(h,1,-1)"] {
        assert!(s.apply(invalid).is_err());
    }
    s.apply("a=ao(h,.02,aspect=.00001); c=curvature(h,.00003,aspect=.00001)")
        .unwrap();
    s.evaluate(&["a", "c"], 1, 7).unwrap();
}
#[test]
fn palette_edit_is_selective() {
    let mut s = Session::default();
    s.apply(include_str!("../examples/cobblestone.matdesk"))
        .unwrap();
    let maps = ["base_color", "normal", "ao", "roughness", "metallic"];
    assert!(
        s.evaluate(&["normal"], 64, 40)
            .unwrap()
            .color("base_color")
            .is_none()
    );
    s.evaluate(&maps, 64, 40).unwrap();
    s.apply("basalt=rgb(.2,.15,.1)").unwrap();
    let run = s.evaluate(&maps, 64, 40).unwrap();
    assert_eq!(run.evaluated(), &["basalt", "base_color"]);
    assert!(run.hits() > 10);
    assert_eq!(s.evaluate(&maps, 64, 40).unwrap().evaluated_count(), 0);
    assert_eq!(s.evaluate(&maps, 40, 64).unwrap().hits(), 0);
}
#[test]
fn preview_responds_to_material_maps() {
    let sample = |n, a, r, m| matdesk::shade([0.4, 0.25, 0.1], n, a, r, m);
    let n = [-0.3313, 0.265, 0.90554];
    let lit = sample(n, 1., 0.6, 0.);
    assert_eq!(sample(n, 0., 0.6, 0.), [0.; 3]);
    assert_ne!(lit, sample(n, 1., 0.6, 1.));
    assert_ne!(lit, sample(n, 1., 0.9, 0.));
    assert_ne!(lit, sample([0., 0., 1.], 1., 0.6, 0.));
}

#[test]
fn cli_encodings() {
    let dir = std::env::temp_dir().join(format!("matdesk-pbr-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("test.matdesk");
    fs::write(
        &file,
        "height=.5;normal=normal(height,1);base_color=rgb(.5,0,1);ao=1;roughness=.5;metallic=0",
    )
    .unwrap();
    for (target, out) in [("--pbr", dir.clone()), ("height", dir.join("gray.png"))] {
        assert!(
            Command::new(env!("CARGO_BIN_EXE_matdesk"))
                .arg(&file)
                .args([target, "7", "5"])
                .arg(out)
                .status()
                .unwrap()
                .success()
        )
    }
    for (name, expected) in [
        ("height", &[128, 0][..]),
        ("base_color", &[188, 0, 255]),
        ("normal", &[128, 128, 255]),
        ("metallic", &[0]),
        ("ao", &[255]),
        ("roughness", &[128]),
        ("gray", &[128]),
        ("preview", &[]),
    ] {
        let data = fs::read(dir.join(format!("{name}.png"))).unwrap();
        let mut reader = png::Decoder::new(Cursor::new(data)).read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!((info.width, info.height), (7, 5));
        assert_eq!(info.bit_depth == png::BitDepth::Sixteen, name == "height");
        assert_eq!(
            info.color_type == png::ColorType::Rgb,
            matches!(name, "base_color" | "normal" | "preview")
        );
        if !expected.is_empty() {
            assert_eq!(buf, expected.repeat(35));
        }
    }
    fs::remove_dir_all(dir).unwrap();
}
