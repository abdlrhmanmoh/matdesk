//! Several pictures in one run, light for views, and figures about seams.
use std::{fs, path::Path, process::Command};

fn run(dir: &Path, args: &[&str]) -> std::process::Output {
    let program = env!("CARGO_BIN_EXE_matdesk");
    Command::new(program)
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}
fn folder(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("matdesk-{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}
const TILE: &str = "matdesk 1
graph Tile(seed: int=4)
surface(width=.2,height=.1,depth=.002)
t = @Tiles(columns=4,rows=2,joint=.06,aspect=2)
n = fractal($seed,5)
out height = smoothstep(t.edge,0,.03)*.8+n*.1
out base_color = gradient_map(n,srgb(90,60,40),srgb(190,170,140))
out normal = normal(height,$surface.scale,aspect=$surface.aspect)
out roughness = .3+n*.2
out metallic = 1
out ao = 1
";

#[test]
fn a_batch_equals_its_single_commands() {
    let dir = folder("batch");
    fs::write(dir.join("t.matdesk"), TILE).unwrap();
    let done = run(
        &dir,
        &[
            "t.matdesk",
            "--batch",
            "all",
            "sphere=40",
            "flat=60",
            "near:plane=40x30 yaw=20 pitch=30 zoom=2",
            "pbr=32",
            "pbr=48x24",
            "low:final=24 maps=32 samples=2",
        ],
    );
    assert!(done.status.success(), "{done:?}");
    for args in [
        &["--view", "sphere", "40", "40", "one/sphere.png"][..],
        &["--view", "flat", "60", "one/flat.png"],
        &[
            "--view",
            "plane",
            "40",
            "30",
            "one/near.png",
            "20",
            "30",
            "2",
        ],
        &["--pbr", "32", "32", "one/pbr_32"],
        &["--pbr", "48", "24", "one/pbr_48x24"],
        &["--final", "24", "24", "one/low.png", "maps=32", "samples=2"],
    ] {
        fs::create_dir_all(dir.join("one")).unwrap();
        let alone = run(&dir, &[&["t.matdesk"], args].concat());
        assert!(alone.status.success(), "{alone:?}");
    }
    let mut compared = 0;
    for folder in ["", "pbr_32", "pbr_48x24"] {
        for entry in fs::read_dir(dir.join("one").join(folder)).unwrap() {
            let entry = entry.unwrap();
            if entry.path().is_file() {
                let other = dir.join("all").join(folder).join(entry.file_name());
                assert_eq!(
                    fs::read(entry.path()).unwrap(),
                    fs::read(&other).unwrap(),
                    "{other:?}"
                );
                compared += 1;
            }
        }
    }
    assert_eq!(compared, 4 + 2 * 8);
    let list = fs::read_to_string(dir.join("all/batch.json")).unwrap();
    assert!(
        list.contains(r#""name":"near","kind":"plane","path":"near.png","pixels":[40,30]"#),
        "{list}"
    );
    for wrong in [
        &["sphere=40", "sphere=50"][..],
        &["ball=3"],
        &["sphere=big"],
        &["flat=30 yaw=3"],
        &["a/b:flat=30"],
        &["sphere=40 tilt=3"],
        &[],
    ] {
        let args = [&["t.matdesk", "--batch", "no"], wrong].concat();
        assert!(!run(&dir, &args).status.success(), "{wrong:?}");
    }
    assert!(!dir.join("no").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn light_and_exposure_change_views_only_when_asked() {
    let dir = folder("light");
    fs::write(dir.join("t.matdesk"), TILE).unwrap();
    let view = |name: &str, more: &[&str]| {
        let args = [&["t.matdesk", "--view", "sphere", "40", name], more].concat();
        assert!(run(&dir, &args).status.success(), "{args:?}");
        fs::read(dir.join(name)).unwrap()
    };
    let usual = view("a.png", &[]);
    assert_eq!(
        usual,
        view("b.png", &["--exposure", "0", "--light", "front"])
    );
    let even = view("c.png", &["--light", "even"]);
    let dark = view("d.png", &["--exposure", "-1"]);
    assert!(usual != even && usual != dark && even != dark);
    for wrong in [&["--exposure", "9"][..], &["--light", "moon"]] {
        let args = [&["t.matdesk", "--view", "sphere", "40", "x.png"], wrong].concat();
        assert!(!run(&dir, &args).status.success());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn seam_figures_know_joints_from_cuts() {
    let report = |source: &str| {
        let mut s = matdesk::Session::default();
        s.apply(source).unwrap();
        s.seam_report(128).unwrap()
    };
    // The joints of these tiles lie on the border.
    let joints = report(TILE);
    assert!(joints.seams.iter().all(|s| !s.cut), "{joints}");
    let height = joints
        .seams
        .iter()
        .find(|s| s.map == "height" && s.sideways);
    assert!(height.unwrap().strongest > height.unwrap().inside);
    let cut = report(&TILE.replace("n = fractal($seed,5)", "n = fractal($seed,5) | rotate(20)"));
    assert!(
        cut.seams.iter().any(|s| s.map == "height" && s.cut),
        "{cut}"
    );
    assert!(!cut.warnings.is_empty() && cut.to_json().contains("\"cut\":true"));
}

#[test]
fn anisotropy_is_exported_and_zero_looks_like_none() {
    let dir = folder("grain");
    let with = |strength: &str| {
        format!("{TILE}out anisotropy = {strength}\nout anisotropy_rotation = .25\n")
    };
    fs::write(dir.join("none.matdesk"), TILE).unwrap();
    fs::write(dir.join("zero.matdesk"), with("0")).unwrap();
    fs::write(dir.join("full.matdesk"), with(".9")).unwrap();
    for name in ["none", "zero", "full"] {
        let file = format!("{name}.matdesk");
        let (view, last) = (format!("{name}.png"), format!("{name}_final.png"));
        assert!(
            run(&dir, &[&file, "--view", "sphere", "48", &view])
                .status
                .success()
        );
        let args = [&file, "--final", "24", "24", &last, "maps=32", "samples=4"];
        assert!(run(&dir, &args).status.success());
        assert!(
            run(&dir, &[&file, "--pbr", "16", "16", name])
                .status
                .success()
        );
    }
    let read = |name: &str| fs::read(dir.join(name)).unwrap();
    assert_eq!(read("none.png"), read("zero.png"));
    assert_eq!(read("none_final.png"), read("zero_final.png"));
    assert_ne!(read("none.png"), read("full.png"));
    assert_ne!(read("none_final.png"), read("full_final.png"));
    assert!(dir.join("full/anisotropy.png").exists());
    assert!(dir.join("full/anisotropy_rotation.png").exists());
    assert!(!dir.join("none/anisotropy.png").exists());
    fs::remove_dir_all(dir).unwrap();
}

/// Ribs run from pole to pole, so along them the shade may only change slowly.
#[test]
fn relief_keeps_its_shade_where_a_sphere_turns_from_the_light() {
    use matdesk::inspect::{Material, View};
    let mut s = matdesk::Session::default();
    s.apply(
        "graph Ribs()
         surface(width=.128,height=.128,depth=.003)
         out height=.075+wave(20,0)*.84
         out normal=normal(height,$surface.scale,filter=sobel)
         out base_color=srgb(176,135,86)
         out roughness=.85
         out metallic=0
         out ao=1",
    )
    .unwrap();
    let (relief, maps) = (s.relief(), s.maps());
    let run = s.evaluate_outputs(&maps, 400, 400).unwrap();
    let sphere = Material::new(&run).unwrap().with_relief(relief);
    let pixels = sphere
        .render(View::Sphere, 400, View::Sphere.camera())
        .unwrap();
    // The middle, where ribs are nearly upright. A broken shadow jumps by more than 50.
    let red = |x: usize, y: usize| i32::from(pixels[3 * (y * 400 + x)]);
    let worst = (190..260)
        .flat_map(|x| (100..330).map(move |y| (x, y)))
        .map(|(x, y)| (red(x, y) - red(x, y + 1)).abs())
        .max();
    assert!(worst.unwrap() < 35, "{worst:?}");
}
