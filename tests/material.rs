use matdesk::{Graph, Node, Session};
use std::{
    fs,
    io::{Cursor, Write},
    process::{Command, Stdio},
};

fn session(source: &str) -> Session {
    let mut s = Session::default();
    s.apply(source).unwrap();
    s
}
fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 1e-6, "{a} vs {b}")
}

#[test]
fn distances_and_transfer() {
    let mut s = session(
        "c=circle(.5,.5,.25); b=rounded_box(.5,.5,.6,.4,.1); m=.25 |> levels(black=0,white=1,gamma=2) |> blend(b=1,mask=.5); wrap=circle(0,.5,.2)",
    );
    let run = s.evaluate(&["c", "b", "m", "wrap"], 5, 3).unwrap();
    let p = |name| run.get(name).unwrap().pixels();
    close(p("c")[7], -0.25);
    close(p("c")[8], -0.05);
    close(p("b")[7], -0.2);
    close(p("b")[0], 0.2f32.hypot(1. / 3. - 0.1) - 0.1);
    close(p("m")[0], 0.75);
    close(p("wrap")[5], -0.1);
    close(p("wrap")[9], -0.1);
}

#[test]
fn wrapped_impulse_matches_gaussian() {
    let mut s =
        session("dot=circle(.0625,.125,.01) | levels(-.01,0,1) | invert(); g=blur(dot,.125)");
    let run = s.evaluate(&["g"], 8, 4).unwrap();
    let g = run.get("g").unwrap().pixels();
    close(g.iter().sum(), 1.);
    close(g[7] / g[0], (-0.5f32).exp());
    close(g[24] / g[0], (-2f32).exp());
    close(g[31], g[9]);
}

#[test]
fn periodic_warps_and_octaves() {
    let mut s = session(
        "n=fbm(47,3,5,2); ref=(noise(47,3,5)+noise(48,6,10)*.5)*.66666667; x=n | warp(1,0,.125); y=directional_warp(n,1,.25,90)",
    );
    let run = s.evaluate(&["x", "y", "ref"], 8, 4).unwrap();
    let p = |name| run.get(name).unwrap().pixels();
    for i in 0..32 {
        close(p("n")[i], p("ref")[i]);
        close(p("x")[i], p("n")[i / 8 * 8 + (i + 1) % 8]);
        close(p("y")[i], p("n")[(i + 8) % 32]);
    }
}

#[test]
fn validation_and_cache() {
    let mut s =
        session("n=fbm(2,4,3,5); x=0; y=1; w=warp(n,x,y,.1); m=blend(x,n,w); out=m|blur(.03)");
    s.evaluate(&["out"], 17, 11).unwrap();
    for bad in [
        "blur(-1)",
        "circle(0,0,0)",
        "rounded_box(0,0,.1,.2,.1)",
        "fbm(0,2,2,0)",
        "fbm(1,4294967295,1,2)",
        "n|levels(1,0,1)",
        "n|blur(-.1)",
        "n|warp(x,z,.1)",
        "n|blend(x)",
        "n|directional_warp(x,.1,angle=2)",
    ] {
        assert!(s.apply(&format!("out={bad}")).is_err(), "{bad}");
    }
    assert_eq!(s.evaluate(&["out"], 17, 11).unwrap().hits(), 6);
    s.apply("y=.4").unwrap();
    assert_eq!(
        s.evaluate(&["out"], 17, 11).unwrap().evaluated(),
        ["y", "w", "m", "out"]
    );
    s.apply("w=n|warp(x,y,.2)").unwrap();
    let run = s.evaluate(&["out"], 17, 11).unwrap();
    assert_eq!(run.hits(), 3);
    let pixels = run.get("out").unwrap().pixels().to_vec();
    assert_eq!(
        s.graph()
            .evaluate(&["out"], 17, 11)
            .unwrap()
            .get("out")
            .unwrap()
            .pixels(),
        pixels
    );
    assert!(
        Graph::default()
            .insert(
                "a",
                Node::Circle {
                    center: [f32::NAN, 0.],
                    radius: 0.1
                }
            )
            .is_err()
    );
}

#[test]
fn cli_file_stdin_and_failure() {
    let path = std::env::temp_dir().join(format!("matdesk-{}.png", std::process::id()));
    let cli = |file: &str, node: &str| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_matdesk"));
        c.args([file, node, "13", "7"]).arg(&path);
        c
    };
    assert!(
        !cli("examples/ceramic.matdesk", "missing")
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(
        cli("examples/ceramic.matdesk", "tile")
            .output()
            .unwrap()
            .status
            .success()
    );
    let file = fs::read(&path).unwrap();
    let mut proc = cli("-", "tile").stdin(Stdio::piped()).spawn().unwrap();
    proc.stdin
        .take()
        .unwrap()
        .write_all(include_bytes!("../examples/ceramic.matdesk"))
        .unwrap();
    assert!(proc.wait().unwrap().success());
    assert_eq!(fs::read(&path).unwrap(), file);
    fs::remove_file(path).unwrap();
    let mut reader = png::Decoder::new(Cursor::new(file)).read_info().unwrap();
    let mut pixels = [0; 91];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(
        (info.width, info.height, info.color_type, info.bit_depth),
        (13, 7, png::ColorType::Grayscale, png::BitDepth::Eight)
    );
    assert!(pixels.windows(2).any(|p| p[0] != p[1]));
}
