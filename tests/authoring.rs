use matdesk::{EngineConfig, Session};
use std::{fs, process::Command};

#[test]
fn arithmetic_local_sockets_and_srgb() {
    let mut s = Session::default();
    s.apply("graph Test(p=2)\nlocal Neg(input:gray,k=1)\nout x = -input/$k\nend\na=@Neg(input=u(),k=$p)\nb=v() | @Neg()\nout value=min(0,max(a,b,-.2),-(u()+1)/2*2)\nout c=srgb(180,105,75)").unwrap();
    let r = s.evaluate(&["value", "c"], 8, 5).unwrap();
    assert_eq!(r.get("value").unwrap().pixels()[0], -1.0625);
    assert_eq!(
        r.color("c").unwrap().pixels()[0],
        [180., 105., 75.].map(|v| matdesk::srgb_to_linear(v / 255.))
    );
    for bad in [
        "x=srgb(256,1,1)",
        "x=@Neg(input=rgb(0,0,0))",
        "graph A(); local X(); out f=0",
        "x=normal(0,.1,aspect=0)",
        "x=sample(0,0,rgb(0,0,0))",
        "x=gradient_noise(1,4294967295,1,2)",
    ] {
        assert!(s.apply(bad).is_err(), "{bad}")
    }
}

#[test]
fn wrapped_lookup_and_rectangular_normals() {
    let mut s = Session::default();
    s.apply("g=noise(47,3,5); x=u()+.25; y=v()-.5; a=sample(g,x,y); b=warp(g,x-u(),y-v(),1); c=rgb_channels(g,u(),v()); d=sample(c,u()+1,v()-1,nearest); e=sample(c,u(),v(),2)").unwrap();
    let r = s.evaluate(&["a", "b", "d", "e"], 32, 16).unwrap();
    assert_eq!(r.get("a"), r.get("b"));
    assert_eq!(r.color("c"), r.color("d"));
    assert_eq!(r.color("c"), r.color("e"));
    for filter in ["sobel", "central"] {
        s.apply(&format!(
            "a=normal(u()+v(),.5,{filter}); b=normal(u()+v(),.5,{filter},2)"
        ))
        .unwrap();
        let r = s.evaluate(&["a", "b"], 32, 16).unwrap();
        let [x, y, z] = r.normal("a").unwrap().pixels()[66];
        let [xx, yy, zz] = r.normal("b").unwrap().pixels()[66];
        assert!((xx / zz - x / z / 2.).abs() < 1e-6 && (yy / zz - y / z).abs() < 1e-6);
    }
}

#[test]
fn piece_keys_are_periodic_and_resolution_independent() {
    let mut s = Session::default();
    s.apply("b=@Bricks(rows=4,columns=3,alternate=6,slip=.1); a=random(b.column,b.row,47); c=random(b.column,b.row,48); wrapped=random(modulo(b.column+6,6),modulo(b.row-4,4),47); id=b.id; edge=b.edge").unwrap();
    let low = s
        .evaluate(&["a", "c", "wrapped", "id", "edge"], 39, 17)
        .unwrap();
    assert_eq!(low.get("a"), low.get("wrapped"));
    assert_ne!(low.get("a"), low.get("c"));
    let id = low.get("id").unwrap().pixels().to_vec();
    assert_eq!(id[5 * 39], id[6 * 39 - 1]); // staggered course crosses the seam
    let high = s.evaluate(&["id"], 117, 51).unwrap();
    for (i, key) in id.iter().enumerate() {
        assert_eq!(
            *key,
            high.get("id").unwrap().pixels()[(i / 39 * 3 + 1) * 117 + i % 39 * 3 + 1]
        );
    }
}

