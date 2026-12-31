//! Color and opacity as one picture, for graphs that are no material.
use matdesk::{
    Depth, Session,
    export::{Format, Ground, Sprite},
};
use std::{fs, process::Command};

const DOT: &str = "graph Dot()\nsurface(width=2,height=1,depth=1)\n\
    out base_color = srgb(200,100,50)\nout opacity = blend(0,.5,step)\nstep = smoothstep(u(),.5,.5)";

fn session(source: &str) -> Session {
    let mut session = Session::default();
    session.apply(source).unwrap();
    session
}

#[test]
fn straight_and_premultiplied_alpha() {
    let mut session = session(DOT);
    assert!(session.is_sprite());
    let run = session
        .evaluate_outputs(&["base_color", "opacity"], 4, 2)
        .unwrap();
    let sprite = Sprite::new(&run).unwrap();
    let image = sprite.image(false, Depth::Eight);
    assert_eq!((image.dimensions, image.format), ([4, 2], Format::Rgba8));
    // Color stays under what is not there, so that soft edges have no dark fringe.
    assert_eq!(image.bytes[..4], [200, 100, 50, 0]);
    assert_eq!(image.bytes[12..16], [200, 100, 50, 128]);
    let image = sprite.image(true, Depth::Eight);
    assert_eq!(image.bytes[..4], [0; 4]);
    assert_eq!(image.bytes[12..16], [100, 50, 25, 128]);
    assert_eq!(sprite.image(false, Depth::Sixteen).format, Format::Rgba16);
    // The values on screen are mixed, not the light.
    let white = sprite.over(Ground::White).bytes;
    assert_eq!(
        (&white[..3], &white[9..12]),
        (&[255; 3][..], &[228, 178, 153][..])
    );
    let ([solid, empty], borders) = sprite.cover();
    assert_eq!((solid, empty), (0., 0.5));
    assert_eq!(borders, ["top", "bottom", "right"]);
}

#[test]
fn a_sprite_is_not_judged_as_a_tile() {
    let ramp = "graph A()\nout base_color = rgb(1,1,1)\nout opacity = u()*shape(disc,.03)";
    let steps = |source: &str| session(source).steps(128, 128).unwrap().warnings;
    let kinds: Vec<_> = steps(ramp).iter().map(|w| w.kind).collect();
    assert!(
        !kinds.contains(&"sparse") && !kinds.contains(&"seam"),
        "{kinds:?}"
    );
    // A single mask is still one.
    let alone = "a = u()\nb = shape(disc,.03)";
    assert!(steps(alone).iter().any(|w| w.kind == "sparse"));
    assert!(!session("graph A()\nout base_color = rgb(1,1,1)").is_sprite());
}

fn matdesk(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_matdesk"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stderr).into_owned();
    (out.status.success(), text)
}

#[test]
fn command_line_saves_one_picture_with_alpha() {
    let dir = std::env::temp_dir().join(format!("matdesk-sprites-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.png").display().to_string();
    let read = |file: &str| {
        let decoder = png::Decoder::new(std::io::BufReader::new(fs::File::open(file).unwrap()));
        let mut reader = decoder.read_info().unwrap();
        let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut bytes).unwrap();
        ((info.width, info.height), info.color_type, bytes)
    };
    // Sprites and whole materials, without a word about borders or missing maps.
    for (graph, w, h) in [
        ("examples/game_panel.matdesk", "64", "48"),
        ("examples/smoke_burst.matdesk", "48", "48"),
        ("examples/leaf_card.matdesk", "48", "48"),
    ] {
        let (done, said) = matdesk(&[graph, "--sprite", w, h, &file]);
        assert!(done && !said.contains("breaks the tile"), "{graph}: {said}");
        let (size, color, _) = read(&file);
        assert_eq!(size, (w.parse().unwrap(), h.parse().unwrap()));
        assert_eq!(color, png::ColorType::Rgba);
    }
    let straight = read(&file).2;
    let leaf = "examples/leaf_card.matdesk";
    assert!(matdesk(&[leaf, "--sprite", "48", "48", &file, "--premultiplied"]).0);
    for (a, b) in straight.chunks(4).zip(read(&file).2.chunks(4)) {
        assert_eq!(a[3], b[3]);
        let expected = f32::from(a[0]) * f32::from(a[3]) / 255.;
        assert!((f32::from(b[0]) - expected).abs() <= 1.5, "{a:?} {b:?}");
    }
    let panel = "examples/game_panel.matdesk";
    assert!(matdesk(&[panel, "--view", "sprite", "64", &file]).0);
    // 64x36 beside two of 32x18.
    assert_eq!(read(&file).0, (64 + 6 + 32, 2 * 18 + 6));
    for (args, why) in [
        (
            vec!["library/dirt.matdesk", "--sprite", "8", "8"],
            "out base_color",
        ),
        (
            vec!["examples/models/crate.matdesk", "--sprite", "8", "8"],
            "--pbr",
        ),
        (
            vec![leaf, "--premultiplied", "opacity", "8", "8"],
            "--sprite",
        ),
    ] {
        let mut args = args;
        args.push(&file);
        let (done, said) = matdesk(&args);
        assert!(!done && said.contains(why), "{args:?}: {said}");
    }
    fs::remove_dir_all(dir).unwrap();
}

/// The strips between the corners do not change along their length, so the frame can be
/// stretched.
#[test]
fn the_frame_stretches_between_its_corners() {
    let render = |w: u32, h: u32, more: &str| {
        let mut session = session(&format!(
            "graph F()\nf = @UiFrame(w={w},h={h}{more})\nout base_color = f.base_color\nout opacity = f.opacity"
        ));
        let run = session
            .evaluate_outputs(&["base_color", "opacity"], w, h)
            .unwrap();
        Sprite::new(&run).unwrap().image(false, Depth::Eight).bytes
    };
    let small = ",ornament=0,margin=5,notch=6,line=2,gap=2,glow_width=8";
    for (side, corner, more) in [(160u32, 64u32, ""), (48, 16, small)] {
        let (w, h) = (side * 2, side + 31);
        let source = render(side, side, more);
        let whole = render(w, h, more);
        let from = |at: u32, size: u32| match at {
            at if at < corner => at,
            at if at >= size - corner => at + side - size,
            _ => side / 2,
        };
        for y in 0..h {
            for x in 0..w {
                let a = &whole[4 * (y * w + x) as usize..][..4];
                let b = &source[4 * (from(y, h) * side + from(x, w)) as usize..][..4];
                let far = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
                assert!(far <= 3, "{x},{y}: {a:?} {b:?}");
            }
        }
    }
}
