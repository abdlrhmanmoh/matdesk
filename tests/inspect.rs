use std::{fs, process::Command};
#[test]
fn view_cli() {
    let path = std::env::temp_dir().join(format!("matdesk-view-{}.png", std::process::id()));
    let run = |view: &str, extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_matdesk"))
            .args(["examples/cobblestone.matdesk", "--view", view, "48"])
            .arg(&path)
            .args(extra)
            .output()
            .unwrap()
    };
    for (name, extra, side) in [("plane", &["0", "-45", "1"][..], 48), ("quad", &[][..], 96)] {
        let output = run(name, extra);
        assert!(
            output.status.success(),
            "{:?}",
            String::from_utf8_lossy(&output.stderr)
        );
        let reader = png::Decoder::new(std::io::Cursor::new(fs::read(&path).unwrap()))
            .read_info()
            .unwrap();
        assert_eq!(reader.info().size(), (side, side));
        assert_eq!(reader.info().color_type, png::ColorType::Rgb);
        fs::remove_file(&path).unwrap();
    }
    for (name, extra) in [
        ("unknown", &[][..]),
        ("flat", &["0", "0", "1"][..]),
        ("quad", &["1", "2", "3"][..]),
        ("sphere", &["0", "NaN", "1"][..]),
    ] {
        assert!(!run(name, extra).status.success());
        assert!(!path.exists());
    }
}

#[test]
fn flat_is_the_whole_tile_in_its_real_proportions() {
    let dir = std::env::temp_dir().join(format!("matdesk-flat-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let (graph, png) = (dir.join("g.matdesk"), dir.join("flat.png"));
    let text = |surface: &str| {
        format!(
            "graph G()\n{surface}\nout height=u()*0\nout normal=normal(height,0)\nout ao=1\n\
             out roughness=1\nout metallic=0\nout base_color=rgb_channels(u(),v(),0)"
        )
    };
    let run = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_matdesk"));
        command.arg(&graph).args(["--view", "flat"]);
        for arg in args {
            match *arg {
                "PNG" => command.arg(&png),
                arg => command.arg(arg),
            };
        }
        command.output().unwrap().status.success()
    };
    let read = || {
        let bytes = fs::read(&png).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        (reader.info().size(), pixels)
    };
    fs::write(&graph, text("surface(width=.3,height=.2,depth=.001)")).unwrap();
    assert!(run(&["96", "PNG"]));
    let ((w, h), pixels) = read();
    assert_eq!((w, h), (96, 64));
    // No background: red grows to the right and green downward, up to the last pixel.
    let at = |x: u32, y: u32| &pixels[3 * (y * w + x) as usize..][..2];
    assert!(at(0, 32)[0] + 40 < at(48, 32)[0] && at(48, 32)[0] + 40 < at(95, 32)[0]);
    assert!(at(48, 0)[1] + 40 < at(48, 32)[1] && at(48, 32)[1] + 40 < at(48, 63)[1]);
    assert!(run(&["40", "50", "PNG"]));
    assert_eq!(read().0, (40, 50));
    fs::write(&graph, text("")).unwrap();
    assert!(run(&["48", "PNG"]));
    assert_eq!(read().0, (48, 48));
    for bad in [
        &["0", "PNG"][..],
        &["9000", "PNG"],
        &["48", "PNG", "0", "0", "1"],
    ] {
        assert!(!run(bad), "{bad:?}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn light_from_behind_shines_through_glass_only() {
    use matdesk::{
        Light,
        inspect::{Material, View},
    };
    let picture = |clear: f32, light: Light| {
        let mut s = matdesk::Session::default();
        s.apply(&format!(
            "height=.5; normal=normal(height,.1); ao=1; base_color=rgb(.05,.1,.5)
            roughness=.1; metallic=0; transmission={clear}"
        ))
        .unwrap();
        let run = s
            .evaluate(
                &[
                    "height",
                    "normal",
                    "ao",
                    "base_color",
                    "roughness",
                    "metallic",
                    "transmission",
                ],
                32,
                32,
            )
            .unwrap();
        let flat = matdesk::export::Material::new(&run)
            .unwrap()
            .with_light(light)
            .preview();
        let ball = Material::new(&run)
            .unwrap()
            .with_light(light)
            .render(View::Sphere, 48, View::Sphere.camera())
            .unwrap();
        let middle = 3 * (24 * 48 + 24) + 2;
        [flat.bytes[3 * (16 * 32 + 16) + 2], ball[middle]]
    };
    let (front, behind) = (picture(1., Light::Front), picture(1., Light::Behind));
    assert!(
        front.iter().zip(&behind).all(|(f, b)| *b > f + 30),
        "{front:?} {behind:?}"
    );
    let (front, behind) = (picture(0., Light::Front), picture(0., Light::Behind));
    assert!(
        front.iter().zip(&behind).all(|(f, b)| *f > b + 30),
        "{front:?} {behind:?}"
    );
}