#[test]
fn examples_are_worker_independent() {
    for file in [
        "examples/brick_wall/compact.matdesk",
        "examples/noise_comparison.matdesk",
    ] {
        let render = |n| {
            EngineConfig::new(n).run(|| {
                let mut s = Session::default();
                s.load(file).unwrap();
                let r = s.evaluate_outputs(&["normal"], 173, 127).unwrap();
                r.normal("normal").unwrap().pixels().to_vec()
            })
        };
        assert_eq!(render(1), render(4));
    }
}

#[test]
fn parameter_reloads_keep_clean_fields_and_reject_bad_edits() {
    let mut s = Session::default();
    let graph = "graph A(seed=47,aspect=1); out g=gradient_noise($seed,3,5,3); out n=normal(g,.1,aspect=$aspect)";
    let params = |value: &str| [("aspect".into(), value.to_owned())];
    s.replace_inline(graph, &params("2")).unwrap();
    let original = s
        .evaluate(&["n"], 37, 21)
        .unwrap()
        .normal("n")
        .unwrap()
        .pixels()
        .to_vec();
    assert!(s.replace_inline(graph, &params("0")).is_err());
    assert_eq!(s.evaluate(&["n"], 37, 21).unwrap().evaluated_count(), 0);
    s.replace_inline(graph, &params("3")).unwrap();
    let r = s.evaluate(&["n"], 37, 21).unwrap();
    assert_eq!(r.evaluated(), &["n"]);
    assert_ne!(original, r.normal("n").unwrap().pixels().to_vec());
}

#[test]
fn cli_overrides_views_and_cropped_comparison() {
    let dir = std::env::temp_dir().join(format!("matdesk-authoring-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let cli = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_matdesk"))
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap()
    };
    let ok = |args: &[&str]| {
        let o = cli(args);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8(o.stdout).unwrap()
    };
    assert!(ok(&["--help"]).contains("--set NAME=VALUE"));
    let version = format!("matdesk {}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!(ok(&["--version"]), version);
    fs::write(dir.join("a.matdesk"),"graph A(p=.2,q=.3)\nout height=$p+$q\nout base_color=rgb_channels(height,0,0)\nout normal=normal(height,1)\nout ao=1\nout metallic=0\nout roughness=.5").unwrap();
    ok(&[
        "a.matdesk",
        "height",
        "31",
        "19",
        "ref.png",
        "--set",
        "p=.1",
        "--set",
        "q=.9",
    ]);
    ok(&["--set", "q=.4", "a.matdesk", "--pbr", "31", "19", "out"]);
    ok(&[
        "a.matdesk",
        "--view",
        "quad",
        "31",
        "19",
        "quad.png",
        "--set",
        "p=.7",
    ]);
    ok(&[
        "a.matdesk",
        "height",
        "31",
        "19",
        "pair.png",
        "--compare",
        "ref.png",
        "--crop",
        "1",
        "2",
        "20",
        "10",
    ]);
    let read = |name: &str| {
        let mut r = png::Decoder::new(std::io::BufReader::new(
            fs::File::open(dir.join(name)).unwrap(),
        ))
        .read_info()
        .unwrap();
        let mut pixels = vec![0; r.output_buffer_size().unwrap()];
        r.next_frame(&mut pixels).unwrap();
        (r.info().size(), pixels)
    };
    assert_eq!(read("ref.png").1, vec![255; 31 * 19]);
    assert_eq!(read("out/height.png").1[0], 153);
    assert_eq!(read("quad.png").0, (62, 38));
    let (size, pixels) = read("pair.png");
    assert_eq!(size, (41, 19));
    assert_eq!(pixels[9 * 41 * 3], 128);
    assert_eq!(pixels[(9 * 41 + 21) * 3], 255);
    for bad in ["p=nan", "p=no", "z=1"] {
        let out = cli(&[
            "a.matdesk",
            "height",
            "31",
            "19",
            "ref.png",
            "--set",
            bad,
            "--error-format=json",
        ]);
        assert!(!out.status.success() && out.stderr.starts_with(b"{\"kind\""));
    }
    fs::remove_dir_all(dir).unwrap();
}
